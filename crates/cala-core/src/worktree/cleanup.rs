use super::{branch, git, snapshot, Worktrees};
use crate::{sqlite::Db, App};
use anyhow::Result;
use rusqlite::OptionalExtension;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const MINUTE_MS: i64 = 60_000;
#[cfg(test)]
const DAY_MS: i64 = 1440 * MINUTE_MS;

fn cutoff(now: i64, minutes: i64, archived: bool, low_space: bool) -> Option<i64> {
    if archived {
        return Some(now);
    }
    if minutes == 0 {
        return None;
    }
    let keep = if low_space { 15 } else { minutes };
    Some(now - keep * MINUTE_MS)
}

fn candidate(db: &Db, id: &str, cutoff: i64) -> Result<Option<String>> {
    let c = db.0.lock().unwrap();
    // Match the board's unread results. Internal workers, child sessions and
    // discarded racers also get completion events, but no unread indicator.
    Ok(c.query_row("SELECT p.workdir FROM topics o JOIN topic_states s ON s.id=o.id
        JOIN projects p ON p.id=o.project_id
        WHERE o.id=?1 AND o.worktree AND NOT EXISTS(SELECT 1 FROM races r WHERE r.topic=o.id AND r.decision IS NULL) AND s.status IN ('done','archived')
        AND NOT EXISTS (SELECT 1 FROM visible_tasks t WHERE t.topic_id=o.id AND t.status NOT IN ('completed','failed','interrupted'))
        AND NOT EXISTS (SELECT 1 FROM visible_tasks t WHERE t.topic_id=o.id AND t.unread_event IS NOT NULL
            AND NOT EXISTS (SELECT 1 FROM inactive_racers i WHERE i.id=t.id)
            AND NOT EXISTS (SELECT 1 FROM delegations d WHERE d.task_id=t.id AND d.rework=0)
            AND NOT EXISTS (SELECT 1 FROM events WHERE kind='session.child' AND json_extract(payload,'$.task_id')=+t.id))
        AND NOT EXISTS (SELECT 1 FROM bot_watches w WHERE w.topic=o.id AND w.unread)
        AND NOT EXISTS(SELECT 1 FROM visible_tasks t WHERE t.topic_id=o.id AND (
           EXISTS(SELECT 1 FROM quota_wait WHERE task_id=t.id) OR
           EXISTS(SELECT 1 FROM session_switches WHERE task_id=t.id AND state='pending') OR
           (SELECT payload->>'$.status' FROM events WHERE task_id=t.id AND kind='session.compact' ORDER BY id DESC LIMIT 1)='running'))
        AND o.worktree_activity_at <= ?2",rusqlite::params![id,cutoff],|r|r.get(0)).optional()?)
}

// Git ignores secrets, local data and build products alike. Only discard
// ignored directories that the producing tool identifies as caches.
fn cache(path: &Path) -> bool {
    let regular = |file: &str| {
        path.join(file)
            .symlink_metadata()
            .is_ok_and(|m| m.is_file())
    };
    if !path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return false;
    }
    match path.file_name().and_then(|name| name.to_str()) {
        Some("node_modules") => [".package-lock.json", ".modules.yaml", ".yarn-state.yml"]
            .iter()
            .any(|name| regular(name)),
        Some("target") if regular("CACHEDIR.TAG") => {
            std::fs::read_to_string(path.join("CACHEDIR.TAG"))
                .is_ok_and(|data| data.starts_with("Signature: 8a477f597d28d172789f06886806bc55"))
        }
        _ => false,
    }
}

// Never descend into linked directories or remove a nested repository.
// The package manager's marker identifies only this cache, not a volume
// mounted inside it. Do this off the async executor.
fn local_cache(root: &Path, path: &Path) -> std::io::Result<bool> {
    #[cfg(unix)]
    let device = std::os::unix::fs::MetadataExt::dev(&root.metadata()?);
    let mut dirs = vec![path.to_owned()];
    while let Some(dir) = dirs.pop() {
        #[cfg(unix)]
        if std::os::unix::fs::MetadataExt::dev(&dir.symlink_metadata()?) != device {
            return Ok(false);
        }
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            if entry.file_name() == ".git" {
                return Ok(false);
            }
            if entry.file_type()?.is_dir() {
                dirs.push(entry.path());
            }
        }
    }
    Ok(true)
}

async fn status(tree: &Path) -> Result<String> {
    git(
        tree,
        &[
            "--no-optional-locks",
            "status",
            "--porcelain=v1",
            "-z",
            "--no-renames",
            "--untracked-files=all",
            "--ignored=matching",
            "--ignore-submodules=none",
        ],
    )
    .await
}

