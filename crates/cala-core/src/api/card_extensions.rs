use super::*;
use crate::card_extensions::{self as cards, Setting};
use axum::http::HeaderMap;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route(
            "/v1/projects/{id}/card-extensions",
            get(settings).put(save).delete(reset),
        )
        .route(
            "/v1/card-extensions/defaults",
            get(defaults).put(save_defaults),
        )
        .route("/v1/topics/{id}/card-extensions", get(items))
        .route("/v1/workspace/topics/{id}/card-extensions", get(workspace))
        .route("/v1/topics/{id}/card-extensions/refresh", post(refresh))
}
fn owner(app: &App, headers: &HeaderMap) -> bool {
    headers
        .get("authorization")
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        == Some(&app.token)
}
async fn defaults(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult {
    Ok(Json(cards::catalog(
        &app,
        None,
        owner(&app, &headers),
        false,
    )?))
}
async fn save_defaults(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(entries): Json<Vec<Setting>>,
) -> ApiResult {
    Ok(Json(cards::save(
        &app,
        None,
        Some(entries),
        owner(&app, &headers),
    )?))
}
async fn reset(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult {
    Ok(Json(cards::save(
        &app,
        Some(&id),
        None,
        owner(&app, &headers),
    )?))
}

#[derive(Deserialize)]
struct SettingsQuery {
    #[serde(default)]
    include_defaults: bool,
}
async fn settings(
    Query(query): Query<SettingsQuery>,
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult {
    Ok(Json(cards::catalog(
        &app,
        Some(&id),
        owner(&app, &headers),
        query.include_defaults,
    )?))
}
async fn save(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(entries): Json<Vec<Setting>>,
) -> ApiResult {
    Ok(Json(cards::save(
        &app,
        Some(&id),
        Some(entries),
        owner(&app, &headers),
    )?))
}
async fn items(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    Ok(Json(app.extensions.details(&id)))
}
#[derive(Deserialize)]
struct QueryHost {
    host_id: Option<String>,
}
async fn workspace(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Query(q): Query<QueryHost>,
) -> ApiResult {
    if let Some(host) = q.host_id.filter(|h| !h.is_empty()) {
        let path = format!(
            "/v1/topics/{}/card-extensions",
            url::form_urlencoded::byte_serialize(id.as_bytes()).collect::<String>()
        );
        return topic_sources::forward(&app, &host, &path).await;
    }
    items(State(app), Path(id)).await
}
#[derive(Deserialize)]
struct Retry {
    extension: String,
}
async fn refresh(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Retry>,
) -> ApiResult {
    let project: String = app
        .db
        .0
        .lock()
        .unwrap()
        .query_row("SELECT project_id FROM topics WHERE id=?", [id], |r| {
            r.get(0)
        })
        .map_err(anyhow::Error::from)?;
    app.extensions.retry(&project, &body.extension);
    Ok(Json(json!({"ok":true})))
}

pub(super) async fn inspect(
    State(app): State<Arc<App>>,
    Json(source): Json<cards::install::Source>,
) -> ApiResult {
    Ok(Json(
        app.extensions.installer.inspect(&app.data, source).await?,
    ))
}
#[derive(Deserialize)]
pub(super) struct Install {
    ticket: String,
}
pub(super) async fn install(State(app): State<Arc<App>>, Json(input): Json<Install>) -> ApiResult {
    Ok(Json(app.extensions.installer.install(
        &app.data,
        &input.ticket,
        &app.db.0.lock().unwrap(),
    )?))
}
