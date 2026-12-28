use super::*;
use crate::model_providers::{custom_base, custom_protocol, key_path, save_key, valid_endpoint};
use anyhow::Context;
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
        protocol: Option<String>,
        base_url: Option<String>,
        name: Option<String>,
        project_id: Option<String>,
        api_key: Option<String>,
        reuse_key_from: Option<String>,
    },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Update {
    name: Option<String>,
    api_key: Option<String>,
    base_url: Option<String>,
}
fn metadata(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    let id: String = r.get(0)?;
    let adapter: String = r.get(2)?;
    let agents = crate::agents::AgentKind::all()
        .into_iter()
        .map(|agent| agent.name())
        .filter(|a| crate::model_providers::compatible(&id, &adapter, a))
        .collect::<Vec<_>>();
    let mut item = json!({"id":id,"name":r.get::<_,String>(1)?,"agents":agents});
    match adapter.as_str() {
        _ if crate::subscriptions::pool(&id).is_some() => {
            let source = crate::subscriptions::pool(&id).unwrap();
            item["kind"] = json!("subscription");
            item["source"] = json!(source.id);
            item["native_agent"] = json!(source.native.name());
            if source.terminal() {
                item["terminal_login"] = json!(true);
            }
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
            if !valid_endpoint(&adapter, &base) {
                item["agents"] = json!([]);
                return Ok(item);
            }
            item["kind"] = json!("api");
            if let Some(protocol) = custom_protocol(&adapter) {
                item["source"] = json!("custom");
                item["protocol"] = json!(protocol);
            } else {
                item["source"] = json!(adapter);
            }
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

const USAGE_TTL: std::time::Duration = std::time::Duration::from_secs(5 * 60);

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
        let ttl = if self.report["quota"]["status"] == "unavailable" {
            std::time::Duration::from_secs(30)
        } else {
            USAGE_TTL
        };
        self.refreshed.elapsed() < ttl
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
                    if source.terminal()
                        && id.starts_with("native-")
                        && query.source.as_deref() != Some(source.id)
                    {
                        if query.settings {
                            return None;
                        }
                        id
                    } else {
                        source.id
                    }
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
                    let mut quota = crate::agents::quota::subscription_quota(app, id).await;
                    if quota["status"] == "unavailable" {
                        // Clients must count a cached failure only once.
                        quota["failed_at_ms"] = json!(chrono::Utc::now().timestamp_millis());
                    }
                    provider["quota"] = quota;
                } else {
                    provider["usage"] = metering
                        .get_or_try_init(|| report(app.clone(), crate::sqlite::Db::provider_usage))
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
        let command = kind.open_account_setup(&app, &[]).await?;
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

pub(super) async fn create(
    State(app): State<Arc<App>>,
    session: Option<axum::Extension<crate::agent_cli::Identity>>,
    bot: Option<axum::Extension<bot::BotTurn>>,
    actor: Option<axum::Extension<mesh::Actor>>,
    Json(body): Json<Create>,
) -> ApiResult {
    let delegated = bot.is_some() || actor.is_some_and(|a| a.flow.is_some());
    if session.is_some() || delegated {
        match &body {
            Create::Api { project_id: None, api_key, .. } if !delegated || api_key.is_none() => (),
            _ => return Err(ApiError(StatusCode::FORBIDDEN,
                "Create a separate API connection without changing project defaults. Bot must omit api_key.".into())),
        }
    }
    if let Create::Api {
        source,
        protocol,
        base_url,
        name,
        project_id: None,
        api_key: None,
        reuse_key_from: None,
    } = &body
    {
        let target = ApiTarget::new(
            source,
            protocol.as_deref(),
            base_url.as_deref(),
            name.as_deref(),
        )?;
        if let Some(axum::Extension(session)) = session {
            return request_key(&app, &session.task, target).await;
        }
        if let Some(axum::Extension(turn)) = bot {
            let review = json!({"provider":target,"title":target.prompt()});
            app.db.0.lock().unwrap().execute(
                "UPDATE bot_flows SET settings=json_set(settings,'$.review',json(?)) WHERE id=? AND json_extract(settings,'$.review') IS NULL",
                params![review.to_string(),turn.flow]).map_err(anyhow::Error::from)?;
            return Err(ApiError(StatusCode::PRECONDITION_REQUIRED,"Cala will ask the user for the API key. End this turn. Use the returned provider_id after submission, do not repeat the write.".into()));
        }
    }
    create_at(&app.db, &app.data, body, OPENROUTER_KEY_URL).await
}
async fn create_at(
    db: &crate::sqlite::Db,
    dir: &std::path::Path,
    body: Create,
    key_url: &str,
) -> ApiResult {
    let (source, protocol, base_url, name, project_id, api_key, reuse_key_from) = match body {
        Create::Api {
            source,
            protocol,
            base_url,
            name,
            project_id,
            api_key,
            reuse_key_from,
        } => (
            source,
            protocol,
            base_url,
            name,
            project_id,
            api_key,
            reuse_key_from,
        ),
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
    // Derive the destination from the saved provider. A caller cannot redirect
    // a stored credential by supplying another URL, path, or port.
    let (base_url, api_key) = match (reuse_key_from, api_key) {
        (None, Some(key)) => (base_url, key),
        (Some(from), None) if source == "custom" => {
            let adapter = custom_adapter(protocol.as_deref())?;
            let c = db.0.lock().unwrap();
            let (original, base): (String, String) = c
                .query_row(
                    "SELECT adapter,base_url FROM model_connections WHERE id=?",
                    [&from],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(anyhow::Error::from)?
                .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "Unknown source provider".into()))?;
            if custom_protocol(&original).is_none() || !valid_endpoint(&original, &base) {
                return Err(ApiError(
                    StatusCode::BAD_REQUEST,
                    "Choose an existing custom API provider".into(),
                ));
            }
            let gateway = custom_base(&base, "custom-anthropic")?.0;
            let destination = base_url.unwrap_or_else(|| {
                if original == "custom-anthropic" && adapter != "custom-anthropic" {
                    format!("{base}/v1")
                } else {
                    base
                }
            });
            if custom_base(&destination, "custom-anthropic")?.0 != gateway {
                return Err(ApiError(
                    StatusCode::BAD_REQUEST,
                    "Cannot reuse an API key on another gateway".into(),
                ));
            }
            let key = std::fs::read_to_string(key_path(dir, &from))
                .context("Cannot read model provider key")?;
            (Some(destination), key)
        }
        _ => {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Provide api_key or reuse_key_from for a custom API".into(),
            ))
        }
    };
    let target = ApiTarget::new(
        &source,
        protocol.as_deref(),
        base_url.as_deref(),
        name.as_deref(),
    )?;
    let key = target.verify(&api_key, key_url).await?;
    let mut c = db.0.lock().unwrap();
    let tx = c.transaction().map_err(anyhow::Error::from)?;
    let id = uuid::Uuid::new_v4().to_string();
    let item = target.insert(&tx, &id)?;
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
        if !crate::model_providers::supports(&target.adapter, &provider) {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Provider does not support this Project's default Agent".into(),
            ));
        }
        tx.execute(
            "UPDATE projects SET default_connection_id=?,default_model=NULL,default_reasoning_effort=NULL,default_service_tier=NULL WHERE id=?",
            params![id, project],
        )
        .map_err(anyhow::Error::from)?;
    }
    commit_provider(tx, dir, &id, key)?;
    Ok(Json(item))
}

