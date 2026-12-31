use super::*;
use serde_json::json;

#[test]
fn only_new_hosts_enable_merged_branch_expiry_by_default() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let open = || Db::open(&path, dir.path());
    let days = |db: &Db| {
        db.0.lock().unwrap().query_row(
            "SELECT merged_branch_expiry_days FROM worktree_settings",
            [],
            |row| row.get::<_, i64>(0),
        )
    };
    let db = open()?;
    assert_eq!(days(&db)?, 7);
    db.0.lock().unwrap().execute_batch(
        "ALTER TABLE worktree_settings DROP COLUMN merged_branch_expiry_days;
         ALTER TABLE worktree_settings ADD COLUMN cleanup_minutes INTEGER;
         UPDATE worktree_settings SET cleanup_minutes=10080,root='/existing',fetch_before_create=1;",
    )?;
    drop(db);
    let upgraded = open()?;
    assert_eq!(days(&upgraded)?, 0);
    assert_eq!(upgraded.0.lock().unwrap().execute(
        "UPDATE worktree_settings SET merged_branch_expiry_days=14 WHERE root='/existing' AND fetch_before_create=1",
        [],
    )?, 1);
    drop(upgraded);
    assert_eq!(days(&open()?)?, 14);
    Ok(())
}

impl Db {
    // Tests that emulate older schemas must also rewind the v13 ALTERs.
    pub(crate) fn rewind_bot_jobs(&self) -> Result<()> {
        self.0.lock().unwrap().execute_batch("DROP VIEW card_events; DROP VIEW metric_events; DROP INDEX metric_events_by_task;
            ALTER TABLE events DROP COLUMN for_metrics;
            DROP TABLE token_usage_history; ALTER TABLE sessions DROP COLUMN usage_state; ALTER TABLE pairing_host DROP COLUMN usage_zone; DROP TRIGGER bot_item_insert; DROP TRIGGER bot_item_update; DROP TRIGGER bot_item_delete;
            DROP TABLE bot_changes; DROP TABLE mesh_memory; DROP TABLE mesh_flows; DROP TABLE mesh_schedules;
            DROP TABLE mesh_invites; DROP TABLE mesh_revoked; DROP TABLE mesh_grants; DROP TABLE mesh_identity;
            DROP VIEW legacy_schedule_activity; DROP TABLE schedules; DROP TABLE schedule_runs; DROP TABLE bot_files;
            DROP INDEX bot_children; DROP INDEX bot_schedule_runs; DROP INDEX bot_in_progress; DROP INDEX bot_chat;
            ALTER TABLE bot_flows DROP COLUMN parent; ALTER TABLE bot_flows DROP COLUMN title;
            ALTER TABLE bot_flows DROP COLUMN progress; ALTER TABLE bot_flows DROP COLUMN schedule;
            PRAGMA user_version=12;")?;
        Ok(())
    }
}

#[test]
fn bot_upgrade_preserves_history_questions_and_memory() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = Db::open(&path, dir.path())?;
    db.rewind_bot_jobs()?;
    db.0.lock().unwrap().execute_batch("INSERT INTO bot_flows VALUES('a','{}','thread','waiting',NULL);
        INSERT INTO bot_items(id,flow,kind,text) VALUES('a','a','user','Login');
        INSERT INTO bot_items(id,flow,kind,text,pending) VALUES('q','a','ask','Confirm?',1);
        INSERT INTO bot_memory(scope,owner,key,kind,value,flow) VALUES('global','','color','preference','teal','a');")?;
    drop(db);
    let db = Db::open(&path, dir.path())?;
    let db = db.0.lock().unwrap();
    assert_eq!(db.query_row("SELECT count(*) FROM bot_flows f JOIN bot_items i ON i.flow=f.id
        JOIN bot_memory m ON m.flow=f.id WHERE f.thread='thread' AND f.state='waiting' AND i.pending=1 AND m.value='teal'
        AND f.parent IS NULL AND EXISTS(SELECT 1 FROM bot_items WHERE id=f.id AND text='Login')",[],|r|r.get::<_,i64>(0))?,1);
    Ok(())
}
fn task(db: &Db, project: &str) -> String {
    let topic = db.topics().topic(project, "topic").unwrap();
    db.tasks()
        .task(&topic.id, "task", "prompt", "ask_for_approval")
        .unwrap()
        .id
}
#[test]
fn hierarchy_and_recovery_preserve_session() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("db");
    let db = Db::open(&path, temp.path()).unwrap();
    assert!(db
        .tasks()
        .task("absent", "bad", "bad", "ask_for_approval")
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
    let ((_, _, _, native_session), _) = db.tasks().recovery_work(&id).unwrap();
    assert_eq!(native_session.as_deref(), Some("original"));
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
    db.tasks()
        .start_turn(&id, "thread", &json!({"id":"turn"}), &json!({}))
        .unwrap();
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
fn fresh_host_seeds_once_and_reopens_with_its_identity_and_settings() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let path = root.path().join("cala.sqlite");
    let db = Db::open(&path, root.path())?;
    let snapshot = db.snapshot()?;
    assert_eq!(snapshot["projects"][0]["id"], "inspiration");
    let host = snapshot["device"]["host_id"].clone();
    db.0.lock().unwrap().execute(
        "UPDATE projects SET name='Saved' WHERE id='inspiration'",
        [],
    )?;
    db.0.lock()
        .unwrap()
        .execute("DELETE FROM model_connections WHERE id='native-agy'", [])?;
    drop(db);
    let reopened = Db::open(&path, root.path())?;
    let snapshot = reopened.snapshot()?;
    assert_eq!(snapshot["device"]["host_id"], host);
    assert_eq!(snapshot["projects"].as_array().unwrap().len(), 1);
    assert_eq!(snapshot["projects"][0]["name"], "Saved");
    let conn = reopened.0.lock().unwrap();
    assert_eq!(
        conn.query_row("SELECT count(*) FROM model_connections", [], |r| r
            .get::<_, i64>(0))?,
        (crate::agents::AgentKind::ALL.len() + crate::subscriptions::SOURCES.len()) as i64
    );
    assert_eq!(
        conn.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r
            .get::<_, i64>(
            0
        ))?,
        0
    );
    Ok(())
}

#[test]
fn incompatible_database_is_left_untouched() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let path = root.path().join("db");
    let c = Connection::open(&path)?;
    c.execute_batch("CREATE TABLE saved(data TEXT); INSERT INTO saved VALUES('keep');")?;
    drop(c);
    let before = std::fs::read(&path)?;
    let error = Db::open(&path, root.path()).err().unwrap();
    assert!(error.to_string().contains("CALA_DATA_DIR"));
    assert_eq!(std::fs::read(&path)?, before);
    Ok(())
}

#[test]
fn session_read_holds_one_snapshot_without_blocking_the_writer() -> Result<()> {
    let folder = tempfile::tempdir()?;
    let db = Db::open(&folder.path().join("db"), folder.path())?;
    let id = task(&db, "inspiration");
    let latest = |c: &Connection| {
        c.query_row(
            "SELECT coalesce(max(id),0) FROM events WHERE task_id=?",
            [&id],
            |r| r.get::<_, i64>(0),
        )
    };
    let previous = db.read_session(|session, _| {
        let before = latest(session)?;
        db.0.try_lock()
            .expect("reading history held the writer")
            .execute(
                "INSERT INTO events(task_id,kind,payload) VALUES(?,'test','{}')",
                [&id],
            )?;
        assert_eq!(latest(session)?, before);
        Ok(before)
    })?;
    let page = db.event_page(crate::queries::events::Cursor {
        task_id: Some(id),
        after: previous,
        requests: true,
        ..Default::default()
    })?;
    assert_eq!(page.events.len(), 1);
    assert!(page.next_cursor > previous);
    Ok(())
}

#[test]
fn workspace_publishes_the_latest_live_file_request_per_session() -> Result<()> {
    use crate::queries::board::BoardView;
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("db");
    let db = Db::open(&path, folder.path())?;
    let a = task(&db, "inspiration");
    let b = task(&db, "inspiration");
    let snapshot = || db.board(Some("personal"), BoardView::Cards);
    let before = snapshot()?;
    let open = |path: &str| db.tasks().event(&b, "file.opened", json!({"path":path}));
    open("first.md")?;
    open("design.md")?;
    let board = snapshot()?;
    assert_ne!(board["revision"], before["revision"]);
    let tasks = board["tasks"].as_array().unwrap();
    assert!(tasks.iter().find(|t| t["id"] == a).unwrap()["file_request"].is_null());
    let request = &tasks.iter().find(|t| t["id"] == b).unwrap()["file_request"];
    assert_eq!(request["path"], "design.md");
    open("design.md")?;
    let next = snapshot()?;
    assert!(
        next["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == b)
            .unwrap()["file_request"]["id"]
            .as_i64()
            > request["id"].as_i64()
    );
    drop(db);
    let reopened = Db::open(&path, folder.path())?.board(Some("personal"), BoardView::Cards)?;
    assert!(reopened["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .all(|t| t["file_request"].is_null()));
    Ok(())
}

#[test]
fn latest_prompt_ignores_other_sessions_and_tool_output() -> anyhow::Result<()> {
    let folder = tempfile::tempdir()?;
    let db = Db::open(&folder.path().join("db"), folder.path())?;
    let id = task(&db, "inspiration");
    let other = task(&db, "inspiration");
    db.0.lock().unwrap().execute(
        r#"INSERT INTO events(task_id,kind,payload) VALUES
        (?1,'started','{"prompt":"first"}'),
        (?1,'message.steered','{"prompt":"second"}'),
        (?1,'session.agent_switched','{}'),
        (?1,'completed','{"summary":"done"}'),
        (?2,'started','{"prompt":"other"}')"#,
        [&id, &other],
    )?;
    let page = db.event_page(crate::queries::events::Cursor {
        task_id: Some(id),
        latest_prompt: true,
        ..Default::default()
    })?;
    assert_eq!(page.events.len(), 1);
    assert_eq!(
        serde_json::to_value(&page.events[0])?["payload"]["prompt"],
        "second"
    );
    Ok(())
}

#[test]
fn task_event_pages_skip_other_sessions_and_recover_the_full_timeline() {
    use crate::queries::events::Cursor;
    let folder = tempfile::tempdir().unwrap();
    let db = Db::open(&folder.path().join("db"), folder.path()).unwrap();
    let id = task(&db, "inspiration");
    let other = task(&db, "inspiration");
    {
        let mut conn = db.0.lock().unwrap();
        let tx = conn.transaction().unwrap();
        for _ in 0..605 {
            for task in [&id, &other] {
                tx.execute(
                    "INSERT INTO events(task_id,kind,payload) VALUES(?1,'test','{}')",
                    [task],
                )
                .unwrap();
            }
        }
        tx.commit().unwrap();
    }
    let mut expected = Vec::new();
    let mut cursor = 0;
    loop {
        let page = db
            .event_page(Cursor {
                task_id: Some(id.clone()),
                after: cursor,
                ..Default::default()
            })
            .unwrap()
            .events;
        if page.is_empty() {
            break;
        }
        assert!(page
            .iter()
            .all(|event| event.task_id.as_deref() == Some(id.as_str())));
        cursor = page.last().unwrap().id;
        expected.extend(page.into_iter().map(|event| event.id));
    }
    assert!(expected.len() >= 605);
    let mut backward = Vec::new();
    let mut before = None;
    loop {
        let page = db
            .event_page(Cursor {
                task_id: Some(id.clone()),
                before,
                tail: true,
                ..Default::default()
            })
            .unwrap()
            .events;
        if page.is_empty() {
            break;
        }
        before = Some(page.first().unwrap().id);
        backward.extend(page.into_iter().rev().map(|event| event.id));
    }
    backward.reverse();
    assert_eq!(backward, expected);
    let resume = |after| {
        db.event_page(Cursor {
            task_id: Some(id.clone()),
            after,
            resume: true,
            requests: true,
            ..Default::default()
        })
        .unwrap()
    };
    let latest = resume(expected[0]);
    assert!(latest.rebased);
    assert_eq!(latest.events.len(), 100);
    assert_eq!(latest.next_cursor, cursor);
    assert_eq!(latest.requests.unwrap(), Vec::<serde_json::Value>::new());
    assert!(!resume(expected[expected.len() - 101]).rebased);
    assert_eq!(resume(cursor + 1).reset, Some(true));
    db.tasks()
        .add_request(&other, &json!(1), "requestApproval", &json!({}))
        .unwrap();
    let request = db
        .tasks()
        .add_request(&id, &json!(2), "requestApproval", &json!({}))
        .unwrap();
    let update = resume(cursor);
    assert!(!update.rebased);
    assert_eq!(update.events.len(), 1);
    let requests = update.requests.unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["id"], request);
}

#[test]
fn reasoning_selection_survives_restart_applies_next_turn_and_clears() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("db");
    let db = Db::open(&path, temp.path()).unwrap();
    let id = task(&db, "inspiration");
    let config = json!({"agent":"codex","model":"test-model","reasoning_effort":"high","service_tier":"ultrafast","permission_mode":"ask_for_approval","context_window":272000});
    db.tasks()
        .configuration(&id, Some(serde_json::from_value(config).unwrap()))
        .unwrap();
    assert!(db
        .tasks()
        .get_task(&id)
        .unwrap()
        .session
        .reasoning_effort
        .is_none());
    drop(db);
    let db = Db::open(&path, temp.path()).unwrap();
    assert_eq!(
        db.tasks().configuration(&id, None).unwrap()["selected"]["reasoning_effort"],
        "high"
    );
    db.tasks().claim(&id, None, false).unwrap();
    assert_eq!(
        db.tasks()
            .get_task(&id)
            .unwrap()
            .session
            .reasoning_effort
            .as_deref(),
        Some("high")
    );
    let mut config = crate::task::config::Config::current(&db.tasks().get_task(&id).unwrap());
    assert_eq!(config.context_window, Some(272000));
    config.context_window = None;
    assert_eq!(config.service_tier.as_deref(), Some("ultrafast"));
    config.service_tier = Some("default".into());
    config.reasoning_effort = None;
    db.tasks().configuration(&id, Some(config)).unwrap();
    assert!(db.tasks().configuration(&id, None).unwrap()["selected"]["reasoning_effort"].is_null());
    assert!(db.tasks().configuration(&id, None).unwrap()["selected"]["context_window"].is_null());
    assert_eq!(
        db.tasks().get_task(&id).unwrap().session.context_window,
        Some(272000)
    );
    assert_eq!(
        db.tasks().configuration(&id, None).unwrap()["selected"]["service_tier"],
        "default"
    );
}

#[test]
fn version_one_upgrade_preserves_existing_tasks() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("db");
    let db = Db::open(&path, temp.path()).unwrap();
    let id = task(&db, "inspiration");
    db.rewind_bot_jobs().unwrap();
    db.0.lock().unwrap().execute_batch("ALTER TABLE task_execution DROP COLUMN context_window; ALTER TABLE orchestration_roots DROP COLUMN context_window; ALTER TABLE task_execution DROP COLUMN reasoning_effort; ALTER TABLE orchestration_roots DROP COLUMN reasoning_effort; DROP INDEX topic_worktree_path; ALTER TABLE topics DROP COLUMN worktree_path; ALTER TABLE topics DROP COLUMN worktree_root; DROP TABLE worktree_settings; ALTER TABLE projects DROP COLUMN icon; PRAGMA user_version=1;").unwrap();
    drop(db);
    let db = Db::open(&path, temp.path()).unwrap();
    assert_eq!(db.tasks().get_task(&id).unwrap().title, "task");
    assert_eq!(
        db.tasks().get_task(&id).unwrap().session.context_window,
        None
    );
    assert!(db
        .tasks()
        .get_task(&id)
        .unwrap()
        .session
        .reasoning_effort
        .is_none());
}

#[test]
fn default_worktrees_upgrade_preserves_existing_topic_directories() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("db");
    let db = Db::open(&path, temp.path()).unwrap();
    let topic = db.topics().topic("inspiration", "legacy").unwrap();
    db.rewind_bot_jobs().unwrap();
    let task = db
        .tasks()
        .task(&topic.id, "Existing", "Work", "ask_for_approval")
        .unwrap();
    db.0.lock().unwrap().execute_batch("UPDATE projects SET default_worktree=0; UPDATE topics SET worktree=0; DROP INDEX topic_worktree_path; ALTER TABLE topics DROP COLUMN worktree_path; ALTER TABLE topics DROP COLUMN worktree_root; DROP TABLE worktree_settings; ALTER TABLE projects DROP COLUMN icon; PRAGMA user_version=2;").unwrap();
    drop(db);
    let db = Db::open(&path, temp.path()).unwrap();
    assert!(!db.snapshot().unwrap()["topics"][0]["worktree"]
        .as_bool()
        .unwrap());
    assert!(db.tasks().get_task(&task.id).unwrap().worktree.is_none());
    assert_eq!(
        db.snapshot().unwrap()["projects"][0]["default_worktree"],
        true
    );
    let input = serde_json::from_value(
        serde_json::json!({"project_id":"inspiration","title":"New","worktree":false}),
    )
    .unwrap();
    let fresh = db.topics().draft(&input).unwrap();
    assert!(fresh.worktree);
    assert!(db
        .topics()
        .worktree(&fresh.id, temp.path())
        .unwrap()
        .is_some());
}

