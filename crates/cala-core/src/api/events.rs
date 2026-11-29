use super::*;
#[derive(Deserialize)]
pub(super) struct Cursor {
    #[serde(default)]
    after: i64,
}
pub(super) async fn events(State(app): State<Arc<App>>, Query(cursor): Query<Cursor>) -> ApiResult {
    let events = app.db.events(cursor.after)?;
    Ok(Json(
        json!({"next_cursor":events.last().map(|v|v["id"].as_i64().unwrap()).unwrap_or(cursor.after),"events":events}),
    ))
}
