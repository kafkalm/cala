//! Login and account status come from the native CLI.
use super::*;
use crate::agents::{accounts, probes::Probe, AgentKind};
use rusqlite::params;

fn kind(source: &str) -> Result<AgentKind, ApiError> {
    crate::subscriptions::source(source)
        .map(|s| s.native)
        .ok_or_else(|| {
            ApiError(
                StatusCode::BAD_REQUEST,
                "Unknown subscription source".into(),
            )
        })
}
pub(super) async fn list(
    State(app): State<Arc<App>>,
    Path(source): Path<String>,
    Query(options): Query<super::agent_install::ListOptions>,
) -> ApiResult {
    use futures_util::{stream, StreamExt};
    let spec = crate::subscriptions::source(&source)
        .ok_or_else(|| ApiError(StatusCode::BAD_REQUEST, "Unknown subscription".into()))?;
    let rows = {
        let c = app.db.0.lock().unwrap();
        let mut q = c
            .prepare(
                "SELECT id,name FROM subscription_accounts WHERE source=? ORDER BY priority,id",
            )
            .map_err(anyhow::Error::from)?;
        let rows = q
            .query_map([&source], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .and_then(|r| r.collect::<rusqlite::Result<Vec<_>>>())
            .map_err(anyhow::Error::from)?;
        rows
    };
    let app = &app;
    let source = &source;
    let mut result: Vec<_> = stream::iter(rows)
        .map(|(id, name)| async move {
            let login = {
                let mut jobs = app.subscription_logins.lock().unwrap();
                jobs.get_mut(&id).map(|p| match p.try_wait() {
                    Ok(None) => "pending",
                    Ok(Some(s)) if s.success() => "complete",
                    _ => "failed",
                })
            };
            let status = accounts::native_status(app, spec, &id);
            let native = if login == Some("pending") {
                status.await
            } else {
                app.agent_probes
                    .read(
                        spec.native,
                        Probe::Account(id.clone()),
                        !options.refresh,
                        status,
                    )
                    .await
            }
            .unwrap_or_else(|e| json!({"ready":false,"error":e.to_string()}));
            let connection_id = crate::model_providers::account_connection(source, &id);
            json!({
                "id":id, "connection_id":connection_id, "is_default":id==spec.default_account,
                "name":name, "native":native, "login":login
            })
        })
        .buffered(4)
        .collect()
        .await;
    let mut ready = result
        .iter_mut()
        .filter(|row| row["native"]["ready"] == true);
    if let (Some(first), Some(_)) = (ready.next(), ready.next()) {
        first["preferred"] = json!(true);
    }
    if options.refresh && spec.terminal() {
        app.model_catalogs.invalidate_agent(spec.native);
    }
    Ok(Json(json!({"accounts":result})))
}
#[derive(Deserialize)]
pub(super) struct Name {
    name: String,
    login_id: Option<String>,
}
pub(super) async fn add(
    State(app): State<Arc<App>>,
    Path(source): Path<String>,
    Json(body): Json<Name>,
) -> ApiResult {
    let agent = kind(&source)?;
    required(body.name.trim())?;
    let is_draft = body.login_id.is_some();
    let id = if let Some(id) = body.login_id {
        let spec = draft(&app, &source, &id)?;
        if accounts::native_status(&app, spec, &id).await?["ready"] != true {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Finish account login first".into(),
            ));
        }
        id
    } else {
        uuid::Uuid::new_v4().to_string()
    };
    let mut drafts = app.subscription_drafts.lock().unwrap();
    if is_draft && drafts.get(&id).copied() != Some(source.as_str()) {
        return Err(expired());
    }
    app.db.0.lock().unwrap().execute("INSERT INTO subscription_accounts(id,name,priority,source) SELECT ?1,?2,COALESCE(MAX(priority),-1)+1,?3 FROM subscription_accounts WHERE source=?3",params![id,body.name.trim(),source]).map_err(anyhow::Error::from)?;
    drafts.remove(&id);
    app.subscription_logins.lock().unwrap().remove(&id);
    app.model_catalogs.invalidate_agent(agent);
    Ok(Json(json!({"id":id})))
}
#[derive(Deserialize)]
pub(super) struct Order {
    ids: Vec<String>,
}
pub(super) async fn reorder(
    State(app): State<Arc<App>>,
    Path(source): Path<String>,
    Json(body): Json<Order>,
) -> ApiResult {
    let agent = kind(&source)?;
    let mut c = app.db.0.lock().unwrap();
    let tx = c.transaction().map_err(anyhow::Error::from)?;
    let count: usize = tx
        .query_row(
            "SELECT COUNT(*) FROM subscription_accounts WHERE source=?",
            [&source],
            |r| r.get(0),
        )
        .map_err(anyhow::Error::from)?;
    if count != body.ids.len()
        || count
            != body
                .ids
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len()
    {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Account list changed".into(),
        ));
    }
    for (priority, id) in body.ids.iter().enumerate() {
        if tx
            .execute(
                "UPDATE subscription_accounts SET priority=? WHERE id=? AND source=?",
                params![priority, id, source],
            )
            .map_err(anyhow::Error::from)?
            != 1
        {
            return Err(ApiError(StatusCode::BAD_REQUEST, "Unknown account".into()));
        }
    }
    tx.commit().map_err(anyhow::Error::from)?;
    app.model_catalogs.invalidate_agent(agent);
    Ok(Json(json!({})))
}
pub(super) async fn policy(State(app): State<Arc<App>>, Path(source): Path<String>) -> ApiResult {
    kind(&source)?;
    let c = app.db.0.lock().unwrap();
    let enabled: bool = c
        .query_row(
            "SELECT auto_switch FROM source_policies WHERE id=?",
            [&source],
            |r| r.get(0),
        )
        .map_err(anyhow::Error::from)?;
    let apis = accounts::api_fallbacks(&c, &source).map_err(anyhow::Error::from)?;
    Ok(Json(json!({"auto_switch":enabled,"api_fallbacks":apis})))
}
#[derive(Deserialize)]
pub(super) struct Policy {
    auto_switch: bool,
    api_fallbacks: Option<Vec<String>>,
}
pub(super) async fn save_policy(
    State(app): State<Arc<App>>,
    Path(source): Path<String>,
    Json(body): Json<Policy>,
) -> ApiResult {
    let agent = kind(&source)?;
    {
        let mut c = app.db.0.lock().unwrap();
        let tx = c.transaction().map_err(anyhow::Error::from)?;
        if let Some(ids) = body.api_fallbacks {
            tx.execute("DELETE FROM source_api_fallbacks WHERE source=?", [&source])
                .map_err(anyhow::Error::from)?;
            for (priority, id) in ids.iter().enumerate() {
                if ids[..priority].contains(id)
                    || crate::model_providers::native(id)
                    || crate::model_providers::validate(&tx, id, agent.name()).is_err()
                {
                    return Err(ApiError(
                        StatusCode::BAD_REQUEST,
                        "Expected a compatible API provider".into(),
                    ));
                }
                tx.execute(
                    "INSERT INTO source_api_fallbacks VALUES(?,?,?)",
                    params![source, id, priority],
                )
                .map_err(anyhow::Error::from)?;
            }
        }
        tx.execute(
            "UPDATE source_policies SET auto_switch=? WHERE id=?",
            params![body.auto_switch, source],
        )
        .map_err(anyhow::Error::from)?;
        tx.commit().map_err(anyhow::Error::from)?;
    }
    policy(State(app), Path(source)).await
}
pub(super) async fn rename(
    State(app): State<Arc<App>>,
    Path((source, id)): Path<(String, String)>,
    Json(body): Json<Name>,
) -> ApiResult {
    let spec = crate::subscriptions::source(&source)
        .ok_or_else(|| ApiError(StatusCode::BAD_REQUEST, "Unknown subscription".into()))?;
    let name = body.name.trim();
    required(name)?;
    let mut db = app.db.0.lock().unwrap();
    let tx = db.transaction().map_err(anyhow::Error::from)?;
    if id == spec.default_account
        || tx
            .execute(
                "UPDATE subscription_accounts SET name=? WHERE source=? AND id=?",
                params![name, source, id],
            )
            .map_err(anyhow::Error::from)?
            == 0
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Expected a named account".into(),
        ));
    }
    tx.execute(
        "UPDATE model_connections SET name=? WHERE id=?",
        params![name, spec.account_connection(&id)],
    )
    .map_err(anyhow::Error::from)?;
    tx.commit().map_err(anyhow::Error::from)?;
    Ok(Json(json!({"id":id,"name":name})))
}

