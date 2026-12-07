use super::*;
use rusqlite::OptionalExtension;
pub(super) async fn snapshot(State(app): State<Arc<App>>) -> ApiResult {
    Ok(Json(app.db.snapshot()?))
}
#[derive(Deserialize)]
pub(super) struct MonitorWindow {
    from_ms: i64,
    to_ms: i64,
    project_id: Option<String>,
}
pub(super) async fn monitor(
    State(app): State<Arc<App>>,
    Path(space): Path<String>,
    Query(window): Query<MonitorWindow>,
) -> ApiResult {
    Ok(Json(app.db.monitor(
        &space,
        window.project_id.as_deref(),
        window.from_ms,
        window.to_ms,
    )?))
}

#[derive(Deserialize)]
pub(super) struct NewProject {
    name: String,
    workdir: Option<PathBuf>,
    space_id: Option<String>,
    default_model: Option<String>,
    default_provider_id: Option<String>,
    default_agent: Option<String>,
    #[serde(default)]
    default_worktree: bool,
}
pub(super) async fn project(
    State(app): State<Arc<App>>,
    Json(body): Json<NewProject>,
) -> ApiResult {
    required(&body.name)?;
    if let Some(model) = &body.default_model {
        required(model)?;
    }
    let provider = body.default_agent.as_deref().unwrap_or("codex");
    crate::agents::AgentKind::parse(provider)?;
    let space = body.space_id.as_deref().unwrap_or("personal");
    if body.default_worktree && body.workdir.is_none() {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Choose an existing Git project with a commit to enable Worktree".into(),
        ));
    }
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
    if body.default_worktree {
        crate::worktree::validate_project(&dir).await?;
    }
    let project = json!(app.db.projects().in_space(
        space,
        &body.name,
        &dir,
        provider,
        body.default_model.as_deref(),
        body.default_worktree,
        body.default_provider_id.as_deref()
    )?);
    Ok(Json(project))
}
use crate::topic::NewTopic;

async fn validate_topic(app: &App, body: &NewTopic) -> Result<()> {
    let (workdir, enabled): (String, bool) = app.db.0.lock().unwrap().query_row(
        "SELECT workdir,COALESCE(?2,default_worktree) FROM projects WHERE id=?1",
        rusqlite::params![body.project_id, body.worktree],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if enabled {
        crate::worktree::validate_project(std::path::Path::new(&workdir)).await?;
    }
    required(&body.title)?;
    if let Some(prompt) = &body.prompt {
        required(prompt)?;
    }
    Ok(())
}

pub(super) async fn topic(State(app): State<Arc<App>>, Json(body): Json<StartTopic>) -> ApiResult {
    let (topic, _) = body.with_attachments(&app)?;
    validate_topic(&app, &topic).await?;
    Ok(Json(json!(app.db.topics().draft(&topic)?)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StartTopic {
    #[serde(flatten)]
    topic: NewTopic,
    #[serde(default)]
    attachments: Vec<crate::attachments::Attachment>,
    #[serde(flatten)]
    agent: AgentChoice,
}

impl StartTopic {
    fn with_attachments(self, app: &App) -> Result<(NewTopic, AgentChoice)> {
        let mut topic = self.topic;
        if !self.attachments.is_empty() {
            let prompt = topic.prompt.get_or_insert_with(|| topic.title.clone());
            crate::attachments::attach(&app.data, prompt, &self.attachments)?;
        }
        Ok((topic, self.agent))
    }
}
pub(super) async fn start_topic(
    State(app): State<Arc<App>>,
    operation: Option<axum::Extension<super::receipts::OperationId>>,
    Json(body): Json<StartTopic>,
) -> ApiResult {
    let (topic, agent) = body.with_attachments(&app)?;
    super::tasks::validate_choice(&app,&agent).await?;
    validate_topic(&app, &topic).await?;
    let key = operation.as_ref().map(|axum::Extension(id)| id.0.as_str());
    Ok(Json(crate::commands::start_topic(
        &app, &topic, &agent, key,
    )?))
}

fn archive_state(app: &App, id: &str, archived: bool) -> ApiResult {
    app.db
        .topics()
        .set_archived(id, archived)?
        .map(Json)
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "Unknown Topic".into()))
}
pub(super) async fn archive_topic(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
) -> ApiResult {
    archive_state(&app, &id, true)
}
pub(super) async fn restore_topic(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
) -> ApiResult {
    archive_state(&app, &id, false)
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
    default_agent: Option<String>,
    feishu_account: Option<String>,
    connections: Option<crate::space::Connections>,
}
pub(super) async fn spaces(State(app): State<Arc<App>>) -> ApiResult {
    Ok(Json(json!(app.db.spaces()?)))
}
pub(super) async fn create_space(
    State(app): State<Arc<App>>,
    Json(body): Json<SpaceInput>,
) -> ApiResult {
    if body.default_agent.is_some() {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Set default_agent on the Project".into(),
        ));
    }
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
    if let Some(p) = &body.default_agent {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            format!("Set default_agent ({p}) on the Project"),
        ));
    }
    app.db.update_space(
        &id,
        name,
        body.feishu_account.as_deref(),
        body.icon.as_deref(),
        body.connections.as_ref(),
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
        crate::agents::AgentKind::parse(&config.agent)?;
        if let Some(model) = &config.model {
            required(model)?;
        }
    }
    app.db
        .projects()
        .set_orchestrator(&project, config.as_ref())?;
    Ok(Json(json!(config)))
}

