use crate::Db;
use anyhow::Result;
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
};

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
    bytes: u64,
    #[cfg(unix)]
    links: HashSet<(u64, u64)>,
}

impl Usage {
    fn visit(&mut self, path: &Path) -> io::Result<()> {
        let meta = match fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if !meta.is_dir() && meta.nlink() > 1 && !self.links.insert((meta.dev(), meta.ino())) {
                return Ok(());
            }
            self.bytes += meta.blocks() * 512;
        }
        #[cfg(not(unix))]
        if meta.is_file() {
            self.bytes += meta.len();
        }
        if meta.is_dir() {
            match fs::read_dir(path) {
                Ok(items) => {
                    for item in items {
                        self.visit(&item?.path())?;
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                Err(e) => return Err(e),
            }
        }
        Ok(())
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

pub(crate) fn usage(db: &Db, root: &Path, mut progress: impl FnMut(usize)) -> Result<DiskUsage> {
    let mut paths = HashSet::new();
    let mut usage = Usage::default();
    let mut totals = HashMap::<String, (usize, u64)>::new();
    for tree in managed(db, root)? {
        let path = tree.path;
        if path.symlink_metadata().is_ok_and(|m| m.is_dir())
            && path.join(".git").is_file()
            && paths.insert(path.clone())
        {
            let start = usage.bytes;
            usage.visit(&path)?;
            let total = totals.entry(tree.id).or_default();
            total.0 += 1;
            total.1 += usage.bytes - start;
            progress(paths.len());
        }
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
        bytes: usage.bytes,
        topics,
    })
}