#[cfg(test)]
async fn collect(
    db: &Db,
    worktrees: &Worktrees,
    id: &str,
    tree: &Path,
    cutoff: i64,
) -> Result<bool> {
    Ok(collect_due(db, worktrees, id, tree, cutoff).await? == "removed")
}

async fn collect_due(
    db: &Db,
    worktrees: &Worktrees,
    id: &str,
    tree: &Path,
    cutoff: i64,
) -> Result<&'static str> {
    let policy = || {
        db.0.lock()
            .unwrap()
            .query_row("SELECT cleanup_minutes FROM worktree_settings", [], |r| {
                r.get::<_, Option<i64>>(0)
            })
    };
    let initial_policy = policy()?;
    let Some(project) = candidate(db, id, cutoff)? else {
        return Ok("topic_protected");
    };
    let gate = worktrees.gate(tree);
    let mut generation = gate.lock().await;
    let key = super::tree_key(tree);
    if worktrees
        .terminals
        .lock()
        .unwrap()
        .get(&key)
        .and_then(std::sync::Weak::upgrade)
        .is_some()
    {
        return Ok("in_use");
    }
    let occupants = worktrees.occupants(tree);
    if !occupants.is_empty() {
        drop(generation);
        if candidate(db, id, cutoff)?.is_some() && policy()? == initial_policy {
            for pin in occupants {
                pin.requested
                    .store(true, std::sync::atomic::Ordering::Relaxed);
                pin.check.notify_one();
            }
        }
        return Ok("waiting_for_exit");
    }
    let repo = Path::new(&project);
    if !tree.symlink_metadata()?.is_dir()
        || !tree.join(".git").symlink_metadata()?.is_file()
        || tree.canonicalize()? == repo.canonicalize()?
    {
        return Ok("git_busy");
    }
    super::checkout_dir(repo, tree).await?;
    let name = branch(tree)?;
    let reference = format!("refs/heads/{name}");
    if git(tree, &["rev-parse", "--symbolic-full-name", "HEAD"]).await? != reference {
        return Ok("git_busy");
    }

    let head = git(tree, &["rev-parse", "HEAD"]).await?;
    let snapshot_ref = snapshot::reference(&name);
    let previous = git(
        repo,
        &["for-each-ref", "--format=%(objectname)", &snapshot_ref],
    )
    .await?;
    if !previous.is_empty() {
        // Both exist after a failed removal or interrupted publication.
        // Only forget the redundant ref if all three trees still agree.
        if !snapshot::matches(tree, &previous).await? {
            return Ok("git_busy");
        }
        git(repo, &["update-ref", "-d", &snapshot_ref, &previous]).await?;
    }
    // A user can commit or reset directly in this checkout after Cala finishes.
    let recent = git(
        tree,
        &[
            "reflog",
            "show",
            "-1",
            "--format=%H",
            &format!("--since=@{}", cutoff / 1000 + 1),
            "HEAD",
        ],
    )
    .await?;
    if !recent.is_empty() {
        return Ok("git_busy");
    }

    let gitdir = PathBuf::from(git(tree, &["rev-parse", "--absolute-git-dir"]).await?);
    let locks = [
        "locked",
        "index.lock",
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "rebase-merge",
        "rebase-apply",
        "sequencer",
        "BISECT_START",
    ];
    let locked = || {
        locks
            .iter()
            .any(|state| gitdir.join(state).try_exists().unwrap_or(true))
    };
    if locked() {
        return Ok("git_busy");
    }
    // git status may suppress modified assume-unchanged and skip-worktree entries.
    if git(tree, &["ls-files", "-v", "--stage"])
        .await?
        .lines()
        .any(|line| {
            line.starts_with("H 160000 ")
                || line.starts_with('S')
                || line.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        })
    {
        return Ok("git_busy");
    }
    let before = status(tree).await?;
    let mut caches = Vec::new();
    let mut keep = false;
    let mut dirty = false;
    for item in before.split_terminator('\0') {
        if let Some(file) = item.strip_prefix("!! ") {
            let path = tree.join(file.trim_end_matches('/'));
            if file.ends_with('/') && cache(&path) {
                let root = tree.to_owned();
                if !tokio::task::spawn_blocking(move || local_cache(&root, &path)).await??
                    || !git(tree, &["--literal-pathspecs", "ls-files", "--", file])
                        .await?
                        .is_empty()
                {
                    return Ok("git_busy");
                }
                caches.push(file);
            } else {
                keep = true;
            }
        } else {
            // Local edits made in an editor don't update the Topic or Git reflog.
            let file = tree.join(&item[3..]);
            match file.symlink_metadata() {
                Ok(meta) if !meta.is_file() && !meta.is_symlink() => return Ok("git_busy"),
                Ok(meta)
                    if meta
                        .modified()?
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis()
                        > cutoff as u128 =>
                {
                    return Ok("git_busy")
                }
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
            dirty = true;
        }
    }
    let eligible = || -> Result<bool> {
        Ok(!locked()
            && initial_policy == policy()?
            && candidate(db, id, cutoff)?.as_deref() == Some(project.as_str())
            && caches
                .iter()
                .all(|path| cache(&tree.join(path.trim_end_matches('/')))))
    };
    if keep {
        // Preserve unknown ignored files in place. Git also preserves any
        // tracked files and nested repositories in a cache directory.
        if !caches.is_empty()
            && status(tree).await? == before
            && git(tree, &["symbolic-ref", "HEAD"]).await? == reference
            && git(tree, &["rev-parse", "HEAD"]).await? == head
            && eligible()?
        {
            let mut args = vec!["--literal-pathspecs", "clean", "-fdX", "--"];
            args.extend(caches);
            git(tree, &args).await?;
            return Ok("cache_removed");
        }
        return Ok("unknown_ignored");
    }
    let saved = if dirty {
        Some(snapshot::create(tree).await?)
    } else {
        None
    };
    // A claim made during snapshotting wins. Later claims wait on the gate.
    if let Some(oid) = &saved {
        if !snapshot::preserves_edits(tree, oid, &before).await? {
            return Ok("git_busy");
        }
    }
    if status(tree).await? != before
        || git(tree, &["symbolic-ref", "HEAD"]).await? != reference
        || git(tree, &["rev-parse", "HEAD"]).await? != head
        || !eligible()?
    {
        return Ok("git_busy");
    }
    let path = tree.to_str().unwrap();
    if let Some(saved) = saved {
        // Never overwrite an earlier recovery point if removal was interrupted.
        git(
            repo,
            &["update-ref", &snapshot::reference(&name), &saved, ""],
        )
        .await?;
        if !snapshot::matches(tree, &saved).await?
            || status(tree).await? != before
            || git(tree, &["symbolic-ref", "HEAD"]).await? != reference
            || !eligible()?
        {
            return Ok("git_busy");
        }
        git(repo, &["worktree", "remove", "--force", "--", path]).await?;
    } else {
        git(repo, &["worktree", "remove", "--", path]).await?;
    }
    *generation += 1;
    Ok("removed")
}

