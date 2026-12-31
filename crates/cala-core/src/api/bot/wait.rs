//! A follow-up can use a newly committed object while the creator is still
//! working. Only IDs from successful Core receipts can satisfy a dependency.
use super::*;
use axum::extract::{Extension, Path};
use serde::Deserialize;
use tokio::time::{Duration, Instant};

// Independent schedule history selects one root per run. The root may have finished
// its short reply while its delegated work is still pending.
pub(super) const STATE: &str = "(SELECT part.state FROM bot_flows part
 JOIN bot_items first ON first.id=part.id
 WHERE part.id=f.id OR (part.parent=f.id AND coalesce(json_extract(first.data,'$.anchor'),f.id)=i.id)
 ORDER BY CASE part.state WHEN 'waiting' THEN 0 WHEN 'running' THEN 1 WHEN 'stopping' THEN 2
 WHEN 'error' THEN 3 WHEN 'interrupted' THEN 4 WHEN 'stopped' THEN 5 ELSE 6 END LIMIT 1)";

#[derive(Deserialize)]
pub(super) struct Wait {
    until: Option<String>,
    anchor: Option<String>,
}

// Resolve only once, before waiting for updates. A later turn on the
// same flow must never replace the request a caller is already waiting for.
fn resolve(
    db: &Connection,
    source: Option<&BotTurn>,
    flow: &str,
    anchor: Option<&str>,
) -> Result<String> {
    let (input, original, caller): (String, Option<String>, Option<String>) = db.query_row(
        "SELECT i.id,CASE WHEN i.id!=cur.input THEN original.signature END,me.settings
         FROM bot_flows f JOIN bot_current cur ON cur.flow=f.id
         JOIN bot_items i ON i.id=CASE WHEN ?3 IS NULL THEN cur.input
           WHEN ?3=(SELECT json_extract(data,'$.anchor') FROM bot_items WHERE id=f.id) THEN f.id ELSE ?3 END
         JOIN bot_items original ON original.id=coalesce(json_extract(i.data,'$.anchor'),i.id)
         LEFT JOIN bot_flows me ON me.id=?2 LEFT JOIN bot_current m ON m.flow=me.id
         WHERE f.id=?1 AND i.flow=f.id AND i.kind IN ('user','assignment')
         AND json_extract(i.signature,'$.appendTo') IS NULL
         AND (?2 IS NULL OR (me.parent IS NOT f.id AND me.id!=f.id AND m.seq>i.seq
           AND m.space IS cur.space AND m.address=cur.address
           AND json_extract(me.settings,'$.host') IS json_extract(f.settings,'$.host')))",
        params![flow, source.map(|s| &s.flow), anchor],
        |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)),
    ).optional()?.context("Choose an earlier job in this space and channel")?;
    // A reused flow describes today's channel. An older request may have
    // come from a local follow-up, even on a Feishu home or delegated worker.
    if let (Some(signature), Some(settings)) = (original, caller) {
        let input: Value = serde_json::from_str(&signature)?;
        let caller: Value = serde_json::from_str(&settings)?;
        ensure!(
            Channel::of(&input).key() == Channel::of(&caller).key()
                && input["space"] == caller["space"]
                && input["host"] == caller["host"],
            "Choose an earlier job in this space and channel"
        );
    }
    Ok(input)
}