pub(super) async fn remove(
    State(app): State<Arc<App>>,
    Path((source, id)): Path<(String, String)>,
) -> ApiResult {
    let spec = crate::subscriptions::source(&source)
        .ok_or_else(|| ApiError(StatusCode::BAD_REQUEST, "Unknown subscription".into()))?;
    if id == spec.default_account {
        return Err(ApiError(StatusCode::CONFLICT, "Default account".into()));
    }
    let mut db = app.db.0.lock().unwrap();
    let tx = db.transaction().map_err(anyhow::Error::from)?;
    let removed = tx
        .execute(
            "DELETE FROM subscription_accounts WHERE source=? AND id=?",
            params![source, id],
        )
        .map_err(|_| ApiError(StatusCode::CONFLICT, "Provider is in use".into()))?;
    if removed == 0 {
        return Err(ApiError(StatusCode::NOT_FOUND, "Unknown account".into()));
    }
    super::model_providers::delete_connection(&tx, &spec.account_connection(&id))?;
    app.subscription_logins.lock().unwrap().remove(&id);
    app.agent_probes
        .remove(spec.native, Probe::Account(id.clone()));
    // Retain history when the CLI stores credentials in a separate file.
    if let Some((_, dir)) = (spec.env)(&app, &id)
        .into_iter()
        .find(|(key, _)| key == spec.profile_key)
    {
        let result = if spec.credential_file.is_empty() {
            // This profile directory is unique to the deleted Cala account.
            std::fs::remove_dir_all(dir)
        } else {
            std::fs::remove_file(PathBuf::from(dir).join(spec.credential_file))
        };
        match result {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(anyhow::Error::from(e).into())
            }
            _ => {}
        }
    }
    tx.commit().map_err(anyhow::Error::from)?;
    app.model_catalogs.invalidate_agent(spec.native);
    Ok(Json(json!({})))
}

