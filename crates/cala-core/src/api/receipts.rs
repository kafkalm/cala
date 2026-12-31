//! Optional destination-side receipts. Reserve before crossing the CLI boundary:
//! a timeout or process death can leave an unknown outcome, never a second send.
use super::*;
use crate::sqlite::Db;
use axum::{
    body::{to_bytes, Body, Bytes},
    http::HeaderMap,
};
use rusqlite::{params, OptionalExtension};
use sha2::{Digest, Sha256};
use std::time::Duration;

const DELIVERY_UNKNOWN: u16 = 0;
const MESSAGE_TTL: i64 = 7 * 24 * 60 * 60;
const BATCH: usize = 128;

impl Db {
    pub(crate) fn recover_peer_operations(&self) -> rusqlite::Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        // Task creation commits its receipt in the same transaction as the task.
        // A pending creation never committed, so its caller can safely retry.
        tx.execute(
            "DELETE FROM peer_operations WHERE creates_task=1 AND status IS NULL",
            [],
        )?;
        // Other requests may already have reached the agent when the Host stopped.
        tx.execute(
            "UPDATE peer_operations SET status=? WHERE status IS NULL",
            [DELIVERY_UNKNOWN],
        )?;
        tx.commit()
    }

    fn prune_message_receipts(&self) -> rusqlite::Result<usize> {
        self.0.lock().unwrap().execute(
            "DELETE FROM peer_operations WHERE rowid IN (
                SELECT rowid FROM peer_operations
                WHERE message_finished_at <= unixepoch() - ?1
                ORDER BY message_finished_at LIMIT ?2
            )",
            params![MESSAGE_TTL, BATCH],
        )
    }
}

// Run once on launch and hourly thereafter. Release the writer between batches.
pub(crate) async fn cleanup(app: Arc<App>) {
    let mut shutdown = app.shutdown.subscribe();
    loop {
        let delay = match app.db.prune_message_receipts() {
            Ok(BATCH) => Duration::from_millis(100),
            Ok(_) => Duration::from_secs(3600),
            Err(e) => {
                eprintln!("Message receipt cleanup: {e}");
                Duration::from_secs(3600)
            }
        };
        tokio::select! {
            _ = shutdown.wait_for(|done| *done) => return,
            _ = tokio::time::sleep(delay) => {}
        }
    }
}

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
    let state = if status == Some(DELIVERY_UNKNOWN) {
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
    Path(id): Path<uuid::Uuid>,
) -> Result<Response, ApiError> {
    // Match the canonical key stored on dispatch, including Swift UUIDs.
    let id = id.to_string();
    let (_, status, body) = read(&app.db.0.lock().unwrap(), &id)
        .map_err(peers::internal)?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "No operation receipt".into()))?;
    Ok(Json(json!({"operation_id":id,"state":match status{None=>"pending",Some(DELIVERY_UNKNOWN)=>"delivery_unknown",_=>"finished"},
        "status":status.filter(|n|*n!=DELIVERY_UNKNOWN),"result":body.and_then(|b|serde_json::from_slice::<Value>(&b).ok())})).into_response())
}

