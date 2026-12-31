//! One-hop workspace delegation. The existing administrative proxy stays host-only.
use super::*;
use crate::peers::Failure;
use axum::{
    body::{Body, Bytes},
    extract::OriginalUri,
    http::{HeaderMap, Method},
    Extension,
};
use pairing::db_error as db;
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use cala_mesh::routing::{self, HOSTS as PREFIX};

#[test]
fn delegated_session_changes_follow_bot_permissions() {
    for (method, tail) in [
        (Method::PATCH, "tasks/a/session/config"),
        (Method::DELETE, "tasks/a"),
    ] {
        assert_eq!(
            bot_path(&method, &format!("{PREFIX}host/{tail}")),
            Some(format!("/v1/{tail}"))
        );
    }
    assert!(!allowed(&Method::PATCH, "tasks/a", true));
    assert!(!allowed(&Method::DELETE, "tasks/a/session/config", true));
}

#[derive(Deserialize, Default)]
pub(super) struct Mode {
    #[serde(default)]
    pub mesh: bool,
}

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/v1/workspace/v2", get(directory))
        .route(
            "/v1/mesh/spaces/{id}/snapshot",
            get(federation::direct_snapshot),
        )
        .route("/v1/mesh/memory", get(mesh_memory::list))
        .route("/v1/mesh/board", get(workspace::snapshot))
        .route("/v1/mesh/identity", get(info))
        .route("/v1/mesh/introduce", post(introduce))
        .route("/v1/mesh/revoke", post(revoke))
        .route(
            "/v1/workspace/v2/hosts/{host}/{*path}",
            get(forward)
                .post(forward)
                .put(forward)
                .patch(forward)
                .delete(forward)
                .layer(DefaultBodyLimit::max(crate::attachments::BODY_LIMIT)),
        )
}
pub(super) fn management(app: Arc<App>) -> Router<Arc<App>> {
    Router::new()
        .route("/v1/devices/{id}/mesh", put(membership))
        .route_layer(middleware::from_fn_with_state(app, pairing::host_only))
}
pub(super) fn denied() -> ApiError {
    ApiError(StatusCode::FORBIDDEN, "Cala Mesh access denied".into())
}

