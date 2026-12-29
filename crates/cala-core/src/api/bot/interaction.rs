use super::*;
use crate::agents::AgentKind;
use axum::Extension;
use std::collections::HashSet;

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

fn interactive(db: &Connection, flow: &str) -> Result<Option<String>> {
    db.query_row("SELECT json_extract(settings,'$.space') FROM bot_flows WHERE id=? AND state='running' AND token IS NOT NULL
        AND json_extract(settings,'$.review') IS NULL AND json_extract(settings,'$.feishu') IS NULL
        AND json_extract(settings,'$.source_task') IS NULL",[flow],|r|r.get(0)).optional()?
        .context("Question unavailable. Ask in plain text in this conversation.")
}

pub(super) async fn ask(
    State(app): State<Arc<App>>,
    Extension(bot): Extension<BotTurn>,
    Json(body): Json<Value>,
) -> ApiResult {
    let db = app.db.0.lock().unwrap();
    let space = interactive(&db, &bot.flow)?;
    let data = form(&db, space.as_deref(), &body)?;
    db.execute(
        "UPDATE bot_flows SET settings=json_set(settings,'$.review',json(?)) WHERE id=?",
        params![json!({"form":data}).to_string(), bot.flow],
    )
    .map_err(anyhow::Error::from)?;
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
    let questions = data["interaction"]["questions"]
        .as_array()
        .context("Expected questions")?;
    ensure!(!questions.is_empty(), "Expected questions");
    let title = data["prompt"]
        .as_str()
        .into_iter()
        .chain(
            questions
                .iter()
                .map(|q| string(&q["text"]))
                .collect::<Result<Vec<_>>>()?,
        )
        .collect::<Vec<_>>()
        .join(" · ");
    db.execute("INSERT INTO bot_items(id,flow,kind,text,data,pending,signature,project) VALUES(?,?,'ask',?,?,1,?,
            (SELECT sp.project_id FROM bot_flows f JOIN space_projects sp
            ON sp.project_id=json_extract(f.settings,'$.project') AND sp.space_id=json_extract(f.settings,'$.space')
            WHERE f.id=? AND coalesce(json_extract(f.settings,'$.host'),'')=''))",
        params![id,flow,title,data.to_string(),signature,flow])?;
    Ok(id)
}

// Keep a live provider RPC on its own turn. After a Core restart the stored
// question can instead resume the conversation like any other Bot question.
pub(super) async fn native(app: &App, flow: &str, method: &str, p: &Value) -> Result<Value> {
    use crate::agents::interaction;
    ensure!(
        !interaction::secret(method, p),
        "Use private settings for credentials"
    );
    let mut changes = app.bot_revision.subscribe();
    let id = {
        let mut db = app.db.0.lock().unwrap();
        let tx = db.transaction()?;
        interactive(&tx, flow)?;
        let id = insert(
            &tx,
            flow,
            &json!({"interaction":interaction::view(method,p)}),
            None,
        )?;
        tx.execute("UPDATE bot_flows SET state='waiting' WHERE id=?", [flow])?;
        tx.commit()?;
        id
    };
    app.bot_streams.finish(flow);
    jobs::changed(app);
    loop {
        let (pending, answer): (bool, Option<String>) = app.db.0.lock().unwrap().query_row(
            "SELECT pending,answer FROM bot_items WHERE id=?",
            [&id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if !pending {
            let reply = serde_json::from_str(&answer.context("Question cancelled")?)?;
            let decoded = interaction::decode(method, p, &reply)?;
            return crate::agents::response(method, p, &decoded);
        }
        changes.changed().await?;
    }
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
