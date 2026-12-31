use anyhow::{ensure, Context, Result};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, Weak},
};
use tokio::sync::Mutex as AsyncMutex;

mod cleanup;
mod clone;
mod cold;
mod integration;
pub(crate) mod names;
mod snapshot;
mod usage;
pub(crate) use cleanup::preview_expiry;
pub use cleanup::run_cleanup;
pub(crate) use clone::clone_project;
pub(crate) use integration::{branch_base, graph_base};
pub(crate) use usage::DiskCache;

// Prepare, resident-session reuse and retirement all pass the same per-tree gate.
#[derive(Default)]
pub struct Worktrees {
    integration: integration::Cache,
    cleanup_requested: Arc<tokio::sync::Notify>,
    agents: Mutex<HashMap<PathBuf, Vec<Weak<AgentUse>>>>,
    pub(crate) last_cleanup: Mutex<Vec<serde_json::Value>>,
    // Never wait on a multi-minute disk scan while holding a checkout gate.
    remeasure: Mutex<HashSet<PathBuf>>,
    pending_cleanup: tokio::sync::watch::Sender<usize>,
    gates: Mutex<HashMap<PathBuf, Weak<AsyncMutex<u64>>>>,
    terminals: Mutex<HashMap<PathBuf, Weak<()>>>,
}
// The directory stays pinned until its actual owner drops it. Cleanup can
// request retirement but never takes ownership of the process.
struct AgentUse {
    check: tokio::sync::Notify,
    requested: std::sync::atomic::AtomicBool,
    cleanup: Arc<tokio::sync::Notify>,
}
impl Drop for AgentUse {
    fn drop(&mut self) {
        if *self.requested.get_mut() {
            self.cleanup.notify_one();
        }
    }
}

// Normalize the parent even when a retired checkout is absent. Do not
// follow a replacement symlink at the root of the checkout itself.
fn tree_key(tree: &Path) -> PathBuf {
    match (
        tree.parent().and_then(|p| p.canonicalize().ok()),
        tree.file_name(),
    ) {
        (Some(parent), Some(name)) => parent.join(name),
        _ => tree.to_owned(),
    }
}

impl Worktrees {
    fn disk_changed(&self, tree: &Path) {
        self.remeasure.lock().unwrap().insert(tree_key(tree));
    }

    fn pin_agent(&self, tree: &Path) -> Arc<AgentUse> {
        let pin = Arc::new(AgentUse {
            check: Default::default(),
            requested: Default::default(),
            cleanup: self.cleanup_requested.clone(),
        });
        let key = tree_key(tree);
        let mut agents = self.agents.lock().unwrap();
        agents.retain(|_, pins| {
            pins.retain(|p| p.strong_count() > 0);
            !pins.is_empty()
        });
        agents.entry(key).or_default().push(Arc::downgrade(&pin));
        pin
    }
    fn occupants(&self, tree: &Path) -> Vec<Arc<AgentUse>> {
        let key = tree_key(tree);
        self.agents
            .lock()
            .unwrap()
            .get(&key)
            .into_iter()
            .flatten()
            .filter_map(Weak::upgrade)
            .collect()
    }

    pub(crate) async fn existing_dir(
        &self,
        project: &str,
        tree: &Path,
    ) -> Result<Option<(PathBuf, tokio::sync::OwnedMutexGuard<u64>)>> {
        // Parallel inline images and the explorer share a checkout. A busy
        // reader does not imply the files are missing. Recheck after a sweep.
        let guard = self.gate(tree).lock_owned().await;
        if !tree.try_exists()? {
            return Ok(None);
        }
        let checkout = locate(Path::new(project), tree).await?;
        if cold::saved_head(&checkout.gitdir)?.is_some() {
            return Ok(None);
        }
        Ok(Some((checkout.directory()?, guard)))
    }

    pub(crate) fn request_cleanup(&self) {
        self.pending_cleanup.send_modify(|n| *n += 1);
        self.cleanup_requested.notify_one();
    }

