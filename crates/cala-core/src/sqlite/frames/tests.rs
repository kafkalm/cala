use super::*;
use crate::{queries::events::Cursor, sqlite::read_connection, task::repository::DeltaStream};
use serde_json::{json, Value};

fn start(db: &Db) -> Result<(String, String)> {
    let topic = db.topics().topic("inspiration", "history")?.id;
    let task = db
        .tasks()
        .task(&topic, "task", "goal", "ask_for_approval")?
        .id;
    db.tasks().claim(&task, None, false)?;
    Ok((topic, task))
}

#[test]
fn delta_pages_are_self_contained_even_after_restart() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = Db::open(&path, dir.path())?;
    let (_, id) = start(&db)?;
    let mut stream = DeltaStream::default();
    let mut originals = Vec::new();
    for i in 0..211 {
        let mut frame = json!({"method":if i < 205 {"item/agentMessage/delta"} else {"item/commandExecution/outputDelta"},
            "emittedAtMs": 10000+i,
            "params":{"itemId":format!("段-{}", i/205), "threadId":"t\\\"\n", "turnId":"回合🦀",
            "delta":format!("中\n\t\\\"\0🦀-{i}")}});
        if i == 208 {
            frame["params"]["extra"] = json!(42);
        }
        if i == 209 {
            frame["params"].as_object_mut().unwrap().remove("itemId");
        }
        if i == 210 {
            stream = DeltaStream::default();
        }
        db.tasks().frame(&id, &frame, &mut stream)?;
        originals.push(frame);
    }
    let (first, compact, bases): (i64, i64, i64) = db.0.lock().unwrap().query_row(
        "SELECT min(id),count(frame_base),count(DISTINCT frame_base) FROM events
         WHERE kind='agent.frame' AND task_id=?",
        [&id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    assert_eq!((compact, bases), (206, 2));
    drop(db);
    let db = Db::open(&path, dir.path())?;
    let page = |after, before| -> Result<Vec<Value>> {
        let p = db.event_page(Cursor {
            after,
            before,
            task_id: Some(id.clone()),
            ..Default::default()
        })?;
        p.events
            .iter()
            .map(|e| Ok(serde_json::to_value(e)?["payload"].take()))
            .collect()
    };
    assert_eq!(page(first, None)?, originals[1..101]);
    assert_eq!(page(0, Some(first + 201))?, originals[101..201]);
    assert_eq!(page(first + 200, None)?, originals[201..]);
    let c = db.0.lock().unwrap();
    let mut q =
        c.prepare("SELECT payload FROM expanded_events WHERE kind='agent.frame' ORDER BY id")?;
    let restored = q
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    assert_eq!(
        restored,
        originals.iter().map(Value::to_string).collect::<Vec<_>>()
    );
    Ok(())
}

fn command(method: &str, size: usize) -> Value {
    json!({"method":method, "params":{"threadId":"thread","turnId":"turn",
      "item":{"id":"cmd","type":"commandExecution","command":"cat log","exitCode":0,
      "aggregatedOutput":"日志\n\0🦀".repeat(size)}}})
}

#[test]
fn archive_packs_only_large_commands_and_preserves_reads() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = Db::open(&path, dir.path())?;
    let (topic, id) = start(&db)?;
    let reader = read_connection(&path)?.unwrap();
    for method in ["item/started", "item/completed", "other"] {
        db.tasks()
            .event(&id, "agent.frame", command(method, 1000))?;
    }
    db.tasks()
        .event(&id, "agent.frame", command("item/completed", 2))?;
    let mut other = command("item/completed", 1000);
    other["params"]["item"]["type"] = json!("agentMessage");
    db.tasks().event(&id, "agent.frame", other)?;
    db.tasks()
        .finish(&id, "completed", json!({"summary":"done"}))?;
    let packed = || {
        reader.query_row("SELECT count(frame_gzip) FROM events", [], |r| {
            r.get::<_, usize>(0)
        })
    };
    let snapshot = |db: &Db| -> Result<_> {
        Ok((
            serde_json::to_vec(&db.event_page(Cursor::default())?)?,
            serde_json::to_vec(&db.event_page(Cursor {
                task_id: Some(id.clone()),
                tail: true,
                ..Default::default()
            })?)?,
            db.read_history(&id, 0, 100, None, false)?,
            db.find_messages(&id, "done")?,
        ))
    };
    let before = snapshot(&db)?;
    pack_task(&db, &reader, &id, &|| false)?;
    assert_eq!(packed()?, 0);
    db.topics().set_archived(&topic, true)?;
    pack_task(&db, &reader, &id, &|| false)?;
    assert_eq!(packed()?, 2);
    assert!(reader.query_row(
        "SELECT min(original_bytes=octet_length(payload)) FROM expanded_events WHERE original_bytes IS NOT NULL",
        [], |r| r.get::<_,bool>(0))?);
    assert_eq!(before, snapshot(&db)?);
    drop(db);
    let db = Db::open(&path, dir.path())?;
    pack_task(&db, &reader, &id, &|| false)?;
    db.topics().set_archived(&topic, false)?;
    assert_eq!(before, snapshot(&db)?);
    db.0.lock().unwrap().execute(
        "UPDATE events SET frame_gzip=x'0012' WHERE frame_gzip IS NOT NULL",
        [],
    )?;
    assert!(db.event_page(Cursor::default()).is_err());
    Ok(())
}

