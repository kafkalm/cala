use crate::Db;
use anyhow::Result;
use ignore::{WalkBuilder, WalkState};
#[cfg(not(target_os = "macos"))]
use std::time::SystemTime;
use std::{
    collections::{hash_map::Entry, HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

#[cfg(target_os = "macos")]
mod watch;

/// Includes older roots, race checkouts, forks and explicit base branches.
/// A Topic can share a checkout
/// across many sessions; a draft or a retired checkout consumes no directory.
pub(super) struct Managed {
    pub id: String,
    pub path: PathBuf,
    pub archived_at: Option<i64>,
    pub activity: Option<i64>,
}

pub(super) fn managed(db: &Db, root: &Path) -> Result<Vec<Managed>> {
    let conn = db.0.lock().unwrap();
    let mut statement = conn.prepare(
        "SELECT id, worktree_root, coalesce(worktree_path,id), archived_at, worktree_activity_at
         FROM topics WHERE worktree
         UNION ALL
         SELECT o.id, NULL, x.tree, o.archived_at, o.worktree_activity_at
         FROM racers x JOIN races r ON x.race=r.id JOIN topics o ON o.id=r.topic
         UNION
         SELECT o.id,NULL,e.worktree,o.archived_at,o.worktree_activity_at
         FROM task_execution e JOIN tasks t ON t.id=e.task_id JOIN topics o ON o.id=t.topic_id
         WHERE o.worktree AND e.worktree IS NOT NULL",
    )?;
    let rows = statement.query_map([], |row| {
        let custom: Option<String> = row.get(1)?;
        Ok(Managed {
            id: row.get(0)?,
            // Race and Task paths are absolute.
            path: custom
                .as_deref()
                .map(Path::new)
                .unwrap_or(root)
                .join(row.get::<_, String>(2)?),
            archived_at: row.get(3)?,
            activity: row.get(4)?,
        })
    })?;
    let mut trees = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    drop(statement);
    drop(conn);
    for tree in &mut trees {
        tree.path = super::tree_key(&tree.path);
    }
    Ok(trees)
}

#[derive(Default)]
struct Usage {
    entries: usize,
    bytes: u64,
    #[cfg(unix)]
    links: HashMap<(u64, u64), u64>,
}

impl Usage {
    fn visit(&mut self, path: &Path, progress: impl Fn(usize) -> Result<()> + Sync) -> Result<()> {
        // Parallelize within one checkout: a single dependency tree can dominate
        // the scan. Keep checkout order stable for shared hard links.
        let usage = Mutex::new(self);
        let error = OnceLock::new();
        WalkBuilder::new(path)
            .standard_filters(false)
            .threads(6)
            .build_parallel()
            .run(|| {
                Box::new(|entry| {
                    let meta = match entry.and_then(|e| e.metadata()) {
                        Ok(meta) => meta,
                        Err(e)
                            if e.io_error()
                                .is_some_and(|e| e.kind() == io::ErrorKind::NotFound) =>
                        {
                            return WalkState::Continue;
                        }
                        Err(e) => {
                            let _ = error.set(anyhow::Error::from(e));
                            return WalkState::Quit;
                        }
                    };
                    let mut usage = usage.lock().unwrap();
                    usage.add(meta);
                    usage.entries += 1;
                    if usage.entries.is_multiple_of(1024) {
                        if let Err(e) = progress(usage.entries) {
                            let _ = error.set(e);
                            return WalkState::Quit;
                        }
                    }
                    WalkState::Continue
                })
            });
        if let Some(e) = error.into_inner() {
            return Err(e);
        }
        Ok(())
    }

    // Attribute a shared file to the first checkout still present, even
    // when its previous owner has been removed since the last scan.
    fn allocated(&self, seen: &mut HashSet<(u64, u64)>) -> u64 {
        #[cfg(unix)]
        return self.bytes
            + self
                .links
                .iter()
                .filter_map(|(key, bytes)| seen.insert(*key).then_some(*bytes))
                .sum::<u64>();
        #[cfg(not(unix))]
        {
            let _ = seen;
            self.bytes
        }
    }

    fn add(&mut self, meta: fs::Metadata) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if !meta.is_dir() && meta.nlink() > 1 {
                self.links
                    .insert((meta.dev(), meta.ino()), meta.blocks() * 512);
                return;
            }
            self.bytes += meta.blocks() * 512;
        }
        #[cfg(not(unix))]
        if meta.is_file() {
            self.bytes += meta.len();
        }
    }
}

