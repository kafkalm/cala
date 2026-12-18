//! Cala Pair discovery is independent of the transport chosen by Cala Relay.
use super::pairing::db_error as internal;
use super::*;
use std::time::Duration;
use uuid::Uuid;

static GENERATE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(super) fn routes(app: Arc<App>) -> Router<Arc<App>> {
    Router::new()
        .route("/v1/peers/code/preview", post(preview))
        .route("/v1/peers/code", post(connect))
        .route_layer(middleware::from_fn_with_state(
            app.clone(),
            pairing::host_only,
        ))
        .merge(
            Router::new()
                .route("/v1/pairing/code", get(status).post(create).delete(cancel))
                .route_layer(middleware::from_fn_with_state(
                    app.clone(),
                    receipts::record,
                ))
                .route_layer(middleware::from_fn_with_state(app, auth)),
        )
        .route("/v1/pairing/code/claim", post(browser_claim))
}

async fn reachable(client: &reqwest::Client, base: &'static str) -> bool {
    client
        .get(format!("{base}/v1/pair/health"))
        .timeout(Duration::from_secs(3))
        .send()
        .await
        .is_ok_and(|r| r.status().is_success())
}
async fn exchange(method: reqwest::Method, path: &str, body: Value) -> Result<Value, ApiError> {
    let client = reqwest::Client::builder()
        .user_agent(concat!("Cala/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| ApiError(StatusCode::BAD_GATEWAY, e.to_string()))?;
    let bases = if let Ok(url) = std::env::var("CALA_PAIR_URL") {
        vec![url.trim_end_matches('/').to_string()]
    } else {
        // Both entries point at the same registry. Select by actual reachability,
        // without borrowing or changing the peer's Relay preference.
        let cn = "https://cala.net.cn";
        let global = "https://cala.now";
        let first = tokio::select! {
            ok=reachable(&client,cn)=>if ok {cn} else {global},
            ok=reachable(&client,global)=>if ok {global} else {cn},
        };
        vec![
            first.into(),
            if first == cn {
                global.into()
            } else {
                cn.into()
            },
        ]
    };
    for base in bases {
        let response = client
            .request(method.clone(), format!("{base}/v1/pair/{path}"))
            .json(&body)
            .send()
            .await;
        if let Ok(response) = response {
            let status = response.status();
            if status.is_server_error() {
                continue;
            }
            if let Ok(value) = response.json::<Value>().await {
                if status.is_success() {
                    return Ok(value);
                }
                return Err(ApiError(
                    status,
                    value["error"].as_str().unwrap_or("Pairing failed").into(),
                ));
            }
        }
    }
    Err(ApiError(
        StatusCode::BAD_GATEWAY,
        "Cala Pair is unavailable. Try again.".into(),
    ))
}
fn saved(app: &App) -> Result<Option<Value>, ApiError> {
    let conn = app.db.0.lock().unwrap();
    use rusqlite::OptionalExtension;
    let data: Option<String> = conn
        .query_row(
            "SELECT data FROM pairing_short_code WHERE singleton=1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(internal)?;
    Ok(data.and_then(|s| serde_json::from_str(&s).ok()))
}
type Caller = Option<axum::Extension<mesh::Actor>>;

// Only the owner and controllers paired directly to this Core can invite members.
// A peer, a forwarded request, or a grant introduced by another Core cannot.
fn can_invite(app: &App, caller: &Caller) -> Result<bool, ApiError> {
    let Some(axum::Extension(actor)) = caller else {
        return Ok(false);
    };
    if actor.peer || actor.delegated || actor.flow.is_some() {
        return Ok(false);
    }
    let host = peers::own_host(app)?;
    Ok(actor.device.is_empty()
        || actor
            .subject
            .split_once('.')
            .is_some_and(|(issuer, _)| issuer == host))
}

async fn status(State(app): State<Arc<App>>, caller: Caller) -> ApiResult {
    let can_mesh = can_invite(&app, &caller)?;
    let mut row = current(&app, can_mesh)?;
    row["can_mesh"] = json!(can_mesh);
    Ok(Json(row))
}

fn current(app: &App, can_mesh: bool) -> Result<Value, ApiError> {
    use rusqlite::OptionalExtension;
    let conn = app.db.0.lock().unwrap();
    let row = conn
        .query_row(
            "SELECT data, EXISTS(
             SELECT 1 FROM pairing_invites i WHERE i.digest=s.digest AND i.expires_at>unixepoch()
         ), unixepoch() FROM pairing_short_code s WHERE singleton=1",
            [],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, bool>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            },
        )
        .optional()
        .map_err(internal)?;
    let Some((data, active, now)) = row else {
        return Ok(json!({"state":"inactive"}));
    };
    let row: Value = serde_json::from_str(&data)
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    if active && row["mesh"] == true && !can_mesh {
        return Err(mesh::denied());
    }
    let mut result = public(&row);
    if !active {
        result["paired_name"] = row["paired_name"].clone();
        result["state"] = json!(if result["expires_at"].as_i64().unwrap_or(0) > now {
            "paired"
        } else {
            "expired"
        });
    }
    Ok(result)
}
fn public(row: &Value) -> Value {
    json!({
        "mesh": row["mesh"] == true,
        "kind": device_info::kind(),
        "host_name": row["host_name"],
        "code": row["code"],
        "expires_at": row["expires_at"],
        "state": "active",
    })
}
pub(super) fn device_name() -> String {
    (std::env::var("CALA_DEVICE_NAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .or_else(|| {
            std::process::Command::new("hostname")
                .output()
                .ok()
                .filter(|o| o.status.success())
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .map(|s| s.trim().to_owned())
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Cala computer".into()))
    .chars()
    .take(32)
    .collect()
}
async fn create(
    State(app): State<Arc<App>>,
    Query(mode): Query<mesh::Mode>,
    caller: Caller,
) -> ApiResult {
    let _lock = GENERATE.lock().await;
    let can_mesh = can_invite(&app, &caller)?;
    if mode.mesh && !can_mesh {
        return Err(mesh::denied());
    }
    let current = current(&app, can_mesh)?;
    if current["state"] == "active" && current["mesh"] == mode.mesh {
        return Ok(Json(current));
    }
    if let Some(old) = saved(&app)? {
        revoke_local(&app)?;
        let _ = exchange(reqwest::Method::DELETE, "codes", old).await;
    }
    let Json(mut invitation) =
        mesh::mark_invite(&app, pairing::new_invite(&app)?, mode.mesh, None)?;
    // Cala Pair forwards the payload unchanged. Only the issuing Core grants access.
    invitation["qr_payload"]["mesh"] = json!(mode.mesh);
    invitation["qr_payload"]["kind"] = json!(device_info::kind());
    let owner = Uuid::new_v4().simple().to_string();
    let name = device_name();
    let payload = json!({
        "owner": owner,
        "name": name.chars().take(80).collect::<String>(),
        "expires_at": invitation["expires_at"],
        "qr_payload": invitation["qr_payload"],
    });
    let result = exchange(reqwest::Method::POST, "codes", payload).await;
    let digest = pairing::digest(invitation["qr_payload"]["code"].as_str().unwrap());
    let mut row = match result {
        Ok(row) => row,
        Err(e) => {
            app.db
                .0
                .lock()
                .unwrap()
                .execute("DELETE FROM pairing_invites WHERE digest=?1", [digest])
                .map_err(internal)?;
            return Err(e);
        }
    };
    row["mesh"] = json!(mode.mesh);
    row["host_name"] = json!(name);
    row["owner"] = json!(owner);
    app.db
        .0
        .lock()
        .unwrap()
        .execute(
            "INSERT OR REPLACE INTO pairing_short_code VALUES(1,?1,?2)",
            rusqlite::params![row.to_string(), digest],
        )
        .map_err(internal)?;
    Ok(Json(public(&row)))
}
fn revoke_local(app: &App) -> Result<(), ApiError> {
    app.db.0.lock().unwrap().execute_batch("DELETE FROM pairing_invites WHERE digest IN (SELECT digest FROM pairing_short_code); DELETE FROM pairing_short_code;").map_err(internal)?;
    Ok(())
}
async fn cancel(State(app): State<Arc<App>>, caller: Caller) -> ApiResult {
    let _lock = GENERATE.lock().await;
    current(&app, can_invite(&app, &caller)?)?;
    if let Some(row) = saved(&app)? {
        revoke_local(&app)?;
        let _ = exchange(reqwest::Method::DELETE, "codes", row).await;
    }
    Ok(Json(json!({"state":"inactive"})))
}
#[derive(Deserialize)]
struct Input {
    code: String,
    #[serde(default)]
    allow_control: bool,
    #[serde(default)]
    mesh: bool,
    expected_host: Option<String>,
}
async fn resolve(code: &str) -> Result<Value, ApiError> {
    let code: String = code
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect();
    if code.len() != 8 || !code.bytes().all(|c| c.is_ascii_digit()) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Enter an eight-digit code".into(),
        ));
    }
    exchange(reqwest::Method::POST, "resolve", json!({"code":code})).await
}
// Resolving a code never consumes it or creates a grant in either direction.
async fn preview(State(app): State<Arc<App>>, Json(input): Json<Input>) -> ApiResult {
    let row = resolve(&input.code).await?;
    let offer = &row["qr_payload"];
    if offer["host_id"] == peers::own_host(&app)? {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Cannot pair host with itself".into(),
        ));
    }
    Ok(Json(json!({
        "host_id":offer["host_id"], "name":row["name"], "kind":offer["kind"],
        "mesh":offer["mesh"] == true, "local_name":device_name(), "local_kind":device_info::kind()
    })))
}

