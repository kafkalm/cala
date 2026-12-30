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
    assert!(t["usage"].get("complete").is_none());
    assert!(board["tasks"][0]["usage"].get("complete").is_none());
    assert_eq!(t["usage"]["total_tokens"], 20);
    assert_eq!(board["tasks"][0]["usage"]["output_tokens"], 0);
    assert!(board["tasks"][1]["usage"]["output_tokens"].is_null());
    assert_eq!(db.snapshot()?["topics"], board["topics"]);
    // After settlement, reconstruct only the timing transitions on a cold
    // board. A wait that overlaps another agent's work must still count once.
    db.import_usage(&a)?;
    db.import_usage(&b)?;
    drop(db);
    let db = Db::open(&path, dir.path())?;
    let restored = db.snapshot()?;
    assert_eq!(restored["topics"], board["topics"]);
    assert_eq!(restored["tasks"], board["tasks"]);
    db.0.lock()
        .unwrap()
        .execute("UPDATE tasks SET status='running' WHERE id=?", [&a])?;
    db.0.lock().unwrap().execute(
        "INSERT INTO events(task_id,kind,payload) VALUES(?,'started','{}')",
        [&a],
    )?;
    let resumed = db.snapshot()?;
    let timing = &resumed["tasks"][0]["timing"];
    assert_eq!(timing["last_response_at"], 8000);
    assert!(timing["finished_at"].is_null());
    assert!(resumed["topics"][0]["timing"]["finished_at"].is_null());
    Ok(())
}

#[test]
fn closed_clocks_resume_only_the_new_intervals_and_survive_a_cache_miss() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = Db::open(&path, dir.path())?;
    let topic = db.topics().topic("inspiration", "Parallel")?;
    let task = db.tasks().task(&topic.id, "A", "a", "ask_for_approval")?.id;
    db.tasks().task(&topic.id, "B", "b", "ask_for_approval")?;
    let turn = |start, end| -> Result<String> {
        {
            let c = db.0.lock().unwrap();
            for (kind, at) in [("started", start), ("completed", end)] {
                c.execute(
                    "INSERT INTO events(task_id,kind,payload,created_at)
                     VALUES(?,?,'{}',strftime('%Y-%m-%dT%H:%M:%fZ',?,'unixepoch'))",
                    params![task, kind, at],
                )?;
            }
            c.execute("UPDATE tasks SET status='completed' WHERE id=?", [&task])?;
        }
        db.import_usage(&task)?;
        Ok(db.0.lock().unwrap().query_row(
            "SELECT usage_state FROM sessions WHERE task_id=?",
            [&task],
            |r| r.get(0),
        )?)
    };
    let first = turn(1, 3)?;
    assert_eq!(db.snapshot()?["tasks"][0]["timing"]["running_ms"], 2000);
    let second = turn(5, 8)?;
    {
        // Only the new turn is available. Replaying it alone would give 3 s.
        let c = db.0.lock().unwrap();
        c.execute_batch(
            "CREATE TEMP VIEW metric_events AS
            SELECT * FROM main.metric_events WHERE unixepoch(created_at) >= 5",
        )?;
        let mut disk = store::Store::new(&path);
        let batch = disk.batch();
        let card = history::resume(&c, &task, Some(&second), true, &batch)?;
        assert_eq!(card.timeline.totals(8000), (5000, 0, None));
        batch.finish();
    }
    // No event table at all on the next hit. A cache newer than the
    // caller's snapshot must not leak a future turn into an older board.
    let mut disk = store::Store::new(&path);
    let batch = disk.batch();
    let empty = Connection::open_in_memory()?;
    let card = history::resume(&empty, &task, Some(&second), true, &batch)?;
    assert_eq!(card.timeline.totals(8000), (5000, 0, None));
    assert!(history::resume(&empty, &task, Some(&first), true, &batch).is_err());
    batch.finish();
    drop(disk);
    drop(db);
    let cache = dir.path().join("db.cards-v1");
    Connection::open(&cache)?.execute("UPDATE clocks SET changes='broken'", [])?;
    let restored = Db::open(&path, dir.path())?.snapshot()?;
    assert_eq!(restored["tasks"][0]["timing"]["running_ms"], 5000);
    std::fs::write(cache, b"not a database")?;
    assert_eq!(
        Db::open(&path, dir.path())?.snapshot()?["tasks"],
        restored["tasks"]
    );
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
    let tokens = usage.summary();
    assert_eq!(
        json!(tokens),
        json!({"input_tokens":15,"output_tokens":3,"cached_input_tokens":4,"total_tokens":18})
    );
    usage.event("turn.started", &json!({"thread":"acp","turn":"2"}));
    usage.event(
        "turn/completed",
        &json!({"thread":"acp","turn":"2","stopReason":"end_turn","used":100}),
    );
    assert_eq!(usage.summary().total_tokens, Some(18));
}

