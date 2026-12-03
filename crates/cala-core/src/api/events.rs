use super::*;
#[derive(Deserialize)]
pub(super) struct Cursor {
    #[serde(default)]
    after: i64,
    task_id: Option<String>,
    before: Option<i64>,
    #[serde(default)]
    tail: bool,
}
pub(super) async fn events(State(app): State<Arc<App>>, Query(cursor): Query<Cursor>) -> ApiResult {
    if let Some(task) = cursor.task_id {
        let backwards = cursor.tail || cursor.before.is_some();
        let events = app
            .db
            .task_events(&task, cursor.after, cursor.before, backwards)?;
        let reset = !backwards
            && events.is_empty()
            && cursor.after > 0
            && app.db.latest_task_event(&task)? < cursor.after;
        return Ok(Json(
            json!({"task_id": task, "reset":reset, "next_cursor": events.last().and_then(|e| e["id"].as_i64()).unwrap_or(cursor.after), "events": events}),
        ));
    }
    let events = app.db.events(cursor.after)?;
    Ok(Json(
        json!({"next_cursor":events.last().map(|v|v["id"].as_i64().unwrap()).unwrap_or(cursor.after),"events":events}),
    ))
}