async fn connect(State(app): State<Arc<App>>, Json(input): Json<Input>) -> ApiResult {
    let row = resolve(&input.code).await?;
    // Pin the confirmation to the machine and mode shown, even if the short code was reissued.
    let allow_control = if let Some(expected) = &input.expected_host {
        let offer = &row["qr_payload"];
        if offer["host_id"] != expected.as_str() || (offer["mesh"] == true) != input.mesh {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Invalid or expired pairing invite".into(),
            ));
        }
        input.mesh
    } else {
        // Older callers provide the return permission explicitly.
        input.allow_control
    };
    let invitation = serde_json::from_value(row["qr_payload"].clone())
        .map_err(|e| ApiError(StatusCode::BAD_GATEWAY, e.to_string()))?;
    peers::pair_with_permission(
        State(app),
        Json(peers::Pair {
            qr_payload: invitation,
            name: row["name"].as_str().unwrap_or("Cala computer").into(),
            device_name: device_name(),
        }),
        allow_control,
        input.mesh,
    )
    .await
}
// A browser on this Core may exchange its short code, never use this endpoint
// to pair a different host or obtain the host's management credential.
async fn browser_claim(State(app): State<Arc<App>>, Json(input): Json<Input>) -> ApiResult {
    let row = resolve(&input.code).await?;
    let own = app.db.host_id().map_err(internal)?;
    if row["qr_payload"]["host_id"].as_str() != Some(&own) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Open Cala on the computer displaying this code".into(),
        ));
    }
    pairing::claim(
        State(app),
        Json(pairing::Claim {
            code: row["qr_payload"]["code"]
                .as_str()
                .unwrap_or_default()
                .into(),
            device_name: "Browser".into(),
            host_id: None,
            reverse: None,
        }),
    )
    .await
}
