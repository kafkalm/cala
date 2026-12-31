//! Visible jobs are the existing Bot flows. An Agent can split one user
//! message into independent flows; no second conversation or topic is created.
use super::*;
use axum::extract::{Extension, Path};
use serde::Deserialize;

pub(in crate::api) fn changed(app: &App) {
    app.bot_revision.send_modify(|v| *v = v.wrapping_add(1));
    app.bot_updates.notify_waiters();
}

// Both the visible job and dependent jobs use the same creation receipts.
pub(super) const TASK_WRITES: &str = "(o.path IN ('/v1/topics/start','/v1/tasks')
    OR o.path LIKE '/v1/topics/%/run'
    OR o.path LIKE '/v1/workspace/v2/hosts/%/topics/start'
    OR o.path LIKE '/v1/workspace/v2/hosts/%/topics/%/run'
    OR o.path LIKE '/v1/workspace/v2/hosts/%/tasks')";
pub(super) fn remote_host(path: &str) -> Option<&str> {
    path.strip_prefix("/v1/workspace/v2/hosts/")?
        .split_once('/')
        .map(|(host, _)| host)
}

// Read exactly the successful writes of this request. The live job and its
// permanent reply must agree even if a home flow is reused for the next request.
fn targets(db: &Connection, flow: &str, since: i64) -> Result<(Vec<Value>, Vec<Value>)> {
    let mut stmt=db.prepare_cached(&format!(
        "SELECT o.path,p.result FROM bot_operations o JOIN peer_operations p ON p.id=o.id
         WHERE o.flow=? AND o.rowid>? AND o.method='POST' AND p.status BETWEEN 200 AND 299
         AND ({TASK_WRITES} OR o.path IN ('/v1/projects','/v1/topics','/v1/bot/link')
              OR o.path LIKE '/v1/workspace/v2/hosts/%/topics'
              OR o.path LIKE '/v1/workspace/v2/hosts/%/projects'
              OR o.path LIKE '%/tasks/%/run' OR o.path LIKE '%/tasks/%/reply' OR o.path LIKE '%/tasks/%/resume')
         ORDER BY o.rowid"))?;
    let mut rows = stmt.query(params![flow, since])?;
    let mut tasks = Vec::new();
    let mut links = Vec::new();
    let mut started = std::collections::HashSet::new();
    while let Some(row) = rows.next()? {
        let path = row.get_ref(0)?.as_str()?;
        let host = remote_host(path);
        let Ok(data) = serde_json::from_slice::<Value>(row.get_ref(1)?.as_blob()?) else {
            continue;
        };
        let action = path.rsplit('/').next().unwrap();
        if action == "link" {
            links.push(data);
            continue;
        }
        if matches!(action, "projects" | "topics") {
            let Some(id) = data["id"].as_str() else {
                continue;
            };
            let target = if action == "projects" {
                json!({"projectId":id})
            } else {
                json!({"projectId":data["project_id"],"topicId":id})
            };
            links.push(json!({"host":host,"target":target,"label":data.get("name").unwrap_or(&data["title"])}));
            continue;
        }
        let task = data.get("task").unwrap_or(&data);
        let topic = &data["topic"];
        let existing = path
            .rsplit_once("/tasks/")
            .and_then(|(_, rest)| rest.split_once('/'))
            .map(|(id, _)| id);
        let Some(id) = existing.or_else(|| task["id"].as_str()) else {
            continue;
        };
        if let Some(topic_id) = topic["id"].as_str() {
            started.insert((json!(host), topic_id.to_owned()));
        }
        if tasks
            .iter()
            .any(|t: &Value| t["id"] == id && t["host"] == json!(host))
        {
            continue;
        }
        let title = if let Some(label) = topic["title"].as_str().or_else(|| task["title"].as_str())
        {
            label.to_owned()
        } else if host.is_none() {
            db.query_row("SELECT title FROM visible_tasks WHERE id=?", [id], |r| {
                r.get(0)
            })
            .optional()?
            .unwrap_or_else(|| id.to_owned())
        } else {
            id.to_owned()
        };
        tasks.push(json!({"host":host,"id":id,"title":title,"topic":topic.get("id").unwrap_or(&task["topic_id"]),"project":topic["project_id"]}));
    }
    let mut seen = std::collections::HashSet::new();
    links.retain(|link| {
        let target = &link["target"];
        let host = &link["host"];
        let (kind, id) = if let Some(id) = target["taskId"].as_str() {
            if target["requestId"].is_null()
                && tasks.iter().any(|t| t["host"] == *host && t["id"] == id)
            {
                return false;
            }
            ("task", id)
        } else if let Some(id) = target["topicId"].as_str() {
            if started.contains(&(host.clone(), id.to_owned())) {
                return false;
            }
            ("topic", id)
        } else if let Some(id) = target["projectId"].as_str() {
            ("project", id)
        } else {
            return false;
        };
        seen.insert((
            host.clone(),
            kind,
            id.to_owned(),
            target["requestId"].clone(),
        ))
    });
    Ok((tasks, links))
}

pub(super) fn links(db: &Connection, flow: &str) -> Result<Value> {
    let since = db.query_row(
        "SELECT coalesce(json_extract(settings,'$.since'),0) FROM bot_flows WHERE id=?",
        [flow],
        |r| r.get(0),
    )?;
    let (tasks, mut links) = targets(db, flow, since)?;
    links.extend(tasks.iter().map(
        |task| json!({"host":task["host"],"label":task["title"],"target":{"taskId":task["id"]}}),
    ));
    Ok(if links.is_empty() {
        json!({})
    } else {
        json!({"links":links})
    })
}

pub(super) fn rows(
    db: &Connection,
    visible: Option<&Value>,
    source: Option<&BotTurn>,
) -> Result<Vec<Value>> {
    let clause = if visible.is_some() {
        "WHERE (f.id IN (SELECT value FROM json_each(?1)) OR (f.parent IN (SELECT value FROM json_each(?1))
            AND coalesce(json_extract(b.data,'$.anchor'),f.parent) IN (SELECT value FROM json_each(?1))))"
    } else {
        "WHERE f.state IN ('running','waiting','stopping') AND ?1 IS NULL"
    };
    let sql = format!("SELECT f.id, f.parent, f.state, coalesce(f.title,substr(coalesce(u.text,b.text),1,60)),
        f.progress,coalesce(u.at,b.at),coalesce(u.seq,b.seq), json_extract(f.settings,'$.project'), p.name, f.schedule,
        (SELECT id FROM bot_items WHERE flow=f.id AND kind IN ('show','ask','file','error')
            AND (anchor=cur.anchor OR (anchor IS NULL AND seq>coalesce(json_extract(u.data,'$.startedAfter'),cur.seq))) ORDER BY seq DESC LIMIT 1),
        (SELECT seq FROM bot_items WHERE flow=f.id ORDER BY seq DESC LIMIT 1),
        json_extract(coalesce(u.data,b.data),'$.forward'),
        EXISTS(SELECT 1 FROM bot_flows c JOIN bot_items cb ON cb.id=c.id WHERE c.parent=f.id
            AND coalesce(json_extract(cb.data,'$.anchor'),c.parent)=coalesce(u.id,f.id)),
        cur.anchor,
        EXISTS(SELECT 1 FROM bot_items WHERE flow=f.id AND kind='file'
            AND (anchor=cur.anchor OR (anchor IS NULL AND seq>coalesce(json_extract(u.data,'$.startedAfter'),cur.seq)))),
        coalesce(json_extract(f.settings,'$.since'),0),
        CASE WHEN b.kind='assignment' AND b.task NOT IN (SELECT task_id FROM session_trash) THEN b.task END,
        CASE WHEN b.kind='assignment' THEN b.topic END,
        json_extract(f.settings,'$.space')
        FROM bot_flows f JOIN bot_items b ON b.id=f.id
        JOIN bot_current cur ON cur.flow=f.id
        LEFT JOIN bot_items u ON u.id=cur.input AND u.kind='user'
        LEFT JOIN projects p ON p.id=json_extract(f.settings,'$.project') {clause}
        AND (?2 IS NULL OR EXISTS(SELECT 1 FROM bot_current me WHERE me.flow=?2
            AND me.space IS cur.space AND me.address=cur.address)) ORDER BY b.seq");
    let mut stmt = db.prepare(&sql)?;
    let mut cursor = stmt.query(params![
        visible.map(Value::to_string),
        source.map(|s| &s.flow)
    ])?;
    let mut jobs = Vec::new();
    while let Some(r) = cursor.next()? {
        let s = |i| r.get::<_, Option<String>>(i);
        let progress: Option<Value> = s(4)?.as_deref().map(serde_json::from_str).transpose()?;
        let (tasks, _) = targets(db, &r.get::<_, String>(0)?, r.get(16)?)?;
        jobs.push(json!({"tasks":tasks,"id":s(0)?,"parent":s(1)?,"state":s(2)?,"title":s(3)?,"progress":progress,
        "at":r.get::<_,i64>(5)?,"seq":r.get::<_,i64>(6)?,"project":s(7)?,"projectName":s(8)?,
        "schedule":s(9)?,"result":s(10)?,"latest":r.get::<_,i64>(11)?,"forward":s(12)?,"split":r.get::<_,bool>(13)?,
        "anchor":s(14)?,"task":s(17)?,"topic":s(18)?,"space":s(19)?,"delivered":r.get::<_,bool>(15)?}));
    }
    Ok(jobs)
}

pub(super) async fn list(
    State(app): State<Arc<App>>,
    bot: Option<Extension<BotTurn>>,
) -> ApiResult {
    Ok(Json(
        json!({"items":rows(&app.db.0.lock().unwrap(),None,bot.as_ref().map(|s|&s.0))?}),
    ))
}

#[derive(Deserialize)]
pub(super) struct Progress {
    title: String,
    step: String,
    completed: Option<u64>,
    total: Option<u64>,
    #[serde(default)]
    next: Vec<String>,
}

fn title(t: &str) -> Result<&str> {
    ensure!(
        !t.trim().is_empty() && t.chars().count() <= 120,
        "Expected a concise job title"
    );
    Ok(t.trim())
}
pub(super) async fn progress(
    State(app): State<Arc<App>>,
    Extension(bot): Extension<BotTurn>,
    Json(input): Json<Progress>,
) -> ApiResult {
    Ok(Json(report(&app, &bot, input)?))
}

fn report(app: &App, bot: &BotTurn, input: Progress) -> Result<Value> {
    let step = input.step.trim();
    let name = title(&input.title)?;
    ensure!(
        !step.is_empty()
            && step.chars().count() <= 240
            && input.next.len() <= 12
            && input.next.iter().all(|v| v.chars().count() <= 240),
        "Expected concise progress"
    );
    ensure!(
        matches!((input.completed, input.total), (None, None))
            || matches!((input.completed,input.total),(Some(n),Some(t)) if t>0&&n<=t),
        "Expected completed and total together"
    );
    let db = app.db.0.lock().unwrap();
    let last: Option<String> = db
        .query_row(
            "SELECT progress FROM bot_flows WHERE id=? AND state='running'",
            [&bot.flow],
            |r| r.get(0),
        )
        .map_err(anyhow::Error::from)?;
    let mut past = Vec::new();
    if let Some(raw) = last {
        let mut old: Value = serde_json::from_str(&raw).map_err(anyhow::Error::from)?;
        past = old["past"].take().as_array().cloned().unwrap_or_default();
        if old["step"] != step {
            past.push(old["step"].take());
        }
        if past.len() > 12 {
            past.remove(0);
        }
    }
    let data = json!({"step":step,"completed":input.completed,"total":input.total,"next":input.next,"past":past});
    db.execute(
        "UPDATE bot_flows SET title=?,progress=? WHERE id=?",
        params![name, data.to_string(), bot.flow],
    )
    .map_err(anyhow::Error::from)?;
    activity::record(&db, &bot.flow, json!({"kind":"step","text":step}))?;
    changed(app);
    Ok(json!({"flow":bot.flow,"progress":data}))
}

#[derive(Deserialize)]
pub(super) struct Assignment {
    title: String,
    prompt: String,
}

fn spawn_child(app: &App, parent: &str, assignment: Assignment) -> Result<String> {
    let name = title(&assignment.title)?;
    super::super::required(&assignment.prompt)?;
    let mut db = app.db.0.lock().unwrap();
    let tx = db.transaction()?;
    let id = uuid();
    // Only the top-level agent splits work. A child has a new provider thread,
    // but inherits the invoking window, project, model and schedule.
    ensure!(tx.execute("INSERT INTO bot_flows(id,settings,state,parent,title,schedule)
        SELECT ?1,json_remove(settings,'$.native_tools','$.review','$.since','$.retryFrom'),'running',id,?2,schedule FROM bot_flows
        WHERE id=?3 AND parent IS NULL AND state='running' AND token IS NOT NULL",params![id,name,parent])?==1,"Only a running root can delegate");
    tx.execute(
        "INSERT INTO bot_items(id,flow,kind,text,data) VALUES(?1,?1,'assignment',?2,
            json_object('anchor',(SELECT anchor FROM bot_current WHERE flow=?3)))",
        params![id, assignment.prompt, parent],
    )?;
    tx.commit()?;
    Ok(id)
}

pub(super) async fn delegate(
    State(app): State<Arc<App>>,
    Extension(bot): Extension<BotTurn>,
    Json(input): Json<Assignment>,
) -> ApiResult {
    let flow = spawn_child(&app, &bot.flow, input)?;
    agent::start(app.clone(), flow.clone());
    changed(&app);
    Ok(Json(json!({"flow":flow,"parent":bot.flow})))
}
// Only the Bot's own relay is channel-bound. An explicit user follow-up
// targets the selected flow directly through /bot/send.
fn redirect(app: &App, source: &str, target: &str, anchor: Option<&str>) -> Result<Value> {
    ensure!(source != target, "Choose a different running task");
    let mut db = app.db.0.lock().unwrap();
    let tx = db.transaction()?;
    check_target(&tx, target, anchor)?;
    let (id,text,from,to):(String,String,String,String)=tx.query_row(
        "SELECT b.id,b.text,s.settings,t.settings FROM bot_items b JOIN bot_flows s ON s.id=b.flow
        JOIN bot_flows t ON t.id=?2 JOIN bot_current cur ON cur.flow=s.id
        WHERE s.id=?1 AND b.id=cur.input AND b.kind='user' AND s.parent IS NULL
        AND s.state='running' AND t.state='running'
        AND s.schedule IS NULL AND t.schedule IS NULL
        AND json_extract(s.settings,'$.space') IS json_extract(t.settings,'$.space')
        AND json_extract(b.data,'$.forward') IS NULL",
        params![source,target],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))
    ).optional()?.context("Choose a running job in this space")?;
    let from = Channel::of(&serde_json::from_str(&from)?);
    let to = Channel::of(&serde_json::from_str(&to)?);
    ensure!(
        from.can_append_to(&to),
        "Forwarding requires a running job in the same space and channel"
    );
    tx.execute("UPDATE bot_items SET data=json_set(coalesce(data,'{}'),'$.forward',?1,'$.dispatch','queued') WHERE id=?2",params![target,id])?;
    tx.execute("INSERT INTO bot_items(flow,kind,text,data) VALUES(?1,'relay',?2,json_object('dispatch','queued','source',?3))",params![target,text,id])?;
    tx.commit()?;
    changed(app);
    Ok(json!({"flow":target,"status":"queued"}))
}