fn check_account(app: &App, source: &str, id: &str) -> Result<(), ApiError> {
    kind(source)?;
    let exists: bool = app
        .db
        .0
        .lock()
        .unwrap()
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM subscription_accounts WHERE source=? AND id=?)",
            params![source, id],
            |r| r.get(0),
        )
        .map_err(anyhow::Error::from)?;
    if !exists {
        return Err(ApiError(StatusCode::NOT_FOUND, "Unknown account".into()));
    }
    Ok(())
}

// Keep the CLI profile at its final path (some stores bind login to that path).
// It is not an account or a routing candidate until the user saves the form.
fn expired() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "Login expired".into())
}
fn draft(
    app: &App,
    source: &str,
    id: &str,
) -> Result<&'static crate::subscriptions::Source, ApiError> {
    if app.subscription_drafts.lock().unwrap().get(id).copied() != Some(source) {
        return Err(expired());
    }
    crate::subscriptions::source(source).ok_or_else(expired)
}
fn discard(app: &App, spec: &crate::subscriptions::Source, id: &str) -> anyhow::Result<bool> {
    let mut drafts = app.subscription_drafts.lock().unwrap();
    if drafts.get(id).copied() != Some(spec.id) {
        return Ok(false);
    }
    app.subscription_logins.lock().unwrap().remove(id);
    if let Some((_, dir)) = (spec.env)(app, id)
        .iter()
        .find(|(k, _)| k == spec.profile_key)
    {
        if std::path::Path::new(dir).exists() {
            std::fs::remove_dir_all(dir)?;
        }
    }
    drafts.remove(id);
    Ok(true)
}
pub(super) async fn login_status(
    State(app): State<Arc<App>>,
    Path((source, id)): Path<(String, String)>,
) -> ApiResult {
    let spec = draft(&app, &source, &id)?;
    let running = spec.terminal()
        || app
            .subscription_logins
            .lock()
            .unwrap()
            .get_mut(&id)
            .is_some_and(|p| matches!(p.try_wait(), Ok(None)));
    let mut native = accounts::native_status(&app, spec, &id).await?;
    let failed = !running && native["ready"] != true;
    if spec.native == AgentKind::Codex && native["ready"] == true {
        // login status confirms authorization, but only account/read identifies the user.
        if let Ok(Ok((_, account))) = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            crate::agents::quota::codex_identity(&app, &id),
        )
        .await
        {
            native["email"] = account["email"].clone();
            native["plan"] = account["planType"].clone();
        }
    }
    Ok(Json(json!({"native":native,"failed":failed})))
}

