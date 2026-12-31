use super::collaboration::TaskPath;
use super::*;
use crate::task::{agent_choice::optional_selection, config::Config};
#[derive(Deserialize)]
// The flattened SessionChoice rejects unknown fields after consuming both roles.
pub(super) struct NewTask {
    #[serde(default)]
    attachments: Vec<crate::attachments::Attachment>,
    #[serde(default)]
    references: Vec<crate::task::references::MessageReference>,
    #[serde(default)]
    collaborate: bool,
    #[serde(default)]
    child: bool,
    parent_task_id: Option<String>,
    base_branch: Option<String>,
    fork_from: Option<String>,
    fork_at: Option<i64>,
    topic_id: String,
    title: String,
    #[serde(default)]
    prompt: String,
    #[serde(flatten)]
    choice: SessionChoice,
}

pub(crate) use crate::task::agent_choice::{AgentChoice, SessionChoice};
pub(super) async fn task(
    State(app): State<Arc<App>>,
    operation: Option<axum::Extension<super::receipts::OperationId>>,
    session: Option<axum::Extension<crate::agent_cli::Identity>>,
    Json(mut body): Json<NewTask>,
) -> ApiResult {
    body.choice.check_session(session.is_some())?;
    let key = operation.as_ref().map(|op| op.0 .0.as_str());
    required(&body.title)?;
    crate::task::references::validate(&body.references)?;
    crate::attachments::attach(&app.data, &mut body.prompt, &body.attachments)?;
    if body.references.is_empty() {
        required(&body.prompt)?;
    }
    if body.fork_at.is_some() && body.fork_from.is_none() {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Missing fork source".into(),
        ));
    }
    let default = app.db.topic_agent(&body.topic_id)?;
    let caller = session.as_ref().map(|s| s.0.task.as_str());
    let parent = if body.child || body.parent_task_id.is_some() {
        let reference = body.parent_task_id.as_deref().or(caller).ok_or_else(|| {
            ApiError(
                StatusCode::BAD_REQUEST,
                "Outside a session, specify --parent TASK".into(),
            )
        })?;
        let parent = super::collaboration::resolve(&app, reference)?;
        if body.collaborate
            || caller.is_some_and(|id| id != parent)
            || body.fork_from.as_ref().is_some_and(|id| *id != parent)
            || app.db.tasks().get_task(&parent)?.topic_id != body.topic_id
        {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Use a single parent in the same Topic for a child session".into(),
            ));
        }
        Some(parent)
    } else {
        None
    };
    let point = body
        .fork_from
        .as_deref()
        .map(|p| {
            crate::task::fork::Fork::capture(
                &app.db.0.lock().unwrap(),
                &body.topic_id,
                p,
                body.fork_at,
                caller,
            )
        })
        .transpose()?;
    let mut forks = if point.is_some() || body.base_branch.is_some() {
        let project: String = app
            .db
            .0
            .lock()
            .unwrap()
            .query_row(
                "SELECT project_id FROM topics WHERE id=?",
                [&body.topic_id],
                |r| r.get(0),
            )
            .map_err(anyhow::Error::from)?;
        Some(
            super::races::origin(
                &app,
                &project,
                Some(&body.topic_id),
                None,
                point.as_ref(),
                body.base_branch.as_deref(),
            )
            .await?
            .prepare(&uuid::Uuid::new_v4().to_string(), 1)
            .await?
            .0,
        )
    } else {
        None
    };
    let tree = match &forks {
        Some(f) => Some(f.trees[0].clone()),
        None => app.db.topics().worktree(&body.topic_id, &app.data)?,
    };
    let mut spec = body.choice.worker.spec(
        &default,
        &body.topic_id,
        &body.title,
        &body.prompt,
        tree.as_deref(),
    )?;
    // Copy the active setting once. A queued edit belongs to the parent's next turn.
    if spec.agent == "codex" && body.choice.worker.context_window.is_none() {
        if let Some(source) = &point {
            spec.context_window = source.source.session.context_window;
        } else if let Some(id) = &parent {
            spec.context_window = app.db.tasks().get_task(id)?.session.context_window;
        }
    }
    verify_account(&app, spec.provider_id, spec.agent)?;
    validate_selection(
        &app,
        spec.agent,
        spec.provider_id,
        spec.model,
        spec.reasoning_effort,
        spec.service_tier,
        ModelCheck::for_choice(spec.provider_id, spec.context_window),
    )
    .await?;
    if let Some(commander) = &body.choice.commander {
        validate_choice(&app, commander).await?;
    }
    let task = app.db.tasks().create_session_with_references(
        &spec,
        key,
        body.collaborate.then_some(&body.choice),
        parent.as_deref(),
        point.as_ref().zip(forks.as_ref().map(|f| f.base.as_str())),
        &body.references,
    )?;
    if let Some(f) = &mut forks {
        f.publish();
    }
    Ok(Json(json!(task)))
}
#[derive(Deserialize)]
pub(super) struct ResourceQuery {
    #[serde(default)]
    ports: bool,
}

