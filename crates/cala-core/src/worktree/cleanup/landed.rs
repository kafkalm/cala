// Only pinned object IDs may authorize branch removal. Board hints (including
// stale remote refs and matching files) deliberately aren't inputs here.
use super::git;
use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::{path::Path, time::Duration};
use tokio::{process::Command, sync::OnceCell, time::timeout};

pub(super) struct Mainline {
    pub name: String,
    pub tip: String,
    remote: String,
    reviews: OnceCell<Vec<Value>>,
}

impl Mainline {
    pub async fn fetch(repo: &Path) -> Result<Self> {
        // Ask the server: the local origin/HEAD can survive a default branch rename.
        timeout(Duration::from_secs(15), async {
            let remotes = git(repo, &["remote"]).await?;
            let remote = if remotes.lines().any(|r| r == "origin") {
                "origin"
            } else {
                ensure!(remotes.lines().count() == 1, "Missing or ambiguous remote");
                remotes.as_str()
            };
            let refs = git(repo, &["ls-remote", "--symref", "--", remote, "HEAD"]).await?;
            let name = refs
                .lines()
                .find_map(|s| s.strip_prefix("ref: refs/heads/")?.strip_suffix("\tHEAD"))
                .context("No remote default branch")?;
            let tip = refs
                .lines()
                .find_map(|s| s.strip_suffix("\tHEAD").filter(|v| object_id(v)))
                .context("Missing remote HEAD")?;
            if git(
                repo,
                &[
                    "--no-replace-objects",
                    "cat-file",
                    "-e",
                    &format!("{tip}^{{commit}}"),
                ],
            )
            .await
            .is_err()
            {
                git(
                    repo,
                    &[
                        "fetch",
                        "--no-tags",
                        "--no-prune",
                        "--no-write-fetch-head",
                        "--no-recurse-submodules",
                        "--refmap=",
                        "--",
                        remote,
                        &format!("refs/heads/{name}"),
                    ],
                )
                .await?;
                git(
                    repo,
                    &[
                        "--no-replace-objects",
                        "cat-file",
                        "-e",
                        &format!("{tip}^{{commit}}"),
                    ],
                )
                .await?;
            }
            Ok(Self {
                name: name.into(),
                tip: tip.into(),
                remote: remote.into(),
                reviews: OnceCell::new(),
            })
        })
        .await?
    }

    pub async fn evidence(&self, repo: &Path, head: &str) -> Result<Option<&'static str>> {
        let bases = git(
            repo,
            &[
                "--no-replace-objects",
                "merge-base",
                "--all",
                head,
                &self.tip,
            ],
        )
        .await?;
        if bases == head {
            return Ok(Some("ancestor"));
        }
        if !bases.contains('\n')
            && no_change(repo, &bases, head, &self.tip)
                .await
                .unwrap_or(false)
        {
            return Ok(Some("equivalent"));
        }
        // An exact merged PR can still establish a squash after main edits the
        // same lines again. Ask once per repository, never by branch name alone.
        let reviews = self
            .reviews
            .get_or_init(|| async { self.github_reviews(repo).await.unwrap_or_default() })
            .await;
        for review in reviews {
            if let Some(oid) = merged_commit(review, &self.name, head) {
                if git(
                    repo,
                    &[
                        "--no-replace-objects",
                        "merge-base",
                        "--is-ancestor",
                        oid,
                        &self.tip,
                    ],
                )
                .await
                .is_ok()
                {
                    return Ok(Some("merged_pr"));
                }
            }
        }
        Ok(None)
    }

    async fn github_reviews(&self, repo: &Path) -> Result<Vec<Value>> {
        let url = git(repo, &["remote", "get-url", &self.remote]).await?;
        let slug = [
            "https://github.com/",
            "git@github.com:",
            "ssh://git@github.com/",
        ]
        .iter()
        .find_map(|prefix| url.strip_prefix(prefix))
        .and_then(|s| crate::radar::github::repository(s.trim_end_matches(".git")))
        .context("No GitHub remote")?;
        let output = timeout(
            Duration::from_secs(10),
            Command::new("gh")
                .current_dir(repo)
                .env("GH_PROMPT_DISABLED", "1")
                .args([
                    "pr",
                    "list",
                    "--repo",
                    &format!("github.com/{slug}"),
                    "--state",
                    "merged",
                    "--base",
                    &self.name,
                    "--limit",
                    "100",
                    "--json",
                    "state,baseRefName,headRefOid,mergeCommit",
                ])
                .kill_on_drop(true)
                .output(),
        )
        .await??;
        ensure!(output.status.success(), "GitHub reviews unavailable");
        Ok(serde_json::from_slice(&output.stdout)?)
    }
}

fn object_id(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|c| c.is_ascii_hexdigit())
}

fn merged_commit<'a>(pr: &'a Value, branch: &str, head: &str) -> Option<&'a str> {
    if pr["state"] != "MERGED" || pr["baseRefName"] != branch || pr["headRefOid"] != head {
        return None;
    }
    pr["mergeCommit"]["oid"]
        .as_str()
        .filter(|oid| object_id(oid))
}