#[test]
fn subscription_upgrade_preserves_old_accounts_and_foreign_keys() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("db");
    let old = Connection::open(&path).unwrap();
    old.execute_batch(include_str!("schema.sql")).unwrap();
    old.execute_batch("CREATE TABLE agent_defaults(agent TEXT PRIMARY KEY,provider_id TEXT REFERENCES model_connections(id),model TEXT,reasoning_effort TEXT);
        CREATE TABLE source_policies(id TEXT PRIMARY KEY,auto_switch INTEGER NOT NULL DEFAULT 0);
        INSERT INTO source_policies VALUES('chatgpt',1);
        INSERT INTO codex_accounts VALUES('work','Work',2);
        INSERT INTO model_connections VALUES('native-codex','Codex','native','');
        INSERT INTO agent_defaults VALUES('codex','native-codex','gpt-test',NULL);
        INSERT INTO projects(id,name,workdir) VALUES('inspiration','Inspiration','/tmp');
        INSERT INTO project_accounts VALUES('inspiration','work',1);
        PRAGMA user_version=6;").unwrap();
    drop(old);
    let db = Db::open(&path, temp.path()).unwrap();
    let c = db.0.lock().unwrap();
    assert_eq!(
        c.query_row(
            "SELECT source FROM subscription_accounts WHERE id='work'",
            [],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        "chatgpt"
    );
    assert_eq!(
        c.query_row(
            "SELECT account FROM project_accounts WHERE project_id='inspiration'",
            [],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        "work"
    );
    assert_eq!(
        c.query_row(
            "SELECT provider_id FROM agent_defaults WHERE agent='codex'",
            [],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        "chatgpt-pool"
    );
    assert!(c
        .query_row(
            "SELECT auto_switch FROM source_policies WHERE id='chatgpt'",
            [],
            |r| r.get::<_, bool>(0)
        )
        .unwrap());
    assert_eq!(
        c.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r
            .get::<_, i64>(
            0
        ))
        .unwrap(),
        0
    );
}

#[test]
fn changing_agent_uses_compatible_connection_or_target_defaults() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let db = Db::open(&temp.path().join("db"), temp.path())?;
    let topic = db.topics().topic("inspiration", "switch")?;
    let c = db.0.lock().unwrap();
    c.execute(
        "INSERT INTO agent_defaults VALUES('pi','native-pi','target-model','high',NULL)",
        [],
    )?;
    let switch = |provider| {
        crate::model_providers::switch_choice(
            &c,
            &topic.id,
            "claude",
            "pi",
            Some(provider),
            Some("old-model"),
        )
    };
    assert_eq!(
        switch("claude-pool")?,
        (
            "native-pi".into(),
            Some("target-model".into()),
            Some("high".into()),
            None
        )
    );
    assert_eq!(switch("chatgpt-pool")?, switch("claude-pool")?);
    assert!(switch("missing-connection").is_err());
    Ok(())
}

#[test]
fn composer_rejects_other_agents_subscriptions() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let db = Db::open(&temp.path().join("db"), temp.path())?;
    let id = task(&db, "inspiration");
    for provider in ["chatgpt-pool", "native-codex"] {
        let config = serde_json::from_value(
            json!({"agent":"pi","provider_id":provider,"model":null,"permission_mode":"full_access"}),
        )?;
        assert!(db.tasks().configuration(&id, Some(config)).is_err());
    }
    Ok(())
}

