use anyhow::{ensure, Context, Result};
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

fn run(dir: &Path, args: &[&str], index: Option<&Path>) -> Result<Vec<u8>> {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0");
    if let Some(path) = index {
        cmd.env("GIT_INDEX_FILE", path);
    }
    let output = cmd.output()?;
    ensure!(
        output.status.success(),
        "git {}: {}",
        args[0],
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(output.stdout)
}
fn git(dir: &Path, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8(run(dir, args, None)?)?.trim_end().into())
}

// Read through a private index so staging in the original checkout is untouched.
pub(super) fn snapshot(dir: &Path) -> Result<String> {
    let tmp = tempfile::tempdir()?;
    let index = tmp.path().join("index");
    run(dir, &["read-tree", "HEAD"], Some(&index))?;
    run(dir, &["add", "--all", ":/"], Some(&index))?;
    Ok(String::from_utf8(run(dir, &["write-tree"], Some(&index))?)?
        .trim()
        .to_owned())
}

pub(super) struct Forks {
    pub trees: Vec<PathBuf>,
    pub base: String,
    project: PathBuf,
    reference: String,
    published: bool,
}
impl Forks {
    pub fn prepare(
        project: PathBuf,
        source: Option<&Path>,
        start: &str,
        root: &Path,
        id: &str,
        count: usize,
    ) -> Result<Self> {
        let dir = source.unwrap_or(&project);
        let head = git(dir, &["rev-parse", "--verify", start])?;
        let original = git(dir, &["rev-parse", &format!("{head}^{{tree}}")])?;
        let base = if source.is_some() {
            snapshot(dir)?
        } else {
            original.clone()
        };
        let reference = format!("refs/cala/races/{id}");
        git(dir, &["update-ref", &reference, &base])?;
        let mut result = Self {
            trees: vec![],
            base,
            project,
            reference,
            published: false,
        };
        std::fs::create_dir_all(root)?;
        let branches = git(
            &result.project,
            &[
                "for-each-ref",
                "--format=%(refname:short)",
                "refs/heads/cala",
            ],
        )?;
        let group = crate::worktree::names::candidates()
            .find(|word| {
                let prefix = format!("cala/race-{word}-");
                !branches.lines().any(|branch| branch.starts_with(&prefix))
                    && !root.join(format!("race-{word}-1")).exists()
            })
            .unwrap();
        for i in 0..count {
            let name = format!("race-{group}-{}", i + 1);
            let tree = root.join(&name);
            git(
                &result.project,
                &[
                    "worktree",
                    "add",
                    "-b",
                    &format!("cala/{name}"),
                    "--",
                    tree.to_str().context("Invalid worktree path")?,
                    &head,
                ],
            )?;
            result.trees.push(tree.clone());
            if result.base != original {
                git(
                    &tree,
                    &[
                        "restore",
                        "--source",
                        &result.base,
                        "--staged",
                        "--worktree",
                        "--",
                        ".",
                    ],
                )?;
            }
        }
        if let Some(source) = source {
            ensure!(
                snapshot(source)? == result.base,
                "Workspace changed during setup. Retry the race."
            )
        }
        Ok(result)
    }
    pub fn publish(&mut self) {
        self.published = true
    }
}
impl Drop for Forks {
    fn drop(&mut self) {
        if self.published {
            return;
        }
        // These private checkouts have not been handed to any Task yet.
        for tree in &self.trees {
            let _ = git(
                &self.project,
                &["worktree", "remove", "--force", tree.to_str().unwrap()],
            );
            let _ = git(
                &self.project,
                &[
                    "branch",
                    "-D",
                    &format!("cala/{}", tree.file_name().unwrap().to_string_lossy()),
                ],
            );
        }
        let _ = git(&self.project, &["update-ref", "-d", &self.reference]);
    }
}

pub(super) fn apply(dir: &Path, tree: &Path, base: &str) -> Result<()> {
    let end = snapshot(tree)?;
    if end == base {
        return Ok(());
    }
    let patch = run(
        tree,
        &["diff", "--no-ext-diff", "--binary", base, &end],
        None,
    )?;
    let mut file = tempfile::NamedTempFile::new()?;
    file.write_all(&patch)?;
    let path = file.path().to_str().context("Invalid patch path")?;
    git(dir, &["apply", "--check", path])?;
    git(dir, &["apply", path])?;
    Ok(())
}
