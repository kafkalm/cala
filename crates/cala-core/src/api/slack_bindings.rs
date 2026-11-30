use super::*;
use rusqlite::params;
#[derive(Deserialize)]
pub(super) struct Binding {
    pub(super) account: String,
    pub(super) project_id: String,
    pub(super) target: String,
}
pub(super) async fn list(
    State(app): State<Arc<App>>,
    Query(filter): Query<SlackAccount>,
) -> ApiResult {
    let conn = app.db.0.lock().unwrap();
    let mut stmt=conn.prepare("SELECT b.project_id,b.target,b.account FROM slack_bindings b JOIN space_projects p ON p.project_id=b.project_id JOIN spaces s ON s.id=p.space_id WHERE ?1 IS NULL OR (b.account=?1 AND (s.slack_connections IS NULL OR b.account IN (SELECT value FROM json_each(s.slack_connections))))").map_err(anyhow::Error::from)?;
    let rows=stmt.query_map([filter.account],|r|Ok(json!({"kind":"chat","project_id":r.get::<_,String>(0)?,"target":r.get::<_,String>(1)?,"account":r.get::<_,String>(2)?}))).map_err(anyhow::Error::from)?.collect::<rusqlite::Result<Vec<_>>>().map_err(anyhow::Error::from)?;
    Ok(Json(json!({"bindings":rows})))
}
pub(super) async fn bind(State(app): State<Arc<App>>, Json(b): Json<Binding>) -> ApiResult {
    required(&b.target)?;
    let dir = crate::connectors::slack::Worker::directory(&app.data, &b.account)?;
    if !crate::connectors::slack::Worker::configured(&dir) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Configure this Slack workspace first".into(),
        ));
    }
    let conn = app.db.0.lock().unwrap();
    let changed=conn.execute("INSERT INTO slack_bindings(project_id,account,target) SELECT ?1,?2,?3 FROM space_projects p JOIN spaces s ON s.id=p.space_id WHERE p.project_id=?1 AND (s.slack_connections IS NULL OR ?2 IN (SELECT value FROM json_each(s.slack_connections))) ON CONFLICT(project_id) DO UPDATE SET account=excluded.account,target=excluded.target",params![b.project_id,b.account,b.target]).map_err(anyhow::Error::from)?;
    if changed == 0 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Enable this connection in the Space first".into(),
        ));
    }
    Ok(Json(json!({})))
}
pub(super) async fn remove(
    State(app): State<Arc<App>>,
    Path(project): Path<String>,
    Query(filter): Query<SlackAccount>,
) -> ApiResult {
    app.db
        .0
        .lock()
        .unwrap()
        .execute(
            "DELETE FROM slack_bindings WHERE project_id=?1 AND (?2 IS NULL OR account=?2)",
            params![project, filter.account],
        )
        .map_err(anyhow::Error::from)?;
    Ok(Json(json!({})))
}
