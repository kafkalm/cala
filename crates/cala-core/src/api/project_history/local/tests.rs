use super::*;

#[test]
fn pi_reads_only_the_active_branch_and_checks_the_directory() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let base = tmp.path().join("sessions/--dev-ui--");
    fs::create_dir_all(&base)?;
    let records = [
        json!({"type":"session","id":"s1","cwd":"/dev/ui"}),
        json!({"id":"q","message":{"role":"user","content":"原始问题"}}),
        json!({"id":"old","parentId":"q","message":{"role":"assistant","content":"abandoned","stopReason":"stop"}}),
        json!({"id":"tool","parentId":"q","message":{"role":"toolResult","content":"internal"}}),
        json!({"id":"a","parentId":"tool","message":{"role":"assistant","content":[{"type":"thinking","text":"internal"},{"type":"text","text":"回复"}],"stopReason":"stop"}}),
        json!({"id":"b","parentId":"a","message":{"role":"assistant","content":"unfinished","stopReason":"aborted"}}),
    ];
    let log = records
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(base.join("time_s1.jsonl"), log)?;
    let get = |cwd: &str| transcripts::list(AgentKind::Pi, tmp.path(), &[cwd.into()], Some("s1"));
    assert!(get("/dev-ui")?.is_empty()); // Same encoded path, different project.
    let row = get("/dev/ui")?.pop().unwrap();
    assert_eq!(row.title, "原始问题");
    let mut chat = Chat::new(&row);
    transcripts::messages(AgentKind::Pi, &row, &mut chat)?;
    assert_eq!(chat.rows.len(), 3);
    assert_eq!(chat.rows[1]["text"], "回复");
    assert!(chat.rows[1]["turn"].is_string());
    assert!(chat.rows[2]["turn"].is_null());
    Ok(())
}

#[test]
fn selected_answer_is_bound_to_its_prefix_and_survives_trimming() -> Result<()> {
    let make = |first: &str| {
        let mut chat = Chat::new(&Entry {
            id: "s1".into(),
            title: "".into(),
            at: 0,
            path: "/dev/ui".into(),
            store: "".into(),
            active: false,
        });
        chat.push("user", first, false);
        for _ in 0..5 {
            chat.push("user", &"字".repeat(25_000), false);
        }
        chat.push("assistant", "selected", true);
        chat
    };
    let mut chat = make("original");
    let key = chat.rows.last().unwrap()["turn"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(make("edited").through(&key).is_err());
    chat.push("user", "after", false);
    let result = chat.through(&key)?;
    assert_eq!(result[0]["text"], "original");
    assert!(result.iter().any(|m| m["text"] == "selected"));
    assert!(!result
        .iter()
        .any(|m| m["text"] == "after" || m.get("turn").is_some()));
    assert!(
        result
            .iter()
            .map(|m| m["text"].as_str().unwrap().chars().count())
            .sum::<usize>()
            <= 48_000
    );
    Ok(())
}

#[test]
fn deepseek_segment_store_reads_compressed_answers_and_skips_failed_turns() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let base = tmp.path().join("sessions/.segments");
    fs::create_dir_all(&base)?;
    let db = Connection::open(base.join("sessions.sqlite"))?;
    db.execute_batch("CREATE TABLE session_summary(session_id,cwd,origin,last_event_time,created_at);
        INSERT INTO session_summary VALUES ('one','/project',NULL,4,1),('two','/project','subagent',4,1);
        CREATE TABLE session_events(session_id,seq,type,codec,data);
        INSERT INTO session_events VALUES
        ('one',1,'user/message',0,'{\"content\":\"question\",\"source\":{\"kind\":\"user\"}}'),
        ('two',1,'user/message',0,'{\"content\":\"other\",\"source\":{\"kind\":\"user\"}}'),
        ('one',3,'turn/end',0,'{\"reason\":{\"kind\":\"completed\"}}'),
        ('one',4,'assistant/message',0,'{\"message\":{\"content\":\"partial\"}}'),
        ('one',5,'turn/end',0,'{\"reason\":{\"kind\":\"cancelled\"}}');")?;
    let bytes = zstd::encode_all(&br#"{"message":{"content":"answer"}}"#[..], 1)?;
    db.execute(
        "INSERT INTO session_events VALUES ('one',2,'assistant/message',1,?)",
        [bytes],
    )?;
    let rows = transcripts::list(AgentKind::Dsh, tmp.path(), &["/project".into()], None)?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].title, "question");
    let mut chat = Chat::new(&rows[0]);
    transcripts::messages(AgentKind::Dsh, &rows[0], &mut chat)?;
    assert_eq!(chat.rows.len(), 2);
    assert_eq!(chat.rows[1]["text"], "answer");
    assert!(chat.rows[1]["turn"].is_string());
    Ok(())
}
