use super::*;
use crate::connectors::feishu::Binding;
#[derive(Deserialize)]
pub(super) struct Filter {
    #[serde(default)]
    radar: bool,
    account: Option<String>,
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
pub(super) async fn add_account(
    State(app): State<Arc<App>>,
    Json(body): Json<AccountName>,
) -> ApiResult {
    let name = body.name.trim();
    required(name)?;
    let id = uuid::Uuid::new_v4().to_string();
    app.db
        .0
        .lock()
        .unwrap()
        .execute("INSERT INTO feishu_accounts VALUES (?1,?2)", [&id, name])
        .map_err(anyhow::Error::from)?;
    Ok(Json(json!({"id":id,"name":name})))
}
fn selected(app: &App, filter: Filter) -> Result<String> {
    let id = filter.account.unwrap_or_else(|| "default".into());
    Ok(app.db.0.lock().unwrap().query_row(
        "SELECT id FROM feishu_accounts WHERE id=?",
        [id],
        |r| r.get(0),
    )?)
}
pub(super) async fn connect(
    State(app): State<Arc<App>>,
    Query(filter): Query<Filter>,
) -> ApiResult {
    let history = filter.radar;
    let id = selected(&app, filter)?;
    app.feishu
        .start_with_history(&app.data, &app.token, &id, history)?;
    Ok(Json(app.feishu.status(&app.data, &id)?))
}
pub(super) async fn status(State(app): State<Arc<App>>, Query(filter): Query<Filter>) -> ApiResult {
    Ok(Json(
        app.feishu.status(&app.data, &selected(&app, filter)?)?,
    ))
}

pub(super) async fn stop(State(app): State<Arc<App>>, Query(filter): Query<Filter>) -> ApiResult {
    let id = selected(&app, filter)?;
    app.feishu.stop(&app.data, &id)?;
    Ok(Json(app.feishu.status(&app.data, &id)?))
}