#[derive(serde::Serialize, Deserialize)]
pub(super) struct ApiTarget {
    adapter: String,
    base: String,
    name: String,
}

impl ApiTarget {
    fn new(
        source: &str,
        protocol: Option<&str>,
        base_url: Option<&str>,
        name: Option<&str>,
    ) -> Result<Self, ApiError> {
        let (adapter, base, default_name) = if source == "custom" {
            let adapter = custom_adapter(protocol)?;
            let (base, host) = custom_base(base_url.unwrap_or_default(), adapter)?;
            (adapter, base, host)
        } else {
            if protocol.is_some() || base_url.is_some() {
                return Err(ApiError(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "Only custom APIs accept protocol and base_url".into(),
                ));
            }
            let base = crate::model_providers::endpoint(source)
                .ok_or_else(|| ApiError(StatusCode::BAD_REQUEST, "Unknown API source".into()))?;
            let default_name = match source {
                "openrouter" => "OpenRouter",
                "openai" => "OpenAI API",
                "deepseek" => "DeepSeek API",
                _ => "Anthropic API",
            };
            (source, base.to_owned(), default_name.to_owned())
        };
        let name = name.unwrap_or(&default_name).trim();
        required(name)?;

        Ok(Self {
            adapter: adapter.into(),
            base,
            name: name.into(),
        })
    }

