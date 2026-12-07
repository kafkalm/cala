#[cfg(test)]
mod tests;

use anyhow::{ensure, Result};
use rusqlite::{Connection, TransactionBehavior};
use std::{path::Path, sync::Mutex};

pub struct Db(
    pub Mutex<Connection>,
    pub(crate) tokio::sync::Notify,
    pub(crate) Mutex<crate::queries::cards::CardCache>,
    pub(crate) Mutex<crate::queries::context::ContextCache>,
);

impl Db {
    pub fn open(path: &Path, inspiration: &Path) -> Result<Self> {
        let mut conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA foreign_keys=ON")?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version: u32 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version == 0 {
            let empty: bool =
                tx.query_row("SELECT NOT EXISTS(SELECT 1 FROM sqlite_schema)", [], |r| {
                    r.get(0)
                })?;
            ensure!(version == 0 && empty, "Unsupported Cala database schema. Choose a new CALA_DATA_DIR to start a fresh Host.");
            tx.execute_batch(include_str!("sqlite/schema.sql"))?;
            tx.execute(
                "INSERT INTO projects(id,name,workdir) VALUES ('inspiration','Inspiration',?)",
                [inspiration.to_string_lossy().as_ref()],
            )?;
            tx.execute_batch("INSERT INTO spaces(id,name,inspiration_id,feishu_connections) VALUES ('personal','Personal','inspiration',json_array('default'));
                INSERT INTO space_projects(project_id,space_id) VALUES ('inspiration','personal');
                PRAGMA user_version=1;")?;
        }
        ensure!(version <= 4, "Unsupported Cala database schema");
        if version < 2 {
            tx.execute_batch("ALTER TABLE task_execution ADD COLUMN reasoning_effort TEXT; ALTER TABLE orchestration_roots ADD COLUMN reasoning_effort TEXT; PRAGMA user_version=2;")?;
        }
        if version < 3 {
            // Existing Topics and native sessions keep their original working directory.
            tx.execute_batch("UPDATE projects SET default_worktree=1; PRAGMA user_version=3;")?;
        }
        if version < 4 {
            tx.execute_batch(include_str!("topic/sources.sql"))?;
            tx.execute_batch("PRAGMA user_version=4;")?;
        }
        for agent in crate::agents::AgentKind::ALL {
            tx.execute("INSERT INTO model_connections(id,name,adapter,base_url) VALUES(?,'Default login','native','') ON CONFLICT(id) DO NOTHING", [format!("native-{}", agent.name())])?;
        }
        tx.execute_batch("CREATE INDEX IF NOT EXISTS session_compact_by_task ON events(task_id,id) WHERE kind='session.compact'")?;
        tx.commit()?;
        conn.execute_batch("PRAGMA journal_mode=WAL")?;
        Ok(Self(
            Mutex::new(conn),
            tokio::sync::Notify::new(),
            Mutex::default(),
            Mutex::default(),
        ))
    }
}