#[test]
fn eligibility_is_rechecked_before_installing_each_batch() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = Db::open(&path, dir.path())?;
    let (topic, id) = start(&db)?;
    let reader = read_connection(&path)?.unwrap();
    db.topics().set_archived(&topic, true)?;
    db.tasks()
        .event(&id, "agent.frame", command("item/completed", 1000))?;
    assert!(!eligible(&reader, &id)?);
    db.tasks().finish(&id, "completed", json!({}))?;
    assert!(eligible(&reader, &id)?);
    db.topics().set_archived(&topic, false)?;
    let sql = |s: &str| db.0.lock().unwrap().execute_batch(s);
    sql("UPDATE events SET created_at=datetime('now','-7 days','+1 hour')")?;
    assert!(!eligible(&reader, &id)?);
    sql("UPDATE events SET created_at=datetime('now','-7 days')")?;
    assert!(eligible(&reader, &id)?);
    db.0.lock().unwrap().execute(
        "INSERT INTO races(id,topic,kind,base) VALUES('r',?,'individual','base')",
        [&topic],
    )?;
    assert!(!eligible(&reader, &id)?);
    sql("UPDATE races SET decision='done';
         UPDATE tasks SET reply_review=json_object('kind','reply')")?;
    assert!(!eligible(&reader, &id)?);
    sql("UPDATE tasks SET reply_review=NULL")?;
    assert!(eligible(&reader, &id)?);
    let checks = std::cell::Cell::new(0);
    pack_task(&db, &reader, &id, &|| {
        if checks.get() == 1 {
            sql("UPDATE tasks SET status='running'").unwrap();
        }
        checks.set(checks.get() + 1);
        false
    })?;
    assert!(!eligible(&reader, &id)?);
    sql("UPDATE tasks SET status='completed'")?;
    assert_eq!(
        reader.query_row("SELECT count(*) FROM pending_command_frames", [], |r| r
            .get::<_, usize>(
            0
        ))?,
        1
    );
    pack_task(&db, &reader, &id, &|| false)?;
    assert_eq!(
        reader.query_row("SELECT count(frame_gzip) FROM events", [], |r| r
            .get::<_, usize>(0))?,
        1
    );
    Ok(())
}