#[test]
fn same_topic_session_creation_records_the_parent() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let db = Db::open(&tmp.path().join("db"), tmp.path())?;
    let parent = db.tasks().get_task(&task(&db, "inspiration"))?;
    let other = task(&db, "inspiration");
    let choice: crate::task::agent_choice::AgentChoice = serde_json::from_value(json!({}))?;
    let defaults = db.topic_agent(&parent.topic_id)?;
    let spec = choice.spec(&defaults, &parent.topic_id, "review", "check", None)?;
    let create = |caller| db.tasks().create(&spec, None, None, caller);
    let child = create(Some(&parent.id))?;
    assert_eq!(child.parent_task_id.as_ref(), Some(&parent.id));
    let peer = create(None)?;
    assert!(peer.parent_task_id.is_none());
    assert!(create(Some(&other)).is_err());
    db.tasks().delete_session(&peer.id)?;
    assert!(create(Some(&peer.id)).is_err());
    let count: i64 = db.0.lock().unwrap().query_row(
        "SELECT count(*) FROM visible_tasks WHERE topic_id=?",
        [&parent.topic_id],
        |r| r.get(0),
    )?;
    assert_eq!(count, 2);
    let payload: String = db.0.lock().unwrap().query_row(
        "SELECT payload FROM events WHERE task_id=? AND kind='session.child'",
        [&parent.id],
        |r| r.get(0),
    )?;
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&payload)?["task_id"],
        child.id
    );
    Ok(())
}