// A clean virtual merge must leave the target's entire tree unchanged.
// Recheck from each intermediate revision: an undo can disappear from the
// net diff even though merging from just before that undo changes main.
async fn no_change(repo: &Path, base: &str, head: &str, tip: &str) -> Result<bool> {
    let history = git(
        repo,
        &[
            "--no-replace-objects",
            "log",
            "--no-show-signature",
            "-33",
            "--format=%T %P",
            &format!("{base}..{head}"),
            "--",
        ],
    )
    .await?;
    if history.is_empty() || history.lines().count() > 32 {
        return Ok(false);
    }
    // Configured merge drivers can discard one side, or run external tools.
    if git(repo, &["config", "--name-only", "--list"])
        .await?
        .lines()
        .any(|key| key.starts_with("merge.") && key.ends_with(".driver"))
    {
        return Ok(false);
    }
    let target = git(
        repo,
        &[
            "--no-replace-objects",
            "rev-parse",
            &format!("{tip}^{{tree}}"),
        ],
    )
    .await?;
    let original = git(
        repo,
        &[
            "--no-replace-objects",
            "rev-parse",
            &format!("{base}^{{tree}}"),
        ],
    )
    .await?;
    let mut seen = std::collections::HashSet::from([original.as_str()]);
    for row in history.lines().rev() {
        let (tree, parent) = row.split_once(' ').context("Missing parent")?;
        // Keep empty commits, reverted ranges and non-linear histories unless
        // a merged review vouches for this exact tip.
        if !object_id(parent) || !seen.insert(tree) {
            return Ok(false);
        }
        let merged = git(
            repo,
            &[
                "--no-replace-objects",
                "merge-tree",
                "--write-tree",
                "--no-messages",
                &format!("--merge-base={parent}"),
                tip,
                head,
            ],
        )
        .await?;
        if merged != target {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    async fn commit(repo: &Path, path: &str, content: &str) -> Result<String> {
        fs::write(repo.join(path), content)?;
        git(repo, &["add", path]).await?;
        git(repo, &["commit", "-m", content]).await?;
        git(repo, &["rev-parse", "HEAD"]).await
    }

    async fn fixture(repo: &Path) -> Result<String> {
        git(repo, &["init", "-b", "trunk"]).await?;
        git(repo, &["config", "user.email", "test@example.invalid"]).await?;
        git(repo, &["config", "user.name", "Test"]).await?;
        git(repo, &["remote", "add", "origin", "."]).await?;
        let base = commit(repo, "file", "base").await?;
        git(repo, &["switch", "-c", "topic"]).await?;
        Ok(base)
    }

    #[tokio::test]
    async fn squash_exact_pr_and_followup_are_distinct() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let repo = dir.path();
        let base = fixture(repo).await?;
        commit(repo, "file", "one").await?;
        let head = commit(repo, "another", "two").await?;
        git(repo, &["switch", "trunk"]).await?;
        let other = commit(repo, "unrelated", "upstream").await?;
        let unmerged = Mainline::fetch(repo).await?;
        assert_eq!(unmerged.evidence(repo, &head).await?, None);
        git(repo, &["merge", "--squash", "topic"]).await?;
        git(repo, &["commit", "-m", "squash"]).await?;
        let main = Mainline::fetch(repo).await?;
        assert_eq!(main.name, "trunk");
        assert_eq!(main.evidence(repo, &base).await?, Some("ancestor"));
        assert_eq!(main.evidence(repo, &head).await?, Some("equivalent"));
        commit(repo, "file", "edited later").await?;
        let changed = Mainline::fetch(repo).await?;
        let review = json!({"state":"MERGED","baseRefName":"trunk","headRefOid":head,"mergeCommit":{"oid":main.tip}});
        assert!(merged_commit(&review, "other", &head).is_none());
        assert!(merged_commit(&review, "trunk", &other).is_none());
        let mut stale = Mainline::fetch(repo).await?;
        stale.tip = other;
        stale.reviews.set(vec![review.clone()]).unwrap();
        assert_eq!(stale.evidence(repo, &head).await?, None);
        changed.reviews.set(vec![review]).unwrap();
        assert_eq!(changed.evidence(repo, &head).await?, Some("merged_pr"));
        git(repo, &["switch", "topic"]).await?;
        let late = commit(repo, "local", "more work").await?;
        assert_eq!(changed.evidence(repo, &late).await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn rebase_is_recognized_but_partial_replays_undo_and_empty_commits_are_kept() -> Result<()>
    {
        let dir = tempfile::tempdir()?;
        let repo = dir.path();
        fixture(repo).await?;
        let first = commit(repo, "file", "first").await?;
        let head = commit(repo, "another", "second").await?;
        git(repo, &["switch", "trunk"]).await?;
        commit(repo, "upstream", "third").await?;
        git(repo, &["cherry-pick", &first]).await?;
        let partial = Mainline::fetch(repo).await?;
        assert_eq!(partial.evidence(repo, &head).await?, None);
        git(repo, &["cherry-pick", &head]).await?;
        let main = Mainline::fetch(repo).await?;
        assert_eq!(main.evidence(repo, &head).await?, Some("equivalent"));
        git(repo, &["switch", "topic"]).await?;
        // The net diff now contains only 'another'. A file match would miss the undo.
        let undo = commit(repo, "file", "base").await?;
        assert_eq!(main.evidence(repo, &undo).await?, None);
        git(repo, &["switch", "--detach", &head]).await?;
        git(repo, &["commit", "--allow-empty", "-m", "new work"]).await?;
        let empty = git(repo, &["rev-parse", "HEAD"]).await?;
        assert_eq!(main.evidence(repo, &empty).await?, None);
        Ok(())
    }
}
