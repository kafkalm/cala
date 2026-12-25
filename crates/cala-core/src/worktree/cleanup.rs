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
        AND NOT EXISTS (SELECT 1 FROM tasks t WHERE t.topic_id=o.id AND t.status NOT IN ('completed','failed','interrupted'))
        AND NOT EXISTS (SELECT 1 FROM tasks t WHERE t.topic_id=o.id AND t.unread_event IS NOT NULL
            AND NOT EXISTS (SELECT 1 FROM inactive_racers i WHERE i.id=t.id)
            AND NOT EXISTS (SELECT 1 FROM delegations d WHERE d.task_id=t.id AND d.rework=0)
            AND NOT EXISTS (SELECT 1 FROM events WHERE kind='session.child' AND json_extract(payload,'$.task_id')=+t.id))
        AND NOT EXISTS (SELECT 1 FROM bot_watches w WHERE w.topic=o.id AND w.unread)
        AND o.worktree_activity_at <= ?2",rusqlite::params![id,cutoff],|r|r.get(0)).optional()?)
}

// Git ignores secrets, local data and build products alike. Only discard
// ignored directories that the producing tool identifies as caches.
fn cache(path: &Path) -> bool {
    match path.file_name().and_then(|name| name.to_str()) {
        Some("node_modules") => [".package-lock.json", ".modules.yaml", ".yarn-state.yml"]
            .iter()
            .any(|name| path.join(name).is_file()),
        Some("target") => std::fs::read_to_string(path.join("CACHEDIR.TAG"))
            .is_ok_and(|data| data.starts_with("Signature: 8a477f597d28d172789f06886806bc55")),
        _ => false,
    }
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

async fn collect(
    db: &Db,
    worktrees: &Worktrees,
    id: &str,
    tree: &Path,
    cutoff: i64,
) -> Result<bool> {
    let Some(project) = candidate(db, id, cutoff)? else {
        return Ok(false);
    };
    let gate = worktrees.gate(tree);
    let mut generation = gate.lock().await;
    if worktrees
        .terminals
        .lock()
        .unwrap()
        .get(tree)
        .and_then(std::sync::Weak::upgrade)
        .is_some()
    {
        return Ok(false);
    }
    let repo = Path::new(&project);
    super::checkout_dir(repo, tree).await?;
    let name = branch(tree)?;
    let reference = format!("refs/heads/{name}");
    if git(tree, &["rev-parse", "--symbolic-full-name", "HEAD"]).await? != reference {
        return Ok(false);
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
        return Ok(false);
    }

    let gitdir = PathBuf::from(git(tree, &["rev-parse", "--absolute-git-dir"]).await?);
    for state in [
        "locked",
        "index.lock",
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "rebase-merge",
        "rebase-apply",
        "sequencer",
        "BISECT_START",
    ] {
        if gitdir.join(state).try_exists()? {
            return Ok(false);
        }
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
        return Ok(false);
    }
    let before = status(tree).await?;
    let mut caches = Vec::new();
    let mut keep = false;
    let mut dirty = false;
    for item in before.split_terminator('\0') {
        if let Some(file) = item.strip_prefix("!! ") {
            if file.ends_with('/') && cache(&tree.join(file)) {
                caches.push(file);
            } else {
                keep = true;
            }
        } else {
            // Local edits made in an editor don't update the Topic or Git reflog.
            let file = tree.join(&item[3..]);
            match file.symlink_metadata() {
                Ok(meta)
                    if meta
                        .modified()?
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis()
                        > cutoff as u128 =>
                {
                    return Ok(false)
                }
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
            dirty = true;
        }
    }
    if keep {
        // Preserve unknown ignored files in place. Git also preserves any
        // tracked files and nested repositories in a cache directory.
        if !caches.is_empty() && candidate(db, id, cutoff)?.as_deref() == Some(project.as_str()) {
            let mut args = vec!["--literal-pathspecs", "clean", "-fdX", "--"];
            args.extend(caches);
            git(tree, &args).await?;
        }
        return Ok(false);
    }
    let saved = if dirty {
        Some(snapshot::create(tree).await?)
    } else {
        None
    };
    // A claim made during snapshotting wins. Later claims wait on the gate.
    if status(tree).await? != before
        || git(tree, &["symbolic-ref", "HEAD"]).await? != reference
        || candidate(db, id, cutoff)?.as_deref() != Some(project.as_str())
    {
        return Ok(false);
    }
    let path = tree.to_str().unwrap();
    if let Some(saved) = saved {
        // Never overwrite an earlier recovery point if removal was interrupted.
        git(
            repo,
            &["update-ref", &snapshot::reference(&name), &saved, ""],
        )
        .await?;
        git(repo, &["worktree", "remove", "--force", "--", path]).await?;
    } else {
        git(repo, &["worktree", "remove", "--", path]).await?;
    }
    *generation += 1;
    Ok(true)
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
    let mut paths = super::usage::managed(db, root)?;
    paths.sort_unstable_by_key(|tree| (!tree.archived, tree.activity));
    for tree in paths {
        let Some(activity) = tree.activity else {
            continue;
        };
        let Some(earliest) = cutoff(now, policy, tree.archived, true) else {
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
        let regular = cutoff(now, policy, tree.archived, false).unwrap();
        let limit = if activity <= regular {
            regular
        } else if fs2::available_space(&tree.path).is_ok_and(|free| free < 10 * 1024 * 1024 * 1024)
        {
            earliest
        } else {
            continue;
        };
        if let Err(e) = collect(db, worktrees, &tree.id, &tree.path, limit).await {
            eprintln!("Worktree cleanup {}: {e}", tree.path.display());
        }
    }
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
        db.tasks().claim(&task.id, Some("continue"), false)?;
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
        assert!(!opened.retired().await?);
        trees.prepare(repo_s, &tree, false, None).await?;
        assert!(!collect(&db, &trees, &topic.id, &tree, later).await?);
        assert_eq!(git(&tree, &["branch", "--show-current"]).await?, "manual");
        git(&tree, &["switch", "--detach"]).await?;
        assert!(!opened.retired().await?);
        trees.prepare(repo_s, &tree, false, None).await?;
        assert!(!collect(&db, &trees, &topic.id, &tree, later).await?);
        git(&tree, &["switch", &branch(&tree)?]).await?;
        sweep(&db, &trees, &dir.path().join("worktrees"), later, 120).await?;
        assert!(!tree.exists());
        assert!(opened.retired().await?);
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
        let measured = super::super::usage(&db, &root, |_| {})?;
        assert_eq!(measured.count, 1);
        assert_eq!(measured.topics[0].id, topic.id);
        assert_eq!(measured.topics[0].bytes, measured.bytes);
        assert!(measured.bytes > 0);
        db.topics().set_archived(&topic.id, true)?;
        sweep(&db, &trees, &root, now + 1000, 0).await?;
        assert!(!tree.exists());
        let empty = super::super::usage(&db, &root, |_| {})?;
        assert_eq!((empty.count, empty.bytes), (0, 0));
        assert!(empty.topics.is_empty());
        assert!(git(&repo, &["stash", "list"]).await?.is_empty());
        let fresh = Worktrees::default();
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
        Ok(())
    }
}
