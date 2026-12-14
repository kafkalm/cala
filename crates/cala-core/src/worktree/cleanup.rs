use super::{branch, git, Worktrees};
use crate::{sqlite::Db, App};
use anyhow::{Context, Result};
use rusqlite::OptionalExtension;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const DAY_MS: i64 = 86_400_000;

fn candidate(db: &Db, id: &str, cutoff: i64) -> Result<Option<String>> {
    let c = db.0.lock().unwrap();
    Ok(c.query_row("SELECT p.workdir FROM topics o JOIN topic_states s ON s.id=o.id
        JOIN projects p ON p.id=o.project_id
        WHERE o.id=?1 AND o.worktree AND NOT EXISTS(SELECT 1 FROM races r WHERE r.topic=o.id AND r.decision IS NULL) AND s.status IN ('done','archived')
        AND NOT EXISTS (SELECT 1 FROM tasks t WHERE t.topic_id=o.id AND t.status NOT IN ('completed','failed','interrupted'))
        AND o.worktree_activity_at <= ?2",rusqlite::params![id,cutoff],|r|r.get(0)).optional()?)
}

async fn collect(db: &Db, worktrees: &Worktrees, tree: &Path, cutoff: i64) -> Result<bool> {
    let id = tree
        .file_name()
        .and_then(|s| s.to_str())
        .context("Invalid Topic worktree name")?;
    let race_topic: Option<String> = if id.starts_with("race-") {
        db.0.lock().unwrap().query_row(
            "SELECT r.topic FROM racers x JOIN races r ON r.id=x.race WHERE x.tree=? AND r.decision IS NOT NULL",
            [tree.to_string_lossy()],|row|row.get(0)).optional()?
    } else {
        None
    };
    let id = race_topic.as_deref().unwrap_or(id);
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
    let top = git(tree, &["rev-parse", "--show-toplevel"]).await?;
    if Path::new(&top).canonicalize()? != tree.canonicalize()? {
        return Ok(false);
    }
    let reference = format!("refs/heads/{}", branch(tree)?);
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
            &format!("--since=@{}", cutoff / 1000),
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
    if git(tree, &["ls-files", "-v"]).await?.lines().any(|line| {
        line.starts_with('S') || line.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
    }) {
        return Ok(false);
    }
    if !git(
        tree,
        &[
            "status",
            "--porcelain=v1",
            "--untracked-files=normal",
            "--ignored",
            "--ignore-submodules=none",
        ],
    )
    .await?
    .is_empty()
    {
        return Ok(false);
    }
    // A turn claimed during the Git checks wins. A later claimant waits on this
    // gate and restores the retained branch before it starts its native process.
    if candidate(db, id, cutoff)?.as_deref() != Some(project.as_str()) {
        return Ok(false);
    }
    git(
        Path::new(&project),
        &["worktree", "remove", "--", tree.to_str().unwrap()],
    )
    .await?;
    *generation += 1;
    Ok(true)
}

async fn sweep(db: &Db, worktrees: &Worktrees, root: PathBuf, cutoff: i64) -> Result<()> {
    if !super::git_available().await? {
        return Ok(());
    }
    // Visit only Cala-owned paths, including Topics created under previous roots.
    let paths = {
        let conn = db.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id,worktree_root FROM topics WHERE worktree AND worktree_activity_at <= ?",
        )?;
        let rows = stmt.query_map([cutoff], |r| {
            let custom: Option<String> = r.get(1)?;
            Ok(custom
                .map(PathBuf::from)
                .unwrap_or_else(|| root.clone())
                .join(r.get::<_, String>(0)?))
        })?;
        let mut paths = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut races=conn.prepare("SELECT x.tree FROM racers x JOIN races r ON x.race=r.id JOIN topics t ON t.id=r.topic WHERE r.decision IS NOT NULL AND t.worktree_activity_at<=?")?;
        for path in races.query_map([cutoff], |r| r.get::<_, String>(0))? {
            paths.push(PathBuf::from(path?));
        }
        paths
    };
    for path in paths {
        if tokio::fs::symlink_metadata(&path)
            .await
            .is_ok_and(|m| m.is_dir())
        {
            if let Err(e) = collect(db, worktrees, &path, cutoff).await {
                eprintln!("Worktree cleanup {}: {e}", path.display());
            }
        }
    }
    Ok(())
}

pub async fn run_cleanup(app: Arc<App>) {
    let mut interval = tokio::time::interval(Duration::from_secs(3600));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut shutdown = app.shutdown.subscribe();
    loop {
        tokio::select! {
            _=shutdown.wait_for(|v|*v)=>return,
            _=interval.tick()=>{}
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64;
        let cutoff = now - i64::from(app.worktree_retention_days.get()) * DAY_MS;
        if let Err(e) = sweep(&app.db, &app.worktrees, app.data.join("worktrees"), cutoff).await {
            eprintln!("Worktree cleanup: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topic::NewTopic;
    use std::fs;

    #[tokio::test]
    async fn only_idle_clean_trees_retire_and_reopen_on_the_saved_branch() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let repo = dir.path().join("repo");
        fs::create_dir(&repo)?;
        assert!(super::super::validate_project(&repo).await.is_err());
        git(&repo, &["init"]).await?;
        assert!(super::super::validate_project(&repo).await.is_err());
        git(&repo, &["config", "user.email", "fixture@example.invalid"]).await?;
        git(&repo, &["config", "user.name", "Fixture"]).await?;
        fs::write(repo.join(".gitignore"), "private.txt\n")?;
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
        assert_eq!(tree, custom.join(&topic.id));
        let trees = Worktrees::default();
        let repo_s = repo.to_str().unwrap();
        let (_, opened) = trees.prepare(repo_s, &tree, false).await?;
        let task = db
            .tasks()
            .task(&topic.id, "T", "Work", "ask_for_approval")?;
        db.tasks().claim(&task.id, None, false)?;
        db.tasks()
            .finish(&task.id, "completed", serde_json::json!({}))?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as i64;
        let later = now + DAY_MS;
        assert!(!collect(&db, &trees, &tree, now - 7 * DAY_MS).await?);
        db.0.lock().unwrap().execute(
            "UPDATE topics SET worktree_activity_at=1 WHERE id=?",
            [&topic.id],
        )?;
        // A recent manual commit keeps an otherwise stale Topic alive.
        fs::write(tree.join("tracked"), "topic")?;
        git(&tree, &["commit", "-am", "topic change"]).await?;
        let tip = git(&tree, &["rev-parse", "HEAD"]).await?;
        assert!(!collect(&db, &trees, &tree, now - 7 * DAY_MS).await?);
        for file in ["private.txt", "untracked.txt", "tracked"] {
            fs::write(tree.join(file), "local")?;
            assert!(!collect(&db, &trees, &tree, later).await?);
            assert_eq!(fs::read_to_string(tree.join(file))?, "local");
            if file == "tracked" {
                git(&tree, &["restore", file]).await?;
            } else {
                fs::remove_file(tree.join(file))?;
            }
        }
        let archived = db.topics().set_archived(&topic.id, true)?.unwrap();
        assert!(
            !collect(
                &db,
                &trees,
                &tree,
                archived["archived_at"].as_i64().unwrap() - 1
            )
            .await?
        );
        let first = trees.pin_terminal(&tree);
        let second = trees.pin_terminal(&tree);
        drop(first);
        assert!(!collect(&db, &trees, &tree, later).await?);
        drop(second);
        // Queue cleanup behind the checkout lock, then let a Task claim the directory.
        let gate = trees.gate(&tree);
        let lock = gate.lock().await;
        let cleanup = collect(&db, &trees, &tree, later);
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
            assert!(!collect(&db, &trees, &tree, later).await?);
        }
        db.0.lock()
            .unwrap()
            .execute("UPDATE tasks SET status='completed' WHERE id=?", [&task.id])?;
        // A user lock and an unfinished Git operation each prevent retirement.
        git(&repo, &["worktree", "lock", tree.to_str().unwrap()]).await?;
        assert!(!collect(&db, &trees, &tree, later).await?);
        git(&repo, &["worktree", "unlock", tree.to_str().unwrap()]).await?;
        let gitdir = PathBuf::from(git(&tree, &["rev-parse", "--absolute-git-dir"]).await?);
        fs::write(gitdir.join("MERGE_HEAD"), &tip)?;
        assert!(!collect(&db, &trees, &tree, later).await?);
        fs::remove_file(gitdir.join("MERGE_HEAD"))?;
        fs::write(tree.join("tracked"), "staged")?;
        git(&tree, &["add", "tracked"]).await?;
        assert!(!collect(&db, &trees, &tree, later).await?);
        git(&tree, &["restore", "--staged", "--worktree", "tracked"]).await?;
        git(&tree, &["switch", "-c", "manual"]).await?;
        assert!(opened.retired().await.is_err());
        assert!(trees.prepare(repo_s, &tree, false).await.is_err());
        assert_eq!(git(&tree, &["branch", "--show-current"]).await?, "manual");
        git(&tree, &["switch", "--detach"]).await?;
        assert!(opened.retired().await.is_err());
        assert!(trees.prepare(repo_s, &tree, false).await.is_err());
        assert!(!collect(&db, &trees, &tree, later).await?);
        git(&tree, &["switch", &branch(&tree)?]).await?;
        sweep(&db, &trees, dir.path().join("worktrees"), later).await?;
        assert!(!tree.exists());
        assert!(opened.retired().await?);
        assert_eq!(git(&repo, &["rev-parse", &branch(&tree)?]).await?, tip);
        fs::write(repo.join("tracked"), "main ahead")?;
        git(&repo, &["commit", "-am", "main change"]).await?;
        let (preview, hold) = trees.preview_dir(repo_s, &tree).await?;
        assert_eq!(fs::read_to_string(preview.join("tracked"))?, "topic");
        drop(hold);
        let (_, restored) = trees.prepare(repo_s, &tree, false).await?;
        assert!(!restored.retired().await?);
        assert_eq!(git(&tree, &["rev-parse", "HEAD"]).await?, tip);
        assert_eq!(fs::read_to_string(tree.join("tracked"))?, "topic");
        Ok(())
    }
}