pub(super) async fn forward(
    State(app): State<Arc<App>>,
    Extension(bot): Extension<BotTurn>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResult {
    Ok(Json(redirect(
        &app,
        &bot.flow,
        &id,
        body["anchor"].as_str(),
    )?))
}

fn check_target(db: &Connection, flow: &str, anchor: Option<&str>) -> Result<()> {
    if let Some(anchor) = anchor {
        ensure!(
            requests::active(db, flow)?.as_deref() == Some(anchor),
            "This job has already moved on"
        );
    }
    Ok(())
}

fn stop_job(
    app: &Arc<App>,
    id: &str,
    anchor: Option<&str>,
    caller: Option<BotTurn>,
) -> Result<Value> {
    let mut db = app.db.0.lock().unwrap();
    let tx = db.transaction()?;
    check_target(&tx, id, anchor)?;
    if let Some(bot) = caller {
        ensure!(bot.flow!=id&&tx.query_row("SELECT EXISTS(SELECT 1 FROM bot_flows s JOIN bot_current me ON me.flow=s.id
            JOIN bot_current t ON t.flow=?1 WHERE s.id=?2 AND s.schedule IS NULL AND s.parent IS NULL
            AND me.space IS t.space AND me.address=t.address)",
            params![id,bot.flow],|r|r.get::<_,bool>(0))?, "Choose another job in this space");
    }
    let (state, next) = stop_in(&tx, id)?;
    tx.commit()?;
    if next {
        agent::start(app.clone(), id.to_owned());
    }
    changed(app);
    Ok(json!({"flow":id,"state":state}))
}
pub(super) fn stop_in(tx: &Connection, id: &str) -> Result<(String, bool)> {
    let state: String =
        tx.query_row("SELECT state FROM bot_flows WHERE id=?", [id], |r| r.get(0))?;
    let state = match state.as_str() {
        "running" => {
            client::interrupt(tx, id)?;
            tx.execute("UPDATE bot_flows SET state='stopping',token=NULL,settings=json_remove(settings,'$.review') WHERE id=?",[id])?;
            "stopping"
        }
        "waiting" => {
            tx.execute(
                "UPDATE bot_items SET pending=0 WHERE flow=? AND pending",
                [id],
            )?;
            discard(tx, id)?;
            // A saved form has no live agent to advance the queue in finish().
            let state:String=tx.query_row(
                "UPDATE bot_flows SET state=CASE WHEN token IS NULL THEN 'stopped' ELSE 'stopping' END,token=NULL WHERE id=? RETURNING state",
                [id],|r|r.get(0),
            )?;
            let next = state == "stopped" && next_request(tx, id, &state)?;
            return Ok((state, next));
        }
        s => s,
    };
    Ok((state.to_owned(), false))
}
pub(super) async fn stop(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    bot: Option<Extension<BotTurn>>,
    body: Option<Json<Value>>,
) -> ApiResult {
    let anchor = body.as_ref().and_then(|b| b["anchor"].as_str());
    Ok(Json(stop_job(&app, &id, anchor, bot.map(|b| b.0))?))
}

