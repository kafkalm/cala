use super::*;
use axum::{body::Bytes, http::Method};
#[derive(Default, Deserialize)]
pub(super) struct SourceQuery {
    #[serde(default)]
    offset: u32,
    target: Option<String>,
    host_id: Option<String>,
}
pub(super) async fn list(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Query(q): Query<SourceQuery>,
) -> ApiResult {
    Ok(Json(crate::topic::sources::list(
        &app.db.0.lock().unwrap(),
        &id,
        q.offset,
        q.target.as_deref(),
    )?))
}
pub(super) async fn workspace(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Query(q): Query<SourceQuery>,
) -> ApiResult {
    if let Some(host) = q.host_id.as_deref().filter(|s| !s.is_empty()) {
        let mut route = url::Url::parse("http://local/v1/topics/").unwrap();
        route
            .path_segments_mut()
            .unwrap()
            .pop_if_empty()
            .push(&id)
            .push("sources");
        route
            .query_pairs_mut()
            .append_pair("offset", &q.offset.to_string());
        if let Some(target) = q.target {
            route.query_pairs_mut().append_pair("target", &target);
        }
        let path = format!("{}?{}", route.path(), route.query().unwrap_or(""));
        return forward(&app, host, &path).await;
    }
    list(State(app), Path(id), Query(q)).await
}
pub(super) async fn forward(app: &App, host: &str, path: &str) -> ApiResult {
    let peer = app
        .peers
        .get(host)
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "Unknown execution host".into()))?;
    let (status, body, _) = app
        .peers
        .forward(&peer, Method::GET, path, Bytes::new(), None)
        .await
        .map_err(|e| match e {
            crate::peers::Failure::Offline => ApiError(
                StatusCode::SERVICE_UNAVAILABLE,
                "Source device is offline".into(),
            ),
            crate::peers::Failure::Unauthorized => {
                ApiError(StatusCode::UNAUTHORIZED, "Reconnect source device".into())
            }
            crate::peers::Failure::Unknown => {
                ApiError(StatusCode::NOT_FOUND, "Unknown source device".into())
            }
        })?;
    if !status.is_success() {
        return Err(ApiError(
            status,
            "Could not read sources on this device".into(),
        ));
    }
    Ok(Json(
        serde_json::from_slice(&body).map_err(anyhow::Error::from)?,
    ))
}
#[derive(Deserialize)]
pub(super) struct Link {
    url: String,
    label: Option<String>,
}
pub(super) async fn add(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(input): Json<Link>,
) -> ApiResult {
    Ok(Json(crate::topic::sources::add(
        &app.db.0.lock().unwrap(),
        &id,
        &input.url,
        input.label.as_deref(),
    )?))
}
pub(super) async fn remove(
    State(app): State<Arc<App>>,
    Path((topic, id)): Path<(String, String)>,
) -> ApiResult {
    Ok(Json(crate::topic::sources::remove(
        &app.db.0.lock().unwrap(),
        &topic,
        &id,
    )?))
}
