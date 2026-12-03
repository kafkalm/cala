use super::*;
use crate::peers::{Failure, Invitation};
use axum::{
    body::Bytes,
    extract::OriginalUri,
    http::{HeaderMap, Method},
    routing::delete,
};
use tokio::task::JoinSet;

// Host management credentials authorize the local Core to contact its peers.
// A paired device accessing the peer's native APIs cannot transitively proxy.
pub(super) fn routes(app: Arc<App>) -> Router<Arc<App>> {
    Router::new()
        .route(
            "/v1/hosts/{id}/attachments",
            post(forward_upload).layer(axum::extract::DefaultBodyLimit::max(
                crate::attachments::BODY_LIMIT,
            )),
        )
        .route(
            "/v1/tasks/{task}/port-preview",
            post(super::ports::open_local),
        )
        .route(
            "/v1/hosts/{id}/tasks/{task}/port-preview",
            post(super::ports::open_remote),
        )
        .route("/v1/port-previews/{id}", delete(super::ports::close))
        .route("/v1/peers", get(list).post(pair))
        .route("/v1/peers/ssh", post(pair_ssh))
        .route("/v1/peers/{id}", delete(remove))
        .route("/v1/workspace/snapshot", get(snapshot))
        .route(
            "/v1/hosts/{id}/{*path}",
            get(forward)
                .post(forward)
                .patch(forward)
                .put(forward)
                .delete(forward),
        )
        .route_layer(middleware::from_fn_with_state(app, pairing::host_only))
}

#[derive(Deserialize)]
struct Pair {
    qr_payload: Invitation,
    name: String,
    device_name: String,
}

async fn pair(State(app): State<Arc<App>>, Json(input): Json<Pair>) -> ApiResult {
    let own = own_host(&app)?;
    if own == input.qr_payload.host_id {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Cannot pair host with itself".into(),
        ));
    }
    Ok(Json(
        app.peers
            .pair(input.qr_payload, input.name, input.device_name)
            .await?,
    ))
}
fn own_host(app: &App) -> Result<String, ApiError> {
    app.db
        .0
        .lock()
        .unwrap()
        .query_row(
            "SELECT host_id FROM pairing_host WHERE singleton=1",
            [],
            |r| r.get::<_, String>(0),
        )
        .map_err(internal)
}
#[derive(Deserialize)]
struct SshTarget {
    target: String,
}
async fn pair_ssh(State(app): State<Arc<App>>, Json(input): Json<SshTarget>) -> ApiResult {
    let own = own_host(&app)?;
    Ok(Json(app.peers.pair_ssh(input.target, &own).await?))
}
async fn list(State(app): State<Arc<App>>) -> Json<Value> {
    Json(json!({"peers":app.peers.all().iter().map(|p|p.info()).collect::<Vec<_>>()}))
}
fn missing() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "Unknown peer".into())
}
async fn remove(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    if !app.peers.remove(&id).await? {
        return Err(missing());
    }
    Ok(Json(json!({"host_id":id})))
}
async fn snapshot(State(app): State<Arc<App>>) -> ApiResult {
    let mut tasks = JoinSet::new();
    for peer in app.peers.all() {
        let app = app.clone();
        tasks.spawn(async move {
            if let Ok(guard) = peer.refresh.clone().try_lock_owned() {
                let app = app.clone();
                let peer = peer.clone();
                let refresh = tokio::spawn(async move {
                    let _guard = guard;
                    app.peers.snapshot(&peer).await
                });
                // Slow peers continue refreshing their cache after the response.
                if let Ok(Ok(Ok(fresh))) =
                    tokio::time::timeout(std::time::Duration::from_millis(750), refresh).await
                {
                    return fresh;
                }
            }
            app.peers
                .cached_snapshot(&peer, true)
                .unwrap_or_else(|_| json!({"peer":peer.info(),"snapshot":null,"stale":true}))
        });
    }
    let local = app.db.snapshot()?;
    let mut local_peer = local["device"].clone();
    local_peer["path"] = json!("local");
    let mut hosts = vec![json!({"peer":local_peer,"snapshot":local,"stale":false})];
    while let Some(result) = tasks.join_next().await {
        hosts.push(result.map_err(internal)?);
    }
    hosts[1..].sort_by(|a, b| {
        a["peer"]["host_id"]
            .as_str()
            .cmp(&b["peer"]["host_id"].as_str())
    });
    Ok(Json(json!({"hosts":hosts})))
}

