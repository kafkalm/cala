use super::*;
use anyhow::Context;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NewTask {
    #[serde(default)]
    attachments: Vec<crate::attachments::Attachment>,
    topic_id: String,
    title: String,
    prompt: String,
    #[serde(flatten)]
    agent: AgentChoice,
}

pub(crate) use crate::task::agent_choice::AgentChoice;
pub(super) async fn task(
    State(app): State<Arc<App>>,
    operation: Option<axum::Extension<super::receipts::OperationId>>,
    Json(mut body): Json<NewTask>,
) -> ApiResult {
    let key = operation.as_ref().map(|op| op.0 .0.as_str());
    required(&body.title)?;
    crate::attachments::attach(&app.data, &mut body.prompt, &body.attachments)?;
    required(&body.prompt)?;
    let default = app.db.topic_agent(&body.topic_id)?;
    let tree = app.db.topics().worktree(&body.topic_id, &app.data)?;
    let spec = body.agent.spec(
        &default,
        &body.topic_id,
        &body.title,
        &body.prompt,
        tree.as_deref(),
    )?;
    verify_account(&app, spec.provider_id, spec.agent)?;
    validate_effort(
        &app,
        spec.agent,
        spec.provider_id,
        spec.model,
        spec.reasoning_effort,
    )
    .await?;
    Ok(Json(json!(app.db.tasks().create(&spec, key)?)))
}
pub(super) async fn config(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    Ok(Json(app.db.tasks().configuration(&id, None)?))
}
pub(super) async fn set_config(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(config): Json<crate::task::config::Config>,
) -> ApiResult {
    config.validate()?;
    validate_effort(
        &app,
        &config.agent,
        config.provider_id.as_deref(),
        config.model.as_deref(),
        config.reasoning_effort.as_deref(),
    )
    .await?;
    verify_account(&app, config.provider_id.as_deref(), &config.agent)?;
    Ok(Json(
        app.db
            .tasks()
            .configuration(&id, Some(config))
            .map_err(|e| ApiError(StatusCode::CONFLICT, e.to_string()))?,
    ))
}
fn verify_account(app: &App, provider: Option<&str>, agent: &str) -> Result<(), ApiError> {
    // Gateway connections use their own authorization at launch. Only native
    // Codex profiles require a CLI credential file at selection time.
    let Some(account) = provider
        .and_then(crate::model_providers::codex_account)
        .filter(|_| agent == "codex")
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
    if !exists
        || crate::agents::accounts::home(app, account)
            .is_some_and(|h| !std::path::Path::new(&h).join("auth.json").is_file())
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Unknown account or sign-in required".into(),
        ));
    }
    Ok(())
}
pub(super) async fn agents() -> Json<Value> {
    let agents = crate::agents::AgentKind::ALL.map(|agent| {
        json!({"id":agent.name(), "defaults":{"permission_mode":agent.default_mode()}, "capabilities":agent.capabilities()})
    });
    Json(json!({"agents":agents}))
}

pub(super) async fn get_task(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    app.db.task_detail(&id).map(Json).map_err(task_query_error)
}
fn task_query_error(err: anyhow::Error) -> ApiError {
    if matches!(
        err.downcast_ref::<rusqlite::Error>(),
        Some(rusqlite::Error::QueryReturnedNoRows)
    ) {
        ApiError(StatusCode::NOT_FOUND, "Task not found".into())
    } else {
        peers::internal(err)
    }
}
pub(super) async fn compact_state(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
) -> ApiResult {
    let sessions = app.sessions.lock().unwrap();
    crate::task::compact::view(&app.db.0.lock().unwrap(), &id, sessions.contains_key(&id))
        .map(Json)
        .map_err(task_query_error)
}
pub(super) async fn compact(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: axum::http::HeaderMap,
) -> ApiResult {
    let key = super::receipts::key(&headers)?;
    let sessions = app.sessions.lock().unwrap();
    let sender = sessions.get(&id);
    let c = app.db.0.lock().unwrap();
    let state = crate::task::compact::view(&c, &id, sender.is_some()).map_err(task_query_error)?;
    if let Some(reason) = state["reason"].as_str() {
        return Err(ApiError(StatusCode::CONFLICT, reason.into()));
    }
    let slot = sender
        .unwrap()
        .try_reserve()
        .map_err(|_| ApiError(StatusCode::CONFLICT, "session_busy".into()))?;
    let op = json!({"id":key,"status":"running","error":null});
    crate::task::compact::record(&c, &id, &op)?;
    slot.send(crate::runtime::Control {
        action: Action::Compact(key),
        reply: None,
    });
    Ok(Json(op))
}
pub(super) async fn start(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    Ok(Json(launch(app, id, None)?))
}
#[derive(Deserialize)]
pub(super) struct Reply {
    #[serde(default)]
    expected_idle: bool,
    #[serde(default)]
    attachments: Vec<crate::attachments::Attachment>,
    prompt: String,
}
pub(super) async fn reply(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(mut body): Json<Reply>,
) -> ApiResult {
    crate::attachments::attach(&app.data, &mut body.prompt, &body.attachments)?;
    required(&body.prompt)?;
    let task = app.db.tasks().get_task(&id)?;
    if matches!(
        task.status.as_str(),
        "running" | "waiting_for_approval" | "needs_input"
    ) {
        if body.expected_idle {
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
                    expected: None,
                },
            )
            .await?,
        ))
    } else {
        Ok(Json(launch(app, id, Some(body.prompt))?))
    }
}
#[derive(Deserialize)]
pub(super) struct Steer {
    #[serde(default)]
    attachments: Vec<crate::attachments::Attachment>,
    prompt: String,
    expected_turn_id: String,
}
pub(super) async fn steer(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(mut body): Json<Steer>,
) -> ApiResult {
    crate::attachments::attach(&app.data, &mut body.prompt, &body.attachments)?;
    required(&body.prompt)?;
    required(&body.expected_turn_id)?;
    Ok(Json(
        command(
            &app,
            &id,
            Action::Steer {
                prompt: body.prompt,
                expected: Some(body.expected_turn_id),
            },
        )
        .await?,
    ))
}
pub(super) async fn resume(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    Ok(Json(crate::commands::resume_interrupted(app, id)?))
}
pub(super) async fn interrupt(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    Ok(Json(command(&app, &id, Action::Interrupt).await?))
}
pub(super) async fn requests(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    Ok(Json(json!({"requests":app.db.tasks().requests(&id)?})))
}
#[derive(Deserialize)]
pub(super) struct Respond {
    response: Value,
}
pub(super) async fn respond(
    State(app): State<Arc<App>>,
    Path((id, request)): Path<(String, String)>,
    Json(body): Json<Respond>,
) -> ApiResult {
    Ok(Json(
        command(
            &app,
            &id,
            Action::Respond {
                request,
                response: body.response,
            },
        )
        .await?,
    ))
}

