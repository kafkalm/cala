use super::*;
use axum::http::Uri;
use rusqlite::params;
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub(super) fn routes(app: Arc<App>) -> Router<Arc<App>> {
    Router::new()
        .route("/v1/pairing/invites", post(invite))
        .route("/v1/pairing/endpoints", axum::routing::put(configure))
        .route("/v1/devices", get(devices))
        .route("/v1/devices/{id}", axum::routing::delete(revoke))
        .route_layer(middleware::from_fn_with_state(app.clone(), host_only))
        .merge(
            Router::new()
                .route("/v1/pairing/endpoints", get(endpoints))
                .route_layer(middleware::from_fn_with_state(app.clone(), auth)),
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
    if bearer(&req) != Some(app.token.as_str()) {
        return unauthorized();
    }
    next.run(req).await
}

fn digest(secret: &str) -> [u8; 32] {
    Sha256::digest(secret.as_bytes()).into()
}

fn db_error(error: rusqlite::Error) -> ApiError {
    eprintln!("Pairing database: {error}");
    ApiError(
        StatusCode::INTERNAL_SERVER_ERROR,
        "Device storage unavailable".into(),
    )
}

pub(super) fn authorized_device(db: &crate::Db, token: &str) -> Result<bool, ApiError> {
    db.0.lock()
        .unwrap()
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM paired_devices WHERE token_digest=?1)",
            [digest(token)],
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

fn read_host(conn: &rusqlite::Connection) -> Result<Host, ApiError> {
    conn.query_row(
        "SELECT host_id, local_url, remote_url FROM pairing_host WHERE singleton=1",
        [],
        |r| {
            Ok(Host {
                host_id: r.get(0)?,
                local_url: r.get(1)?,
                remote_url: r.get(2)?,
            })
        },
    )
    .map_err(db_error)
}

async fn channel(
    State(app): State<Arc<App>>,
    ws: axum::extract::ws::WebSocketUpgrade,
) -> Result<Response, ApiError> {
    let host = app
        .relay
        .clone()
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "Channel disabled".into()))?;
    Ok(ws.on_upgrade(move |ws| host.direct(ws)))
}

async fn host_identity(State(app): State<Arc<App>>) -> Result<impl IntoResponse, ApiError> {
    let host = read_host(&app.db.0.lock().unwrap())?;
    Ok((
        [("cala-peer-protocol", crate::peers::PROTOCOL_VERSION)],
        Json(json!({"host_id": host.host_id})),
    ))
}

async fn endpoints(State(app): State<Arc<App>>) -> ApiResult {
    Ok(Json(json!(read_host(&app.db.0.lock().unwrap())?)))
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
    Ok(Json(json!(read_host(&conn)?)))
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

async fn invite(State(app): State<Arc<App>>, Json(input): Json<InviteRequest>) -> ApiResult {
    let conn = app.db.0.lock().unwrap();
    let host = read_host(&conn)?;
    let urls = match input {
        InviteRequest::Explicit(urls) => urls.validated()?,
        InviteRequest::Saved(_) => Endpoints {
            local_url: host.local_url.ok_or_else(|| {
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
    if let Some(host) = &app.relay {
        if payload["remote_url"].is_null() {
            payload["remote_url"] = json!(host.managed);
        }
        payload["version"] = json!(2);
        payload["relay"] = json!(&host.offer);
    }
    Ok(Json(json!({"expires_at":expires,"qr_payload":payload})))
}

#[derive(Deserialize)]
struct Claim {
    code: String,
    device_name: String,
}

async fn claim(State(app): State<Arc<App>>, Json(input): Json<Claim>) -> ApiResult {
    let name = input.device_name.trim();
    if name.is_empty() || name.len() > 128 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Expected a device name of 1–128 bytes".into(),
        ));
    }
    let mut conn = app.db.0.lock().unwrap();
    let tx = conn.transaction().map_err(db_error)?;
    let consumed = tx
        .execute(
            "DELETE FROM pairing_invites WHERE digest=?1 AND expires_at > unixepoch()",
            [digest(&input.code)],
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
    tx.commit().map_err(db_error)?;
    Ok(Json(json!({"device_id":id,"token":token})))
}

async fn devices(State(app): State<Arc<App>>) -> ApiResult {
    let conn = app.db.0.lock().unwrap();
    let mut stmt = conn
        .prepare("SELECT id,name,paired_at FROM paired_devices ORDER BY paired_at,id")
        .map_err(db_error)?;
    let devices = stmt
        .query_map([], |row| {
            Ok(json!({
                "id": row.get::<_, String>(0)?,
                "name": row.get::<_, String>(1)?,
                "paired_at": row.get::<_, i64>(2)?
            }))
        })
        .map_err(db_error)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(db_error)?;
    Ok(Json(json!({"devices":devices})))
}

async fn revoke(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    let removed = app
        .db
        .0
        .lock()
        .unwrap()
        .execute("DELETE FROM paired_devices WHERE id=?1", [&id])
        .map_err(db_error)?;
    if removed == 0 {
        return Err(ApiError(StatusCode::NOT_FOUND, "Unknown device".into()));
    }
    app.devices_revoked.send_replace(());
    Ok(Json(json!({"id":id})))
}
