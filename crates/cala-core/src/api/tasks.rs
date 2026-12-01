use super::*;
#[derive(Deserialize)]
pub(super) struct NewTask {
    #[serde(default)]
    attachments: Vec<crate::attachments::Attachment>,
    topic_id: String,
    title: String,
    prompt: String,
    #[serde(flatten)]
    agent: AgentChoice,
    #[serde(default)]
    worktree: Option<bool>,
    #[serde(default)]
    orchestrate: bool,
}

pub(crate) use crate::task::agent_choice::AgentChoice;
pub(super) async fn task(
    State(app): State<Arc<App>>,
    operation: Option<axum::Extension<super::receipts::OperationId>>,
    Json(mut body): Json<NewTask>,
) -> ApiResult {
    let key = operation.as_ref().map(|op| op.0 .0.as_str());
    required(&body.title)?;
    if let Some(account) = &body.agent.account {
        verify_account(&app, account)?;
    }
    crate::attachments::attach(&app.data, &mut body.prompt, &body.attachments)?;
    required(&body.prompt)?;
    if body.orchestrate {
        let config = app
            .db
            .projects()
            .topic_orchestrator(&body.topic_id)?
            .ok_or_else(|| {
                ApiError(
                    StatusCode::CONFLICT,
                    "Configure an orchestrator for this Project first".into(),
                )
            })?;
        let flow = super::orchestrations::Create {
            topic_id: body.topic_id,
            title: body.title,
            prompt: body.prompt,
            worktree: body.worktree,
            commander: AgentChoice {
                provider: Some(config.provider),
                model: config.model,
                ..Default::default()
            },
            worker: body.agent,
        }
        .persist(&app, key)?;
        return Ok(Json(json!(app
            .db
            .tasks()
            .get_task(flow["id"].as_str().unwrap())?)));
    }
    let default = app.db.topic_agent(&body.topic_id)?;
    let tree = app
        .db
        .topics()
        .worktree(&body.topic_id, body.worktree, &app.data)?;
    let spec = body.agent.spec(
        &default,
        &body.topic_id,
        &body.title,
        &body.prompt,
        tree.as_deref(),
    )?;
    Ok(Json(json!(app.db.tasks().create(&spec, key)?)))
}
pub(super) async fn config(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    Ok(Json(app.db.tasks().configuration(&id, None)?))
}
#[derive(Deserialize)]
pub(super) struct Selection {
    #[serde(
        default,
        deserialize_with = "crate::task::agent_choice::optional_selection"
    )]
    connection_id: Option<Option<String>>,
    #[serde(flatten)]
    config: crate::task::config::Config,
}
pub(super) async fn set_config(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(selection): Json<Selection>,
) -> ApiResult {
    let preserve_connection = selection.connection_id.is_none();
    let mut config = selection.config;
    config.connection_id = selection.connection_id.flatten();
    config.validate()?;
    if let Some(account) = &config.account {
        verify_account(&app, account)?;
    }
    Ok(Json(
        app.db
            .tasks()
            .configuration(&id, Some((config, preserve_connection)))
            .map_err(|e| ApiError(StatusCode::CONFLICT, e.to_string()))?,
    ))
}
fn verify_account(app: &App, account: &str) -> Result<(), ApiError> {
    let exists: bool = app
        .db
        .0
        .lock()
        .unwrap()
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM codex_accounts WHERE id=?)",
            [account],
            |r| r.get(0),
        )
        .map_err(anyhow::Error::from)?;
    if !exists
        || crate::providers::accounts::home(app, account)
            .is_some_and(|h| !std::path::Path::new(&h).join("auth.json").is_file())
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Unknown account or sign-in required".into(),
        ));
    }
    Ok(())
}
pub(super) async fn providers() -> Json<Value> {
    let providers=[crate::providers::Provider::Codex,crate::providers::Provider::Claude,crate::providers::Provider::OpenCode,crate::providers::Provider::Gemini].map(|p|json!({"id":p.name(),"default_autonomy":p.default_mode(),"defaults":{"access":p.default_mode(),"reviewer":"user"},"capabilities":p.capabilities()}));
    Json(json!({"providers":providers}))
}

pub(super) async fn get_task(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    app.db
        .tasks()
        .get_task(&id)
        .map(|task| Json(json!(task)))
        .map_err(|e| ApiError(StatusCode::NOT_FOUND, e.to_string()))
}
pub(super) async fn start(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    if app.db.start_queued_orchestration(&id)? {
        return Ok(Json(json!(app.db.tasks().get_task(&id)?)));
    }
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
pub(super) async fn stop(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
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

pub(super) async fn switch_agent(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(change): Json<crate::task::handoff::Switch>,
) -> ApiResult {
    crate::providers::Provider::parse(&change.provider)?;
    if let Some(account) = &change.account {
        if change.provider != "codex" {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Expected a Codex account".into(),
            ));
        }
        if crate::providers::accounts::home(&app, account)
            .is_some_and(|h| !std::path::Path::new(&h).join("auth.json").is_file())
        {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Sign in to this account first".into(),
            ));
        }
    }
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
pub(super) struct ModelQuery {
    connection_id: Option<String>,
    account: Option<String>,
}
pub(super) async fn models(
    State(app): State<Arc<App>>,
    Path(name): Path<String>,
    Query(query): Query<ModelQuery>,
) -> ApiResult {
    let provider = crate::providers::Provider::parse(&name)?;
    if let Some(id) = query.connection_id {
        if query.account.is_some() {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Choose either account or connection".into(),
            ));
        }
        let service = crate::providers::connections::Service::load(&app, &id, provider)?;
        return Ok(Json(
            service
                .models(provider)
                .await
                .map_err(|e| ApiError(StatusCode::BAD_GATEWAY, e.to_string()))?,
        ));
    }
    let env = if let Some(account) = query.account {
        if provider != crate::providers::Provider::Codex {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Account selection requires Codex".into(),
            ));
        }
        verify_account(&app, &account)?;
        crate::providers::accounts::profile_env(&app, &account)
    } else {
        Vec::new()
    };
    let catalog = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        crate::providers::models::list_with_env(provider, &app.codex, &app.data, &env, false),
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