#[derive(serde::Serialize)]
pub(crate) struct DiskUsage {
    pub count: usize,
    pub bytes: u64,
    pub topics: Vec<TopicUsage>,
}

#[derive(serde::Serialize)]
pub(crate) struct TopicUsage {
    pub id: String,
    pub title: String,
    pub project: String,
    pub status: String,
    pub count: usize,
    pub bytes: u64,
}

const RESCAN_COOLDOWN: Duration = Duration::from_secs(5 * 60);

struct Measurement {
    measured: Instant,
    #[cfg(not(target_os = "macos"))]
    stamp: (Option<i64>, SystemTime),
    usage: Usage,
}

#[derive(Default)]
pub(crate) struct DiskCache {
    trees: HashMap<PathBuf, Measurement>,
    #[cfg(target_os = "macos")]
    watch: watch::Watch,
}

impl DiskCache {
    pub(crate) fn invalidate_changes(&mut self, trees: &super::Worktrees) {
        let changed = std::mem::take(&mut *trees.remeasure.lock().unwrap());
        for path in changed {
            self.trees.remove(&path);
        }
    }

    pub(crate) fn usage(
        &mut self,
        db: &Db,
        root: &Path,
        cached: bool,
        progress: impl Fn(usize, usize) -> Result<()> + Sync,
    ) -> Result<DiskUsage> {
        let mut paths = HashSet::new();
        let mut seen = HashSet::new();
        let mut totals = HashMap::<String, (usize, u64)>::new();
        let mut entries = 0;
        let mut bytes = 0;
        let mut trees = managed(db, root)?;
        trees.retain(|tree| {
            let path = &tree.path;
            path.symlink_metadata().is_ok_and(|m| m.is_dir())
                && path.join(".git").is_file()
                && paths.insert(path.clone())
        });
        self.trees.retain(|path, _| cached && paths.contains(path));
        #[cfg(target_os = "macos")]
        self.watch.track(&paths);

        for (index, tree) in trees.into_iter().enumerate() {
            let path = tree.path;
            #[cfg(not(target_os = "macos"))]
            let stamp = (tree.activity, path.symlink_metadata()?.modified()?);
            if self.trees.get(&path).is_some_and(|m| {
                let age = m.measured.elapsed();
                if age < RESCAN_COOLDOWN {
                    return false;
                }
                #[cfg(target_os = "macos")]
                {
                    !self.watch.unchanged(&path)
                }
                #[cfg(not(target_os = "macos"))]
                {
                    m.stamp != stamp || age >= Duration::from_secs(15 * 60)
                }
            }) {
                self.trees.remove(&path);
            }
            let measured = match self.trees.entry(path) {
                Entry::Occupied(e) => e.into_mut(),
                Entry::Vacant(e) => {
                    #[cfg(target_os = "macos")]
                    self.watch.arm(e.key());
                    let mut usage = Usage::default();
                    usage.visit(e.key(), |n| progress(index, entries + n))?;
                    entries += usage.entries;
                    e.insert(Measurement {
                        #[cfg(not(target_os = "macos"))]
                        stamp,
                        measured: Instant::now(),
                        usage,
                    })
                }
            };
            let size = measured.usage.allocated(&mut seen);
            let total = totals.entry(tree.id).or_default();
            total.0 += 1;
            total.1 += size;
            bytes += size;
            progress(index + 1, entries)?;
        }
        // Read current titles and states only for Topics with directories. The
        // filesystem walk should never hold the board reader or the DB writer.
        let mut topics = db.read_report(|conn| {
            let mut row = conn.prepare(
                "SELECT o.title,p.name,s.status FROM topics o JOIN projects p ON p.id=o.project_id
             JOIN topic_states s ON s.id=o.id WHERE o.id=?",
            )?;
            let mut rows = Vec::with_capacity(totals.len());
            for (id, (count, bytes)) in totals {
                let (title, project, status) =
                    row.query_row([&id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
                rows.push(TopicUsage {
                    id,
                    title,
                    project,
                    status,
                    count,
                    bytes,
                });
            }
            Ok(rows)
        })?;
        topics.sort_unstable_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.id.cmp(&b.id)));
        Ok(DiskUsage {
            count: paths.len(),
            bytes,
            topics,
        })
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, MetadataExt};