    fn prompt(&self) -> String {
        format!("API Key · {} · {}", self.name, self.base)
    }

    async fn verify<'a>(&self, key: &'a str, key_url: &str) -> Result<&'a str, ApiError> {
        let key = key.trim();
        if self.adapter == "openrouter" {
            verify_openrouter(key_url, key).await?;
        }
        Ok(key)
    }

    fn insert(&self, tx: &rusqlite::Transaction<'_>, id: &str) -> Result<Value, ApiError> {
        tx.execute(
            "INSERT INTO model_connections VALUES(?,?,?,?)",
            params![id, self.name, self.adapter, self.base],
        )
        .map_err(anyhow::Error::from)?;
        let item = tx
            .query_row(
                "SELECT id,name,adapter,base_url FROM model_connections WHERE id=?",
                [id],
                metadata,
            )
            .map_err(anyhow::Error::from)?;
        Ok(item)
    }
}

fn commit_provider(
    tx: rusqlite::Transaction<'_>,
    dir: &std::path::Path,
    id: &str,
    key: &str,
) -> Result<(), ApiError> {
    save_key(dir, id, key)?;
    if let Err(e) = tx.commit() {
        let _ = std::fs::remove_file(key_path(dir, id));
        return Err(anyhow::Error::from(e).into());
    }
    Ok(())
}
// Session and Bot prompts carry only the validated destination. A private
// answer goes straight to the executor's key store, never to the adapter.
const KEY_METHOD: &str = "cala/providerKey";

async fn request_key(app: &App, task: &str, target: ApiTarget) -> ApiResult {
    let id = app.db.tasks().add_request(
        task,
        &Value::Null,
        KEY_METHOD,
        &json!({"provider":target,"questions":[{"question":target.prompt(),"isSecret":true}]}),
    )?;
    loop {
        let (status, result): (String, Option<String>) = app
            .db
            .0
            .lock()
            .unwrap()
            .query_row(
                "SELECT status,response FROM requests WHERE id=?",
                [&id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(anyhow::Error::from)?;
        if let Some(item) = result {
            return Ok(Json(
                serde_json::from_str(&item).map_err(anyhow::Error::from)?,
            ));
        }
        if status != "pending" {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "API key request expired".into(),
            ));
        }
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    }
}

pub(super) struct KeySubmission {
    target: ApiTarget,
    key: String,
    pub id: String,
}

impl KeySubmission {
    pub(super) async fn prepare(target: Value, reply: &Value) -> Result<Self, ApiError> {
        let target: ApiTarget = serde_json::from_value(target).map_err(anyhow::Error::from)?;
        let key = reply["answers"][0]["text"]
            .as_str()
            .context("Enter the API key")?;
        let key = target.verify(key, OPENROUTER_KEY_URL).await?.to_owned();
        Ok(Self {
            target,
            key,
            id: uuid::Uuid::new_v4().to_string(),
        })
    }

    pub(super) fn commit(
        &self,
        tx: rusqlite::Transaction<'_>,
        dir: &std::path::Path,
    ) -> Result<(), ApiError> {
        self.target.insert(&tx, &self.id)?;
        commit_provider(tx, dir, &self.id, &self.key)
    }

    pub(super) fn receipt(&self) -> Value {
        json!({"kind":"question","answers":[{"question_id":"q0","text":self.target.name}],"provider_id":self.id})
    }
}