    pub(crate) async fn wait_for_cleanup(&self) {
        let _ = self.pending_cleanup.subscribe().wait_for(|n| *n == 0).await;
    }

    // Called under the checkout gate. A terminal must not block Agent turns or file reads.
    pub fn pin_terminal(&self, tree: &Path) -> Arc<()> {
        let key = tree_key(tree);
        let mut pins = self.terminals.lock().unwrap();
        pins.retain(|_, pin| pin.strong_count() > 0);
        let pin = pins.entry(key).or_default();
        let handle = pin.upgrade().unwrap_or_default();
        *pin = Arc::downgrade(&handle);
        handle
    }
    pub(crate) fn gate(&self, tree: &Path) -> Arc<AsyncMutex<u64>> {
        let key = tree_key(tree);
        let mut gates = self.gates.lock().unwrap();
        if let Some(gate) = gates.get(&key).and_then(Weak::upgrade) {
            return gate;
        }
        gates.retain(|_, gate| gate.strong_count() > 0);
        let gate = Arc::new(AsyncMutex::new(0));
        gates.insert(key, Arc::downgrade(&gate));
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
        // Existing repositories need no mutation or bootstrap lock.
        if validate_project(project).await.is_ok() || !git_available().await? {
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
        let (cwd, _) = prepare(self, Path::new(project), tree, false, None).await?;
        Ok((cwd.into(), guard))
    }
    #[cfg(test)]
    pub async fn prepare(
        &self,
        project: &str,
        tree: &Path,
        fetch: bool,
        base: Option<&str>,
    ) -> Result<(String, Checkout)> {
        self.prepare_agent(project, tree, fetch, base, false).await
    }

    pub async fn prepare_agent(
        &self,
        project: &str,
        tree: &Path,
        fetch: bool,
        base: Option<&str>,
        resume: bool,
    ) -> Result<(String, Checkout)> {
        if !resume {
            self.ensure_project(Path::new(project)).await?;
        }
        let gate = self.gate(tree);
        let generation = gate.lock().await;
        if resume && !tree.try_exists()? {
            git(
                Path::new(project),
                &[
                    "rev-parse",
                    "--verify",
                    &format!("refs/heads/{}", branch(tree)?),
                ],
            )
            .await
            .context("Retained worktree branch is missing")?;
        }
        let (cwd, initial_head) = prepare(self, Path::new(project), tree, fetch, base).await?;
        let pin = self.pin_agent(tree);
        let opened = *generation;
        drop(generation);
        Ok((
            cwd,
            Checkout {
                initial_head,
                pin,
                gate,
                opened,
                project: project.into(),
                tree: tree.into(),
            },
        ))
    }
}
pub struct Checkout {
    pin: Arc<AgentUse>,
    pub initial_head: Option<String>,
    gate: Arc<AsyncMutex<u64>>,
    opened: u64,
    project: PathBuf,
    tree: PathBuf,
}
impl Checkout {
    pub async fn retirement_requested(&self) {
        self.pin.check.notified().await
    }

