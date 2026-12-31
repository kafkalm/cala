pub(crate) mod frames;
#[cfg(test)]
mod tests;

use crate::queries::context::ContextCache;
use anyhow::{ensure, Result};
use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use std::{path::Path, sync::Mutex};

pub struct Db(
    pub Mutex<Connection>,
    pub(crate) tokio::sync::Notify,
    pub(crate) crate::queries::board::Board,
    Mutex<SessionReader>,
);

// One interactive reader per Core. Long history pages neither block the
// writer nor queue behind a full board or calendar projection.
struct SessionReader {
    connection: Option<Connection>,
    context: ContextCache,
}

pub(crate) fn read_connection(path: &Path) -> Result<Option<Connection>> {
    if path == Path::new(":memory:") {
        return Ok(None);
    }
    let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    frames::reader(&c)?;
    Ok(Some(c))
}

impl Db {
    pub(crate) fn read_session<T>(
        &self,
        query: impl FnOnce(&Connection, &mut ContextCache) -> Result<T>,
    ) -> Result<T> {
        let mut reader = self.3.lock().unwrap();
        let SessionReader {
            connection,
            context,
        } = &mut *reader;
        if let Some(c) = connection {
            // The page, cursor and pending approvals must see the same commit.
            let tx = c.transaction()?;
            query(&tx, context)
        } else {
            query(&self.0.lock().unwrap(), context)
        }
    }

    pub(crate) fn host_id(&self) -> rusqlite::Result<String> {
        self.0.lock().unwrap().query_row(
            "SELECT host_id FROM pairing_host WHERE singleton=1",
            [],
            |r| r.get(0),
        )
    }

