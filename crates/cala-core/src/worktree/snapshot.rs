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

// Git clean filters and line-ending conversion can make two different files
// produce the same index. A snapshot must also retain the actual edited bytes.
pub(super) async fn preserves_edits(dir: &Path, snapshot: &str, status: &str) -> Result<bool> {
    let tree = git(dir, &["ls-tree", "-r", "-z", snapshot]).await?;
    let mut blobs = std::collections::HashMap::new();
    for entry in tree.split_terminator('\0') {
        let (header, path) = entry.split_once('\t').context("Missing snapshot path")?;
        blobs.insert(
            path,
            header
                .split_whitespace()
                .last()
                .context("Missing blob ID")?,
        );
    }
    let mut paths = Vec::new();
    for item in status
        .split_terminator('\0')
        .filter(|s| !s.starts_with("!! "))
    {
        let file = &item[3..];
        match dir.join(file).symlink_metadata() {
            Ok(meta) if meta.is_file() => paths.push(file),
            Ok(meta) if meta.is_symlink() => {} // Git stores link targets verbatim.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !blobs.contains_key(file) => {}
            _ => return Ok(false),
        }
    }
    for batch in paths.chunks(64) {
        let mut args = vec!["hash-object", "--no-filters", "--"];
        args.extend_from_slice(batch);
        let hashes = git(dir, &args).await?;
        let mut ids = hashes.lines();
        for path in batch {
            let Some(hash) = ids.next() else {
                return Ok(false);
            };
            if blobs.get(path) != Some(&hash) {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

pub(super) async fn matches(dir: &Path, snapshot: &str) -> Result<bool> {
    let head = git(dir, &["rev-parse", &format!("{snapshot}^1")]).await?;
    let staged = git(dir, &["rev-parse", &format!("{snapshot}^2^{{tree}}")]).await?;
    let working = git(dir, &["rev-parse", &format!("{snapshot}^{{tree}}")]).await?;
    Ok(git(dir, &["rev-parse", "HEAD"]).await? == head
        && git(dir, &["write-tree"]).await? == staged
        && files(dir, &staged).await? == working)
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
        ensure!(
            matches(&checkout, snapshot).await?,
            "Restored files do not match snapshot"
        );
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