#[test]
fn feishu_upgrade_keeps_group_owners_project_routes_and_slack_constraints() -> Result<()> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(include_str!("schema.sql"))?;
    db.execute_batch("INSERT INTO projects(id,name,workdir) VALUES('p','P','/tmp'),('q','Q','/tmp');
        INSERT INTO spaces(id,name,inspiration_id) VALUES('s','S','p');
        INSERT INTO feishu_accounts VALUES('lark','Lark'),('home','Home');
        CREATE TABLE feishu_routes(account TEXT PRIMARY KEY,role TEXT,project TEXT REFERENCES projects(id),visibility TEXT,grant_id TEXT);
        INSERT INTO feishu_routes VALUES('default','channels',NULL,'private',NULL),('lark','project','q','private',NULL),('home','personal',NULL,'original','grant');
        INSERT INTO feishu_binding_accounts VALUES('chat','oc_a','default'),('chat','oc_b','home'),('base','base1','lark');
        INSERT INTO feishu_bindings VALUES('p','chat','oc_a'),('q','chat','oc_b');
        INSERT INTO remote_channels VALUES('h','r','s','feishu','lark','oc_a'),('h','r','s','slack','workspace','C1');
        INSERT INTO external_channels VALUES('p','feishu','owner','bot','oc_a'),('p','slack','owner','workspace','C2');")?;
    db.execute_batch(include_str!("feishu.sql"))?;
    let count = |sql: &str| db.query_row(sql, [], |r| r.get::<_, i64>(0));
    assert_eq!(count("SELECT count(*) FROM feishu_projects")?, 2);
    assert_eq!(
        count("SELECT count(*) FROM feishu_bindings WHERE account='default' AND project_id='p'")?,
        1
    );
    assert_eq!(
        count("SELECT count(*) FROM feishu_routes WHERE role='project'")?,
        2
    );
    assert_eq!(
        count("SELECT count(*) FROM feishu_routes WHERE role='personal' AND grant_id='grant'")?,
        1
    );
    assert_eq!(
        count("SELECT count(*) FROM feishu_binding_accounts WHERE kind='base'")?,
        1
    );
    assert_eq!(count("SELECT count(*) FROM feishu_remote_projects")?, 1);
    db.execute_batch(
        "INSERT INTO remote_channels VALUES('h','r','s','feishu','lark','oc_b');
        INSERT INTO external_channels VALUES('p','feishu','owner','bot','oc_b',0);
        INSERT INTO feishu_bindings VALUES('p','chat','default','oc_b');",
    )?;
    assert_eq!(count("SELECT count(*) FROM external_channels")?, 3);
    assert!(db
        .execute(
            "INSERT INTO remote_channels VALUES('h','r','s','slack','workspace','C3')",
            []
        )
        .is_err());
    assert!(db
        .execute(
            "INSERT INTO external_channels VALUES('p','slack','owner','workspace','C3',0)",
            []
        )
        .is_err());
    assert_eq!(count("SELECT count(*) FROM pragma_foreign_key_check")?, 0);
    Ok(())
}

