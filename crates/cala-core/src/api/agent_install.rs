use super::*;
use crate::agents::{install, AgentKind};
#[derive(Deserialize)]
pub(super) struct ListOptions {
    #[serde(default)]
    executables_only: bool,
}
pub(super) async fn list(
    State(app): State<Arc<App>>,
    Query(options): Query<ListOptions>,
) -> ApiResult {
    // Race defaults only need a second CLI. Avoid launching every CLI to read its version.
    if options.executables_only {
        let agents = AgentKind::ALL.map(
            |kind| json!({"id":kind.name(),"installed":install::locate(&kind.binary()).is_some()}),
        );
        return Ok(Json(json!({"agents":agents})));
    }
    let rows = futures_util::future::join_all(
        AgentKind::ALL
            .into_iter()
            .map(|kind| install::detect(&app, kind)),
    )
    .await;
    Ok(Json(json!({"agents":rows})))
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
pub(super) async fn versions(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    Ok(Json(
        crate::agents::versions::check(&app, AgentKind::parse(&id)?).await?,
    ))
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
    install::set_path(kind, &body.path).await?;
    app.model_catalogs.invalidate_agent(kind);
    Ok(Json(install::detect(&app, kind).await))
}