fn read(db: &Connection, id: &str, input: &str, until: &str) -> Result<Value> {
    ensure!(
        matches!(until, "done" | "project" | "topic" | "task" | "file"),
        "Expected done, project, topic, task or file"
    );
    let mut outcome = requests::outcome(db, input, None)?;
    let state = outcome["state"].as_str().context("Missing request state")?;
    let mut stmt = db.prepare(&format!(
        "WITH RECURSIVE attempts(id) AS (
           SELECT ?2 UNION ALL
           SELECT json_extract(b.data,'$.retryParent') FROM attempts a JOIN bot_items b ON b.id=a.id
           WHERE json_extract(b.data,'$.retryParent') IS NOT NULL
         )
      SELECT o.path,p.result FROM bot_operations o
      JOIN peer_operations p ON p.id=o.id JOIN bot_flows part ON part.id=o.flow
      JOIN attempts a JOIN bot_items i ON i.id=a.id
      WHERE (part.id=?1 OR part.parent=?1)
      AND (o.anchor=coalesce(json_extract(i.data,'$.anchor'),i.id)
        OR (o.anchor IS NULL AND EXISTS(SELECT 1 FROM bot_current cur WHERE cur.flow=o.flow
          AND cur.anchor=coalesce(json_extract(i.data,'$.anchor'),i.id))
          AND o.rowid>coalesce(json_extract(part.settings,'$.since'),0)))
      AND o.method='POST' AND p.status BETWEEN 200 AND 299
      AND (o.path IN ('/v1/projects','/v1/topics','/v1/bot/files') OR o.path LIKE '/v1/workspace/v2/hosts/%/topics' OR {})
      ORDER BY o.rowid", jobs::TASK_WRITES))?;
    let mut rows = stmt.query(params![id, input])?;
    let mut objects = Vec::new();
    let mut ready = until == "done" && state == "idle";
    while let Some(row) = rows.next()? {
        let path = row.get_ref(0)?.as_str()?;
        let host = jobs::remote_host(path);
        let v: Value = serde_json::from_slice(row.get_ref(1)?.as_blob()?)?;
        let mut add = |kind: &str, value: &Value| {
            if let Some(id) = value["id"].as_str() {
                let mut item = json!({"kind":kind,"id":id,"name":value.get("name").or_else(||value.get("title"))});
                if let Some(host) = host {
                    item["host"] = host.into();
                }
                objects.push(item);
                ready |= until == kind;
            }
        };
        match path.rsplit('/').next() {
            Some("projects") => add("project", &v),
            Some("topics") => add("topic", &v),
            Some("tasks" | "run") => add("task", &v),
            Some("files") => add("file", &v),
            Some("start") => {
                add("topic", &v["topic"]);
                add("task", &v["task"]);
            }
            _ => {}
        }
    }
    let mut result = json!({"flow":id,"input":input,"state":state,"ready":ready,
        "pending":!ready && matches!(state,"running"|"queued"|"next"|"stopping"),"objects":objects});
    if until == "done" && ready {
        result["reply"] = outcome["reply"].take();
    }
    Ok(result)
}

pub(super) async fn wait(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Query(filter): Query<Wait>,
    source: Option<Extension<BotTurn>>,
    session: Option<Extension<crate::agent_cli::Identity>>,
) -> ApiResult {
    let mut anchor = filter.anchor.as_deref();
    if let Some(Extension(session)) = session {
        let own = app.db.0.lock().unwrap().query_row(
            "SELECT EXISTS(SELECT 1 FROM bot_items WHERE id=? AND kind='assignment' AND task=?)",
            params![id, session.task], |r| r.get::<_, bool>(0),
        ).map_err(anyhow::Error::from)?;
        if !own || anchor.is_some_and(|target| target != id) {
            return Err(super::super::ApiError(
                axum::http::StatusCode::FORBIDDEN,
                "Choose a Bot job from this task".into(),
            ));
        }
        // A task asking the Bot owns its assignment, not later user turns.
        anchor = Some(&id);
    }
    let until = filter.until.as_deref().unwrap_or("done");
    let input = resolve(
        &app.db.0.lock().unwrap(),
        source.as_ref().map(|s| &s.0),
        &id,
        anchor,
    )?;
    let mut signal = app.bot_revision.subscribe();
    let mut shutdown = app.shutdown.subscribe();
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        signal.borrow_and_update();
        let result = read(&app.db.0.lock().unwrap(), &id, &input, until)?;
        if result["pending"] != true {
            return Ok(Json(result));
        }
        tokio::select! {
            _=signal.changed()=>{},
            _=shutdown.changed()=>return Ok(Json(result)),
            _=tokio::time::sleep_until(deadline)=>return Ok(Json(result)),
        }
    }
}

