use super::*;
use crate::model_providers::{key_path, save_key};
use rusqlite::{params, OptionalExtension};

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Create {
    Subscription {
        agent: String,
        name: String,
    },
    Api {
        source: String,
        name: Option<String>,
        protocol: Option<String>,
        base_url: Option<String>,
        project_id: Option<String>,
        api_key: String,
    },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Update {
    name: Option<String>,
    api_key: Option<String>,
}
fn metadata(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    let id: String = r.get(0)?;
    let adapter: String = r.get(2)?;
    let agents = crate::agents::AgentKind::ALL
        .map(|agent| agent.name())
        .into_iter()
        .filter(|a| crate::model_providers::compatible(&id, &adapter, a))
        .collect::<Vec<_>>();
    let mut item = json!({"id":id,"name":r.get::<_,String>(1)?,"agents":agents});
    match adapter.as_str() {
        _ if crate::subscriptions::pool(&id).is_some() => {
            let source = crate::subscriptions::pool(&id).unwrap();
            item["kind"] = json!("subscription");
            item["source"] = json!(source.id);
            item["native_agent"] = json!(source.native.name());
            item["gateway_authorization"] = json!(source.remote.is_some());
            item["actions"] = json!([]);
        }
        "native" | "codex_account" | "claude_account" | "subscription_account" => {
            item["kind"] = json!("subscription");
            item["builtin"] = json!(adapter == "native");
            item["actions"] = if adapter == "native" {
                json!([])
            } else {
                json!(["login"])
            };
        }
        id if id == "anthropic" || crate::model_gateway::preset(id).is_some() => {
            item["kind"] = json!("api");
            item["source"] = json!(if crate::model_gateway::preset(&adapter)
                .is_some_and(|p| p.base.is_some())
            {
                adapter.as_str()
            } else {
                "custom"
            });
            item["base_url"] = json!(r.get::<_, String>(3)?);
            if crate::model_gateway::preset(&adapter).is_none_or(|p| p.base.is_none()) {
                item["protocol"] = json!(if adapter == "responses" {
                    "responses"
                } else {
                    "messages"
                });
            }
            item["actions"] = json!(["rename", "rotate_key", "delete"]);
        }
        _ => return Err(rusqlite::Error::InvalidQuery),
    }
    Ok(item)
}
#[derive(Deserialize)]
pub(super) struct Filter {
    agent: Option<String>,
}
pub(super) async fn list(State(app): State<Arc<App>>, Query(filter): Query<Filter>) -> ApiResult {
    if let Some(agent) = &filter.agent {
        crate::agents::AgentKind::parse(agent)?;
    }
    Ok(Json(
        json!({"providers":catalog(&app, filter.agent.as_deref())?}),
    ))
}

fn catalog(app: &App, agent: Option<&str>) -> Result<Vec<Value>, ApiError> {
    let c = app.db.0.lock().unwrap();
    let mut q = c.prepare("SELECT id,name,adapter,base_url FROM model_connections ORDER BY CASE adapter WHEN 'native' THEN 0 WHEN 'codex_account' THEN 1 ELSE 2 END,name,id").map_err(anyhow::Error::from)?;
    let mut providers = q
        .query_map([], metadata)
        .and_then(|r| r.collect::<rusqlite::Result<Vec<_>>>())
        .map_err(anyhow::Error::from)?;
    providers.retain(|p| {
        p["agents"]
            .as_array()
            .is_some_and(|v| v.iter().any(|x| agent.is_none_or(|a| x == a)))
    });
    Ok(providers)
}

const USAGE_TTL: std::time::Duration = std::time::Duration::from_secs(10 * 60);

pub(crate) struct UsageSnapshot {
    refreshed: tokio::time::Instant,
    catalog: Vec<Value>,
    report: Value,
}

impl UsageSnapshot {
    fn is_fresh(&self, catalog: &[Value]) -> bool {
        self.refreshed.elapsed() < USAGE_TTL && self.catalog == catalog
    }
}

/// Quota reads can start a native CLI, so only this explicit endpoint performs them.
pub(super) async fn usage(State(app): State<Arc<App>>) -> ApiResult {
    use futures_util::{stream, StreamExt};
    // One refresh per execution host, shared by local and paired clients.
    let mut cache = app.provider_usage.lock().await;
    let providers = catalog(&app, None)?;
    if let Some(hit) = cache.as_ref() {
        if hit.is_fresh(&providers) {
            return Ok(Json(hit.report.clone()));
        }
    }
    let metering = if providers.iter().any(|p| p["kind"] == "api") {
        app.db.provider_usage()?
    } else {
        Default::default()
    };
    let host_id: String = app
        .db
        .0
        .lock()
        .unwrap()
        .query_row(
            "SELECT host_id FROM pairing_host WHERE singleton=1",
            [],
            |r| r.get(0),
        )
        .map_err(anyhow::Error::from)?;
    let rows = stream::iter(providers.iter().cloned())
        .map(|mut provider| {
            let app = &app;
            let metering = &metering;
            async move {
                let id = provider["id"].as_str().unwrap();
                if provider["kind"] == "subscription" {
                    provider["quota"] = crate::agents::quota::subscription_quota(app, id).await;
                } else {
                    provider["usage"] = metering
                        .get(id)
                        .cloned()
                        .unwrap_or_else(crate::queries::cards::empty_provider_usage);
                }
                provider
            }
        })
        .buffered(4)
        .collect::<Vec<_>>()
        .await;
    let report = json!({"host_id":host_id,"providers":rows});
    *cache = Some(UsageSnapshot {
        refreshed: tokio::time::Instant::now(),
        catalog: providers,
        report: report.clone(),
    });
    Ok(Json(report))
}
pub(super) async fn login(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    let account = crate::model_providers::account(&id).ok_or_else(|| {
        ApiError(
            StatusCode::BAD_REQUEST,
            "Expected a subscription account".into(),
        )
    })?;
    let source: String = app
        .db
        .0
        .lock()
        .unwrap()
        .query_row(
            "SELECT source FROM subscription_accounts WHERE id=?",
            [account],
            |r| r.get(0),
        )
        .map_err(anyhow::Error::from)?;
    super::subscriptions::login(State(app), Path((source, account.to_owned()))).await
}
fn editable(id: &str) -> Result<(), ApiError> {
    if crate::model_providers::native(id) {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Native login providers cannot be edited or deleted here".into(),
        ));
    }
    Ok(())
}
const OPENROUTER_KEY_URL: &str = "https://openrouter.ai/api/v1/key";

