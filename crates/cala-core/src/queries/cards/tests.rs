use super::*;
use crate::sqlite::Db;
use rusqlite::params;

#[test]
fn space_cards_survive_reopen_and_merge_parallel_intervals() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = Db::open(&path, dir.path())?;
    let topic = db.topics().topic("inspiration", "Build")?;
    let a = db.tasks().task(&topic.id, "A", "a", "ask_for_approval")?.id;
    let b = db.tasks().task(&topic.id, "B", "b", "ask_for_approval")?.id;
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
    event(
        &a,
        2,
        "request.pending",
        json!({"id":"optional","interaction":{"kind":"question","blocking":false,"questions":[]}}),
    )?;
    event(
        &a,
        3,
        "request.pending",
        json!({"id":"q","interaction":{"kind":"question","blocking":true,"questions":[]}}),
    )?;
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
    assert_eq!(db.snapshot()?["topics"], board["topics"]);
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
    let id = db.tasks().task(&topic.id, "A", "a", "ask_for_approval")?.id;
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

#[test]
fn monitor_assigns_turns_to_start_window_and_deduplicates_reports() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = Db::open(&path, dir.path())?;
    let topic = db.topics().topic("inspiration", "Monitor")?;
    let id = db.tasks().task(&topic.id, "A", "a", "ask_for_approval")?.id;
    let write = |ms: i64, kind: &str, p: Value| -> Result<()> {
        db.0.lock().unwrap().execute("INSERT INTO events(task_id,kind,payload,created_at) VALUES(?,?,?,strftime('%Y-%m-%dT%H:%M:%fZ',?/1000.0,'unixepoch'))",params![id,kind,p.to_string(),ms])?;
        Ok(())
    };
    let start = |at, turn| {
        write(
            at,
            "turn.started",
            json!({"thread_id":"thread","turn_id":turn}),
        )
    };
    let sample = |at, turn, total| {
        write(
            at,
            "agent.frame",
            json!({"method":"thread/tokenUsage/updated","params":{"threadId":"thread","turnId":turn,"tokenUsage":{"total":{"totalTokens":total}}}}),
        )
    };
    let end = |at, turn| {
        write(
            at,
            "agent.frame",
            json!({"method":"turn/completed","params":{"threadId":"thread","turn":{"id":turn}}}),
        )
    };
    let monitor = || db.monitor("personal", Some("inspiration"), 1000, 2000);
    start(999, "prev")?;
    sample(1001, "prev", 80)?;
    end(1002, "prev")?;
    start(1050, "one")?;
    assert!(monitor()?["total_tokens"].is_null());
    sample(1060, "one", 80)?;
    assert_eq!(monitor()?["total_tokens"], 0);
    assert_eq!(monitor()?["complete"], false);
    sample(1070, "one", 96)?;
    start(2000, "next")?;
    sample(2001, "next", 120)?;
    sample(2002, "one", 96)?;
    end(2003, "one")?;
    let expected = monitor()?;
    assert_eq!(expected["total_tokens"], 16);
    assert_eq!(expected["complete"], true);
    assert!(expected["output_tokens_per_second"].is_null());
    assert_eq!(
        db.monitor("personal", Some("another"), 1000, 2000)?["total_tokens"],
        0
    );
    assert_eq!(db.monitor("another", None, 1000, 2000)?["total_tokens"], 0);
    assert_eq!(db.monitor("personal", None, 1000, 2000)?, expected);
    assert_eq!(
        Db::open(&path, dir.path())?.monitor("personal", None, 1000, 2000)?,
        expected
    );
    start(2100, "missing")?;
    end(2101, "missing")?;
    start(3000, "uncertain")?;
    sample(3010, "uncertain", 150)?;
    end(3020, "uncertain")?;
    let unknown = db.monitor("personal", None, 3000, 4000)?;
    assert!(unknown["total_tokens"].is_null());
    assert_eq!(unknown["complete"], false);
    start(3030, "known")?;
    sample(3040, "known", 155)?;
    end(3050, "known")?;
    let partial = db.monitor("personal", None, 3000, 4000)?;
    assert_eq!(partial["total_tokens"], 5);
    assert_eq!(partial["complete"], false);
    // Batch attribution must equal separate windows, including delayed and repeated reports.
    let boundaries = [0, 1000, 2000, 3000, 4000, 5000];
    let activity = db.token_activity("personal", Some("inspiration"), &boundaries)?;
    for (index, window) in boundaries.windows(2).enumerate() {
        let single = db.monitor("personal", Some("inspiration"), window[0], window[1])?;
        for field in ["total_tokens", "complete", "turns", "from_ms", "to_ms"] {
            assert_eq!(
                activity["days"][index][field], single[field],
                "{index} {field}"
            );
        }
    }
    assert_eq!(activity["days"][4]["total_tokens"], 0);
    assert_eq!(activity["days"][4]["complete"], true);
    assert!(db.token_activity("personal", None, &[1, 1]).is_err());
    assert!(db.token_activity("personal", None, &[]).is_err());
    let dst = [0, 86_400_000, 169_200_000, 259_200_000];
    let days = db.token_activity("personal", None, &dst)?;
    assert_eq!(days["days"][1]["to_ms"], dst[2]);
    Ok(())
}

