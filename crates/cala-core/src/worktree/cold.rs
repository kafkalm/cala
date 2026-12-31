// A clean checkout with private ignored files cannot be removed. Let Git
// release just its tracked files. The linked checkout's own sparse patterns
// double as the recovery record, including across an interrupted read-tree.
// Never enable sparse checkout in the repository's shared configuration.
use super::{branch, git};
use anyhow::{ensure, Result};
use std::{fs, io::Write, path::Path};

const SPEC: &str = "info/sparse-checkout";
const HEADER: &str = "# Cala idle worktree v1 ";

pub(super) async fn available(tree: &Path, gitdir: &Path) -> Result<bool> {
    let spec = gitdir.join(SPEC);
    Ok(!spec.try_exists()?
        && gitdir.parent().is_some_and(|p| p.ends_with("worktrees"))
        && Path::new(
            &git(
                tree,
                &["rev-parse", "--path-format=absolute", "--git-path", SPEC],
            )
            .await?,
        ) == spec)
}

pub(super) fn saved_head(gitdir: &Path) -> Result<Option<String>> {
    let data = match fs::read(gitdir.join(SPEC)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let Some(record) = data.strip_prefix(HEADER.as_bytes()) else {
        return Ok(None);
    };
    let (head, pattern) = std::str::from_utf8(record)?
        .split_once('\n')
        .unwrap_or_default();
    ensure!(
        matches!(pattern, "!/*\n" | "/*\n"),
        "Modified idle worktree patterns"
    );
    Ok(Some(head.to_owned()))
}

async fn apply(tree: &Path, gitdir: &Path, head: &str, restore: bool) -> Result<()> {
    let spec = gitdir.join(SPEC);
    let info = gitdir.join("info");
    fs::create_dir_all(&info)?;
    let mut temp = tempfile::NamedTempFile::new_in(info)?;
    let pattern = if restore { "/*" } else { "!/*" };
    writeln!(temp, "{HEADER}{head}\n{pattern}")?;
    if restore {
        temp.persist(spec)?;
    } else {
        temp.persist_noclobber(spec)?;
    }
    git(
        tree,
        &[
            "-c",
            "core.sparseCheckout=true",
            "-c",
            "core.sparseCheckoutCone=false",
            "read-tree",
            "-mu",
            head,
            head,
        ],
    )
    .await?;
    Ok(())
}

pub(super) async fn shrink(tree: &Path, gitdir: &Path, head: &str) -> Result<()> {
    // read-tree can decline to remove unchanged files with stale stat data.
    git(tree, &["update-index", "--refresh"]).await?;
    apply(tree, gitdir, head, false).await?;
    let entries = git(tree, &["ls-files", "-v", "-z"]).await?;
    ensure!(
        entries.split_terminator('\0').all(|s| s.starts_with("S ")),
        "Git kept files in the idle worktree"
    );
    Ok(())
}

pub(super) async fn restore(tree: &Path, gitdir: &Path, head: &str) -> Result<()> {
    ensure!(
        git(tree, &["symbolic-ref", "HEAD"]).await? == format!("refs/heads/{}", branch(tree)?)
            && git(tree, &["rev-parse", "HEAD"]).await? == head
            && git(tree, &["write-tree"]).await?
                == git(tree, &["rev-parse", "HEAD^{tree}"]).await?,
        "Branch or index changed in the idle worktree at {}",
        tree.display()
    );
    apply(tree, gitdir, head, true).await?;
    // A crash can leave the old index on disk after files were removed.
    // Reapplying the inclusive pattern alone then leaves those files missing.
    // checkout-index without --force never replaces a file added while idle.
    let missing = git(tree, &["ls-files", "--deleted", "-z"]).await?;
    let paths = missing.split_terminator('\0').collect::<Vec<_>>();
    for batch in paths.chunks(64) {
        let mut args = vec!["checkout-index", "-u", "--"];
        args.extend_from_slice(batch);
        git(tree, &args).await?;
    }
    ensure!(
        !git(tree, &["ls-files", "-v", "-z"])
            .await?
            .split_terminator('\0')
            .any(|s| s.starts_with("S "))
            && git(tree, &["ls-files", "--deleted", "-z"])
                .await?
                .is_empty(),
        "Incomplete worktree restore at {}",
        tree.display()
    );
    fs::remove_file(gitdir.join(SPEC))?;
    Ok(())
}
