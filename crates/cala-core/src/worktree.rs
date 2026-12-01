use anyhow::{ensure, Context, Result};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, Weak},
};
use tokio::sync::Mutex as AsyncMutex;

mod cleanup;
pub use cleanup::run_cleanup;

// Prepare, resident-session reuse and retirement all pass the same per-tree gate.
#[derive(Default)]
pub struct Worktrees(Mutex<HashMap<PathBuf, Weak<AsyncMutex<u64>>>>);
impl Worktrees {
    fn gate(&self, tree: &Path) -> Arc<AsyncMutex<u64>> {
        let mut gates = self.0.lock().unwrap();
        if let Some(gate) = gates.get(tree).and_then(Weak::upgrade) {
            return gate;
        }
        gates.retain(|_, gate| gate.strong_count() > 0);
        let gate = Arc::new(AsyncMutex::new(0));
        gates.insert(tree.into(), Arc::downgrade(&gate));
        gate
    }
    pub async fn prepare(&self, project: &str, tree: &Path) -> Result<(String, Checkout)> {
        let gate = self.gate(tree);
        let generation = gate.lock().await;
        let cwd = prepare(Path::new(project), tree).await?;
        let opened = *generation;
        drop(generation);
        Ok((cwd, Checkout { gate, opened }))
    }
}
pub struct Checkout {
    gate: Arc<AsyncMutex<u64>>,
    opened: u64,
}
impl Checkout {
    pub async fn retired(&self) -> bool {
        *self.gate.lock().await != self.opened
    }
}

use tokio::process::Command;

async fn git(cwd: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .current_dir(cwd)
        .args(args)
        .output()
        .await
        .context("Starting git")?;
    ensure!(
        output.status.success(),
        "git {}: {}",
        args[0],
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(String::from_utf8(output.stdout)?
        .trim_end_matches(['\r', '\n'])
        .into())
}

fn branch(tree: &Path) -> Result<String> {
    Ok(format!(
        "cala/{}",
        tree.file_name()
            .and_then(|s| s.to_str())
            .context("Missing worktree name")?
    ))
}

async fn prepare(project: &Path, tree: &Path) -> Result<String> {
    if !tree.try_exists()? {
        let branch = branch(tree)?;
        let reference = format!("refs/heads/{branch}");
        // for-each-ref succeeds with empty output when the branch does not exist.
        let existing = git(
            project,
            &["for-each-ref", "--format=%(refname)", &reference],
        )
        .await?;
        let path = tree.to_str().context("Invalid worktree path")?;
        tokio::fs::create_dir_all(tree.parent().context("Missing worktree directory")?).await?;
        if existing.lines().any(|line| line == reference) {
            git(project, &["worktree", "add", "--", path, &branch]).await?;
        } else {
            git(
                project,
                &["worktree", "add", "-b", &branch, "--", path, "HEAD"],
            )
            .await?;
        }
    }
    let root = git(tree, &["rev-parse", "--show-toplevel"]).await?;
    ensure!(
        Path::new(&root).canonicalize()? == tree.canonicalize()?,
        "Worktree directory is no longer a Git worktree"
    );
    let common = |path: String| PathBuf::from(path).canonicalize();
    let args = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    ensure!(
        common(git(project, &args).await?)? == common(git(tree, &args).await?)?,
        "Worktree belongs to another repository"
    );
    Ok(
        existing_project_dir(project.to_str().context("Invalid project path")?, tree)
            .await?
            .to_string_lossy()
            .into(),
    )
}

pub async fn existing_project_dir(project: &str, tree: &Path) -> Result<PathBuf> {
    let prefix = git(Path::new(project), &["rev-parse", "--show-prefix"]).await?;
    let cwd = tree.join(prefix);
    ensure!(
        cwd.is_dir(),
        "Project directory does not exist in the checked-out commit"
    );
    Ok(cwd)
}