pub(super) async fn answer_key(
    app: &App,
    task: &str,
    request: &str,
    reply: &Value,
) -> Result<Option<Value>, ApiError> {
    let params: Option<String> = app
        .db
        .0
        .lock()
        .unwrap()
        .query_row(
            "SELECT params FROM requests WHERE id=? AND task_id=? AND method=?",
            params![request, task, KEY_METHOD],
            |r| r.get(0),
        )
        .optional()
        .map_err(anyhow::Error::from)?;
    let Some(params) = params else {
        return Ok(None);
    };
    let mut input: Value = serde_json::from_str(&params).map_err(anyhow::Error::from)?;
    crate::agents::interaction::validate_answers(
        &crate::agents::interaction::view(KEY_METHOD, &input),
        reply,
    )?;
    let key = KeySubmission::prepare(input["provider"].take(), reply).await?;
    let mut c = app.db.0.lock().unwrap();
    let tx = c.transaction().map_err(anyhow::Error::from)?;
    let changed = tx
        .execute(
            "UPDATE requests SET status='answered' WHERE id=? AND status='pending'",
            [request],
        )
        .map_err(anyhow::Error::from)?;
    if changed != 1 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Request already answered or expired".into(),
        ));
    }
    crate::task::repository::Repository::waiting_state(&tx, task)?;
    tx.execute(
        "INSERT INTO events(task_id,kind,payload) VALUES (?,'request.answered',?)",
        params![task, json!({"id":request,"reply":null}).to_string()],
    )
    .map_err(anyhow::Error::from)?;
    let item = key.target.insert(&tx, &key.id)?;
    tx.execute(
        "UPDATE requests SET response=? WHERE id=?",
        params![item.to_string(), request],
    )
    .map_err(anyhow::Error::from)?;
    commit_provider(tx, &app.data, &key.id, &key.key)?;
    Ok(Some(json!({"provider_id":key.id})))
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
    let base = if let Some(raw) = body.base_url {
        let adapter = custom_adapter(item["protocol"].as_str())?;
        let (base, _) = custom_base(&raw, adapter)?;
        // Never forward a stored key to a replacement gateway.
        if item["base_url"] != base && key.is_none() {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Enter an API key for the new Base URL".into(),
            ));
        }
        Some(base)
    } else {
        None
    };
    if let Some(key) = key {
        save_key(dir, &id, key)?;
        c.execute("DELETE FROM model_successes WHERE connection_id=?", [&id])
            .map_err(anyhow::Error::from)?;
    }
    if body.name.is_some() || base.is_some() {
        c.execute(
            "UPDATE model_connections SET name=COALESCE(?,name),base_url=COALESCE(?,base_url) WHERE id=?",
            params![body.name, base, id],
        )
        .map_err(anyhow::Error::from)?;
        if let Some(name) = body.name {
            item["name"] = json!(name);
        }
        if let Some(base) = base {
            item["base_url"] = json!(base);
        }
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

fn custom_adapter(protocol: Option<&str>) -> Result<&'static str, ApiError> {
    match protocol {
        Some("openai-responses") => Ok("custom-openai"),
        Some("messages") => Ok("custom-anthropic"),
        Some("openai-completions") => Ok("custom-chat"),
        _ => Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Expected openai-responses, openai-completions or messages".into(),
        )),
    }
}

