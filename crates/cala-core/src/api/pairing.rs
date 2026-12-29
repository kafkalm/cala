use super::*;
use axum::http::Uri;
use rusqlite::params;
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub(super) fn routes(app: Arc<App>) -> Router<Arc<App>> {
    Router::new()
        .route("/v1/pairing/invites", post(invite))
        .route("/v1/pairing/endpoints", axum::routing::put(configure))
        .route(
            "/v1/pairing/cloud",
            get(remote_routes::cloud_status)
                .post(remote_routes::connect_cloud)
                .delete(remote_routes::disconnect_cloud),
        )
        .route("/v1/pairing/routes", get(remote_routes::list))
        .route(
            "/v1/pairing/routes/{kind}",
            put(remote_routes::save).delete(remote_routes::remove),
        )
        .route("/v1/device/keep-awake", put(keep_awake))
        .route("/v1/devices", get(devices))
        .route("/v1/devices/{id}", axum::routing::delete(revoke))
        .route_layer(middleware::from_fn_with_state(app.clone(), host_only))
        .merge(
            Router::new()
                .route("/v1/pairing/endpoints", get(endpoints))
                .route_layer(middleware::from_fn_with_state(app.clone(), auth)),
        )
        .route(
            "/v1/pairing/grants/{id}",
            get(grant_status).delete(release_grant),
        )
        .route("/v1/pairing/channel", get(channel))
        .route("/v1/pairing/host", get(host_identity))
        .route("/v1/pairing/claim", post(claim))
}

pub(super) async fn host_only(
    State(app): State<Arc<App>>,
    req: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let Some(token) = bearer(&req) else {
        return unauthorized();
    };
    if token != app.token {
        return match authorized_device(&app.db, token) {
            Ok(true) => {
                ApiError(StatusCode::FORBIDDEN, "Manage devices on the host".into()).into_response()
            }
            Ok(false) => unauthorized(),
            Err(error) => error.into_response(),
        };
    }
    next.run(req).await
}

// The general auth layer has already checked the grant. A browser pairing
// cannot configure Slack credentials or proxy through another Core.
pub(super) async fn host_or_peer(
    State(app): State<Arc<App>>,
    req: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let Some(token) = bearer(&req) else {
        return unauthorized();
    };
    // auth has already restricted local agent sessions to status and reconnect.
    if token != app.token
        && req
            .extensions()
            .get::<crate::agent_cli::Identity>()
            .is_none()
    {
        let peer=app.db.0.lock().unwrap().query_row(
            "SELECT EXISTS(SELECT 1 FROM paired_devices d JOIN paired_device_hosts h ON h.device_id=d.id WHERE d.token_digest=?)",
            [digest(token)],|row|row.get::<_,bool>(0));
        match peer {
            Ok(true) => (),
            Ok(false) => {
                return ApiError(
                    StatusCode::FORBIDDEN,
                    "Manage Slack on its Core or a paired Core".into(),
                )
                .into_response()
            }
            Err(e) => return db_error(e).into_response(),
        }
    }
    next.run(req).await
}

pub(super) fn digest(secret: &str) -> [u8; 32] {
    Sha256::digest(secret.as_bytes()).into()
}

pub(super) fn db_error(error: rusqlite::Error) -> ApiError {
    eprintln!("Pairing database: {error}");
    ApiError(
        StatusCode::INTERNAL_SERVER_ERROR,
        "Device storage unavailable".into(),
    )
}

