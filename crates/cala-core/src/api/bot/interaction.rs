use super::*;
use crate::{agents::AgentKind, runtime::turn::Pending};
use axum::Extension;
use std::collections::{HashMap, HashSet};

fn string(v: &Value) -> Result<&str> {
    v.as_str()
        .filter(|s| !s.trim().is_empty())
        .context("Expected non-empty text")
}

fn question(db: &Connection, space: Option<&str>, v: &Value, index: usize) -> Result<Value> {
    let title = string(&v["text"])?;
    let mut source = v["options"].clone();
    let mut picker = None;
    if let Some(kind) = v.get("picker") {
        ensure!(kind == "project" || kind == "agent", "Unknown picker");
        let project = kind == "project";
        let options = if project {
            db.prepare("SELECT p.id,p.name FROM projects p JOIN space_projects s ON s.project_id=p.id WHERE (?1 IS NULL OR s.space_id=?1) ORDER BY p.name COLLATE NOCASE")?
                    .query_map([space],|r|Ok(json!({"id":r.get::<_,String>(0)?,"label":r.get::<_,String>(1)?})))?.collect::<rusqlite::Result<Vec<_>>>()?
        } else {
            AgentKind::all()
                .iter()
                .filter(|a| a.executables_installed())
                .map(|a| json!({"id":a.name(),"label":a.name()}))
                .collect()
        };

        source = options.into();
        picker = Some(if project {
            "ProjectPicker"
        } else {
            "AgentPicker"
        });
    }
    let mode = v["mode"]
        .as_str()
        .unwrap_or(if source.is_null() { "text" } else { "single" });
    ensure!(
        matches!(mode, "single" | "multiple" | "text"),
        "Unknown question mode"
    );
    let mut ids = HashSet::new();
    let mut options = vec![];
    for item in source.as_array().into_iter().flatten() {
        let (id, label) = if item.is_string() {
            (string(item)?, string(item)?)
        } else {
            (string(&item["id"])?, string(&item["label"])?)
        };
        ensure!(ids.insert(id), "Duplicate option");
        options.push(json!({"id":id,"label":label,"description":item["description"].as_str()}));
    }
    ensure!(
        (mode == "text") == options.is_empty(),
        "Expected choices for single/multiple only"
    );

    let id = match v.get("id") {
        Some(id) => string(id)?.to_owned(),
        None => format!("q{}", index + 1),
    };
    let mut q = json!({"id":id,"text":title,"mode":mode,"options":options,"secret":false,"allow_text":mode=="text"||v["allow_text"]==true});
    if let Some(picker) = picker {
        q["picker"] = picker.into();
    }
    Ok(q)
}

fn form(db: &Connection, space: Option<&str>, body: &Value) -> Result<Value> {
    let items = body["questions"].as_array().context("Expected questions")?;
    ensure!(!items.is_empty(), "Expected questions");
    let questions = items
        .iter()
        .enumerate()
        .map(|(i, v)| question(db, space, v, i))
        .collect::<Result<Vec<_>>>()?;
    let mut ids = HashSet::new();
    ensure!(
        questions
            .iter()
            .all(|v| ids.insert(v["id"].as_str().unwrap())),
        "Duplicate question ID"
    );
    Ok(
        json!({"interaction":{"kind":"question","questions":questions,"blocking":true},"prompt":body["prompt"].as_str(),"submit":body["submit"].as_str()}),
    )
}

pub(super) async fn ask(
    State(app): State<Arc<App>>,
    Extension(bot): Extension<BotTurn>,
    Json(body): Json<Value>,
) -> ApiResult {
    let db = app.db.0.lock().unwrap();
    let space: Option<String> = db
        .query_row(
            "SELECT json_extract(settings,'$.space') FROM bot_flows WHERE id=?",
            [&bot.flow],
            |r| r.get(0),
        )
        .map_err(anyhow::Error::from)?;
    let data = form(&db, space.as_deref(), &body)?;
    bot.queue_review(&db, json!({"form":data}))?;
    Ok(Json(
        json!({"status":"queued","instruction":"End this turn and wait for the user's answer."}),
    ))
}

pub(super) fn insert(
    db: &Connection,
    flow: &str,
    data: &Value,
    signature: Option<&str>,
) -> Result<String> {
    let id = uuid();
    let form = &data["interaction"];
    let title = if form["kind"] == "approval" {
        let d = &form["detail"];
        [
            &d["reason"],
            &d["command"],
            &d["tool_name"],
            &d["toolCall"]["title"],
            &d["toolCall"]["name"],
        ]
        .into_iter()
        .find_map(Value::as_str)
        .unwrap_or("Approval")
        .to_owned()
    } else {
        let qs = form["questions"].as_array().context("Expected questions")?;
        ensure!(!qs.is_empty(), "Expected questions");
        data["prompt"]
            .as_str()
            .into_iter()
            .chain(
                qs.iter()
                    .map(|q| string(&q["text"]))
                    .collect::<Result<Vec<_>>>()?,
            )
            .collect::<Vec<_>>()
            .join(" · ")
    };
    db.execute("INSERT INTO bot_items(id,flow,kind,text,data,pending,signature,project) VALUES(?,?,'ask',?,?,1,?,
            (SELECT sp.project_id FROM bot_flows f JOIN space_projects sp
            ON sp.project_id=json_extract(f.settings,'$.project') AND sp.space_id=json_extract(f.settings,'$.space')
            WHERE f.id=? AND coalesce(json_extract(f.settings,'$.host'),'')=''))",
        params![id,flow,title,data.to_string(),signature,flow])?;
    Ok(id)
}