pub(super) fn identity(c: &Connection) -> Result<String, ApiError> {
    c.query_row(
        "SELECT coalesce((SELECT id FROM mesh_identity),host_id) FROM pairing_host",
        [],
        |r| r.get(0),
    )
    .map_err(db)
}
pub(super) fn mark_invite(
    app: &App,
    invite: Json<Value>,
    mesh: bool,
    subject: Option<&str>,
) -> ApiResult {
    if mesh {
        let c = app.db.0.lock().unwrap();
        let code = invite.0["qr_payload"]["code"].as_str().ok_or_else(denied)?;
        c.execute(
            "INSERT INTO mesh_invites VALUES(?,?)",
            params![pairing::digest(code), subject],
        )
        .map_err(db)?;
    }
    Ok(invite)
}
pub(super) fn invitation(
    c: &Connection,
    digest: [u8; 32],
) -> Result<Option<Option<String>>, ApiError> {
    c.query_row(
        "SELECT subject FROM mesh_invites WHERE digest=?",
        [digest],
        |r| r.get(0),
    )
    .optional()
    .map_err(db)
}
pub(super) fn allow(c: &Connection, device: &str, subject: &str) -> Result<(), ApiError> {
    if blocked(c, subject)? {
        return Err(denied());
    }
    c.execute(
        "INSERT OR IGNORE INTO mesh_identity SELECT 1,host_id FROM pairing_host",
        [],
    )
    .map_err(db)?;
    c.execute(
        "INSERT OR IGNORE INTO mesh_grants VALUES(?,?)",
        params![device, subject],
    )
    .map_err(db)?;
    Ok(())
}
fn blocked(c: &Connection, subject: &str) -> Result<bool, ApiError> {
    c.query_row(
        "SELECT EXISTS(SELECT 1 FROM mesh_revoked WHERE subject=?)",
        [subject],
        |r| r.get(0),
    )
    .map_err(db)
}
pub(super) fn block(c: &Connection, subject: &str) -> Result<(), ApiError> {
    if c.execute("INSERT OR IGNORE INTO mesh_revoked VALUES(?)", [subject])
        .map_err(db)?
        == 0
    {
        return Ok(());
    }
    c.execute(
        "DELETE FROM pairing_invites WHERE digest IN
         (SELECT digest FROM mesh_invites WHERE subject=?)",
        [subject],
    )
    .map_err(db)?;
    c.execute(
        "INSERT OR IGNORE INTO revoked_pairing_grants
         SELECT id, token_digest FROM paired_devices JOIN mesh_grants ON id=device WHERE subject=?",
        [subject],
    )
    .map_err(db)?;
    c.execute(
        "DELETE FROM paired_devices WHERE id IN (SELECT device FROM mesh_grants WHERE subject=?)",
        [subject],
    )
    .map_err(db)?;
    Ok(())
}
pub(super) fn revoke_subject(c: &Connection, id: &str) -> Result<Option<String>, ApiError> {
    let subject: Option<String> = c
        .query_row(
            "SELECT subject FROM mesh_grants WHERE device=?",
            [id],
            |r| r.get(0),
        )
        .optional()
        .map_err(db)?;
    if let Some(s) = &subject {
        c.execute("DELETE FROM mesh_grants WHERE device=?", [id])
            .map_err(db)?;
        block(c, s)?;
    }
    Ok(subject)
}
async fn membership(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(mode): Json<Mode>,
) -> ApiResult {
    let subject = {
        let mut c = app.db.0.lock().unwrap();
        let tx = c.transaction().map_err(db)?;
        let mut subject = tx.query_row(
            "SELECT coalesce((SELECT subject FROM mesh_grants WHERE device=?1), host_id||'.'||?1)
             FROM pairing_host WHERE EXISTS (SELECT 1 FROM paired_devices WHERE id=?1)",
            [&id],
            |r| r.get::<_, String>(0),
        ).optional().map_err(db)?.ok_or_else(denied)?;
        if mode.mesh {
            if blocked(&tx, &subject)? {
                let host = subject.split_once('.').ok_or_else(denied)?.0;
                subject = format!("{host}.{}", Uuid::new_v4());
            }
            allow(&tx, &id, &subject)?;
        } else {
            revoke_subject(&tx, &id)?;
        }
        tx.commit().map_err(db)?;
        subject
    };
    if !mode.mesh {
        announce_revocation(&app, &subject).await;
    }
    Ok(Json(json!({"id":id,"mesh":mode.mesh})))
}

#[derive(Clone, Default)]
pub(super) struct Actor {
    pub device: String,
    pub subject: String,
    pub peer: bool,
    pub delegated: bool,
    pub flow: Option<String>,
}
fn role(c: &Connection, token: &str) -> Result<Option<Actor>, ApiError> {
    c.query_row(
        "SELECT device,subject,EXISTS(SELECT 1 FROM paired_device_hosts WHERE device_id=device)
        FROM mesh_grants JOIN paired_devices ON id=device WHERE token_digest=?",
        [pairing::digest(token)],
        |r| {
            Ok(Actor {
                device: r.get(0)?,
                subject: r.get(1)?,
                peer: r.get(2)?,
                ..Default::default()
            })
        },
    )
    .optional()
    .map_err(db)
}
fn bot_actor(c: &Connection, turn: &bot::BotTurn) -> Result<Actor, ApiError> {
    let mut actor = c
        .query_row(
            "WITH RECURSIVE chain(id,parent) AS (
            SELECT id,parent FROM bot_flows WHERE id=?
            UNION ALL
            SELECT f.id,f.parent FROM bot_flows f JOIN chain ON f.id=chain.parent
         )
         SELECT device,subject FROM mesh_flows JOIN chain ON flow=id LIMIT 1",
            [&turn.flow],
            |r| {
                Ok(Actor {
                    device: r.get(0)?,
                    subject: r.get(1)?,
                    ..Default::default()
                })
            },
        )
        .optional()
        .map_err(db)?
        .ok_or_else(denied)?;
    if !actor.device.is_empty()
        && !c
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM mesh_grants WHERE device=?)",
                [&actor.device],
                |r| r.get::<_, bool>(0),
            )
            .map_err(db)?
    {
        return Err(denied());
    }
    actor.flow = Some(turn.flow.clone());
    Ok(actor)
}
pub(super) fn bot_path(method: &Method, path: &str) -> Option<String> {
    if path.starts_with(PREFIX) {
        let (host, native) = routing::split_target(path)?;
        if !allowed(method, native, true) {
            return None;
        }
        return Some(routing::request_path(host, native, true));
    }
    Some(path.to_owned())
}
#[derive(Clone)]
pub(super) struct Guest;