#[test]
fn deleting_the_entry_preserves_the_topic_across_restart() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("db");
    let db = Db::open(&path, tmp.path())?;
    let topic = db.topics().topic("inspiration", "Keep")?;
    let entry = db
        .topics()
        .entry(&topic.id, &Default::default(), tmp.path())?;
    db.tasks().delete_session(&entry.id)?;
    drop(db);
    let db = Db::open(&path, tmp.path())?;
    assert!(db.tasks().get_task(&entry.id).is_err());
    let fresh = db
        .topics()
        .entry(&topic.id, &Default::default(), tmp.path())?;
    assert_ne!(fresh.id, entry.id);
    assert_eq!(fresh.title, "Keep");
    assert_eq!(fresh.topic_id, topic.id);
    assert_eq!(db.tasks().restore_session(&entry.session.id)?, entry.id);
    assert_eq!(
        db.topics()
            .entry(&topic.id, &Default::default(), tmp.path())?
            .id,
        fresh.id
    );
    Ok(())
}

#[test]
fn deleting_a_child_preserves_its_family() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let db = Db::open(&tmp.path().join("db"), tmp.path())?;
    let tasks = db.tasks();
    let parent = tasks.get_task(&task(&db, "inspiration"))?;
    let choice = crate::task::agent_choice::AgentChoice::default();
    let defaults = db.topic_agent(&parent.topic_id)?;
    let spec = choice.spec(&defaults, &parent.topic_id, "review", "check", None)?;
    let create = |caller| tasks.create(&spec, None, None, Some(caller));
    let child = create(&parent.id)?;
    let sibling = create(&parent.id)?;
    let nested = create(&child.id)?;
    assert!(tasks.delete_session(&parent.id).is_err());
    assert!(tasks.delete_session(&child.id).is_err());
    tasks.delete_session(&nested.id)?;
    tasks.claim(&child.id, None, false)?;
    assert!(tasks.delete_session(&child.id).is_err());
    tasks.finish(&child.id, "completed", json!({"summary":"done"}))?;
    tasks.delete_session(&child.id)?;
    assert!(tasks.get_task(&child.id).is_err());
    assert_eq!(
        tasks.get_task(&sibling.id)?.parent_task_id.as_ref(),
        Some(&parent.id)
    );
    assert_eq!(tasks.get_task(&parent.id)?.status, parent.status);
    let c = db.0.lock().unwrap();
    let links: Vec<String> = c
        .prepare(
            "SELECT payload->>'$.task_id' FROM expanded_events WHERE task_id=? AND kind='session.child'",
        )?
        .query_map([&parent.id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    assert_eq!(links, vec![sibling.id]);
    assert!(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM bot_items WHERE task=?)",
        [&child.id],
        |r| r.get::<_, bool>(0)
    )?);
    drop(c);
    assert!(tasks.restore_session(&nested.id).is_err());
    assert!(!tasks.purge_expired_session()?);
    tasks.restore_session(&child.id)?;
    tasks.restore_session(&nested.id)?;
    assert_eq!(
        tasks.get_task(&nested.id)?.parent_task_id,
        Some(child.id.clone())
    );
    assert_eq!(tasks.get_task(&child.id)?.status, "completed");
    tasks.delete_session(&nested.id)?;
    tasks.delete_session(&child.id)?;
    db.0.lock()
        .unwrap()
        .execute("UPDATE session_trash SET deleted_at=0", [])?;
    assert!(tasks.purge_expired_session()?);
    assert!(tasks.purge_expired_session()?);
    assert!(!tasks.purge_expired_session()?);
    let c = db.0.lock().unwrap();
    assert!(!c.query_row(
        "SELECT EXISTS(SELECT 1 FROM events WHERE task_id=?1 OR (kind='session.child' AND payload->>'$.task_id'=?1))
         OR EXISTS(SELECT 1 FROM bot_items WHERE task=?1)",
        [&child.id], |r|r.get::<_,bool>(0))?);
    Ok(())
}