pub(super) async fn resources(
    State(app): State<Arc<App>>,
    Query(query): Query<ResourceQuery>,
) -> ApiResult {
    let processes = app.processes.resources(query.ports).await?;
    let owners: std::collections::HashSet<_> = processes
        .iter()
        .filter_map(|row| row.owner.as_deref().filter(|id| !id.is_empty()))
        .collect();
    let mut sessions = serde_json::Map::new();
    if !owners.is_empty() {
        let db = app.db.0.lock().unwrap();
        let mut stmt = db.prepare_cached(
            "SELECT t.id,t.title,p.space_id,o.title FROM visible_tasks t JOIN topics o ON t.topic_id=o.id
             JOIN space_projects p ON o.project_id=p.project_id WHERE t.id IN (SELECT value FROM json_each(?))"
        ).map_err(anyhow::Error::from)?;
        let rows = stmt.query_map([json!(owners).to_string()], |row| {
            Ok((row.get::<_,String>(0)?, json!({
                "title": row.get::<_,String>(1)?, "space": row.get::<_,String>(2)?, "topic": row.get::<_,String>(3)?
            })))
        }).map_err(anyhow::Error::from)?;
        sessions = rows
            .collect::<rusqlite::Result<_>>()
            .map_err(anyhow::Error::from)?;
    }
    for (id, session) in &mut sessions {
        if let Some(info) = app.processes.retirement(id) {
            session["retirement"] = info;
        }
    }
    Ok(Json(json!({"processes":processes,"sessions":sessions})))
}

#[derive(Deserialize)]
pub(super) struct ResourceStop {
    owner: String,
    request: crate::processes::Stop,
}