pub(super) fn authenticate(app: &App, req: &mut Request<Body>) -> Result<(), ApiError> {
    let path = req.uri().path();
    let through = path.starts_with(PREFIX);
    let internal = path.starts_with("/v1/mesh/");
    let actor_header = req.headers().get("cala-mesh-actor");
    let token = bearer(req).ok_or_else(denied)?;
    let owner = token == app.token;
    // Local task assignments have their own source identity, not a paired device.
    let session = req
        .extensions()
        .get::<crate::agent_cli::Identity>()
        .is_some();
    let workspace = path.starts_with("/v1/workspace/")
        || (!session
            && (path.starts_with("/v1/bot/")
                || path.starts_with("/v1/schedules")
                || path.starts_with("/v1/schedule-runs")));
    let writing = req.method() != Method::GET && req.headers().contains_key("idempotency-key");
    if path != "/v1/pairing/code" && !workspace && !internal && !writing && actor_header.is_none() {
        return Ok(());
    }
    let c = app.db.0.lock().unwrap();
    let mut actor = if owner {
        Actor {
            subject: c
                .query_row("SELECT host_id FROM pairing_host", [], |r| r.get(0))
                .map_err(db)?,
            ..Default::default()
        }
    } else if let Some(turn) = req.extensions().get::<bot::BotTurn>() {
        if !through
            && !path.starts_with("/v1/workspace/spaces/")
            && !matches!(
                path,
                "/v1/bot/attention" | "/v1/bot/schedules" | "/v1/schedules"
            )
        {
            return Ok(());
        }
        if !through
            && !c
                .query_row("SELECT EXISTS(SELECT 1 FROM mesh_identity)", [], |r| {
                    r.get::<_, bool>(0)
                })
                .map_err(db)?
        {
            return Ok(());
        }
        bot_actor(&c, turn)?
    } else if let Some(actor) = role(&c, token)? {
        actor
    } else if !through && !internal && actor_header.is_none() {
        if workspace
            && path != "/v1/workspace/v2"
            && c.query_row("SELECT EXISTS(SELECT 1 FROM mesh_identity)", [], |r| {
                r.get::<_, bool>(0)
            })
            .map_err(db)?
        {
            // The old native board remains available. A guest cannot see a
            // personal workspace projection or resume its privileged Flows.
            if path.starts_with("/v1/workspace/spaces/") && path.ends_with("/snapshot") {
                req.extensions_mut().insert(Guest);
            } else {
                return Err(denied());
            }
        }
        return Ok(());
    } else {
        return Err(denied());
    };
    if let Some(raw) = actor_header {
        if !actor.peer {
            return Err(denied());
        }
        let raw = raw.to_str().map_err(|_| denied())?;
        let (subject, flow) = raw.split_once('/').unwrap_or((raw, ""));
        if !valid_subject(subject) || (!flow.is_empty() && Uuid::parse_str(flow).is_err()) {
            return Err(denied());
        }
        actor.subject = subject.into();
        actor.delegated = true;
        actor.flow = (!flow.is_empty()).then(|| flow.to_string());
        if !through
            && !allowed(
                req.method(),
                path.strip_prefix("/v1/").unwrap_or(""),
                actor.flow.is_some(),
            )
        {
            return Err(denied());
        }
    }
    if blocked(&c, &actor.subject)? {
        return Err(denied());
    }
    if through {
        let (_, native) = routing::split_target(path).ok_or_else(denied)?;
        if !allowed(req.method(), native, actor.flow.is_some()) {
            return Err(denied());
        }
    }
    if internal
        && !path.starts_with("/v1/mesh/spaces/")
        && path != "/v1/mesh/identity"
        && !actor.delegated
        && path != "/v1/mesh/memory"
    {
        return Err(denied());
    }
    req.extensions_mut().insert(actor);
    Ok(())
}
fn valid_subject(s: &str) -> bool {
    s.split('.').count() <= 2 && s.split('.').all(|v| Uuid::parse_str(v).is_ok())
}