#[test]
fn acp_cache_counts_include_separate_reads_and_writes_once_across_upgrade() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = Db::open(&path, dir.path())?;
    let topic = db.topics().topic("inspiration", "Cache")?;
    let task = db.tasks().task(&topic.id, "A", "a", "ask_for_approval")?.id;
    for (id, usage) in [
        (
            "high",
            json!({"inputTokens":10,"cachedReadTokens":80,"cachedWriteTokens":10,"outputTokens":5,"totalTokens":105}),
        ),
        (
            "low",
            json!({"inputTokens":80,"cachedReadTokens":20,"outputTokens":5,"totalTokens":105}),
        ),
        (
            "inclusive",
            json!({"inputTokens":100,"cachedReadTokens":20,"outputTokens":5,"totalTokens":105}),
        ),
        (
            "missing",
            json!({"inputTokens":50,"outputTokens":5,"totalTokens":55}),
        ),
    ] {
        db.tasks().event(
            &task,
            "turn.started",
            json!({"thread_id":"t","turn_id":id,
            "agent":"agy","model":"test","provider_id":"test"}),
        )?;
        let frame = json!({"method":"turn/completed","params":{"threadId":"t","turn":{
            "id":id,"status":"completed","error":{"stopReason":"end_turn","usage":usage}}}});
        db.tasks().event(&task, "agent.frame", frame.clone())?;
        db.tasks().event(&task, "agent.frame", frame)?;
    }
    {
        let mut c = db.0.lock().unwrap();
        let tx = c.transaction()?;
        history::close(&tx, &task)?;
        tx.commit()?;
    }
    let check = |db: &Db| -> Result<()> {
        let report = db.token_activity("personal", None, &[0, 4_102_444_800_000], None)?;
        let day = &report["days"][0];
        assert_eq!(day["turns"], 4);
        assert_eq!(day["total_tokens"], 370);
        assert_eq!(day["cache_input_tokens"], 300);
        assert_eq!(day["cached_input_tokens"], 120);
        let c = db.0.lock().unwrap();
        assert_eq!(
            c.query_row("SELECT input FROM token_usage_history", [], |r| r
                .get::<_, i64>(0))?,
            350
        );
        assert_eq!(
            c.query_row(
                "SELECT usage_state->>'$.settled.input_tokens' FROM sessions WHERE task_id=?",
                [&task],
                |r| r.get::<_, i64>(0)
            )?,
            350
        );
        Ok(())
    };
    check(&db)?;
    // v16 discarded the high-hit turn and counted the low-hit turn as 20/80.
    db.0.lock().unwrap().execute_batch(
        "UPDATE token_usage_history SET input=240,cache_input=180,cache_read=40,cost_usd=1.25;
         UPDATE sessions SET usage_state=json_set(usage_state,'$.settled.input_tokens',240);
         PRAGMA user_version=16;",
    )?;
    drop(db);
    for _ in 0..2 {
        let db = Db::open(&path, dir.path())?;
        check(&db)?;
        assert_eq!(db.provider_usage()?["test"]["cost_usd"], 1.25);
    }
    Ok(())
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
    let write = |tick: i64, kind: &str, p: Value| -> Result<()> {
        db.0.lock().unwrap().execute("INSERT INTO events(task_id,kind,payload,created_at) VALUES(?,?,?,strftime('%Y-%m-%dT%H:%M:%fZ',?/1000.0,'unixepoch'))",params![id,kind,p.to_string(),tick * 86_400])?;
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
    const DAY: i64 = 86_400_000;
    let monitor = || db.monitor("personal", Some("inspiration"), DAY, 2 * DAY, None);
    start(999, "prev")?;
    sample(1001, "prev", 80)?;
    end(1002, "prev")?;
    db.import_usage(&id)?;
    start(1050, "one")?;
    assert_eq!(monitor()?["turns"], 0);
    sample(1060, "one", 80)?;
    assert_eq!(monitor()?["total_tokens"], 0);
    sample(1070, "one", 96)?;
    start(2000, "next")?;
    sample(2001, "next", 120)?;
    sample(2002, "one", 96)?;
    end(2003, "one")?;
    end(2004, "next")?;
    db.import_usage(&id)?;
    let expected = monitor()?;
    assert_eq!(expected["total_tokens"], 16);
    // A Jan 2 start in the UTC ledger must still appear under Jan 2 when
    // the calendar is viewed in California, eight hours behind UTC.
    db.0.lock()
        .unwrap()
        .execute("UPDATE pairing_host SET usage_zone='UTC'", [])?;
    let viewer = Some("America/Los_Angeles");
    let from = DAY + 8 * 3_600_000;
    let local = db.monitor("personal", None, from, from + DAY, viewer)?;
    assert_eq!(local["total_tokens"], 16);
    let report = db.token_activity(
        "personal",
        None,
        &[from, from + DAY, from + 2 * DAY],
        viewer,
    )?;
    assert_eq!(report["days"][0]["from_ms"], from);
    assert_eq!(report["days"][0]["total_tokens"], 16);
    assert_eq!(report["days"][1]["total_tokens"], 24);
    assert!(expected["output_tokens_per_second"].is_null());
    assert_eq!(
        db.monitor("personal", Some("another"), DAY, 2 * DAY, None)?["total_tokens"],
        0
    );
    assert_eq!(
        db.monitor("another", None, DAY, 2 * DAY, None)?["total_tokens"],
        0
    );
    assert_eq!(db.monitor("personal", None, DAY, 2 * DAY, None)?, expected);
    assert_eq!(
        Db::open(&path, dir.path())?.monitor("personal", None, DAY, 2 * DAY, None)?,
        expected
    );
    start(2100, "missing")?;
    end(2101, "missing")?;
    start(3000, "uncertain")?;
    sample(3010, "uncertain", 150)?;
    end(3020, "uncertain")?;
    db.import_usage(&id)?;
    let unknown = db.monitor("personal", None, 3 * DAY, 4 * DAY, None)?;
    assert!(unknown["total_tokens"].is_null());
    start(3030, "known")?;
    sample(3040, "known", 155)?;
    end(3050, "known")?;
    db.import_usage(&id)?;
    let recorded = db.monitor("personal", None, 3 * DAY, 4 * DAY, None)?;
    assert_eq!(recorded["total_tokens"], 5);
    assert!(recorded.get("complete").is_none());
    // Batch attribution must equal separate windows, including delayed and repeated reports.
    let boundaries = [0, DAY, 2 * DAY, 3 * DAY, 4 * DAY, 5 * DAY];
    let activity = db.token_activity("personal", Some("inspiration"), &boundaries, None)?;
    for (index, window) in boundaries.windows(2).enumerate() {
        let single = db.monitor("personal", Some("inspiration"), window[0], window[1], None)?;
        for field in ["total_tokens", "turns", "from_ms", "to_ms"] {
            assert_eq!(
                activity["days"][index][field], single[field],
                "{index} {field}"
            );
        }
    }
    for field in ["complete", "cost_complete", "cache_complete"] {
        assert!(activity["days"][3].get(field).is_none());
        assert!(activity["days"][3]["breakdown"][0].get(field).is_none());
    }
    assert_eq!(activity["days"][4]["total_tokens"], 0);
    assert!(db.token_activity("personal", None, &[1, 1], None).is_err());
    assert!(db.token_activity("personal", None, &[], None).is_err());
    let dst = [0, 86_400_000, 169_200_000, 259_200_000];
    let days = db.token_activity("personal", None, &dst, None)?;
    assert_eq!(days["days"][1]["to_ms"], dst[2]);
    Ok(())
}

