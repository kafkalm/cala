//! A frontend call waits inside the current Agent turn. Its originating window
//! executes the operation and returns a verified, replayable receipt.
mod tools;
use super::*;
use axum::extract::Path;
use serde::{Deserialize, Serialize};
pub(crate) use tools::Frontend;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ContextData {
    id: Uuid,
    #[serde(default, rename = "origin")]
    _origin: Option<String>,
    #[serde(default, rename = "order")]
    _order: Option<u64>,
    #[serde(default)]
    view: Option<String>,
    #[serde(default)]
    views: Vec<String>,
    #[serde(default, rename = "topic")]
    _topic: Option<String>,
    #[serde(default, rename = "task")]
    _task: Option<String>,
    #[serde(default)]
    settings: std::collections::BTreeMap<String, Setting>,
    #[serde(default)]
    connections: Vec<String>,
    #[serde(default)]
    agent_selection: bool,
    #[serde(default)]
    reveal: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Setting {
    current: Value,
    options: Vec<Value>,
}

pub(super) fn validate_context(value: &Value) -> Result<()> {
    if value.is_null() {
        return Ok(());
    }
    let c: ContextData = serde_json::from_value(value.clone())?;
    ensure!(
        value.to_string().len() <= 8192
            && c.id.to_string() == value["id"]
            && c.view.as_ref().is_none_or(|s| s.len() <= 80),
        "Invalid client context"
    );
    for setting in c.settings.values() {
        ensure!(
            setting.options.contains(&setting.current)
                && setting
                    .options
                    .iter()
                    .all(|v| v.is_string() || v.is_number() || v.is_boolean()),
            "Expected current value and available setting choices"
        );
    }
    Ok(())
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Effect {
    Get {
        key: String,
    },
    BotAgent {
        agent: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        provider_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reasoning_effort: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        service_tier: Option<String>,
    },
    Set {
        key: String,
        value: Value,
    },
    Navigate {
        view: String,
        project: Option<String>,
    },
    Reveal {
        project: Option<String>,
        topic: Option<String>,
        task: Option<String>,
        request: Option<String>,
    },
    Connect {
        service: String,
        account: Option<String>,
        draft: Option<String>,
    },
}

fn save(
    db: &Connection,
    data: &std::path::Path,
    flow: &str,
    id: &str,
    mut action: Effect,
    client: &ContextData,
) -> Result<()> {
    if let Effect::Connect {
        service,
        account,
        draft,
    } = &mut action
    {
        ensure!(
            matches!(service.as_str(), "feishu" | "lark" | "slack"),
            "Unknown service"
        );
        if draft.is_some() {
            ensure!(
                draft.as_deref() == Some("new") && account.is_none(),
                "Expected draft=new or an existing account"
            );
            *draft = Some(if service == "lark" {
                format!("lark-{}", uuid())
            } else {
                uuid()
            })
        }
        if draft.is_none() {
            let first = if service == "lark" { "lark" } else { "default" };
            if service == "lark" && account.as_deref() == Some("default") {
                *account = None;
            }
            let id = account.get_or_insert_with(|| first.into());
            // The initial default row exists before the user has ever scanned.
            // Keep that scan cancellable like the one in Connections.
            if id == first {
                if service != "slack" && !crate::connectors::feishu::Worker::configured(data, id) {
                    *draft = account.take();
                } else if service == "slack" && !crate::connectors::slack::Worker::configured(data)
                {
                    // Settings stores Slack accounts under UUIDs. Reuse a sole
                    // installation without asking for its tokens again.
                    match crate::connectors::slack::Worker::accounts(data)?.as_slice() {
                        [] => {
                            *account = None;
                            *draft = Some(uuid());
                        }
                        [(only, _)] => *account = Some(only.clone()),
                        _ => bail!(
                            "Choose a Slack account from the connection catalog or use draft=new"
                        ),
                    }
                }
            }
        }
    }
    let (summary, target) = match &mut action {
        Effect::Get { .. } => bail!("Read-only setting"),
        Effect::Reveal {
            project,
            topic,
            task,
            request,
        } => {
            ensure!(client.reveal, "Client cannot reveal objects");
            ensure!(
                [project.is_some(), topic.is_some(), task.is_some()]
                    .into_iter()
                    .filter(|x| *x)
                    .count()
                    == 1,
                "Supply one project, topic or task ID"
            );
            let mut ctx =
                json!({"projectId":project,"topicId":topic,"taskId":task,"requestId":request});
            ctx.as_object_mut().unwrap().retain(|_, v| !v.is_null());
            let (label, target) = surface::resolve_target(db, "ObjectLink", &ctx)?;
            *project = target["projectId"].as_str().map(str::to_owned);
            *topic = target["topicId"].as_str().map(str::to_owned);
            (label, project.as_deref())
        }
        Effect::BotAgent {
            agent,
            provider_id,
            model,
            ..
        } => {
            ensure!(
                client.agent_selection,
                "Client does not support agent selection"
            );
            let kind = crate::agents::AgentKind::parse(agent)?;
            ensure!(kind.executables_installed(), "Agent is unavailable");
            if let Some(provider) = provider_id {
                crate::model_providers::validate(db, provider, agent)?;
            }
            (
                format!("{agent} · {}", model.as_deref().unwrap_or("default")),
                None,
            )
        }
        Effect::Set { key, value } => {
            let option = client.settings.get(key).context("Unknown client setting")?;
            ensure!(
                option.options.contains(value),
                "Unsupported value for {key}. Choices: {}",
                json!(option.options)
            );
            (format!("{key} · {} → {value}", option.current), None)
        }
        Effect::Navigate { view, project } => {
            ensure!(
                client.views.contains(view),
                "Client does not support this view"
            );
            if matches!(
                view.as_str(),
                "radar" | "project_settings" | "project_agent" | "project_radar" | "new_topic"
            ) {
                ensure!(project.is_some(), "A project is required");
            }
            if let Some(project) = project {
                let name: String = db.query_row(
                    "SELECT name FROM projects WHERE id=?",
                    [project.as_str()],
                    |r| r.get(0),
                )?;
                (format!("{name} · {view}"), Some(project.as_str()))
            } else {
                (view.clone(), None)
            }
        }
        Effect::Connect {
            service,
            account,
            draft,
        } => {
            ensure!(
                client.connections.contains(service) && !(draft.is_some() && account.is_some()),
                "Invalid connection"
            );
            if let Some(id) = draft.as_deref().or(account.as_deref()) {
                if service == "slack" {
                    ensure!(
                        id == "default" || Uuid::parse_str(id).is_ok(),
                        "Invalid account"
                    );
                } else {
                    crate::connectors::feishu::draft_account(id)?;
                    ensure!(
                        crate::connectors::feishu::brand(id) == service,
                        "Account belongs to another service"
                    );
                }
            }
            (service.clone(), None)
        }
    };
    let target = target.map(str::to_owned);
    let payload = serde_json::to_string(&action)?;
    db.execute(
        "INSERT INTO bot_items(id,flow,kind,text,data,project,topic,task,pending)
        VALUES(?1,?2,'client',?3,?4,?5,json_extract(?4,'$.topic'),json_extract(?4,'$.task'),1)",
        params![id, flow, summary, payload, target],
    )?;
    Ok(())
}

pub(super) fn interrupt(db: &Connection, flow: &str) -> Result<()> {
    db.execute(
        "UPDATE bot_items SET pending=0,answer=json_object('id',id,'flow',flow,'status','interrupted')
         WHERE flow=? AND pending AND kind='client'",
        [flow],
    )?;
    Ok(())
}

#[derive(Deserialize)]
pub(super) struct Window {
    client_id: Uuid,
    #[serde(default)]
    wait: bool,
}

fn queue(db: &Connection, client: Uuid) -> Result<Value> {
    let mut stmt = db.prepare(
        "SELECT b.id,b.flow,b.data,s.space_id,json_extract(f.settings,'$.client.origin'),
                json_extract(f.settings,'$.client.order')
         FROM bot_items b JOIN bot_flows f ON f.id=b.flow
         LEFT JOIN space_projects s ON s.project_id=b.project
         WHERE b.pending AND b.kind='client' AND json_extract(f.settings,'$.client.id')=?
         ORDER BY b.seq",
    )?;
    let mut rows = stmt.query([client.to_string()])?;
    let mut items = vec![];
    while let Some(r) = rows.next()? {
        items.push(json!({
            "space":r.get::<_,Option<String>>(3)?, "id":r.get::<_,String>(0)?,
            "flow":r.get::<_,String>(1)?, "effect":serde_json::from_str::<Value>(&r.get::<_,String>(2)?)?,
            "origin":r.get::<_,Option<String>>(4)?, "order":r.get::<_,Option<u64>>(5)?
        }));
    }
    let active:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM bot_flows WHERE state='running' AND json_extract(settings,'$.client.id')=?)",[client.to_string()],|r|r.get(0))?;
    Ok(json!({"items":items,"active":active}))
}

pub(super) async fn pending(State(app): State<Arc<App>>, Query(q): Query<Window>) -> ApiResult {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let changed = app.bot_updates.notified();
        let page = queue(&app.db.0.lock().unwrap(), q.client_id)?;
        if !q.wait
            || page["active"] != true
            || page["items"][0].is_object()
            || tokio::time::timeout_at(deadline, changed).await.is_err()
        {
            return Ok(Json(page));
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ResultBody {
    client_id: Uuid,
    status: String,
    actual: Option<Value>,
    error: Option<String>,
}

fn resolve(app: &App, id: &str, body: ResultBody) -> Result<Value> {
    let mut db = app.db.0.lock().unwrap();
    let tx = db.transaction()?;
    let (flow,raw,settings,pending,previous):(String,String,String,bool,Option<String>)=tx.query_row(
        "SELECT b.flow,b.data,f.settings,b.pending,b.answer FROM bot_items b JOIN bot_flows f ON f.id=b.flow
        WHERE b.kind='client' AND b.id=? AND json_extract(f.settings,'$.client.id')=?",
        params![id,body.client_id.to_string()],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?;
    if !pending {
        return Ok(serde_json::from_str(&previous.context("No receipt")?)?);
    }
    let mut context: Value = serde_json::from_str(&settings)?;
    let action: Effect = serde_json::from_str(&raw)?;
    let mut receipt = json!({"id":id,"flow":flow,"status":body.status});
    match body.status.as_str() {
        "applied" => match action {
            Effect::Get { .. } => bail!("Read-only setting"),
            Effect::BotAgent { .. } => {
                let mut selection = serde_json::to_value(&action)?;
                selection.as_object_mut().unwrap().remove("action");
                ensure!(
                    body.actual.as_ref() == Some(&selection),
                    "Bot agent selection mismatch"
                );
                receipt["actual"] = selection;
            }
            Effect::Set { key, value } => {
                ensure!(
                    body.actual.as_ref() == Some(&value),
                    "Setting did not take effect"
                );
                receipt["actual"] = value.clone();
                context["client"]["settings"][key]["current"] = value;
            }
            Effect::Reveal {
                project,
                topic,
                task,
                request,
            } => {
                let actual = body.actual.context("Missing destination")?;
                let expected =
                    json!({"project":project,"topic":topic,"task":task,"request":request});
                for key in ["project", "topic", "task", "request"] {
                    ensure!(actual[key] == expected[key], "Destination mismatch");
                }
                context["project"] = expected["project"].clone();
                context["host"] = Value::Null;
                context["space"] = tx
                    .query_row(
                        "SELECT space_id FROM space_projects WHERE project_id=?",
                        [project],
                        |r| r.get::<_, String>(0),
                    )?
                    .into();
                context["client"]["topic"] = expected["topic"].clone();
                context["client"]["task"] = expected["task"].clone();
                receipt["actual"] = expected;
            }
            Effect::Navigate { view, project } => {
                let actual = body.actual.context("Missing destination")?;
                ensure!(
                    actual["view"] == view && actual["project"] == json!(project),
                    "Destination mismatch"
                );
                context["client"]["view"] = view.into();
                receipt["actual"] = json!({"view":actual["view"],"project":project});
                if let Some(project) = project {
                    let space: String = tx.query_row(
                        "SELECT space_id FROM space_projects WHERE project_id=?",
                        [&project],
                        |r| r.get(0),
                    )?;
                    context["space"] = space.into();
                    context["project"] = project.into();
                    context["host"] = Value::Null;
                }
            }
            Effect::Connect {
                service,
                account,
                draft,
            } => {
                ensure!(
                    body.actual == Some(json!("connected")),
                    "Authorization incomplete"
                );
                let id = account.or(draft).context("Missing connection account")?;
                // Authorization can expire between the last UI poll and this receipt.
                let connected = match service.as_str() {
                    "feishu" | "lark" => app.feishu.status(&app.data, &id)?["phase"] == "connected",
                    "slack" => {
                        let dir = crate::connectors::slack::Worker::directory(&app.data, &id)?;
                        app.slack.status(&dir)?["ready"] == true
                    }
                    _ => false,
                };
                if connected {
                    receipt["actual"] = "connected".into();
                } else {
                    receipt["status"] = "failed".into();
                    receipt["error"] = format!("{service} authorization incomplete").into();
                }
            }
        },
        "failed" => {
            receipt["error"] = body
                .error
                .context("Missing failure reason")?
                .chars()
                .take(256)
                .collect::<String>()
                .into()
        }
        "cancelled" => {}
        _ => bail!("Unknown client result"),
    }
    tx.execute(
        "UPDATE bot_items SET pending=0,answer=? WHERE id=?",
        params![receipt.to_string(), id],
    )?;
    tx.execute(
        "UPDATE bot_flows SET token=CASE WHEN ? THEN NULL ELSE token END,settings=? WHERE id=?",
        params![body.status == "cancelled", context.to_string(), flow],
    )?;
    tx.commit()?;
    jobs::changed(app);
    Ok(receipt)
}

pub(super) async fn complete(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<ResultBody>,
) -> ApiResult {
    Ok(Json(resolve(&app, &id, body)?))
}