#[derive(Deserialize)]
pub(super) struct SwitchQuery {
    request_id: String,
}

pub(super) async fn switch_status(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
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
    Path(id): Path<String>,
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
    pub after: Option<i64>,
    pub limit: Option<usize>,
}
pub(super) async fn history(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Query(page): Query<HistoryPage>,
) -> ApiResult {
    Ok(Json(app.db.tasks().history(
        &id,
        page.after.unwrap_or(0),
        page.limit.unwrap_or(30),
    )?))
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
    if let Some(s) = crate::subscriptions::pool(&id) {
        let catalog = match s
            .route(provider)
            .context("Unsupported subscription pairing")?
        {
            crate::subscriptions::Route::Gateway(adapter) => {
                (adapter.models)(&app, provider).await?
            }
            crate::subscriptions::Route::Native => {
                crate::agents::accounts::first_available(&app, s.id, None, None)
                    .await?
                    .1
            }
        };
        return Ok(Json(catalog));
    }
    if !crate::model_providers::native(&id) {
        let service = crate::model_providers::Service::load(&app, &id, provider)?;
        return Ok(Json(
            service
                .models(provider, &app.data, &id)
                .await
                .map_err(|e| ApiError(StatusCode::BAD_GATEWAY, e.to_string()))?,
        ));
    }
    let env = if let Some((source, account)) = crate::subscriptions::pinned(&id) {
        (source.env)(&app, account)
    } else {
        Vec::new()
    };
    if let Some((source, account)) = crate::subscriptions::pinned(&id) {
        if let Some(crate::subscriptions::Route::Gateway(adapter)) = source.route(provider) {
            let mut catalog = (adapter.account_models)(&app, account, provider)
                .await
                .map_err(|e| ApiError(StatusCode::BAD_GATEWAY, e.to_string()))?;
            for m in catalog["models"].as_array_mut().into_iter().flatten() {
                let id = m["id"].as_str().unwrap_or_default();
                m["id"] = if matches!(
                    provider,
                    crate::agents::AgentKind::Pi | crate::agents::AgentKind::OpenCode
                ) {
                    json!(format!("cala/{id}"))
                } else if provider == crate::agents::AgentKind::Claude {
                    json!(id)
                } else {
                    json!(json!(["cala", id]).to_string())
                };
            }
            return Ok(Json(catalog));
        }
    }
    let catalog = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        crate::agents::models::list_with_env(provider, &app.codex, &app.data, &env, false),
    )
    .await;
    let catalog = catalog
        .map_err(|_| {
            ApiError(
                StatusCode::GATEWAY_TIMEOUT,
                "Model discovery timed out".into(),
            )
        })?
        .map_err(|e| {
            ApiError(
                StatusCode::SERVICE_UNAVAILABLE,
                format!("Model discovery unavailable: {e}"),
            )
        })?;
    Ok(Json(catalog))
}

pub(super) async fn validate_effort(
    app: &Arc<App>,
    agent: &str,
    provider_id: Option<&str>,
    model: Option<&str>,
    effort: Option<&str>,
) -> Result<(), ApiError> {
    let Some(effort) = effort else { return Ok(()) };
    let Json(catalog) = models(
        State(app.clone()),
        Path(agent.to_owned()),
        Query(ModelQuery {
            provider_id: provider_id.map(str::to_owned),
        }),
    )
    .await?;
    let supported = catalog["models"]
        .as_array()
        .and_then(|models| {
            models.iter().find(|entry| {
                entry["id"].as_str() == model
                    || (model.is_some() && entry["resolved_model"].as_str() == model)
            })
        })
        .and_then(|entry| entry["reasoning_efforts"].as_array())
        .is_some_and(|levels| levels.iter().any(|level| level.as_str() == Some(effort)));
    if !supported {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "This model does not support the selected reasoning effort".into(),
        ));
    }
    Ok(())
}
pub(super) async fn validate_choice(app: &Arc<App>, choice: &AgentChoice) -> Result<(), ApiError> {
    validate_effort(
        app,
        choice.agent.as_deref().unwrap_or("codex"),
        choice.provider_id.as_deref(),
        choice.model.as_ref().and_then(|m| m.as_deref()),
        choice.reasoning_effort.as_deref(),
    )
    .await
}
