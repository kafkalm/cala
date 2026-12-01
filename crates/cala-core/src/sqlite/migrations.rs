use anyhow::{ensure, Context, Result};
use rusqlite::fallible_iterator::FallibleIterator;
use rusqlite::{params, Batch, Connection, OptionalExtension, TransactionBehavior};
use std::path::Path;

struct Migration {
    id: i64,
    name: &'static str,
    sql: &'static str,
}

macro_rules! migration {
    ($id:literal, $name:ident) => {
        Migration {
            id: $id,
            name: stringify!($name),
            sql: include_str!(concat!(
                "../../migrations/",
                stringify!($id),
                "_",
                stringify!($name),
                ".sql"
            )),
        }
    };
}

// The macro also uses the zero-padded literal to locate the numbered SQL file.
#[allow(clippy::zero_prefixed_literal)]
const MIGRATIONS: &[Migration] = &[
    migration!(001, initial),
    migration!(002, feishu),
    migration!(003, spaces),
    migration!(004, execution),
    migration!(005, delegations),
    migration!(006, topic_dispatch),
    migration!(007, session_switch),
    migration!(008, device_pairing),
    migration!(009, pairing_host),
    migration!(010, peer_operations),
    migration!(011, topic_execution),
    migration!(012, accounts),
    migration!(013, radar),
    migration!(014, session_active_turn),
    migration!(015, session_provider),
    migration!(016, project_default_model),
    migration!(017, space_icon),
    migration!(018, radar_state),
    migration!(019, radar_source_removal),
    migration!(020, radar_scanners),
    migration!(021, session_config),
    migration!(022, card_events),
    migration!(023, model_connections),
    migration!(024, agent_names),
    migration!(025, native_providers),
    migration!(026, provider_adapter),
    migration!(027, permission_modes),
    migration!(028, monitor_turn_window),
    migration!(029, topic_status),
    migration!(030, worktree_activity),
    migration!(031, radar_browse),
    migration!(032, legacy_approval),
];

impl Migration {
    fn record(&self, conn: &Connection) -> Result<()> {
        conn.execute(
            "INSERT INTO schema_migrations(id,name) VALUES(?,?)",
            params![self.id, self.name],
        )?;
        Ok(())
    }

    fn apply(&self, conn: &mut Connection, inspiration: &Path) -> Result<()> {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        // A second opener may have finished this step while we waited for the writer.
        let applied: Option<String> = tx
            .query_row(
                "SELECT name FROM schema_migrations WHERE id=?",
                [self.id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(name) = applied {
            ensure!(
                name == self.name,
                "migration {} recorded as {name}, expected {}",
                self.id,
                self.name
            );
        } else {
            let mut batch = Batch::new(&tx, self.sql);
            while let Some(mut stmt) = batch.next()? {
                if let Some(index) = stmt.parameter_index(":inspiration")? {
                    stmt.raw_bind_parameter(index, inspiration.to_string_lossy().as_ref())?;
                }
                stmt.raw_execute()?;
            }
            self.record(&tx)?;
        }
        tx.commit()?;
        Ok(())
    }
}

fn adopt_legacy_history(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let tracked: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='schema_migrations')",
        [],
        |r| r.get(0),
    )?;
    if !tracked {
        tx.execute_batch(include_str!("../../migrations/history/create.sql"))?;
        let mut stmt = tx.prepare(include_str!("../../migrations/history/legacy.sql"))?;
        for row in stmt.query_map([], |r| r.get::<_, i64>(0))? {
            let id = row?;
            let migration = MIGRATIONS
                .iter()
                .find(|m| m.id == id)
                .context("unknown legacy migration")?;
            migration.record(&tx)?;
        }
    }
    tx.commit()?;
    Ok(())
}

pub(super) fn run(conn: &mut Connection, inspiration: &Path) -> Result<()> {
    adopt_legacy_history(conn)?;
    let mut stmt = conn.prepare("SELECT id,name FROM schema_migrations ORDER BY id")?;
    let history = stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<std::collections::BTreeMap<_, _>>>()?;
    drop(stmt);
    for (id, name) in &history {
        ensure!(
            MIGRATIONS.iter().any(|m| m.id == *id && m.name == name),
            "unrecognized migration {id}: {name}"
        );
    }
    for migration in MIGRATIONS.iter().filter(|m| !history.contains_key(&m.id)) {
        migration
            .apply(conn, inspiration)
            .with_context(|| format!("applying migration {} ({})", migration.id, migration.name))?;
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn manifest_covers_all_numbered_sql_files_in_order() {
    let mut files: Vec<_> =
        std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.ends_with(".sql"))
            .collect();
    files.sort();
    let manifest: Vec<_> = MIGRATIONS
        .iter()
        .map(|m| format!("{:03}_{}.sql", m.id, m.name))
        .collect();
    assert!(MIGRATIONS.windows(2).all(|pair| pair[0].id < pair[1].id));
    assert_eq!(manifest, files);
}
