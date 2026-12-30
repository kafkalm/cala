use super::*;
fn launch(db: &mut Connection, id: &str, due: Option<i64>, data: &Path) -> Result<Option<Launch>> {
    let tx = db.transaction()?;
    let Some(item) = claim(&tx, id, due)? else {
        return Ok(None);
    };
    let run = prepare(&tx, &item, data)?;
    tx.commit()?;
    Ok(Some(run))
}
use clock::{interval_next, next};
use jiff::Timestamp;
fn ts(t: &str) -> i64 {
    t.parse::<Timestamp>().unwrap().as_millisecond()
}
#[test]
fn intervals_keep_their_phase_across_hours_and_missed_ticks() -> Result<()> {
    let anchor = ts("2026-03-06T14:56:00Z");
    assert_eq!(
        interval_next(7, anchor, anchor + 3500)?,
        ts("2026-03-06T15:03:00Z")
    );
    assert_eq!(
        interval_next(7, anchor, ts("2026-03-06T15:17:00Z"))?,
        ts("2026-03-06T15:24:00Z")
    );
    assert_eq!(
        interval_next(90, anchor, anchor)?,
        ts("2026-03-06T16:26:00Z")
    );
    assert!(interval_next(0, anchor, anchor).is_err());
    assert!(interval_next(-1, anchor, anchor).is_err());
    Ok(())
}
#[test]
fn calendar_rules_use_the_selected_zone() -> Result<()> {
    let stamp = ts("2026-03-06T09:56:03Z"); // Friday 17:56 in Shanghai.
    let due = |rule| occurrence(Some(&rule), "Asia/Shanghai", "", &[], stamp, stamp);
    for (pattern, expected) in [
        ("*/5 9-17 * * MON-FRI", "2026-03-09T01:00:00Z"),
        ("0 9,18 * * *", "2026-03-06T10:00:00Z"),
        ("0 0 1 * *", "2026-03-31T16:00:00Z"),
        ("0 0 L * *", "2026-03-30T16:00:00Z"),
        ("0 9 * * 0,6", "2026-03-07T01:00:00Z"),
        ("0 0 1 1 *", "2026-12-31T16:00:00Z"),
    ] {
        assert_eq!(due(Rule::Cron(pattern.into()))?, ts(expected), "{pattern}");
    }
    for bad in [
        "* * *",
        "0 * * * * *",
        "60 * * * *",
        "*/0 * * * *",
        "0 8 30 2 *",
    ] {
        assert!(due(Rule::Cron(bad.into())).is_err(), "{bad}");
    }
    assert_eq!(
        due(Rule::At("2026-03-07T09:30".into()))?,
        ts("2026-03-07T01:30:00Z")
    );
    assert!(due(Rule::At("2026-02-30T09:30".into())).is_err());
    Ok(())
}
#[test]
fn weekly_civil_time_and_clock_changes() -> Result<()> {
    let zone = "America/New_York";
    assert_eq!(
        next(zone, "09:30", &[1, 2, 3, 4, 5], ts("2026-03-06T14:30:00Z"))?,
        ts("2026-03-09T13:30:00Z")
    );
    assert_eq!(
        next(zone, "02:30", &[7], ts("2026-03-07T11:00:00Z"))?,
        ts("2026-03-08T07:30:00Z")
    );
    assert_eq!(
        next(zone, "01:30", &[7], ts("2026-11-01T05:30:00Z"))?,
        ts("2026-11-08T06:30:00Z")
    );
    for (time, days) in [
        ("24:00", vec![1]),
        ("07:3", vec![1]),
        ("08:10", vec![]),
        ("08:10", vec![0]),
    ] {
        assert!(next(zone, time, &days, now()).is_err());
    }
    Ok(())
}
#[test]
fn session_clock_skips_conflicts_and_purges_with_its_turns() -> Result<()> {
    let db = crate::sqlite::Db::open(
        std::path::Path::new(":memory:"),
        std::path::Path::new("/tmp"),
    )?;
    let topic = db.topics().topic("inspiration", "Launch")?;
    let task = db
        .tasks()
        .task(&topic.id, "release", "hello", "ask_for_approval")?;
    db.tasks().claim(&task.id, None, false)?;
    db.tasks().bind_native_session(&task.id, "original")?;
    db.tasks().finish(&task.id, "completed", json!({}))?;
    let stamp = now();
    {
        let mut conn = db.0.lock().unwrap();
        for id in ["a", "b"] {
            conn.execute("INSERT INTO schedules(id,name,prompt,zone,time,days,settings,enabled,next_at,updated_at,task)
                    VALUES(?,'brief','report','UTC','10:00','[1]',json_object('project','inspiration'),1,1,1,?)",params![id, task.id])?;
        }
        conn.execute(
            "UPDATE schedules SET rule=json_object('every',5),next_at=? WHERE id='a'",
            [stamp - 601_000],
        )?;
        conn.execute(
            "UPDATE schedules SET rule=json_object('at','2026-02-10T10:00') WHERE id='b'",
            [],
        )?;
        let page = page(
            &conn,
            serde_json::from_value(json!({"task":task.session.id}))?,
        )?;
        assert_eq!(page["items"].as_array().unwrap().len(), 2);
        conn.execute("INSERT INTO schedules(id,name,prompt,zone,time,days,settings,enabled,next_at,updated_at,target_task)
            VALUES('external','check','ok','UTC','10:00','[1]',json_object('project','inspiration'),1,1,1,?)", [&task.id])?;
        for (id, include, count) in [
            (&task.session.id, false, 2),
            (&task.session.id, true, 3),
            (&task.id, true, 3),
        ] {
            let rows = super::page(
                &conn,
                serde_json::from_value(json!({"task":id,"include_targets":include}))?,
            )?;
            assert_eq!(rows["items"].as_array().unwrap().len(), count);
        }
        assert_eq!(lookup(&conn, "external")?["executionTopic"], topic.id);
        conn.execute("DELETE FROM schedules WHERE id='external'", [])?;
        conn.execute(
            "UPDATE tasks SET reply_review=json_object('kind','reply') WHERE id=?",
            [&task.id],
        )?;
        assert!(launch(&mut conn, "a", Some(stamp), Path::new("/tmp"))?.is_none());
        assert_eq!(lookup(&conn, "a")?["blockedReason"], "attention");
        assert_eq!(lookup(&conn, "a")?["next"], stamp - 601_000);
        conn.execute("UPDATE tasks SET reply_review=NULL WHERE id=?", [&task.id])?;
        let Some(Launch { work, .. }) = launch(&mut conn, "b", Some(stamp), Path::new("/tmp"))?
        else {
            panic!()
        };
        assert_eq!(lookup(&conn, "b")?["enabled"], false);
        assert_eq!(work.1, "report");
        assert_eq!(work.3.as_deref(), Some("original"));
        assert_eq!(turn_schedule(&conn, &task.id)?.as_deref(), Some("b"));
        assert_eq!(lookup(&conn, "b")?["busy"], true);
        let other = lookup(&conn, "a")?;
        assert_eq!(other["busy"], false);
        assert_eq!(other["blockedReason"], "session");
        assert_eq!(other["deferred"], true);
        assert!(launch(&mut conn, "a", Some(stamp), Path::new("/tmp"))?.is_none());
        assert_eq!(due(&conn, stamp)?, vec!["a"]);
    }
    db.tasks().finish(&task.id, "completed", json!({}))?;
    db.tasks()
        .claim(&task.id, Some("ordinary conversation"), false)?;
    {
        let mut conn = db.0.lock().unwrap();
        assert_eq!(turn_schedule(&conn, &task.id)?, None);
        for (state, reason) in [
            ("running", "session"),
            ("waiting_for_approval", "approval"),
            ("needs_input", "input"),
            ("running", "session"),
        ] {
            conn.execute(
                "UPDATE tasks SET status=? WHERE id=?",
                params![state, task.id],
            )?;
            let item = lookup(&conn, "a")?;
            assert_eq!(item["busy"], false);
            assert_eq!(item["blockedReason"], reason);
            assert!(launch(&mut conn, "a", None, Path::new("/tmp")).is_err());
            assert!(launch(&mut conn, "a", Some(stamp), Path::new("/tmp"))?.is_none());
            assert_eq!(lookup(&conn, "a")?["next"], stamp - 601_000);
        }
    }
    db.tasks().finish(&task.id, "completed", json!({}))?;
    {
        let mut conn = db.0.lock().unwrap();
        assert!(launch(&mut conn, "a", Some(stamp), Path::new("/tmp"))?.is_some());
        assert_eq!(lookup(&conn, "a")?["next"], stamp + 299_000);
        assert!(launch(&mut conn, "a", Some(stamp), Path::new("/tmp"))?.is_none());
        assert_eq!(
            history::list(&conn, Some("a"), Default::default())?["items"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(lookup(&conn, "a")?["busy"], true);
    }
    db.tasks().finish(&task.id, "completed", json!({}))?;
    db.tasks().delete_session(&task.id)?;
    {
        let conn = db.0.lock().unwrap();
        assert!(due(&conn, i64::MAX)?.is_empty());
        assert!(lookup(&conn, "b").is_err());
    }
    db.tasks().purge_trash(Some(&task.id))?;
    assert!(db.tasks().purge_expired_session()?);
    let conn = db.0.lock().unwrap();
    assert_eq!(
        conn.query_row("SELECT count(*) FROM schedules", [], |r| r.get::<_, i64>(0))?,
        0
    );
    assert!(
        history::list(&conn, Some("b"), Default::default())?["items"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    Ok(())
}

use crate::sqlite::Db;
fn save(db: &Db, input: Value) -> Result<Value> {
    let mut conn = db.0.lock().unwrap();
    let tx = conn.transaction()?;
    let row = upsert(&tx, &input, None)?;
    tx.commit()?;
    Ok(row)
}
fn plan(db: &Db, mut input: Value) -> Result<String> {
    input["name"] = "daily".into();
    input["prompt"] = "report".into();
    input["rule"] = json!({"every":10});
    Ok(save(db, input)?["id"].as_str().unwrap().to_owned())
}

#[test]
fn owner_and_execution_matrix_survives_restart() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let data = tmp.path();
    for owner in ["project", "topic"] {
        for execution in ["new_session", "continue_session"] {
            let file = data.join(format!("{owner}-{execution}.db"));
            let db = Db::open(&file, data)?;
            let mut fields = json!({"owner":owner,"project":"inspiration","execution":execution});
            if owner == "topic" {
                fields["topic"] = db.topics().topic("inspiration", "existing")?.id.into();
            }
            let id = plan(&db, fields.clone())?;
            let before = lookup(&db.0.lock().unwrap(), &id)?;
            assert!(before["target_task"].is_null() && before["target_topic"].is_null());
            let first = launch(&mut db.0.lock().unwrap(), &id, None, data)?.unwrap();
            let task = db.tasks().get_task(&first.task)?;
            if owner == "topic" {
                assert_eq!(fields["topic"], task.topic_id);
            }
            let board = db.space_snapshot(Some("personal"))?;
            let topic = board["topics"]
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["id"] == task.topic_id)
                .unwrap();
            let session = board["tasks"]
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["id"] == first.task)
                .unwrap();
            assert_eq!(topic["schedule_count"], i64::from(owner == "topic"));
            assert_eq!(
                session["external_schedule_count"].as_i64().unwrap_or(0),
                i64::from(execution == "continue_session")
            );
            assert!(session["schedule_count"].is_null());
            db.tasks().bind_native_session(&first.task, "original")?;
            db.tasks()
                .finish(&first.task, "completed", json!({"summary":"one"}))?;
            fields["id"] = id.clone().into();
            fields["name"] = "renamed".into();
            let after = save(&db, fields)?;
            assert_eq!(before["next"], after["next"]);
            drop(db);

            let db = Db::open(&file, data)?;
            let stamp = after["next"].as_i64().unwrap() + 610_000;
            let second = launch(&mut db.0.lock().unwrap(), &id, Some(stamp), data)?.unwrap();
            assert_eq!(db.tasks().get_task(&second.task)?.topic_id, task.topic_id);
            assert_eq!(second.task == first.task, execution == "continue_session");
            assert_eq!(second.work.3.is_some(), execution == "continue_session");
            {
                let mut c = db.0.lock().unwrap();
                assert!(launch(&mut c, &id, Some(stamp), data)?.is_none());
                assert!(launch(&mut c, &id, None, data).is_err());
                let detail = history::detail(&c, &format!("turn-{}", second.start))?;
                assert_eq!(detail["merged"], 2);
                assert_eq!(detail["trigger"], "automatic");
                assert_eq!(detail["state"], "running");
                assert_eq!(detail["planned_at"], after["next"]);
            }
            db.tasks()
                .finish(&second.task, "completed", json!({"summary":"two"}))?;
            let third = launch(&mut db.0.lock().unwrap(), &id, None, data)?.unwrap();
            assert_eq!(db.tasks().get_task(&third.task)?.topic_id, task.topic_id);
            assert_eq!(third.task == second.task, execution == "continue_session");
            db.tasks()
                .finish(&third.task, "completed", json!({"summary":"three"}))?;
            let c = db.0.lock().unwrap();
            let list = history::list(&c, Some(&id), Default::default())?;
            assert_eq!(list["items"].as_array().unwrap().len(), 3);
            assert_eq!(list["items"][2]["name"], "daily");
            assert_eq!(list["items"][2]["summary"], "one");
            assert_eq!(list["items"][0]["summary"], "three");
            assert_eq!(list["items"][0]["name"], "renamed");
            assert_eq!(
                c.query_row("SELECT count(*) FROM topics", [], |r| r.get::<_, i64>(0))?,
                1
            );
        }
    }
    Ok(())
}

#[test]
fn owner_limits_targets_and_unavailable_targets_are_never_reallocated() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let data = tmp.path();
    let db = Db::open(Path::new(":memory:"), data)?;
    let topic = db.topics().topic("inspiration", "first")?;
    let other = db.topics().topic("inspiration", "second")?;
    let task = db.tasks().task(&topic.id, "t", "p", "ask_for_approval")?;
    let foreign = db.projects().project("other", data)?;
    let elsewhere = db.topics().topic(&foreign.id, "outside")?;
    for invalid in [
        json!({"owner":"legacy_bot"}),
        json!({"project":"inspiration","execution":"new_topic"}),
        json!({"task":task.id,"execution":"new_session"}),
        json!({"topic":other.id,"execution":"continue_session","target_task":task.id}),
        json!({"project":"inspiration","execution":"new_session","target_topic":elsewhere.id}),
        json!({"project":foreign.id,"execution":"continue_session","target_task":task.id}),
        json!({"topic":other.id,"execution":"new_session","target_topic":topic.id}),
    ] {
        assert!(plan(&db, invalid.clone()).is_err(), "{invalid}");
    }
    let own = plan(&db, json!({"task":task.session.id}))?;
    assert_eq!(lookup(&db.0.lock().unwrap(), &own)?["task"], task.id);
    let topic_plan = plan(&db, json!({"topic":topic.id,"execution":"new_session"}))?;
    let id = plan(
        &db,
        json!({"project":"inspiration","target_topic":topic.id,"execution":"new_session"}),
    )?;
    db.topics().set_archived(&topic.id, true)?;
    {
        let mut c = db.0.lock().unwrap();
        assert_eq!(lookup(&c, &topic_plan)?["archived"], true);
        assert_eq!(lookup(&c, &id)?["archived"], false);
        assert_eq!(lookup(&c, &id)?["blockedReason"], "target");
        assert!(launch(&mut c, &id, None, data).is_err());
        assert!(launch(&mut c, &id, Some(i64::MAX), data)?.is_none());
    }
    assert!(save(&db, json!({"id":id,"execution":"new_topic"})).is_err());
    save(
        &db,
        json!({"id":id,"target_topic":other.id,"enabled":false}),
    )?;
    let run = launch(&mut db.0.lock().unwrap(), &id, None, data)?.unwrap();
    assert_eq!(db.tasks().get_task(&run.task)?.topic_id, other.id);
    db.tasks().finish(&run.task, "completed", json!({}))?;
    let changed = save(
        &db,
        json!({"id":id,"execution":"continue_session","target_task":run.task}),
    )?;
    assert_eq!(changed["enabled"], false);
    assert!(changed["target_topic"].is_null());
    db.tasks().delete_session(&run.task)?;
    let blocked = save(&db, json!({"id":id,"name":"keep"}))?;
    assert_eq!(blocked["blockedReason"], "target");
    assert_eq!(blocked["target_task"], run.task);
    assert!(launch(&mut db.0.lock().unwrap(), &id, None, data).is_err());
    Ok(())
}

#[test]
fn history_pins_turns_and_pages_across_edits_and_deletion() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let data = tmp.path();
    let db = Db::open(Path::new(":memory:"), data)?;
    let id = plan(
        &db,
        json!({"project":"inspiration","execution":"new_session","enabled":false}),
    )?;
    let first = launch(&mut db.0.lock().unwrap(), &id, None, data)?.unwrap();
    let request = db
        .tasks()
        .add_request(&first.task, &json!(1), "requestApproval", &json!({}))?;
    let waiting = history::detail(&db.0.lock().unwrap(), &format!("turn-{}", first.start))?;
    assert_eq!(waiting["state"], "waiting");
    assert_eq!(waiting["requests"][0]["id"], request);
    assert_eq!(waiting["agent_config"]["agent"], "codex");
    assert!(launch(&mut db.0.lock().unwrap(), &id, None, data).is_err());
    db.tasks().expire_request(&first.task, &request)?;
    db.tasks()
        .finish(&first.task, "failed", json!({"error":"broken"}))?;
    save(
        &db,
        json!({"id":id,"execution":"continue_session","prompt":"check"}),
    )?;
    let second = launch(&mut db.0.lock().unwrap(), &id, None, data)?.unwrap();
    db.tasks().bind_native_session(&second.task, "native")?;
    db.tasks()
        .finish(&second.task, "completed", json!({"summary":"done"}))?;
    let filter = history::Filter {
        project: Some("inspiration".into()),
        limit: Some(1),
        ..Default::default()
    };
    let list = history::list(&db.0.lock().unwrap(), None, filter)?;
    assert_eq!(list["items"][0]["summary"], "done");
    let third = launch(&mut db.0.lock().unwrap(), &id, None, data)?.unwrap();
    db.tasks()
        .finish(&third.task, "completed", json!({"summary":"later"}))?;
    let c = db.0.lock().unwrap();
    c.execute("DELETE FROM schedules WHERE id=?", [&id])?;
    let detail = history::detail(&c, &format!("turn-{}", second.start))?;
    assert_eq!(detail["summary"], "done");
    assert_eq!(detail["prompt"], "check");
    assert_eq!(detail["execution"], "continue_session");
    assert!(detail["duration_ms"].is_number());
    let before = list["next"].as_i64();
    let next = history::list(
        &c,
        Some(&id),
        history::Filter {
            before,
            ..Default::default()
        },
    )?;
    assert_eq!(next["items"].as_array().unwrap().len(), 1);
    assert_eq!(next["items"][0]["start"], first.start);
    let at = next["items"][0]["at"].as_i64().unwrap();
    let items = history::list(
        &c,
        None,
        history::Filter {
            project: Some("inspiration".into()),
            state: Some("error".into()),
            from: Some(at),
            to: Some(at + 1),
            ..Default::default()
        },
    )?;
    assert_eq!(items["items"], next["items"]);
    assert_eq!(items["items"][0]["error"], "broken");
    assert_eq!(items["items"][0]["execution"], "new_session");
    Ok(())
}

#[test]
fn upgrade_keeps_bot_jobs_session_owners_and_existing_history() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let data = tmp.path();
    let file = data.join("v24.db");
    let db = Db::open(&file, data)?;
    let topic = db.topics().topic("inspiration", "test")?;
    let task = db
        .tasks()
        .task(&topic.id, "report", "report", "ask_for_approval")?;
    db.tasks().claim(&task.id, None, false)?;
    db.tasks()
        .finish(&task.id, "completed", json!({"summary":"before migration"}))?;
    {
        let c = db.0.lock().unwrap();
        c.execute_batch("DROP VIEW legacy_schedule_activity;
            DROP INDEX schedules_by_project; DROP INDEX schedules_by_topic; DROP INDEX schedules_by_target; DROP INDEX runs_by_project;
            ALTER TABLE schedules DROP COLUMN owner_topic;
            ALTER TABLE schedules DROP COLUMN execution;
            ALTER TABLE schedules DROP COLUMN target_topic;
            ALTER TABLE schedules DROP COLUMN target_task;
            ALTER TABLE schedules RENAME TO bot_schedules;
            ALTER TABLE schedule_runs DROP COLUMN project;
            ALTER TABLE schedule_runs DROP COLUMN planned_at;
            ALTER TABLE schedule_runs DROP COLUMN trigger_kind;
            ALTER TABLE schedule_runs DROP COLUMN execution;
            ALTER TABLE schedule_runs DROP COLUMN agent;
            ALTER TABLE schedule_runs DROP COLUMN model;
            ALTER TABLE schedule_runs DROP COLUMN merged;
            ALTER TABLE schedule_runs RENAME TO schedule_turns;
            PRAGMA user_version=24;")?;
        c.execute("INSERT INTO bot_schedules VALUES
            ('a','first','report','UTC','10:00','[1]',json_object('project','inspiration'),0,123,1,?,NULL),
            ('b','second','report','UTC','10:00','[1]',json_object('project','inspiration'),1,456,1,NULL,NULL)",[&task.id])?;
        c.execute(
            "INSERT INTO mesh_schedules VALUES('b','device','subject')",
            [],
        )?;
        c.execute("INSERT INTO schedule_turns SELECT id,'a',100 FROM events WHERE task_id=? AND kind='started'",[task.id])?;
    }
    drop(db);
    let db = Db::open(&file, data)?;
    let c = db.0.lock().unwrap();
    let a = lookup(&c, "a")?;
    assert_eq!(a["owner"], "session");
    assert_eq!(a["execution"], "continue_session");
    assert_eq!(a["enabled"], false);
    assert_eq!(a["next"], 123);
    assert_eq!(lookup(&c, "b")?["execution"], "legacy_bot");
    assert_eq!(lookup(&c, "b")?["next"], 456);
    let runs = history::list(
        &c,
        None,
        history::Filter {
            project: Some("inspiration".into()),
            ..Default::default()
        },
    )?;
    assert_eq!(runs["items"][0]["summary"], "before migration");
    assert!(runs["items"][0]["trigger"].is_null());
    c.execute("DELETE FROM schedules WHERE id='b'", [])?;
    assert_eq!(
        c.query_row("SELECT count(*) FROM mesh_schedules", [], |r| r
            .get::<_, i64>(0))?,
        0
    );
    Ok(())
}

#[test]
fn manual_retry_after_first_launch_failure_keeps_the_bound_session() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let data = tmp.path();
    let db = Db::open(Path::new(":memory:"), data)?;
    let id = plan(
        &db,
        json!({"project":"inspiration","execution":"continue_session"}),
    )?;
    let first = launch(&mut db.0.lock().unwrap(), &id, None, data)?.unwrap();
    db.tasks()
        .finish(&first.task, "failed", json!({"error":"Agent unavailable"}))?;
    let failed_id = format!("turn-{}", first.start);
    assert_eq!(
        history::detail(&db.0.lock().unwrap(), &failed_id)?["canRun"],
        true
    );
    save(&db, json!({"id":id,"prompt":"retry"}))?;
    let second = launch(&mut db.0.lock().unwrap(), &id, None, data)?.unwrap();
    assert_eq!(first.task, second.task);
    assert_eq!(second.work.1, "retry");
    db.tasks().bind_native_session(&second.task, "native")?;
    db.tasks()
        .finish(&second.task, "completed", json!({"summary":"recovered"}))?;
    db.tasks().claim(&second.task, Some("unrelated"), false)?;
    db.tasks()
        .finish(&second.task, "failed", json!({"error":"other"}))?;
    let mut c = db.0.lock().unwrap();
    assert!(launch(&mut c, &id, None, data).is_err());
    assert_eq!(history::detail(&c, &failed_id)?["canRun"], false);
    assert_eq!(
        history::detail(&c, &format!("turn-{}", first.start))?["error"],
        "Agent unavailable"
    );
    assert_eq!(
        history::detail(&c, &format!("turn-{}", second.start))?["summary"],
        "recovered"
    );
    Ok(())
}
