//! Account metadata is shared; each native CLI and Gateway retain their own authorization.
use super::*;
use crate::agents::{accounts, AgentKind};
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
pub(super) async fn list(State(app): State<Arc<App>>, Path(source): Path<String>) -> ApiResult {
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
    let mut result = Vec::new();
    for (id, name) in rows {
        let native = match accounts::native_status(&app, spec, &id).await {
            Ok(s) => s,
            Err(e) => json!({"ready":false,"error":e.to_string()}),
        };
        let login = {
            let mut jobs = app.codex_logins.lock().unwrap();
            jobs.get_mut(&id).map(|p| match p.try_wait() {
                Ok(None) => "pending",
                Ok(Some(s)) if s.success() => "complete",
                _ => "failed",
            })
        };
        let spec = crate::subscriptions::source(&source).unwrap();
        let connection_id = crate::model_providers::account_connection(&source, &id);
        let gateway = if spec.remote.is_some() {
            super::model_providers::subscription_status(
                State(app.clone()),
                Path(connection_id.clone()),
            )
            .await?
            .0
        } else {
            json!({"supported":false})
        };
        result.push(json!({"id":id,"connection_id":connection_id,"is_default":id==spec.default_account,"name":name,"native":native,"login":login,"gateway":gateway}));
    }
    Ok(Json(json!({"accounts":result})))
}
#[derive(Deserialize)]
pub(super) struct Name {
    name: String,
}
pub(super) async fn add(
    State(app): State<Arc<App>>,
    Path(source): Path<String>,
    Json(body): Json<Name>,
) -> ApiResult {
    kind(&source)?;
    required(body.name.trim())?;
    let id = uuid::Uuid::new_v4().to_string();
    app.db.0.lock().unwrap().execute("INSERT INTO subscription_accounts(id,name,priority,source) SELECT ?1,?2,COALESCE(MAX(priority),-1)+1,?3 FROM subscription_accounts WHERE source=?3",params![id,body.name.trim(),source]).map_err(anyhow::Error::from)?;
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
    kind(&source)?;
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
    Ok(Json(json!({})))
}
pub(super) async fn policy(State(app): State<Arc<App>>, Path(source): Path<String>) -> ApiResult {
    kind(&source)?;
    let enabled: bool = app
        .db
        .0
        .lock()
        .unwrap()
        .query_row(
            "SELECT auto_switch FROM source_policies WHERE id=?",
            [source],
            |r| r.get(0),
        )
        .map_err(anyhow::Error::from)?;
    Ok(Json(json!({"auto_switch":enabled})))
}
#[derive(Deserialize)]
pub(super) struct Policy {
    auto_switch: bool,
}
pub(super) async fn save_policy(
    State(app): State<Arc<App>>,
    Path(source): Path<String>,
    Json(body): Json<Policy>,
) -> ApiResult {
    kind(&source)?;
    app.db
        .0
        .lock()
        .unwrap()
        .execute(
            "UPDATE source_policies SET auto_switch=? WHERE id=?",
            params![body.auto_switch, source],
        )
        .map_err(anyhow::Error::from)?;
    policy(State(app), Path(source)).await
}
pub(super) async fn login(
    State(app): State<Arc<App>>,
    Path((source, id)): Path<(String, String)>,
) -> ApiResult {
    kind(&source)?;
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
    let mut jobs = app.codex_logins.lock().unwrap();
    if jobs
        .get_mut(&id)
        .is_some_and(|p| matches!(p.try_wait(), Ok(None)))
    {
        return Ok(Json(json!({"started":true})));
    }
    let spec = crate::subscriptions::source(&source).unwrap();
    let env = (spec.env)(&app, &id);
    if let Some((_, path)) = env.iter().find(|(key, _)| key == spec.profile_key) {
        std::fs::create_dir_all(path).map_err(anyhow::Error::from)?;
    }
    let mut cmd = (spec.command)(&app, &id, true);
    cmd.envs(env);
    let child = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(anyhow::Error::from)?;
    jobs.insert(id, child);
    Ok(Json(json!({"started":true})))
}