    pub fn open(path: &Path, inspiration: &Path) -> Result<Self> {
        let mut conn = Connection::open(path)?;
        // New databases can reclaim space incrementally without rebuilding existing ones on startup.
        if conn.query_row("PRAGMA page_count", [], |row| row.get::<_, i64>(0))? == 0 {
            conn.execute_batch("PRAGMA auto_vacuum=INCREMENTAL")?;
        }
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
        ensure!(version <= 26, "Unsupported Cala database schema");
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
        if version < 5 {
            tx.execute_batch("CREATE TABLE IF NOT EXISTS agent_defaults(agent TEXT PRIMARY KEY, provider_id TEXT NOT NULL REFERENCES model_connections(id), model TEXT, reasoning_effort TEXT); PRAGMA user_version=5;")?;
        }
        if version < 6 {
            tx.execute_batch("CREATE TABLE IF NOT EXISTS source_policies(id TEXT PRIMARY KEY, auto_switch INTEGER NOT NULL DEFAULT 0); INSERT OR IGNORE INTO source_policies VALUES('chatgpt',0); PRAGMA user_version=6;")?;
        }
        if version < 7 {
            if tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='codex_accounts')",[],|r|r.get::<_,bool>(0))? {
                tx.execute_batch(include_str!("sqlite/accounts.sql"))?;
            } else { tx.execute_batch("PRAGMA user_version=7")?; }
        }
        if version < 8 {
            tx.execute_batch("ALTER TABLE projects ADD COLUMN icon TEXT; PRAGMA user_version=8;")?;
        }
        if version < 9 {
            tx.execute_batch("ALTER TABLE topics ADD COLUMN worktree_root TEXT;
                CREATE TABLE worktree_settings(singleton INTEGER PRIMARY KEY CHECK(singleton=1), root TEXT, fetch_before_create INTEGER NOT NULL);
                INSERT INTO worktree_settings VALUES(1,NULL,0);
                PRAGMA user_version=9;")?;
        }
        if !tx.column_exists(None, "pairing_host", "keep_awake")? {
            tx.execute_batch(
                "ALTER TABLE pairing_host ADD COLUMN keep_awake INTEGER NOT NULL DEFAULT 1;",
            )?;
        }
        // Old receipts have neither a request path nor a reliable timestamp.
        if !tx.column_exists(None, "peer_operations", "message_finished_at")? {
            tx.execute_batch(
                "ALTER TABLE peer_operations ADD COLUMN message_finished_at INTEGER;
                 CREATE INDEX message_receipt_age ON peer_operations(message_finished_at)
                 WHERE message_finished_at IS NOT NULL;",
            )?;
        }
        if !tx.column_exists(None, "worktree_settings", "merged_branch_expiry_days")? {
            // A recoverable cleanup preference never authorizes permanent deletion.
            tx.execute_batch("ALTER TABLE worktree_settings ADD COLUMN merged_branch_expiry_days INTEGER NOT NULL DEFAULT 0")?;
            if version == 0 {
                tx.execute(
                    "UPDATE worktree_settings SET merged_branch_expiry_days=7",
                    [],
                )?;
            }
        }
        if version < 10 {
            tx.execute_batch(
                "ALTER TABLE topics ADD COLUMN worktree_path TEXT COLLATE NOCASE;
                CREATE UNIQUE INDEX topic_worktree_path ON topics(worktree_path);
                PRAGMA user_version=10;",
            )?;
        }
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS card_extension_defaults(
            singleton INTEGER PRIMARY KEY CHECK(singleton=1), entries TEXT NOT NULL)",
        )?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS card_extension_settings(
            project TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE, entries TEXT NOT NULL)")?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS topic_git_base (topic_id TEXT PRIMARY KEY REFERENCES topics(id) ON DELETE CASCADE, oid TEXT NOT NULL)")?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS expired_worktrees(
                topic_id TEXT PRIMARY KEY REFERENCES topics(id) ON DELETE CASCADE,
                tree TEXT NOT NULL, head TEXT NOT NULL, expired_at INTEGER NOT NULL)",
        )?;
        // Independent of the main event stream. Older Cores can still open
        // the database and purging a task removes its side conversations.
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS side_turns(
                seq INTEGER PRIMARY KEY,
                task TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
                request TEXT NOT NULL,
                imported INTEGER NOT NULL,
                question TEXT NOT NULL, answer TEXT NOT NULL, agent TEXT NOT NULL,
                sent_at TEXT NOT NULL, answered_at TEXT NOT NULL,
                UNIQUE(task, request)
             );
             CREATE INDEX IF NOT EXISTS side_turn_order ON side_turns(task, imported DESC, seq)",
        )?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS revoked_pairing_grants (id TEXT PRIMARY KEY NOT NULL, token_digest BLOB NOT NULL)")?;
        if !tx.column_exists(None, "paired_devices", "mobile_model")? {
            tx.execute_batch("ALTER TABLE paired_devices ADD COLUMN mobile_model TEXT")?;
        }
        tx.execute_batch("CREATE TABLE IF NOT EXISTS paired_device_hosts (device_id TEXT PRIMARY KEY REFERENCES paired_devices(id) ON DELETE CASCADE, host_id TEXT NOT NULL)")?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS pairing_short_code (singleton INTEGER PRIMARY KEY CHECK(singleton=1), data TEXT NOT NULL, digest BLOB NOT NULL)")?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS source_api_fallbacks(
            source TEXT NOT NULL REFERENCES source_policies(id),
            connection_id TEXT NOT NULL REFERENCES model_connections(id) ON DELETE CASCADE,
            priority INTEGER NOT NULL, PRIMARY KEY(source,connection_id));
            CREATE TABLE IF NOT EXISTS model_successes(
            connection_id TEXT NOT NULL REFERENCES model_connections(id) ON DELETE CASCADE,
            agent TEXT NOT NULL, model TEXT NOT NULL,
            PRIMARY KEY(connection_id, agent, model)) WITHOUT ROWID",
        )?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS subscription_types(source TEXT PRIMARY KEY, pool TEXT NOT NULL, agent TEXT NOT NULL, default_account TEXT NOT NULL, prefix TEXT NOT NULL);
            DROP TRIGGER IF EXISTS register_subscription_provider;
            CREATE TRIGGER register_subscription_provider AFTER INSERT ON subscription_accounts BEGIN
            INSERT INTO model_connections SELECT prefix||NEW.id,NEW.name,'subscription_account','' FROM subscription_types WHERE source=NEW.source AND NEW.id!=default_account; END;")?;
        for source in crate::subscriptions::SOURCES {
            tx.execute(
                "INSERT OR REPLACE INTO subscription_types VALUES(?,?,?,?,?)",
                rusqlite::params![
                    source.id,
                    source.pool,
                    source.native.name(),
                    source.default_account,
                    source.account_prefix
                ],
            )?;
            if source.legacy_default_connection.is_none() {
                tx.execute(
                    "INSERT OR IGNORE INTO model_connections VALUES(?,?,'subscription_account','')",
                    rusqlite::params![
                        source.account_connection(source.default_account),
                        source.name
                    ],
                )?;
            }
            tx.execute("INSERT OR IGNORE INTO subscription_accounts(id,name,priority,source) VALUES(?,?,0,?)",rusqlite::params![source.default_account,source.name,source.id])?;
            tx.execute(
                "INSERT OR IGNORE INTO model_connections VALUES(?,?,?,'')",
                rusqlite::params![source.pool, source.name, format!("{}_pool", source.id)],
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO source_policies(id) VALUES(?)",
                [source.id],
            )?;
        }
        for agent in crate::agents::AgentKind::ALL {
            tx.execute("INSERT INTO model_connections(id,name,adapter,base_url) VALUES(?,'Default login','native','') ON CONFLICT(id) DO NOTHING", [format!("native-{}", agent.name())])?;
        }
        tx.execute_batch("CREATE INDEX IF NOT EXISTS session_compact_by_task ON events(task_id,id) WHERE kind='session.compact'")?;
        if !tx.column_exists(None, "tasks", "unread_event")? {
            tx.execute_batch("ALTER TABLE tasks ADD COLUMN unread_event INTEGER")?;
        }
        if version < 16 && !tx.column_exists(None, "tasks", "reply_review")? {
            tx.execute_batch("ALTER TABLE tasks ADD COLUMN reply_review TEXT")?;
        }
        if !tx.column_exists(None, "tasks", "initial_references")? {
            tx.execute_batch("ALTER TABLE tasks ADD COLUMN initial_references TEXT")?;
        }
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS session_trash (
                task_id TEXT PRIMARY KEY NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
                deleted_at INTEGER NOT NULL DEFAULT (unixepoch()),
                was_entry INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS session_retention(
                singleton INTEGER PRIMARY KEY CHECK(singleton=1), trash_days INTEGER NOT NULL DEFAULT 30);
            INSERT OR IGNORE INTO session_retention(singleton) VALUES(1);
            CREATE VIEW IF NOT EXISTS recoverable_sessions AS
                SELECT d.*,d.deleted_at+trash_days*86400 AS purge_at
                FROM session_trash d CROSS JOIN session_retention
                WHERE d.deleted_at>unixepoch()-trash_days*86400;
            CREATE TABLE IF NOT EXISTS unreferenced_attachments(
                hash TEXT PRIMARY KEY, since INTEGER NOT NULL DEFAULT(unixepoch()));
            CREATE TABLE IF NOT EXISTS retired_snapshots(
                tree TEXT PRIMARY KEY, repo TEXT NOT NULL, retired_at INTEGER NOT NULL DEFAULT(unixepoch()));
            CREATE TABLE IF NOT EXISTS session_maintenance(
                task_id TEXT PRIMARY KEY REFERENCES tasks(id) ON DELETE CASCADE,
                deduped INTEGER NOT NULL DEFAULT 0, trimmed INTEGER NOT NULL DEFAULT 0);
            CREATE INDEX IF NOT EXISTS trash_by_age ON session_trash(deleted_at);
            CREATE VIEW IF NOT EXISTS visible_tasks AS
                SELECT rowid AS rowid,* FROM tasks WHERE id NOT IN (SELECT task_id FROM session_trash);",
        )?;
        tx.execute_batch(include_str!("api/races.sql"))?;
        if version < 11 {
            tx.execute_batch(include_str!("api/bot/history.sql"))?;
            tx.execute_batch("PRAGMA user_version=11;")?;
        }
        if version < 12 {
            tx.execute_batch(include_str!("api/bot/memory.sql"))?;
            tx.execute_batch("PRAGMA user_version=12;")?;
        }
        if version < 13 {
            tx.execute_batch(include_str!("api/bot/jobs.sql"))?;
            tx.execute_batch("PRAGMA user_version=13;")?;
        }
        if version < 14 {
            tx.execute_batch(include_str!("api/mesh.sql"))?;
        }
        tx.execute_batch("CREATE TABLE IF NOT EXISTS bot_homes (
            scope TEXT PRIMARY KEY, flow TEXT NOT NULL UNIQUE REFERENCES bot_flows(id) ON DELETE CASCADE
        )")?;
        // A session can issue multiple requests before any of them is answered.
        tx.execute_batch(
            "DROP INDEX IF EXISTS bot_pending;
            CREATE INDEX IF NOT EXISTS bot_pending_by_flow ON bot_items(flow) WHERE pending;",
        )?;
        // A stopped process cannot own a live turn. Never replay its writes.
        tx.execute_batch("UPDATE bot_items SET pending=0,answer=json_object('id',id,'flow',flow,'status','interrupted')
            WHERE pending AND kind='client';
            UPDATE bot_items SET pending=0 WHERE pending AND kind='ask' AND json_extract(data,'$.interaction.kind')='approval';
            UPDATE bot_flows SET state='stopped',token=NULL WHERE state='stopping';
            UPDATE bot_flows SET token=NULL WHERE state='waiting';
            UPDATE bot_flows SET state='interrupted' WHERE state='waiting' AND NOT EXISTS(SELECT 1 FROM bot_items WHERE flow=bot_flows.id AND pending);
            UPDATE bot_items SET data=json_set(data,'$.dispatch','unsent')
              WHERE kind IN ('user','relay') AND json_extract(data,'$.dispatch') IN ('queued','next')
              AND coalesce(json_extract(data,'$.forward'),flow) IN (SELECT id FROM bot_flows WHERE state!='waiting');
            UPDATE bot_flows SET settings=json_remove(settings,'$.review'),state=CASE WHEN EXISTS(SELECT 1 FROM bot_items WHERE flow=bot_flows.id AND pending) THEN 'waiting' ELSE 'interrupted' END, token=NULL WHERE state='running';")?;
        crate::pricing::init(&tx, path)?;
        tx.execute_batch(
            "CREATE UNIQUE INDEX IF NOT EXISTS session_child ON events(json_extract(payload,'$.task_id')) WHERE kind='session.child';
             CREATE INDEX IF NOT EXISTS session_children_by_parent ON events(task_id) WHERE kind='session.child';
             CREATE INDEX IF NOT EXISTS search_messages ON events(id)
               WHERE kind IN ('completed','started','message.steered','session.agent_switched');
             CREATE INDEX IF NOT EXISTS active_topics ON topics(project_id) WHERE archived_at IS NULL;
             CREATE INDEX IF NOT EXISTS archived_topics ON topics(archived_at DESC,id DESC) WHERE archived_at IS NOT NULL;
             CREATE INDEX IF NOT EXISTS pending_requests ON requests(task_id) WHERE status IN ('pending','answering');
             CREATE INDEX IF NOT EXISTS races_by_topic ON races(topic);"
        )?;
        crate::queries::cards::history::install_samples(&tx)?;
        if version < 15 {
            crate::queries::cards::history::migrate(&tx)?;
        }
        if version < 16 {
            tx.execute_batch(include_str!("api/bot/reply_review.sql"))?;
        }
        if version < 17 {
            if version >= 15 {
                crate::queries::cards::history::repair_acp_cache(&tx)?;
            }
            tx.execute_batch("PRAGMA user_version=17;")?;
        }
        if version < 18 {
            tx.execute_batch(include_str!("api/bot/unread.sql"))?;
        }
        if version < 19 {
            if !tx.column_exists(None, "events", "frame_base")? {
                tx.execute_batch(include_str!("sqlite/frames.sql"))?;
            }
            tx.execute_batch("PRAGMA user_version=19;")?;
        }
        // Avoid scanning all events for each foreign-key check during a purge.
        tx.execute_batch("CREATE INDEX IF NOT EXISTS frame_dependents ON events(frame_base) WHERE frame_base IS NOT NULL")?;
        for (table, column) in [
            ("projects", "default_reasoning_effort"),
            ("projects", "default_service_tier"),
            ("project_orchestrators", "reasoning_effort"),
            ("project_orchestrators", "service_tier"),
            ("task_execution", "service_tier"),
            ("orchestration_roots", "service_tier"),
            ("agent_defaults", "service_tier"),
        ] {
            if !tx.column_exists(None, table, column)? {
                tx.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} TEXT"))?;
            }
        }
        for table in ["task_execution", "orchestration_roots"] {
            if !tx.column_exists(None, table, "context_window")? {
                tx.execute_batch(&format!(
                    "ALTER TABLE {table} ADD COLUMN context_window INTEGER"
                ))?;
            }
        }
        for (table, column) in [
            ("radar_evidence", "attempts"),
            ("radar_evidence", "retry_size"),
            ("radar_evidence", "pending_followup"),
            ("project_radars", "analysis_retry_at"),
        ] {
            if !tx.column_exists(None, table, column)? {
                tx.execute_batch(&format!(
                    "ALTER TABLE {table} ADD COLUMN {column} INTEGER NOT NULL DEFAULT 0"
                ))?;
            }
        }
        if version < 20 {
            tx.execute_batch(include_str!("radar/followup.sql"))?;
        }
        if version < 21 {
            if !tx.column_exists(None, "feishu_bindings", "account")? {
                tx.execute_batch(include_str!("sqlite/feishu.sql"))?;
            }
            tx.execute_batch("PRAGMA user_version=21;")?;
        }
        if version < 22 && !tx.table_exists(None, "schedules")? {
            if !tx.column_exists(None, "bot_schedules", "task")? {
                tx.execute_batch("ALTER TABLE bot_schedules ADD COLUMN task TEXT REFERENCES tasks(id) ON DELETE CASCADE;")?;
            }
            tx.execute_batch(
                "CREATE INDEX IF NOT EXISTS schedules_by_task ON bot_schedules(task);
                CREATE TABLE IF NOT EXISTS schedule_turns (
                    start INTEGER PRIMARY KEY REFERENCES events(id) ON DELETE CASCADE,
                    schedule TEXT NOT NULL, at INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS turns_by_schedule ON schedule_turns(schedule,start);
                PRAGMA user_version=22;",
            )?;
        }
        if version < 23 {
            tx.execute_batch(include_str!("sqlite/bot_messages.sql"))?;
        }
        if version < 24 && !tx.table_exists(None, "schedules")? {
            if !tx.column_exists(None, "bot_schedules", "rule")? {
                tx.execute_batch("ALTER TABLE bot_schedules ADD COLUMN rule TEXT;")?;
            }
            tx.execute_batch("PRAGMA user_version=24;")?;
        }
        if version < 25 {
            if !tx.table_exists(None, "schedules")? {
                tx.execute_batch(include_str!("sqlite/schedules.sql"))?;
            }
            tx.execute_batch("PRAGMA user_version=25;")?;
        }
        if version < 26 {
            if !tx.column_exists(None, "bot_items", "anchor")? {
                tx.execute_batch(include_str!("api/bot/requests.sql"))?;
            }
            tx.execute_batch("PRAGMA user_version=26;")?;
        }
        tx.commit()?;
        frames::reader(&conn)?;
        conn.execute_batch("PRAGMA journal_mode=WAL")?;
        Ok(Self(
            Mutex::new(conn),
            tokio::sync::Notify::new(),
            crate::queries::board::Board::open(path)?,
            Mutex::new(SessionReader {
                connection: read_connection(path)?,
                context: ContextCache::new(64),
            }),
        ))
    }
}