#[test]
fn activity_subtracts_cache_and_price_baselines_before_the_date_range() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Db::open(&dir.path().join("db"), dir.path())?;
    let topic = db.topics().topic("inspiration", "Prices")?;
    let task = db.tasks().task(&topic.id, "A", "a", "ask_for_approval")?;
    let write = |tick: i64, kind: &str, payload: Value| -> Result<()> {
        db.0.lock().unwrap().execute("INSERT INTO events(task_id,kind,payload,created_at) VALUES(?,?,?,strftime('%Y-%m-%dT%H:%M:%fZ',?/1000.0,'unixepoch'))",params![task.id,kind,payload.to_string(),tick * 86_400])?;
        Ok(())
    };
    for (at, id, input, cached, output) in [
        (500, "prior", 500, 250, 50),
        (1500, "current", 1500, 1050, 150),
    ] {
        write(
            at,
            "turn.started",
            json!({"thread_id":"t","turn_id":id,"agent":"codex","model":"gpt-5.4","provider_id":"chatgpt-pool"}),
        )?;
        let sample = json!({"method":"thread/tokenUsage/updated","params":{"threadId":"t","turnId":id,
            "tokenUsage":{"total":{"totalTokens":input+output,"inputTokens":input,"cachedInputTokens":cached,"outputTokens":output}}}});
        write(at + 10, "agent.frame", sample.clone())?;
        write(at + 20, "agent.frame", sample)?;
        write(
            at + 30,
            "agent.frame",
            json!({"method":"turn/completed","params":{"threadId":"t","turn":{"id":id}}}),
        )?;
    }
    db.import_usage(&task.id)?;
    let result = db.token_activity(
        "personal",
        Some("inspiration"),
        &[86_400_000, 172_800_000, 259_200_000],
        None,
    )?;
    let day = &result["days"][0];
    assert_eq!(day["cache_input_tokens"], 1000);
    assert_eq!(day["cached_input_tokens"], 800);
    assert_eq!(day["cost_usd"], 0.0022);
    assert_eq!(result["days"][1]["cost_usd"], 0.);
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
        let v = db.monitor("personal", Some("inspiration"), 0, 4_000_000_000_000, None)?;
        assert_eq!(
            v["model_api_usage"],
            json!({"output_tokens":100,"duration_ms":4000})
        );
        assert_eq!(v["output_tokens_per_second"], 25.0);
        assert_eq!(v["rate_measured_turns"], 2);
        assert_eq!(v["turns"], 3);
        Ok(())
    };
    db.import_usage(&t.id)?;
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
    db.import_usage(&t.id)?;
    let mixed = db.monitor("personal", None, 0, 4_000_000_000_000, None)?;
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
    let write = |tick: i64, kind: &str, payload: Value| -> Result<()> {
        db.0.lock().unwrap().execute("INSERT INTO events(task_id,kind,payload,created_at) VALUES(?,?,?,strftime('%Y-%m-%dT%H:%M:%fZ',?/1000.0,'unixepoch'))",params![task.id,kind,payload.to_string(),tick * 86_400])?;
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
    db.import_usage(&task.id)?;
    let result = db.token_activity("personal", None, &[86_400_000, 172_800_000], None)?;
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

#[test]
fn daily_history_is_written_once_per_finish_and_survives_replays() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = Db::open(&path, dir.path())?;
    let topic = db.topics().topic("inspiration", "Daily")?;
    let task = db
        .tasks()
        .task(&topic.id, "Tokens", "run", "ask_for_approval")?
        .id;
    let day = |db: &Db| -> Result<Value> {
        Ok(db.token_activity("personal", None, &[0, 4_102_444_800_000], None)?["days"][0].clone())
    };
    for (turn, counts) in [
        ("one", vec![(40000, 40000)]),
        (
            "two",
            vec![(40000, 40000), (190000, 150000), (340000, 150000)],
        ),
    ] {
        db.tasks()
            .claim(&task, (turn == "two").then_some("next"), false)?;
        db.tasks().bind_native_session(&task, "t")?;
        db.tasks().start_turn(
            &task,
            "t",
            &json!({"id":turn}),
            &json!({"agent":"codex","provider_id":"native-codex","model":"gpt-5.4"}),
        )?;
        for (total, last) in counts {
            let sample =
                |n| json!({"inputTokens":n,"outputTokens":0,"cachedInputTokens":0,"totalTokens":n});
            db.tasks().event(
                &task,
                "agent.frame",
                json!({"method":"thread/tokenUsage/updated","params":{"threadId":"t","turnId":turn,
                "tokenUsage":{"total":sample(total),"last":sample(last)}}}),
            )?;
        }
        assert_eq!(
            day(&db)?["total_tokens"],
            if turn == "one" { 40000 } else { 340000 }
        );
        let frame = json!({"method":"turn/completed","params":{"threadId":"t","turn":{"id":turn,"status":"completed"}}});
        db.tasks()
            .finish_with_frame(&task, "completed", json!({}), Some(&frame))?;
        db.tasks()
            .finish_with_frame(&task, "completed", json!({}), Some(&frame))?;
    }
    let completed = db.snapshot()?;
    let summary = &completed["tasks"][0];
    assert_eq!(summary["usage"]["total_tokens"], 340000);
    // Adding a second task must recover the exact transitions for the first
    // task. Summing precomputed durations would overcount parallel work.
    db.tasks()
        .task(&topic.id, "Second", "test", "ask_for_approval")?;
    let parallel = db.snapshot()?;
    assert_eq!(parallel["tasks"][0]["timing"], summary["timing"]);
    assert_eq!(parallel["tasks"][0]["usage"], summary["usage"]);
    let saved = day(&db)?;
    assert_eq!(saved["turns"], 2);
    assert_eq!(saved["total_tokens"], 340000);
    assert_eq!(saved["cost_usd"], 0.85);
    assert_eq!(
        db.0.lock()
            .unwrap()
            .query_row("SELECT count(*) FROM token_usage_history", [], |r| r
                .get::<_, i64>(0))?,
        1
    );
    drop(db);
    let db = Db::open(&path, dir.path())?;
    assert_eq!(day(&db)?, saved);
    // Neither reporting endpoint should need the event log or price catalog.
    db.0.lock()
        .unwrap()
        .execute_batch("DROP TABLE events; DROP TABLE price_history")?;
    assert_eq!(day(&db)?, saved);
    assert_eq!(db.provider_usage()?["native-codex"]["cost_usd"], 0.85);
    Ok(())
}

