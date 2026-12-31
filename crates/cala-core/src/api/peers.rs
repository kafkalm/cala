use super::*;
use crate::peers::{Failure, Invitation};
use axum::{
    body::Bytes,
    extract::OriginalUri,
    http::{HeaderMap, Method},
    routing::delete,
};

// Host management credentials authorize the local Core to contact its peers.
// A paired device accessing the peer's native APIs cannot transitively proxy.
pub(super) fn routes(app: Arc<App>) -> Router<Arc<App>> {
    Router::new()
        .route(
            "/v1/hosts/{id}/tasks/{task}/file",
            get(forward_file)
                .post(forward_file)
                .put(forward_file)
                .layer(DefaultBodyLimit::max(super::preview::EDIT_LIMIT)),
        )
        .route(
            "/v1/hosts/{id}/tasks/{task}/session/side/history",
            get(forward_side_history)
                .post(forward_side_history)
                .layer(DefaultBodyLimit::max(super::side_chat::IMPORT_LIMIT)),
        )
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
        .route(
            "/v1/hosts/{id}/tasks/{task}/terminal",
            post(super::terminal::remote_ticket),
        )
        .route("/v1/port-previews/{id}", delete(super::ports::close))
        .route("/v1/peers", get(list).post(pair))
        .route("/v1/peers/ssh", post(pair_ssh))
        .route("/v1/peers/{id}", delete(remove))
        .route(
            "/v1/workspace/snapshot",
            get(super::federation::raw_snapshot),
        )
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
pub(super) struct Pair {
    pub qr_payload: Invitation,
    pub name: String,
    pub device_name: String,
}

pub(super) async fn pair(State(app): State<Arc<App>>, Json(input): Json<Pair>) -> ApiResult {
    pair_with_permission(State(app), Json(input), false, false).await
}
pub(super) async fn pair_with_permission(
    State(app): State<Arc<App>>,
    Json(input): Json<Pair>,
    allow_control: bool,
    mesh: bool,
) -> ApiResult {
    let own = own_host(&app)?;
    if own == input.qr_payload.host_id {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Cannot pair host with itself".into(),
        ));
    }
    // A reverse claim can initialize this node's identity before the original
    // claim returns. A new member adopts the inviter's established Mesh.
    let joining = !app
        .db
        .0
        .lock()
        .unwrap()
        .query_row("SELECT EXISTS(SELECT 1 FROM mesh_identity)", [], |r| {
            r.get::<_, bool>(0)
        })
        .map_err(internal)?;
    let reverse = if allow_control {
        Some(
            mesh::mark_invite(&app, pairing::new_invite(&app)?, mesh, None)?.0["qr_payload"]
                .clone(),
        )
    } else {
        None
    };
    let result = app
        .peers
        .pair(
            input.qr_payload,
            input.name,
            input.device_name,
            reverse.as_ref(),
            &own,
        )
        .await;
    if let Some(offer) = reverse {
        // Close the private return invitation even when the peer is older or unreachable.
        app.db
            .0
            .lock()
            .unwrap()
            .execute(
                "DELETE FROM pairing_invites WHERE digest=?1",
                [pairing::digest(offer["code"].as_str().unwrap())],
            )
            .map_err(internal)?;
    }
    let info = result?;
    if let Some(mesh) = info["mesh_id"].as_str().filter(|_| joining) {
        let c = app.db.0.lock().unwrap();
        c.execute("INSERT OR REPLACE INTO mesh_identity VALUES(1,?)", [mesh])
            .map_err(internal)?;
    }
    Ok(Json(info))
}
pub(super) fn own_host(app: &App) -> Result<String, ApiError> {
    app.db.host_id().map_err(internal)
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
#[derive(Deserialize)]
struct RemoveGrant {
    grant_id: Option<String>,
}
async fn remove(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    axum::extract::Query(query): axum::extract::Query<RemoveGrant>,
) -> ApiResult {
    if !app.peers.remove(&id, query.grant_id.as_deref()).await? {
        return Err(missing());
    }
    Ok(Json(json!({"host_id":id})))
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
    if matches!(parts.as_slice(), ["tasks", _, "session", "side", _]) {
        return matches!(*method, Method::GET | Method::POST | Method::DELETE);
    }
    if path == "connectors/feishu/route" {
        return matches!(*method, Method::GET | Method::POST);
    }
    if cala_core::session_access::schedule(method, &parts) {
        return true;
    }
    if path == "bot/agent" {
        return matches!(*method, Method::GET | Method::PUT);
    }
    if path == "pairing/code" {
        return matches!(*method, Method::GET | Method::POST | Method::DELETE);
    }
    match *method {
        Method::GET => matches!(
            parts.as_slice(),
            ["extensions" | "tasks" | "topics"]
                | ["connectors", "installations"]
                | ["connectors", "feishu", "groups"]
                | ["connectors", "feishu" | "slack", "setup"]
                | ["git"
                    | "snapshot"
                    | "project-sessions"
                    | "orchestrations"
                    | "events"
                    | "providers"
                    | "provider-presets"
                    | "spaces"
                    | "agents"
                    | "codex-accounts"
                    | "connection-catalog"
                    | "external-channels"
                    | "session-retention"]
                | ["connectors", "gmail", "accounts" | "labels" | "preview"]
                | ["connectors", "email", "accounts" | "discover" | "folders"]
                | [
                    "spaces",
                    _,
                    "snapshot" | "monitor" | "token-activity" | "archive"
                ]
                | ["providers", "usage"]
                | ["device", "info"]
                | ["agents", _, "models" | "defaults"]
                | ["agents", "installations" | "registry"]
                | ["card-extensions", "defaults"]
                | ["agents", _, "install", "log"]
                | ["git", "versions"]
                | ["agents", _, "versions"]
                | ["subscriptions", _, "accounts" | "policy"]
                | ["subscriptions", _, "accounts", _, "login"]
                | ["providers", "chatgpt", "policy"]
                | [
                    "projects",
                    _,
                    "account"
                        | "orchestrator"
                        | "card-extensions"
                        | "skills"
                        | "files"
                        | "branches"
                ]
                | ["tasks", _]
                | ["topics", _, "sources" | "changes" | "card-extensions"]
                | ["races", _, "checks", _]
                | ["races", _]
                | [
                    "tasks",
                    _,
                    "requests"
                        | "result"
                        | "file"
                        | "files"
                        | "skills"
                        | "changes"
                        | "git-graph"
                        | "switch-agent"
                ]
                | ["tasks", _, "browser", "snapshot" | "screenshot"]
                | ["tasks", _, "delegations", _]
                | [
                    "tasks",
                    _,
                    "session",
                    "context" | "history" | "config" | "compact" | "processes"
                ]
                | ["radar", "scanners"]
                | ["projects", _, "radar"]
                | ["projects", _, "radar", "channels", _]
                | ["projects", _, "radar", "findings"]
                | ["projects", _, "radar", "findings", _, "evidence"]
                | ["operations", _]
        ),
        Method::DELETE => matches!(
            parts.as_slice(),
            ["race-criteria", _]
                | ["tasks", _]
                | ["extensions", "feishu" | "slack"]
                | ["connectors", "feishu" | "slack", "setup"]
                | ["subscriptions", _, "accounts", _]
                | ["subscriptions", _, "accounts", _, "login"]
                | ["providers", _]
                | ["agents", _, "defaults"]
                | ["agents", "registrations", _]
                | ["projects", _, "card-extensions"]
                | ["tasks", _, "browser"]
                | ["topics", _, "archive"]
                | ["topics", _, "sources", _]
        ),
        Method::PUT => matches!(
            parts.as_slice(),
            ["connectors", "slack", "setup"]
                | ["tasks", _, "file" | "files"]
                | ["projects", _, "orchestrator" | "card-extensions"]
                | ["card-extensions", "defaults"]
                | ["tasks", _, "session", "config"]
                | ["agents", _, "defaults" | "executable" | "launch"]
                | ["providers", "chatgpt", "policy"]
                | ["providers", "chatgpt", "accounts", "order"]
                | ["subscriptions", _, "policy"]
                | ["subscriptions", _, "accounts", "order"]
        ),
        Method::PATCH => matches!(
            parts.as_slice(),
            ["tasks", _, "session", "config"]
                | ["session-retention"]
                | ["subscriptions", _, "accounts", _]
                | ["providers", _]
                | ["radar", "scanners", _]
                | ["topics", _]
                | ["projects", _]
                | ["projects", _, "radar"]
                | ["projects", _, "radar", "sources", _]
        ),
        Method::POST => matches!(
            parts.as_slice(),
            ["extensions", "update"]
                | ["session-trash", "purge"]
                | ["extensions", "feishu" | "slack", "install" | "update"]
                | ["connectors", "feishu" | "slack", "install" | "setup"]
                | ["providers"]
                | ["projects"]
                | ["tasks", "read"]
                | ["tasks", _, "reply-review" | "read"]
                | ["tasks", _, "session", "compact" | "prediction"]
                | ["tasks", _, "session", "processes", "stop"]
                | ["providers", _, "login"]
                | ["subscriptions", _, "accounts"]
                | ["subscriptions", _, "accounts", _, "login"]
                | ["git", "update"]
                | ["agents", _, "install" | "update"]
                | ["agents", "registrations"]
                | ["attachments"]
                | ["tasks", _, "file" | "files"]
                | ["tasks", _, "browser", "open" | "click" | "fill"]
                | ["connectors", "gmail", "start" | "finish"]
                | ["connectors", "email", "accounts"]
                | ["topics"]
                | ["topics", _, "sources"]
                | ["topics", _, "card-extensions", "refresh"]
                | [
                    "projects",
                    _,
                    "radar",
                    "sources" | "start" | "stop" | "restart"
                ]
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
                | ["tasks", _, "dispatches" | "races"]
                | ["tasks", _, "dispatches", "rework"]
                | ["topics", _, "races"]
                | ["races", _, "adopt"]
                | ["race-criteria"]
                | ["topics", _, "run" | "archive"]
                | ["tasks"]
                | [
                    "tasks",
                    _,
                    "run" | "reply" | "steer" | "interrupt" | "resume" | "restore"
                ]
                | ["tasks", _, "account" | "switch-agent"]
                | ["projects", _, "account"]
                | ["tasks", _, "requests", _, "respond"]
        ),
        _ => false,
    }
}

async fn forward_file(
    state: State<Arc<App>>,
    Path((id, task)): Path<(String, String)>,
    uri: OriginalUri,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, ApiError> {
    forward(
        state,
        Path((id, format!("tasks/{task}/file"))),
        uri,
        method,
        headers,
        body,
    )
    .await
}

async fn forward_side_history(
    state: State<Arc<App>>,
    Path((id, task)): Path<(String, String)>,
    uri: OriginalUri,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, ApiError> {
    forward(
        state,
        Path((id, format!("tasks/{task}/session/side/history"))),
        uri,
        method,
        headers,
        body,
    )
    .await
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
    // The desktop's host-only proxy also uses shared paths for workspace
    // operations. Administrative operations remain direct-only.
    if mesh::allowed(&method, &path, false)
        && app.peers.mesh.lock().unwrap().routes.contains_key(&id)
    {
        let actor = mesh::Actor {
            subject: own_host(&app)?,
            ..Default::default()
        };
        return mesh::forward(
            State(app),
            axum::Extension(actor),
            Path((id, path)),
            OriginalUri(uri),
            method,
            headers,
            body,
        )
        .await;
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
    let request = app
        .peers
        .forward(&peer, method, &route, body, key.as_deref());
    // A first install may download Node. The destination completes a reserved
    // operation even if the original request ends. Never replay the write.
    let result = if let Some(key) = key.as_ref().filter(|_| path.starts_with("extensions/")) {
        use std::time::Duration;
        match tokio::time::timeout(Duration::from_secs(30), request).await {
            Ok(result) => result,
            Err(_) => {
                let receipt = format!("/v1/operations/{key}");
                loop {
                    let Ok((StatusCode::OK, bytes, _)) = app
                        .peers
                        .forward(&peer, Method::GET, &receipt, Bytes::new(), None)
                        .await
                    else {
                        break Err(Failure::Unknown);
                    };
                    let value: Value = serde_json::from_slice(&bytes).map_err(internal)?;
                    match value["state"].as_str() {
                        Some("finished") => {
                            let status = StatusCode::from_u16(
                                value["status"].as_u64().unwrap_or(500) as u16,
                            )
                            .map_err(internal)?;
                            return Ok((status, Json(value["result"].clone())).into_response());
                        }
                        Some("pending") => tokio::time::sleep(Duration::from_secs(1)).await,
                        _ => break Err(Failure::Unknown),
                    }
                }
            }
        }
    } else {
        request.await
    };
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
