// The ordinary collector retires the checkout first. Only an absent, cleanly
// retired Topic branch can expire, including one retired in an earlier sweep.
use super::{branch, candidate, git, landed::Mainline, snapshot, Db, Worktrees, DAY_MS};
use crate::worktree::{tree_key, usage::Managed};
use anyhow::{ensure, Context, Result};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy)]
struct Policy {
    now: i64,
    days: i64,
    preview: bool,
}
impl Policy {
    fn cutoff(self) -> i64 {
        self.now - self.days * DAY_MS
    }
}

#[derive(PartialEq)]
struct Owner {
    repo: PathBuf,
    base: String,
}

fn owner(db: &Db, tree: &Managed, cutoff: i64) -> Result<Option<Owner>> {
    let Some(repo) = candidate(db, &tree.id, cutoff)? else {
        return Ok(None);
    };
    let c = db.0.lock().unwrap();
    let mut q = c.prepare_cached(
        "SELECT b.oid,coalesce(o.worktree_path,o.id),e.worktree
         FROM topics o JOIN projects p ON p.id=o.project_id JOIN topic_git_base b ON b.topic_id=o.id
         JOIN tasks t ON t.topic_id=o.id JOIN task_execution e ON e.task_id=t.id
         WHERE o.id=? AND p.workdir=?
         AND e.worktree IS NOT NULL
         AND NOT EXISTS(SELECT 1 FROM expired_worktrees w WHERE w.topic_id=o.id)
         AND NOT EXISTS(SELECT 1 FROM tasks x JOIN recoverable_sessions d ON d.task_id=x.id WHERE x.topic_id=o.id)
         AND NOT EXISTS(SELECT 1 FROM schedules s WHERE s.enabled AND
             (s.owner_topic=o.id OR s.target_topic=o.id OR EXISTS(
                 SELECT 1 FROM tasks x WHERE x.topic_id=o.id AND x.id IN (s.task,s.target_task))))")?;
    let mut rows = q.query(params![tree.id, repo])?;
    while let Some(row) = rows.next()? {
        // A topic can also own race, fork and explicit-base branches. Only
        // the original checkout has a topic_git_base and a restart path.
        if tree.path.ends_with(row.get_ref(1)?.as_str()?)
            && tree_key(Path::new(row.get_ref(2)?.as_str()?)) == tree.path
        {
            return Ok(Some(Owner {
                repo: repo.into(),
                base: row.get(0)?,
            }));
        }
    }
    Ok(None)
}

fn absent(path: &Path) -> bool {
    path.symlink_metadata()
        .is_err_and(|err| err.kind() == std::io::ErrorKind::NotFound)
}

async fn retained(repo: &Path, name: &str) -> Result<Option<String>> {
    let reference = format!("refs/heads/{name}");
    let refs = git(
        repo,
        &[
            "for-each-ref",
            "--format=%(refname)%09%(objectname)%09%(symref)%09%(worktreepath)",
            &reference,
            &snapshot::reference(name),
        ],
    )
    .await?;
    // A snapshot, symbolic branch or another checkout must survive.
    Ok(refs
        .strip_prefix(&format!("{reference}\t"))
        .and_then(|s| s.strip_suffix("\t\t"))
        .filter(|s| !s.contains(['\n', '\t']))
        .map(str::to_owned))
}

async fn original_branch(
    repo: &Path,
    name: &str,
    head: &str,
    base: &str,
    cutoff: i64,
) -> Result<bool> {
    let reference = format!("refs/heads/{name}");
    let log = git(
        repo,
        &[
            "reflog",
            "show",
            "--date=unix",
            "--format=%H%x09%gD%x09%gs",
            &reference,
        ],
    )
    .await?;
    let Some((latest, rest)) = log.lines().next().and_then(|s| s.split_once('\t')) else {
        return Ok(false);
    };
    // A manual commit, reset or a newly reused name starts a new clock.
    let when = rest
        .split_once("@{")
        .and_then(|(_, s)| s.split_once('}'))
        .and_then(|(s, _)| s.parse::<i64>().ok());
    Ok(latest == head
        && when.is_some_and(|s| s <= cutoff / 1000)
        && log.lines().last().is_some_and(|s| {
            s.starts_with(&format!("{base}\t")) && s.contains("\tbranch: Created from ")
        }))
}

pub(super) async fn sweep(
    db: &Db,
    trees: &Worktrees,
    paths: &[Managed],
    now: i64,
    preview_days: Option<i64>,
    decisions: &mut Vec<Value>,
) -> Result<()> {
    let days = match preview_days {
        Some(days) => days,
        None => db.0.lock().unwrap().query_row(
            "SELECT merged_branch_expiry_days FROM worktree_settings",
            [],
            |r| r.get(0),
        )?,
    };
    if days == 0 {
        return Ok(());
    }
    let policy = Policy {
        now,
        days,
        preview: preview_days.is_some(),
    };
    let cutoff = policy.cutoff();
    let mut targets = HashMap::new();
    for tree in paths
        .iter()
        .filter(|t| t.activity.is_some_and(|at| at <= cutoff))
    {
        if !absent(&tree.path) {
            continue;
        }
        let Some(original) = owner(db, tree, cutoff)? else {
            continue;
        };
        let name = branch(&tree.path)?;
        let mut row = json!({"topic":tree.id,"worktree":tree.path.file_name().and_then(|s|s.to_str()),
            "branch":name,"last_activity":tree.activity,"checked_at":now,"mode":if policy.preview {"preview"} else {"delete"}, "days":days});
        let result = check(db, trees, tree, policy, &original, &mut targets, &mut row).await;
        row["reason"] = json!(result.unwrap_or_else(|err| {
            eprintln!("Branch expiry {name}: {err}");
            "expiry_failed"
        }));
        decisions.push(row);
    }
    Ok(())
}

async fn check(
    db: &Db,
    trees: &Worktrees,
    tree: &Managed,
    policy: Policy,
    original: &Owner,
    targets: &mut HashMap<String, Option<Mainline>>,
    row: &mut Value,
) -> Result<&'static str> {
    let cutoff = policy.cutoff();
    let name = branch(&tree.path)?;
    let repo = &original.repo;
    let Some(head) = retained(repo, &name).await? else {
        return Ok("branch_protected");
    };
    row["oid"] = json!(head);
    if !original_branch(repo, &name, &head, &original.base, cutoff).await? {
        return Ok("branch_protected");
    }
    let common = git(
        repo,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .await?;
    let target = match targets.entry(common) {
        std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
        std::collections::hash_map::Entry::Vacant(e) => e.insert(Mainline::fetch(repo).await.ok()),
    };
    let Some(target) = target else {
        return Ok("remote_unavailable");
    };
    if name == target.name {
        return Ok("branch_protected");
    }
    row["target"] = json!(target.name);
    let Some(proof) = target.evidence(repo, &head).await? else {
        return Ok("unmerged");
    };
    row["evidence"] = json!(proof);
    // Remote I/O happens outside the gate. Re-read ownership and the
    // actual ref immediately before the compare-and-delete.
    let _guard = trees.gate(&tree.path).lock_owned().await;
    if !absent(&tree.path)
        || !trees.occupants(&tree.path).is_empty()
        || trees
            .terminals
            .lock()
            .unwrap()
            .get(&tree.path)
            .and_then(std::sync::Weak::upgrade)
            .is_some()
        || retained(repo, &name).await?.as_ref() != Some(&head)
        || !original_branch(repo, &name, &head, &original.base, cutoff).await?
        || owner(db, tree, cutoff)?.as_ref() != Some(original)
    {
        return Ok("branch_changed");
    }
    if policy.preview {
        return Ok("would_expire");
    }
    // Write ahead so a crash immediately after deleting the ref cannot
    // turn a deliberate expiry into a missing-branch error on resume.
    // The user may have switched to Never or extended the deadline during fetch.
    if db.0.lock().unwrap().execute(
        "INSERT INTO expired_worktrees(topic_id,tree,head,expired_at)
         SELECT ?,?,?,? FROM worktree_settings WHERE merged_branch_expiry_days=?",
        params![tree.id, tree.path.to_str(), head, policy.now, policy.days],
    )? == 0
    {
        return Ok("policy_changed");
    }
    if let Err(e) = delete_if_unchanged(repo, &name, &head).await {
        db.0.lock()
            .unwrap()
            .execute("DELETE FROM expired_worktrees WHERE topic_id=?", [&tree.id])?;
        return Err(e);
    }
    Ok("expired")
}

async fn delete_if_unchanged(repo: &Path, name: &str, head: &str) -> Result<()> {
    git(
        repo,
        &[
            "update-ref",
            "--no-deref",
            "-d",
            &format!("refs/heads/{name}"),
            head,
        ],
    )
    .await?;
    Ok(())
}

impl Worktrees {
    pub(crate) async fn reopen_expired(
        &self,
        db: &Db,
        topic: &str,
        project: &Path,
        tree: &Path,
    ) -> Result<()> {
        let key = tree_key(tree);
        let _guard = self.gate(&key).lock_owned().await;
        let saved: Option<(String, String)> =
            db.0.lock()
                .unwrap()
                .query_row(
                    "SELECT head,oid FROM expired_worktrees JOIN topic_git_base USING(topic_id)
                     WHERE topic_id=? AND tree=?",
                    params![topic, key.to_str()],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
        let Some((old, base)) = saved else {
            return Ok(());
        };
        let name = branch(tree)?;
        let reference = format!("refs/heads/{name}");
        let existing = git(
            project,
            &["for-each-ref", "--format=%(objectname)", &reference],
        )
        .await?;
        if existing.is_empty() {
            ensure!(absent(tree), "Expired worktree path is already in use");
            let target = Mainline::fetch(project)
                .await
                .context("Fetching default branch for expired worktree")?;
            ensure!(target.name != name, "Worktree branch is the default branch");
            // Persist the restart point before creating the ref. A crash on
            // either side of branch creation can then resume the same checkout.
            db.0.lock().unwrap().execute(
                "UPDATE topic_git_base SET oid=? WHERE topic_id=?",
                params![target.tip, topic],
            )?;
            git(project, &["branch", "--no-track", &name, &target.tip]).await?;
        } else {
            // Interrupted before deletion or after creating the new branch.
            ensure!(
                existing == old || existing == base,
                "Expired worktree branch name is already in use"
            );
        }
        db.0.lock()
            .unwrap()
            .execute("DELETE FROM expired_worktrees WHERE topic_id=?", [topic])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    #[tokio::test]
    async fn ordinary_retirement_then_preview_expiry_and_continue_from_fresh_default() -> Result<()>
    {
        let dir = tempfile::tempdir()?;
        let root = dir.path().canonicalize()?;
        let repo = root.join("project");
        let remote = root.join("remote");
        git(&root, &["init", "-b", "trunk", "remote"]).await?;
        git(&remote, &["config", "user.email", "test@example.invalid"]).await?;
        git(&remote, &["config", "user.name", "Test"]).await?;
        git(&remote, &["commit", "--allow-empty", "-m", "base"]).await?;
        git(&root, &["clone", "remote", "project"]).await?;
        git(&repo, &["config", "user.email", "test@example.invalid"]).await?;
        git(&repo, &["config", "user.name", "Test"]).await?;
        let db = Db::open(&root.join("db"), &root)?;
        let project = db.projects().project("work", &repo)?;
        let topic = db.topics().topic(&project.id, "topic")?;
        let tree = db.topics().worktree(&topic.id, &root)?.unwrap();
        let name = branch(&tree)?;
        let trees = Worktrees::default();
        let (_, checkout) = trees
            .prepare(repo.to_str().unwrap(), &tree, false, None)
            .await?;
        let base = checkout.initial_head.clone().unwrap();
        db.save_git_base(&topic.id, &base)?;
        drop(checkout);
        let task = db
            .tasks()
            .task(&topic.id, "T", "Work", "ask_for_approval")?;
        db.0.lock().unwrap().execute(
            "UPDATE task_execution SET worktree=? WHERE task_id=?",
            params![tree.to_str(), task.id],
        )?;
        db.tasks().claim(&task.id, None, false)?;
        db.tasks().finish(&task.id, "completed", json!({}))?;
        db.0.lock()
            .unwrap()
            .execute("UPDATE tasks SET unread_event=NULL WHERE id=?", [&task.id])?;
        fs::write(tree.join("merged"), "topic change")?;
        git(&tree, &["add", "merged"]).await?;
        git(&tree, &["commit", "-m", "work"]).await?;
        let head = git(&tree, &["rev-parse", "HEAD"]).await?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as i64;
        let expiry = |days: i64| -> Result<()> {
            db.0.lock().unwrap().execute(
                "UPDATE worktree_settings SET merged_branch_expiry_days=?",
                [days],
            )?;
            Ok(())
        };
        let scan = async |days: i64| -> Result<Value> {
            super::super::sweep(&db, &trees, &root.join("worktrees"), now + days * DAY_MS).await?;
            let rows = trees.last_cleanup.lock().unwrap();
            Ok(rows
                .iter()
                .find(|r| r["mode"].is_string())
                .cloned()
                .unwrap_or(Value::Null))
        };
        expiry(0)?;
        assert!(scan(8).await?.is_null());
        assert!(!tree.exists());
        assert_eq!(retained(&repo, &name).await?, Some(head.clone()));
        expiry(7)?;
        assert!(scan(6).await?.is_null());
        assert_eq!(scan(8).await?["reason"], "unmerged");
        git(&remote, &["fetch", "../project", &name]).await?;
        git(&remote, &["merge", "--ff-only", "FETCH_HEAD"]).await?;
        expiry(0)?;
        assert!(scan(90).await?.is_null());
        let mut preview = vec![];
        let paths = crate::worktree::usage::managed(&db, &root.join("worktrees"))?;
        super::sweep(&db, &trees, &paths, now + 8 * DAY_MS, Some(7), &mut preview).await?;
        let preview = &preview[0];
        assert_eq!(preview["reason"], "would_expire");
        assert_eq!(preview["evidence"], "ancestor");
        expiry(30)?;
        assert!(scan(29).await?.is_null());
        expiry(14)?;
        assert!(scan(13).await?.is_null());
        expiry(3)?;
        assert!(scan(2).await?.is_null());
        // The ref moved while merge evidence was being obtained. A stale
        // expected SHA must not delete even an otherwise removable branch.
        assert!(delete_if_unchanged(&repo, &name, &base).await.is_err());
        assert_eq!(retained(&repo, &name).await?, Some(head.clone()));
        assert!(!original_branch(&repo, &name, &head, &base, now - DAY_MS).await?);
        db.0.lock().unwrap().execute(
            "INSERT INTO schedules(id,name,prompt,zone,time,days,settings,enabled,next_at,updated_at,target_task)
             VALUES('test','schedule','test','UTC','09:00','[]','{}',1,1,1,?)", [&task.id])?;
        assert!(scan(8).await?.is_null());
        db.0.lock()
            .unwrap()
            .execute("DELETE FROM schedules WHERE id='test'", [])?;
        db.0.lock().unwrap().execute(
            "INSERT INTO session_trash(task_id,was_entry) VALUES(?,0)",
            [&task.id],
        )?;
        assert!(scan(8).await?.is_null());
        db.0.lock()
            .unwrap()
            .execute("DELETE FROM session_trash WHERE task_id=?", [&task.id])?;
        let saved = snapshot::reference(&name);
        git(&repo, &["update-ref", &saved, &head]).await?;
        assert_eq!(scan(8).await?["reason"], "branch_protected");
        git(&repo, &["update-ref", "-d", &saved]).await?;
        git(&repo, &["worktree", "add", "../elsewhere", &name]).await?;
        assert_eq!(scan(8).await?["reason"], "branch_protected");
        git(&repo, &["worktree", "remove", "../elsewhere"]).await?;
        git(&repo, &["remote", "set-url", "origin", "../missing"]).await?;
        assert_eq!(scan(8).await?["reason"], "remote_unavailable");
        assert_eq!(retained(&repo, &name).await?, Some(head.clone()));
        git(&repo, &["remote", "set-url", "origin", "../remote"]).await?;
        assert_eq!(scan(4).await?["reason"], "expired");
        assert!(scan(9).await?.is_null());
        assert_eq!(retained(&repo, &name).await?, None);
        assert_eq!(git(&repo, &["rev-parse", "HEAD"]).await?, base);
        assert_eq!(git(&remote, &["rev-parse", "HEAD"]).await?, head);
        assert!(db.tasks().get_task(&task.id).is_ok());
        let fresh = Worktrees::default();
        assert!(fresh
            .existing_dir(repo.to_str().unwrap(), &tree)
            .await?
            .is_none());
        git(&remote, &["commit", "--allow-empty", "-m", "later"]).await?;
        let new = git(&remote, &["rev-parse", "HEAD"]).await?;
        fresh.reopen_expired(&db, &topic.id, &repo, &tree).await?;
        let _opened = fresh
            .prepare_agent(repo.to_str().unwrap(), &tree, false, None, true)
            .await?;
        assert_eq!(git(&tree, &["rev-parse", "HEAD"]).await?, new);
        assert_eq!(
            crate::worktree::branch_base(&db, &repo, &topic.id, None).await?,
            new
        );
        Ok(())
    }
}