pub(super) async fn stop_resource(
    State(app): State<Arc<App>>,
    Json(body): Json<ResourceStop>,
) -> ApiResult {
    let force = app
        .processes
        .stop(&body.owner, body.request)
        .await
        .map_err(|err| ApiError(StatusCode::CONFLICT, err.to_string()))?;
    Ok(Json(json!({"force":force})))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct DeleteQuery {
    cascade: bool,
    expected: Option<String>,
}

pub(super) async fn delete_session(
    State(app): State<Arc<App>>,
    TaskPath(id): TaskPath,
    Query(query): Query<DeleteQuery>,
) -> ApiResult {
    // Serialize with turn claims. Drop idle runtimes only after commit.
    let mut sessions = app.sessions.lock().unwrap();
    let targets = app
        .db
        .tasks()
        .delete_sessions(&id, query.cascade, query.expected.as_deref())
        .map_err(|e| ApiError(StatusCode::CONFLICT, e.to_string()))?;
    for target in &targets {
        sessions.remove(&target.id);
    }
    drop(sessions);
    super::bot::job_changed(&app);
    let mut result = json!({"deleted":true,"task_id":id});
    if query.cascade {
        result["sessions"] = json!(targets);
    }
    Ok(Json(result))
}

pub(super) async fn restore_session(
    State(app): State<Arc<App>>,
    Path(reference): Path<String>,
) -> ApiResult {
    let id = app.db.tasks().restore_session(&reference).map_err(|e| {
        if e.is::<rusqlite::Error>() {
            task_query_error(e)
        } else {
            ApiError(StatusCode::CONFLICT, e.to_string())
        }
    })?;
    super::bot::job_changed(&app);
    Ok(Json(json!({"task_id":id,"restored":true})))
}

pub(super) async fn processes(State(app): State<Arc<App>>, TaskPath(id): TaskPath) -> ApiResult {
    app.db.tasks().get_task(&id).map_err(task_query_error)?;
    Ok(Json(
        json!({"processes":app.processes.list(&id).await?,"retirement":app.processes.retirement(&id)}),
    ))
}

pub(super) async fn stop_process(
    State(app): State<Arc<App>>,
    TaskPath(id): TaskPath,
    Json(request): Json<crate::processes::Stop>,
) -> ApiResult {
    app.db.tasks().get_task(&id).map_err(task_query_error)?;
    let force = app
        .processes
        .stop(&id, request)
        .await
        .map_err(|err| ApiError(StatusCode::CONFLICT, err.to_string()))?;
    Ok(Json(json!({"force":force})))
}

pub(super) async fn config(State(app): State<Arc<App>>, TaskPath(id): TaskPath) -> ApiResult {
    Ok(Json(app.db.tasks().configuration(&id, None)?))
}
pub(super) async fn set_config(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(config): Json<Config>,
) -> ApiResult {
    save_config(&app, &id, config, None).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ModelPatch {
    provider_id: Option<String>,
    #[serde(default, deserialize_with = "optional_selection")]
    model: Option<Option<String>>,
    #[serde(default, deserialize_with = "optional_selection")]
    reasoning_effort: Option<Option<String>>,
    #[serde(default, deserialize_with = "optional_selection")]
    service_tier: Option<Option<String>>,
    #[serde(default, deserialize_with = "optional_selection")]
    context_window: Option<Option<u64>>,
}

pub(super) async fn patch_config(
    State(app): State<Arc<App>>,
    TaskPath(id): TaskPath,
    Json(patch): Json<ModelPatch>,
) -> ApiResult {
    if patch.provider_id.is_none()
        && patch.model.is_none()
        && patch.reasoning_effort.is_none()
        && patch.service_tier.is_none()
        && patch.context_window.is_none()
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Specify a provider, model, reasoning effort, service tier or context window".into(),
        ));
    }
    let task = app.db.tasks().get_task(&id)?;
    let previous = Config::selected(&task)?;
    let mut config = previous.clone();
    if let Some(provider) = patch.provider_id {
        if config.provider_id.as_ref() != Some(&provider) {
            config.provider_id = Some(provider);
            config.model = None;
            config.reasoning_effort = None;
            config.service_tier = None;
            config.context_window = None;
        }
    }
    if let Some(model) = patch.model {
        if model != config.model {
            config.reasoning_effort = None;
            config.service_tier = None;
        }
        config.model = model;
    } else if config.provider_id == previous.provider_id
        && config.model.is_none()
        && task.session.next_config.is_none()
        && (matches!(patch.reasoning_effort, Some(Some(_)))
            || matches!(patch.context_window, Some(Some(_))))
    {
        config.model = task
            .session
            .effective_config
            .as_ref()
            .and_then(|v| v["model"].as_str())
            .map(str::to_owned);
    }
    if let Some(window) = patch.context_window {
        config.context_window = window;
    }
    if let Some(tier) = patch.service_tier {
        config.service_tier = tier;
    }
    if let Some(effort) = patch.reasoning_effort {
        config.reasoning_effort = effort;
    }
    if config.reasoning_effort.is_some() && config.model.is_none() {
        let Json(catalog) = models(
            State(app.clone()),
            Path(config.agent.clone()),
            Query(ModelQuery {
                provider_id: config.provider_id.clone(),
            }),
        )
        .await?;
        config.model = catalog["models"]
            .as_array()
            .and_then(|entries| entries.iter().find(|entry| entry["is_default"] == true))
            .and_then(|entry| entry["id"].as_str())
            .map(str::to_owned);
        if config.model.is_none() {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "No default model found. Specify --model with --effort.".into(),
            ));
        }
    }
    save_config(&app, &id, config, Some(&previous)).await
}

