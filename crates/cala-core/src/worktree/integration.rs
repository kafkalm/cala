//! Git integration belongs to the Topic checkout, never a competing candidate.
//! Never wait for Git (especially a remote) on a workspace snapshot read.
use super::{branch, git};
use crate::{queries::board::BoardView, App, Db};
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const SCAN_INTERVAL: Duration = Duration::from_secs(12);

#[derive(Default)]
pub(super) struct Cache(Mutex<State>);

#[derive(Default)]
struct State {
    version: u64,
    projects: HashMap<String, Project>,
}

#[derive(Default)]
struct Project {
    space: String,
    root: PathBuf,
    scanning: Option<Instant>,
    scanned: Option<Instant>,
    remote: Option<(Instant, bool)>,
    results: HashMap<String, (Topic, Value)>,
}

#[derive(Clone, PartialEq, Eq)]
struct Topic {
    id: String,
    tree: PathBuf,
    finished: Option<i64>,
    reviews: Vec<(String, String, bool)>,
}

impl Project {
    // Completion and review changes request a new scan without blanking
    // the last result for the same checkout.
    fn apply_cached(&self, topic: &Topic, row: &mut Value) -> bool {
        let Some((previous, git)) = self
            .results
            .get(&topic.id)
            .filter(|(t, _)| t.tree == topic.tree)
        else {
            row["git"] = json!({"state":"checking"});
            return false;
        };
        if !git.is_null() {
            row["git"] = git.clone();
        }
        previous == topic
    }

    fn due(&self) -> bool {
        self.scanning.is_none() && self.scanned.is_none_or(|at| at.elapsed() >= SCAN_INTERVAL)
    }

    fn start(&mut self, app: &Arc<App>, id: &str, topics: Vec<Topic>) {
        let started = Instant::now();
        self.scanning = Some(started);
        let root = self.root.clone();
        let mut remote = self.remote;
        let app = app.clone();
        let id = id.to_owned();
        tokio::spawn(async move {
            let mut results = scan(&app.db, &root, &topics, &mut remote).await;
            for topic in &topics {
                if results
                    .get(&topic.id)
                    .is_some_and(|git| git["state"] == "merged" && git["stale"] != true)
                {
                    for (task, id, legacy) in &topic.reviews {
                        if let Err(e) =
                            crate::api::bot::reply_review::merged(&app, task, id, *legacy)
                        {
                            eprintln!("Resolving merged review: {e}");
                        }
                    }
                }
            }
            let next = topics
                .into_iter()
                .map(|t| {
                    let value = results.remove(&t.id).unwrap_or(Value::Null);
                    (t.id.clone(), (t, value))
                })
                .collect();
            let mut state = app.worktrees.integration.0.lock().unwrap();
            // The project may have been archived or moved during a scan.
            let Some(project) = state
                .projects
                .get_mut(&id)
                .filter(|p| p.scanning == Some(started))
            else {
                return;
            };
            project.scanning = None;
            project.scanned = Some(Instant::now());
            project.remote = remote;
            if project.results != next {
                project.results = next;
                state.version += 1;
            }
        });
    }
}

impl State {
    // Keep Git independent from SQLite. Polling an unchanged board still
    // drives its checks, but only changed results invalidate the snapshot.
    fn refresh(&mut self, app: &Arc<App>, space: &str, version: u64) -> bool {
        if version != self.version {
            return false;
        }
        for (id, project) in &mut self.projects {
            if (space.is_empty() || project.space == space) && project.due() {
                project.start(
                    app,
                    id,
                    project.results.values().map(|(t, _)| t.clone()).collect(),
                );
            }
        }
        true
    }

    fn stamp(&self, board: &mut Value, ready: bool) {
        let fields = board.as_object_mut().unwrap();
        for name in ["revision", "progress_key"] {
            if !ready {
                fields.remove(name);
            } else if let Some(Value::String(key)) = fields.get_mut(name) {
                *key = format!("git-{}-{key}", self.version);
            }
        }
    }
}