#[test]
fn turn_writes_are_atomic_and_a_retry_only_settles_once() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Db::open(&dir.path().join("db"), dir.path())?;
    let topic = db.topics().topic("inspiration", "Atomic")?;
    let tasks = db.tasks();
    let id = tasks.task(&topic.id, "Turn", "run", "ask_for_approval")?.id;
    tasks.claim(&id, None, false)?;
    let start = || {
        tasks.start_turn(
            &id,
            "thread",
            &json!({"id":"turn"}),
            &json!({"agent":"claude","model":"custom","provider_id":"test"}),
        )
    };
    db.0.lock().unwrap().execute_batch(
        "CREATE TEMP TRIGGER stop_start BEFORE INSERT ON events WHEN NEW.kind='turn.started'
         BEGIN SELECT RAISE(ABORT,'test interrupted start'); END;",
    )?;
    assert!(start().is_err());
    assert!(tasks.get_task(&id)?.session.active_turn_id.is_none());
    db.0.lock()
        .unwrap()
        .execute_batch("DROP TRIGGER stop_start")?;
    start()?;
    let frame = json!({"method":"turn/completed","params":{"threadId":"thread","turn":{"id":"turn","status":"completed",
        "error":{"type":"result","usage":{"input_tokens":10,"output_tokens":5},"total_cost_usd":0.25}}}});
    let finish = || tasks.finish_with_frame(&id, "completed", json!({}), Some(&frame));
    let counts = || {
        db.0.lock().unwrap().query_row(
        "SELECT (SELECT count(*) FROM events WHERE kind='agent.frame'),coalesce(sum(turns),0),coalesce(sum(total),0)
         FROM token_usage_history",[],|r| Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?)))
    };
    db.0.lock().unwrap().execute_batch(
        "CREATE TEMP TRIGGER stop_close BEFORE UPDATE OF usage_state ON sessions
         BEGIN SELECT RAISE(ABORT,'test interrupted checkpoint'); END;",
    )?;
    assert!(finish().is_err());
    assert_eq!(counts()?, (0, 0, 0));
    let task = tasks.get_task(&id)?;
    assert_eq!(task.status, "running");
    assert_eq!(task.session.active_turn_id.as_deref(), Some("turn"));
    db.0.lock()
        .unwrap()
        .execute_batch("DROP TRIGGER stop_close")?;
    finish()?;
    finish()?;
    assert_eq!(counts()?, (1, 1, 15));
    assert_eq!(db.snapshot()?["tasks"][0]["usage"]["total_tokens"], 15);
    Ok(())
}

