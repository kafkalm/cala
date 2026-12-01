use super::*;
use crate::sqlite::Db;
use rusqlite::params;

#[test]
fn space_cards_survive_reopen_and_merge_parallel_intervals() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = Db::open(&path, dir.path())?;
    let topic = db.topics().topic("inspiration", "Build")?;
    let a = db.tasks().task(&topic.id, "A", "a", "read-only")?.id;
    let b = db.tasks().task(&topic.id, "B", "b", "read-only")?.id;
    let snapshot = || db.space_snapshot(Some("personal"));
    assert!(snapshot()?["tasks"][0]["timing"]["started_at"].is_null());
    let event = |id: &str, second: i64, kind: &str, data: Value| -> Result<()> {
        db.0.lock().unwrap().execute(
            "INSERT INTO events(task_id,kind,payload,created_at) VALUES(?,?,?,strftime('%Y-%m-%dT%H:%M:%fZ',?,'unixepoch'))",
            params![id,kind,data.to_string(),second],
        )?;
        Ok(())
    };
    let provider = |second, method, data| {
        event(
            &a,
            second,
            "agent.frame",
            json!({"method":method,"params":data}),
        )
    };
    event(&a, 1, "started", json!({}))?;
    for (i, turn, input) in [(1, "one", 12), (2, "two", 20)] {
        event(
            &a,
            i,
            "turn.started",
            json!({"thread_id":"thread","turn_id":turn}),
        )?;
        for _ in 0..2 {
            provider(
                i,
                "thread/tokenUsage/updated",
                json!({"threadId":"thread","turnId":turn,"tokenUsage":{"total":{"inputTokens":input,"outputTokens":0,"cachedInputTokens":0,"totalTokens":input}}}),
            )?;
        }
        provider(
            i,
            "turn/completed",
            json!({"threadId":"thread","turn":{"id":turn}}),
        )?;
    }
    event(&a, 3, "request.pending", json!({"id":"q","params":{}}))?;
    event(&b, 4, "started", json!({}))?;
    event(&b, 6, "failed", json!({}))?;
    event(&a, 7, "request.answered", json!({"id":"q"}))?;
    event(&a, 8, "completed", json!({}))?;
    db.0.lock().unwrap().execute(
        "UPDATE tasks SET status=CASE WHEN id=? THEN 'failed' ELSE 'completed' END",
        [&b],
    )?;
    let board = snapshot()?;
    let t = &board["topics"][0];
    assert_eq!(
        t["timing"],
        json!({"started_at":1000,"finished_at":8000,"elapsed_ms":7000,"running_ms":5000,"waiting_ms":2000,"waiting_since":null})
    );
    assert_eq!(t["device"], board["device"]);
    assert_eq!(t["usage"]["total_tokens"], 20);
    assert_eq!(t["usage"]["complete"], false);
    assert_eq!(board["tasks"][0]["usage"]["complete"], true);
    assert_eq!(board["tasks"][0]["usage"]["output_tokens"], 0);
    assert!(board["tasks"][1]["usage"]["output_tokens"].is_null());
    drop(db);
    let restored = Db::open(&path, dir.path())?.snapshot()?;
    assert_eq!(restored["topics"], board["topics"]);
    assert_eq!(restored["tasks"], board["tasks"]);
    Ok(())
}

#[test]
fn distinct_threads_and_turn_results_survive_replay() {
    let mut usage = Usage::default();
    for (thread, data) in [
        (
            "claude",
            json!({"claude":"result","usage":{"input_tokens":2,"cache_read_input_tokens":4,"cache_creation_input_tokens":1,"output_tokens":3}}),
        ),
        (
            "acp",
            json!({"stopReason":"end_turn","usage":{"inputTokens":8,"outputTokens":0,"totalTokens":8}}),
        ),
    ] {
        let mut frame = data;
        frame["thread"] = json!(thread);
        frame["turn"] = json!("1");
        usage.event("turn.started", &frame);
        usage.event("turn/completed", &frame);
        usage.event("turn/completed", &frame);
    }
    let (tokens, complete) = usage.summary();
    assert_eq!(
        usage_view(tokens, complete),
        json!({"input_tokens":15,"output_tokens":3,"cached_input_tokens":4,"total_tokens":18,"complete":true})
    );
    usage.event("turn.started", &json!({"thread":"acp","turn":"2"}));
    usage.event(
        "turn/completed",
        &json!({"thread":"acp","turn":"2","stopReason":"end_turn","used":100}),
    );
    assert!(!usage.summary().1);
}

#[test]
fn pending_secret_question_exposes_prompt_only_and_survives_snapshot() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Db::open(&dir.path().join("db"), dir.path())?;
    let topic = db.topics().topic("inspiration", "Build")?;
    let id = db.tasks().task(&topic.id, "A", "a", "read-only")?.id;
    db.tasks().claim(&id, None, false)?;
    let q = db.tasks().add_request(
        &id,
        &json!(1),
        "item/tool/requestUserInput",
        &json!({"questions":[{"id":"secret","question":"Enter the key","isSecret":true}]}),
    )?;
    let board = db.snapshot()?;
    let card = &board["tasks"][0];
    let attention = &card["attention"];
    assert_eq!(attention["request_id"], q);
    assert_eq!(attention["kind"], "question");
    assert_eq!(attention["title"], "Enter the key");
    assert!(attention["since"].is_i64());
    assert_eq!(attention["since"], card["timing"]["waiting_since"]);
    assert_eq!(attention, &board["topics"][0]["attention"]);
    db.tasks().expire_request(&id, &q)?;
    assert!(db.snapshot()?["tasks"][0]["attention"].is_null());
    Ok(())
}