impl App {
    // Projecting many cards can take longer than a network round trip. Run
    // SQLite and JSON work off the async I/O threads, alongside peer reads.
    pub(crate) async fn board_snapshot(
        self: &Arc<Self>,
        space: Option<&str>,
        view: BoardView,
    ) -> Result<Value> {
        let app = self.clone();
        let space = space.map(str::to_owned);
        let mut board =
            tokio::task::spawn_blocking(move || app.project_board(space.as_deref(), view))
                .await??;
        // Hardware detection can finish without a SQLite commit. The first
        // frame may render immediately, but it cannot be reused until then.
        if board["device"]["kind"].is_null() {
            let fields = board.as_object_mut().unwrap();
            fields.remove("revision");
            fields.remove("progress_key");
        }
        Ok(board)
    }

    pub(crate) async fn board_update(
        self: &Arc<Self>,
        space: &str,
        revision: Option<&str>,
        progress_key: Option<&str>,
    ) -> Result<Option<Value>> {
        let Some(key) = progress_key.or(revision) else {
            return Ok(None);
        };
        let (version, key) = match key.strip_prefix("git-").and_then(|v| v.split_once('-')) {
            Some((version, key)) => (version.parse::<u64>().ok(), key),
            None => (None, key),
        };
        let app = self.clone();
        let space = space.to_owned();
        let key = key.to_owned();
        let live = progress_key.is_some();
        tokio::task::spawn_blocking(move || {
            let update = if live {
                app.db.board_progress(&space, &key)?
            } else {
                app.db
                    .board_unchanged(&space, &key)?
                    .then(|| json!({"unchanged":true}))
            };
            if let (Some(version), Some(_)) = (version, &update) {
                if !app
                    .worktrees
                    .integration
                    .0
                    .lock()
                    .unwrap()
                    .refresh(&app, &space, version)
                {
                    return Ok(None);
                }
            }
            Ok(update)
        })
        .await?
    }

    fn project_board(self: &Arc<Self>, space: Option<&str>, view: BoardView) -> Result<Value> {
        let mut board = self.db.board(space, view)?;
        let mut rows = board["topics"].take();
        let tasks = board["tasks"].as_array().unwrap();
        let isolated: std::collections::HashSet<_> = tasks
            .iter()
            .filter(|t| t["fork_from"].is_string() && t["parent_task_id"].is_string())
            .filter_map(|t| t["worktree"].as_str())
            .collect();
        let mut trees = HashMap::new();
        let mut reviews = HashMap::<_, Vec<_>>::new();
        for task in tasks {
            let Some(tree) = task["worktree"].as_str() else {
                continue;
            };
            if !task["race_state"].is_null() || isolated.contains(tree) {
                continue;
            }
            let topic = task["topic_id"].as_str().unwrap();
            trees.insert(topic, Path::new(tree));
            let a = &task["attention"];
            if a["kind"] == "reply" && a["dismissed"] != true && a["until_merge"] != false {
                reviews.entry(topic).or_default().push((
                    task["id"].as_str().unwrap().to_owned(),
                    a["id"].as_str().unwrap().to_owned(),
                    a["until_merge"].is_null(),
                ));
            }
        }
        let mut groups: HashMap<String, Vec<(Topic, &mut Value)>> = HashMap::new();
        for row in rows.as_array_mut().unwrap() {
            let id = row["id"].as_str().unwrap();
            let Some(tree) = trees.get(id) else { continue };
            if row["status"] == "archived" || row["timing"]["started_at"].is_null() {
                continue;
            }
            let topic = Topic {
                id: id.to_owned(),
                tree: tree.to_path_buf(),
                reviews: reviews.remove(id).unwrap_or_default(),
                finished: row["timing"]["finished_at"].as_i64(),
            };
            let project = row["project_id"].as_str().unwrap();
            groups
                .entry(project.to_owned())
                .or_default()
                .push((topic, row));
        }
        let follows_git = !groups.is_empty();
        let mut state = self.worktrees.integration.0.lock().unwrap();
        let mut ready = true;
        for project in board["projects"].as_array().unwrap() {
            let id = project["id"].as_str().unwrap();
            let Some(mut group) = groups.remove(id) else {
                state.projects.remove(id);
                continue;
            };
            let entry = state.projects.entry(id.to_owned()).or_default();
            let root = Path::new(project["workdir"].as_str().unwrap());
            let scope = project["space_id"].as_str().unwrap();
            if entry.root != root || entry.space != scope {
                *entry = Project {
                    space: scope.to_owned(),
                    root: root.into(),
                    ..Default::default()
                };
            }
            let mut changed = group.len() != entry.results.len();
            for (topic, row) in &mut group {
                changed |= !entry.apply_cached(topic, row);
            }
            if entry.scanning.is_none() && (changed || entry.due()) {
                entry.start(
                    self,
                    id,
                    group.into_iter().map(|(topic, _)| topic).collect(),
                );
            } else if changed {
                // A scan for the previous set is in flight. Read again to
                // schedule the new set after that scan releases the project.
                ready = false;
            }
        }
        if follows_git {
            state.stamp(&mut board, ready);
        }
        drop(state);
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
pub(crate) async fn branch_base(
    db: &Db,
    repo: &Path,
    topic: &str,
    reference: Option<&str>,
) -> Result<String> {
    use rusqlite::OptionalExtension;
    let saved =
        db.0.lock()
            .unwrap()
            .query_row(
                "SELECT oid FROM topic_git_base WHERE topic_id=?",
                [topic],
                |r| r.get(0),
            )
            .optional()?;
    if let Some(oid) = saved {
        return Ok(oid);
    }
    let current;
    let reference = if let Some(reference) = reference {
        reference
    } else {
        current = git(repo, &["symbolic-ref", "HEAD"]).await?;
        current.trim()
    };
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
    db.save_git_base(topic, oid)?;
    Ok(oid.to_owned())
}

#[derive(Clone)]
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
                    "refs/cala/snapshots/",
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
        if retained
            .as_ref()
            .is_some_and(|refs| refs.contains_key(&super::snapshot::reference(&name)))
        {
            return Ok(json!({"state":"dirty"}));
        }
        retained
            .as_ref()
            .and_then(|refs| refs.get(&reference))
            .context("Missing retained branch")?
            .to_owned()
    };
    if head == branch_base(db, repo, &t.id, Some(&reference)).await? {
        return Ok(Value::Null);
    }
    Ok(json!({"state":"committed","oid":head}))
}