// Reuse the grant lookup. Old clients send no model, and reconnects normally
// need only a read. Keep custom labels independent of the device illustration.
pub(super) fn authorize_client(
    app: &App,
    token: &str,
    headers: &axum::http::HeaderMap,
) -> Result<bool, ApiError> {
    use rusqlite::OptionalExtension;
    let owner = digest(token);
    let conn = app.db.0.lock().unwrap();
    let Some((id, current)) = conn
        .query_row(
            "SELECT id,mobile_model FROM paired_devices WHERE token_digest=?",
            [owner],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?)),
        )
        .optional()
        .map_err(db_error)?
    else {
        return Ok(false);
    };
    app.device_activity
        .lock()
        .unwrap()
        .insert(id, std::time::Instant::now());
    if let Some(model @ ("iPhone" | "iPhone Duo" | "iPad" | "Android")) = headers
        .get("x-cala-device-model")
        .and_then(|value| value.to_str().ok())
        .filter(|model| Some(*model) != current.as_deref())
    {
        conn.execute(
            "UPDATE paired_devices SET mobile_model=?1 WHERE token_digest=?2",
            params![model, owner],
        )
        .map_err(db_error)?;
    }
    Ok(true)
}

pub(super) fn authorized_device(db: &crate::Db, token: &str) -> Result<bool, ApiError> {
    authorized_digest(db, digest(token))
}

pub(super) fn authorized_digest(db: &crate::Db, owner: [u8; 32]) -> Result<bool, ApiError> {
    db.0.lock()
        .unwrap()
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM paired_devices WHERE token_digest=?1)",
            [owner],
            |row| row.get(0),
        )
        .map_err(db_error)
}

#[derive(Deserialize)]
struct Endpoints {
    local_url: String,
    remote_url: Option<String>,
}

fn endpoint(value: &str, remote: bool) -> Result<String, ApiError> {
    let uri = value.parse::<Uri>().ok();
    if let Some(uri) = uri {
        if (uri.scheme_str() == Some("https") || (!remote && uri.scheme_str() == Some("http")))
            && uri.host().is_some_and(|h| !h.is_empty())
            && uri.authority().is_some_and(|a| !a.as_str().contains('@'))
            && uri.path() == "/"
            && uri.query().is_none()
            && !value.contains('#')
        {
            return Ok(value.trim_end_matches('/').to_owned());
        }
    }
    Err(ApiError(
        StatusCode::BAD_REQUEST,
        "Expected a host URL (HTTPS for remote access)".into(),
    ))
}

#[derive(serde::Serialize)]
struct Host {
    host_id: String,
    local_url: Option<String>,
    remote_url: Option<String>,
}

fn read_host(app: &App, conn: &rusqlite::Connection) -> Result<Host, ApiError> {
    conn.query_row(
        "SELECT host_id, local_url, remote_url FROM pairing_host WHERE singleton=1",
        [],
        |r| {
            Ok(Host {
                host_id: r.get(0)?,
                local_url: r.get(1)?,
                remote_url: r
                    .get::<_, Option<String>>(2)?
                    .or_else(|| app.remote.https.lock().unwrap().clone()),
            })
        },
    )
    .map_err(db_error)
}

#[derive(Deserialize)]
struct ChannelQuery {
    #[serde(default)]
    probe: bool,
}

async fn channel(
    State(app): State<Arc<App>>,
    Query(query): Query<ChannelQuery>,
    ws: axum::extract::ws::WebSocketUpgrade,
) -> Result<Response, ApiError> {
    if query.probe {
        let id = peers::own_host(&app)?;
        return Ok(ws.on_upgrade(move |mut socket| async move {
            use axum::extract::ws::{CloseFrame, Message};
            if socket.send(Message::Text(id.into())).await.is_ok() {
                let _ = socket
                    .send(Message::Close(Some(CloseFrame {
                        code: 1000,
                        reason: "".into(),
                    })))
                    .await;
                let _ =
                    tokio::time::timeout(std::time::Duration::from_secs(2), socket.recv()).await;
            }
        }));
    }
    let identity = app
        .remote
        .identity
        .get()
        .cloned()
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "Channel disabled".into()))?;
    let addr = *app.remote.addr.get().unwrap();
    Ok(ws.on_upgrade(move |ws| identity.direct(addr, ws)))
}

async fn host_identity(State(app): State<Arc<App>>) -> Result<impl IntoResponse, ApiError> {
    let host = read_host(&app, &app.db.0.lock().unwrap())?;
    Ok((
        [("cala-peer-protocol", crate::peers::PROTOCOL_VERSION)],
        Json(json!({"host_id": host.host_id})),
    ))
}