pub(super) async fn save_config(
    app: &Arc<App>,
    id: &str,
    mut config: Config,
    expected: Option<&Config>,
) -> ApiResult {
    config.validate()?;
    // PUT may omit the existing connection. Check the same catalog the
    // session will use, including when the current provider is an API.
    if config.context_window.is_some() && config.provider_id.is_none() {
        let previous = Config::selected(&app.db.tasks().get_task(id)?)?;
        if config.agent == previous.agent {
            config.provider_id = previous.provider_id;
        }
    }
    verify_account(app, config.provider_id.as_deref(), &config.agent)?;
    validate_selection(
        app,
        &config.agent,
        config.provider_id.as_deref(),
        config.model.as_deref(),
        config.reasoning_effort.as_deref(),
        config.service_tier.as_deref(),
        if config.context_window.is_some() {
            ModelCheck::Window
        } else if expected.is_some() {
            ModelCheck::Model
        } else {
            ModelCheck::Options
        },
    )
    .await?;
    Ok(Json(
        app.db
            .tasks()
            .configuration_if(id, Some(config), expected)
            .map_err(|e| ApiError(StatusCode::CONFLICT, e.to_string()))?,
    ))
}
pub(super) fn verify_account(
    app: &App,
    provider: Option<&str>,
    agent: &str,
) -> Result<(), ApiError> {
    let Some((source, account)) = provider
        .and_then(crate::subscriptions::pinned)
        .filter(|(s, _)| s.native.name() == agent)
    else {
        return Ok(());
    };
    let exists: bool = app
        .db
        .0
        .lock()
        .unwrap()
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM subscription_accounts WHERE id=?)",
            [account],
            |r| r.get(0),
        )
        .map_err(anyhow::Error::from)?;
    if !exists || !(source.profile_ready)(app, account) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Unknown account or sign-in required".into(),
        ));
    }
    Ok(())
}
pub(super) async fn agents() -> Json<Value> {
    use crate::agents::{registry, stdio::Protocol, AgentKind};
    let agents:Vec<_> = AgentKind::all().into_iter().map(|agent| {
        let transport = match agent.protocol() {
            Protocol::Codex => "app-server",
            Protocol::Claude => "stream-json",
            Protocol::Acp => "acp",
        };
        json!({
            "id":agent.name(), "name":registry::display(agent),
            "source":registry::source(agent), "transport":transport,
            "defaults":{"permission_mode":agent.default_mode()}, "capabilities":agent.capabilities()
        })
    }).collect();
    Json(json!({"agents":agents}))
}

#[derive(Deserialize)]
pub(super) struct TaskQuery {
    #[serde(default)]
    delete_preview: bool,
    #[serde(default)]
    metrics: bool,
}
pub(super) async fn get_task(
    State(app): State<Arc<App>>,
    TaskPath(id): TaskPath,
    Query(query): Query<TaskQuery>,
) -> ApiResult {
    report(app, move |db| {
        if query.delete_preview {
            return db.tasks().delete_preview(&id);
        }
        if query.metrics {
            return db.task_metrics(&id);
        }
        let mut task = db.task_detail(&id)?;
        task["supports_passive_reads"] = true.into();
        Ok(task)
    })
    .await
    .map(Json)
    .map_err(task_query_error)
}
pub(super) fn task_query_error(err: anyhow::Error) -> ApiError {
    if matches!(
        err.downcast_ref::<rusqlite::Error>(),
        Some(rusqlite::Error::QueryReturnedNoRows)
    ) {
        ApiError(StatusCode::NOT_FOUND, "Task not found".into())
    } else {
        peers::internal(err)
    }
}
fn compact_view(
    app: &App,
    c: &rusqlite::Connection,
    id: &str,
    live: bool,
) -> Result<Value, ApiError> {
    let available = live
        || (cfg!(unix)
            && app.session_idle_secs > 0
            && crate::task::compact::can_resume(c, id, app.startup_event_id)?);
    crate::task::compact::view(c, id, available).map_err(task_query_error)
}

// Compatibility for older clients. Reading history never starts an Agent.
pub(super) async fn restore(State(app): State<Arc<App>>, TaskPath(id): TaskPath) -> ApiResult {
    app.db.tasks().get_task(&id)?;
    Ok(Json(Value::Bool(false)))
}

pub(super) async fn compact_state(
    State(app): State<Arc<App>>,
    TaskPath(id): TaskPath,
) -> ApiResult {
    let sessions = app.sessions.lock().unwrap();
    let c = app.db.0.lock().unwrap();
    compact_view(&app, &c, &id, sessions.contains_key(&id)).map(Json)
}
pub(super) async fn compact(
    State(app): State<Arc<App>>,
    TaskPath(id): TaskPath,
    headers: axum::http::HeaderMap,
) -> ApiResult {
    begin_compact(app, id, super::receipts::key(&headers)?)
}

