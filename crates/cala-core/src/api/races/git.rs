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
pub(in crate::api) fn git(dir: &Path, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8(run(dir, args, None)?)?.trim_end().into())
}

// Read through a private index so staging in the original checkout is untouched.
pub(super) fn snapshot(dir: &Path) -> Result<String> {
    let tmp = tempfile::tempdir()?;
    let index = tmp.path().join("index");
    // Keep Git's stat cache for unchanged files. Reset only the copy to HEAD
    // so staged changes never determine which working files enter the race.
    let current = dir.join(git(dir, &["rev-parse", "--git-path", "index"])?);
    if current.exists() {
        std::fs::copy(current, &index)?;
    }
    run(dir, &["read-tree", "--reset", "HEAD"], Some(&index))?;
    run(dir, &["add", "--all", ":/"], Some(&index))?;
    Ok(String::from_utf8(run(dir, &["write-tree"], Some(&index))?)?
        .trim()
        .to_owned())
}

pub(crate) struct Forks {
    pub trees: Vec<PathBuf>,
    pub base: String,
    project: PathBuf,
    reference: Option<String>,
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
        // An independent session already pins its starting commit via the new branch.
        let standalone = count == 1 && source.is_none();
        let reference = (!standalone).then(|| format!("refs/cala/races/{id}"));
        if let Some(reference) = &reference {
            git(dir, &["update-ref", reference, &base])?;
        }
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
        let name_for = |word: &str, index: usize| {
            if standalone {
                format!("session-{word}")
            } else {
                format!("race-{word}-{}", index + 1)
            }
        };
        let group = crate::worktree::names::candidates()
            .find(|word| {
                let prefix = if standalone {
                    format!("cala/session-{word}")
                } else {
                    format!("cala/race-{word}-")
                };
                !branches.lines().any(|branch| branch.starts_with(&prefix))
                    && !root.join(name_for(word, 0)).exists()
            })
            .unwrap();
        // Bound concurrent checkouts and keep roster order even when B finishes first.
        let checkout = |i| -> Result<PathBuf> {
            let name = name_for(&group, i);
            let tree = root.join(&name);
            git(
                &result.project,
                &[
                    "-c",
                    "checkout.workers=4",
                    "worktree",
                    "add",
                    "-b",
                    &format!("cala/{name}"),
                    "--",
                    tree.to_str().context("Invalid worktree path")?,
                    &head,
                ],
            )?;
            Ok(tree)
        };
        for i in (0..count).step_by(2) {
            let (first, second) = std::thread::scope(|scope| {
                let second = (i + 1 < count).then(|| scope.spawn(|| checkout(i + 1)));
                (checkout(i), second.map(|job| job.join().unwrap()))
            });
            // Register both successes before propagating either error for rollback.
            let start = result.trees.len();
            let first = first.map(|tree| result.trees.push(tree));
            let second = second.map(|out| out.map(|tree| result.trees.push(tree)));
            first?;
            second.transpose()?;
            if result.base != original {
                for tree in &result.trees[start..] {
                    git(
                        tree,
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
        }
        if let Some(source) = source {
            ensure!(
                snapshot(source)? == result.base,
                "Workspace changed during setup. Try again."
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
        if let Some(reference) = &self.reference {
            let _ = git(&self.project, &["update-ref", "-d", reference]);
        }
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
