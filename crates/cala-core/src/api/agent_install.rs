use super::*;
use crate::agents::{install, AgentKind};
pub(super) async fn list(State(app): State<Arc<App>>) -> ApiResult {
    let rows = futures_util::future::join_all(
        AgentKind::ALL
            .into_iter()
            .map(|kind| install::detect(&app, kind)),
    )
    .await;
    Ok(Json(json!({"agents":rows})))
}
pub(super) async fn start(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    Ok(Json(install::install(app, AgentKind::parse(&id)?).await?))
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
    Ok(Json(install::detect(&app, kind).await))
}