pub(super) async fn sources() -> ApiResult {
    Ok(Json(json!([
        {"id":"openrouter","name":"OpenRouter","auth":"api_key","protocol":"openai-responses"},
        {"id":"openai","name":"OpenAI API","auth":"api_key","protocol":"openai-responses"},
        {"id":"anthropic","name":"Anthropic API","auth":"api_key","protocol":"messages"},
        {"id":"deepseek","name":"DeepSeek API","auth":"api_key","protocol":"openai-completions"},
        {"id":"custom","name":"Other","auth":"api_key","protocols":["openai-responses","messages","openai-completions"]}
    ])))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderMap;

    #[tokio::test(start_paused = true)]
    async fn shared_usage_snapshot_expires_at_five_minutes() {
        let snapshot = UsageSnapshot {
            refreshed: tokio::time::Instant::now(),
            report: Value::Null,
        };
        tokio::time::advance(std::time::Duration::from_secs(299)).await;
        assert!(snapshot.is_fresh());
        tokio::time::advance(std::time::Duration::from_secs(1)).await;
        assert!(!snapshot.is_fresh());
    }

    #[tokio::test(start_paused = true)]
    async fn unavailable_quota_expires_after_thirty_seconds() {
        let snapshot = UsageSnapshot {
            refreshed: tokio::time::Instant::now(),
            report: json!({"quota":{"status":"unavailable"}}),
        };
        tokio::time::advance(std::time::Duration::from_secs(29)).await;
        assert!(snapshot.is_fresh());
        tokio::time::advance(std::time::Duration::from_secs(1)).await;
        assert!(!snapshot.is_fresh());
    }

    #[test]
    fn only_direct_endpoints_are_selectable() {
        for (adapter, base, agents) in [
            (
                "openai",
                "https://api.openai.com/v1",
                json!(["codex", "pi", "dsh"]),
            ),
            (
                "anthropic",
                "https://api.anthropic.com",
                json!(["claude", "pi", "dsh"]),
            ),
            ("anthropic", "https://example.invalid", json!([])),
            ("deepseek", "https://api.deepseek.com", json!(["pi", "dsh"])),
            (
                "custom-chat",
                "https://gateway.example/v1",
                json!(["pi", "dsh"]),
            ),
            (
                "openrouter",
                "https://openrouter.ai/api/v1",
                json!(["codex", "claude", "pi", "dsh"]),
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
    async fn custom_connections_use_the_selected_protocol_and_gateway() {
        use crate::{agents::AgentKind, model_providers::Service};
        let dir = tempfile::tempdir().unwrap();
        let db = crate::sqlite::Db::open(&dir.path().join("db"), dir.path()).unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let root = format!("http://{}/gateway", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let router = Router::new().route(
                "/gateway/v1/models",
                get(|h: HeaderMap| async move {
                    let model = if h.contains_key("authorization") {
                        assert_eq!(h["authorization"], "Bearer test-secret");
                        "responses-model"
                    } else {
                        assert_eq!(h["x-api-key"], "test-secret");
                        assert_eq!(h["anthropic-version"], "2023-06-01");
                        "messages-model"
                    };
                    Json(json!({"data":[
                        {"id":model},
                        {"id":"speech/whisper-1"},
                        {"id":"text-embedding-3-small"},
                        {"id":"no-tools","capabilities":{"tools":false}},
                        {"id":"images","architecture":{"output_modalities":["image"]}},
                        {"id":"chat-only","supported_endpoints":["/v1/chat/completions"]},
                        {"id":"anthropic/claude","supported_endpoints":["/v1/responses"],"supported_parameters":["tools"]},
                        {"id":"gateway/gpt","supported_endpoint_types":["anthropic"],"supports_function_calling":true}
                    ]}))
                }),
            );
            axum::serve(listener, router).await.unwrap();
        });
        for (protocol, agent, model, base) in [
            (
                "openai-responses",
                AgentKind::Codex,
                "responses-model",
                format!("{root}/v1"),
            ),
            (
                "messages",
                AgentKind::Claude,
                "messages-model",
                root.clone(),
            ),
        ] {
            let body = serde_json::from_value(json!({
                "kind":"api", "source":"custom", "protocol":protocol,
                "base_url":format!("{root}/v1/"), "api_key":"test-secret"
            }))
            .unwrap();
            let item = create_at(&db, dir.path(), body, "").await.unwrap().0;
            assert_eq!(item["name"], "127.0.0.1");
            assert_eq!(item["agents"], json!([agent.name(), "pi", "dsh"]));
            assert_eq!(item["protocol"], protocol);
            assert_eq!(item["base_url"], base);
            assert!(!item.to_string().contains("test-secret"));
            let id = item["id"].as_str().unwrap();
            let service = Service::load_at(&db.0.lock().unwrap(), dir.path(), id, agent).unwrap();
            let catalog = service.models(&db).await.unwrap();
            assert_eq!(catalog["models"].as_array().unwrap().len(), 2);
            assert_eq!(catalog["models"][0]["id"], model);
            let expected = if agent == AgentKind::Codex {
                "anthropic/claude"
            } else {
                "gateway/gpt"
            };
            assert_eq!(catalog["models"][1]["id"], expected);
            let (mut args, mut env) = (vec![], vec![]);
            service.configure(&mut args, &mut env).unwrap();
            if agent == AgentKind::Codex {
                assert!(args.contains(&format!("model_providers.cala_api.base_url=\"{base}\"")));
                assert!(env.contains(&("CALA_MODEL_API_KEY".into(), service.key)));
            } else {
                assert!(env.contains(&("ANTHROPIC_BASE_URL".into(), base)));
                assert!(env.contains(&("ANTHROPIC_API_KEY".into(), service.key)));
            }
            let change = |api_key| Update {
                name: None,
                base_url: Some("https://other.example".into()),
                api_key,
            };
            db.0.lock()
                .unwrap()
                .execute(
                    "INSERT INTO model_successes VALUES(?,?,?)",
                    [id, agent.name(), model],
                )
                .unwrap();
            assert!(update_at(&db, dir.path(), id.into(), change(None), "")
                .await
                .is_err());
            let edited = update_at(
                &db,
                dir.path(),
                id.into(),
                change(Some("new-key".into())),
                "",
            )
            .await
            .unwrap()
            .0;
            assert_eq!(edited["base_url"], "https://other.example");
            assert!(!db
                .0
                .lock()
                .unwrap()
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM model_successes WHERE connection_id=?)",
                    [id],
                    |r| r.get::<_, bool>(0)
                )
                .unwrap());
            assert_eq!(
                std::fs::read_to_string(key_path(dir.path(), id)).unwrap(),
                "new-key"
            );
        }
        server.abort();
    }

    #[tokio::test]
    async fn gateway_credentials_stay_on_the_same_endpoint_and_rotate_independently() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::sqlite::Db::open(&dir.path().join("db"), dir.path()).unwrap();
        let gateway = "https://example.org/gateway/v1";
        let key = uuid::Uuid::new_v4().to_string();
        let original=create_at(&db,dir.path(),serde_json::from_value(json!({
            "kind":"api","source":"custom","protocol":"openai-responses","base_url":gateway,"api_key":key
        })).unwrap(),"").await.unwrap().0;
        let from = original["id"].as_str().unwrap();
        let mut body =
            json!({"kind":"api","source":"custom","protocol":"messages","reuse_key_from":from});
        let added = create_at(
            &db,
            dir.path(),
            serde_json::from_value(body.clone()).unwrap(),
            "",
        )
        .await
        .unwrap()
        .0;
        assert!(!added.to_string().contains(&key));
        assert_eq!(added["base_url"], "https://example.org/gateway");
        let id = added["id"].as_str().unwrap();
        assert_ne!(from, id);
        save_key(dir.path(), from, "rotated").unwrap();
        assert!(std::fs::read_to_string(key_path(dir.path(), id)).unwrap() == key);
        for url in [
            "https://other.example/gateway/v1",
            "http://example.org/gateway/v1",
            "https://example.org/other",
            "https://example.org:1234/gateway",
        ] {
            body["base_url"] = json!(url);
            assert!(create_at(
                &db,
                dir.path(),
                serde_json::from_value(body.clone()).unwrap(),
                ""
            )
            .await
            .is_err());
        }
    }

    #[test]
    fn invalid_custom_endpoints_are_rejected() {
        for raw in [
            "",
            "ftp://host",
            "https://secret@host",
            "https://host/?key=secret",
            "https://host/#fragment",
        ] {
            assert!(custom_base(raw, "custom-openai").is_err());
        }
        assert!(custom_adapter(Some("text-completions")).is_err());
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
            base_url: None,
            name: None,
            project_id: Some("inspiration".into()),
            api_key: Some(key.into()),
            reuse_key_from: None,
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
            base_url: None,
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