/// Only the executor contacts the key introspection endpoint. Catalogs may be public.
async fn verify_openrouter(url: &str, key: &str) -> Result<(), ApiError> {
    let invalid = || {
        ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "OpenRouter rejected this API key".into(),
        )
    };
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(invalid());
    }
    let unavailable = || {
        ApiError(
            StatusCode::BAD_GATEWAY,
            "Cannot verify the key with OpenRouter. Try again.".into(),
        )
    };
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|_| unavailable())?;
    let response = client.get(url).bearer_auth(key).send().await.map_err(|e| {
        if e.is_timeout() {
            ApiError(
                StatusCode::GATEWAY_TIMEOUT,
                "OpenRouter key verification timed out".into(),
            )
        } else {
            unavailable()
        }
    })?;
    match response.status().as_u16() {
        200 => (),
        401 | 403 => return Err(invalid()),
        429 => {
            return Err(ApiError(
                StatusCode::TOO_MANY_REQUESTS,
                "OpenRouter is rate limiting verification. Try again shortly.".into(),
            ))
        }
        _ => return Err(unavailable()),
    }
    let info: Value = response.json().await.map_err(|_| unavailable())?;
    if !info["data"]["label"].is_string() {
        return Err(unavailable());
    }
    if info["data"]["is_management_key"] == true || info["data"]["is_provisioning_key"] == true {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Use an OpenRouter inference API key instead of a management key".into(),
        ));
    }
    Ok(())
}