async fn endpoints(State(app): State<Arc<App>>) -> ApiResult {
    Ok(Json(json!(read_host(&app, &app.db.0.lock().unwrap())?)))
}

impl Endpoints {
    fn validated(self) -> Result<Self, ApiError> {
        Ok(Self {
            local_url: endpoint(&self.local_url, false)?,
            remote_url: self
                .remote_url
                .as_deref()
                .map(|s| endpoint(s, true))
                .transpose()?,
        })
    }
}

async fn configure(State(app): State<Arc<App>>, Json(input): Json<Endpoints>) -> ApiResult {
    let urls = input.validated()?;
    let conn = app.db.0.lock().unwrap();
    conn.execute(
        "UPDATE pairing_host SET local_url=?1, remote_url=?2 WHERE singleton=1",
        params![urls.local_url, urls.remote_url],
    )
    .map_err(db_error)?;
    let host = read_host(&app, &conn)?;
    drop(conn);
    app.refresh_keep_awake().map_err(db_error)?;
    Ok(Json(json!(host)))
}

// {} uses the saved configuration. The original explicit-address request remains valid.
#[derive(Deserialize)]
#[serde(untagged)]
enum InviteRequest {
    Explicit(Endpoints),
    Saved(Empty),
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

async fn invite(
    State(app): State<Arc<App>>,
    Query(mode): Query<mesh::Mode>,
    Json(input): Json<InviteRequest>,
) -> ApiResult {
    mesh::mark_invite(&app, issue(&app, input)?, mode.mesh, None)
}

pub(super) fn new_invite(app: &Arc<App>) -> ApiResult {
    let host = read_host(app, &app.db.0.lock().unwrap())?;
    if host.local_url.is_none() {
        // Clicking Allow is the opt-in. Keep the ordinary local-only startup.
        match enable_lan(app) {
            Ok(_) => (),
            Err(_) if app.remote.relay().is_some() || host.remote_url.is_some() => (),
            Err(error) => return Err(error),
        }
    }
    issue(app, InviteRequest::Saved(Empty {}))
}

fn issue(app: &Arc<App>, input: InviteRequest) -> ApiResult {
    let conn = app.db.0.lock().unwrap();
    let host = read_host(app, &conn)?;
    let relay = app.remote.relay();
    let urls = match input {
        InviteRequest::Explicit(urls) => urls.validated()?,
        InviteRequest::Saved(_) => Endpoints {
            local_url: host
                .local_url
                .or_else(|| host.remote_url.clone())
                .or_else(|| {
                    relay.as_ref().map(|_| {
                        app.feishu
                            .url
                            .get()
                            .cloned()
                            .unwrap_or_else(|| "http://127.0.0.1:4318".into())
                    })
                })
                .ok_or_else(|| {
                    ApiError(
                        StatusCode::CONFLICT,
                        "Configure pairing endpoints first".into(),
                    )
                })?,
            remote_url: host.remote_url,
        },
    };
    let code = Uuid::new_v4().simple().to_string();
    conn.execute(
        "DELETE FROM pairing_invites WHERE expires_at <= unixepoch()",
        [],
    )
    .map_err(db_error)?;
    let expires: i64 = conn
        .query_row(
            "INSERT INTO pairing_invites VALUES (?1, unixepoch()+300) RETURNING expires_at",
            [digest(&code)],
            |r| r.get(0),
        )
        .map_err(db_error)?;
    let mut payload = json!({"version":1,"host_id":host.host_id,"local_url":urls.local_url,"remote_url":urls.remote_url,"code":code});
    if let Some(host) = relay {
        payload["version"] = json!(2);
        payload["relay"] = json!(&host.offer);
    }
    Ok(Json(json!({"expires_at":expires,"qr_payload":payload})))
}

#[derive(Deserialize)]
pub(super) struct Claim {
    pub code: String,
    pub device_name: String,
    pub host_id: Option<String>,
    pub reverse: Option<crate::peers::Invitation>,
}

pub(super) async fn claim(State(app): State<Arc<App>>, Json(input): Json<Claim>) -> ApiResult {
    if input
        .reverse
        .as_ref()
        .is_some_and(|offer| Some(offer.host_id.as_str()) != input.host_id.as_deref())
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Return invitation must identify the requesting host".into(),
        ));
    }
    let mut credentials = consume(
        &app,
        &input.code,
        &input.device_name,
        input.host_id.as_deref(),
    )?
    .0;
    if let Some(offer) = input.reverse {
        let own = read_host(&app, &app.db.0.lock().unwrap())?.host_id;
        let connected = offer.host_id != own
            && app
                .peers
                .pair(
                    offer,
                    input.device_name,
                    pair_code::device_name(),
                    None,
                    &own,
                )
                .await
                .is_ok();
        credentials["reverse_connected"] = json!(connected);
    }
    Ok(Json(credentials))
}