#[test]
fn monitor_weights_only_attributed_native_api_samples() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = Db::open(&path, dir.path())?;
    let topic = db.topics().topic("inspiration", "Rate")?;
    let t = db
        .tasks()
        .task(&topic.id, "rate", "test", "ask_for_approval")?;
    let event = |kind, value| db.tasks().event(&t.id, kind, value);
    for (turn, tokens, ms) in [("a", 100, 1000), ("b", 0, 3000), ("c", 50, 0)] {
        event("turn.started", json!({"thread_id":"thread","turn_id":turn}))?;
        let result = json!({"type":"result","subtype":"success","duration_api_ms":ms,"duration_ms":9000,"usage":{"input_tokens":3,"output_tokens":tokens}});
        let frame = json!({"method":"turn/completed","params":{"threadId":"thread","turn":{"id":turn,"status":"completed","error":result}}});
        event("agent.frame", frame.clone())?;
        event("agent.frame", frame)?;
    }
    let check = |db: &Db| -> Result<()> {
        let v = db.monitor("personal", Some("inspiration"), 0, 4_000_000_000_000)?;
        assert_eq!(
            v["model_api_usage"],
            json!({"output_tokens":100,"duration_ms":4000})
        );
        assert_eq!(v["output_tokens_per_second"], 25.0);
        assert_eq!(v["rate_measured_turns"], 2);
        assert_eq!(v["turns"], 3);
        Ok(())
    };
    check(&db)?;
    check(&Db::open(&path, dir.path())?)?;
    event(
        "turn.started",
        json!({"thread_id":"codex","turn_id":"turn"}),
    )?;
    event(
        "agent.frame",
        json!({"method":"turn/completed","params":{"threadId":"codex","turn":{"id":"turn","status":"completed"}},"calaOutputRate":{"basis":"observed_active_turn","output_tokens":1000,"duration_ms":1000}}),
    )?;
    let mixed = db.monitor("personal", None, 0, 4_000_000_000_000)?;
    assert_eq!(
        mixed["output_rate_groups"]["observed_active_turn"]["output_tokens"],
        1000
    );
    assert_eq!(mixed["rate_measured_turns"], 3);
    assert_eq!(mixed["output_rate"]["basis"], "model_api");
    assert_eq!(mixed["output_tokens_per_second"], 25.0);
    Ok(())
}

#[test]
fn token_activity_uses_execution_history_and_reroutes_not_current_settings() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Db::open(&dir.path().join("db"), dir.path())?;
    let topic = db.topics().topic("inspiration", "Grouped usage")?;
    let task = db
        .tasks()
        .task(&topic.id, "History", "fixture", "ask_for_approval")?;
    let write = |ms: i64, kind: &str, payload: Value| -> Result<()> {
        db.0.lock().unwrap().execute("INSERT INTO events(task_id,kind,payload,created_at) VALUES(?,?,?,strftime('%Y-%m-%dT%H:%M:%fZ',?/1000.0,'unixepoch'))",params![task.id,kind,payload.to_string(),ms])?;
        Ok(())
    };
    write(
        100,
        "session.ready",
        json!({"thread_id":"thread","agent":"codex","configuration":{"model":"model-a"}}),
    )?;
    for (i, model, total) in [(1, "model-a", 100), (2, "model-b", 160)] {
        write(
            1000 + i * 10,
            "turn.started",
            json!({"thread_id":"thread","turn_id":i.to_string(),"model":model}),
        )?;
        let frame = json!({"method":"thread/tokenUsage/updated","params":{"threadId":"thread","turnId":i.to_string(),"tokenUsage":{"total":{"totalTokens":total}}}});
        write(1001 + i * 10, "agent.frame", frame.clone())?;
        write(1002 + i * 10, "agent.frame", frame)?;
        write(
            1003 + i * 10,
            "agent.frame",
            json!({"method":"turn/completed","params":{"threadId":"thread","turn":{"id":i.to_string()}}}),
        )?;
    }
    write(
        1030,
        "agent.frame",
        json!({"method":"model/rerouted","params":{"threadId":"thread","turnId":"2","toModel":"model-c"}}),
    )?;
    write(
        1040,
        "session.ready",
        json!({"thread_id":"thread","agent":"claude","configuration":{"model":"future-model"}}),
    )?;
    let result = db.token_activity("personal", None, &[1000, 2000])?;
    assert_eq!(result["days"][0]["total_tokens"], 160);
    let groups = result["days"][0]["breakdown"].as_array().unwrap();
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0]["agent"], "codex");
    assert_eq!(groups[0]["model"], "model-a");
    assert_eq!(groups[0]["total_tokens"], 100);
    assert_eq!(groups[1]["model"], "model-c");
    assert_eq!(groups[1]["total_tokens"], 60);
    Ok(())
}

#[test]
fn parallel_time_matches_each_ticks_dominant_phase() {
    // All 3^6 schedules of two tasks across three ticks, including simultaneous changes.
    for mut schedule in 0..729 {
        let mut tasks = [Timeline::default(), Timeline::default()];
        let mut phases = [Phase::Idle; 2];
        let mut expected = [0; 2];
        for tick in 0..3 {
            for (task, phase) in tasks.iter_mut().zip(&mut phases) {
                task.start = Some(0);
                let next = [Phase::Idle, Phase::Running, Phase::Waiting][schedule % 3];
                schedule /= 3;
                task.change(tick, *phase, next);
                *phase = next;
            }
            if phases.contains(&Phase::Running) {
                expected[0] += 1;
            } else if phases.contains(&Phase::Waiting) {
                expected[1] += 1;
            }
        }
        let [mut a, b] = tasks;
        a.merge(&b);
        let view = a.view(3, false);
        assert_eq!(view["running_ms"], expected[0]);
        assert_eq!(view["waiting_ms"], expected[1]);
    }
}