pub(super) fn allowed(method: &Method, path: &str, bot: bool) -> bool {
    // A phone can reach its selected Core via a gateway. The selected Core
    // still authorizes and routes the write to the original Bot object's owner.
    if let Some((owner, action)) = path
        .strip_prefix("workspace/v2/hosts/")
        .and_then(|s| s.split_once('/'))
    {
        return !bot
            && Uuid::parse_str(owner).is_ok()
            && (if *method == Method::GET {
                action.starts_with("operations/")
            } else {
                action.starts_with("bot/")
            })
            && allowed(method, action, false);
    }
    let p = path.split('/').collect::<Vec<_>>();
    if p.iter().any(|v| {
        v.is_empty()
            || !v
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    }) {
        return false;
    }
    if cala_core::session_access::schedule(method, &p) {
        return !bot || bot::permitted(method, &format!("/v1/{path}"));
    }
    let work = match *method {
        Method::GET => matches!(
            p.as_slice(),
            ["snapshot"
                | "providers"
                | "spaces"
                | "events"
                | "orchestrations"
                | "session-retention"
                | "project-sessions"
                | "tasks"
                | "topics"]
                | ["spaces", _, "snapshot"]
                | ["races", _, "checks", _]
                | ["operations" | "orchestrations" | "races" | "tasks", _]
                | [
                    "tasks",
                    _,
                    "requests" | "result" | "changes" | "git-graph" | "skills" | "files" | "file"
                ]
                | [
                    "tasks",
                    _,
                    "session",
                    "context" | "history" | "compact" | "config" | "processes"
                ]
                | ["topics", _, "sources" | "changes"]
                | [
                    "projects",
                    _,
                    "branches" | "files" | "skills" | "orchestrator"
                ]
        ),
        Method::POST => matches!(
            p.as_slice(),
            ["topics" | "tasks" | "attachments" | "providers"]
                | ["session-trash", "purge"]
                | ["topics", "start"]
                | ["topics", _, "run"]
                | [
                    "tasks",
                    _,
                    "run" | "reply" | "steer" | "interrupt" | "resume" | "restore"
                ]
                | ["tasks", _, "session", "compact"]
                | ["tasks", _, "session", "processes", "stop"]
                | ["tasks", _, "requests", _, "respond"]
        ),
        Method::PATCH => matches!(
            p.as_slice(),
            ["tasks", _, "session", "config"] | ["session-retention"]
        ),
        Method::DELETE => matches!(p.as_slice(), ["tasks", _]),
        _ => false,
    };
    if bot {
        return work && bot::permitted(method, &format!("/v1/{path}"));
    }
    work || match *method {
        Method::GET => matches!(
            p.as_slice(),
            ["agents" | "provider-presets" | "connection-catalog"]
                | ["connectors", "feishu", "groups"]
                | ["providers", "usage"]
                | ["agents", "installations"]
                | ["agents", _, "models" | "defaults"]
                | ["workspace", "activity"]
                | [
                    "bot",
                    "updates"
                        | "agent"
                        | "jobs"
                        | "files"
                        | "operations"
                        | "watches"
                        | "memory"
                        | "client-actions"
                ]
                | ["bot", "files", _]
                | ["mesh", "identity" | "memory" | "board"]
                | ["spaces", _, "monitor" | "token-activity" | "archive"]
                | ["mesh", "spaces", _, "snapshot"]
                | ["topics", _, "card-extensions"]
                | ["tasks", _, "session", "side", _]
        ),
        Method::POST => matches!(
            p.as_slice(),
            ["bot", "send" | "actions" | "watches" | "read"]
                | ["bot", "client-actions", _]
                | ["bot", "jobs", _, "stop"]
                | ["mesh", "introduce" | "revoke"]
                | ["tasks", _, "session", "side", _]
                | ["tasks", _, "session", "prediction"]
                | ["tasks", "read"]
                | ["tasks", _, "reply-review" | "read"]
                | ["races", _, "adopt"]
                | ["race-criteria"]
                | ["topics", _, "races" | "archive"]
        ),
        Method::PUT => matches!(
            p.as_slice(),
            ["bot", "memory" | "agent"] | ["tasks", _, "files"]
        ),
        Method::DELETE => matches!(
            p.as_slice(),
            ["race-criteria", _]
                | ["bot", "memory", _]
                | ["tasks", _, "session", "side", _]
                | ["topics", _, "archive"]
        ),
        _ => false,
    }
}