// A terminal or service can outlive Core. Its cwd only vetoes deletion,
// never authorizes signalling a process. Sample once per eligible sweep.
#[cfg(target_os = "macos")]
async fn working_directories() -> Option<Vec<PathBuf>> {
    use std::os::unix::ffi::OsStrExt;
    let uid = unsafe { libc::geteuid() }.to_string();
    let scan = tokio::process::Command::new("/usr/sbin/lsof")
        .args(["-nP", "-a", "-u", &uid, "-d", "cwd", "-F0n"])
        .kill_on_drop(true)
        .output();
    let out = tokio::time::timeout(Duration::from_secs(3), scan)
        .await
        .ok()?
        .ok()?;
    let dirs: Vec<_> = out
        .stdout
        .split(|b| *b == 0)
        .filter_map(|f| f.strip_prefix(b"n").filter(|p| p.starts_with(b"/")))
        .map(|p| PathBuf::from(std::ffi::OsStr::from_bytes(p)))
        .collect();
    (out.status.success() && !dirs.is_empty()).then_some(dirs)
}

#[cfg(target_os = "linux")]
async fn working_directories() -> Option<Vec<PathBuf>> {
    tokio::task::spawn_blocking(|| {
        Some(
            std::fs::read_dir("/proc")
                .ok()?
                .flatten()
                .filter(|p| p.file_name().to_string_lossy().parse::<u32>().is_ok())
                .filter_map(|p| std::fs::read_link(p.path().join("cwd")).ok())
                .collect(),
        )
    })
    .await
    .ok()
    .flatten()
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
async fn working_directories() -> Option<Vec<PathBuf>> {
    Some(Vec::new())
}

// Only inspect paths retired by this Core. The same repository may be
// shared with other installations whose snapshots we do not own.
async fn prune_snapshots(
    db: &Db,
    worktrees: &Worktrees,
    paths: &[super::usage::Managed],
) -> Result<()> {
    let retired = {
        let c = db.0.lock().unwrap();
        let mut q=c.prepare("SELECT tree,repo FROM retired_snapshots WHERE retired_at<=unixepoch()-30*86400 LIMIT 32")?;
        let list = q
            .query_map([], |r| {
                Ok((
                    PathBuf::from(r.get::<_, String>(0)?),
                    PathBuf::from(r.get::<_, String>(1)?),
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        list
    };
    for (tree, repo) in retired {
        let _lock = worktrees.gate(&tree).lock_owned().await;
        let name = branch(&tree)?;
        if !paths.iter().any(|m| m.path.file_name() == tree.file_name())
            && !tree.try_exists()?
            && repo.is_dir()
        {
            let reference = snapshot::reference(&name);
            let branch_ref = format!("refs/heads/{name}");
            let refs = git(
                &repo,
                &[
                    "for-each-ref",
                    "--format=%(refname) %(objectname)",
                    &reference,
                    &branch_ref,
                ],
            )
            .await?;
            // A surviving branch still owns its recovery point.
            if let Some((key, oid)) = refs.split_once(' ') {
                if key == reference && !oid.contains('\n') {
                    git(&repo, &["update-ref", "-d", &reference, oid]).await?;
                }
            }
        }
        db.0.lock().unwrap().execute(
            "DELETE FROM retired_snapshots WHERE tree=?",
            [tree.to_string_lossy().as_ref()],
        )?;
    }
    Ok(())
}

async fn sweep(
    db: &Db,
    worktrees: &Worktrees,
    root: &Path,
    now: i64,
    default_minutes: i64,
) -> Result<()> {
    if !super::git_available().await? {
        return Ok(());
    }
    let minutes = || {
        db.0.lock().unwrap().query_row(
            "SELECT coalesce(cleanup_minutes,?) FROM worktree_settings",
            [default_minutes],
            |r| r.get::<_, i64>(0),
        )
    };
    let policy = minutes()?;
    // A selected racer can also be the Topic's primary checkout. Conflicting
    // owners block removal, regardless of the order in which they were read.
    let mut owners = std::collections::HashMap::new();
    let mut paths = super::usage::managed(db, root)?;
    if let Err(e) = prune_snapshots(db, worktrees, &paths).await {
        eprintln!("Snapshot cleanup: {e}")
    }
    for tree in &paths {
        let slot = owners
            .entry(tree.path.clone())
            .or_insert_with(|| Some(tree.id.clone()));
        if slot.as_ref() != Some(&tree.id) {
            *slot = None;
        }
    }
    paths.retain(|tree| owners.remove(&tree.path).flatten().as_ref() == Some(&tree.id));
    paths.sort_unstable_by_key(|tree| (tree.archived_at.is_none(), tree.activity));
    let mut decisions = vec![];
    let dirs = tokio::sync::OnceCell::new();
    for tree in paths {
        let Some(activity) = tree.activity else {
            continue;
        };
        let archived = tree.archived_at.is_some_and(|at| activity <= at);
        let retention = if tree.archived_at.is_some() && policy == 0 {
            120
        } else {
            policy
        };
        let Some(earliest) = cutoff(now, retention, archived, policy != 0) else {
            continue;
        };
        if activity > earliest
            || !tokio::fs::symlink_metadata(&tree.path)
                .await
                .is_ok_and(|m| m.is_dir())
        {
            continue;
        }
        if minutes()? != policy {
            // A settings update has already scheduled a new pass.
            break;
        }
        let regular = cutoff(now, retention, archived, false).unwrap();
        let limit = if activity <= regular {
            regular
        } else if fs2::available_space(&tree.path).is_ok_and(|free| free < 10 * 1024 * 1024 * 1024)
        {
            earliest
        } else {
            continue;
        };
        // An archive authorizes removal of the state at that point, not
        // newer edits. Let later work age normally, even in archive-only mode.
        let limit = if let Some(at) = tree.archived_at.filter(|_| archived) {
            let later = cutoff(
                now,
                retention,
                false,
                policy != 0
                    && fs2::available_space(&tree.path)
                        .is_ok_and(|free| free < 10 * 1024 * 1024 * 1024),
            )
            .unwrap();
            limit.min(at.max(later))
        } else {
            limit
        };
        let reason = if candidate(db, &tree.id, limit)?.is_none() {
            "topic_protected"
        } else if worktrees.gate(&tree.path).try_lock().is_err()
            || (worktrees.occupants(&tree.path).is_empty()
                && dirs
                    .get_or_init(working_directories)
                    .await
                    .as_ref()
                    .is_none_or(|paths| paths.iter().any(|cwd| cwd.starts_with(&tree.path))))
        {
            "in_use"
        } else {
            match collect_due(db, worktrees, &tree.id, &tree.path, limit).await {
                Ok(result) => result,
                Err(e) => {
                    eprintln!("Worktree cleanup {}: {e}", tree.path.display());
                    "cleanup_failed"
                }
            }
        };
        decisions.push(serde_json::json!({
            "topic":tree.id,
            "worktree":tree.path.file_name().and_then(|name|name.to_str()),
            "reason":reason, "checked_at":now,"last_activity":activity,
            "next_check":(reason!="removed").then_some(now+300_000)
        }));
    }
    *worktrees.last_cleanup.lock().unwrap() = decisions;
    Ok(())
}

pub async fn run_cleanup(app: Arc<App>) {
    let mut interval = tokio::time::interval(Duration::from_secs(300));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut shutdown = app.shutdown.subscribe();
    loop {
        tokio::select! {
            _=shutdown.wait_for(|v|*v)=>return,
            _=app.worktrees.cleanup_requested.notified()=>{},
            _=interval.tick()=>{}
        }
        // Requests arriving during this pass belong to the next one.
        let requests = *app.worktrees.pending_cleanup.borrow();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64;
        if let Err(e) = sweep(
            &app.db,
            &app.worktrees,
            &app.data.join("worktrees"),
            now,
            app.default_cleanup_minutes,
        )
        .await
        {
            eprintln!("Worktree cleanup: {e}");
        }
        app.worktrees
            .pending_cleanup
            .send_modify(|n| *n -= requests);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topic::NewTopic;
    use std::fs;

    fn read_result(db: &Db, task: &str) -> Result<()> {
        assert_eq!(
            db.0.lock().unwrap().execute(
                "UPDATE tasks SET unread_event=NULL WHERE id=? AND unread_event IS NOT NULL",
                [task],
            )?,
            1
        );
        Ok(())
    }

    #[test]
    fn archive_only_and_disk_pressure_obey_the_same_policy() {
        assert_eq!(cutoff(DAY_MS, 0, false, true), None);
        assert_eq!(cutoff(DAY_MS, 0, true, false), Some(DAY_MS));
        assert_eq!(
            cutoff(DAY_MS, 120, false, false),
            Some(DAY_MS - 120 * MINUTE_MS)
        );
        assert_eq!(
            cutoff(DAY_MS, 120, false, true),
            Some(DAY_MS - 15 * MINUTE_MS)
        );
    }

    #[test]
    fn unread_results_protect_the_entire_topic_but_not_internal_child_events() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Db::open(&dir.path().join("db"), dir.path())?;
        let topic = db.topics().topic("inspiration", "Inbox")?;
        let choice: crate::task::agent_choice::AgentChoice =
            serde_json::from_value(serde_json::json!({}))?;
        let defaults = db.topic_agent(&topic.id)?;
        let spec = choice.spec(&defaults, &topic.id, "Review", "check", None)?;
        let finish = |parent| -> Result<String> {
            let task = db.tasks().create(&spec, None, None, parent)?;
            db.tasks().claim(&task.id, None, false)?;
            db.tasks()
                .finish(&task.id, "completed", serde_json::json!({}))?;
            Ok(task.id)
        };
        let first = finish(None)?;
        finish(Some(&first))?;
        let second = finish(None)?;
        let eligible = || candidate(&db, &topic.id, i64::MAX);
        read_result(&db, &second)?;
        assert!(eligible()?.is_none());
        read_result(&db, &first)?;
        assert!(eligible()?.is_some());

        db.0.lock().unwrap().execute(
            "INSERT INTO bot_watches(topic,status) VALUES (?,'done')",
            [&topic.id],
        )?;
        let next = finish(None)?;
        read_result(&db, &next)?;
        assert!(eligible()?.is_none());
        db.0.lock()
            .unwrap()
            .execute("UPDATE bot_watches SET unread=0 WHERE topic=?", [&topic.id])?;
        assert!(eligible()?.is_some());
        Ok(())
    }

    #[tokio::test]
    async fn idle_trees_retire_and_reopen_on_the_saved_branch() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let repo = dir.path().join("repo");
        fs::create_dir(&repo)?;
        assert!(super::super::validate_project(&repo).await.is_err());
        git(&repo, &["init"]).await?;
        assert!(super::super::validate_project(&repo).await.is_err());
        git(&repo, &["config", "user.email", "fixture@example.invalid"]).await?;
        git(&repo, &["config", "user.name", "Fixture"]).await?;
        fs::write(
            repo.join(".gitignore"),
            "private.txt\n/target/\nnode_modules/\n",
        )?;
        fs::write(repo.join("tracked"), "base")?;
        git(&repo, &["add", "."]).await?;
        git(&repo, &["commit", "-m", "base"]).await?;
        super::super::validate_project(&repo).await?;
        let db = Db::open(&dir.path().join("db"), dir.path())?;
        let project = db.projects().project("work", &repo)?;
        let custom = dir.path().join("custom root");
        db.0.lock().unwrap().execute(
            "UPDATE worktree_settings SET root=?",
            [custom.to_str().unwrap()],
        )?;
        let topic = db.topics().draft(&NewTopic {
            project_id: project.id,
            title: "topic".into(),
            ..Default::default()
        })?;
        db.0.lock()
            .unwrap()
            .execute("UPDATE worktree_settings SET root=NULL", [])?;
        let tree = db.topics().worktree(&topic.id, dir.path())?.unwrap();
        assert_eq!(tree.parent().unwrap(), custom.join("repo"));
        let trees = Worktrees::default();
        let repo_s = repo.to_str().unwrap();
        let (_, opened) = trees.prepare(repo_s, &tree, false, None).await?;
        let (_, other) = trees.prepare(repo_s, &tree, false, None).await?;
        let task = db
            .tasks()
            .task(&topic.id, "T", "Work", "ask_for_approval")?;
        db.tasks().claim(&task.id, None, false)?;
        db.tasks()
            .finish(&task.id, "completed", serde_json::json!({}))?;
        read_result(&db, &task.id)?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as i64;
        let later = now + DAY_MS;
        assert!(!collect(&db, &trees, &topic.id, &tree, now - 7 * DAY_MS).await?);
        db.0.lock().unwrap().execute(
            "UPDATE topics SET worktree_activity_at=1 WHERE id=?",
            [&topic.id],
        )?;
        // A recent manual commit keeps an otherwise stale Topic alive.
        fs::write(tree.join("tracked"), "topic")?;
        git(&tree, &["commit", "-am", "topic change"]).await?;
        let tip = git(&tree, &["rev-parse", "HEAD"]).await?;
        assert!(!collect(&db, &trees, &topic.id, &tree, now - 7 * DAY_MS).await?);
        fs::create_dir(tree.join("target"))?;
        fs::write(
            tree.join("target/CACHEDIR.TAG"),
            "Signature: 8a477f597d28d172789f06886806bc55\n",
        )?;
        fs::create_dir_all(tree.join("web/node_modules"))?;
        fs::write(tree.join("web/node_modules/.package-lock.json"), "{}")?;
        fs::write(tree.join("private.txt"), "local")?;
        assert!(!collect(&db, &trees, &topic.id, &tree, later).await?);
        assert!(tree.join("target").exists());
        opened.retirement_requested().await;
        drop(other);
        assert!(!collect(&db, &trees, &topic.id, &tree, later).await?);
        assert!(tree.join("target").exists());
        drop(opened);
        assert!(!collect(&db, &trees, &topic.id, &tree, later).await?);
        assert_eq!(fs::read_to_string(tree.join("private.txt"))?, "local");
        assert!(!tree.join("target").exists());
        assert!(!tree.join("web/node_modules").exists());
        fs::remove_file(tree.join("private.txt"))?;
        fs::remove_dir(tree.join("web"))?;
        let archived = db.topics().set_archived(&topic.id, true)?.unwrap();
        assert!(
            !collect(
                &db,
                &trees,
                &topic.id,
                &tree,
                archived["archived_at"].as_i64().unwrap() - 1
            )
            .await?
        );
        let first = trees.pin_terminal(&tree);
        let second = trees.pin_terminal(&tree);
        drop(first);
        assert!(!collect(&db, &trees, &topic.id, &tree, later).await?);
        drop(second);
        // Queue cleanup behind the checkout lock, then let a Task claim the directory.
        let gate = trees.gate(&tree);
        let lock = gate.lock().await;
        let cleanup = collect(&db, &trees, &topic.id, &tree, later);
        tokio::pin!(cleanup);
        tokio::select! {biased; r=&mut cleanup=>panic!("unexpected early collection: {r:?}"),_=tokio::task::yield_now()=>{}}
        db.tasks().bind_native_session(&task.id, "thread")?;
        assert!(db.tasks().claim(&task.id, Some("continue"), false).is_err());
        db.topics().set_archived(&topic.id, false)?;
        db.tasks().claim(&task.id, Some("continue"), false)?;
        db.topics().set_archived(&topic.id, true)?;
        drop(lock);
        assert!(!cleanup.await?);
        for status in ["queued", "needs_input", "waiting_for_approval"] {
            db.0.lock().unwrap().execute(
                "UPDATE tasks SET status=? WHERE id=?",
                rusqlite::params![status, task.id],
            )?;
            assert!(!collect(&db, &trees, &topic.id, &tree, later).await?);
        }
        db.0.lock()
            .unwrap()
            .execute("UPDATE tasks SET status='completed' WHERE id=?", [&task.id])?;
        // A user lock and an unfinished Git operation each prevent retirement.
        git(&repo, &["worktree", "lock", tree.to_str().unwrap()]).await?;
        assert!(!collect(&db, &trees, &topic.id, &tree, later).await?);
        git(&repo, &["worktree", "unlock", tree.to_str().unwrap()]).await?;
        let gitdir = PathBuf::from(git(&tree, &["rev-parse", "--absolute-git-dir"]).await?);
        fs::write(gitdir.join("MERGE_HEAD"), &tip)?;
        assert!(!collect(&db, &trees, &topic.id, &tree, later).await?);
        fs::remove_file(gitdir.join("MERGE_HEAD"))?;

        git(&tree, &["switch", "-c", "manual"]).await?;
        trees.prepare(repo_s, &tree, false, None).await?;
        assert!(!collect(&db, &trees, &topic.id, &tree, later).await?);
        assert_eq!(git(&tree, &["branch", "--show-current"]).await?, "manual");
        git(&tree, &["switch", "--detach"]).await?;
        trees.prepare(repo_s, &tree, false, None).await?;
        assert!(!collect(&db, &trees, &topic.id, &tree, later).await?);
        git(&tree, &["switch", &branch(&tree)?]).await?;
        sweep(&db, &trees, &dir.path().join("worktrees"), later, 120).await?;
        assert!(!tree.exists());
        assert_eq!(git(&repo, &["rev-parse", &branch(&tree)?]).await?, tip);
        fs::write(repo.join("tracked"), "main ahead")?;
        git(&repo, &["commit", "-am", "main change"]).await?;
        let (preview, hold) = trees.preview_dir(repo_s, &tree).await?;
        assert_eq!(fs::read_to_string(preview.join("tracked"))?, "topic");
        drop(hold);
        let (_, restored) = trees.prepare(repo_s, &tree, false, None).await?;
        assert!(!restored.retired().await?);
        assert_eq!(git(&tree, &["rev-parse", "HEAD"]).await?, tip);
        assert_eq!(fs::read_to_string(tree.join("tracked"))?, "topic");
        Ok(())
    }

    #[tokio::test]
    async fn equal_status_cannot_hide_rewritten_or_filtered_files() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let repo = dir.path();
        fs::write(repo.join(".gitattributes"), "*.txt text eol=lf\n")?;
        Worktrees::default().ensure_project(repo).await?;
        let file = repo.join("data.txt");
        fs::write(&file, "one\n")?;
        let snapshot = snapshot::create(repo).await?;
        let before = status(repo).await?;
        assert!(snapshot::preserves_edits(repo, &snapshot, &before).await?);
        fs::write(&file, "two\n")?;
        assert_eq!(status(repo).await?, before);
        assert!(!snapshot::matches(repo, &snapshot).await?);
        fs::write(&file, "one\r\n")?;
        assert!(!snapshot::preserves_edits(repo, &snapshot, &before).await?);
        Ok(())
    }

    #[tokio::test]
    async fn snapshots_preserve_staged_unstaged_and_new_files_across_restart() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let repo = dir.path().join("repo");
        fs::create_dir(&repo)?;
        fs::write(repo.join("readme"), "base")?;
        fs::write(repo.join("delete"), "delete me")?;
        fs::write(repo.join(".gitignore"), "node_modules/\n")?;
        let trees = Worktrees::default();
        trees.ensure_project(&repo).await?;
        let db = Db::open(&dir.path().join("db"), dir.path())?;
        let project = db.projects().project("work", &repo)?;
        let topic = db.topics().topic(&project.id, "WIP")?;
        let tree = db.topics().worktree(&topic.id, dir.path())?.unwrap();
        let root = dir.path().join("worktrees");
        let repo_s = repo.to_str().unwrap();
        trees.prepare(repo_s, &tree, false, None).await?;
        let task = db
            .tasks()
            .task(&topic.id, "T", "Work", "ask_for_approval")?;
        db.tasks().claim(&task.id, None, false)?;
        fs::write(tree.join("readme"), "staged")?;
        git(&tree, &["add", "readme"]).await?;
        fs::write(tree.join("readme"), "unstaged")?;
        fs::remove_file(tree.join("delete"))?;
        fs::write(tree.join("new 中文.bin"), [0, 1, 2, 255])?;
        let old_status = status(&tree).await?;
        fs::create_dir(tree.join("node_modules"))?;
        fs::write(tree.join("node_modules/.package-lock.json"), "{}")?;
        let tip = git(&tree, &["rev-parse", "HEAD"]).await?;
        db.tasks()
            .finish(&task.id, "completed", serde_json::json!({}))?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as i64;
        // A completed but unread result protects edits and caches, including
        // when a user archives the Topic before reading it.
        sweep(&db, &trees, &root, now + DAY_MS, 120).await?;
        assert!(tree.join("node_modules/.package-lock.json").exists());
        db.topics().set_archived(&topic.id, true)?;
        sweep(&db, &trees, &root, now + DAY_MS, 0).await?;
        assert!(tree.join("node_modules/.package-lock.json").exists());
        read_result(&db, &task.id)?;
        db.topics().set_archived(&topic.id, false)?;
        sweep(&db, &trees, &root, now + DAY_MS, 0).await?;
        assert!(tree.exists());
        let mut cache = super::super::DiskCache::default();
        let measured = cache.usage(&db, &root, true, |_, _| Ok(()))?;
        assert_eq!(measured.count, 1);
        assert_eq!(measured.topics[0].id, topic.id);
        assert_eq!(measured.topics[0].bytes, measured.bytes);
        assert!(measured.bytes > 0);
        let reused = cache.usage(&db, &root, true, |_, entries| {
            assert_eq!(entries, 0);
            Ok(())
        })?;
        assert_eq!(reused.bytes, measured.bytes);
        cache.usage(&db, &root, false, |_, entries| {
            assert!(entries > 0);
            Ok(())
        })?;
        db.topics().set_archived(&topic.id, true)?;
        sweep(&db, &trees, &root, now + 1000, 0).await?;
        assert!(!tree.exists());
        let empty = cache.usage(&db, &root, true, |_, _| Ok(()))?;
        assert_eq!((empty.count, empty.bytes), (0, 0));
        assert!(empty.topics.is_empty());
        assert!(git(&repo, &["stash", "list"]).await?.is_empty());
        let fresh = Worktrees::default();
        // Simulate losing the branch after removal. Never silently branch
        // from the project tip, and leave the saved edits available for retry.
        let name = branch(&tree)?;
        let reference = format!("refs/heads/{name}");
        let snapshot_ref = snapshot::reference(&name);
        let saved = git(&repo, &["rev-parse", &snapshot_ref]).await?;
        git(&repo, &["update-ref", "-d", &reference, &tip]).await?;
        assert!(fresh
            .prepare_agent(repo_s, &tree, false, None, true)
            .await
            .is_err());
        assert!(fresh.preview_dir(repo_s, &tree).await.is_err());
        assert!(!tree.exists());
        assert_eq!(git(&repo, &["rev-parse", &snapshot_ref]).await?, saved);
        git(&repo, &["update-ref", &reference, &tip, ""]).await?;
        drop(fresh.preview_dir(repo_s, &tree).await?);
        assert_eq!(status(&tree).await?, old_status);
        assert_eq!(git(&tree, &["rev-parse", "HEAD"]).await?, tip);
        assert_eq!(git(&tree, &["show", ":readme"]).await?, "staged");
        assert_eq!(fs::read_to_string(tree.join("readme"))?, "unstaged");
        assert_eq!(fs::read(tree.join("new 中文.bin"))?, [0, 1, 2, 255]);
        assert!(!tree.join("delete").exists());
        assert!(!tree.join("node_modules").exists());
        assert!(git(&repo, &["for-each-ref", "refs/cala/snapshots"])
            .await?
            .is_empty());

        // Crash after publishing the restored tree but before clearing the ref.
        // Different edits must survive even if the status letters didn't change.
        git(&repo, &["update-ref", &snapshot_ref, &saved, ""]).await?;
        fs::write(tree.join("readme"), "newer")?;
        assert!(!collect(&db, &fresh, &topic.id, &tree, now + DAY_MS).await?);
        assert_eq!(git(&repo, &["rev-parse", &snapshot_ref]).await?, saved);
        assert_eq!(fs::read_to_string(tree.join("readme"))?, "newer");
        fs::write(tree.join("readme"), "unstaged")?;
        assert!(collect(&db, &fresh, &topic.id, &tree, now + DAY_MS).await?);
        drop(fresh.preview_dir(repo_s, &tree).await?);
        assert_eq!(status(&tree).await?, old_status);
        Ok(())
    }
}
