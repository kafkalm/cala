use super::*;
use crate::worktree::git;
use anyhow::{ensure, Context, Result};
use std::path::Path as Dir;

#[derive(Deserialize)]
pub(super) struct Options {
    #[serde(default)]
    refresh: bool,
}

async fn network(dir: &Dir, args: &[&str]) -> Result<String> {
    tokio::time::timeout(std::time::Duration::from_secs(60), git(dir, args))
        .await
        .context("Git remote timed out")?
}

pub(super) async fn list(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Query(options): Query<Options>,
) -> ApiResult {
    let dir = app.project_directory(&id).await?;
    Ok(Json(branches(&dir, options.refresh).await?))
}

async fn branches(dir: &Dir, refresh: bool) -> Result<Value> {
    let refs = git(
        dir,
        &[
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(HEAD)%09%(refname)%09%(symref)",
            "refs/heads",
            "refs/remotes",
        ],
    )
    .await?;
    let mut current = None;
    let mut local = vec![];
    let mut remote = vec![];
    for line in refs.lines() {
        let mut parts = line.split('\t');
        let head = parts.next() == Some("*");
        let name = parts.next().unwrap();
        if let Some(branch) = name.strip_prefix("refs/heads/") {
            if head {
                current = Some(branch);
            }
            local.push(branch);
        } else if !refresh && parts.next() == Some("") {
            if let Some(branch) = name.strip_prefix("refs/remotes/") {
                remote.push(branch.to_owned());
            }
        }
    }
    if refresh {
        for name in git(dir, &["remote"]).await?.lines() {
            let heads = network(dir, &["ls-remote", "--heads", "--", name]).await?;
            remote.extend(heads.lines().filter_map(|line| {
                line.split_once("\trefs/heads/")
                    .map(|(_, b)| format!("{name}/{b}"))
            }));
        }
    }
    Ok(json!({"current":current,"local":local,"remote":remote}))
}

pub(super) async fn resolve(dir: &Dir, reference: &str) -> Result<String> {
    git(dir, &["check-ref-format", reference]).await?;
    if let Some(path) = reference.strip_prefix("refs/remotes/") {
        let remotes = git(dir, &["remote"]).await?;
        let (remote, branch) = remotes
            .lines()
            .filter_map(|r| path.strip_prefix(r)?.strip_prefix('/').map(|b| (r, b)))
            .max_by_key(|(r, _)| r.len())
            .context("Unknown Git remote")?;
        let src = format!("refs/heads/{branch}");
        network(
            dir,
            &[
                "fetch",
                "--no-tags",
                "--no-write-fetch-head",
                "--",
                remote,
                &format!("+{src}:{reference}"),
            ],
        )
        .await?;
    } else {
        ensure!(
            reference.starts_with("refs/heads/"),
            "Expected a Git branch"
        );
    }
    git(
        dir,
        &["rev-parse", "--verify", &format!("{reference}^{{commit}}")],
    )
    .await
}

#[tokio::test]
async fn discovers_unfetched_branches_and_opens_latest_commit() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let remote = root.join("remote");
    std::fs::create_dir(&remote)?;
    let trees = crate::worktree::Worktrees::default();
    trees.ensure_project(&remote).await?;
    git(root, &["clone", "remote", "repo"]).await?;
    let repo = root.join("repo");
    let original = git(&repo, &["rev-parse", "HEAD"]).await?;
    git(&remote, &["switch", "-c", "feat/cart"]).await?;
    assert!(branches(&repo, true).await?["remote"]
        .as_array()
        .unwrap()
        .contains(&json!("origin/feat/cart")));
    git(
        &remote,
        &[
            "-c",
            "user.name=Cala",
            "-c",
            "user.email=test@example.org",
            "commit",
            "--allow-empty",
            "-m",
            "next",
        ],
    )
    .await?;
    let oid = resolve(&repo, "refs/remotes/origin/feat/cart").await?;
    assert_eq!(oid, git(&remote, &["rev-parse", "HEAD"]).await?);
    let tree = root.join("independent");
    trees
        .prepare(repo.to_str().unwrap(), &tree, false, Some(&oid))
        .await?;
    assert_eq!(oid, git(&tree, &["rev-parse", "HEAD"]).await?);
    assert_eq!(original, git(&repo, &["rev-parse", "HEAD"]).await?);
    assert_eq!(oid, resolve(&repo, "refs/heads/cala/independent").await?);
    assert!(resolve(&repo, "refs/remotes/origin/missing").await.is_err());
    Ok(())
}
