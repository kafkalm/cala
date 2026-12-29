use super::{collaboration::TaskPath, tasks::AgentChoice, *};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Create {
    pub(super) topic_id: String,
    pub(super) title: String,
    pub(super) prompt: String,
    pub(super) commander: AgentChoice,
    pub(super) worker: AgentChoice,
}
pub(super) async fn create(State(app): State<Arc<App>>, Json(body): Json<Create>) -> ApiResult {
    super::tasks::validate_choice(&app, &body.commander).await?;
    super::tasks::validate_choice(&app, &body.worker).await?;
    required(&body.title)?;
    required(&body.prompt)?;
    let default = app.db.topic_agent(&body.topic_id)?;
    let tree = app.db.topics().worktree(&body.topic_id, &app.data)?;
    let commander_default = (default.0.clone(), None);
    let commander = body.commander.spec(
        &commander_default,
        &body.topic_id,
        &body.title,
        &body.prompt,
        tree.as_deref(),
    )?;
    let worker = body.worker.spec(
        &default,
        &body.topic_id,
        &body.title,
        &body.prompt,
        tree.as_deref(),
    )?;
    Ok(Json(app.db.create_root(commander, worker)?))
}
pub(super) async fn get(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    app.db
        .orchestration(&id)
        .map(Json)
        .map_err(|e| ApiError(StatusCode::NOT_FOUND, e.to_string()))
}
#[derive(Deserialize)]
pub(super) struct ByTopic {
    topic_id: String,
}
pub(super) async fn list(State(app): State<Arc<App>>, Query(query): Query<ByTopic>) -> ApiResult {
    Ok(Json(json!(app.db.orchestrations(&query.topic_id)?)))
}

pub(super) async fn dispatch_task(
    State(app): State<Arc<App>>,
    TaskPath(id): TaskPath,
    Json(input): Json<crate::delegation::CreateTask>,
) -> ApiResult {
    app.db
        .dispatch_task(&id, &input)
        .map(Json)
        .map_err(|e| ApiError(StatusCode::CONFLICT, e.to_string()))
}
pub(super) async fn rework_task(
    State(app): State<Arc<App>>,
    TaskPath(id): TaskPath,
    Json(mut input): Json<crate::delegation::ReworkTask>,
) -> ApiResult {
    input.task_id = super::collaboration::resolve(&app, &input.task_id)?;
    app.db
        .rework_task(&id, &input)
        .map(Json)
        .map_err(|e| ApiError(StatusCode::CONFLICT, e.to_string()))
}
pub(super) async fn assignment(
    State(app): State<Arc<App>>,
    Path((id, key)): Path<(String, String)>,
) -> ApiResult {
    let id = super::collaboration::resolve(&app, &id)?;
    app.db
        .assignment(&id, &key)
        .map(Json)
        .map_err(|e| ApiError(StatusCode::NOT_FOUND, e.to_string()))
}
