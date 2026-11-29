use super::*;
#[derive(Deserialize)]
pub(super) struct NewTask {
    topic_id: String,
    title: String,
    prompt: String,
    #[serde(default)]
    autonomy: Option<String>,
    provider: Option<String>,
}
pub(super) async fn task(State(app): State<Arc<App>>, Json(body): Json<NewTask>) -> ApiResult {
    required(&body.title)?;
    required(&body.prompt)?;
    let name = match body.provider {
        Some(name) => name,
        None => app.db.topic_provider(&body.topic_id)?,
    };
    let provider = crate::providers::Provider::parse(&name)?;
    let mode = body.autonomy.as_deref().unwrap_or(provider.default_mode());
    let valid = if provider == crate::providers::Provider::Codex {
        matches!(mode, "read-only" | "workspace-write")
    } else {
        mode == "supervised"
    };
    if !valid {
        return Err(ApiError(StatusCode::BAD_REQUEST,"Unsupported autonomy mode for this provider; non-Codex providers support supervised (native permissions, not an OS sandbox)".into()));
    }
    Ok(Json(json!(app.db.tasks().task_for_provider(
        &body.topic_id,
        &body.title,
        &body.prompt,
        mode,
        provider.name(),
    )?)))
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
