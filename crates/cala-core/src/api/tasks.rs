use super::*;
#[derive(Deserialize)]
pub(super) struct NewTask {
    topic_id: String,
    title: String,
    prompt: String,
    #[serde(flatten)]
    agent: AgentChoice,
    #[serde(default)]
    worktree: bool,
    #[serde(default)]
    orchestrate: bool,
}

#[derive(Deserialize)]
pub(super) struct AgentChoice {
    provider: Option<String>,
    model: Option<String>,
    autonomy: Option<String>,
}
impl AgentChoice {
    pub(super) fn spec<'a>(
        &'a self,
        default: &str,
        topic: &'a str,
        title: &'a str,
        prompt: &'a str,
        worktree: Option<&'a std::path::Path>,
    ) -> Result<crate::task::repository::NewTask<'a>> {
        let provider =
            crate::providers::Provider::parse(self.provider.as_deref().unwrap_or(default))?;
        let autonomy = self.autonomy.as_deref().unwrap_or(provider.default_mode());
        if let Some(model) = &self.model {
            required(model)?;
        }
        let valid = if provider == crate::providers::Provider::Codex {
            matches!(autonomy, "read-only" | "workspace-write")
        } else {
            autonomy == "supervised"
        };
        anyhow::ensure!(valid, "Unsupported autonomy mode for this provider");
        Ok(crate::task::repository::NewTask {
            topic,
            title,
            prompt,
            worktree,
            provider: provider.name(),
            model: self.model.as_deref(),
            autonomy,
        })
    }
}
pub(super) async fn task(
    State(app): State<Arc<App>>,
    operation: Option<axum::Extension<super::receipts::OperationId>>,
    Json(body): Json<NewTask>,
) -> ApiResult {
    let key = operation.as_ref().map(|op| op.0 .0.as_str());
    required(&body.title)?;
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
                autonomy: None,
            },
            worker: body.agent,
        }
        .persist(&app, key)?;
        return Ok(Json(json!(app
            .db
            .tasks()
            .get_task(flow["id"].as_str().unwrap())?)));
    }
    let default = app.db.topic_provider(&body.topic_id)?;
    let tree = body.worktree.then(|| {
        app.data
            .join("worktrees")
            .join(uuid::Uuid::new_v4().to_string())
    });
    let spec = body.agent.spec(
        &default,
        &body.topic_id,
        &body.title,
        &body.prompt,
        tree.as_deref(),
    )?;
    Ok(Json(json!(app.db.tasks().create(&spec, key)?)))
}
pub(super) async fn providers() -> Json<Value> {
    let providers=[crate::providers::Provider::Codex,crate::providers::Provider::Claude,crate::providers::Provider::OpenCode,crate::providers::Provider::Gemini].map(|p|json!({"id":p.name(),"default_autonomy":p.default_mode(),"capabilities":p.capabilities()}));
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
    prompt: String,
}
pub(super) async fn reply(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Reply>,
) -> ApiResult {
    required(&body.prompt)?;
    let task = app.db.tasks().get_task(&id)?;
    if matches!(
        task.status.as_str(),
        "running" | "waiting_for_approval" | "needs_input"
    ) {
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
    prompt: String,
    expected_turn_id: String,
}
pub(super) async fn steer(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Steer>,
) -> ApiResult {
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
