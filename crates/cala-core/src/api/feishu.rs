use super::*;
use crate::connectors::feishu::Binding;
#[derive(Deserialize)]
pub(super) struct Filter {
    #[serde(default)]
    radar: bool,
    account: Option<String>,
    draft: Option<String>,
}
pub(super) async fn list(State(app): State<Arc<App>>, Query(filter): Query<Filter>) -> ApiResult {
    Ok(Json(
        json!({"bindings":app.db.feishu_bindings(filter.account.as_deref())?}),
    ))
}
pub(super) async fn bind(State(app): State<Arc<App>>, Json(binding): Json<Binding>) -> ApiResult {
    app.db.bind_feishu(&binding)?;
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
    let c = app.db.0.lock().unwrap();
    let mut q = c
        .prepare("SELECT id,name FROM feishu_accounts ORDER BY rowid")
        .map_err(anyhow::Error::from)?;
    let rows = q
        .query_map([], |r| {
            Ok(json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?}))
        })
        .map_err(anyhow::Error::from)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(anyhow::Error::from)?;
    Ok(Json(json!(rows)))
}
fn draft_account(id: &str) -> Result<String> {
    if id == "default" {
        return Ok(id.to_owned());
    }
    Ok(uuid::Uuid::parse_str(id)?.to_string())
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
    app.db
        .0
        .lock()
        .unwrap()
        .execute("INSERT INTO feishu_accounts VALUES (?1,?2) ON CONFLICT(id) DO UPDATE SET name=excluded.name", [&id, name])
        .map_err(anyhow::Error::from)?;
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
        // QR data stays in the original connection dialog, even for raw CLI API calls.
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
    let id = if let Some(draft) = filter.draft {
        let id = draft_account(&draft)?;
        app.feishu.start_draft(&app.data, &app.token, &id)?;
        id
    } else {
        let history = filter.radar;
        let id = selected(&app, filter)?;
        app.feishu
            .start_with_history(&app.data, &app.token, &id, history)?;
        id
    };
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