#[cfg(test)]
#[test]
fn late_delegation_belongs_to_the_request_that_spawned_it() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = crate::sqlite::Db::open(std::path::Path::new(":memory:"), dir.path())?;
    let db = db.0.lock().unwrap();
    db.execute_batch(r#"
        INSERT INTO bot_flows(id,settings,state) VALUES('home','{}','running');
        INSERT INTO bot_items(id,flow,kind,text) VALUES('home','home','user','weekly report');
        INSERT INTO bot_items(id,flow,kind,text,signature,data)
          VALUES('weather','home','user','weather','{}','{"separate":1,"dispatch":"queued"}');
        INSERT INTO bot_flows(id,settings,state,parent) VALUES('worker','{}','running','home');
        INSERT INTO bot_items(id,flow,kind,text,data) VALUES('worker','worker','assignment','report','{"anchor":"home"}');
        INSERT INTO bot_items(flow,kind,text) VALUES('home','show','delegated');
        INSERT INTO bot_operations(id,flow,method,path,anchor) VALUES('op','worker','POST','/v1/projects','home');
        INSERT INTO peer_operations(id,fingerprint,status,creates_task,result) VALUES('op',x'',200,0,cast('{"id":"project"}' AS BLOB));
    "#)?;
    let first = resolve(&db, None, "home", None)?;
    assert!(next_request(&db, "home", "idle")?);
    let second = resolve(&db, None, "home", None)?;
    assert_eq!(second, "weather");
    let jobs = jobs::rows(&db, None, None)?;
    assert!(jobs.iter().find(|j| j["id"] == "home").unwrap()["result"].is_null());
    db.execute_batch(
        "INSERT INTO bot_items(flow,kind,text) VALUES('home','show','sunny');
        UPDATE bot_flows SET state='idle' WHERE id='home';",
    )?;
    let result = read(&db, "home", &second, "done")?;
    assert_eq!(result["ready"], true);
    assert_eq!(result["reply"], "sunny");
    assert_eq!(result["objects"], json!([]));
    assert_eq!(read(&db, "home", &first, "done")?["pending"], true);
    assert_eq!(read(&db, "home", &first, "project")?["ready"], true);
    db.execute_batch(
        "INSERT INTO bot_items(flow,kind,text) VALUES('worker','show','report ready');
        UPDATE bot_flows SET state='idle' WHERE id='worker';",
    )?;
    assert_eq!(read(&db, "home", &first, "done")?["reply"], "report ready");
    assert_eq!(read(&db, "home", &second, "done")?["reply"], "sunny");
    // A new request on the worker must not change the original card or
    // an earlier wait, including when the old assignment was interrupted.
    db.execute_batch("INSERT INTO bot_items(id,flow,kind,text,signature,data)
        VALUES('revision','worker','user','rewrite','{}',json_object('separate',1,'dispatch','queued'))")?;
    assert!(next_request(&db, "worker", "stopped")?);
    assert_eq!(resolve(&db, None, "worker", Some("home"))?, "worker");
    assert_eq!(read(&db, "home", &first, "done")?["state"], "stopped");
    assert_eq!(read(&db, "worker", "revision", "done")?["state"], "running");
    Ok(())
}

#[cfg(test)]
#[test]
fn a_reused_flow_cannot_move_an_earlier_request_to_another_channel() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = crate::sqlite::Db::open(std::path::Path::new(":memory:"), dir.path())?;
    let db = db.0.lock().unwrap();
    let external = json!({"space":"personal","channel":{"address":{"platform":"feishu","account":"default","conversation":"a"},"methods":["send","receive"]}});
    let mut settings = external.clone();
    settings["origin"] = Channel::of(&external).key();
    for id in ["home", "reader"] {
        db.execute(
            "INSERT INTO bot_flows(id,settings,state) VALUES(?,?,'running')",
            params![id, settings.to_string()],
        )?;
    }
    for (id, flow, input) in [
        ("home", "home", &external),
        ("local", "home", &json!({"space":"personal","flow":"home"})),
        ("latest", "home", &external),
        ("reader", "reader", &external),
    ] {
        db.execute(
            "INSERT INTO bot_items(id,flow,kind,text,signature) VALUES(?,?,'user','ask',?)",
            params![id, flow, input.to_string()],
        )?;
    }
    let reader = BotTurn {
        flow: "reader".into(),
    };
    assert_eq!(resolve(&db, Some(&reader), "home", Some("home"))?, "home");
    assert_eq!(resolve(&db, Some(&reader), "home", None)?, "latest");
    assert!(resolve(&db, Some(&reader), "home", Some("local")).is_err());
    assert_eq!(resolve(&db, None, "home", Some("local"))?, "local");
    Ok(())
}
