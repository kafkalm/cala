use super::*;
use crate::card_extensions::{self as cards, Setting};
use axum::http::HeaderMap;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/v1/projects/{id}/card-extensions", get(settings).put(save))
        .route("/v1/topics/{id}/card-extensions", get(items))
        .route("/v1/workspace/topics/{id}/card-extensions", get(workspace))
        .route("/v1/topics/{id}/card-extensions/pin", put(pin))
        .route("/v1/topics/{id}/card-extensions/refresh", post(refresh))
}
fn owner(app: &App, headers: &HeaderMap) -> bool {
    headers
        .get("authorization")
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        == Some(&app.token)
}
async fn settings(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult {
    Ok(Json(cards::catalog(&app, &id, owner(&app, &headers))?))
}
async fn save(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(entries): Json<Vec<Setting>>,
) -> ApiResult {
    Ok(Json(cards::save(
        &app,
        &id,
        entries,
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
struct Pin {
    item_ids: Option<Vec<String>>,
    item_id: Option<String>,
}
async fn pin(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(input): Json<Pin>,
) -> ApiResult {
    let items = input
        .item_ids
        .unwrap_or_else(|| input.item_id.into_iter().collect());
    if items.len() > 2
        || items.iter().any(String::is_empty)
        || matches!(items.as_slice(), [a,b] if a == b)
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Expected up to two distinct card item IDs".into(),
        ));
    }
    let conn = app.db.0.lock().unwrap();
    if let Some(first) = items.first() {
        conn.execute(
            "INSERT OR REPLACE INTO card_extension_pins(topic,item,second_item) VALUES(?,?,?)",
            rusqlite::params![id, first, items.get(1)],
        )
        .map_err(anyhow::Error::from)?;
    } else {
        conn.execute("DELETE FROM card_extension_pins WHERE topic=?", [id])
            .map_err(anyhow::Error::from)?;
    }
    Ok(Json(json!({"ok":true})))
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