pub(super) async fn create(State(app): State<Arc<App>>, Json(body): Json<Create>) -> ApiResult {
    create_at(&app.db, &app.data, body, OPENROUTER_KEY_URL).await
}
async fn create_at(
    db: &crate::sqlite::Db,
    dir: &std::path::Path,
    body: Create,
    key_url: &str,
) -> ApiResult {
    let (source, name, protocol, base_url, project_id, api_key) = match body {
        Create::Api {
            source,
            name,
            protocol,
            base_url,
            project_id,
            api_key,
        } => (source, name, protocol, base_url, project_id, api_key),
        Create::Subscription { agent, name } => {
            if !matches!(agent.as_str(), "codex" | "claude") {
                return Err(ApiError(
                    StatusCode::BAD_REQUEST,
                    "Additional subscription profiles are supported for Codex and Claude Code"
                        .into(),
                ));
            }
            let name = name.trim();
            required(name)?;
            let source = if agent == "claude" {
                "claude"
            } else {
                "chatgpt"
            };
            let account = uuid::Uuid::new_v4().to_string();
            let mut c = db.0.lock().unwrap();
            let tx = c.transaction().map_err(anyhow::Error::from)?;
            tx.execute(
                "INSERT INTO subscription_accounts(id,name,priority,source) SELECT ?1,?2,COALESCE(MAX(priority),-1)+1,?3 FROM subscription_accounts WHERE source=?3",
                params![account, name,source],
            )
            .map_err(anyhow::Error::from)?;
            let item = tx
                .query_row(
                    "SELECT id,name,adapter,base_url FROM model_connections WHERE id=?",
                    [crate::model_providers::account_connection(source, &account)],
                    metadata,
                )
                .map_err(anyhow::Error::from)?;
            tx.commit().map_err(anyhow::Error::from)?;
            return Ok(Json(item));
        }
    };
    let name = name
        .as_deref()
        .unwrap_or(
            crate::model_gateway::preset(&source)
                .map(|p| p.name)
                .unwrap_or(""),
        )
        .trim();
    required(name)?;
    let key = api_key.trim();
    let (adapter,base) = match (source.as_str(),protocol.as_deref(),base_url.as_deref()) {
        ("openrouter", None, None) => {
            verify_openrouter(key_url, key).await?;
            ("openrouter","https://openrouter.ai/api/v1".to_owned())
        }
        (id,None,None) if crate::model_gateway::preset(id).is_some_and(|p|p.base.is_some()) => {
            let p=crate::model_gateway::preset(id).unwrap();(p.id,p.base.unwrap().to_owned())
        }
        ("custom", Some(protocol @ ("responses"|"messages")), Some(url)) => {
            let url=url::Url::parse(url).map_err(anyhow::Error::from)?;
            let local = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
            if !(url.scheme() == "https" || local && url.scheme() == "http")
                || url.host().is_none()
                || !url.username().is_empty()
                || url.password().is_some()
                || url.query().is_some()
                || url.fragment().is_some()
            {
                return Err(ApiError(
                    StatusCode::BAD_REQUEST,
                    "Expected HTTPS Base URL (HTTP allowed on localhost)".into(),
                ));
            }
            (if protocol=="responses" {"responses"} else {"anthropic"},url.as_str().trim_end_matches('/').into())
        }
        _ => {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Use source=openrouter without protocol/base_url, or source=custom with base_url and protocol=responses or messages".into(),
            ))
        }
    };
    let id = uuid::Uuid::new_v4().to_string();
    let mut c = db.0.lock().unwrap();
    let tx = c.transaction().map_err(anyhow::Error::from)?;
    tx.execute(
        "INSERT INTO model_connections VALUES(?,?,?,?)",
        params![id, name, adapter, base],
    )
    .map_err(anyhow::Error::from)?;
    if let Some(project) = &project_id {
        let provider: String = tx
            .query_row(
                "SELECT default_provider FROM projects WHERE id=?",
                [project],
                |r| r.get(0),
            )
            .optional()
            .map_err(anyhow::Error::from)?
            .ok_or(ApiError(StatusCode::NOT_FOUND, "Unknown project".into()))?;
        if !crate::model_providers::supports(adapter, &provider) {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Provider does not support this Project's default Agent".into(),
            ));
        }
        tx.execute(
            "UPDATE projects SET default_connection_id=?,default_model=NULL WHERE id=?",
            params![id, project],
        )
        .map_err(anyhow::Error::from)?;
    }
    let item = tx
        .query_row(
            "SELECT id,name,adapter,base_url FROM model_connections WHERE id=?",
            [&id],
            metadata,
        )
        .map_err(anyhow::Error::from)?;
    save_key(dir, &id, key)?;
    if let Err(e) = tx.commit() {
        let _ = std::fs::remove_file(key_path(dir, &id));
        return Err(anyhow::Error::from(e).into());
    }
    Ok(Json(item))
}
pub(super) async fn update(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Update>,
) -> ApiResult {
    update_at(&app.db, &app.data, id, body, OPENROUTER_KEY_URL).await
}
async fn update_at(
    db: &crate::sqlite::Db,
    dir: &std::path::Path,
    id: String,
    body: Update,
    key_url: &str,
) -> ApiResult {
    editable(&id)?;
    if let Some(name) = &body.name {
        required(name)?;
    }
    let mut item =
        db.0.lock()
            .unwrap()
            .query_row(
                "SELECT id,name,adapter,base_url FROM model_connections WHERE id=?",
                [&id],
                metadata,
            )
            .optional()
            .map_err(anyhow::Error::from)?
            .ok_or(ApiError(
                StatusCode::NOT_FOUND,
                "Unknown model provider".into(),
            ))?;
    let key = body.api_key.as_deref().map(str::trim);
    if item["source"] == "openrouter" {
        if let Some(key) = key {
            verify_openrouter(key_url, key).await?;
        }
    }
    let c = db.0.lock().unwrap();
    // Verification ran outside the DB lock. Re-read in case of a rename or removal.
    item = c
        .query_row(
            "SELECT id,name,adapter,base_url FROM model_connections WHERE id=?",
            [&id],
            metadata,
        )
        .optional()
        .map_err(anyhow::Error::from)?
        .ok_or(ApiError(
            StatusCode::NOT_FOUND,
            "Unknown model provider".into(),
        ))?;
    if let Some(key) = key {
        save_key(dir, &id, key)?;
    }
    if let Some(name) = body.name {
        c.execute(
            "UPDATE model_connections SET name=? WHERE id=?",
            params![name, id],
        )
        .map_err(anyhow::Error::from)?;
        item["name"] = json!(name);
    }
    Ok(Json(item))
}
pub(super) async fn remove(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    editable(&id)?;
    let mut c = app.db.0.lock().unwrap();
    let tx = c.transaction().map_err(anyhow::Error::from)?;
    let pending:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM sessions WHERE json_extract(next_config,'$.provider_id')=?1) OR EXISTS(SELECT 1 FROM session_switches WHERE model_provider_id=?1 AND state='pending')",[&id],|r|r.get(0)).map_err(anyhow::Error::from)?;
    if pending {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Provider selected for next turn".into(),
        ));
    }
    let n = tx
        .execute("DELETE FROM model_connections WHERE id=?", [&id])
        .map_err(|_| ApiError(StatusCode::CONFLICT, "Provider is in use".into()))?;
    if n == 0 {
        return Err(ApiError(
            StatusCode::NOT_FOUND,
            "Unknown model provider".into(),
        ));
    }
    match std::fs::remove_file(key_path(&app.data, &id)) {
        Ok(()) => (),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(anyhow::Error::from(e).into()),
    }
    tx.commit().map_err(anyhow::Error::from)?;
    let _ = std::fs::remove_file(app.data.join("model-prices").join(&id));
    Ok(Json(json!({})))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderMap;

    #[tokio::test(start_paused = true)]
    async fn shared_usage_snapshot_expires_at_ten_minutes() {
        let snapshot = UsageSnapshot {
            refreshed: tokio::time::Instant::now(),
            catalog: vec![],
            report: Value::Null,
        };
        tokio::time::advance(std::time::Duration::from_secs(599)).await;
        assert!(snapshot.is_fresh(&[]));
        tokio::time::advance(std::time::Duration::from_secs(1)).await;
        assert!(!snapshot.is_fresh(&[]));
    }

    #[tokio::test]
    async fn verifies_before_create_and_rotation() {
        async fn upstream(headers: HeaderMap) -> (StatusCode, Json<Value>) {
            match headers["authorization"].to_str().unwrap() {
                "Bearer usable" | "Bearer rotated" => {
                    (StatusCode::OK, Json(json!({"data":{"label":"fixture"}})))
                }
                "Bearer manager" => (
                    StatusCode::OK,
                    Json(json!({"data":{"label":"fixture","is_management_key":true}})),
                ),
                "Bearer unavailable" => (StatusCode::SERVICE_UNAVAILABLE, Json(json!({}))),
                "Bearer malformed" => (StatusCode::OK, Json(json!({"data":{}}))),
                "Bearer throttled" => (StatusCode::TOO_MANY_REQUESTS, Json(json!({}))),
                _ => (StatusCode::UNAUTHORIZED, Json(json!({}))),
            }
        }
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/api/v1/key", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            axum::serve(listener, Router::new().route("/api/v1/key", get(upstream)))
                .await
                .unwrap();
        });
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let db = crate::sqlite::Db::open(&dir.join("db"), dir).unwrap();
        let create = |key: &str| Create::Api {
            source: "openrouter".into(),
            protocol: None,
            name: None,
            base_url: None,
            project_id: Some("inspiration".into()),
            api_key: key.into(),
        };
        for (key, status) in [
            ("bad", 422),
            ("manager", 422),
            ("unavailable", 502),
            ("malformed", 502),
            ("throttled", 429),
        ] {
            assert_eq!(
                create_at(&db, dir, create(key), &url)
                    .await
                    .err()
                    .unwrap()
                    .0
                    .as_u16(),
                status
            );
        }
        assert!(!dir.join("model-keys").exists());
        let item = create_at(&db, dir, create(" usable\n"), &url)
            .await
            .ok()
            .unwrap()
            .0;
        assert_eq!(item["name"], "OpenRouter");
        let id = item["id"].as_str().unwrap();
        let bound: String =
            db.0.lock()
                .unwrap()
                .query_row(
                    "SELECT default_connection_id FROM projects WHERE id='inspiration'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
        assert_eq!(bound, id);
        let update = |key: &str| Update {
            name: Some("New name".into()),
            api_key: Some(key.into()),
        };
        assert_eq!(
            update_at(&db, dir, id.into(), update("bad"), &url)
                .await
                .err()
                .unwrap()
                .0
                .as_u16(),
            422
        );
        assert_eq!(
            std::fs::read_to_string(key_path(dir, id)).unwrap(),
            "usable"
        );
        let name: String =
            db.0.lock()
                .unwrap()
                .query_row("SELECT name FROM model_connections WHERE id=?", [id], |r| {
                    r.get(0)
                })
                .unwrap();
        assert_eq!(name, "OpenRouter");
        let updated = update_at(&db, dir, id.into(), update("rotated"), &url)
            .await
            .ok()
            .unwrap()
            .0;
        assert_eq!(updated["name"], "New name");
        assert!(!updated.to_string().contains("rotated"));
        assert_eq!(
            std::fs::read_to_string(key_path(dir, id)).unwrap(),
            "rotated"
        );
        server.abort();
    }
}