#[test]
fn cascade_moves_only_the_selected_tree_and_restores_parents_first() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let db = Db::open(&tmp.path().join("db"), tmp.path())?;
    let topic = db.topics().topic("inspiration", "Build")?;
    let root = db
        .topics()
        .entry(&topic.id, &Default::default(), tmp.path())?;
    let tasks = db.tasks();
    let choice = crate::task::agent_choice::AgentChoice::default();
    let defaults = db.topic_agent(&topic.id)?;
    let create = |name: &str, parent: Option<&str>| {
        let spec = choice.spec(&defaults, &topic.id, name, "check", None)?;
        tasks.create(&spec, None, None, parent)
    };
    let front = create("Frontend", Some(&root.id))?;
    let back = create("Backend", Some(&root.id))?;
    let nested = create("Review", Some(&back.id))?;
    let fork = create("Experiment", None)?;
    let sibling = create("Continue", None)?;
    let old = create("Previous", Some(&root.id))?;
    tasks.delete_session(&old.id)?;
    let file = tmp.path().join("keep.txt");
    std::fs::write(&file, "local changes")?;
    for (t, status) in [
        (&root, "failed"),
        (&front, "interrupted"),
        (&back, "interrupted"),
    ] {
        tasks.claim(&t.id, None, false)?;
        tasks.finish(&t.id, status, json!({}))?;
    }
    {
        let c = db.0.lock().unwrap();
        // Ordinary forks also have a child event. A fork-only edge must still be followed.
        c.execute(
            "INSERT INTO session_forks(task,parent,cutoff,base) VALUES(?1,?2,1,'a'),(?3,?1,2,'b')",
            [&nested.id, &back.id, &fork.id],
        )?;
        c.execute(
            "UPDATE session_trash SET deleted_at=unixepoch()-1000 WHERE task_id=?",
            [&old.id],
        )?;
        c.execute(
            "INSERT INTO quota_wait(task_id,account,resets_at) VALUES(?,'default',1)",
            [&front.id],
        )?;
    }
    let preview = tasks.delete_preview(&root.id)?;
    assert_eq!(preview["sessions"].as_array().unwrap().len(), 5);
    assert_eq!(preview["sessions"][3]["fork"], true);
    assert!(tasks.delete_session(&root.id).is_err());
    let moved = tasks.delete_sessions(&root.id, true, preview["revision"].as_str())?;
    let expected = [&root, &front, &back, &nested, &fork];
    assert_eq!(
        moved.iter().map(|t| &t.id).collect::<Vec<_>>(),
        expected.map(|t| &t.id)
    );
    assert!(expected.iter().all(|t| tasks.get_task(&t.id).is_err()));
    assert_eq!(tasks.get_task(&sibling.id)?.topic_id, topic.id);
    assert_eq!(std::fs::read_to_string(file)?, "local changes");
    {
        let c = db.0.lock().unwrap();
        assert_eq!(
            c.query_row(
                "SELECT count(DISTINCT deleted_at) FROM session_trash",
                [],
                |r| r.get::<_, i64>(0)
            )?,
            2
        );
        assert_eq!(
            c.query_row("SELECT count(*) FROM quota_wait", [], |r| r
                .get::<_, i64>(0))?,
            0
        );
        assert!(c.query_row(
            "SELECT entry_task_id IS NULL FROM topics WHERE id=?",
            [&topic.id],
            |r| r.get::<_, bool>(0)
        )?);
    }
    for child in [&front, &nested, &fork] {
        assert!(tasks.restore_session(&child.id).is_err());
    }
    for t in expected {
        tasks.restore_session(&t.session.id)?;
    }
    assert_eq!(tasks.get_task(&root.id)?.status, "failed");
    assert_eq!(tasks.get_task(&front.id)?.status, "interrupted");
    assert_eq!(tasks.get_task(&nested.id)?.parent_task_id, Some(back.id));
    assert_eq!(tasks.get_task(&fork.id)?.fork_from, Some(nested.id));
    assert!(tasks.get_task(&old.id).is_err());
    assert_eq!(
        db.topics()
            .entry(&topic.id, &Default::default(), tmp.path())?
            .id,
        root.id
    );
    Ok(())
}

