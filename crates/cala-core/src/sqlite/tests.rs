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
        conn.execute_batch(include_str!("../../migrations/001_initial.sql"))
            .unwrap();
        conn.execute(
            "INSERT INTO projects VALUES ('inspiration','Inspiration',?)",
            [dir.path().to_str().unwrap()],
        )
        .unwrap();
        conn.execute_batch(include_str!("../../migrations/003_spaces.sql"))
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
    db.tasks().bind_native_session(&id, "original").unwrap();
    assert!(db.tasks().bind_native_session(&id, "different").is_err());
    drop(db);
    let db = Db::open(&path, temp.path()).unwrap();
    db.tasks().recover().unwrap();
    let recovered = db.tasks().get_task(&id).unwrap();
    assert_eq!(recovered.status, "running");
    assert_eq!(recovered.session.id, session);
    assert_eq!(
        db.tasks().recovery_work(&id).unwrap().3.as_deref(),
        Some("original")
    );
    assert_eq!(db.tasks().get_task(&id).unwrap().session.id, session);
}
#[test]
fn crash_expires_ambiguous_responses_and_keeps_provider_identity() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("db");
    let db = Db::open(&path, temp.path()).unwrap();
    let id = task(&db, "inspiration");
    db.tasks().claim(&id, None, false).unwrap();
    db.tasks().bind_native_session(&id, "thread").unwrap();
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
    db.tasks().recover().unwrap();
    assert!(db.tasks().requests(&id).unwrap().is_empty());
    assert!(db
        .tasks()
        .answering(&id, &request, &json!({"decision":"accept"}))
        .is_err());
    let task = db.tasks().get_task(&id).unwrap();
    assert_eq!(task.status, "interrupted");
    assert_eq!(task.session.native_session_id.as_deref().unwrap(), "thread");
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

#[test]
fn untracked_current_database_keeps_settings_and_identity() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("cala.sqlite");
    let db = Db::open(&path, root.path()).unwrap();
    let host: String;
    {
        let conn = db.0.lock().unwrap();
        host = conn
            .query_row("SELECT host_id FROM pairing_host", [], |r| r.get(0))
            .unwrap();
        conn.execute_batch(
            "DROP TABLE schema_migrations;
            UPDATE spaces SET feishu_connections='[]' WHERE id='personal';
            UPDATE projects SET default_provider='gemini' WHERE id='inspiration';",
        )
        .unwrap();
    }
    drop(db);
    for _ in 0..2 {
        let db = Db::open(&path, root.path()).unwrap();
        let conn = db.0.lock().unwrap();
        assert_eq!(conn.query_row("SELECT feishu_connections,projects.default_provider,workdir FROM spaces JOIN projects ON projects.id=spaces.inspiration_id WHERE spaces.id='personal'", [], |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))).unwrap(), ("[]".into(),"gemini".into(),root.path().to_string_lossy().into_owned()));
        assert_eq!(
            conn.query_row("SELECT host_id FROM pairing_host", [], |r| r
                .get::<_, String>(0))
                .unwrap(),
            host
        );
        let completed: i64 = conn
            .query_row(
                "SELECT count(*) FROM schema_migrations WHERE id BETWEEN 1 AND 18",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(completed, 18);
        assert_eq!(
            conn.query_row("SELECT name FROM schema_migrations WHERE id=31", [], |r| {
                r.get::<_, String>(0)
            })
            .unwrap(),
            "radar_browse"
        );
    }
}

#[test]
fn failed_migration_rolls_back_schema_and_resumes_at_the_same_number() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("cala.sqlite");
    let db = Db::open(&path, root.path()).unwrap();
    db.0.lock()
        .unwrap()
        .execute_batch(
            "DELETE FROM schema_migrations WHERE id=18;
        ALTER TABLE project_radars DROP COLUMN running;
        ALTER TABLE project_radars DROP COLUMN generation;
        CREATE TRIGGER fail_record BEFORE INSERT ON schema_migrations WHEN NEW.id=18
        BEGIN SELECT RAISE(ABORT,'test migration failure'); END;",
        )
        .unwrap();
    drop(db);
    assert!(Db::open(&path, root.path()).is_err());
    let conn = Connection::open(&path).unwrap();
    assert_eq!(conn.query_row("SELECT count(*) FROM pragma_table_info('project_radars') WHERE name IN ('running','generation')", [], |r| r.get::<_,i64>(0)).unwrap(),0);
    assert_eq!(
        conn.query_row(
            "SELECT count(*) FROM schema_migrations WHERE id=18",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
    conn.execute_batch("DROP TRIGGER fail_record").unwrap();
    drop(conn);
    let db = Db::open(&path, root.path()).unwrap();
    assert_eq!(
        db.0.lock()
            .unwrap()
            .query_row("SELECT name FROM schema_migrations WHERE id=18", [], |r| {
                r.get::<_, String>(0)
            })
            .unwrap(),
        "radar_state"
    );
}

#[test]
fn legacy_full_filesystem_access_preserves_human_approval() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Db::open(&dir.path().join("db"), dir.path())?;
    let old = task(&db, "inspiration");
    let already_upgraded = task(&db, "inspiration");
    let explicit = task(&db, "inspiration");
    let c = db.0.lock().unwrap();
    let previous = json!({"agent":"codex","access":"full-access","reviewer":"user"});
    let current = json!({"agent":"codex","permission_mode":"full_access"});
    c.execute("UPDATE tasks SET autonomy='full-access' WHERE id=?", [&old])?;
    c.execute(
        "UPDATE sessions SET next_config=?,effective_config=? WHERE task_id=?",
        rusqlite::params![previous.to_string(), previous.to_string(), old],
    )?;
    c.execute_batch(include_str!("../../migrations/027_permission_modes.sql"))?;
    for id in [&already_upgraded, &explicit] {
        c.execute("UPDATE tasks SET autonomy='full_access' WHERE id=?", [id])?;
        c.execute(
            "UPDATE sessions SET effective_config=? WHERE task_id=?",
            rusqlite::params![current.to_string(), id],
        )?;
        c.execute(
            "INSERT INTO events(task_id,kind,payload) VALUES(?,'session.ready',?)",
            rusqlite::params![id, json!({"configuration":previous}).to_string()],
        )?;
    }
    c.execute(
        "INSERT INTO events(task_id,kind,payload) VALUES(?,'session.config_selected',?)",
        rusqlite::params![explicit, current.to_string()],
    )?;
    c.execute(
        "INSERT INTO events(task_id,kind,payload) VALUES(?,'session.ready',?)",
        rusqlite::params![explicit, json!({"configuration":current}).to_string()],
    )?;
    c.execute_batch(include_str!("../../migrations/032_legacy_approval.sql"))?;
    drop(c);
    for id in [&old, &already_upgraded] {
        let t = db.tasks().get_task(id)?;
        assert_eq!(t.permission_mode, "ask_for_approval");
        assert_eq!(
            t.session.effective_config.unwrap()["permission_mode"],
            "ask_for_approval"
        );
    }
    assert_eq!(
        db.tasks().get_task(&old)?.session.next_config.unwrap()["permission_mode"],
        "ask_for_approval"
    );
    assert_eq!(
        db.tasks().get_task(&explicit)?.permission_mode,
        "full_access"
    );
    Ok(())
}