fn consume(app: &App, code: &str, name: &str, host_id: Option<&str>) -> ApiResult {
    let name = name.trim();
    if name.is_empty() || name.len() > 128 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Expected a device name of 1–128 bytes".into(),
        ));
    }
    let mut conn = app.db.0.lock().unwrap();
    let tx = conn.transaction().map_err(db_error)?;
    let personal = mesh::invitation(&tx, digest(code))?;
    if personal.as_ref().is_some_and(Option::is_some) && host_id.is_some() {
        return Err(mesh::denied());
    }
    let consumed = tx
        .execute(
            "DELETE FROM pairing_invites WHERE digest=?1 AND expires_at > unixepoch()",
            [digest(code)],
        )
        .map_err(db_error)?;
    if consumed == 0 {
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "Invalid or expired pairing invite".into(),
        ));
    }
    let id = Uuid::new_v4().to_string();
    let token = Uuid::new_v4().simple().to_string();
    tx.execute(
        "INSERT INTO paired_devices (id,name,token_digest) VALUES (?1,?2,?3)",
        params![id, name, digest(&token)],
    )
    .map_err(db_error)?;
    tx.execute(
        "UPDATE pairing_short_code SET data=json_set(data,'$.paired_name',?1) WHERE digest=?2",
        params![name, digest(code)],
    )
    .map_err(db_error)?;
    if let Some(host) = host_id.filter(|host| Uuid::parse_str(host).is_ok()) {
        tx.execute(
            "INSERT INTO paired_device_hosts(device_id,host_id) VALUES(?1,?2)",
            params![id, host],
        )
        .map_err(db_error)?;
    }
    let mut result = json!({"device_id":id,"token":token});
    if let Some(subject) = personal {
        let root = mesh::identity(&tx)?;
        let origin = read_host(app, &tx)?.host_id;
        let subject = subject.unwrap_or_else(|| format!("{origin}.{id}"));
        mesh::allow(&tx, &id, &subject)?;
        result["mesh_id"] = json!(root);
        result["subject"] = json!(subject);
    }
    tx.commit().map_err(db_error)?;
    Ok(Json(result))
}

async fn devices(State(app): State<Arc<App>>) -> ApiResult {
    let conn = app.db.0.lock().unwrap();
    // Visible mobile workspaces poll every 1.2–3.5s. Allow several missed polls.
    let mut activity = app.device_activity.lock().unwrap();
    activity.retain(|_, seen| seen.elapsed().as_secs() < 20);
    let mut stmt = conn
        .prepare("SELECT d.id,d.name,d.paired_at,h.host_id,EXISTS(SELECT 1 FROM mesh_grants WHERE device=d.id),d.mobile_model FROM paired_devices d LEFT JOIN paired_device_hosts h ON h.device_id=d.id ORDER BY d.paired_at,d.id")
        .map_err(db_error)?;
    let devices = stmt
        .query_map([], |row| {
            let id: String = row.get(0)?;
            let name: String = row.get(1)?;
            let model: Option<String> = row.get(5)?;
            // Old clients prefixed their default labels. Preserve custom names.
            let label = match name.strip_prefix("Cala ").unwrap_or(&name) {
                default @ ("iPhone" | "iPhone Duo" | "iPad" | "Android") => {
                    model.as_deref().unwrap_or(default)
                }
                _ => &name,
            };
            Ok(json!({
                "id": id,
                "online": activity.contains_key(&id),
                "name": label,
                "paired_at": row.get::<_, i64>(2)?,
                "host_id": row.get::<_, Option<String>>(3)?, "mesh":row.get::<_,bool>(4)?,
                "mobile_model": model
            }))
        })
        .map_err(db_error)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(db_error)?;
    let mut result = json!({"devices":devices});
    if cfg!(target_os = "macos") {
        result["keep_awake"] = app.awake.status();
    }
    Ok(Json(result))
}