#[derive(Deserialize)]
pub(super) struct ProjectSettings {
    #[serde(
        default,
        deserialize_with = "crate::task::agent_choice::optional_selection"
    )]
    default_model: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "crate::task::agent_choice::optional_selection"
    )]
    default_provider_id: Option<Option<String>>,
    default_agent: Option<String>,
    default_worktree: Option<bool>,
}
pub(super) async fn settings(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(input): Json<ProjectSettings>,
) -> ApiResult {
    if let Some(Some(model)) = &input.default_model {
        required(model)?;
    }
    if let Some(provider) = &input.default_agent {
        crate::agents::AgentKind::parse(provider)?;
    }
    if input.default_worktree == Some(true) {
        let dir: String = app
            .db
            .0
            .lock()
            .unwrap()
            .query_row("SELECT workdir FROM projects WHERE id=?", [&id], |r| {
                r.get(0)
            })
            .optional()
            .map_err(anyhow::Error::from)?
            .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "Unknown project".into()))?;
        crate::worktree::validate_project(std::path::Path::new(&dir)).await?;
    }
    let conn = app.db.0.lock().unwrap();
    if let Some(Some(connection)) = &input.default_provider_id {
        let provider: String = conn
            .query_row(
                "SELECT COALESCE(?1,default_provider) FROM projects WHERE id=?2",
                rusqlite::params![input.default_agent, id],
                |r| r.get(0),
            )
            .map_err(anyhow::Error::from)?;
        crate::model_providers::validate(&conn, connection, &provider)?;
    }
    let changed=conn.execute("UPDATE projects SET default_connection_id=CASE WHEN ?6 THEN ?7 WHEN ?2 IS NOT NULL AND ?2 != default_provider THEN NULL ELSE default_connection_id END, default_provider=COALESCE(?2,default_provider),default_worktree=COALESCE(?3,default_worktree), default_model=CASE WHEN ?4 THEN ?5 WHEN ?6 AND ?7 IS NOT default_connection_id THEN NULL WHEN ?2 IS NOT NULL AND ?2 != default_provider THEN NULL ELSE default_model END WHERE id=?1",rusqlite::params![id,input.default_agent,input.default_worktree,input.default_model.is_some(),input.default_model.flatten(),input.default_provider_id.is_some(),input.default_provider_id.flatten()]).map_err(anyhow::Error::from)?;
    if changed == 0 {
        return Err(ApiError(StatusCode::NOT_FOUND, "Unknown project".into()));
    }
    let settings=conn.query_row("SELECT default_provider,default_worktree,default_model,v.provider_id FROM projects p JOIN project_provider v ON p.id=v.id WHERE p.id=?",[&id],|r|Ok(json!({"id":id,"default_agent":r.get::<_,String>(0)?,"default_provider_id":r.get::<_,Option<String>>(3)?,"default_worktree":r.get::<_,bool>(1)?,"default_model":r.get::<_,Option<String>>(2)?}))).map_err(anyhow::Error::from)?;
    Ok(Json(settings))
}

pub(super) async fn run_topic(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    input: Option<Json<AgentChoice>>,
) -> ApiResult {
    let worker = input.map(|Json(choice)| choice).unwrap_or_default();
    super::tasks::validate_choice(&app,&worker).await?;
    let _guard = app.topic_start.lock().unwrap();
    let task = app.db.topics().entry(&id, &worker, &app.data)?;
    if task.status == "queued" {
        return Ok(Json(launch(app.clone(), task.id, None)?));
    }
    Ok(Json(json!(task)))
}
