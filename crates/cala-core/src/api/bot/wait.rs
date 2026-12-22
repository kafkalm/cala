//! A follow-up can use a newly committed object while the creator is still
//! working. Only IDs from successful Core receipts can satisfy a dependency.
use super::*;
use axum::extract::{Extension, Path};
use serde::Deserialize;
use tokio::time::{Duration, Instant};

// Used both here and in the schedule history. The root may have finished
// its short reply while its delegated work is still pending.
pub(super) const STATE: &str = "(SELECT part.state FROM bot_flows part
 JOIN bot_items first ON first.id=part.id
 WHERE part.id=f.id OR (part.parent=f.id AND first.seq>i.seq)
 ORDER BY CASE part.state WHEN 'waiting' THEN 0 WHEN 'running' THEN 1 WHEN 'stopping' THEN 2
 WHEN 'error' THEN 3 WHEN 'interrupted' THEN 4 WHEN 'stopped' THEN 5 ELSE 6 END LIMIT 1)";

#[derive(Deserialize)]
pub(super) struct Wait {
    until: Option<String>,
}

fn read(db: &Connection, source: Option<&BotTurn>, id: &str, until: &str) -> Result<Value> {
    ensure!(
        matches!(until, "done" | "project" | "topic" | "task" | "file"),
        "Expected done, project, topic, task or file"
    );
    // A home flow can span many requests. Earlier children and receipts
    // cannot satisfy a dependency on the current request.
    let (state, start, since): (String,i64,i64) = db.query_row(&format!(
      "SELECT {STATE},i.seq,coalesce(json_extract(f.settings,'$.since'),0)
       FROM bot_flows f JOIN bot_items i ON i.seq=(SELECT max(seq) FROM bot_items
         WHERE flow=f.id AND kind IN ('user','assignment') AND json_extract(data,'$.dispatch') IS NULL)
       WHERE f.id=?1 AND (?2 IS NULL OR EXISTS (SELECT 1 FROM bot_flows me
         WHERE me.id=?2 AND me.parent IS NOT f.id AND EXISTS(SELECT 1 FROM bot_items m
           WHERE m.flow=me.id AND m.kind IN ('user','assignment') AND json_extract(m.data,'$.dispatch') IS NULL AND m.seq>i.seq)
         AND json_extract(me.settings,'$.space') IS json_extract(f.settings,'$.space')
         AND json_extract(me.settings,'$.host') IS json_extract(f.settings,'$.host')))"),
       params![id,source.map(|s|&s.flow)],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?.context("Choose an earlier job in this space")?;
    let mut stmt = db.prepare(&format!(
        "SELECT o.path,p.result FROM bot_operations o
      JOIN peer_operations p ON p.id=o.id JOIN bot_flows part ON part.id=o.flow
      JOIN bot_items first ON first.id=part.id
      WHERE ((part.id=?1 AND o.rowid>?3) OR (part.parent=?1 AND first.seq>?2))
      AND o.method='POST' AND p.status BETWEEN 200 AND 299
      AND (o.path IN ('/v1/projects','/v1/topics','/v1/bot/files') OR o.path LIKE '/v1/workspace/v2/hosts/%/topics' OR {})
      ORDER BY o.rowid", jobs::TASK_WRITES))?;
    let mut rows = stmt.query(params![id, start, since])?;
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
    let mut result = json!({"flow":id,"state":state,"ready":ready,"pending":!ready&&state=="running","objects":objects});
    if until == "done" && state != "running" {
        let reply = db.query_row(
            "SELECT text FROM bot_items WHERE flow=? AND seq>? AND kind IN ('show','ask','error')
             ORDER BY seq DESC LIMIT 1",
            params![id, start], |r| r.get::<_, String>(0),
        ).optional()?;
        result["reply"] = reply.into();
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
    if let Some(Extension(session)) = session {
        let own = app.db.0.lock().unwrap().query_row(
            "SELECT EXISTS(SELECT 1 FROM bot_items WHERE id=? AND kind='assignment' AND task=?)",
            params![id, session.task], |r| r.get::<_, bool>(0),
        ).map_err(anyhow::Error::from)?;
        if !own {
            return Err(super::super::ApiError(
                axum::http::StatusCode::FORBIDDEN,
                "Choose a Bot job from this task".into(),
            ));
        }
    }
    let until = filter.until.as_deref().unwrap_or("done");
    let mut signal = app.bot_revision.subscribe();
    let mut shutdown = app.shutdown.subscribe();
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        signal.borrow_and_update();
        let result = read(
            &app.db.0.lock().unwrap(),
            source.as_ref().map(|s| &s.0),
            &id,
            until,
        )?;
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