fn begin_compact(app: Arc<App>, id: String, key: String) -> ApiResult {
    let mut sessions = app.sessions.lock().unwrap();
    if *app.shutdown.borrow() {
        return Err(ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "Host is shutting down".into(),
        ));
    }
    let c = app.db.0.lock().unwrap();
    app.processes
        .check_closing(&id)
        .map_err(|e| ApiError(StatusCode::SERVICE_UNAVAILABLE, e.to_string()))?;
    let sender = sessions.get(&id);
    let state = compact_view(&app, &c, &id, sender.is_some())?;
    if let Some(reason) = state["reason"].as_str() {
        return Err(ApiError(StatusCode::CONFLICT, reason.into()));
    }
    let op = json!({"id":key,"status":"running","error":null});
    let control = crate::runtime::Control {
        action: Action::Compact(key),
        reply: None,
    };
    if let Some(sender) = sender {
        let slot = sender
            .try_reserve()
            .map_err(|_| ApiError(StatusCode::CONFLICT, "session_busy".into()))?;
        crate::task::compact::record(&c, &id, &op)?;
        slot.send(control);
    } else {
        let work = crate::task::repository::Repository::resume_on(&c, &id)?;
        crate::task::compact::record(&c, &id, &op)?;
        drop(c);
        crate::commands::spawn_session(&app, &mut sessions, &id, work, Value::Null)
            .try_send(control)
            .map_err(|_| ApiError(StatusCode::CONFLICT, "session_offline".into()))?;
    }
    Ok(Json(op))
}
pub(super) async fn start(State(app): State<Arc<App>>, TaskPath(id): TaskPath) -> ApiResult {
    Ok(Json(launch(app, id, None)?))
}
#[derive(Deserialize)]
pub(super) struct Reply {
    #[serde(default)]
    expected_idle: bool,
    #[serde(default)]
    attachments: Vec<crate::attachments::Attachment>,
    #[serde(default)]
    references: Vec<crate::task::references::MessageReference>,
    #[serde(default)]
    prompt: String,
}
pub(super) async fn reply(
    State(app): State<Arc<App>>,
    TaskPath(id): TaskPath,
    operation: Option<axum::Extension<super::receipts::OperationId>>,
    Json(mut body): Json<Reply>,
) -> ApiResult {
    crate::task::references::validate(&body.references)?;
    crate::attachments::attach(&app.data, &mut body.prompt, &body.attachments)?;
    if body.references.is_empty() {
        required(&body.prompt)?;
    }
    let operation = operation.map(|axum::Extension(op)| op.0);
    let (task, start) = app.db.tasks().reply_target(&id)?;
    let start = || start.ok_or_else(|| ApiError(StatusCode::CONFLICT, "No session turn".into()));
    let prompt = body.prompt.trim();
    if matches!(
        task.status.as_str(),
        "running" | "waiting_for_approval" | "needs_input"
    ) {
        if body.expected_idle
            || (body.references.is_empty() && matches!(prompt, "/clear" | "/compact"))
        {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Task is still active".into(),
            ));
        }
        let start = start()?;
        let mut receipt = command(
            &app,
            &id,
            Action::Steer {
                prompt: body.prompt,
                references: body.references,
                expected: task.session.active_turn_id,
                operation,
            },
        )
        .await?;
        receipt["start"] = start.into();
        receipt["id"] = id.into();
        Ok(Json(receipt))
    } else if body.references.is_empty() && prompt == "/clear" {
        Ok(Json(command(&app, &id, Action::Clear).await?))
    } else if body.references.is_empty() && prompt == "/compact" {
        let Json(op) = begin_compact(app, id.clone(), uuid::Uuid::new_v4().to_string())?;
        Ok(Json(
            json!({"id":id,"task_id":id,"status":"compacting","operation":op}),
        ))
    } else {
        // Serialize import and claim with the same owner as the next turn.
        // Explicit configuration changes retain the handoff path.
        if let Some(thread) = task.session.native_session_id.as_ref().filter(|_| {
            task.session.next_config.is_none()
                && task.session.next_account.is_none()
                && task.race_state.as_deref() != Some("inactive")
                && matches!(task.session.agent.as_str(), "codex" | "claude" | "pi")
        }) {
            let request = crate::task::repository::Continuation {
                prompt: body.prompt,
                references: body.references,
                operation,
                start: start()?,
                thread: thread.clone(),
                config: crate::task::config::Config::current(&task),
                account: task.session.account.clone(),
            };
            return Ok(Json(
                command(&app, &id, Action::Continue(Box::new(request))).await?,
            ));
        }
        Ok(Json(crate::commands::launch_with_references(
            app,
            id,
            Some(body.prompt),
            &body.references,
            operation.as_deref(),
        )?))
    }
}
#[derive(Deserialize)]
pub(super) struct Steer {
    #[serde(default)]
    attachments: Vec<crate::attachments::Attachment>,
    #[serde(default)]
    references: Vec<crate::task::references::MessageReference>,
    #[serde(default)]
    prompt: String,
    expected_turn_id: String,
}
pub(super) async fn steer(
    State(app): State<Arc<App>>,
    TaskPath(id): TaskPath,
    operation: Option<axum::Extension<super::receipts::OperationId>>,
    Json(mut body): Json<Steer>,
) -> ApiResult {
    crate::task::references::validate(&body.references)?;
    crate::attachments::attach(&app.data, &mut body.prompt, &body.attachments)?;
    if body.references.is_empty() {
        required(&body.prompt)?;
    }
    required(&body.expected_turn_id)?;
    if body.references.is_empty() && matches!(body.prompt.trim(), "/clear" | "/compact") {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Task is still active".into(),
        ));
    }
    Ok(Json(
        command(
            &app,
            &id,
            Action::Steer {
                prompt: body.prompt,
                references: body.references,
                expected: Some(body.expected_turn_id),
                operation: operation.map(|axum::Extension(op)| op.0),
            },
        )
        .await?,
    ))
}
pub(super) async fn resume(State(app): State<Arc<App>>, TaskPath(id): TaskPath) -> ApiResult {
    Ok(Json(crate::commands::resume_interrupted(app, id)?))
}
#[derive(Deserialize)]
pub(super) struct InterruptQuery {
    compact_id: Option<String>,
}
pub(super) async fn interrupt(
    State(app): State<Arc<App>>,
    TaskPath(id): TaskPath,
    Query(query): Query<InterruptQuery>,
) -> ApiResult {
    let action = query
        .compact_id
        .map_or(Action::Interrupt, Action::CancelCompact);
    Ok(Json(command(&app, &id, action).await?))
}
pub(super) async fn requests(State(app): State<Arc<App>>, TaskPath(id): TaskPath) -> ApiResult {
    Ok(Json(json!({"requests":app.db.tasks().requests(&id)?})))
}
#[derive(Deserialize)]
pub(super) struct Respond {
    response: Value,
}
pub(super) async fn respond(
    State(app): State<Arc<App>>,
    Path((id, request)): Path<(String, String)>,
    bot: Option<axum::Extension<bot::BotTurn>>,
    operation: Option<axum::Extension<super::receipts::OperationId>>,
    actor: Option<axum::Extension<mesh::Actor>>,
    Json(body): Json<Respond>,
) -> ApiResult {
    let id = super::collaboration::resolve(&app, &id)?;
    let flow = bot
        .map(|v| v.0.flow)
        .or_else(|| actor.and_then(|v| v.0.flow));
    if flow.is_some() {
        let pending = app.db.tasks().requests(&id)?;
        let public = pending.iter().any(|r| {
            r["id"] == request
                && r["status"] == "pending"
                && bot::public_question(&r["interaction"])
        });
        if !public || body.response["kind"] != "question" {
            return Err(ApiError(
                StatusCode::FORBIDDEN,
                "Only pending public questions can be delegated".into(),
            ));
        }
    }
    if let Some(receipt) =
        super::model_providers::answer_key(&app, &id, &request, &body.response).await?
    {
        return Ok(Json(receipt));
    }
    let result = command(
        &app,
        &id,
        Action::Respond {
            request: request.clone(),
            response: body.response,
        },
    )
    .await?;
    if let (Some(flow), Some(op)) = (flow, operation) {
        // A delegated reply is evidence of what the Bot did, not a new user preference.
        if let Err(e) = app.db.0.lock().unwrap().execute(
            "UPDATE bot_items SET data=json_set(data,'$.actor','bot','$.operation',?,'$.flow',?)
             WHERE task=? AND kind='request.answered' AND json_extract(data,'$.id')=?",
            rusqlite::params![op.0 .0, flow, id, request],
        ) {
            eprintln!("Delegated answer attribution: {e}");
        }
    }
    Ok(Json(result))
}