#[test]
fn retired_threads_are_folded_into_a_bounded_checkpoint() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = Db::open(&path, dir.path())?;
    let topic = db.topics().topic("inspiration", "Switch")?;
    let tasks = db.tasks();
    let id = tasks
        .task(&topic.id, "Switch", "run", "ask_for_approval")?
        .id;
    tasks.claim(&id, None, false)?;
    for thread in 0..100 {
        let key = format!("native-{thread}");
        tasks.start_turn(
            &id,
            &key,
            &json!({"id":"t"}),
            &json!({"agent":"codex","provider_id":"native-codex","model":"gpt-5.4"}),
        )?;
        tasks.event(
            &id,
            "agent.frame",
            json!({"method":"thread/tokenUsage/updated","params":{
            "threadId":key,"turnId":"t","tokenUsage":{"total":{"totalTokens":8}}}}),
        )?;
    }
    tasks.bind_native_session(&id, "native-99")?;
    tasks.finish(&id, "completed", json!({}))?;
    let saved: String = db.0.lock().unwrap().query_row(
        "SELECT usage_state FROM sessions WHERE task_id=?",
        [&id],
        |r| r.get(0),
    )?;
    assert!(saved.contains("native-99"));
    assert!(!saved.contains("native-98"));
    assert_eq!(db.snapshot()?["tasks"][0]["usage"]["total_tokens"], 800);
    drop(db);
    let db = Db::open(&path, dir.path())?;
    db.tasks().claim(&id, Some("continue"), false)?;
    db.tasks().start_turn(
        &id,
        "native-99",
        &json!({"id":"second"}),
        &json!({"agent":"codex","provider_id":"native-codex","model":"gpt-5.4"}),
    )?;
    db.tasks().event(
        &id,
        "agent.frame",
        json!({"method":"thread/tokenUsage/updated","params":{
        "threadId":"native-99","turnId":"second","tokenUsage":{"total":{"totalTokens":11}}}}),
    )?;
    db.tasks().finish(&id, "completed", json!({}))?;
    assert_eq!(db.snapshot()?["tasks"][0]["usage"]["total_tokens"], 803);
    assert_eq!(db.provider_usage()?["native-codex"]["total_tokens"], 803);
    Ok(())
}

