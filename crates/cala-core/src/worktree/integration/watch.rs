// Native events only invalidate data. The next board read drains the set, so
// background editors, builds and checkouts cannot queue one Git job per file.
use super::{branch, git, Results, Topic};
use anyhow::Result;
use notify::{Config, Event, EventKindMask, PathOp, RecommendedWatcher, Watcher};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct Changes {
    pub topics: HashSet<String>,
    // Only keep the most recent ordinary write. Git metadata is urgent.
    pub writes: HashMap<String, Instant>,
    pub refs: bool,
    pub rebuild: bool,
    pub all: bool,
}

// The clock belongs to a Topic, never to the project. A busy checkout cannot
// block another one or get flushed early by a remote refresh.
#[derive(Default)]
pub(super) struct Schedule {
    checked: HashMap<String, Instant>,
    retries: HashMap<String, (Instant, Duration)>,
}

impl Schedule {
    pub fn checked(&mut self, id: &str) {
        self.checked.insert(id.to_owned(), Instant::now());
    }

    pub fn retry_due(&self, id: &str) -> bool {
        self.retries
            .get(id)
            .is_some_and(|(at, _)| Instant::now() >= *at)
    }

    pub fn has_retry(&self) -> bool {
        self.retries.values().any(|(at, _)| Instant::now() >= *at)
    }

    pub fn finish(&mut self, results: &HashMap<String, serde_json::Value>, started: Instant) {
        self.checked.retain(|id, _| results.contains_key(id));
        self.retries
            .retain(|id, _| results.get(id).is_some_and(|v| v["state"] == "unknown"));
        let now = Instant::now();
        for (id, git) in results {
            if git["state"] != "unknown" {
                continue;
            }
            let delay = match self.retries.get(id) {
                Some((at, _)) if started < *at => continue,
                Some((_, delay)) => (*delay * 2).min(super::WATCH_RETRY),
                None => Duration::from_secs(30),
            };
            self.retries.insert(id.clone(), (now + delay, delay));
        }
    }

    fn ready(&self, id: &str, write: Instant, previous: &Results, now: Instant) -> bool {
        let Some((topic, git)) = previous.get(id) else {
            return true;
        };
        let Some(checked) = self.checked.get(id) else {
            return true;
        };
        let age = now.duration_since(*checked);
        // Once dirty, wait for writes to settle before checking for a revert.
        // Only a previously clean checkout needs a deadline to discover edits.
        let dirty = git["state"] == "dirty";
        if !dirty && age >= Duration::from_secs(30) {
            return true;
        }
        let quiet = now.duration_since(write);
        if dirty || topic.finished.is_none() {
            age >= Duration::from_secs(5) && quiet >= Duration::from_secs(2)
        } else {
            age >= Duration::from_secs(2) && quiet >= Duration::from_millis(500)
        }
    }
}

impl Changes {
    fn ready(&self, schedule: &Schedule, results: &Results, now: Instant) -> bool {
        self.all
            || self.refs
            || !self.topics.is_empty()
            || self
                .writes
                .iter()
                .any(|(id, write)| schedule.ready(id, *write, results, now))
    }

    fn drain(&mut self, schedule: &Schedule, results: &Results, now: Instant) -> Self {
        let mut due = std::mem::take(self);
        let mut writes = std::mem::take(&mut due.writes);
        writes.retain(|id, write| {
            if due.all || due.topics.contains(id) || schedule.ready(id, *write, results, now) {
                due.topics.insert(id.clone());
                false
            } else {
                true
            }
        });
        self.writes = writes;
        due
    }
}

pub(super) struct Monitor {
    _watcher: RecommendedWatcher,
    pending: Arc<Mutex<Changes>>,
}

impl Monitor {
    pub fn invalidated(&self, id: &str) -> bool {
        let pending = self.pending.lock().unwrap();
        pending.all
            || pending.refs
            || pending.topics.contains(id)
            || pending.writes.contains_key(id)
    }