// Keep reading the provider while the user decides. A turn can issue
// several requests or withdraw one before the user answers it.
pub(super) fn native(
    app: &App,
    flow: &str,
    request: &Pending,
    channel: &Channel,
) -> Result<String> {
    use crate::agents::interaction;
    ensure!(
        !interaction::secret(&request.method, &request.params),
        "Use private settings for credentials"
    );
    let form = interaction::view(&request.method, &request.params);
    channel.require(&form)?;
    let mut db = app.db.0.lock().unwrap();
    let tx = db.transaction()?;
    ensure!(
        tx.execute(
            "UPDATE bot_flows SET state='waiting' WHERE id=? AND state IN ('running','waiting')
        AND token IS NOT NULL AND json_extract(settings,'$.review') IS NULL",
            [flow]
        )? == 1,
        "Turn unavailable"
    );
    let id = insert(&tx, flow, &json!({"interaction":form}), None)?;
    tx.commit()?;
    app.bot_streams.finish(flow);
    jobs::changed(app);
    Ok(id)
}

pub(super) fn answers(
    app: &App,
    pending: &HashMap<String, Pending>,
) -> Result<Vec<(String, Value)>> {
    if pending.is_empty() {
        return Ok(vec![]);
    }
    let db = app.db.0.lock().unwrap();
    let mut stmt = db.prepare_cached(
        "SELECT answer FROM bot_items WHERE id=? AND NOT pending AND answer IS NOT NULL",
    )?;
    let mut replies = vec![];
    for id in pending.keys() {
        if let Some(reply) = stmt.query_row([id], |r| r.get::<_, String>(0)).optional()? {
            replies.push((id.clone(), serde_json::from_str(&reply)?));
        }
    }
    Ok(replies)
}

pub(super) fn expire(app: &App, flow: &str, id: &str) -> Result<()> {
    let mut db = app.db.0.lock().unwrap();
    let tx = db.transaction()?;
    tx.execute("UPDATE bot_items SET pending=0 WHERE id=?", [id])?;
    tx.execute(
        "UPDATE bot_flows SET state='running' WHERE id=?1 AND state='waiting'
        AND NOT EXISTS(SELECT 1 FROM bot_items WHERE flow=?1 AND kind='ask' AND pending)",
        [flow],
    )?;
    tx.commit()?;
    jobs::changed(app);
    Ok(())
}

pub(super) async fn link(
    State(app): State<Arc<App>>,
    Extension(_): Extension<BotTurn>,
    Json(body): Json<Value>,
) -> ApiResult {
    let (label, target) = resolve_target(&app.db.0.lock().unwrap(), &body)?;
    Ok(Json(json!({"label":label,"target":target})))
}

pub(super) fn resolve_target(db: &Connection, ctx: &Value) -> Result<(String, Value)> {
    let (sql, key) = if ctx.get("taskId").is_some() {
        ("SELECT t.title||' · '||t.status,o.project_id,o.id,t.id FROM visible_tasks t JOIN topics o ON o.id=t.topic_id WHERE t.id=?","taskId")
    } else if ctx.get("topicId").is_some() {
        (
            "SELECT title,project_id,id,NULL FROM topics WHERE id=?",
            "topicId",
        )
    } else {
        (
            "SELECT name,id,NULL,NULL FROM projects WHERE id=?",
            "projectId",
        )
    };
    let (label,mut target)=db.query_row(sql,[string(&ctx[key])?],|r|Ok((r.get::<_,String>(0)?,json!({"projectId":r.get::<_,String>(1)?,"topicId":r.get::<_,Option<String>>(2)?,"taskId":r.get::<_,Option<String>>(3)?}))))?;
    target
        .as_object_mut()
        .unwrap()
        .retain(|_, value| !value.is_null());
    target["space"] = db
        .query_row(
            "SELECT space_id FROM space_projects WHERE project_id=?",
            [string(&target["projectId"])?],
            |r| r.get::<_, String>(0),
        )?
        .into();
    if let Some(request) = ctx["requestId"].as_str() {
        ensure!(
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM requests WHERE id=? AND task_id=?)",
                params![request, string(&target["taskId"])?],
                |r| r.get::<_, bool>(0)
            )?,
            "Unknown request"
        );
        target["requestId"] = request.into();
    }
    Ok((label, target))
}