#[test]
fn cache_evicts_cold_and_oversized_cards() {
    let mut cache = HotCards::default();
    for i in 0..10_000 {
        cache.keep(
            &i.to_string(),
            Card {
                events: 2,
                ..Default::default()
            },
        );
    }
    assert_eq!(cache.cards.len(), MAX_CARDS);
    assert_eq!(cache.events, MAX_CARDS * 2);
    assert!(!cache.cards.contains_key("0"));
    assert_eq!(cache.take("9999").unwrap().events, 2);
    cache.keep(
        "huge",
        Card {
            events: MAX_EVENTS + 1,
            ..Default::default()
        },
    );
    assert!(!cache.cards.contains_key("huge"));
    cache.keep(
        "full",
        Card {
            events: MAX_EVENTS,
            ..Default::default()
        },
    );
    assert_eq!(cache.cards.len(), 1);
    assert_eq!(cache.take("full").unwrap().events, MAX_EVENTS);
    assert_eq!(cache.events, 0);
}

#[test]
fn reports_do_not_block_on_a_turn_in_flight_or_expose_uncommitted_totals() -> Result<()> {
    use std::{
        sync::{mpsc, Arc},
        time::Duration,
    };
    let dir = tempfile::tempdir()?;
    let db = Arc::new(Db::open(&dir.path().join("db"), dir.path())?);
    let mut writer = db.0.lock().unwrap();
    let tx = writer.transaction()?;
    tx.execute(
        "INSERT INTO token_usage_history VALUES(0,'inspiration','codex','test','a','',1,7,3,0,10,7,0,NULL,0,0,0,0)",
        [],
    )?;
    let (send, receive) = mpsc::channel();
    let read = db.clone();
    let worker = std::thread::spawn(move || -> Result<()> {
        let activity = read.token_activity("personal", None, &[0, 1000], None)?;
        let usage = read.provider_usage()?;
        let _ = read.archive("personal", &Default::default())?;
        send.send((activity, usage))?;
        Ok(())
    });
    let result = receive.recv_timeout(Duration::from_secs(3));
    tx.commit()?;
    drop(writer);
    worker.join().unwrap()?;
    let (activity, usage) = result?;
    assert_eq!(activity["days"][0]["total_tokens"], 0);
    assert!(usage.is_empty());
    assert_eq!(
        db.monitor("personal", None, 0, 1000, None)?["total_tokens"],
        10
    );
    assert_eq!(db.provider_usage()?["a"]["total_tokens"], 10);
    Ok(())
}