pub(super) fn queued(db: &Connection, flow: &str, stage: &str) -> Result<Vec<(String, String)>> {
    let mut stmt=db.prepare("SELECT id,text FROM bot_items WHERE flow=? AND kind IN ('user','relay') AND json_extract(data,'$.forward') IS NULL AND json_extract(data,'$.separate') IS NULL AND json_extract(data,'$.dispatch')=? ORDER BY seq")?;
    let items = stmt
        .query_map([flow, stage], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(items)
}
pub(super) fn discard(db: &Connection, flow: &str) -> Result<()> {
    for (id, _) in queued(db, flow, "queued")? {
        mark(db, &id, "unsent")?;
    }
    Ok(())
}

pub(super) fn mark(db: &Connection, id: &str, state: &str) -> Result<()> {
    db.execute("UPDATE bot_items SET data=json_set(data,'$.dispatch',?1,'$.deliveredAfter',
        CASE WHEN ?1='delivered' THEN (SELECT max(seq) FROM bot_items) END) WHERE id=?2 OR id=(SELECT json_extract(data,'$.source') FROM bot_items WHERE id=?2)",params![state,id])?;
    Ok(())
}

// A dispatcher needs targets, not a transcript of unrelated conversations.
// Keep the directory independent of the selected provider and its thread.
pub(super) fn recent(db: &Connection, flow: &str, settings: &Value) -> Result<Value> {
    let mut stmt = db.prepare(
        "SELECT c.flow,c.anchor,coalesce(f.title,substr(i.text,1,60)),f.state,
        CASE WHEN last.kind IN ('show','file','error','ask') THEN last.id END
        FROM bot_items last JOIN bot_flows f ON f.id=last.flow
        JOIN bot_current c ON c.flow=f.id JOIN bot_items i ON i.id=c.input
        WHERE f.id!=?1 AND last.seq=(SELECT max(seq) FROM bot_items WHERE flow=f.id)
        AND f.schedule IS NULL AND json_extract(f.settings,'$.source_task') IS NULL
        AND c.space IS ?2 AND json_extract(f.settings,'$.project') IS ?3 AND c.address=?4
        ORDER BY last.seq DESC LIMIT 10",
    )?;
    let items=stmt.query_map(params![flow,settings["space"].as_str(),settings["project"].as_str(),
        Channel::of(settings).key().to_string()],|r|Ok(json!({
        "flow":r.get::<_,String>(0)?,"anchor":r.get::<_,String>(1)?,"title":r.get::<_,String>(2)?,
        "state":r.get::<_,String>(3)?,"result":r.get::<_,Option<String>>(4)?
    })))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(items.into())
}

#[cfg(test)]
#[test]
fn destinations_are_scoped_to_one_request_and_executor() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = crate::sqlite::Db::open(std::path::Path::new(":memory:"), dir.path())?;
    let db = db.0.lock().unwrap();
    db.execute_batch("INSERT INTO bot_flows(id,state,settings) VALUES('f','running','{}')")?;
    let task = json!({"id":"task","title":"工作","topic_id":"topic"});
    for (i, (path, data)) in [
        ("/v1/projects", json!({"name":"项目","id":"project"})),
        (
            "/v1/topics/start",
            json!({"topic":{"id":"topic","title":"工作"},"task":task}),
        ),
        ("/v1/tasks/task/run", json!({})),
        ("/v1/topics/topic/run", task.clone()),
        (
            "/v1/bot/link",
            json!({"target":{"topicId":"topic"},"label":"工作"}),
        ),
        (
            "/v1/bot/link",
            json!({"target":{"taskId":"task","requestId":"r"},"label":"审批"}),
        ),
        ("/v1/workspace/v2/hosts/mini/tasks", task),
        (
            "/v1/tasks",
            json!({"id":"other","title":"工作","topic_id":"topic"}),
        ),
        ("/v1/topics", json!({"id":"draft","title":"草稿"})),
    ]
    .into_iter()
    .enumerate()
    {
        db.execute(
            "INSERT INTO bot_operations(id,flow,method,path) VALUES(?,'f','POST',?)",
            params![i, path],
        )?;
        db.execute("INSERT INTO peer_operations(id,fingerprint,status,creates_task,result) VALUES(?,x'',200,0,?)",params![i,serde_json::to_vec(&data)?])?;
    }
    let (tasks, extra) = targets(&db, "f", 0)?;
    assert_eq!(tasks.len(), 3);
    assert_eq!(tasks[1]["host"], "mini");
    assert_eq!(extra.len(), 3);
    assert_eq!(extra[1]["target"]["requestId"], "r");
    let history = links(&db, "f")?;
    db.execute("UPDATE bot_flows SET settings=json_object('since',9)", [])?;
    assert_eq!(links(&db, "f")?, json!({}));
    assert_eq!(history["links"].as_array().unwrap().len(), 6);
    Ok(())
}