#[test]
fn cascade_rechecks_every_member_and_rolls_back_late_failures() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let db = Db::open(&tmp.path().join("db"), tmp.path())?;
    let tasks = db.tasks();
    let topic = db.topics().topic("inspiration", "Atomic")?;
    let root = db
        .topics()
        .entry(&topic.id, &Default::default(), tmp.path())?;
    let choice = crate::task::agent_choice::AgentChoice::default();
    let defaults = db.topic_agent(&topic.id)?;
    let spec = choice.spec(&defaults, &topic.id, "check", "run", None)?;
    let child = tasks.create(&spec, None, None, Some(&root.id))?;
    let preview = tasks.delete_preview(&root.id)?;
    let leaf = tasks.create(&spec, None, None, Some(&child.id))?;
    let rejected = |expected: Option<&str>, reason: &str| -> Result<()> {
        let err = tasks
            .delete_sessions(&root.id, true, expected)
            .err()
            .expect("must reject");
        assert!(err.to_string().contains(reason), "{err}");
        for task in [&root, &child, &leaf] {
            tasks.get_task(&task.id)?;
        }
        assert_eq!(
            db.topics()
                .entry(&topic.id, &Default::default(), tmp.path())?
                .id,
            root.id
        );
        Ok(())
    };
    rejected(preview["revision"].as_str(), "Sessions changed")?;
    let preview = tasks.delete_preview(&root.id)?;
    tasks.claim(&leaf.id, None, false)?;
    rejected(preview["revision"].as_str(), &leaf.id)?;
    for state in ["needs_input", "waiting_for_approval"] {
        db.0.lock()
            .unwrap()
            .execute("UPDATE tasks SET status=? WHERE id=?", [state, &leaf.id])?;
        rejected(None, "Stop the session")?;
    }
    tasks.finish(&leaf.id, "interrupted", json!({}))?;
    tasks.event(&leaf.id, "session.compact", json!({"status":"running"}))?;
    rejected(None, "compaction")?;
    tasks.event(&leaf.id, "session.compact", json!({"status":"completed"}))?;
    db.0.lock().unwrap().execute(
        "INSERT INTO session_switches(task_id,request_id,provider,state) VALUES(?,'a','codex','pending')",
        [&leaf.id],
    )?;
    rejected(None, "switch pending")?;
    {
        let c = db.0.lock().unwrap();
        c.execute("DELETE FROM session_switches WHERE task_id=?", [&leaf.id])?;
        c.execute(
            "INSERT INTO quota_wait(task_id,account,resets_at) VALUES(?,'default',1)",
            [&leaf.id],
        )?;
        c.execute_batch("CREATE TEMP TRIGGER fail_cleanup BEFORE DELETE ON quota_wait BEGIN SELECT RAISE(ABORT,'late failure'); END;")?;
    }
    rejected(None, "late failure")?;
    {
        let c = db.0.lock().unwrap();
        c.execute_batch("DROP TRIGGER fail_cleanup")?;
        c.execute(
            "INSERT INTO races(id,topic,kind,base) VALUES('r',?,'individual','base')",
            [&topic.id],
        )?;
        c.execute(
            "INSERT INTO racers(race,task,tree) VALUES('r',?,'tree')",
            [&leaf.id],
        )?;
    }
    rejected(None, "Race entries")?;
    db.0.lock().unwrap().execute(
        "INSERT INTO orchestration_roots(task_id,provider,permission_mode) VALUES(?,'codex','ask_for_approval')",
        [&child.id],
    )?;
    rejected(None, "Commander")?;
    Ok(())
}

