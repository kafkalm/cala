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

mod watch;
use watch::Monitor;

const WATCH_RETRY: Duration = Duration::from_secs(300);
const EVENT_INTERVAL: Duration = Duration::from_millis(500);
type Results = HashMap<String, (Topic, Value)>;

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
    focused: bool,
    scanning: Option<Instant>,
    scanned: Option<Instant>,
    checks: Checks,
    results: Results,
}

#[derive(Default)]
struct Checks {
    monitor: Option<Monitor>,
    retry_watch: Option<Instant>,
    schedule: watch::Schedule,
    target: Option<Target>,
    remote: Option<(Instant, bool)>,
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
        if self.scanning.is_some() {
            return false;
        }
        let Some(at) = self.scanned else { return true };
        if self
            .checks
            .monitor
            .as_ref()
            .is_some_and(|m| m.changed(&self.checks.schedule, &self.results))
            && at.elapsed() >= EVENT_INTERVAL
        {
            return true;
        }
        if self.checks.schedule.has_retry()
            || self.checks.retry_watch.is_some_and(|t| Instant::now() >= t)
        {
            return true;
        }
        self.checks.remote.is_some_and(|check| !recent(check))
            && self
                .results
                .values()
                .any(|(topic, v)| needs_remote(topic, v, self.focused))
    }

    fn start(&mut self, app: &Arc<App>, id: &str, topics: Vec<Topic>) {
        let started = Instant::now();
        self.scanning = Some(started);
        let root = self.root.clone();
        let mut checks = std::mem::take(&mut self.checks);
        let focused = std::mem::take(&mut self.focused);
        let previous = self.results.clone();
        let app = app.clone();
        let id = id.to_owned();
        tokio::spawn(async move {
            let mut results = checks
                .update(&app.db, &root, &topics, previous, focused)
                .await;
            for topic in &topics {
                if !topic.reviews.is_empty()
                    && checks
                        .confirm_merge(&app.db, &root, topic, &results[&topic.id])
                        .await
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
            // A refresh in this scan also satisfies any concurrent focus hint.
            project.focused &= checks.remote.is_some_and(|check| !recent(check));
            project.checks = checks;
            if project.results != next {
                project.results = next;
                state.version += 1;
            }
        });
    }
}

