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
            item["actions"] = json!([]);
        }
        "native" | "codex_account" | "claude_account" | "subscription_account" => {
            item["kind"] = json!("subscription");
            item["builtin"] = json!(adapter == "native");
            item["actions"] = if adapter == "native" && native_setup(&id).is_none() {
                json!([])
            } else {
                json!(["login"])
            };
        }
        _ => {
            let base: String = r.get(3)?;
            if crate::model_providers::endpoint(&adapter) != Some(base.as_str()) {
                item["agents"] = json!([]);
                return Ok(item);
            }
            item["kind"] = json!("api");
            item["source"] = json!(adapter);
            item["base_url"] = json!(base);
            item["actions"] = json!(["rename", "rotate_key", "delete"]);
        }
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

#[derive(Default)]
pub(crate) struct UsageCache {
    catalog: Vec<Value>,
    entries: std::collections::HashMap<String, Arc<tokio::sync::Mutex<Option<UsageSnapshot>>>>,
}

struct UsageSnapshot {
    refreshed: tokio::time::Instant,
    report: Value,
}

impl UsageSnapshot {
    fn is_fresh(&self) -> bool {
        self.refreshed.elapsed() < USAGE_TTL
    }
}

/// Quota reads can start a native CLI, so only this explicit endpoint performs them.
#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct UsageQuery {
    source: Option<String>,
    settings: bool,
    refresh: bool,
}

pub(super) async fn usage(
    State(app): State<Arc<App>>,
    Query(query): Query<UsageQuery>,
) -> ApiResult {
    use futures_util::{stream, StreamExt};
    // Share in-flight reads for each provider without blocking unrelated cards.
    let providers = catalog(&app, None)?;
    let requests = {
        let mut cache = app.provider_usage.lock().unwrap();
        if cache.catalog != providers {
            cache.catalog = providers.clone();
            cache.entries.clear();
        }
        providers
            .into_iter()
            .filter_map(|provider| {
                let id = provider["id"].as_str().unwrap();
                let source = if provider["kind"] == "api" {
                    "api"
                } else if let Some((source, _)) = crate::subscriptions::pinned(id) {
                    source.id
                } else if query.settings {
                    return None;
                } else {
                    id
                };
                if query
                    .source
                    .as_deref()
                    .is_some_and(|wanted| source != wanted)
                {
                    return None;
                }
                let entry = cache.entries.entry(id.to_owned()).or_default().clone();
                Some((provider, entry))
            })
            .collect::<Vec<_>>()
    };
    let metering = tokio::sync::OnceCell::new();
    let host_id: String = app.db.host_id().map_err(anyhow::Error::from)?;
    let rows = stream::iter(requests)
        .map(|(mut provider, entry)| {
            let app = &app;
            let metering = &metering;
            async move {
                let mut cached = entry.lock().await;
                if let Some(hit) = cached
                    .as_ref()
                    .filter(|hit| !query.refresh && hit.is_fresh())
                {
                    return Ok::<_, anyhow::Error>(hit.report.clone());
                }
                let id = provider["id"].as_str().unwrap();
                if provider["kind"] == "subscription" {
                    provider["quota"] = crate::agents::quota::subscription_quota(app, id).await;
                } else {
                    provider["usage"] = metering
                        .get_or_try_init(|| async { app.db.provider_usage() })
                        .await?
                        .get(id)
                        .cloned()
                        .unwrap_or_else(crate::queries::cards::empty_provider_usage);
                }
                *cached = Some(UsageSnapshot {
                    refreshed: tokio::time::Instant::now(),
                    report: provider.clone(),
                });
                Ok(provider)
            }
        })
        .buffered(4);
    let rows = futures_util::TryStreamExt::try_collect::<Vec<_>>(rows).await?;
    Ok(Json(json!({"host_id":host_id,"providers":rows})))
}
fn native_setup(id: &str) -> Option<crate::agents::AgentKind> {
    let kind = crate::agents::AgentKind::parse(id.strip_prefix("native-")?).ok()?;
    kind.adapter().account_setup.as_ref().map(|_| kind)
}
pub(super) async fn login(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    if let Some(kind) = native_setup(&id) {
        let command = kind.open_account_setup(&app).await?;
        app.model_catalogs.invalidate_provider(&id);
        return Ok(Json(json!({"started":true,"interactive_command":command})));
    }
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
    let (source, name, project_id, api_key) = match body {
        Create::Api {
            source,
            name,
            project_id,
            api_key,
        } => (source, name, project_id, api_key),
        Create::Subscription { agent, name } => {
            let source = crate::subscriptions::SOURCES
                .iter()
                .find(|s| s.native.name() == agent)
                .ok_or_else(|| {
                    ApiError(
                        StatusCode::BAD_REQUEST,
                        "Agent does not support additional subscription profiles".into(),
                    )
                })?
                .id;
            let name = name.trim();
            required(name)?;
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
    let adapter = source.as_str();
    let base = crate::model_providers::endpoint(adapter).ok_or_else(|| {
        ApiError(
            StatusCode::BAD_REQUEST,
            "Expected openai, anthropic or openrouter".into(),
        )
    })?;
    let default_name = match adapter {
        "openrouter" => "OpenRouter",
        "openai" => "OpenAI API",
        _ => "Anthropic API",
    };
    let name = name.as_deref().unwrap_or(default_name).trim();
    required(name)?;
    let key = api_key.trim();
    if adapter == "openrouter" {
        verify_openrouter(key_url, key).await?;
    }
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
    let rotate = body.api_key.is_some();
    let item = update_at(&app.db, &app.data, id.clone(), body, OPENROUTER_KEY_URL).await?;
    if rotate {
        app.model_catalogs.invalidate_provider(&id);
    }
    Ok(item)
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
    if item["kind"] != "api" {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Unsupported provider".into(),
        ));
    }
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
pub(super) fn delete_connection(tx: &rusqlite::Transaction, id: &str) -> Result<(), ApiError> {
    let pending:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM sessions WHERE json_extract(next_config,'$.provider_id')=?1) OR EXISTS(SELECT 1 FROM session_switches WHERE model_provider_id=?1 AND state='pending')",[id],|r|r.get(0)).map_err(anyhow::Error::from)?;
    if pending {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Provider selected for next turn".into(),
        ));
    }
    let n = tx
        .execute("DELETE FROM model_connections WHERE id=?", [id])
        .map_err(|_| ApiError(StatusCode::CONFLICT, "Provider is in use".into()))?;
    if n == 0 {
        return Err(ApiError(
            StatusCode::NOT_FOUND,
            "Unknown model provider".into(),
        ));
    }
    Ok(())
}