#[derive(Deserialize)]
struct KeepAwake {
    enabled: bool,
}

async fn keep_awake(State(app): State<Arc<App>>, Json(input): Json<KeepAwake>) -> ApiResult {
    if !cfg!(target_os = "macos") {
        return Err(ApiError(
            StatusCode::NOT_FOUND,
            "Unsupported platform".into(),
        ));
    }
    app.db
        .0
        .lock()
        .unwrap()
        .execute(
            "UPDATE pairing_host SET keep_awake=?1 WHERE singleton=1",
            [input.enabled],
        )
        .map_err(db_error)?;
    app.refresh_keep_awake().map_err(db_error)?;
    Ok(Json(app.awake.status()))
}

// A generic 401 can come from a proxy or an older Core. Only confirm a revocation
// to the holder of the exact credential that the owner removed.
async fn grant_status(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    request: Request<axum::body::Body>,
) -> Result<Response, ApiError> {
    use rusqlite::OptionalExtension;
    let Some(token) = bearer(&request) else {
        return Ok(unauthorized());
    };
    let conn = app.db.0.lock().unwrap();
    let state = conn
        .query_row(
            "SELECT 'active' FROM paired_devices WHERE id=?1 AND token_digest=?2
         UNION ALL SELECT 'revoked' FROM revoked_pairing_grants WHERE id=?1 AND token_digest=?2",
            params![id, digest(token)],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(db_error)?;
    let Some(state) = state else {
        return Ok(unauthorized());
    };
    let status = if state == "active" {
        StatusCode::OK
    } else {
        StatusCode::GONE
    };
    let host = read_host(&app, &conn)?;
    Ok((
        status,
        Json(json!({"host_id":host.host_id,"device_id":id,"state":state})),
    )
        .into_response())
}

async fn revoke(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    let subject = {
        let mut conn = app.db.0.lock().unwrap();
        let tx = conn.transaction().map_err(db_error)?;
        let subject = mesh::revoke_subject(&tx, &id)?;
        let removed = tx.execute(
        "INSERT INTO revoked_pairing_grants(id,token_digest) SELECT id,token_digest FROM paired_devices WHERE id=?1",
        [&id],
    ).map_err(db_error)?;
        if removed == 0 {
            return Err(ApiError(StatusCode::NOT_FOUND, "Unknown device".into()));
        }
        tx.execute("DELETE FROM paired_devices WHERE id=?1", [&id])
            .map_err(db_error)?;
        tx.commit().map_err(db_error)?;
        subject
    };
    app.devices_revoked.send_replace(());
    if let Some(subject) = subject {
        mesh::announce_revocation(&app, &subject).await;
    }
    Ok(Json(json!({"id":id})))
}

// Only the matching grant can be surrendered. Its digest is sufficient for
// release but cannot authenticate ordinary Core requests.
async fn release_grant(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: axum::http::HeaderMap,
) -> ApiResult {
    let proof = headers
        .get("cala-release-proof")
        .and_then(|v| v.to_str().ok())
        .filter(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| ApiError(StatusCode::UNAUTHORIZED, "Missing release proof".into()))?;
    let mut db = app.db.0.lock().unwrap();
    let tx = db.transaction().map_err(db_error)?;
    let removed = tx
        .execute(
            "DELETE FROM paired_devices WHERE id=?1 AND lower(hex(token_digest))=?2",
            params![id, proof],
        )
        .map_err(db_error)?;
    if removed == 0
        && tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM paired_devices WHERE id=?)",
                [&id],
                |r| r.get::<_, bool>(0),
            )
            .map_err(db_error)?
    {
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "Incorrect release proof".into(),
        ));
    }
    tx.execute(
        "DELETE FROM revoked_pairing_grants WHERE id=?1 AND lower(hex(token_digest))=?2",
        params![id, proof],
    )
    .map_err(db_error)?;
    tx.commit().map_err(db_error)?;
    if removed > 0 {
        app.devices_revoked.send_replace(());
    }
    Ok(Json(json!({"device_id":id,"state":"released"})))
}

