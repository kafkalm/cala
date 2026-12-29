use super::*;
use crate::{agents::AgentKind, model_providers};
use rusqlite::{params, OptionalExtension};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Selection {
    provider_id: String,
    model: Option<String>,
    reasoning_effort: Option<String>,
    service_tier: Option<String>,
}
pub(super) async fn get_default(
    State(app): State<Arc<App>>,
    Path(agent): Path<String>,
) -> ApiResult {
    AgentKind::parse(&agent)?;
    let conn = app.db.0.lock().unwrap();
    let selection=conn.query_row("SELECT provider_id,model,reasoning_effort,service_tier FROM agent_defaults WHERE agent=?",[&agent],|r|Ok(json!({"provider_id":r.get::<_,String>(0)?,"model":r.get::<_,Option<String>>(1)?,"reasoning_effort":r.get::<_,Option<String>>(2)?,"service_tier":r.get::<_,Option<String>>(3)?}))).optional().map_err(anyhow::Error::from)?;
    Ok(Json(json!({"agent":agent,"selection":selection})))
}
pub(super) async fn save(
    State(app): State<Arc<App>>,
    Path(agent): Path<String>,
    Json(s): Json<Selection>,
) -> ApiResult {
    AgentKind::parse(&agent)?;
    model_providers::validate(&app.db.0.lock().unwrap(), &s.provider_id, &agent)?;
    if s.model.as_ref().is_some_and(|m| m.trim().is_empty()) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Empty model ID".into()));
    }
    tasks::verify_account(&app, Some(&s.provider_id), &agent)?;
    tasks::validate_selection(
        &app,
        &agent,
        Some(&s.provider_id),
        s.model.as_deref(),
        s.reasoning_effort.as_deref(),
        s.service_tier.as_deref(),
        tasks::ModelCheck::Model,
    )
    .await?;
    app.db.0.lock().unwrap().execute("INSERT INTO agent_defaults(agent,provider_id,model,reasoning_effort,service_tier) VALUES(?,?,?,?,?) ON CONFLICT(agent) DO UPDATE SET provider_id=excluded.provider_id,model=excluded.model,reasoning_effort=excluded.reasoning_effort,service_tier=excluded.service_tier",params![agent,s.provider_id,s.model,s.reasoning_effort,s.service_tier]).map_err(anyhow::Error::from)?;
    get_default(State(app), Path(agent)).await
}
pub(super) async fn reset(State(app): State<Arc<App>>, Path(agent): Path<String>) -> ApiResult {
    AgentKind::parse(&agent)?;
    app.db
        .0
        .lock()
        .unwrap()
        .execute("DELETE FROM agent_defaults WHERE agent=?", [&agent])
        .map_err(anyhow::Error::from)?;
    Ok(Json(json!({"agent":agent,"selection":null})))
}