pub(super) async fn sources() -> ApiResult {
    Ok(Json(crate::model_gateway::sources()))
}

fn subscription_account<'a>(
    app: &App,
    id: &'a str,
) -> Result<(&'static crate::subscriptions::Remote, &'a str), ApiError> {
    let (source, a) = crate::subscriptions::pinned(id).ok_or_else(|| {
        ApiError(
            StatusCode::BAD_REQUEST,
            "Expected subscription account".into(),
        )
    })?;
    let remote = source
        .remote
        .as_ref()
        .ok_or_else(|| ApiError(StatusCode::BAD_REQUEST, "Native login only".into()))?;
    let exists: bool = app
        .db
        .0
        .lock()
        .unwrap()
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM subscription_accounts WHERE id=? AND source=?)",
            [a, source.id],
            |r| r.get(0),
        )
        .map_err(anyhow::Error::from)?;
    if !exists {
        return Err(ApiError(StatusCode::NOT_FOUND, "Unknown account".into()));
    }
    Ok((remote, a))
}
pub(super) async fn subscription_status(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
) -> ApiResult {
    let (remote, account) = subscription_account(&app, &id)?;
    let ready = (remote.authorized)(&app, account);
    let mut children = app.codex_logins.lock().unwrap();
    let status = children
        .get_mut(&format!("siwc:{account}"))
        .map(|c| match c.try_wait() {
            Ok(None) => "pending",
            Ok(Some(s)) if s.success() => "complete",
            _ => "failed",
        });
    Ok(Json(
        json!({"provider_id":id,"authorized":ready,"login":status}),
    ))
}
pub(super) async fn subscription_login(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
) -> ApiResult {
    let (remote, account) = subscription_account(&app, &id)?;
    let mut children = app.codex_logins.lock().unwrap();
    let key = format!("siwc:{account}");
    if let Some(c) = children.get_mut(&key) {
        if c.try_wait().map_err(anyhow::Error::from)?.is_none() {
            return Ok(Json(json!({"started":true})));
        }
    }
    let child = (remote.authorize)(&app, account)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(anyhow::Error::from)?;
    children.insert(key, child);
    Ok(Json(json!({"started":true})))
}