// Expose the same authenticated router on the LAN only after explicit pairing opt-in.
// Persist that choice so existing paired computers reconnect after a restart.
pub(crate) fn enable_lan(app: &Arc<App>) -> Result<String, ApiError> {
    let mut active = app.pairing_lan.lock().unwrap();
    if let Some(url) = active.as_ref() {
        return Ok(url.clone());
    }
    let bind = std::env::var("CALA_LISTEN").unwrap_or_else(|_| "127.0.0.1:4318".into());
    let addr: std::net::SocketAddr = bind.parse().map_err(|_| {
        ApiError(
            StatusCode::CONFLICT,
            "Configure pairing endpoints first".into(),
        )
    })?;
    let ip = lan_ip().ok_or_else(|| {
        ApiError(
            StatusCode::CONFLICT,
            "Configure pairing endpoints first".into(),
        )
    })?;
    let url = format!(
        "http://{}:{}",
        if addr.ip().is_loopback() || addr.ip().is_unspecified() {
            ip
        } else {
            addr.ip()
        },
        addr.port()
    );
    if addr.ip().is_loopback() {
        let listener =
            std::net::TcpListener::bind((ip, addr.port())).map_err(anyhow::Error::from)?;
        listener
            .set_nonblocking(true)
            .map_err(anyhow::Error::from)?;
        let listener = tokio::net::TcpListener::from_std(listener).map_err(anyhow::Error::from)?;
        let router = super::router(app.clone());
        tokio::spawn(async move {
            if let Err(error) = axum::serve(listener, router).await {
                eprintln!("Pairing LAN: {error}");
            }
        });
    }
    std::fs::write(app.data.join("pairing-lan"), b"enabled\n").map_err(anyhow::Error::from)?;
    app.db
        .0
        .lock()
        .unwrap()
        .execute(
            "UPDATE pairing_host SET local_url=?1 WHERE singleton=1",
            [&url],
        )
        .map_err(db_error)?;
    *active = Some(url.clone());
    Ok(url)
}

fn lan_ip() -> Option<std::net::IpAddr> {
    #[cfg(target_os = "macos")]
    {
        let route = std::process::Command::new("/sbin/route")
            .args(["-n", "get", "default"])
            .output()
            .ok()?;
        let text = std::str::from_utf8(&route.stdout).ok()?;
        let interface = text
            .lines()
            .find_map(|line| line.trim().strip_prefix("interface:"))
            .map(str::trim)?;
        let address = std::process::Command::new("/usr/sbin/ipconfig")
            .args(["getifaddr", interface])
            .output()
            .ok()?;
        std::str::from_utf8(&address.stdout)
            .ok()?
            .trim()
            .parse()
            .ok()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
        // The default route's gateway bypasses VPN split routes to public IPs.
        let routes = std::fs::read_to_string("/proc/net/route").ok()?;
        let gateway = routes.lines().skip(1).find_map(|line| {
            let cols: Vec<_> = line.split_whitespace().collect();
            if cols.get(1) != Some(&"00000000") {
                return None;
            }
            let gateway = u32::from_str_radix(cols.get(2)?, 16).ok()?;
            (gateway != 0).then(|| std::net::Ipv4Addr::from(gateway.to_le_bytes()))
        })?;
        socket.connect((gateway, 53)).ok()?;
        Some(socket.local_addr().ok()?.ip())
    }
}