#[derive(Deserialize)]
pub(super) struct SwitchQuery {
    request_id: String,
}

pub(super) async fn switch_status(
    State(app): State<Arc<App>>,
    TaskPath(id): TaskPath,
    Query(query): Query<SwitchQuery>,
) -> ApiResult {
    app.db
        .tasks()
        .switch_status(&id, &query.request_id)
        .map_err(peers::internal)?
        .map(Json)
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "Switch not found".into()))
}

pub(super) async fn switch_agent(
    State(app): State<Arc<App>>,
    TaskPath(id): TaskPath,
    Json(change): Json<crate::task::handoff::Switch>,
) -> ApiResult {
    crate::agents::AgentKind::parse(&change.agent)?;
    verify_account(&app, change.provider_id.as_deref(), &change.agent)?;
    required(&change.request_id)?;
    if change.request_id.len() > 256 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "request_id too long".into(),
        ));
    }
    if let Some(model) = &change.model {
        required(model)?;
    }
    if let Some(prompt) = &change.prompt {
        required(prompt)?;
    }
    Ok(Json(crate::commands::switch_agent(&app, &id, change)?))
}
#[derive(Deserialize, Default)]
pub(crate) struct HistoryPage {
    #[serde(default)]
    pub turns: bool,
    pub q: Option<String>,
    pub after: Option<i64>,
    pub before: Option<i64>,
    pub limit: Option<usize>,
}
pub(super) async fn history(
    State(app): State<Arc<App>>,
    TaskPath(id): TaskPath,
    Query(page): Query<HistoryPage>,
) -> Result<Response, ApiError> {
    Ok(report(app, move |db| {
        let result = if let Some(q) = page.q {
            required(&q)?;
            db.find_messages(&id, &q)?
        } else {
            db.read_history(
                &id,
                page.after.unwrap_or(0),
                page.limit.unwrap_or(30),
                page.before,
                page.turns,
            )?
        };
        Ok(Json(result).into_response())
    })
    .await?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ModelQuery {
    provider_id: Option<String>,
}
pub(super) async fn models(
    State(app): State<Arc<App>>,
    Path(name): Path<String>,
    Query(query): Query<ModelQuery>,
) -> ApiResult {
    let provider = crate::agents::AgentKind::parse(&name)?;
    let id = query
        .provider_id
        .unwrap_or_else(|| format!("native-{name}"));
    crate::model_providers::validate(&app.db.0.lock().unwrap(), &id, &name)?;
    app.model_catalogs.get(&app, provider, id).await
}

pub(super) async fn validate_model_options(
    app: &Arc<App>,
    agent: &str,
    provider_id: Option<&str>,
    model: Option<&str>,
    effort: Option<&str>,
    tier: Option<&str>,
) -> Result<(), ApiError> {
    validate_selection(
        app,
        agent,
        provider_id,
        model,
        effort,
        tier,
        ModelCheck::Options,
    )
    .await
}

// A project default is resolved transactionally at creation. Only check
// a specific source here when the caller has actually selected one.
#[derive(PartialEq)]
pub(super) enum ModelCheck {
    Options,
    Model,
    Window,
}

impl ModelCheck {
    fn for_choice(provider: Option<&str>, window: Option<u64>) -> Self {
        if window.is_some() && provider.is_some() {
            Self::Window
        } else {
            Self::Options
        }
    }
}

pub(super) async fn validate_selection(
    app: &Arc<App>,
    agent: &str,
    provider_id: Option<&str>,
    model: Option<&str>,
    effort: Option<&str>,
    tier: Option<&str>,
    check: ModelCheck,
) -> Result<(), ApiError> {
    if check != ModelCheck::Window && effort.is_none() && tier.is_none() {
        if check == ModelCheck::Options || model.is_none() {
            return Ok(());
        }
        // Custom endpoints can accept manually entered IDs outside their catalog.
        if let Some(id) = provider_id.filter(|id| !crate::model_providers::native(id)) {
            let adapter: String = app
                .db
                .0
                .lock()
                .unwrap()
                .query_row(
                    "SELECT adapter FROM model_connections WHERE id=?",
                    [id],
                    |r| r.get(0),
                )
                .map_err(anyhow::Error::from)?;
            if crate::model_providers::custom_protocol(&adapter).is_some() {
                return Ok(());
            }
        }
    }
    let Json(catalog) = models(
        State(app.clone()),
        Path(agent.to_owned()),
        Query(ModelQuery {
            provider_id: provider_id.map(str::to_owned),
        }),
    )
    .await?;
    let entry = catalog["models"].as_array().and_then(|models| {
        models.iter().find(|entry| {
            (model.is_none() && entry["is_default"] == true)
                || entry["id"].as_str() == model
                || (model.is_some() && entry["resolved_model"].as_str() == model)
        })
    });
    if check == ModelCheck::Window {
        let supports = |record: &Value| record["context_options"]["raw"].as_u64().is_some();
        let available = entry.is_some_and(|m| {
            supports(m)
                || m["accounts"].as_array().is_some_and(|offers| {
                    offers
                        .iter()
                        .filter(|a| crate::agents::accounts::supports_options(a, effort, tier))
                        .all(supports)
                })
        });
        if !available {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Unknown context window. Select a supported Codex model or use Auto.".into(),
            ));
        }
    }
    if check == ModelCheck::Model
        && model.is_some()
        && entry.is_none()
        && catalog["models"].as_array().is_some_and(|m| !m.is_empty())
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            format!(
                "Unknown model for {agent}. Check cala agent models {agent} --provider {}",
                provider_id.unwrap_or_default()
            ),
        ));
    }
    if effort.is_none() && tier.is_none() {
        return Ok(());
    }
    let supported =
        entry.is_some_and(|entry| crate::agents::accounts::supports_options(entry, effort, tier));
    if !supported {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            if tier.is_some() {
                "No source supports this model, reasoning effort and speed"
            } else {
                "This model does not support the selected reasoning effort"
            }
            .into(),
        ));
    }
    Ok(())
}
pub(super) async fn validate_session(
    app: &Arc<App>,
    choice: &SessionChoice,
) -> Result<(), ApiError> {
    validate_choice(app, &choice.worker).await?;
    if let Some(commander) = &choice.commander {
        validate_choice(app, commander).await?;
    }
    Ok(())
}
pub(super) async fn validate_choice(app: &Arc<App>, choice: &AgentChoice) -> Result<(), ApiError> {
    validate_selection(
        app,
        choice.agent.as_deref().unwrap_or("codex"),
        choice.provider_id.as_deref(),
        choice.model.as_ref().and_then(|m| m.as_deref()),
        choice.reasoning_effort.as_deref(),
        choice.service_tier.as_deref(),
        ModelCheck::for_choice(
            choice.provider_id.as_deref(),
            choice.context_window.flatten(),
        ),
    )
    .await
}