    // A task finishing can force an inspection before its writes settle.
    // Consume them here, keeping events that arrive during the inspection.
    pub fn inspecting(&self, id: &str) {
        self.pending.lock().unwrap().writes.remove(id);
    }

    pub fn changed(&self, schedule: &Schedule, results: &Results) -> bool {
        self.pending
            .lock()
            .unwrap()
            .ready(schedule, results, Instant::now())
    }

    pub fn take(&self, schedule: &Schedule, results: &Results) -> Changes {
        self.pending
            .lock()
            .unwrap()
            .drain(schedule, results, Instant::now())
    }

    pub async fn start(root: &Path, topics: Vec<Topic>, old: Option<&Self>) -> Result<Self> {
        // Overlap subscriptions and keep deferred writes across watcher rebuilds.
        let pending = old.map(|m| m.pending.clone()).unwrap_or_default();
        let common = git(
            root,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )
        .await?;
        tokio::task::spawn_blocking(move || Self::install(common.into(), topics, pending)).await?
    }

    fn install(common: PathBuf, topics: Vec<Topic>, pending: Arc<Mutex<Changes>>) -> Result<Self> {
        let mut paths = Paths {
            common,
            ..Default::default()
        };
        let mut ops = vec![
            PathOp::watch_non_recursive(&paths.common),
            PathOp::watch_recursive(paths.common.join("refs")),
        ];
        let mut parents = HashSet::new();
        for topic in topics {
            let tree = &topic.tree;
            // A retired checkout can reappear without its branch changing.
            if let Some(parent) = tree.parent().filter(|p| p.is_dir()) {
                parents.insert(parent.to_owned());
            }
            paths.trees.insert(tree.clone(), topic.id.clone());
            let name = branch(tree)?;
            paths.files.insert(
                paths.common.join(super::super::snapshot::reference(&name)),
                topic.id.clone(),
            );
            let mut reference = format!("refs/heads/{name}");
            if tree.is_dir() {
                ops.push(PathOp::watch_recursive(tree));
                // Linked worktrees keep HEAD and the index outside the checkout.
                let dotgit = fs::read_to_string(tree.join(".git"))?;
                let admin = tree
                    .join(
                        dotgit
                            .trim_end()
                            .strip_prefix("gitdir: ")
                            .ok_or_else(|| anyhow::anyhow!("Missing worktree gitdir"))?,
                    )
                    .canonicalize()?;
                let head = admin.join("HEAD");
                if let Some(current) = fs::read_to_string(&head)?.trim_end().strip_prefix("ref: ") {
                    reference = current.to_owned();
                }
                paths.files.insert(head, topic.id.clone());
                paths.files.insert(admin.join("index"), topic.id.clone());
                ops.push(PathOp::watch_non_recursive(admin));
            }
            paths.files.insert(paths.common.join(reference), topic.id);
        }
        ops.extend(parents.into_iter().map(PathOp::watch_non_recursive));
        let events = pending.clone();
        let config = Config::default()
            .with_follow_symlinks(false)
            .with_event_kinds(EventKindMask::CORE)
            .with_fsevent_latency(Duration::from_millis(150));
        let mut watcher = RecommendedWatcher::new(
            move |event: notify::Result<Event>| {
                let mut changes = events.lock().unwrap();
                match event {
                    Ok(e) if !e.need_rescan() => {
                        for path in e.paths {
                            paths.record(&path, &mut changes);
                        }
                    }
                    _ => changes.all = true,
                }
            },
            config,
        )?;
        watcher.update_paths(ops)?;
        Ok(Self {
            _watcher: watcher,
            pending,
        })
    }
}

#[derive(Default)]
struct Paths {
    common: PathBuf,
    trees: HashMap<PathBuf, String>,
    files: HashMap<PathBuf, String>,
}