pub(super) fn supported(method: &Method, path: &str) -> bool {
    let parts: Vec<_> = path.trim_start_matches('/').split('/').collect();
    if parts.iter().any(|p| {
        p.is_empty()
            || !p
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    }) {
        return false;
    }
    match *method {
        Method::GET => matches!(
            parts.as_slice(),
            ["snapshot"
                | "orchestrations"
                | "events"
                | "providers"
                | "spaces"
                | "agents"
                | "codex-accounts"
                | "connection-catalog"
                | "external-channels"]
                | ["connectors", "gmail", "accounts" | "labels" | "preview"]
                | ["connectors", "email", "accounts" | "discover" | "folders"]
                | ["spaces", _, "snapshot" | "monitor"]
                | ["providers", "usage"]
                | ["agents", _, "models"]
                | ["projects", _, "account" | "orchestrator"]
                | ["tasks", _]
                | ["tasks", _, "requests" | "file" | "switch-agent"]
                | ["tasks", _, "browser", "snapshot" | "screenshot"]
                | ["tasks", _, "session", "history" | "config" | "compact"]
                | ["radar", "scanners"]
                | ["projects", _, "radar"]
                | ["projects", _, "radar", "channels", _]
                | ["projects", _, "radar", "findings"]
                | ["projects", _, "radar", "findings", _, "evidence"]
                | ["operations", _]
        ),
        Method::DELETE => matches!(
            parts.as_slice(),
            ["providers", _] | ["tasks", _, "browser"] | ["topics", _, "archive"]
        ),
        Method::PUT => matches!(
            parts.as_slice(),
            ["projects", _, "orchestrator"] | ["tasks", _, "session", "config"]
        ),
        Method::PATCH => matches!(
            parts.as_slice(),
            ["providers", _]
                | ["radar", "scanners", _]
                | ["topics", _]
                | ["projects", _]
                | ["projects", _, "radar"]
                | ["projects", _, "radar", "sources", _]
        ),
        Method::POST => matches!(
            parts.as_slice(),
            ["providers"]
                | ["tasks", _, "session", "compact"]
                | ["providers", _, "login"]
                | ["attachments"]
                | ["tasks", _, "file"]
                | ["tasks", _, "browser", "open" | "click" | "fill"]
                | ["connectors", "gmail", "start" | "finish"]
                | ["connectors", "email", "accounts"]
                | ["topics"]
                | ["projects", _, "radar", "sources" | "start" | "stop"]
                | ["projects", _, "radar", "channels", _, _, "remove"]
                | ["projects", _, "radar", "sources", _, "messages"]
                | [
                    "projects",
                    _,
                    "radar",
                    "findings",
                    _,
                    "start" | "archive" | "restore"
                ]
                | ["topics", "start"]
                | ["topics", _, "run" | "archive"]
                | ["tasks"]
                | [
                    "tasks",
                    _,
                    "run" | "reply" | "steer" | "interrupt" | "resume"
                ]
                | ["tasks", _, "account" | "switch-agent"]
                | ["projects", _, "account"]
                | ["tasks", _, "requests", _, "respond"]
        ),
        _ => false,
    }
}

async fn forward_upload(
    state: State<Arc<App>>,
    Path(id): Path<String>,
    uri: OriginalUri,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, ApiError> {
    forward(
        state,
        Path((id, "attachments".into())),
        uri,
        Method::POST,
        headers,
        body,
    )
    .await
}
async fn forward(
    State(app): State<Arc<App>>,
    Path((id, path)): Path<(String, String)>,
    OriginalUri(uri): OriginalUri,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, ApiError> {
    if !supported(&method, &path) {
        return Err(ApiError(
            StatusCode::NOT_FOUND,
            "Unsupported peer route".into(),
        ));
    }
    let key = if method != Method::GET {
        Some(super::receipts::key(&headers)?)
    } else {
        None
    };
    let peer = app.peers.get(&id).ok_or_else(missing)?;
    let mut route = format!("/v1/{path}");
    if let Some(query) = uri.query() {
        route.push('?');
        route.push_str(query);
    }
    let result = app
        .peers
        .forward(&peer, method, &route, body, key.as_deref())
        .await;
    Ok(match result {
        Ok((status, bytes, mime)) => (
            status,
            [
                (axum::http::header::CONTENT_TYPE, mime),
                (
                    axum::http::header::X_CONTENT_TYPE_OPTIONS,
                    axum::http::HeaderValue::from_static("nosniff"),
                ),
                (
                    axum::http::header::CACHE_CONTROL,
                    axum::http::HeaderValue::from_static("no-store"),
                ),
            ],
            bytes,
        )
            .into_response(),
        Err(Failure::Unknown) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({"state":"delivery_unknown","operation_id":key})),
        )
            .into_response(),
        Err(Failure::Offline) => {
            return Err(ApiError(
                StatusCode::SERVICE_UNAVAILABLE,
                "Peer offline".into(),
            ))
        }
        Err(Failure::Unauthorized) => {
            return Err(ApiError(
                StatusCode::UNAUTHORIZED,
                "Peer requires pairing".into(),
            ))
        }
    })
}

pub(super) fn internal(e: impl std::fmt::Display) -> ApiError {
    eprintln!("Peer API: {e}");
    ApiError(
        StatusCode::INTERNAL_SERVER_ERROR,
        "Peer operation unavailable".into(),
    )
}