#[test]
fn expiry_only_purges_manually_deleted_sessions_in_pages() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("db");
    let db = Db::open(&path, tmp.path())?;
    let topic = db.topics().topic("inspiration", "Archive")?;
    let entry = db
        .topics()
        .entry(&topic.id, &Default::default(), tmp.path())?;
    let other = db
        .tasks()
        .task(&topic.id, "Keep", "stay", "ask_for_approval")?;
    db.topics().set_archived(&topic.id, true)?;
    {
        let c = db.0.lock().unwrap();
        c.execute(
            "INSERT INTO events(task_id,kind,payload) VALUES(?,'agent.frame','{}')",
            [&entry.id],
        )?;
        c.execute(
            "WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<256)
           INSERT INTO events(task_id,kind,payload,frame_base)
           SELECT ?1,'agent.frame','{}',?2 FROM n",
            rusqlite::params![entry.id, c.last_insert_rowid()],
        )?;
    }
    db.tasks().delete_session(&entry.id)?;
    assert!(!db.tasks().purge_expired_session()?);
    assert!(db.tasks().claim(&entry.id, None, false).is_err());
    let count = |db: &Db, table: &str| -> Result<i64> {
        Ok(db.0.lock().unwrap().query_row(
            &format!("SELECT count(*) FROM {table} WHERE task_id=?"),
            [&entry.id],
            |r| r.get(0),
        )?)
    };
    assert_eq!(count(&db, "expanded_events")?, 0);
    assert_eq!(count(&db, "events")?, 257);
    db.0.lock().unwrap().execute(
        "UPDATE session_trash SET deleted_at=unixepoch()-30*86400",
        [],
    )?;
    assert!(db.tasks().restore_session(&entry.id).is_err());
    assert!(db.tasks().purge_expired_session()?);
    assert_eq!(count(&db, "events")?, 1);
    drop(db);
    let db = Db::open(&path, tmp.path())?;
    assert!(db.tasks().purge_expired_session()?);
    assert!(!db.tasks().purge_expired_session()?);
    for table in [
        "sessions",
        "events",
        "task_execution",
        "task_accounts",
        "session_trash",
    ] {
        assert_eq!(count(&db, table)?, 0);
    }
    assert_eq!(db.tasks().get_task(&other.id)?.topic_id, topic.id);
    let c = db.0.lock().unwrap();
    assert_eq!(
        c.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r
            .get::<_, i64>(
            0
        ))?,
        0
    );
    Ok(())
}

#[test]
fn bot_questions_and_destinations_survive_upgrade_and_reopen() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("bot.sqlite");
    let form = json!({"kind":"question","blocking":true,"questions":[{"id":"q0","text":"环境？","mode":"single",
        "secret":false,"allow_text":false,"options":[{"id":"dev","label":"测试"}]}]});
    let old = json!({"createSurface":{"dataModel":{"question":{"interaction":form},"submit":"继续"},"components":[
        {"component":"Text","text":"背景"},{"component":"Button","label":"原会话",
        "action":{"event":{"name":"reveal","context":{"taskId":"task","requestId":"request"}}}}
    ]}});
    {
        let db = Db::open(&file, dir.path())?;
        let conn = db.0.lock().unwrap();
        conn.execute_batch(
            "PRAGMA user_version=22;
            INSERT INTO bot_flows(id,settings,state,token) VALUES('f','{}','waiting','stale');",
        )?;
        conn.execute(
            "INSERT INTO bot_items(id,flow,kind,text,data,pending,signature)
            VALUES('old','f','ask','环境？',?,1,'digest')",
            [old.to_string()],
        )?;
    }
    for _ in 0..2 {
        let db = Db::open(&file, dir.path())?;
        let conn = db.0.lock().unwrap();
        let data:String=conn.query_row("SELECT data FROM bot_items b JOIN bot_flows f ON b.flow=f.id
            WHERE b.id='old' AND b.pending AND b.signature='digest' AND f.token IS NULL AND f.state='waiting'",[],|r|r.get(0))?;
        let item: serde_json::Value = serde_json::from_str(&data)?;
        assert_eq!(
            item,
            json!({"prompt":"背景","submit":"继续","interaction":form,
            "links":[{"label":"原会话","target":{"taskId":"task","requestId":"request"}}]})
        );
        let reply =
            json!({"kind":"question","answers":[{"question_id":"q0","option_ids":["dev"]}]});
        assert_eq!(
            crate::agents::interaction::validate_answers(&item["interaction"], &reply)?.concat(),
            ["测试"]
        );
    }
    Ok(())
}
