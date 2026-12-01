use super::*;
use crate::agents::accounts::home;
use rusqlite::{params, OptionalExtension};

pub(super) async fn list(State(app): State<Arc<App>>) -> ApiResult {
    let c = app.db.0.lock().unwrap();
    let mut stmt = c
        .prepare("SELECT id,name FROM codex_accounts ORDER BY priority,id")
        .map_err(anyhow::Error::from)?;
    let mut logins = app.codex_logins.lock().unwrap();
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
            "INSERT INTO codex_accounts SELECT ?1,?2,MAX(priority)+1 FROM codex_accounts",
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
            "SELECT id FROM codex_accounts WHERE id=? AND id<>'default'",
            [id],
            |r| r.get(0),
        )
        .map_err(anyhow::Error::from)?;
    let dir = home(&app, &id).unwrap();
    std::fs::create_dir_all(&dir).map_err(anyhow::Error::from)?;
    let mut logins = app.codex_logins.lock().unwrap();
    if let Some(child) = logins.get_mut(&id) {
        if child.try_wait().map_err(anyhow::Error::from)?.is_none() {
            return Ok(Json(json!({"started":true})));
        }
    }
    let child = tokio::process::Command::new(&app.codex)
        .env("CODEX_HOME", dir)
        .args(["-c", "cli_auth_credentials_store=\"file\"", "login"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(anyhow::Error::from)?;
    logins.insert(id, child);
    Ok(Json(json!({"started":true})))
}
#[derive(Deserialize)]
pub(super) struct Order {
    ids: Vec<String>,
}
pub(super) async fn reorder(State(app): State<Arc<App>>, Json(body): Json<Order>) -> ApiResult {
    let mut c = app.db.0.lock().unwrap();
    let tx = c.transaction().map_err(anyhow::Error::from)?;
    let count: usize = tx
        .query_row("SELECT COUNT(*) FROM codex_accounts", [], |r| r.get(0))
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
                "UPDATE codex_accounts SET priority=?1 WHERE id=?2",
                params![position, id],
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
    Path(id): Path<String>,
    Json(policy): Json<Policy>,
) -> ApiResult {
    let mut conn = app.db.0.lock().unwrap();
    let tx = conn.transaction().map_err(anyhow::Error::from)?;
    if tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sessions WHERE task_id=? AND connection_id IS NOT NULL)",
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
