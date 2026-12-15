//! Git integration belongs to the Topic checkout, never a competing candidate.
//! Never wait for Git (especially a remote) on a workspace snapshot read.
use super::{branch, git};
use crate::{App, Db};
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct Cache(Mutex<HashMap<PathBuf, Project>>);

#[derive(Default)]
struct Project {
    scanning: bool,
    scanned: Option<Instant>,
    remote: Option<(Instant, bool)>,
    results: HashMap<PathBuf, (Option<i64>, Value)>,
}

struct Topic {
    id: String,
    tree: PathBuf,
    finished: Option<i64>,
}

impl App {
    pub(crate) fn board_snapshot(self: &Arc<Self>, space: Option<&str>) -> Result<Value> {
        let mut board = match space {
            Some(id) => self.db.space_snapshot(Some(id))?,
            None => self.db.snapshot()?,
        };
        let mut rows = board["topics"].take();
        let projects: HashMap<_, _> = board["projects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                (
                    p["id"].as_str().unwrap(),
                    Path::new(p["workdir"].as_str().unwrap()),
                )
            })
            .collect();
        let trees: HashMap<_, _> = board["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["race_state"].is_null())
            .filter_map(|t| Some((t["topic_id"].as_str()?, Path::new(t["worktree"].as_str()?))))
            .collect();
        let mut groups: HashMap<&Path, Vec<Topic>> = HashMap::new();
        let mut cache = self.worktrees.integration.0.lock().unwrap();
        for row in rows.as_array_mut().unwrap() {
            if row["status"] == "archived" || row["timing"]["started_at"].is_null() {
                continue;
            }
            let id = row["id"].as_str().unwrap();
            let Some(tree) = trees.get(id) else { continue };
            let project = projects[row["project_id"].as_str().unwrap()];
            let finished = row["timing"]["finished_at"].as_i64();
            let result = cache.get(project).and_then(|c| c.results.get(*tree));
            groups.entry(project).or_default().push(Topic {
                id: id.to_owned(),
                tree: tree.to_path_buf(),
                finished,
            });
            if let Some((_, value)) = result.filter(|(previous, _)| *previous == finished) {
                if !value.is_null() {
                    row["git"] = value.clone();
                }
            } else {
                row["git"] = json!({"state":"checking"});
            }
        }
        for (path, topics) in groups {
            let entry = cache.entry(path.to_owned()).or_default();
            if entry.scanning
                || (entry
                    .scanned
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(12))
                    && topics.iter().all(|t| {
                        entry
                            .results
                            .get(&t.tree)
                            .is_some_and(|(v, _)| *v == t.finished)
                    }))
            {
                continue;
            }
            entry.scanning = true;
            let path = path.to_owned();
            let mut remote = entry.remote;
            let app = self.clone();
            tokio::spawn(async move {
                let mut results = scan(&app.db, &path, &topics, &mut remote).await;
                let mut cache = app.worktrees.integration.0.lock().unwrap();
                let entry = cache.get_mut(&path).unwrap();
                entry.scanning = false;
                entry.scanned = Some(Instant::now());
                entry.remote = remote;
                for t in topics {
                    let result = results.remove(&t.id).unwrap_or(Value::Null);
                    entry.results.insert(t.tree, (t.finished, result));
                }
            });
        }
        drop(cache);
        board["topics"] = rows;
        self.extensions.project(self, &mut board)?;
        Ok(board)
    }
}

impl Db {
    pub(crate) fn save_git_base(&self, id: &str, oid: &str) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT OR IGNORE INTO topic_git_base(topic_id,oid) VALUES(?,?)",
            [id, oid],
        )?;
        Ok(())
    }
}

// An untouched branch may already be an ancestor of main. Remember its actual
// starting commit, including for older, subsequently retired worktrees.
async fn base(db: &Db, repo: &Path, topic: &Topic, reference: &str) -> Result<String> {
    use rusqlite::OptionalExtension;
    let saved =
        db.0.lock()
            .unwrap()
            .query_row(
                "SELECT oid FROM topic_git_base WHERE topic_id=?",
                [&topic.id],
                |r| r.get(0),
            )
            .optional()?;
    if let Some(oid) = saved {
        return Ok(oid);
    }
    let log = git(repo, &["reflog", "show", "--format=%H%x09%gs", reference]).await?;
    let (oid, action) = log
        .lines()
        .last()
        .and_then(|l| l.split_once('\t'))
        .context("Missing branch history")?;
    anyhow::ensure!(
        action.starts_with("branch: Created from "),
        "Unknown starting commit"
    );
    db.save_git_base(&topic.id, oid)?;
    Ok(oid.to_owned())
}

struct Target {
    name: String,
    local: Option<String>,
    upstream: Option<String>,
    remote: Option<String>,
}

