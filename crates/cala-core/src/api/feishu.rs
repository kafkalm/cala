use super::*;
use crate::connectors::feishu::{brand, draft_account, Binding, Worker};
#[derive(Deserialize)]
pub(super) struct Filter {
    #[serde(default)]
    radar: bool,
    account: Option<String>,
    draft: Option<String>,
}
pub(super) async fn list(State(app): State<Arc<App>>, Query(filter): Query<Filter>) -> ApiResult {
    let mut result = json!({"bindings":app.db.feishu_bindings(filter.account.as_deref())?});
    // Deliver settings refresh requests on the worker's existing local poll.
    let requested = app
        .feishu
        .profile_requested_at
        .load(std::sync::atomic::Ordering::Relaxed);
    if filter.account.is_some() && requested > 0 {
        result["profile_requested_at"] = json!(requested);
    }
    Ok(Json(result))
}
pub(super) async fn bind(State(app): State<Arc<App>>, Json(binding): Json<Binding>) -> ApiResult {
    app.db.bind_feishu(&app.data, &binding)?;
    Ok(Json(json!(binding)))
}
pub(super) async fn remove(
    State(app): State<Arc<App>>,
    Path((project, kind)): Path<(String, String)>,
) -> ApiResult {
    app.db.unbind_feishu(&project, &kind)?;
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
pub(super) struct AccountName {
    draft: Option<String>,
    name: String,
}
pub(super) async fn accounts(State(app): State<Arc<App>>) -> ApiResult {
    Ok(Json(Value::Array(account_rows(&app, None)?)))
}
pub(super) fn account_rows(app: &App, requested: Option<i64>) -> Result<Vec<Value>> {
    let accounts = {
        let c = app.db.0.lock().unwrap();
        let mut q = c.prepare("SELECT id,name FROM feishu_accounts ORDER BY rowid")?;
        let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    Ok(accounts
        .into_iter()
        .filter(|(id, _)| Worker::configured(&app.data, id))
        .map(|(id, fallback)| {
            let file = Worker::directory(&app.data, &id).join("feishu-profile.json");
            let profile: Value = std::fs::read(file)
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or_default();
            let name = profile["name"].as_str().unwrap_or(&fallback);
            let mut row = json!({"id":id,"brand":brand(&id),"name":name});
            if let Some(url) = profile["avatar_url"]
                .as_str()
                .filter(|url| url.starts_with("https://"))
            {
                row["avatar_url"] = json!(url);
            }
            if requested
                .is_some_and(|at| at >= profile["refresh_after"].as_i64().unwrap_or_default())
            {
                row["profile_pending"] = json!(true);
            }
            row
        })
        .collect())
}
pub(super) async fn add_account(
    State(app): State<Arc<App>>,
    Json(body): Json<AccountName>,
) -> ApiResult {
    let name = body.name.trim();
    required(name)?;
    // A new scan only becomes a selectable account after Feishu grants credentials.
    let id = match body.draft.as_deref() {
        Some(id) => draft_account(id)?,
        None => uuid::Uuid::new_v4().to_string(),
    };
    if body.draft.is_some() && !crate::connectors::feishu::Worker::configured(&app.data, &id) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Authorization pending".into(),
        ));
    }
    let mut conn = app.db.0.lock().unwrap();
    let tx = conn.transaction().map_err(anyhow::Error::from)?;
    let inserted = tx
        .execute(
            "INSERT OR IGNORE INTO feishu_accounts VALUES (?1,?2)",
            [&id, name],
        )
        .map_err(anyhow::Error::from)?;
    if inserted == 0 {
        tx.execute(
            "UPDATE feishu_accounts SET name=?2 WHERE id=?1",
            [&id, name],
        )
        .map_err(anyhow::Error::from)?;
    } else if id == "lark" && !Worker::configured(&app.data, "default") {
        // Personal is seeded with just the first slot. Preserve custom selections.
        tx.execute("UPDATE spaces SET feishu_connections=json_array('default','lark') WHERE id='personal' AND feishu_connections=json_array('default')",[]).map_err(anyhow::Error::from)?;
    }
    tx.commit().map_err(anyhow::Error::from)?;
    Ok(Json(json!({"id":id,"name":name})))
}
fn selected(app: &App, filter: Filter) -> Result<String> {
    if let Some(draft) = filter.draft {
        return draft_account(&draft);
    }
    let id = filter.account.unwrap_or_else(|| "default".into());
    Ok(app.db.0.lock().unwrap().query_row(
        "SELECT id FROM feishu_accounts WHERE id=?",
        [id],
        |r| r.get(0),
    )?)
}
fn setup_status(app: &App, id: &str, bot: bool) -> ApiResult {
    let mut value = app.feishu.status(&app.data, id)?;
    if bot {
        // QR data stays in native client controls, even for raw CLI API calls.
        if let Some(state) = value.as_object_mut() {
            state.retain(|key, _| matches!(key.as_str(), "phase" | "enabled"))
        }
    }
    Ok(Json(value))
}

pub(super) async fn connect(
    State(app): State<Arc<App>>,
    bot: Option<axum::Extension<bot::BotTurn>>,
    Query(filter): Query<Filter>,
) -> ApiResult {
    let draft = filter.draft.is_some();
    let history = filter.radar;
    let id = selected(&app, filter)?;
    if brand(&id) == "lark" && !extensions::supports_lark(&app.data) {
        extensions::change(&app, Some("feishu"), ExtensionAction::Update).await?;
    }
    // A retry after the grant was saved resumes the same app.
    if draft && !Worker::configured(&app.data, &id) {
        app.feishu.start_draft(&app.data, &app.token, &id)?;
    } else {
        app.feishu
            .start_with_history(&app.data, &app.token, &id, history)?;
    }
    // The QR is ephemeral. Only GET returns it, never a persisted write receipt.
    let Json(status) = setup_status(&app, &id, bot.is_some())?;
    if status["phase"] == "scan" {
        return Ok(Json(json!({"phase":"starting"})));
    }
    Ok(Json(status))
}
pub(super) async fn status(
    State(app): State<Arc<App>>,
    bot: Option<axum::Extension<bot::BotTurn>>,
    Query(filter): Query<Filter>,
) -> ApiResult {
    setup_status(&app, &selected(&app, filter)?, bot.is_some())
}

pub(super) async fn stop(State(app): State<Arc<App>>, Query(filter): Query<Filter>) -> ApiResult {
    if let Some(draft) = filter.draft {
        app.feishu
            .cancel_draft(&app.data, &draft_account(&draft)?)
            .await?;
        return Ok(Json(json!({"phase":"idle"})));
    }
    let id = selected(&app, filter)?;
    app.feishu.stop(&app.data, &id)?;
    Ok(Json(app.feishu.status(&app.data, &id)?))
}
