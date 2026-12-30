//! Disposable projections only. A separate file keeps a board refresh from
//! contending with the session writer or invalidating its own progress key.
use super::{Timeline, Tokens};
use rusqlite::{params, Connection, Transaction};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Default)]
pub(super) struct Store {
    path: Option<PathBuf>,
    db: Option<Connection>,
}

impl Store {
    pub(super) fn new(source: &Path) -> Self {
        let path = (source != Path::new(":memory:")).then(|| {
            let mut name = source.as_os_str().to_owned();
            name.push(".cards-v1");
            PathBuf::from(name)
        });
        Self { path, db: None }
    }

    // Open lazily, only on the first metrics pass. Missing, locked or
    // unreadable caches are misses, never a reason to fail a board read.
    pub(super) fn batch(&mut self) -> Batch<'_> {
        if let Some(path) = self.path.take() {
            self.db = Self::open(path).ok();
        }
        Batch(self.db.as_mut().and_then(|db| db.transaction().ok()))
    }

    fn open(path: PathBuf) -> rusqlite::Result<Connection> {
        let db = Connection::open(path)?;
        db.busy_timeout(Duration::ZERO)?;
        db.execute_batch(
            "PRAGMA synchronous=NORMAL;
             CREATE TABLE IF NOT EXISTS clocks(task TEXT PRIMARY KEY, through INTEGER, changes TEXT);
             CREATE TABLE IF NOT EXISTS children(child TEXT PRIMARY KEY, parent TEXT, tokens TEXT);",
        )?;
        // Rotating native threads and purged tasks need no permanent
        // tombstones. Keep the most recently written rows across restarts.
        for table in ["clocks", "children"] {
            let _ = db.execute(
                &format!(
                    "DELETE FROM {table} WHERE rowid <=
                    (SELECT rowid FROM {table} ORDER BY rowid DESC LIMIT 1 OFFSET ?)"
                ),
                [super::MAX_EVENTS],
            );
        }
        Ok(db)
    }
}

#[derive(Default)]
pub(super) struct Batch<'a>(Option<Transaction<'a>>);

impl Batch<'_> {
    // Only phase changes are needed to union parallel clocks. The original
    // checkpoint still owns the start, end, scalar durations and billing.
    pub(super) fn clock(&self, task: &str, end: i64, time: &mut Timeline) -> Option<i64> {
        let mut query = self
            .0
            .as_ref()?
            .prepare_cached("SELECT through,changes FROM clocks WHERE task=? AND through<=?")
            .ok()?;
        let (through, changes): (i64, String) = query
            .query_row(params![task, end], |r| Ok((r.get(0)?, r.get(1)?)))
            .ok()?;
        time.changes = serde_json::from_str(&changes).ok()?;
        Some(through)
    }

    pub(super) fn save_clock(&self, task: &str, through: i64, time: &Timeline) -> Option<()> {
        let mut insert = self
            .0
            .as_ref()?
            .prepare_cached("INSERT OR REPLACE INTO clocks VALUES(?,?,?)")
            .ok()?;
        insert
            .execute(params![
                task,
                through,
                serde_json::to_string(&time.changes).ok()?
            ])
            .ok()?;
        Some(())
    }

    pub(super) fn child(&self, id: &str, parent: &str) -> Option<Tokens> {
        let mut query = self
            .0
            .as_ref()?
            .prepare_cached("SELECT tokens FROM children WHERE child=? AND parent=?")
            .ok()?;
        let tokens: String = query.query_row([id, parent], |r| r.get(0)).ok()?;
        serde_json::from_str(&tokens).ok()
    }

    pub(super) fn save_child(&self, id: &str, parent: &str, tokens: Tokens) -> Option<()> {
        let mut insert = self
            .0
            .as_ref()?
            .prepare_cached("INSERT OR REPLACE INTO children VALUES(?,?,?)")
            .ok()?;
        insert
            .execute(params![id, parent, serde_json::to_string(&tokens).ok()?])
            .ok()?;
        Some(())
    }

    pub(super) fn finish(self) {
        if let Some(tx) = self.0 {
            let _ = tx.commit();
        }
    }
}