async fn target(repo: &Path) -> Result<Target> {
    let remotes = git(repo, &["remote"]).await?;
    let remote = if remotes.lines().any(|s| s == "origin") {
        Some("origin")
    } else {
        remotes.lines().next()
    };
    let prefix = remote
        .map(|s| format!("refs/remotes/{s}/"))
        .unwrap_or_else(|| "refs/heads/".into());
    let refs = git(
        repo,
        &[
            "for-each-ref",
            "--format=%(refname) %(objectname) %(symref)",
            "refs/heads",
            "refs/remotes",
        ],
    )
    .await?;
    let mut hashes = HashMap::new();
    let mut default = None;
    for line in refs.lines() {
        let mut fields = line.split_whitespace();
        let (Some(key), Some(oid)) = (fields.next(), fields.next()) else {
            continue;
        };
        if key.strip_prefix(&prefix) == Some("HEAD") {
            default = fields.next().and_then(|r| r.strip_prefix(&prefix));
        }
        hashes.insert(key, oid);
    }
    let name = default
        .or_else(|| {
            ["main", "master"]
                .into_iter()
                .find(|name| hashes.contains_key(format!("{prefix}{name}").as_str()))
        })
        .or_else(|| {
            ["main", "master"]
                .into_iter()
                .find(|name| hashes.contains_key(format!("refs/heads/{name}").as_str()))
        });
    let name = match name {
        Some(n) => n.to_owned(),
        None if remote.is_none() => git(repo, &["symbolic-ref", "--short", "HEAD"]).await?,
        None => anyhow::bail!("Missing default branch"),
    };
    Ok(Target {
        local: hashes
            .get(format!("refs/heads/{name}").as_str())
            .map(|s| s.to_string()),
        upstream: hashes
            .get(format!("{prefix}{name}").as_str())
            .map(|s| s.to_string()),
        name,
        remote: remote.map(str::to_owned),
    })
}

// Read the branch, HEAD and all staged, unstaged and untracked changes in one
// invocation. A retired checkout still has its retained branch.
async fn inspect(
    db: &Db,
    repo: &Path,
    t: &Topic,
    retained: &mut Option<HashMap<String, String>>,
) -> Result<Value> {
    let name = branch(&t.tree)?;
    let reference = format!("refs/heads/{name}");
    let head = if t.tree.try_exists()? {
        let status = git(
            &t.tree,
            &[
                "--no-optional-locks",
                "status",
                "--porcelain=v2",
                "--branch",
                "--no-ahead-behind",
                "--untracked-files=normal",
            ],
        )
        .await?;
        let mut lines = status.lines();
        let oid = lines
            .next()
            .and_then(|s| s.strip_prefix("# branch.oid "))
            .context("Missing HEAD")?;
        anyhow::ensure!(
            lines.next().and_then(|s| s.strip_prefix("# branch.head ")) == Some(&name),
            "Worktree switched branches"
        );
        if lines.any(|s| !s.starts_with("# ")) {
            return Ok(json!({"state":"dirty"}));
        }
        oid.to_owned()
    } else {
        if retained.is_none() {
            let refs = git(
                repo,
                &[
                    "for-each-ref",
                    "--format=%(refname) %(objectname)",
                    "refs/heads/cala/",
                ],
            )
            .await?;
            *retained = Some(
                refs.lines()
                    .filter_map(|line| line.split_once(' '))
                    .map(|(k, v)| (k.to_owned(), v.to_owned()))
                    .collect(),
            );
        }
        retained
            .as_ref()
            .and_then(|refs| refs.get(&reference))
            .context("Missing retained branch")?
            .to_owned()
    };
    if head == base(db, repo, t, &reference).await? {
        return Ok(Value::Null);
    }
    Ok(json!({"state":"committed","oid":head}))
}

// One ancestry walk per target, regardless of the number of Topics.
async fn merged(repo: &Path, tip: &str) -> Result<HashSet<String>> {
    Ok(git(
        repo,
        &[
            "for-each-ref",
            "--format=%(objectname)",
            "--merged",
            tip,
            "refs/heads/cala/",
        ],
    )
    .await?
    .lines()
    .map(str::to_owned)
    .collect())
}

async fn classify(repo: &Path, dest: &Target, out: &mut HashMap<String, Value>) -> Result<()> {
    let tip = dest.upstream.as_deref().context("Missing target")?;
    let upstream = merged(repo, tip).await?;
    let local = match dest.local.as_deref() {
        Some(local) if local != tip => merged(repo, local).await?,
        _ => HashSet::new(),
    };
    for item in out.values_mut().filter(|v| v["state"] == "committed") {
        let oid = item["oid"].as_str().unwrap();
        let state = if upstream.contains(oid) {
            "merged"
        } else if local.contains(oid) {
            "unpushed"
        } else {
            "pending"
        };
        item["target"] = json!(dest.name);
        item["local"] = json!(dest.remote.is_none());
        item["state"] = json!(state);
    }
    Ok(())
}

