use anyhow::Result;
use rusqlite::Connection;
use std::{path::Path, sync::Mutex};
pub struct Db(pub Mutex<Connection>, pub(crate) tokio::sync::Notify);
impl Db {
    pub fn open(path: &Path, inspiration: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL;")?;
        conn.execute_batch(include_str!("../migrations/001_initial.sql"))?;
        conn.execute_batch(include_str!("../migrations/002_feishu.sql"))?;
        let has_turn: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('sessions') WHERE name='active_turn_id')", [], |r| r.get(0))?;
        if !has_turn {
            conn.execute_batch("ALTER TABLE sessions ADD COLUMN active_turn_id TEXT;")?;
        }
        let has_provider: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('sessions') WHERE name='provider_name')",
            [],
            |r| r.get(0),
        )?;
        if !has_provider {
            conn.execute_batch(
                "ALTER TABLE sessions ADD COLUMN provider_name TEXT NOT NULL DEFAULT 'codex';",
            )?;
        }
        conn.execute(
            "INSERT OR IGNORE INTO projects(id,name,workdir) VALUES ('inspiration','Inspiration',?1)",
            [inspiration.to_string_lossy().as_ref()],
        )?;
        conn.execute_batch(include_str!("../migrations/003_spaces.sql"))?;
        conn.execute_batch(include_str!("../migrations/004_execution.sql"))?;
        let flat: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('delegations') WHERE name='commander_id')", [], |r| r.get(0))?;
        if !flat {
            conn.execute_batch(include_str!("../migrations/005_delegations.sql"))?;
            conn.execute_batch(include_str!("../migrations/006_topic_dispatch.sql"))?;
        }
        conn.execute_batch(include_str!("../migrations/008_device_pairing.sql"))?;
        conn.execute_batch(include_str!("../migrations/009_pairing_host.sql"))?;
        conn.execute_batch(include_str!("../migrations/010_peer_operations.sql"))?;
        conn.execute(
            "DELETE FROM peer_operations WHERE creates_task=1 AND status IS NULL",
            [],
        )?;
        conn.execute(
            "UPDATE peer_operations SET status=0 WHERE status IS NULL",
            [],
        )?;
        let migrated: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('topics') WHERE name='entry_task_id')",
            [],
            |row| row.get(0),
        )?;
        if !migrated {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(include_str!("../migrations/011_topic_execution.sql"))?;
            tx.commit()?;
        }
        let has_model: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('projects') WHERE name='default_model')",
            [],
            |r| r.get(0),
        )?;
        if !has_model {
            conn.execute_batch("ALTER TABLE projects ADD COLUMN default_model TEXT;")?;
        }
        let has_icon: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('spaces') WHERE name='icon')",
            [],
            |r| r.get(0),
        )?;
        if !has_icon {
            conn.execute_batch("ALTER TABLE spaces ADD COLUMN icon TEXT NOT NULL DEFAULT '';")?;
        }
        let db = Self(Mutex::new(conn), tokio::sync::Notify::new());
        db.tasks().recover()?;
        Ok(db)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn task(db: &Db, project: &str) -> String {
        let topic = db.topics().topic(project, "topic").unwrap();
        db.tasks()
            .task(&topic.id, "task", "prompt", "read-only")
            .unwrap()
            .id
    }
    #[test]
    fn project_defaults_migrate_once_and_topics_capture_worktree_policy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(include_str!("../migrations/001_initial.sql"))
                .unwrap();
            conn.execute(
                "INSERT INTO projects VALUES ('inspiration','Inspiration',?)",
                [dir.path().to_str().unwrap()],
            )
            .unwrap();
            conn.execute_batch(include_str!("../migrations/003_spaces.sql"))
                .unwrap();
            conn.execute(
                "UPDATE spaces SET default_provider='claude' WHERE id='personal'",
                [],
            )
            .unwrap();
        }
        let db = Db::open(&path, dir.path()).unwrap();
        let first = db.topics().topic("inspiration", "one").unwrap();
        assert_eq!(db.topic_agent(&first.id).unwrap().0, "claude");
        db.0.lock().unwrap().execute("UPDATE projects SET default_provider='gemini',default_worktree=1 WHERE id='inspiration'",[]).unwrap();
        drop(db);
        let db = Db::open(&path, dir.path()).unwrap();
        let second = db.topics().topic("inspiration", "two").unwrap();
        assert!(second.worktree);
        assert!(db
            .topics()
            .worktree(&first.id, None, dir.path())
            .unwrap()
            .is_none());
        assert_eq!(db.topic_agent(&second.id).unwrap().0, "gemini");
    }

    #[test]
    fn hierarchy_and_recovery_preserve_session() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("db");
        let db = Db::open(&path, temp.path()).unwrap();
        assert!(db
            .tasks()
            .task("absent", "bad", "bad", "read-only")
            .is_err());
        let id = task(&db, "inspiration");
        let session = db.tasks().get_task(&id).unwrap().session.id.clone();
        db.tasks().claim(&id, None, false).unwrap();
        db.tasks().provider(&id, "original").unwrap();
        assert!(db.tasks().provider(&id, "different").is_err());
        drop(db);
        let db = Db::open(&path, temp.path()).unwrap();
        let recovered = db.tasks().get_task(&id).unwrap();
        assert_eq!(recovered.status, "interrupted");
        assert_eq!(recovered.session.id, session);
        assert_eq!(
            db.tasks()
                .claim(&id, Some("continue"), false)
                .unwrap()
                .3
                .as_deref(),
            Some("original")
        );
        assert_eq!(db.tasks().get_task(&id).unwrap().session.id, session);
    }
    #[test]
    fn crash_expires_pending_requests_and_keeps_provider_identity() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("db");
        let db = Db::open(&path, temp.path()).unwrap();
        let id = task(&db, "inspiration");
        db.tasks().claim(&id, None, false).unwrap();
        db.tasks().provider(&id, "thread").unwrap();
        db.tasks().active_turn(&id, "turn").unwrap();
        let request = db
            .tasks()
            .add_request(
                &id,
                &json!(42),
                "item/commandExecution/requestApproval",
                &json!({}),
            )
            .unwrap();
        assert_eq!(
            db.tasks().get_task(&id).unwrap().status,
            "waiting_for_approval"
        );
        db.tasks()
            .answering(&id, &request, &json!({"decision":"accept"}))
            .unwrap();
        drop(db);
        let db = Db::open(&path, temp.path()).unwrap();
        assert!(db.tasks().requests(&id).unwrap().is_empty());
        assert!(db
            .tasks()
            .answering(&id, &request, &json!({"decision":"accept"}))
            .is_err());
        let task = db.tasks().get_task(&id).unwrap();
        assert_eq!(task.status, "interrupted");
        assert_eq!(task.session.provider_id.as_deref().unwrap(), "thread");
        assert!(task.session.active_turn_id.is_none());
    }
    #[test]
    fn legacy_session_schema_migrates_without_replacing_rows() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("db");
        let c = Connection::open(&path).unwrap();
        c.execute_batch("CREATE TABLE sessions(id TEXT PRIMARY KEY, task_id TEXT NOT NULL UNIQUE, provider_id TEXT); INSERT INTO sessions VALUES ('session','legacy-task','provider-thread');").unwrap();
        drop(c);
        let db = Db::open(&path, temp.path()).unwrap();
        let row: (String, Option<String>) =
            db.0.lock()
                .unwrap()
                .query_row(
                    "SELECT provider_id,active_turn_id FROM sessions WHERE id='session'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
        assert_eq!(row, ("provider-thread".into(), None));
    }
    #[test]
    fn only_duplicate_claims_for_the_same_task_are_exclusive() {
        let temp = tempfile::tempdir().unwrap();
        let db = std::sync::Arc::new(Db::open(&temp.path().join("db"), temp.path()).unwrap());
        let a = task(&db, "inspiration");
        let b = task(&db, "inspiration");
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let results = [a.clone(), a].map(|id| {
            let db = db.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                barrier.wait();
                db.tasks().claim(&id, None, false).is_ok()
            })
        });
        assert_eq!(
            results
                .into_iter()
                .map(|r| r.join().unwrap() as u8)
                .sum::<u8>(),
            1
        );
        db.tasks().claim(&b, None, false).unwrap();
        let nested = db
            .projects()
            .project("nested", &temp.path().join("child"))
            .unwrap();
        let child = task(&db, &nested.id);
        db.tasks().claim(&child, None, false).unwrap();
    }
}
