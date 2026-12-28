use super::*;
use crate::agents::{install, launch, probes::Probe, AgentKind};
#[derive(Deserialize)]
pub(super) struct ListOptions {
    #[serde(default)]
    executables_only: bool,
    #[serde(default)]
    pub(super) refresh: bool,
}
pub(super) async fn list(
    State(app): State<Arc<App>>,
    Query(options): Query<ListOptions>,
) -> ApiResult {
    // Race defaults only need a second CLI. Avoid launching every CLI to read its version.
    let kinds = AgentKind::all();
    if options.executables_only {
        let agents: Vec<_> = kinds
            .iter()
            .map(|kind| {
                json!({
                    "id":kind.name(), "name":crate::agents::registry::display(*kind),
                    "installed":kind.executables_installed()
                })
            })
            .collect();
        return Ok(Json(json!({"agents":agents})));
    }
    let mut rows = futures_util::future::try_join_all(
        kinds
            .iter()
            .copied()
            .map(|kind| installation(&app, kind, !options.refresh)),
    )
    .await?;
    for (kind, row) in kinds.into_iter().zip(&mut rows) {
        if options.refresh {
            app.model_catalogs.invalidate_agent(kind);
        }
        row["launch"] = launch::Settings::read(kind)?.view(kind);
    }
    let db = app.db.0.lock().unwrap();
    let mut stmt = db
        .prepare("SELECT agent,provider_id,model,reasoning_effort,service_tier FROM agent_defaults")
        .map_err(anyhow::Error::from)?;
    let defaults = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                json!({
                    "provider_id":row.get::<_,String>(1)?,
                    "model":row.get::<_,Option<String>>(2)?,
                    "reasoning_effort":row.get::<_,Option<String>>(3)?,
                    "service_tier":row.get::<_,Option<String>>(4)?
                }),
            ))
        })
        .and_then(|rows| rows.collect::<rusqlite::Result<serde_json::Map<String, Value>>>())
        .map_err(anyhow::Error::from)?;
    Ok(Json(json!({"agents":rows,"defaults":defaults})))
}
#[derive(Deserialize)]
pub(super) struct Target {
    component: Option<String>,
}
pub(super) async fn start(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    body: Option<Json<Target>>,
) -> ApiResult {
    Ok(Json(
        install::install(
            app,
            AgentKind::parse(&id)?,
            false,
            body.and_then(|Json(t)| t.component),
        )
        .await?,
    ))
}
pub(super) async fn installation(app: &App, kind: AgentKind, cached: bool) -> Result<Value> {
    app.agent_probes
        .read(kind, Probe::Installation, cached, async {
            Ok(install::detect(app, kind).await)
        })
        .await
}
pub(super) async fn launch(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<launch::Update>,
) -> ApiResult {
    let kind = AgentKind::parse(&id)?;
    let view = body.save(kind)?;
    app.model_catalogs.invalidate_agent(kind);
    Ok(Json(view))
}
pub(super) async fn versions(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Query(options): Query<ListOptions>,
) -> ApiResult {
    let kind = AgentKind::parse(&id)?;
    let row = installation(&app, kind, true).await?;
    let versions = app
        .agent_probes
        .read(
            kind,
            Probe::Versions,
            !options.refresh,
            crate::agents::versions::check(kind, &row),
        )
        .await?;
    Ok(Json(versions))
}
pub(super) async fn update(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    body: Option<Json<Target>>,
) -> ApiResult {
    Ok(Json(
        install::install(
            app,
            AgentKind::parse(&id)?,
            true,
            body.and_then(|Json(t)| t.component),
        )
        .await?,
    ))
}
pub(super) async fn logs(Path(id): Path<String>) -> ApiResult {
    Ok(Json(
        json!({"log":install::log(AgentKind::parse(&id)?).await?}),
    ))
}
#[derive(Deserialize)]
pub(super) struct Executable {
    path: String,
}
pub(super) async fn configure(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Executable>,
) -> ApiResult {
    let kind = AgentKind::parse(&id)?;
    if matches!(kind, AgentKind::Custom(_)) {
        return Err(anyhow::anyhow!("Re-register the ACP command to change its executable").into());
    }
    install::set_path(kind, &body.path).await?;
    app.agent_probes.invalidate(kind);
    app.model_catalogs.invalidate_agent(kind);
    Ok(Json(install::detect(&app, kind).await))
}