async fn refresh(repo: &Path, remote_check: &mut Option<(Instant, bool)>) -> Result<Target> {
    let dest = target(repo).await?;
    let Some(remote) = &dest.remote else {
        return Ok(dest);
    };
    if let Some((_, ok)) = remote_check
        .filter(|(at, ok)| at.elapsed() < Duration::from_secs(if *ok { 90 } else { 30 }))
    {
        anyhow::ensure!(ok, "Remote unavailable");
        return Ok(dest);
    }
    let name = &dest.name;
    let spec = format!("refs/heads/{name}:refs/remotes/{remote}/{name}");
    let result = tokio::time::timeout(
        Duration::from_secs(12),
        git(
            repo,
            &[
                "fetch",
                "--no-tags",
                "--no-prune",
                "--no-write-fetch-head",
                "--no-recurse-submodules",
                remote,
                &spec,
            ],
        ),
    )
    .await;
    *remote_check = Some((Instant::now(), matches!(result, Ok(Ok(_)))));
    result??;
    target(repo).await
}

async fn scan(
    db: &Db,
    repo: &Path,
    topics: &[Topic],
    remote_check: &mut Option<(Instant, bool)>,
) -> HashMap<String, Value> {
    let mut out = HashMap::new();
    let mut retained = None;
    for t in topics {
        let value = inspect(db, repo, t, &mut retained)
            .await
            .unwrap_or_else(|_| json!({"state":"unknown"}));
        out.insert(t.id.clone(), value);
    }
    if out.values().any(|v| v["state"] == "committed") {
        if let Ok(dest) = refresh(repo, remote_check).await {
            let _ = classify(repo, &dest, &mut out).await;
        }
        for item in out.values_mut().filter(|v| v["state"] == "committed") {
            item["state"] = json!("unknown");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topic::NewTopic;
    use std::fs;

    #[tokio::test]
    async fn checks_topic_branch_against_real_local_and_remote_history() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        git(root, &["init", "--bare", "-b", "trunk", "origin"]).await?;
        git(root, &["clone", "origin", "work"]).await?;
        let repo = root.join("work");
        git(&repo, &["config", "user.email", "fixture@example.invalid"]).await?;
        git(&repo, &["config", "user.name", "Fixture"]).await?;
        git(&repo, &["commit", "--allow-empty", "-m", "base"]).await?;
        git(&repo, &["push", "-u", "origin", "trunk"]).await?;
        git(&repo, &["remote", "set-head", "origin", "trunk"]).await?;
        let db = Db::open(&root.join("db"), root)?;
        let project = db.projects().project("work", &repo)?;
        let id = db
            .topics()
            .draft(&NewTopic {
                project_id: project.id,
                title: "fix".into(),
                ..Default::default()
            })?
            .id;
        let tree = root.join(&id);
        let (_, initial) = super::super::prepare(&repo, &tree, false).await?;
        let topics = [Topic {
            id: id.clone(),
            tree: tree.clone(),
            finished: Some(1),
        }];
        // A pre-upgrade checkout has no persisted base. Its reflog supplies it once.
        assert!(scan(&db, &repo, &topics, &mut None).await[&id].is_null());
        git(&tree, &["reflog", "expire", "--expire=now", "--all"]).await?;
        assert_eq!(base(&db, &repo, &topics[0], "").await?, initial.unwrap());
        fs::write(tree.join("new"), "test")?;
        assert_eq!(
            scan(&db, &repo, &topics, &mut None).await[&id]["state"],
            "dirty"
        );
        git(&tree, &["add", "new"]).await?;
        assert_eq!(
            scan(&db, &repo, &topics, &mut None).await[&id]["state"],
            "dirty"
        );
        git(&tree, &["commit", "-m", "change"]).await?;
        let head = git(&tree, &["rev-parse", "HEAD"]).await?;
        let mut checked = None;
        let pending = scan(&db, &repo, &topics, &mut checked).await;
        assert_eq!(
            pending[&id],
            json!({"state":"pending","oid":head,"target":"trunk","local":false})
        );
        git(&repo, &["merge", "--ff-only", &head]).await?;
        assert_eq!(
            scan(&db, &repo, &topics, &mut checked).await[&id]["state"],
            "unpushed"
        );
        // An external client pushes the same commit. Only a fresh check sees it.
        git(root, &["clone", "work", "other"]).await?;
        git(&root.join("other"), &["push", "../origin", "trunk"]).await?;
        assert_eq!(
            scan(&db, &repo, &topics, &mut None).await[&id]["state"],
            "merged"
        );
        fs::write(tree.join("new"), "changed again")?;
        assert_eq!(
            scan(&db, &repo, &topics, &mut checked).await[&id]["state"],
            "dirty"
        );
        git(&tree, &["restore", "new"]).await?;
        git(&repo, &["worktree", "remove", tree.to_str().unwrap()]).await?;
        assert_eq!(
            scan(&db, &repo, &topics, &mut checked).await[&id]["state"],
            "merged"
        );
        git(&repo, &["remote", "set-url", "origin", "../missing"]).await?;
        assert_eq!(
            scan(&db, &repo, &topics, &mut None).await[&id]["state"],
            "unknown"
        );
        git(&repo, &["remote", "remove", "origin"]).await?;
        let result = scan(&db, &repo, &topics, &mut None).await;
        assert_eq!(
            result[&id],
            json!({"state":"merged","oid":head,"target":"trunk","local":true})
        );
        Ok(())
    }
}