// Walk only the history missing from the target, once for all Topic HEADs.
async fn merged(repo: &Path, tip: &str, heads: &[&str]) -> Result<HashSet<String>> {
    let mut args = vec!["rev-list"];
    args.extend_from_slice(heads);
    args.extend(["--not", tip]);
    let mut merged: HashSet<String> = heads.iter().map(|s| s.to_string()).collect();
    for oid in git(repo, &args).await?.lines() {
        merged.remove(oid);
    }
    Ok(merged)
}

async fn classify(
    repo: &Path,
    dest: &Target,
    out: &mut HashMap<String, Value>,
    stale: bool,
) -> Result<()> {
    let tip = dest.upstream.as_deref().context("Missing target")?;
    let heads: Vec<_> = out
        .values()
        .filter(|v| v["state"] == "committed")
        .map(|v| v["oid"].as_str().unwrap())
        .collect();
    let upstream = merged(repo, tip, &heads).await?;
    let local = match dest.local.as_deref() {
        Some(local) if local != tip => merged(repo, local, &heads).await?,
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
        if stale {
            item["stale"] = json!(true);
        }
    }
    Ok(())
}

async fn refresh(
    repo: &Path,
    dest: Target,
    remote_check: &mut Option<(Instant, bool)>,
) -> Result<Target> {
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
    let committed = out.values().any(|v| v["state"] == "committed");
    if !committed && !out.values().any(|v| v["state"] == "dirty") {
        return out;
    }
    if let Ok(dest) = target(repo).await {
        for item in out.values_mut().filter(|v| v["state"] == "dirty") {
            item["target"] = json!(dest.name);
            item["local"] = json!(dest.remote.is_none());
        }
        if committed {
            // The remote-tracking ref survives a failed fetch, even across restarts.
            // Always compare the current checkout against it, never reuse a Topic verdict.
            let updated = refresh(repo, dest.clone(), remote_check).await;
            let stale = updated.is_err();
            let _ = classify(repo, &updated.unwrap_or(dest), &mut out, stale).await;
        }
    }
    for item in out.values_mut().filter(|v| v["state"] == "committed") {
        item["state"] = json!("unknown");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topic::NewTopic;
    use std::fs;

    #[test]
    fn finishing_a_turn_keeps_the_checkout_visible_during_rescan() {
        let mut project = Project::default();
        let mut topic = Topic {
            id: "topic".into(),
            tree: "checkout".into(),
            finished: None,
            reviews: vec![],
        };
        let dirty = json!({"state":"dirty"});
        project
            .results
            .insert(topic.id.clone(), (topic.clone(), dirty.clone()));
        let mut row = json!({});
        assert!(project.apply_cached(&topic, &mut row));
        topic.finished = Some(1);
        let mut row = json!({});
        assert!(!project.apply_cached(&topic, &mut row));
        assert_eq!(row["git"], dirty);
        project
            .results
            .insert(topic.id.clone(), (topic.clone(), Value::Null));
        let mut row = json!({});
        assert!(project.apply_cached(&topic, &mut row));
        assert!(row.get("git").is_none());
        topic.tree = "another".into();
        assert!(!project.apply_cached(&topic, &mut row));
        assert_eq!(row["git"]["state"], "checking");
    }

    #[test]
    fn git_checks_are_scheduled_once_per_interval_and_scope_both_markers() {
        let state = State {
            version: 7,
            ..Default::default()
        };
        let mut board = json!({"revision":"idle", "progress_key":"active"});
        state.stamp(&mut board, true);
        assert_eq!(board["revision"], "git-7-idle");
        assert_eq!(board["progress_key"], "git-7-active");
        state.stamp(&mut board, false);
        assert_eq!(board, json!({}));
        let mut project = Project::default();
        assert!(project.due());
        project.scanned = Some(Instant::now());
        assert!(!project.due());
        project.scanned = Some(Instant::now() - SCAN_INTERVAL);
        assert!(project.due());
        project.scanning = Some(Instant::now());
        assert!(!project.due());
    }

    #[tokio::test]
    async fn checks_topic_head_against_real_local_and_remote_history() -> Result<()> {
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
        let (_, initial) = super::super::prepare(&repo, &tree, false, None).await?;
        let topics = [Topic {
            id: id.clone(),
            tree: tree.clone(),
            finished: Some(1),
            reviews: vec![],
        }];
        // A pre-upgrade checkout has no persisted base. Its reflog supplies it once.
        assert!(scan(&db, &repo, &topics, &mut None).await[&id].is_null());
        git(&tree, &["reflog", "expire", "--expire=now", "--all"]).await?;
        assert_eq!(
            branch_base(&db, &repo, &topics[0].id, None).await?,
            initial.unwrap()
        );
        git(&tree, &["switch", "-c", "fix/issue"]).await?;
        fs::write(tree.join("new"), "test")?;
        assert_eq!(
            scan(&db, &repo, &topics, &mut None).await[&id],
            json!({"state":"dirty","target":"trunk","local":false})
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
        git(&tree, &["switch", "--detach"]).await?;
        git(&repo, &["remote", "set-url", "origin", "../missing"]).await?;
        let mut offline = None;
        let cached = scan(&db, &repo, &topics, &mut offline).await;
        assert_eq!(cached[&id]["state"], "merged");
        assert_eq!(cached[&id]["stale"], true);
        git(&tree, &["commit", "--allow-empty", "-m", "offline"]).await?;
        let changed = scan(&db, &repo, &topics, &mut offline).await;
        assert_eq!(changed[&id]["state"], "pending");
        assert_ne!(changed[&id]["oid"], head);
        git(&tree, &["switch", "--detach", &head]).await?;
        git(&repo, &["remote", "set-url", "origin", "../origin"]).await?;
        let recovered = scan(&db, &repo, &topics, &mut None).await;
        assert_eq!(recovered[&id]["state"], "merged");
        assert!(recovered[&id].get("stale").is_none());
        git(&tree, &["branch", "-d", "fix/issue"]).await?;
        assert_eq!(
            scan(&db, &repo, &topics, &mut checked).await[&id]["state"],
            "merged"
        );
        fs::write(tree.join("new"), "changed again")?;
        assert_eq!(
            scan(&db, &repo, &topics, &mut checked).await[&id]["state"],
            "dirty"
        );
        git(&tree, &["restore", "new"]).await?;
        git(&tree, &["switch", &branch(&tree)?]).await?;
        git(&tree, &["merge", "--ff-only", &head]).await?;
        git(&repo, &["worktree", "remove", tree.to_str().unwrap()]).await?;
        assert_eq!(
            scan(&db, &repo, &topics, &mut checked).await[&id]["state"],
            "merged"
        );
        git(&repo, &["remote", "set-url", "origin", "../missing"]).await?;
        git(&repo, &["update-ref", "-d", "refs/remotes/origin/trunk"]).await?;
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
