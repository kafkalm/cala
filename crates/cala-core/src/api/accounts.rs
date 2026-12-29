use super::*;
use crate::subscriptions::chatgpt::home;
use rusqlite::{params, OptionalExtension};

pub(super) async fn list(State(app): State<Arc<App>>) -> ApiResult {
    let c = app.db.0.lock().unwrap();
    let mut stmt = c
        .prepare(
            "SELECT id,name FROM subscription_accounts WHERE source='chatgpt' ORDER BY priority,id",
        )
        .map_err(anyhow::Error::from)?;
    let mut logins = app.subscription_logins.lock().unwrap();
    let rows=stmt.query_map([],|r|{
        let id:String=r.get(0)?;
        let managed=home(&app,&id);
        let login=logins.get_mut(&id).map(|child|match child.try_wait(){Ok(None)=>"pending",Ok(Some(status)) if status.success()=>"complete",_=>"failed"});
        Ok(json!({"id":id,"login":login,"name":r.get::<_,String>(1)?,"ready":managed.is_none_or(|h|std::path::Path::new(&h).join("auth.json").is_file())}))
    }).map_err(anyhow::Error::from)?.collect::<rusqlite::Result<Vec<_>>>().map_err(anyhow::Error::from)?;
    Ok(Json(json!(rows)))
}
#[derive(Deserialize)]
pub(super) struct Name {
    name: String,
}
pub(super) async fn add(State(app): State<Arc<App>>, Json(body): Json<Name>) -> ApiResult {
    let name = body.name.trim();
    required(name)?;
    let id = uuid::Uuid::new_v4().to_string();
    app.db
        .0
        .lock()
        .unwrap()
        .execute(
            "INSERT INTO subscription_accounts(id,name,priority) SELECT ?1,?2,COALESCE(MAX(priority),-1)+1 FROM subscription_accounts WHERE source='chatgpt'",
            params![id, name],
        )
        .map_err(anyhow::Error::from)?;
    Ok(Json(json!({"id":id,"name":name})))
}
pub(super) async fn login(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    let id: String = app
        .db
        .0
        .lock()
        .unwrap()
        .query_row(
            "SELECT id FROM subscription_accounts WHERE id=? AND id<>'default' AND source='chatgpt'",
            [id],
            |r| r.get(0),
        )
        .map_err(anyhow::Error::from)?;
    super::subscriptions::login(State(app), Path(("chatgpt".into(), id))).await
}
#[derive(Deserialize)]
pub(super) struct Order {
    ids: Vec<String>,
}
pub(super) async fn reorder(State(app): State<Arc<App>>, Json(body): Json<Order>) -> ApiResult {
    let mut c = app.db.0.lock().unwrap();
    let tx = c.transaction().map_err(anyhow::Error::from)?;
    let count: usize = tx
        .query_row(
            "SELECT COUNT(*) FROM subscription_accounts WHERE source='chatgpt'",
            [],
            |r| r.get(0),
        )
        .map_err(anyhow::Error::from)?;
    if count
        != body
            .ids
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len()
        || count != body.ids.len()
    {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Account list changed".into(),
        ));
    }
    for (position, id) in body.ids.iter().enumerate() {
        if tx
            .execute(
                "UPDATE subscription_accounts SET priority=?1 WHERE id=?2 AND source='chatgpt'",
                params![position, id],
            )
            .map_err(anyhow::Error::from)?
            != 1
        {
            return Err(ApiError(StatusCode::BAD_REQUEST, "Unknown account".into()));
        }
    }
    tx.commit().map_err(anyhow::Error::from)?;
    app.model_catalogs.invalidate_provider("chatgpt-pool");
    Ok(Json(json!({})))
}
#[derive(Deserialize)]
pub(super) struct Policy {
    account: Option<String>,
    auto_switch: bool,
}
pub(super) async fn project(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    let policy=app.db.0.lock().unwrap().query_row("SELECT account,auto_switch FROM project_accounts WHERE project_id=?",[id],|r|Ok(json!({"account":r.get::<_,Option<String>>(0)?,"auto_switch":r.get::<_,bool>(1)?}))).optional().map_err(anyhow::Error::from)?;
    Ok(Json(
        policy.unwrap_or(json!({"account":null,"auto_switch":false})),
    ))
}
pub(super) async fn save_project(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(policy): Json<Policy>,
) -> ApiResult {
    app.db.0.lock().unwrap().execute("INSERT INTO project_accounts VALUES(?,?,?) ON CONFLICT(project_id) DO UPDATE SET account=excluded.account,auto_switch=excluded.auto_switch",params![id,policy.account,policy.auto_switch]).map_err(anyhow::Error::from)?;
    Ok(Json(json!({})))
}
pub(super) async fn save_task(
    State(app): State<Arc<App>>,
    super::collaboration::TaskPath(id): super::collaboration::TaskPath,
    Json(policy): Json<Policy>,
) -> ApiResult {
    let task = app.db.tasks().get_task(&id)?;
    if task.race_state.as_deref() == Some("inactive") {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "This race entry is read-only".into(),
        ));
    }
    if let Some(account) = &policy.account {
        let previous = crate::task::config::Config::selected(&task)?;
        let provider = previous.provider_id.as_deref().unwrap_or_default();
        let source = crate::subscriptions::pool(provider)
            .or_else(|| crate::subscriptions::pinned(provider).map(|(s, _)| s))
            .filter(|s| s.native.name() == previous.agent)
            .ok_or_else(|| {
                ApiError(
                    StatusCode::CONFLICT,
                    "Select a subscription provider first".into(),
                )
            })?;
        if crate::subscriptions::pool(provider).is_some()
            || !source.legacy_task_accounts
            || task.session.next_config.is_some()
        {
            if policy.auto_switch {
                return Err(ApiError(
                    StatusCode::BAD_REQUEST,
                    "Pin one account or enable automatic switching without an account".into(),
                ));
            }
            let mut selected = previous.clone();
            selected.provider_id = Some(source.account_connection(account));
            return super::tasks::save_config(&app, &id, selected, Some(&previous)).await;
        }
        super::tasks::verify_account(
            &app,
            Some(&source.account_connection(account)),
            &previous.agent,
        )?;
    }
    let mut conn = app.db.0.lock().unwrap();
    let tx = conn.transaction().map_err(anyhow::Error::from)?;
    if tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sessions WHERE task_id=? AND connection_id IS NOT NULL AND connection_id NOT IN (SELECT pool FROM subscription_types))",
            [&id],
            |r| r.get::<_, bool>(0),
        )
        .map_err(anyhow::Error::from)?
    {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Select a native account through Session configuration first".into(),
        ));
    }
    if policy.account.is_some() && tx.query_row("SELECT connection_id IN (SELECT pool FROM subscription_types) FROM sessions WHERE task_id=?",[&id],|r|r.get::<_,Option<bool>>(0)).map_err(anyhow::Error::from)?.unwrap_or(false) {
        return Err(ApiError(StatusCode::CONFLICT,"Choose an account through Session configuration to pin it".into()));
    }
    if let Some(account) = policy.account {
        let count=tx.execute("UPDATE task_accounts SET auto_switch=?3,account=CASE WHEN (SELECT status FROM tasks WHERE id=?1)='queued' THEN ?2 ELSE account END,next_account=CASE WHEN (SELECT status FROM tasks WHERE id=?1)='completed' AND account<>?2 THEN ?2 ELSE NULL END WHERE task_id=?1 AND EXISTS(SELECT 1 FROM tasks WHERE id=?1 AND status IN ('queued','completed'))",params![id,account,policy.auto_switch]).map_err(anyhow::Error::from)?;
        if count != 1 {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Task is no longer idle".into(),
            ));
        }
        tx.commit().map_err(anyhow::Error::from)?;
        return Ok(Json(json!({})));
    }
    let count = crate::task::repository::Repository::set_auto_switch(&tx, &id, policy.auto_switch)?;
    if count == 0 {
        return Err(ApiError(StatusCode::NOT_FOUND, "Unknown task".into()));
    }
    tx.commit().map_err(anyhow::Error::from)?;
    Ok(Json(json!({})))
}

pub(super) async fn source_policy(State(app): State<Arc<App>>) -> ApiResult {
    let enabled: bool = app
        .db
        .0
        .lock()
        .unwrap()
        .query_row(
            "SELECT auto_switch FROM source_policies WHERE id='chatgpt'",
            [],
            |r| r.get(0),
        )
        .map_err(anyhow::Error::from)?;
    Ok(Json(json!({"auto_switch":enabled})))
}
#[derive(Deserialize)]
pub(super) struct SourcePolicy {
    auto_switch: bool,
}
pub(super) async fn save_source_policy(
    State(app): State<Arc<App>>,
    Json(body): Json<SourcePolicy>,
) -> ApiResult {
    app.db
        .0
        .lock()
        .unwrap()
        .execute(
            "UPDATE source_policies SET auto_switch=? WHERE id='chatgpt'",
            [body.auto_switch],
        )
        .map_err(anyhow::Error::from)?;
    source_policy(State(app)).await
}
