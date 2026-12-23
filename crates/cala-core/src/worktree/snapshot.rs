// Keep the branch and the user's stash untouched. The snapshot is a Git commit
// whose tree holds the files, with HEAD and the staged version as its parents.
use super::git;
use anyhow::{ensure, Context, Result};
use std::path::Path;

pub(super) fn reference(branch: &str) -> String {
    format!("refs/cala/snapshots/{branch}")
}

async fn commit(dir: &Path, tree: &str, parents: &[&str]) -> Result<String> {
    let mut args = vec![
        "-c",
        "user.name=Cala",
        "-c",
        "user.email=cala@localhost",
        "commit-tree",
        tree,
        "-m",
        "Cala worktree snapshot",
    ];
    for parent in parents {
        args.extend(["-p", parent]);
    }
    git(dir, &args).await
}

async fn files(dir: &Path, staged: &str) -> Result<String> {
    let tmp = tempfile::tempdir()?;
    let index = tmp.path().join("index");
    super::indexed_git(dir, &["read-tree", staged], Some(&index)).await?;
    super::indexed_git(dir, &["add", "--all", ":/"], Some(&index)).await?;
    super::indexed_git(dir, &["write-tree"], Some(&index)).await
}

pub(super) async fn create(dir: &Path) -> Result<String> {
    let head = git(dir, &["rev-parse", "HEAD"]).await?;
    let staged = git(dir, &["write-tree"]).await?;
    let working = files(dir, &staged).await?;
    ensure!(
        !git(dir, &["ls-tree", "-r", &working])
            .await?
            .lines()
            .any(|item| item.starts_with("160000 ")),
        "Nested repository"
    );
    let index = commit(dir, &staged, &[&head]).await?;
    let snapshot = commit(dir, &working, &[&head, &index]).await?;
    ensure!(
        git(dir, &["rev-parse", "HEAD"]).await? == head
            && git(dir, &["write-tree"]).await? == staged
            && files(dir, &staged).await? == working,
        "Worktree changed during snapshot"
    );
    Ok(snapshot)
}

// Restore out of sight. If a checkout fails (e.g. full disk), leave the
// snapshot available and the real path absent so the next attempt can retry.
pub(super) async fn restore(
    project: &Path,
    dir: &Path,
    branch: &str,
    snapshot: &str,
) -> Result<()> {
    let head = git(project, &["rev-parse", &format!("{snapshot}^1")]).await?;
    ensure!(
        git(project, &["rev-parse", &format!("refs/heads/{branch}")]).await? == head,
        "Branch changed since its worktree was saved"
    );
    let temp = tempfile::tempdir_in(dir.parent().context("Missing worktree parent")?)?;
    let checkout = temp.path().join("restore");
    let path = checkout.to_str().context("Invalid temporary path")?;
    git(
        project,
        &["worktree", "add", "--no-checkout", "--", path, branch],
    )
    .await?;
    let result = async {
        git(&checkout, &["read-tree", "--reset", "-u", snapshot]).await?;
        git(&checkout, &["read-tree", &format!("{snapshot}^2")]).await?;
        git(
            project,
            &[
                "worktree",
                "move",
                "--",
                path,
                dir.to_str().context("Invalid worktree path")?,
            ],
        )
        .await
    }
    .await;
    if let Err(err) = result {
        let _ = git(project, &["worktree", "remove", "--force", "--", path]).await;
        return Err(err);
    }
    git(project, &["update-ref", "-d", &reference(branch), snapshot]).await?;
    Ok(())
}