pub(super) async fn remove(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    editable(&id)?;
    let mut c = app.db.0.lock().unwrap();
    let tx = c.transaction().map_err(anyhow::Error::from)?;
    delete_connection(&tx, &id)?;
    match std::fs::remove_file(key_path(&app.data, &id)) {
        Ok(()) => (),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(anyhow::Error::from(e).into()),
    }
    tx.commit().map_err(anyhow::Error::from)?;
    app.model_catalogs.invalidate_provider(&id);
    let _ = std::fs::remove_file(app.data.join("model-prices").join(&id));
    Ok(Json(json!({})))
}

pub(super) async fn sources() -> ApiResult {
    Ok(Json(json!([
        {"id":"openrouter","name":"OpenRouter","auth":"api_key","protocol":"openai-responses"},
        {"id":"openai","name":"OpenAI API","auth":"api_key","protocol":"openai-responses"},
        {"id":"anthropic","name":"Anthropic API","auth":"api_key","protocol":"messages"}
    ])))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderMap;

    #[tokio::test(start_paused = true)]
    async fn shared_usage_snapshot_expires_at_ten_minutes() {
        let snapshot = UsageSnapshot {
            refreshed: tokio::time::Instant::now(),
            report: Value::Null,
        };
        tokio::time::advance(std::time::Duration::from_secs(599)).await;
        assert!(snapshot.is_fresh());
        tokio::time::advance(std::time::Duration::from_secs(1)).await;
        assert!(!snapshot.is_fresh());
    }

    #[test]
    fn only_direct_endpoints_are_selectable() {
        for (adapter, base, agents) in [
            ("openai", "https://api.openai.com/v1", json!(["codex"])),
            ("anthropic", "https://api.anthropic.com", json!(["claude"])),
            ("anthropic", "https://example.invalid", json!([])),
            (
                "openrouter",
                "https://openrouter.ai/api/v1",
                json!(["codex", "claude"]),
            ),
        ] {
            let row = rusqlite::Connection::open_in_memory()
                .unwrap()
                .query_row("SELECT 'id','name',?1,?2", [adapter, base], metadata)
                .unwrap();
            assert_eq!(row["agents"], agents);
        }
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
            name: None,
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
