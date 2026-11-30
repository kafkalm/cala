use super::{tasks::AgentChoice, *};

#[derive(Deserialize)]
pub(super) struct Create {
    pub(super) topic_id: String,
    pub(super) title: String,
    pub(super) prompt: String,
    pub(super) commander: AgentChoice,
    pub(super) worker: AgentChoice,
    #[serde(default)]
    pub(super) worktree: bool,
}
pub(super) async fn create(State(app): State<Arc<App>>, Json(body): Json<Create>) -> ApiResult {
    let flow = body.persist(&app, None)?;
    launch(app.clone(), flow["id"].as_str().unwrap().into(), None)?;
    Ok(Json(app.db.orchestration(flow["id"].as_str().unwrap())?))
}
impl Create {
    pub(super) fn persist(&self, app: &App, key: Option<&str>) -> Result<Value> {
        required(&self.title)?;
        required(&self.prompt)?;
        let default = app.db.topic_provider(&self.topic_id)?;
        let id = uuid::Uuid::new_v4().to_string();
        let tree = self.worktree.then(|| app.data.join("worktrees").join(&id));
        let commander = self.commander.spec(
            &default,
            &self.topic_id,
            &self.title,
            &self.prompt,
            tree.as_deref(),
        )?;
        let worker = self.worker.spec(
            &default,
            &self.topic_id,
            &self.title,
            &self.prompt,
            tree.as_deref(),
        )?;
        app.db.create_root(commander, worker, key)
    }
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

pub(super) async fn create_child(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(input): Json<crate::delegation::CreateTask>,
) -> ApiResult {
    app.db
        .create_child(&id, &input)
        .map(Json)
        .map_err(|e| ApiError(StatusCode::CONFLICT, e.to_string()))
}
pub(super) async fn rework_child(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(input): Json<crate::delegation::ReworkTask>,
) -> ApiResult {
    app.db
        .rework_child(&id, &input)
        .map(Json)
        .map_err(|e| ApiError(StatusCode::CONFLICT, e.to_string()))
}
pub(super) async fn assignment(
    State(app): State<Arc<App>>,
    Path((id, key)): Path<(String, String)>,
) -> ApiResult {
    app.db
        .assignment(&id, &key)
        .map(Json)
        .map_err(|e| ApiError(StatusCode::NOT_FOUND, e.to_string()))
}
