//! Optional destination-side receipts. Reserve before crossing the CLI boundary:
//! a timeout or process death can leave an unknown outcome, never a second send.
use super::*;
use axum::{
    body::{to_bytes, Body, Bytes},
    http::HeaderMap,
};
use rusqlite::{params, OptionalExtension};
use sha2::{Digest, Sha256};

pub(super) fn key(headers: &HeaderMap) -> Result<String, ApiError> {
    headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| uuid::Uuid::parse_str(s).ok())
        .map(|id| id.to_string())
        .ok_or_else(|| {
            ApiError(
                StatusCode::BAD_REQUEST,
                "Expected UUID in Idempotency-Key".into(),
            )
        })
}
#[derive(Clone)]
pub(super) struct OperationId(pub String);

type Receipt = (Vec<u8>, Option<u16>, Option<Vec<u8>>);
fn read(conn: &rusqlite::Connection, id: &str) -> rusqlite::Result<Option<Receipt>> {
    conn.query_row(
        "SELECT fingerprint,status,result FROM peer_operations WHERE id=?",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
    .optional()
}
fn result(id: &str, status: Option<u16>, body: Option<Vec<u8>>) -> Response {
    if let (Some(code), Some(bytes)) = (status, body) {
        return (
            StatusCode::from_u16(code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            [(axum::http::header::CONTENT_TYPE, "application/json")],
            bytes,
        )
            .into_response();
    }
    let state = if status == Some(0) {
        "delivery_unknown"
    } else {
        "pending"
    };
    (
        StatusCode::ACCEPTED,
        Json(json!({"operation_id":id,"state":state})),
    )
        .into_response()
}
pub(super) async fn get_receipt(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let (_, status, body) = read(&app.db.0.lock().unwrap(), &id)
        .map_err(peers::internal)?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "No operation receipt".into()))?;
    Ok(Json(json!({"operation_id":id,"state":match status{None=>"pending",Some(0)=>"delivery_unknown",_=>"finished"},
        "status":status.filter(|n|*n!=0),"result":body.and_then(|b|serde_json::from_slice::<Value>(&b).ok())})).into_response())
}

pub(super) async fn record(
    State(app): State<Arc<App>>,
    req: Request<Body>,
    next: Next,
) -> Result<Response, ApiError> {
    if !req.headers().contains_key("idempotency-key")
        || !matches!(
            *req.method(),
            axum::http::Method::POST | axum::http::Method::PATCH
        )
        || !peers::supported(
            req.method(),
            req.uri().path().strip_prefix("/v1/").unwrap_or(""),
        )
    {
        return Ok(next.run(req).await);
    }
    let id = key(req.headers())?;
    let (mut parts, body) = req.into_parts();
    parts.extensions.insert(OperationId(id.clone()));
    let body = to_bytes(body, 128 * 1024).await.map_err(|_| {
        ApiError(
            StatusCode::PAYLOAD_TOO_LARGE,
            "Request body too large".into(),
        )
    })?;
    let mut hash = Sha256::new();
    hash.update(parts.uri.to_string());
    hash.update([0]);
    match serde_json::from_slice::<Value>(&body) {
        Ok(value) => hash.update(value.to_string()),
        Err(_) => hash.update(&body),
    }
    let digest: [u8; 32] = hash.finalize().into();
    {
        let conn = app.db.0.lock().unwrap();
        if let Some((stored, status, body)) = read(&conn, &id).map_err(peers::internal)? {
            if stored != digest {
                return Err(ApiError(
                    StatusCode::CONFLICT,
                    "Operation ID already used for a different request".into(),
                ));
            }
            return Ok(result(&id, status, body));
        }
        conn.execute(
            "INSERT INTO peer_operations(id,fingerprint,creates_task) VALUES(?,?,?)",
            params![
                id,
                digest,
                matches!(parts.uri.path(), "/v1/tasks" | "/v1/topics/start")
            ],
        )
        .map_err(peers::internal)?;
    }
    // Finish and persist the original result even if the caller loses its connection.
    tokio::spawn(async move {
        let response = next.run(Request::from_parts(parts, Body::from(body))).await;
        let (parts, body) = response.into_parts();
        let bytes: Bytes = to_bytes(body, 4 * 1024 * 1024)
            .await
            .map_err(peers::internal)?;
        app.db
            .0
            .lock()
            .unwrap()
            .execute(
                "UPDATE peer_operations SET status=?,result=? WHERE id=?",
                params![parts.status.as_u16(), bytes.as_ref(), id],
            )
            .map_err(peers::internal)?;
        Ok(Response::from_parts(parts, Body::from(bytes)))
    })
    .await
    .map_err(peers::internal)?
}