#[test]
fn paired_devices_can_read_topic_cards_through_a_gateway() {
    let path = "topics/a/card-extensions";
    assert!(allowed(&Method::GET, path, false));
    assert!(!allowed(&Method::GET, path, true));
    assert!(!allowed(&Method::POST, path, false));
}

#[test]
fn gateway_can_deliver_an_owned_bot_write_and_its_receipt() {
    let owner = Uuid::new_v4();
    let prefix = format!("workspace/v2/hosts/{owner}/");
    let route = |action: &str| format!("{prefix}{action}");
    assert!(allowed(&Method::POST, &route("bot/send"), false));
    assert!(allowed(&Method::GET, &route("operations/id"), false));
    assert!(!allowed(&Method::POST, &route("bot/send"), true));
    assert!(!allowed(&Method::GET, &route("bot/files"), false));
    assert!(!allowed(&Method::POST, &route("topics/start"), false));
    assert!(!allowed(&Method::POST, &route("bot/unknown"), false));
    assert!(!allowed(&Method::POST, &route(&route("bot/send")), false));
}

pub(super) async fn forward(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Path((host, path)): Path<(String, String)>,
    OriginalUri(uri): OriginalUri,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, ApiError> {
    let hops = app
        .peers
        .mesh
        .lock()
        .unwrap()
        .routes
        .get(&host)
        .cloned()
        .unwrap_or_else(|| vec![host.clone()]);
    let direct_only = actor.delegated || path.starts_with("mesh/introduce");
    if path == "mesh/memory"
        || path == "mesh/revoke"
        || (path == "mesh/introduce" && (actor.peer || actor.device.is_empty()))
    {
        return Err(denied());
    }
    let key = if method != Method::GET {
        Some(receipts::key(&headers)?)
    } else {
        None
    };
    let mut route = path.clone();
    if let Some(q) = uri.query() {
        route.push('?');
        route.push_str(q);
    }
    if actor.flow.is_some()
        && method == Method::POST
        && matches!(path.as_str(), "tasks" | "topics/start")
    {
        let body: Value = serde_json::from_slice(&body).map_err(anyhow::Error::from)?;
        if body["permission_mode"].is_string() || !body["race"].is_null() {
            return Err(denied());
        }
    }
    let grant = format!("{}/{}", actor.subject, actor.flow.as_deref().unwrap_or(""));
    let routes = routing::plan(&host, &route, &hops, direct_only);
    if routes.is_empty() {
        return Err(denied());
    }
    let mut known = false;
    let mut routes = routes.into_iter().peekable();
    while let Some(route) = routes.next() {
        let Some(peer) = app.peers.get(&route.host) else {
            continue;
        };
        known = true;
        // Check delegation support before sending anything on this path.
        match app
            .peers
            .forward_as(
                &peer,
                Method::GET,
                "/v1/mesh/identity",
                Bytes::new(),
                None,
                Some(&actor.subject),
            )
            .await
        {
            Ok((StatusCode::OK, bytes, _)) => {
                let info: Value = serde_json::from_slice(&bytes).map_err(|_| denied())?;
                if info["host_id"] != route.host || info["version"] != 1 {
                    return Err(denied());
                }
            }
            Err(Failure::Offline | Failure::Unknown) => continue,
            Ok((status, _, _))
                if routing::should_retry("GET", routing::Outcome::Http(status.as_u16())) =>
            {
                continue
            }
            _ => return Err(denied()),
        }
        let result = app
            .peers
            .forward_as(
                &peer,
                method.clone(),
                &route.path,
                body.clone(),
                key.as_deref(),
                Some(&grant),
            )
            .await;
        let outcome = match &result {
            Ok((status, _, _)) => routing::Outcome::Http(status.as_u16()),
            Err(Failure::Offline) => routing::Outcome::BeforeSend,
            Err(Failure::Unknown) => routing::Outcome::Transport,
            Err(Failure::Unauthorized) => return Err(denied()),
        };
        if routes.peek().is_some() && routing::should_retry(method.as_str(), outcome) {
            continue;
        }
        return match result {
            Ok((StatusCode::UNAUTHORIZED, _, _)) | Err(Failure::Unauthorized) => Err(denied()),
            Ok((status, bytes, mime)) => {
                Ok((status, [(axum::http::header::CONTENT_TYPE, mime)], bytes).into_response())
            }
            Err(Failure::Offline) => Err(ApiError(
                StatusCode::SERVICE_UNAVAILABLE,
                "Mesh target offline".into(),
            )),
            Err(Failure::Unknown) => Ok((
                StatusCode::BAD_GATEWAY,
                Json(json!({"state":"delivery_unknown","operation_id":key})),
            )
                .into_response()),
        };
    }
    if !known {
        return Err(ApiError(
            StatusCode::NOT_FOUND,
            "Unknown Mesh target".into(),
        ));
    }
    Err(ApiError(
        StatusCode::SERVICE_UNAVAILABLE,
        "Mesh target offline".into(),
    ))
}

async fn info(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Query(query): Query<std::collections::HashMap<String, String>>,
) -> ApiResult {
    let id = identity(&app.db.0.lock().unwrap())?;
    let mut reply = json!({"mesh_id":id,"host_id":peers::own_host(&app)?,"name":pair_code::device_name(),"version":1});
    if actor.peer && query.contains_key("neighbors") {
        // Advertise only directly linked personal computers. Never advertise routes learned from others.
        let mut linked = vec![];
        for p in app.peers.all() {
            let info = p.info();
            let Some(key) = info["host_id"].as_str() else {
                continue;
            };
            if !mesh_memory::enabled(&app.db.0.lock().unwrap(), key) {
                continue;
            }
            linked.push(json!({"host_id":key,"name":info["name"],"available":info["state"]=="online","via":reply["host_id"],"path":"mesh"}));
        }
        reply["neighbors"] = json!(linked);
    }
    Ok(Json(reply))
}
async fn directory(State(app): State<Arc<App>>, actor: Option<Extension<Actor>>) -> ApiResult {
    let host = peers::own_host(&app)?;
    let mut targets = vec![];
    let mut checks = tokio::task::JoinSet::new();
    if let Some(Extension(actor)) = &actor {
        for peer in app.peers.all() {
            let app = app.clone();
            let subject = actor.subject.clone();
            checks.spawn(async move {
                let mut target = peer.info();
                let result = tokio::time::timeout(
                    std::time::Duration::from_millis(1500),
                    app.peers.forward_as(
                        &peer,
                        Method::GET,
                        "/v1/mesh/identity?neighbors=1",
                        Bytes::new(),
                        None,
                        Some(&subject),
                    ),
                )
                .await;
                match result {
                    Ok(Ok((StatusCode::OK, bytes, _))) => {
                        let info: Value = serde_json::from_slice(&bytes).ok()?;
                        if info["host_id"] != target["host_id"] || info["version"] != 1 {
                            return None;
                        }
                        target["neighbors"] = info["neighbors"].clone();
                        target["mesh_id"] = info["mesh_id"].clone();
                        target["available"] = json!(true);
                    }
                    Ok(Ok((
                        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND,
                        _,
                        _,
                    )))
                    | Ok(Err(Failure::Unauthorized)) => return None,
                    _ => target["available"] = json!(false),
                }
                target.as_object_mut()?.remove("device_id");
                Some(target)
            });
        }
    }
    while let Some(Ok(value)) = checks.join_next().await {
        if let Some(v) = value {
            targets.push(v)
        }
    }
    if actor.is_some() {
        let mut directory = cala_mesh::directory::Directory::discover(&host, targets, |id| {
            app.peers.get(id).is_some()
        });
        targets = directory.targets.clone();
        // Direct-only peers retain the ordinary snapshot cache.
        directory
            .routes
            .retain(|id, hops| hops.iter().any(|hop| hop != id));
        directory.targets.retain(|t| {
            directory
                .routes
                .contains_key(t["host_id"].as_str().unwrap())
        });
        *app.peers.mesh.lock().unwrap() = directory;
    }
    let c = app.db.0.lock().unwrap();
    let id = identity(&c)?;
    let personal = actor.is_some()
        && (!targets.is_empty()
            || c.query_row("SELECT EXISTS(SELECT 1 FROM mesh_identity)", [], |r| {
                r.get::<_, bool>(0)
            })
            .map_err(db)?);
    let subject = actor.as_ref().map(|a| a.subject.as_str());
    Ok(Json(
        json!({"subject":subject,"host_id":host,"name":pair_code::device_name(),"mesh_id":id,"personal":personal,"targets":targets}),
    ))
}

async fn introduce(State(app): State<Arc<App>>, Extension(actor): Extension<Actor>) -> ApiResult {
    if !actor.delegated || !actor.subject.contains('.') {
        return Err(denied());
    }
    mark_invite(&app, pairing::new_invite(&app)?, true, Some(&actor.subject))
}
async fn revoke(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> ApiResult {
    let subject = input["subject"]
        .as_str()
        .filter(|s| valid_subject(s))
        .ok_or_else(denied)?;
    if !actor.delegated || actor.subject != subject.split('.').next().unwrap_or_default() {
        return Err(denied());
    }
    let mut c = app.db.0.lock().unwrap();
    let tx = c.transaction().map_err(db)?;
    if !tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM paired_device_hosts WHERE device_id=? AND host_id=?)",
            params![actor.device, actor.subject],
            |r| r.get::<_, bool>(0),
        )
        .map_err(db)?
    {
        return Err(denied());
    }
    block(&tx, subject)?;
    tx.commit().map_err(db)?;
    app.devices_revoked.send_replace(());
    Ok(Json(json!({"revoked":true})))
}
pub(super) async fn announce_revocation(app: &Arc<App>, subject: &str) {
    let mut jobs = tokio::task::JoinSet::new();
    for peer in app.peers.all() {
        let app = app.clone();
        let body = Bytes::from(json!({"subject":subject}).to_string());
        jobs.spawn(async move {
            let Ok(own) = peers::own_host(&app) else {
                return;
            };
            let _ = app
                .peers
                .forward_as(
                    &peer,
                    Method::POST,
                    "/v1/mesh/revoke",
                    body,
                    None,
                    Some(&own),
                )
                .await;
        });
    }
    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), jobs.join_all()).await;
}