pub(super) async fn cancel_login(
    State(app): State<Arc<App>>,
    Path((source, id)): Path<(String, String)>,
) -> ApiResult {
    if let Some(spec) = crate::subscriptions::source(&source) {
        if discard(&app, spec, &id)? {
            return Ok(Json(json!({})));
        }
    }
    check_account(&app, &source, &id)?;
    app.agent_probes
        .remove(kind(&source)?, Probe::Account(id.clone()));
    let child = app.subscription_logins.lock().unwrap().remove(&id);
    if let Some(mut child) = child {
        child.kill().await.map_err(anyhow::Error::from)?;
    }
    Ok(Json(json!({})))
}

pub(super) async fn login(
    State(app): State<Arc<App>>,
    Path((source, id)): Path<(String, String)>,
) -> ApiResult {
    let spec = crate::subscriptions::source(&source).ok_or_else(|| {
        ApiError(
            StatusCode::BAD_REQUEST,
            "Unknown subscription source".into(),
        )
    })?;
    if id != "new" {
        check_account(&app, &source, &id)?;
        return start_login(&app, spec, id).await;
    }
    let id = uuid::Uuid::new_v4().to_string();
    app.subscription_drafts
        .lock()
        .unwrap()
        .insert(id.clone(), spec.id);
    let mut result = match start_login(&app, spec, id.clone()).await {
        Ok(result) => result,
        Err(e) => {
            discard(&app, spec, &id)?;
            return Err(e);
        }
    };
    result.0["login_id"] = json!(id);
    let weak = Arc::downgrade(&app);
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(900)).await;
        if let Some(app) = weak.upgrade() {
            let _ = discard(&app, spec, &id);
        }
    });
    Ok(result)
}
async fn start_login(
    app: &Arc<App>,
    spec: &'static crate::subscriptions::Source,
    id: String,
) -> ApiResult {
    let env = (spec.env)(&app, &id);
    if let Some((_, path)) = env.iter().find(|(key, _)| key == spec.profile_key) {
        std::fs::create_dir_all(path).map_err(anyhow::Error::from)?;
    }
    let crate::subscriptions::Login::Child { command, .. } = spec.login else {
        let interactive = spec.native.open_account_setup(&app, &env).await?;
        app.agent_probes
            .remove(spec.native, Probe::Account(id.clone()));
        app.model_catalogs.invalidate_agent(spec.native);
        return Ok(Json(
            json!({"started":true,"terminal":true,"interactive_command":interactive}),
        ));
    };
    let mut jobs = app.subscription_logins.lock().unwrap();
    if jobs
        .get_mut(&id)
        .is_some_and(|p| matches!(p.try_wait(), Ok(None)))
    {
        return Ok(Json(json!({"started":true})));
    }
    let mut cmd = command(&app, &id, true);
    cmd.envs(env);
    let child = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(anyhow::Error::from)?;
    // External browser tabs can close without notifying the CLI.
    let pid = child.id();
    jobs.insert(id.clone(), child);
    app.agent_probes
        .remove(spec.native, Probe::Account(id.clone()));
    app.model_catalogs.invalidate_agent(spec.native);
    let app = Arc::downgrade(app);
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(300)).await;
        if let Some(app) = app.upgrade() {
            let mut jobs = app.subscription_logins.lock().unwrap();
            if let Some(job) = jobs.get_mut(&id) {
                if job.id() == pid && matches!(job.try_wait(), Ok(None)) {
                    jobs.remove(&id); // kill_on_drop
                }
            }
        }
    });
    Ok(Json(json!({"started":true})))
}