impl State {
    // Even an unchanged board drains native events and checks remote freshness.
    // Only changed results invalidate the snapshot.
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
    // A foreground hint piggybacks on a board read, including conditional reads.
    // Keep it pending if another check is already in flight.
    pub(crate) fn git_focus(&self, space: Option<&str>, project: &str) {
        let mut state = self.worktrees.integration.0.lock().unwrap();
        for (id, entry) in &mut state.projects {
            if space.is_none_or(|s| s == entry.space) && (project == "ALL" || project == id) {
                entry.focused = entry.scanning.is_some()
                    || entry.checks.remote.is_some_and(|check| !recent(check));
            }
        }
    }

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
        if view == BoardView::Initial {
            // No timeline yet. Do not evict cached Git observations.
            self.extensions.project(self, &mut board)?;
            return Ok(board);
        }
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

#[derive(Clone, PartialEq, Eq)]
struct Target {
    name: String,
    local: Option<String>,
    upstream: Option<String>,
    remote: Option<String>,
}

pub(crate) async fn graph_base(repo: &Path) -> Option<String> {
    let target = target(repo).await.ok()?;
    target.upstream.or(target.local)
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
        let Some(oid) = retained.as_ref().and_then(|refs| refs.get(&reference)) else {
            // Historical evidence is not a live ref. Do not keep polling a
            // deliberately expired checkout or classify its old SHA again.
            let key = super::tree_key(&t.tree);
            let (head, at): (String, i64) =
                db.0.lock()
                    .unwrap()
                    .query_row(
                        "SELECT head,expired_at FROM expired_worktrees WHERE topic_id=? AND tree=?",
                        rusqlite::params![t.id, key.to_str()],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .context("Missing retained branch")?;
            return Ok(json!({"state":"merged","expired_oid":head,"expired_at":at}));
        };
        oid.to_owned()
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
    let mut upstream = merged(repo, tip, &heads).await?;
    let mut local = match dest.local.as_deref() {
        Some(local) if local != tip => merged(repo, local, &heads).await?,
        _ => HashSet::new(),
    };
    let missing: HashSet<_> = heads
        .into_iter()
        .filter(|oid| !upstream.contains(*oid))
        .collect();
    if !missing.is_empty() {
        // Never lose a known ancestry result when optional Git evidence is missing.
        let matches = rewritten(repo, dest, &missing).await.unwrap_or_default();
        include_rewrites(repo, tip, &matches, &mut upstream).await;
        if let Some(branch) = dest.local.as_deref().filter(|b| *b != tip) {
            include_rewrites(repo, branch, &matches, &mut local).await;
        }
        for oid in missing {
            if !upstream.contains(oid) && same_files(repo, oid, tip).await.unwrap_or(false) {
                upstream.insert(oid.to_owned());
            } else if let Some(branch) = dest.local.as_deref().filter(|b| *b != tip) {
                if !upstream.contains(oid)
                    && !local.contains(oid)
                    && same_files(repo, oid, branch).await.unwrap_or(false)
                {
                    local.insert(oid.to_owned());
                }
            }
        }
    }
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

// Even a squash with a new message can be verified when every path changed
// on the Topic side of the fork now matches the target, including deletes.
async fn same_files(repo: &Path, head: &str, tip: &str) -> Result<bool> {
    let paths = |range: String| async move {
        git(
            repo,
            &[
                "diff",
                "--name-only",
                "--no-renames",
                "--ignore-submodules=none",
                "-z",
                &range,
                "--",
            ],
        )
        .await
    };
    let touched = paths(format!("{tip}...{head}")).await?;
    if touched.is_empty() {
        return Ok(false);
    }
    let touched: HashSet<_> = touched.split_terminator('\0').collect();
    let different = paths(format!("{tip}..{head}")).await?;
    Ok(!different
        .split_terminator('\0')
        .any(|path| touched.contains(path)))
}

// A rebase entry alone proves nothing if the destination branch later moved away.
async fn include_rewrites(
    repo: &Path,
    tip: &str,
    matches: &HashMap<String, String>,
    result: &mut HashSet<String>,
) {
    if matches.is_empty() {
        return;
    }
    let heads: Vec<_> = matches.values().map(String::as_str).collect();
    if let Ok(reachable) = merged(repo, tip, &heads).await {
        for (old, new) in matches {
            if reachable.contains(new) {
                result.insert(old.clone());
            }
        }
    }
}

// Rebase may change blob IDs and hunk offsets. Keep paths, modes, function
// headings, whitespace and the ordered additions/deletions for the entire range.
async fn changes(repo: &Path, range: &str) -> Result<String> {
    let diff = git(
        repo,
        &[
            "diff",
            "--no-color",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            "--binary",
            "-U0",
            range,
            "--",
        ],
    )
    .await?;
    let mut patch = String::new();
    for line in diff.split_inclusive('\n') {
        if line.starts_with("index ") {
            continue;
        }
        if let Some(hunk) = line.strip_prefix("@@ ") {
            patch.push_str(hunk.split_once(" @@").context("Invalid diff hunk")?.1);
        } else {
            patch.push_str(line);
        }
    }
    Ok(patch)
}

async fn same_change(repo: &Path, old: &str, onto: &str, new: &str) -> Result<bool> {
    let before = changes(repo, &format!("{onto}...{old}")).await?;
    Ok(!before.is_empty() && before == changes(repo, &format!("{onto}..{new}")).await?)
}

async fn rewritten(
    repo: &Path,
    dest: &Target,
    missing: &HashSet<&str>,
) -> Result<HashMap<String, String>> {
    let mut matches = HashMap::new();
    let branch = format!("refs/heads/{}", dest.name);
    let log = git(repo, &["reflog", "show", "--format=%H%x09%gs", &branch])
        .await
        .unwrap_or_default();
    let prefix = format!("rebase (finish): {branch} onto ");
    let entries: Vec<_> = log
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .collect();
    for pair in entries.windows(2) {
        let [(new, action), (old, _)] = pair else {
            continue;
        };
        let Some(onto) = action.strip_prefix(&prefix) else {
            continue;
        };
        if missing.contains(old)
            && !matches.contains_key(*old)
            && onto.len() == old.len()
            && onto.bytes().all(|b| b.is_ascii_hexdigit())
            && same_change(repo, old, onto, new).await.unwrap_or(false)
        {
            matches.insert(old.to_string(), new.to_string());
        }
    }

    // A clone or expired reflog may have no old tip. Author identity, original
    // timestamp and subject only shortlist candidates. Compare the *whole* Topic
    // delta so replaying just its last commit cannot close it.
    let format = "--format=%H%x09%at %ae %s";
    if matches.len() == missing.len() {
        return Ok(matches);
    }
    let mut args = vec!["log", "--no-walk", format];
    args.extend(
        missing
            .iter()
            .copied()
            .filter(|oid| !matches.contains_key(*oid)),
    );
    let originals = git(repo, &args).await?;
    let mut args = vec![
        "log",
        "--max-count=256",
        "--no-merges",
        format,
        dest.upstream.as_deref().context("Missing target")?,
    ];
    args.extend(dest.local.as_deref());
    let history = git(repo, &args).await?;
    for (old, key) in originals.lines().filter_map(|line| line.split_once('\t')) {
        for (new, candidate) in history.lines().filter_map(|line| line.split_once('\t')) {
            if old != new
                && key == candidate
                && same_change(repo, old, &format!("{new}^"), new)
                    .await
                    .unwrap_or(false)
            {
                matches.insert(old.to_owned(), new.to_owned());
                break;
            }
        }
    }
    Ok(matches)
}

fn recent((at, ok): (Instant, bool)) -> bool {
    at.elapsed() < Duration::from_secs(if ok { 90 } else { 30 })
}

fn needs_remote(topic: &Topic, git: &Value, focused: bool) -> bool {
    match git["state"].as_str() {
        Some("pending" | "unpushed" | "committed") => true,
        Some("merged") => git["expired_at"].is_null() && (focused || !topic.reviews.is_empty()),
        _ => false,
    }
}

async fn refresh(
    repo: &Path,
    dest: Target,
    remote_check: &mut Option<(Instant, bool)>,
) -> Result<Target> {
    let Some(remote) = &dest.remote else {
        *remote_check = None;
        return Ok(dest);
    };
    if let Some((_, ok)) = remote_check.filter(|check| recent(*check)) {
        anyhow::ensure!(ok, "Remote unavailable");
        return Ok(dest);
    }
    let name = &dest.name;
    // Mirror rewrites in the remote-tracking ref only, never in local main.
    let spec = format!("+refs/heads/{name}:refs/remotes/{remote}/{name}");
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
    let updated = match result {
        Ok(Ok(_)) => target(repo).await,
        Ok(Err(err)) => Err(err),
        Err(err) => Err(err.into()),
    };
    *remote_check = Some((Instant::now(), updated.is_ok()));
    updated
}

impl Checks {
    // Clearing a reminder is permanent. A fetch may have taken seconds, and
    // native notifications can still be in transit when it returns.
    async fn confirm_merge(&self, db: &Db, repo: &Path, topic: &Topic, git: &Value) -> bool {
        let changed = || {
            self.monitor
                .as_ref()
                .is_some_and(|m| m.invalidated(&topic.id))
        };
        git["state"] == "merged"
            && git["stale"] != true
            && !changed()
            && inspect(db, repo, topic, &mut None)
                .await
                .is_ok_and(|now| now["state"] == "committed" && now["oid"] == git["oid"])
            && !changed()
    }

    async fn update(
        &mut self,
        db: &Db,
        repo: &Path,
        topics: &[Topic],
        mut previous: Results,
        focused: bool,
    ) -> HashMap<String, Value> {
        let started = Instant::now();
        let changed = self
            .monitor
            .as_ref()
            .map(|m| m.take(&self.schedule, &previous))
            .unwrap_or_else(|| watch::Changes {
                all: self.retry_watch.is_none_or(|t| started >= t),
                ..Default::default()
            });
        let membership = topics.len() != previous.len()
            || topics.iter().any(|t| {
                previous
                    .get(&t.id)
                    .is_none_or(|(old, _)| old.tree != t.tree)
            });
        if membership || changed.all || changed.rebuild {
            // Install before inspecting. Events during status/fetch stay queued for
            // the next read, including events on the old stream during handover.
            self.monitor = Monitor::start(repo, topics.to_vec(), self.monitor.as_ref())
                .await
                .map_err(|err| eprintln!("Watching {}: {err}", repo.display()))
                .ok();
            self.retry_watch = self.monitor.is_none().then(|| Instant::now() + WATCH_RETRY);
        }
        let mut out = HashMap::new();
        let mut retained = None;
        for topic in topics {
            let cached = previous.remove(&topic.id);
            if let Some((old, value)) = &cached {
                // On completion flush deferred writes, but do not repeat a
                // check when this checkout was already up to date.
                let finish_pending = topic.finished.is_some()
                    && old.finished != topic.finished
                    && self
                        .monitor
                        .as_ref()
                        .is_none_or(|m| m.invalidated(&topic.id));
                if old.tree == topic.tree
                    && !finish_pending
                    && !changed.all
                    && !changed.topics.contains(&topic.id)
                    && !self.schedule.retry_due(&topic.id)
                {
                    out.insert(topic.id.clone(), value.clone());
                    continue;
                }
            }
            if let Some(monitor) = &self.monitor {
                monitor.inspecting(&topic.id);
            }
            let mut value = inspect(db, repo, topic, &mut retained)
                .await
                .unwrap_or_else(|_| json!({"state":"unknown"}));
            self.schedule.checked(&topic.id);
            // Ignored build output can trigger a status read without changing HEAD.
            // Reuse its verdict until the target moves.
            if let Some((_, old)) = cached {
                if value["state"] == "committed"
                    && value["oid"] == old["oid"]
                    && old["state"] != "unknown"
                {
                    value = old;
                }
            }
            out.insert(topic.id.clone(), value);
        }
        let committed = out.values().any(|v| v["oid"].is_string());
        if !committed && !out.values().any(|v| v["state"] == "dirty") {
            self.target = None;
            self.schedule.finish(&out, started);
            return out;
        }
        let mut current = if changed.refs || changed.all || self.target.is_none() {
            target(repo).await.ok()
        } else {
            self.target.clone()
        };
        if current.as_ref().is_none_or(|dest| {
            dest.remote.is_none()
                || self
                    .target
                    .as_ref()
                    .is_some_and(|old| old.remote != dest.remote || old.name != dest.name)
        }) {
            self.remote = None;
        }
        if let Some(dest) = &current {
            for item in out.values_mut().filter(|v| v["state"] == "dirty") {
                item["target"] = json!(dest.name);
                item["local"] = json!(dest.remote.is_none());
            }
        }
        if committed {
            let fetch = self.remote.is_none()
                || topics.iter().any(|t| needs_remote(t, &out[&t.id], focused));
            if let Some(dest) = current.as_ref().filter(|_| fetch) {
                // A remote-only change has no local file event. Fetch on demand,
                // keeping the last tracking ref usable while offline.
                if let Ok(updated) = refresh(repo, dest.clone(), &mut self.remote).await {
                    current = Some(updated);
                }
            }
            let stale = self.remote.is_some_and(|(_, ok)| !ok);
            let same_upstream =
                current
                    .as_ref()
                    .zip(self.target.as_ref())
                    .is_some_and(|(new, old)| {
                        new.remote == old.remote
                            && new.name == old.name
                            && new.upstream == old.upstream
                    });
            for item in out.values_mut().filter(|v| v["oid"].is_string()) {
                // Moving local main alone cannot undo a confirmed remote merge.
                if changed.all
                    || (current != self.target && !(same_upstream && item["state"] == "merged"))
                {
                    *item = json!({"state":"committed", "oid":item["oid"]});
                } else if stale {
                    item["stale"] = json!(true);
                } else {
                    item.as_object_mut().unwrap().remove("stale");
                }
            }
            if let Some(dest) = &current {
                if out.values().any(|v| v["state"] == "committed") {
                    let _ = classify(repo, dest, &mut out, stale).await;
                }
            }
            for item in out.values_mut().filter(|v| v["state"] == "committed") {
                item["state"] = json!("unknown");
            }
        }
        self.target = current;
        self.schedule.finish(&out, started);
        out
    }
}

#[cfg(test)]
async fn scan(
    db: &Db,
    repo: &Path,
    topics: &[Topic],
    remote_check: &mut Option<(Instant, bool)>,
) -> HashMap<String, Value> {
    let mut checks = Checks {
        remote: *remote_check,
        ..Default::default()
    };

    let out = checks.update(db, repo, topics, HashMap::new(), false).await;
    *remote_check = checks.remote;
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
    fn only_unresolved_commits_need_background_fetches() {
        let mut project = Project {
            scanned: Some(Instant::now()),
            ..Default::default()
        };
        let expired = Instant::now() - Duration::from_secs(91);
        project.checks.remote = Some((expired, true));
        let topic = Topic {
            id: "test".into(),
            tree: "test".into(),
            finished: Some(1),
            reviews: vec![],
        };
        for state in ["merged", "pending", "unpushed", "dirty", "unknown"] {
            project
                .results
                .insert(topic.id.clone(), (topic.clone(), json!({"state":state})));
            project.focused = false;
            assert_eq!(project.due(), matches!(state, "pending" | "unpushed"));
            project.focused = true;
            assert_eq!(
                project.due(),
                matches!(state, "pending" | "unpushed" | "merged")
            );
        }
        project.results.get_mut(&topic.id).unwrap().1 = json!({"state":"merged"});
        project.checks.remote = Some((Instant::now(), true));
        assert!(!project.due());
        project.checks.remote = None;
        assert!(!project.due());
    }

    #[test]
    fn git_checks_coalesce_and_scope_both_markers() {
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
        project.checks.retry_watch = Some(Instant::now());
        assert!(project.due());
        project.scanning = Some(Instant::now());
        assert!(!project.due());
    }

    #[tokio::test]
    async fn follows_a_rebased_default_branch_without_moving_the_topic() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let repo = dir.path();
        git(repo, &["init", "-b", "main"]).await?;
        git(repo, &["config", "user.email", "fixture@example.invalid"]).await?;
        git(repo, &["config", "user.name", "Fixture"]).await?;
        let path = repo.join("file");
        fs::write(&path, "one\ntwo\nthree\nfour\nfive\nsix\n")?;
        git(repo, &["add", "file"]).await?;
        git(repo, &["commit", "-m", "base"]).await?;
        git(repo, &["switch", "-c", "remote"]).await?;
        fs::write(&path, "prefix\none\ntwo\nthree\nfour\nfive\nsix\n")?;
        git(repo, &["commit", "-am", "upstream"]).await?;
        git(repo, &["switch", "-c", "cala/test", "main"]).await?;
        fs::write(&path, "one\ntwo\nthree\nfour\nfive\nchanged\n")?;
        git(repo, &["commit", "-am", "topic"]).await?;
        let head = git(repo, &["rev-parse", "HEAD"]).await?;
        git(repo, &["switch", "main"]).await?;
        git(repo, &["merge", "--ff-only", "cala/test"]).await?;
        git(repo, &["rebase", "remote"]).await?;
        let new = git(repo, &["rev-parse", "HEAD"]).await?;
        assert_ne!(head, new);
        let root = tempfile::tempdir()?;
        let tree = root.path().join("test");
        git(
            repo,
            &["worktree", "add", tree.to_str().unwrap(), "cala/test"],
        )
        .await?;
        let db = Db::open(&root.path().join("db"), root.path())?;
        let project = db.projects().project("work", repo)?;
        let id = db
            .topics()
            .draft(&NewTopic {
                project_id: project.id,
                title: "rebased".into(),
                ..Default::default()
            })?
            .id;
        let topics = [Topic {
            id: id.clone(),
            tree: tree.clone(),
            finished: Some(1),
            reviews: vec![],
        }];
        git(repo, &["remote", "add", "origin", "../unused"]).await?;
        let tracking = "refs/remotes/origin/main";
        let mut checked = Some((Instant::now(), true));
        git(repo, &["update-ref", tracking, "remote"]).await?;
        let rows = scan(&db, repo, &topics, &mut checked).await;
        assert_eq!(rows[&id]["state"], "unpushed");
        git(repo, &["update-ref", tracking, &new]).await?;
        let rows = scan(&db, repo, &topics, &mut checked).await;
        assert_eq!(rows[&id]["state"], "merged");
        assert_eq!(rows[&id]["oid"], head);
        let checks = Checks::default();
        assert!(
            checks
                .confirm_merge(&db, repo, &topics[0], &rows[&id])
                .await
        );
        // No watcher notification yet. A file changed while fetch was in flight.
        fs::write(tree.join("late"), "new work")?;
        assert!(
            !checks
                .confirm_merge(&db, repo, &topics[0], &rows[&id])
                .await
        );
        fs::remove_file(tree.join("late"))?;
        git(
            repo,
            &["reflog", "expire", "--expire=now", "refs/heads/main"],
        )
        .await?;
        let rows = scan(&db, repo, &topics, &mut checked).await;
        assert_eq!(rows[&id]["state"], "merged");

        fs::write(tree.join("file"), "follow up\n")?;
        assert_eq!(
            scan(&db, repo, &topics, &mut checked).await[&id]["state"],
            "dirty"
        );
        git(&tree, &["commit", "-am", "follow up"]).await?;
        assert_eq!(
            scan(&db, repo, &topics, &mut checked).await[&id]["state"],
            "pending"
        );

        // An amended commit retains author, date and subject, but can lose changes.
        fs::write(&path, "prefix\none\ntwo\nthree\nfour\nfive\ndifferent\n")?;
        git(repo, &["commit", "-a", "--amend", "--no-edit"]).await?;
        git(repo, &["update-ref", tracking, "HEAD"]).await?;
        git(&tree, &["switch", "--detach", &head]).await?;
        assert_eq!(
            scan(&db, repo, &topics, &mut checked).await[&id]["state"],
            "pending"
        );
        // No matching message, author date or reflog. An exact file match
        // still counts even with unrelated changes elsewhere on the target.
        fs::write(&path, fs::read(tree.join("file"))?)?;
        fs::write(repo.join("other"), "unrelated")?;
        git(repo, &["add", "other"]).await?;
        git(repo, &["commit", "-am", "squashed"]).await?;
        git(repo, &["update-ref", tracking, "HEAD"]).await?;
        assert_eq!(
            scan(&db, repo, &topics, &mut checked).await[&id]["state"],
            "merged"
        );
        Ok(())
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
        let (_, initial) =
            super::super::prepare(&Default::default(), &repo, &tree, false, None).await?;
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
        // Another device rewinds the remote branch. Only origin/trunk moves.
        let remote = root.join("origin");
        git(&remote, &["update-ref", "refs/heads/trunk", "trunk~1"]).await?;
        assert_eq!(
            scan(&db, &repo, &topics, &mut None).await[&id]["state"],
            "unpushed"
        );
        assert_eq!(git(&repo, &["rev-parse", "trunk"]).await?, head);
        assert_eq!(git(&tree, &["rev-parse", "HEAD"]).await?, head);
        git(&remote, &["update-ref", "refs/heads/trunk", &head]).await?;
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
        let mut expired = Some((Instant::now() - Duration::from_secs(100), true));
        let result = scan(&db, &repo, &topics, &mut expired).await;
        assert!(expired.is_none());
        assert_eq!(
            result[&id],
            json!({"state":"merged","oid":head,"target":"trunk","local":true})
        );
        Ok(())
    }
}
