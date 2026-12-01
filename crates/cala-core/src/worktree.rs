// Serialize checkout creation only. All Tasks can run concurrently once Git is ready.
static CREATE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
use anyhow::{ensure, Context, Result};
use std::path::{Path, PathBuf};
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

pub async fn prepare(project: &str, tree: &Path) -> Result<String> {
    let project = Path::new(project);

    let branch = format!(
        "cala/{}",
        tree.file_name()
            .context("Missing worktree name")?
            .to_string_lossy()
    );
    let guard = CREATE.lock().await;
    if !tree.try_exists()? {
        tokio::fs::create_dir_all(tree.parent().context("Missing worktree directory")?).await?;
        git(
            project,
            &[
                "worktree",
                "add",
                "-b",
                &branch,
                "--",
                tree.to_str().context("Invalid worktree path")?,
                "HEAD",
            ],
        )
        .await?;
    }
    drop(guard);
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