#[test]
fn parse_tasks_choices() {
    let mut body = json!({"topic_id":"t","title":"T","prompt":"P","agent":"codex","commander":{"agent":"claude"}});
    let parse = |body: &Value| serde_json::from_value::<NewTask>(body.clone()).unwrap();
    assert!(!parse(&body).child);
    body["child"] = true.into();
    assert!(parse(&body).child);
    body["unknown"] = true.into();
    assert!(serde_json::from_value::<NewTask>(body).is_err());
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Retention {
    trash_days: u32,
}

pub(super) async fn retention(State(app): State<Arc<App>>) -> ApiResult {
    let c = app.db.0.lock().unwrap();
    let days: u32 = c
        .query_row("SELECT trash_days FROM session_retention", [], |r| r.get(0))
        .map_err(anyhow::Error::from)?;
    let sessions = c
        .prepare(
            "SELECT t.id,t.title,o.title,d.deleted_at FROM recoverable_sessions d
        JOIN tasks t ON t.id=d.task_id JOIN topics o ON o.id=t.topic_id
        ORDER BY d.deleted_at DESC,t.rowid ASC",
        )
        .map_err(anyhow::Error::from)?
        .query_map([], |r| {
            Ok(
                json!({"id":r.get::<_,String>(0)?,"title":r.get::<_,String>(1)?,
            "topic":r.get::<_,String>(2)?,"deleted_at":r.get::<_,i64>(3)?}),
            )
        })
        .map_err(anyhow::Error::from)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(anyhow::Error::from)?;
    Ok(Json(
        json!({"trash_days":days,"trashed":sessions.len(),"sessions":sessions}),
    ))
}

pub(super) async fn save_retention(
    State(app): State<Arc<App>>,
    Json(body): Json<Retention>,
) -> ApiResult {
    if !(1..=3650).contains(&body.trash_days) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Use 1–3650 days".into()));
    }
    app.db
        .0
        .lock()
        .unwrap()
        .execute(
            "UPDATE session_retention SET trash_days=?",
            [body.trash_days],
        )
        .map_err(anyhow::Error::from)?;
    app.compress_sessions.notify_one();
    retention(State(app)).await
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Purge {
    TaskId(String),
    All(bool),
}

pub(super) async fn purge(State(app): State<Arc<App>>, Json(body): Json<Purge>) -> ApiResult {
    let reference = match &body {
        Purge::All(true) => None,
        Purge::TaskId(id) => Some(id.as_str()),
        Purge::All(false) => {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Specify task_id or all=true".into(),
            ))
        }
    };
    let n = app
        .db
        .tasks()
        .purge_trash(reference)
        .map_err(|e| ApiError(StatusCode::CONFLICT, e.to_string()))?;
    app.compress_sessions.notify_one();
    Ok(Json(json!({"queued":n})))
}