    // FSEvents can publish checkout creation after the first measurement.
    // Wait for a later event outside both trees before starting the cache's
    // own watcher. It must still see every write during and after the scan.
    #[cfg(target_os = "macos")]
    fn wait_for_setup_events(dir: &Path) -> Result<()> {
        use notify::{RecursiveMode, Watcher};
        let dir = dir.canonicalize()?;
        let marker = dir.join("setup-complete");
        let (tx, rx) = std::sync::mpsc::channel();
        let mut watcher = notify::recommended_watcher(tx)?;
        watcher.watch(&dir, RecursiveMode::NonRecursive)?;
        fs::write(&marker, [])?;
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let event = rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))??;
            if event.paths.contains(&marker) {
                return Ok(());
            }
        }
    }

    #[test]
    fn only_changed_checkouts_are_remeasured() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let db = Db::open(&tmp.path().join("db"), tmp.path())?;
        let root = tmp.path().join("worktrees");
        let mut cache = DiskCache::default();
        let mut ids = Vec::new();
        for title in ["one", "two"] {
            let id = db.topics().topic("inspiration", title)?.id;
            let path = db.topics().worktree(&id, tmp.path())?.unwrap();
            fs::create_dir_all(path.join("src/deep"))?;
            fs::write(path.join(".git"), "")?;
            fs::write(path.join("src/deep/file"), "before")?;
            ids.push(id);
        }
        #[cfg(target_os = "macos")]
        wait_for_setup_events(&root)?;
        let scanned = |cache: &mut DiskCache, cached| -> Result<usize> {
            let entries = Mutex::new(0);
            cache.usage(&db, &root, cached, |_, n| {
                *entries.lock().unwrap() = n;
                Ok(())
            })?;
            Ok(entries.into_inner().unwrap())
        };
        assert_eq!(scanned(&mut cache, true)?, 10);
        assert_eq!(scanned(&mut cache, true)?, 0);
        let tree = db
            .topics()
            .worktree(&ids[0], tmp.path())?
            .unwrap()
            .canonicalize()?;
        let measured = cache.trees[&tree].measured;
        db.topics().set_archived(&ids[0], true)?;
        #[cfg(target_os = "macos")]
        {
            let modified = tree.metadata()?.modified()?;
            assert!(cache.watch.unchanged(&tree));
            fs::write(tree.join("src/deep/file"), [1; 8192])?;
            assert_eq!(modified, tree.metadata()?.modified()?);
            let deadline = Instant::now() + Duration::from_secs(5);
            while cache.watch.unchanged(&tree) {
                assert!(Instant::now() < deadline, "missing FSEvents notification");
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        for _ in 0..3 {
            assert_eq!(scanned(&mut cache, true)?, 0);
        }
        assert_eq!(cache.trees[&tree].measured, measured);
        for m in cache.trees.values_mut() {
            m.measured -= RESCAN_COOLDOWN;
        }
        assert_eq!(scanned(&mut cache, true)?, 5);
        assert!(cache.trees[&tree].measured >= measured);
        assert_eq!(scanned(&mut cache, true)?, 0);
        assert_eq!(scanned(&mut cache, false)?, 10);
        Ok(())
    }

    #[test]
    fn large_checkout_reports_progress_and_counts_ignored_hard_links_once() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let tree = tmp.path().join("tree");
        let packages = tree.join("node_modules/.pnpm");
        fs::create_dir_all(&packages)?;
        let ignore = tree.join(".gitignore");
        fs::write(&ignore, "node_modules/\n")?;
        let file = packages.join("package");
        fs::write(&file, [1; 8192])?;
        fs::hard_link(&file, tree.join("linked"))?;
        let link = tree.join("parent");
        symlink(tmp.path(), &link)?;
        for n in 0..2048 {
            fs::File::create(packages.join(n.to_string()))?;
        }

        let mut usage = Usage::default();
        let updates = Mutex::new(Vec::new());
        usage.visit(&tree, |entries| {
            updates.lock().unwrap().push(entries);
            Ok(())
        })?;
        assert_eq!(updates.into_inner().unwrap(), [1024, 2048]);
        assert_eq!(usage.entries, 2048 + 7);
        let mut expected = 0;
        for path in [
            &tree,
            &tree.join("node_modules"),
            &packages,
            &ignore,
            &file,
            &link,
        ] {
            expected += path.symlink_metadata()?.blocks() * 512;
        }
        let mut cancelled = Usage::default();
        assert!(cancelled.visit(&tree, |_| anyhow::bail!("stop")).is_err());
        assert!(cancelled.entries < usage.entries);

        let mut seen = HashSet::new();
        assert_eq!(usage.allocated(&mut seen), expected);
        assert_eq!(
            usage.allocated(&mut seen),
            expected - file.metadata()?.blocks() * 512
        );
        Ok(())
    }
}
