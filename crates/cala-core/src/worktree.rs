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
    pub async fn init_managed_project(&self, project: &Path) -> Result<()> {
        if git_available().await? {
            git(project, &["init"]).await?;
        }
        Ok(())
    }
    pub async fn ensure_inspiration(&self, dir: &Path) -> Result<()> {
        std::fs::create_dir_all(dir)?;
        // Git discovery must never bootstrap an enclosing repository for Cala data.
        if !dir.join(".git").exists() {
            self.init_managed_project(dir).await?;
        }
        self.ensure_project(dir).await
    }
    /// Bootstrap once per repository, including simultaneous first Topics.
    pub async fn ensure_project(&self, project: &Path) -> Result<()> {
        if !git_available().await? {
            return Ok(());
        }
        let root = match git(project, &["rev-parse", "--show-toplevel"]).await {
            Ok(root) => PathBuf::from(root),
            Err(_) => project.canonicalize()?,
        };
        let _guard = self.gate(&root).lock_owned().await;
        if git(&root, &["rev-parse", "--show-toplevel"]).await.is_err() {
            ensure!(
                git(&root, &["rev-parse", "--is-bare-repository"])
                    .await
                    .ok()
                    .as_deref()
                    != Some("true"),
                "Choose a working directory, not a bare Git repository"
            );
            git(&root, &["init"]).await?;
        }
        if git(&root, &["rev-parse", "--verify", "HEAD^{commit}"])
            .await
            .is_err()
        {
            // Only an unborn repository gets a baseline. Existing working changes
            // are never committed as a side effect of starting another Topic.
            git(&root, &["add", "--all"]).await?;
            git(
                &root,
                &[
                    "-c",
                    "user.name=Cala",
                    "-c",
                    "user.email=cala@localhost",
                    "-c",
                    "commit.gpgsign=false",
                    "commit",
                    "--allow-empty",
                    "-m",
                    "chore(workspace): initialize project",
                ],
            )
            .await?;
        }
        validate_project(project).await
    }
    pub async fn preview_dir(
        &self,
        project: &str,
        tree: &Path,
    ) -> Result<(PathBuf, tokio::sync::OwnedMutexGuard<u64>)> {
        let guard = self.gate(tree).lock_owned().await;
        if !tree.try_exists()? {
            let reference = format!("refs/heads/{}", branch(tree)?);
            git(Path::new(project), &["rev-parse", "--verify", &reference])
                .await
                .context("No retained Task worktree branch to preview")?;
        }
        let cwd = prepare(Path::new(project), tree).await?;
        Ok((cwd.into(), guard))
    }
    pub async fn prepare(&self, project: &str, tree: &Path) -> Result<(String, Checkout)> {
        self.ensure_project(Path::new(project)).await?;
        let gate = self.gate(tree);
        let generation = gate.lock().await;
        let cwd = prepare(Path::new(project), tree).await?;
        let opened = *generation;
        drop(generation);
        Ok((
            cwd,
            Checkout {
                gate,
                opened,
                tree: tree.into(),
            },
        ))
    }
}
pub struct Checkout {
    gate: Arc<AsyncMutex<u64>>,
    opened: u64,
    tree: PathBuf,
}
impl Checkout {
    pub async fn retired(&self) -> Result<bool> {
        let generation = self.gate.lock().await;
        if *generation != self.opened {
            return Ok(true);
        }
        verify_branch(&self.tree).await?;
        Ok(false)
    }
}

use tokio::process::Command;

/// Probe the execution host, not the client. Do not cache: Git may be installed later.
pub async fn git_available() -> Result<bool> {
    Ok(git_version().await?.is_some())
}

pub async fn git_version() -> Result<Option<String>> {
    match Command::new("git").arg("--version").output().await {
        // macOS may provide a Git launcher before Command Line Tools are installed.
        Ok(output) => Ok(output.status.success().then(|| {
            String::from_utf8_lossy(&output.stdout)
                .trim()
                .trim_start_matches("git version ")
                .to_owned()
        })),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).context("Checking Git installation"),
    }
}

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

