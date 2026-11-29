use super::*;
pub(super) async fn snapshot(State(app): State<Arc<App>>) -> ApiResult {
    Ok(Json(app.db.snapshot()?))
}
#[derive(Deserialize)]
pub(super) struct NewProject {
    name: String,
    workdir: Option<PathBuf>,
    space_id: Option<String>,
}
pub(super) async fn project(
    State(app): State<Arc<App>>,
    Json(body): Json<NewProject>,
) -> ApiResult {
    required(&body.name)?;
    let space = body.space_id.as_deref().unwrap_or("personal");
    let workdir = match body.workdir {
        Some(path) => path,
        None => {
            let root:String=app.db.0.lock().unwrap().query_row("SELECT p.workdir FROM spaces s JOIN projects p ON p.id=s.inspiration_id WHERE s.id=?", [space],|r| r.get(0)).map_err(anyhow::Error::from)?;
            let path = PathBuf::from(root)
                .with_file_name("projects")
                .join(uuid::Uuid::new_v4().to_string());
            std::fs::create_dir_all(&path).map_err(anyhow::Error::from)?;
            path
        }
    };
    if !workdir.is_absolute() {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "workdir must be absolute".into(),
        ));
    }
    let dir = workdir.canonicalize().map_err(anyhow::Error::from)?;
    if !dir.is_dir() {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "workdir must be a directory".into(),
        ));
    }
    Ok(Json(json!(app
        .db
        .projects()
        .in_space(space, &body.name, &dir)?)))
}
#[derive(Deserialize)]
pub(super) struct NewTopic {
    project_id: String,
    title: String,
}
pub(super) async fn topic(State(app): State<Arc<App>>, Json(body): Json<NewTopic>) -> ApiResult {
    required(&body.title)?;
    Ok(Json(json!(app
        .db
        .topics()
        .topic(&body.project_id, &body.title)?)))
}

#[derive(Deserialize)]
pub(super) struct Rename {
    project_id: String,
    previous: String,
    title: String,
}
pub(super) async fn rename(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Rename>,
) -> ApiResult {
    required(&body.title)?;
    if !app
        .db
        .topics()
        .rename(&body.project_id, &id, &body.previous, &body.title)?
    {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Topic changed; refresh before renaming".into(),
        ));
    }
    Ok(Json(json!({"id":id,"title":body.title})))
}

#[derive(Deserialize)]
pub(super) struct SpaceInput {
    icon: Option<String>,
    name: Option<String>,
    default_provider: Option<String>,
    feishu_account: Option<String>,
}
pub(super) async fn spaces(State(app): State<Arc<App>>) -> ApiResult {
    Ok(Json(json!(app.db.spaces()?)))
}
pub(super) async fn create_space(
    State(app): State<Arc<App>>,
    Json(body): Json<SpaceInput>,
) -> ApiResult {
    let name = body.name.as_deref().unwrap_or("").trim();
    required(name)?;
    Ok(Json(json!(app
        .db
        .create_space(name, body.icon.as_deref().unwrap_or(""))?)))
}
pub(super) async fn update_space(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<SpaceInput>,
) -> ApiResult {
    let name = body.name.as_deref().map(str::trim);
    if let Some(name) = name {
        required(name)?;
    }
    if let Some(p) = &body.default_provider {
        crate::providers::Provider::parse(p)?;
    }
    app.db.update_space(
        &id,
        name,
        body.default_provider.as_deref(),
        body.feishu_account.as_deref(),
        body.icon.as_deref(),
    )?;
    Ok(Json(json!({"id":id})))
}
pub(super) async fn space_snapshot(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
) -> ApiResult {
    Ok(Json(app.db.space_snapshot(Some(&id))?))
}

pub(super) async fn project_orchestrator(
    State(app): State<Arc<App>>,
    Path(project): Path<String>,
) -> ApiResult {
    Ok(Json(json!(app.db.projects().orchestrator(&project)?)))
}
pub(super) async fn set_project_orchestrator(
    State(app): State<Arc<App>>,
    Path(project): Path<String>,
    Json(config): Json<Option<crate::project::Orchestrator>>,
) -> ApiResult {
    if let Some(config) = &config {
        crate::providers::Provider::parse(&config.provider)?;
        if let Some(model) = &config.model {
            required(model)?;
        }
    }
    app.db
        .projects()
        .set_orchestrator(&project, config.as_ref())?;
    Ok(Json(json!(config)))
}