pub(super) async fn record(
    State(app): State<Arc<App>>,
    req: Request<Body>,
    next: Next,
) -> Result<Response, ApiError> {
    let turn = req.extensions().get::<bot::BotTurn>().cloned();
    let path = req.uri().path();
    let bot_write = matches!(
        path,
        "/v1/schedules"
            | "/v1/bot/schedules"
            | "/v1/bot/watches"
            | "/v1/bot/memory"
            | "/v1/bot/ask"
    ) || path.starts_with("/v1/schedules/")
        || path.starts_with("/v1/bot/schedules/")
        || path.starts_with("/v1/bot/memory/")
        || (path.starts_with("/v1/bot/jobs/") && path.ends_with("/stop"));
    if req.method() == axum::http::Method::GET
        || (turn.is_none()
            && (!req.headers().contains_key("idempotency-key")
                || (!bot_write
                    && !peers::supported(
                        req.method(),
                        req.uri().path().strip_prefix("/v1/").unwrap_or(""),
                    ))))
    {
        return Ok(next.run(req).await);
    }
    let id = key(req.headers())?;
    // A forwarded Bot operation has a mesh flow but no local BotTurn.
    let actor = req.extensions().get::<mesh::Actor>();
    let route = req.extensions().get::<axum::extract::MatchedPath>();
    let message = turn.is_none()
        && actor.is_none_or(|a| a.flow.is_none())
        && matches!(
            route.map(|p| p.as_str()),
            Some("/v1/tasks/{id}/reply" | "/v1/tasks/{id}/steer")
        );
    let (mut parts, body) = req.into_parts();
    let creates_bot_object = turn.is_some()
        && (parts.uri.path().ends_with("/run")
            || matches!(
                parts.uri.path(),
                "/v1/projects" | "/v1/topics" | "/v1/topics/start" | "/v1/tasks" | "/v1/bot/files"
            ));
    parts.extensions.insert(OperationId(id.clone()));
    let body = to_bytes(
        body,
        if parts.uri.path() == "/v1/attachments" {
            crate::attachments::BODY_LIMIT
        } else if parts.uri.path().ends_with("/session/side/history") {
            super::side_chat::IMPORT_LIMIT
        } else if parts.method == axum::http::Method::PUT && parts.uri.path().ends_with("/file") {
            super::preview::EDIT_LIMIT
        } else {
            128 * 1024
        },
    )
    .await
    .map_err(|_| {
        ApiError(
            StatusCode::PAYLOAD_TOO_LARGE,
            "Request body too large".into(),
        )
    })?;
    let mut hash = Sha256::new();
    if let Some(actor) = parts.extensions.get::<mesh::Actor>() {
        if !actor.device.is_empty() || actor.flow.is_some() {
            hash.update(actor.subject.as_bytes());
        }
        if let Some(flow) = &actor.flow {
            hash.update(flow.as_bytes());
        }
    }
    hash.update(parts.uri.to_string());
    hash.update([0]);
    match serde_json::from_slice::<Value>(&body) {
        Ok(value) => hash.update(value.to_string()),
        Err(_) => hash.update(&body),
    }
    let digest = Sha256::new()
        .chain_update(parts.method.as_str())
        .chain_update(hash.finalize())
        .finalize();
    {
        let mut db = app.db.0.lock().unwrap();
        let conn = db.transaction().map_err(peers::internal)?;
        if let Some((stored, status, body)) = read(&conn, &id).map_err(peers::internal)? {
            let same_owner = if let Some(turn) = &turn {
                conn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM bot_operations WHERE id=? AND flow=?)",
                    params![id, turn.flow],
                    |r| r.get::<_, bool>(0),
                )
                .map_err(peers::internal)?
            } else {
                true
            };
            if !same_owner || stored != digest.as_slice() {
                return Err(ApiError(
                    StatusCode::CONFLICT,
                    "Operation ID already used for a different request".into(),
                ));
            }
            return Ok(result(&id, status, body));
        }
        if let Some(turn) = turn {
            let method = parts.method.as_str();
            let path = parts.uri.path();
            // A new model turn may generate a different operation UUID on
            // Retry. Reuse an identical committed write in this failed job,
            // including its original ID when the outcome is still unknown.
            if path != "/v1/bot/progress" {
                let previous=conn.query_row(
                    "SELECT o.id,p.status,p.result FROM bot_flows f JOIN bot_operations o ON f.id=o.flow
                     JOIN peer_operations p ON p.id=o.id WHERE f.id=?1 AND p.fingerprint=?2
                     AND o.rowid>json_extract(f.settings,'$.retryFrom') AND (p.status IS NULL OR p.status=0 OR p.status BETWEEN 200 AND 299)
                     ORDER BY o.rowid DESC LIMIT 1",
                    params![turn.flow,digest.as_slice()],|r|Ok((r.get::<_,String>(0)?,r.get(1)?,r.get(2)?))
                ).optional().map_err(peers::internal)?;
                if let Some((key, status, data)) = previous {
                    return Ok(result(&key, status, data));
                }
            }
            if turn.needs_review(&conn, method, path, &body, &format!("{digest:x}"))? {
                conn.commit().map_err(peers::internal)?;
                return Err(ApiError(StatusCode::PRECONDITION_REQUIRED,
                    "Cala will present this change for confirmation. End this turn now. Only after approval repeat the identical request.".into()));
            }
            let reason = parts
                .headers
                .get("x-cala-reason")
                .and_then(|s| base64::decode(s.as_bytes()).ok())
                .and_then(|b| String::from_utf8(b).ok())
                .map(|s| s.chars().take(320).collect::<String>());
            conn.execute("INSERT INTO bot_operations(id,flow,method,path,reason,anchor)
                VALUES(?1,?2,?3,?4,?5,(SELECT anchor FROM bot_current WHERE flow=?2))
                ON CONFLICT(id) DO UPDATE SET flow=excluded.flow,reason=excluded.reason,anchor=excluded.anchor",
                params![id,turn.flow,method,path,reason]).map_err(peers::internal)?;
        }
        conn.execute(
            "INSERT INTO peer_operations(id,fingerprint,creates_task) VALUES(?,?,?)",
            params![
                id,
                digest.as_slice(),
                matches!(parts.uri.path(), "/v1/tasks" | "/v1/topics/start")
                    || parts.uri.path().ends_with("/races")
            ],
        )
        .map_err(peers::internal)?;
        conn.commit().map_err(peers::internal)?;
    }
    // Finish and persist the original result even if the caller loses its connection.
    tokio::spawn(async move {
        let response = next.run(Request::from_parts(parts, Body::from(body))).await;
        let (parts, body) = response.into_parts();
        let bytes: Bytes = to_bytes(body, 4 * 1024 * 1024)
            .await
            .map_err(peers::internal)?;
        // Only a final acknowledgement or an explicit rejection starts the clock.
        let finished = message
            && ((parts.status.is_success() && parts.status != StatusCode::ACCEPTED)
                || parts.status.is_client_error());
        app.db
            .0
            .lock()
            .unwrap()
            .execute(
                "UPDATE peer_operations SET status=?,result=?,
                     message_finished_at=CASE WHEN ? THEN unixepoch() END WHERE id=?",
                params![parts.status.as_u16(), bytes.as_ref(), finished, id],
            )
            .map_err(peers::internal)?;
        if creates_bot_object {
            bot::job_changed(&app);
        }
        Ok(Response::from_parts(parts, Body::from(bytes)))
    })
    .await
    .map_err(peers::internal)?
}