async fn verify_branch(tree: &Path) -> Result<()> {
    let expected = branch(tree)?;
    ensure!(
        git(tree, &["rev-parse", "--symbolic-full-name", "HEAD"]).await?
            == format!("refs/heads/{expected}"),
        "Task worktree has changed branch. Switch it back to {expected} before continuing."
    );
    Ok(())
}

pub async fn validate_project(project: &Path) -> Result<()> {
    git(project, &["rev-parse", "--verify", "HEAD^{commit}"])
        .await
        .context("Worktree requires a Git repository with a commit")?;
    git(project, &["rev-parse", "--show-toplevel"])
        .await
        .context("Worktree requires a checked-out Git repository")?;
    Ok(())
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
    verify_branch(tree).await?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[tokio::test]
    async fn inspiration_has_its_own_baseline_in_every_parent() -> Result<()> {
        for parent in ["plain", "unborn", "committed"] {
            let tmp = tempfile::tempdir()?;
            let root = tmp.path();
            let trees = Worktrees::default();
            if parent != "plain" {
                trees.init_managed_project(root).await?;
                if parent == "committed" {
                    trees.ensure_project(root).await?;
                }
            }
            let db = crate::sqlite::Db::open(&root.join("db"), &root.join("inspiration"))?;
            let _space = db.create_space("Test", "", &trees).await?;
            let dir = fs::read_dir(root.join("spaces"))?
                .next()
                .unwrap()?
                .path()
                .join("inspiration");
            assert!(dir.join(".git").is_dir(), "parent: {parent}");
            let head = git(&dir, &["rev-parse", "--verify", "HEAD"]).await?;
            fs::write(dir.join("draft"), "uncommitted")?;
            trees.ensure_inspiration(&dir).await?;
            assert_eq!(git(&dir, &["rev-parse", "HEAD"]).await?, head);
            if parent != "plain" {
                assert_eq!(
                    git(root, &["rev-parse", "--verify", "HEAD"]).await.is_ok(),
                    parent == "committed"
                );
            }
        }
        Ok(())
    }

    #[tokio::test]
    async fn plain_directory_bootstraps_once_and_isolates_existing_files() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let repo = temp.path().join("project");
        fs::create_dir(&repo)?;
        fs::write(repo.join("source.txt"), "original")?;
        fs::write(repo.join(".gitignore"), "private.txt\n")?;
        fs::write(repo.join("private.txt"), "keep local")?;
        let trees = Worktrees::default();
        let (a, b) = tokio::join!(trees.ensure_project(&repo), trees.ensure_project(&repo));
        a?;
        b?;
        assert_eq!(git(&repo, &["rev-list", "--count", "HEAD"]).await?, "1");
        let first = git(&repo, &["rev-parse", "HEAD"]).await?;
        fs::write(repo.join("source.txt"), "uncommitted")?;
        let tree = temp.path().join("trees/topic");
        let (cwd, _) = trees.prepare(repo.to_str().unwrap(), &tree).await?;
        assert_eq!(
            fs::read_to_string(Path::new(&cwd).join("source.txt"))?,
            "original"
        );
        assert_eq!(fs::read_to_string(repo.join("source.txt"))?, "uncommitted");
        assert_eq!(fs::read_to_string(repo.join("private.txt"))?, "keep local");
        assert!(!tree.join("private.txt").exists());
        assert_eq!(git(&repo, &["rev-parse", "HEAD"]).await?, first);
        Ok(())
    }

    #[tokio::test]
    async fn empty_and_unborn_repositories_support_worktrees_and_subdirectories() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let trees = Worktrees::default();
        for name in ["empty", "unborn"] {
            let repo = temp.path().join(name);
            fs::create_dir(&repo)?;
            if name == "unborn" {
                git(&repo, &["init"]).await?;
                fs::create_dir(repo.join("app"))?;
                fs::write(repo.join("app/source"), "base")?;
            }
            let tree = temp.path().join("trees").join(name);
            let project = if name == "unborn" {
                repo.join("app")
            } else {
                repo.clone()
            };
            let (cwd, _) = trees.prepare(project.to_str().unwrap(), &tree).await?;
            assert!(Path::new(&cwd).is_dir());
            assert!(!repo.join("app/.git").exists());
            if name == "unborn" {
                assert_eq!(fs::read_to_string(Path::new(&cwd).join("source"))?, "base");
            }
        }
        Ok(())
    }
}