#[test]
fn live_usage_is_replaced_by_the_result_or_retained_on_interrupt() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = Db::open(&path, dir.path())?;
    let topic = db.topics().topic("inspiration", "Meter")?;
    let tasks = db.tasks();
    let id = tasks.task(&topic.id, "Live", "run", "ask_for_approval")?.id;
    tasks.task(&topic.id, "Other", "run", "ask_for_approval")?;
    let start = |turn: &str, agent: &str| -> Result<()> {
        tasks.claim(&id, (turn != "first").then_some("again"), false)?;
        tasks.bind_native_session(&id, agent)?;
        tasks.start_turn(
            &id,
            agent,
            &json!({"id":turn}),
            &json!({"agent":agent,"provider_id":"api","model":"custom"}),
        )?;
        Ok(())
    };
    let check = |expected: u64, count: usize| -> Result<()> {
        let day = &db.token_activity(
            "personal",
            Some("inspiration"),
            &[0, 4_102_444_800_000],
            None,
        )?["days"][0];
        assert_eq!(day["total_tokens"], expected);
        assert_eq!(day["turns"], count);
        assert_eq!(
            db.monitor("personal", None, 0, 4_102_444_800_000, None)?["total_tokens"],
            expected
        );
        assert_eq!(
            db.snapshot()?["topics"][0]["usage"]["total_tokens"],
            expected
        );
        assert_eq!(db.provider_usage()?["api"]["total_tokens"], expected);
        Ok(())
    };
    start("first", "claude")?;
    let claude = |turn: &str, event: Value| {
        tasks.event(&id,"agent.frame",json!({"method":"claude/event","params":{"threadId":"claude","turnId":turn,"event":event}}))
    };
    let message = json!({"id":"m","usage":{"input_tokens":5,"cache_read_input_tokens":10,"cache_creation_input_tokens":3,"output_tokens":1}});
    claude(
        "first",
        json!({"type":"stream_event","event":{"type":"message_start","message":message}}),
    )?;
    check(19, 1)?;
    for _ in 0..2 {
        claude("first", json!({"type":"assistant","message":message}))?;
        claude(
            "first",
            json!({"type":"assistant","parent_tool_use_id":"tool","message":{"id":"child","usage":{"input_tokens":7,"output_tokens":2}}}),
        )?;
        claude(
            "first",
            json!({"type":"stream_event","event":{"type":"message_delta","usage":{"output_tokens":6}}}),
        )?;
    }
    check(33, 1)?;
    assert_eq!(db.provider_usage()?["api"]["cached_input_tokens"], 10);
    assert_eq!(
        db.monitor("personal", Some("other"), 0, 4_102_444_800_000, None)?["total_tokens"],
        0
    );
    assert_eq!(
        db.monitor("personal", None, 0, 1000, None)?["total_tokens"],
        0
    );
    assert_eq!(
        db.0.lock()
            .unwrap()
            .query_row("SELECT count(*) FROM token_usage_history", [], |r| r
                .get::<_, i64>(0))?,
        0
    );
    let result = json!({"method":"turn/completed","params":{"threadId":"claude","turn":{"id":"first","status":"completed","error":{"type":"result","usage":{"input_tokens":10,"output_tokens":3}}}}});
    tasks.finish_with_frame(&id, "completed", json!({}), Some(&result))?;
    check(13, 1)?;
    start("second", "claude")?;
    claude("second", json!({"type":"assistant","message":message}))?;
    check(32, 2)?;
    tasks.finish(&id, "interrupted", json!({}))?;
    check(32, 2)?;
    tasks.clear_context(&id)?;
    start("third", "agy")?;
    let acp = |update: Value| {
        tasks.event(&id,"agent.frame",json!({"method":"acp/event","params":{"threadId":"agy","turnId":"third","event":{"params":{"update":update}}}}))
    };
    acp(json!({"sessionUpdate":"usage_update","used":8192,"size":65536}))?;
    check(32, 2)?;
    for total in [20, 50, 50, 20] {
        acp(
            json!({"sessionUpdate":"usage_update","_meta":{"antigravity":{"turnUsage":{
                "inputTokens":total-15,"cachedReadTokens":10,"outputTokens":5,"totalTokens":total
            }}}}),
        )?;
    }
    check(82, 3)?;
    let failed = json!({"method":"turn/completed","params":{"threadId":"agy","turn":{"id":"third","status":"failed","error":{"stopReason":"cancelled","usage":{}}}}});
    tasks.finish_with_frame(&id, "failed", json!({}), Some(&failed))?;
    check(82, 3)?;
    drop(db);
    let db = Db::open(&path, dir.path())?;
    assert_eq!(db.snapshot()?["topics"][0]["usage"]["total_tokens"], 82);
    assert_eq!(db.provider_usage()?["api"]["total_tokens"], 82);
    Ok(())
}