#[cfg(test)]
#[test]
fn message_retention_is_bounded_and_leaves_unclassified_receipts_alone() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("cala.sqlite");
    // Simulate an existing database with a successful but undated operation.
    {
        let db = Db::open(&path, dir.path())?;
        db.0.lock().unwrap().execute_batch(
            "DROP INDEX message_receipt_age;
             ALTER TABLE peer_operations DROP COLUMN message_finished_at;
             INSERT INTO peer_operations(id, fingerprint, creates_task, status, result)
             VALUES('legacy', x'01', 0, 200, x'02');",
        )?;
    }
    let db = Db::open(&path, dir.path())?;
    {
        let c = db.0.lock().unwrap();
        c.execute_batch(
            "INSERT INTO peer_operations(id, fingerprint, creates_task, status, message_finished_at)
             VALUES ('pending',x'01',0,NULL,NULL),('unknown',x'01',0,0,NULL),
                    ('bot',x'01',0,200,NULL),('create',x'01',1,200,NULL),
                    ('recent',x'01',0,409,unixepoch()-6*86400),
                    ('expired',x'01',0,409,unixepoch()-7*86400);",
        )?;
        c.execute(
            "WITH RECURSIVE batch(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM batch WHERE n<?)
             INSERT INTO peer_operations(id, fingerprint, creates_task, status, message_finished_at)
             SELECT n,x'01',0,200,unixepoch()-8*86400 FROM batch",
            [BATCH],
        )?;
    }
    assert_eq!(db.prune_message_receipts()?, BATCH);
    assert_eq!(db.prune_message_receipts()?, 1);
    assert_eq!(db.prune_message_receipts()?, 0);
    let c = db.0.lock().unwrap();
    for id in ["legacy", "pending", "unknown", "bot", "create", "recent"] {
        assert!(read(&c, id)?.is_some(), "{id}");
    }
    assert!(read(&c, "expired")?.is_none());
    Ok(())
}

#[cfg(test)]
#[test]
fn recovery_releases_uncommitted_creations_and_marks_other_pending_requests_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cala.sqlite");
    let db = Db::open(&path, dir.path()).unwrap();
    db.0.lock()
        .unwrap()
        .execute_batch(
            "INSERT INTO peer_operations(id,fingerprint,creates_task,status,result) VALUES
        ('creation',x'01',1,NULL,NULL), ('message',x'02',0,NULL,NULL),
        ('finished',x'03',1,200,x'04');",
        )
        .unwrap();
    drop(db);
    let db = Db::open(&path, dir.path()).unwrap();
    assert_eq!(
        read(&db.0.lock().unwrap(), "message").unwrap().unwrap().1,
        None
    );
    for _ in 0..2 {
        db.recover_peer_operations().unwrap();
        let conn = db.0.lock().unwrap();
        assert!(read(&conn, "creation").unwrap().is_none());
        assert_eq!(
            read(&conn, "message").unwrap().unwrap().1,
            Some(DELIVERY_UNKNOWN)
        );
        assert_eq!(
            read(&conn, "finished").unwrap().unwrap(),
            (vec![3], Some(200), Some(vec![4]))
        );
    }
}