#[test]
fn retention_prunes_exact_streams_only_and_keeps_final_results() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = Db::open(&path, dir.path())?;
    let reader = read_connection(&path)?.unwrap();
    let (_, id) = start(&db)?;
    let mut stream = DeltaStream::default();
    db.0.lock().unwrap().execute(
        "UPDATE sessions SET provider_id='thread' WHERE task_id=?",
        [&id],
    )?;
    for _ in 0..520 {
        db.tasks().frame(
            &id,
            &json!({"method":"item/agentMessage/delta","params":{
            "threadId":"thread","turnId":"turn","itemId":"msg","delta":"答"}}),
            &mut stream,
        )?;
    }
    let reply = "答".repeat(520);
    db.tasks().event(&id,"agent.frame",json!({"method":"item/completed","params":{"threadId":"thread","turnId":"turn","item":{"type":"agentMessage","id":"msg","text":reply}}}))?;
    let cmd = command("item/completed", 2000);
    let output = cmd["params"]["item"]["aggregatedOutput"].as_str().unwrap();
    for chunk in [output, ""] {
        db.tasks().frame(&id,&json!({"method":"item/commandExecution/outputDelta","params":{"itemId":"cmd","threadId":"thread","turnId":"turn","delta":chunk}}),&mut stream)?;
    }
    db.tasks().event(&id, "agent.frame", &cmd)?;
    db.tasks().event(&id,"agent.frame",json!({"method":"item/agentMessage/delta","params":{"threadId":"thread","turnId":"new","itemId":"msg","delta":"partial"}}))?;
    let count = || {
        reader.query_row(
            "SELECT count(*) FROM events WHERE kind='agent.frame'",
            [],
            |r| r.get::<_, i64>(0),
        )
    };
    prune::sessions(&db, &reader, &|| false)?;
    assert_eq!(count()?, 525);
    db.tasks()
        .finish(&id, "completed", json!({"summary":"ok"}))?;
    prune::sessions(&db, &reader, &|| false)?;
    assert_eq!(count()?, 3);
    let read = |name| {
        reader.query_row(
            "SELECT payload FROM expanded_events WHERE payload->>'$.params.item.id'=?",
            [name],
            |r| r.get::<_, String>(0),
        )
    };
    assert_eq!(serde_json::from_str::<Value>(&read("cmd")?)?, cmd);
    db.0.lock().unwrap().execute(
        "UPDATE events SET created_at=datetime('now','-31 days')",
        [],
    )?;
    pack_task(&db, &reader, &id, &|| false)?;
    prune::sessions(&db, &reader, &|| false)?;
    let trimmed = serde_json::from_str::<Value>(&read("cmd")?)?;
    let item = &trimmed["params"]["item"];
    assert_eq!(item["command"], "cat log");
    assert_eq!(item["exitCode"], 0);
    assert_eq!(item["outputTruncated"], true);
    assert!(item["aggregatedOutput"].as_str().unwrap().len() < 1024);
    assert_eq!(
        serde_json::from_str::<Value>(&read("msg")?)?["params"]["item"]["text"],
        reply
    );
    assert_eq!(count()?, 3);
    let (_, prompt, _, provider) = db.tasks().claim(&id, Some("continue"), false)?;
    assert_eq!(prompt, "continue");
    assert_eq!(provider.as_deref(), Some("thread"));
    Ok(())
}

#[test]
fn child_tools_age_out_first_and_fork_history_is_pinned() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = Db::open(&path, dir.path())?;
    let reader = read_connection(&path)?.unwrap();
    let (topic, parent) = start(&db)?;
    let child = db
        .tasks()
        .task(&topic, "child", "goal", "ask_for_approval")?
        .id;
    db.tasks()
        .event(&parent, "session.child", json!({"task_id":child}))?;
    db.tasks().claim(&child, None, false)?;
    for id in [&parent, &child] {
        db.tasks()
            .event(id, "agent.frame", command("item/completed", 2000))?;
        db.tasks().finish(id, "completed", json!({}))?;
    }
    db.0.lock()
        .unwrap()
        .execute("UPDATE events SET created_at=datetime('now','-3 days')", [])?;
    prune::sessions(&db, &reader, &|| false)?;
    let trimmed = || {
        reader.query_row(
            "SELECT task_id FROM events WHERE payload->>'$.params.item.outputTruncated'=1",
            [],
            |r| r.get::<_, String>(0),
        )
    };
    assert_eq!(trimmed()?, child);
    db.0.lock().unwrap().execute(
        "INSERT INTO session_forks(task,parent,cutoff,base) VALUES(?,?,123,'base')",
        params![child, parent],
    )?;
    db.0.lock().unwrap().execute(
        "UPDATE events SET created_at=datetime('now','-32 days')",
        [],
    )?;
    prune::sessions(&db, &reader, &|| false)?;
    assert_eq!(
        reader.query_row(
            "SELECT count(*) FROM events WHERE payload->>'$.params.item.outputTruncated'=1",
            [],
            |r| r.get::<_, i64>(0)
        )?,
        1
    );
    Ok(())
}

#[test]
fn reclaims_pages_in_new_and_preexisting_stores() -> Result<()> {
    for legacy in [false, true] {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("db");
        if legacy {
            let db = Db::open(&path, dir.path())?;
            db.0.lock()
                .unwrap()
                .execute_batch("PRAGMA auto_vacuum=NONE; VACUUM;")?;
        }
        let db = Db::open(&path, dir.path())?;
        let pragma = |name| {
            db.0.lock()
                .unwrap()
                .pragma_query_value(None, name, |r| r.get::<_, u64>(0))
        };
        db.0.lock().unwrap().execute_batch("CREATE TABLE scratch(data BLOB); INSERT INTO scratch VALUES(zeroblob(18000000)); DROP TABLE scratch;")?;
        let before = pragma("page_count")?;
        reclaim(&db, dir.path())?;
        assert_eq!(pragma("auto_vacuum")?, 2);
        assert!(pragma("page_count")? < before);
    }
    Ok(())
}