    pub async fn retired(&self) -> Result<bool> {
        let generation = self.gate.lock().await;
        if *generation != self.opened {
            return Ok(true);
        }
        locate(&self.project, &self.tree).await?.directory()?;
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

pub(crate) async fn git(cwd: &Path, args: &[&str]) -> Result<String> {
    indexed_git(cwd, args, None).await
}

async fn indexed_git(cwd: &Path, args: &[&str], index: Option<&Path>) -> Result<String> {
    let mut cmd = Command::new("git");
    if let Some(path) = index {
        cmd.env("GIT_INDEX_FILE", path);
    }
    let output = cmd
        .current_dir(cwd)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .kill_on_drop(true)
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

pub async fn validate_project(project: &Path) -> Result<()> {
    git(
        project,
        &["rev-parse", "--show-toplevel", "--verify", "HEAD^{commit}"],
    )
    .await
    .context("Worktree requires a checked-out Git repository with a commit")?;
    Ok(())
}

pub(crate) async fn fetched_base(project: &Path) -> Result<String> {
    if git(project, &["remote"]).await?.is_empty() {
        return Ok("HEAD".into());
    }
    tokio::time::timeout(
        std::time::Duration::from_secs(60),
        git(project, &["fetch", "--no-write-fetch-head"]),
    )
    .await
    .context("git fetch timed out")??;
    // Advance the new branch only when it includes all local commits.
    if let Ok(upstream) = git(project, &["rev-parse", "--verify", "@{upstream}^{commit}"]).await {
        let head = git(project, &["rev-parse", "HEAD"]).await?;
        if git(project, &["merge-base", &head, &upstream])
            .await
            .as_ref()
            .ok()
            == Some(&head)
        {
            return Ok(upstream);
        }
    }
    Ok("HEAD".into())
}

async fn prepare(
    trees: &Worktrees,
    project: &Path,
    tree: &Path,
    fetch: bool,
    start: Option<&str>,
) -> Result<(String, Option<String>)> {
    let mut initial_head = None;
    if !tree.try_exists()? {
        let branch = branch(tree)?;
        let reference = format!("refs/heads/{branch}");
        let saved = snapshot::reference(&branch);
        let existing = git(
            project,
            &[
                "for-each-ref",
                "--format=%(refname) %(objectname)",
                &reference,
                &saved,
            ],
        )
        .await?;
        let oid = |name: &str| {
            existing.lines().find_map(|line| {
                let (key, value) = line.split_once(' ')?;
                (key == name).then_some(value)
            })
        };
        let path = tree.to_str().context("Invalid worktree path")?;
        tokio::fs::create_dir_all(tree.parent().context("Missing worktree directory")?).await?;
        if let Some(snapshot) = oid(&saved) {
            snapshot::restore(project, tree, &branch, snapshot).await?;
        } else if oid(&reference).is_some() {
            git(project, &["worktree", "add", "--", path, &branch]).await?;
        } else {
            let base = if let Some(oid) = start {
                oid.to_owned()
            } else if fetch {
                fetched_base(project).await?
            } else {
                "HEAD".into()
            };
            git(
                project,
                &["worktree", "add", "-b", &branch, "--", path, &base],
            )
            .await?;
            initial_head = Some(git(tree, &["rev-parse", "HEAD"]).await?);
        }
    }
    let checkout = locate(project, tree).await?;
    if let Some(head) = cold::saved_head(&checkout.gitdir)? {
        cold::restore(tree, &checkout.gitdir, &head).await?;
        trees.disk_changed(tree);
    }
    Ok((
        checkout.directory()?.to_string_lossy().into_owned(),
        initial_head,
    ))
}

struct Location {
    cwd: PathBuf,
    gitdir: PathBuf,
}

impl Location {
    // The project may be a subdirectory that only exists after restoration.
    fn directory(self) -> Result<PathBuf> {
        ensure!(
            self.cwd.is_dir(),
            "Project directory does not exist in the checked-out commit"
        );
        Ok(self.cwd)
    }
}

async fn locate(project: &Path, tree: &Path) -> Result<Location> {
    let (checkout, source) = tokio::try_join!(
        git(
            tree,
            &[
                "rev-parse",
                "--path-format=absolute",
                "--git-common-dir",
                "--absolute-git-dir",
                "--show-toplevel",
            ]
        ),
        git(
            project,
            &[
                "rev-parse",
                "--path-format=absolute",
                "--git-common-dir",
                "--show-prefix"
            ]
        ),
    )?;
    let (common, rest) = checkout.split_once('\n').context("Missing Git directory")?;
    let (gitdir, root) = rest.split_once('\n').context("Missing worktree root")?;
    let (origin, prefix) = source.split_once('\n').unwrap_or((&source, ""));
    ensure!(
        Path::new(root).canonicalize()? == tree.canonicalize()?,
        "Worktree directory is no longer a Git worktree"
    );
    ensure!(
        Path::new(origin).canonicalize()? == Path::new(common).canonicalize()?,
        "Worktree belongs to another repository"
    );
    // ACP clients can filter history by the exact cwd string. Git's --show-prefix
    // ends with a slash, and joining even an empty prefix adds one at the root.
    let mut cwd = tree.to_path_buf();
    if !prefix.is_empty() {
        cwd.push(prefix.trim_end_matches('/'));
    }
    Ok(Location {
        cwd,
        gitdir: gitdir.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[tokio::test]
    async fn fetch_advances_only_new_fast_forwardable_worktrees() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let remote = root.join("remote");
        let repo = root.join("repo");
        fs::create_dir(&remote)?;
        let trees = Worktrees::default();
        trees.ensure_project(&remote).await?;
        git(root, &["clone", "remote", "repo"]).await?;
        for path in [&repo, &remote] {
            git(path, &["config", "user.name", "Cala"]).await?;
            git(path, &["config", "user.email", "test@example.org"]).await?;
        }
        let old = git(&repo, &["rev-parse", "HEAD"]).await?;
        git(&remote, &["commit", "--allow-empty", "-m", "new"]).await?;
        let new = git(&remote, &["rev-parse", "HEAD"]).await?;
        let local = root.join("local");
        prepare(&trees, &repo, &local, false, None).await?;
        assert_eq!(git(&repo, &["rev-parse", "@{u}"]).await?, old);
        let fresh = root.join("fresh");
        prepare(&trees, &repo, &fresh, true, None).await?;
        assert_eq!(git(&fresh, &["rev-parse", "HEAD"]).await?, new);
        assert_eq!(git(&repo, &["rev-parse", "HEAD"]).await?, old);
        git(&repo, &["commit", "--allow-empty", "-m", "diverged"]).await?;
        assert_eq!(fetched_base(&repo).await?, "HEAD");
        git(&repo, &["remote", "set-url", "origin", "../missing"]).await?;
        prepare(&trees, &repo, &local, true, None).await?;
        assert!(prepare(&trees, &repo, &root.join("failed"), true, None)
            .await
            .is_err());
        git(&repo, &["remote", "remove", "origin"]).await?;
        prepare(&trees, &repo, &root.join("offline"), true, None).await?;
        Ok(())
    }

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
        let (cwd, _) = trees
            .prepare(repo.to_str().unwrap(), &tree, false, None)
            .await?;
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
    async fn preview_rechecks_the_checkout_and_repository_on_each_read() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let repo = temp.path().join("one project");
        let other = temp.path().join("another");
        let tree = temp.path().join("trees").join("preview");
        let trees = Worktrees::default();
        for dir in [&repo, &other] {
            fs::create_dir_all(dir.join("nested folder"))?;
            fs::write(dir.join("nested folder/source"), "base")?;
            trees.ensure_project(dir).await?;
        }
        let project = repo.join("nested folder");
        prepare(&trees, &project, &tree, false, None).await?;
        let (cwd, guard) = trees.preview_dir(project.to_str().unwrap(), &tree).await?;
        assert_eq!(cwd, tree.join("nested folder"));
        drop(guard);
        assert!(trees
            .preview_dir(other.to_str().unwrap(), &tree)
            .await
            .is_err());
        git(&tree, &["switch", "-c", "fix/issue"]).await?;
        let (cwd, _guard) = trees.preview_dir(project.to_str().unwrap(), &tree).await?;
        assert_eq!(cwd, tree.join("nested folder"));
        assert!(locate(&repo, &cwd).await.is_err());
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
            let (cwd, _) = trees
                .prepare(project.to_str().unwrap(), &tree, false, None)
                .await?;
            assert!(Path::new(&cwd).is_dir());
            assert!(!cwd.ends_with(std::path::MAIN_SEPARATOR));
            assert!(!repo.join("app/.git").exists());
            if name == "unborn" {
                assert_eq!(fs::read_to_string(Path::new(&cwd).join("source"))?, "base");
            }
        }
        Ok(())
    }
}