impl Paths {
    fn record(&self, path: &Path, changes: &mut Changes) {
        if let Some(id) = self.files.get(path) {
            changes.topics.insert(id.clone());
            changes.rebuild |= path.ends_with("HEAD");
        }
        if let Ok(relative) = path.strip_prefix(&self.common) {
            // Ignore Git's transient locks, FETCH_HEAD and object writes.
            if relative == Path::new("packed-refs") {
                changes.all = true;
            } else if relative == Path::new("config")
                || relative == Path::new("HEAD")
                || (relative.starts_with("refs")
                    && path.extension().is_none_or(|ext| ext != "lock"))
            {
                changes.refs = true;
            }
        } else if let Some((tree, id)) = path.ancestors().find_map(|p| self.trees.get_key_value(p))
        {
            if path == tree || path.ends_with(".git") {
                changes.rebuild = true;
                changes.topics.insert(id.clone());
            } else if let Some(write) = changes.writes.get_mut(id) {
                *write = Instant::now();
            } else {
                changes.writes.insert(id.clone(), Instant::now());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worktree::integration::Project;
    use std::time::Instant;

    async fn wait(project: &Project, ready: impl Fn(&Changes) -> bool) -> Changes {
        tokio::time::timeout(Duration::from_secs(5), async {
            let monitor = project.checks.monitor.as_ref().unwrap();
            while !project.due() || !ready(&monitor.pending.lock().unwrap()) {
                tokio::time::sleep(Duration::from_millis(40)).await;
            }
            monitor.take(&project.checks.schedule, &project.results)
        })
        .await
        .expect("missing native filesystem event")
    }

    #[test]
    fn other_topics_cannot_advance_or_postpone_failed_checks() {
        let mut schedule = Schedule::default();
        let mut results = HashMap::from([("a".to_owned(), serde_json::json!({"state":"unknown"}))]);
        schedule.finish(&results, Instant::now());
        let first = schedule.retries["a"];
        assert_eq!(first.1, Duration::from_secs(30));
        results.insert("b".into(), serde_json::json!({"state":"dirty"}));
        for _ in 0..30 {
            schedule.finish(&results, Instant::now());
            assert_eq!(schedule.retries["a"], first);
            assert!(!schedule.has_retry());
        }
        for delay in [60, 120, 240, 300, 300] {
            schedule.retries.get_mut("a").unwrap().0 = Instant::now();
            assert!(schedule.has_retry());
            assert!(schedule.retry_due("a"));
            assert!(!schedule.retry_due("b"));
            schedule.finish(&results, Instant::now());
            assert_eq!(schedule.retries["a"].1, Duration::from_secs(delay));
        }
        results.insert("a".into(), serde_json::Value::Null);
        schedule.finish(&results, Instant::now());
        assert!(schedule.retries.is_empty());
    }

    #[test]
    fn continuous_writes_do_not_starve_other_topics_or_force_a_scan_on_every_poll() {
        let start = Instant::now();
        let mut schedule = Schedule::default();
        let mut results = Results::new();
        let mut pending = Changes::default();
        for (id, finished, git) in [
            ("active", None, serde_json::Value::Null),
            ("dirty", Some(1), serde_json::json!({"state":"dirty"})),
            ("idle", Some(1), serde_json::Value::Null),
        ] {
            let topic = Topic {
                id: id.into(),
                tree: id.into(),
                finished,
                reviews: vec![],
            };
            results.insert(id.to_owned(), (topic, git));
            schedule.checked.insert(id.to_owned(), start);
        }
        // A remote update or another Topic becoming ready must leave the
        // deferred writes pending. Each burst occupies a single slot.
        pending.writes.insert("idle".into(), start);
        for tick in 1..=300 {
            let now = start + Duration::from_millis(tick * 100);
            for id in ["active", "dirty"] {
                pending.writes.insert(id.into(), now);
            }
            pending.refs = tick == 10;
            assert_eq!(
                pending.ready(&schedule, &results, now),
                matches!(tick, 10 | 20 | 300)
            );
            let due = pending.drain(&schedule, &results, now);
            match tick {
                20 => assert_eq!(due.topics, HashSet::from(["idle".to_owned()])),
                300 => assert_eq!(due.topics, HashSet::from(["active".to_owned()])),
                _ => assert!(due.topics.is_empty()),
            }
        }
        // Continuous writes on an already dirty checkout have no deadline.
        for second in 31..=120 {
            let now = start + Duration::from_secs(second);
            assert!(!pending.ready(&schedule, &results, now));
            pending.writes.insert("dirty".into(), now);
        }
        let last = start + Duration::from_secs(120);
        assert!(!pending.ready(&schedule, &results, last + Duration::from_secs(1)));
        let settled = pending.drain(&schedule, &results, last + Duration::from_secs(2));
        assert_eq!(settled.topics, HashSet::from(["dirty".to_owned()]));
        assert!(pending.writes.is_empty());
        assert!(!pending.ready(&schedule, &results, last + Duration::from_secs(60)));

        let start = last + Duration::from_secs(60);
        schedule.checked.insert("dirty".into(), start);
        pending
            .writes
            .insert("dirty".into(), start + Duration::from_secs(4));
        assert!(!pending.ready(&schedule, &results, start + Duration::from_secs(5)));
        assert!(pending.ready(&schedule, &results, start + Duration::from_secs(6)));
        pending.topics.insert("dirty".into());
        let urgent = pending.drain(&schedule, &results, start + Duration::from_secs(4));
        assert!(urgent.topics.contains("dirty"));
        assert!(pending.writes.is_empty());
    }

    #[tokio::test]
    async fn watches_linked_checkout_and_refs_without_idle_rescans() -> Result<()> {
        let root = tempfile::tempdir()?;
        let repo = root.path().join("repo");
        git(root.path(), &["init", "-b", "main", "repo"]).await?;
        git(&repo, &["config", "user.email", "test@example.invalid"]).await?;
        git(&repo, &["config", "user.name", "Test"]).await?;
        git(&repo, &["commit", "--allow-empty", "-m", "base"]).await?;
        let mut topics = Vec::new();
        for name in ["one", "two"] {
            let tree = root.path().join(name);
            git(
                &repo,
                &[
                    "worktree",
                    "add",
                    "-b",
                    &branch(&tree)?,
                    tree.to_str().unwrap(),
                ],
            )
            .await?;
            topics.push(Topic {
                id: name.into(),
                tree,
                finished: None,
                reviews: vec![],
            });
        }
        let mut project = Project {
            scanned: Some(Instant::now() - Duration::from_secs(3600)),
            ..Default::default()
        };
        let one = topics[0].tree.clone();
        project.checks.monitor = Some(Monitor::start(&repo, topics, None).await?);
        assert!(!project.due());
        fs::create_dir(one.join("src"))?;
        for i in 0..20 {
            fs::write(one.join("src/lib"), i.to_string())?;
        }
        let monitor = project.checks.monitor.as_ref().unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            while !monitor.invalidated("one") {
                tokio::time::sleep(Duration::from_millis(40)).await;
            }
        })
        .await?;
        assert!(!monitor.invalidated("two"));
        let changes = wait(&project, |c| c.writes.contains_key("one")).await;
        assert_eq!(changes.topics, HashSet::from(["one".to_owned()]));
        assert!(!changes.all);
        git(&one, &["add", "."]).await?;
        git(&one, &["commit", "-m", "change"]).await?;
        wait(&project, |c| c.refs && c.topics.contains("one")).await;
        git(&repo, &["merge", "--ff-only", "cala/one"]).await?;
        let changes = wait(&project, |c| c.refs).await;
        assert!(changes.refs && !changes.all);
        git(&one, &["switch", "-c", "fix/new"]).await?;
        wait(&project, |c| c.rebuild && c.topics.contains("one")).await;
        Ok(())
    }
}
