use super::*;
use crate::providers::connections::{key_path, save_key};
use rusqlite::{params, OptionalExtension};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Create {
    name: String,
    kind: String,
    base_url: Option<String>,
    api_key: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Update {
    name: Option<String>,
    api_key: Option<String>,
}
fn metadata(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    Ok(
        json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,"kind":r.get::<_,String>(2)?,"base_url":r.get::<_,String>(3)?}),
    )
}
pub(super) async fn list(State(app): State<Arc<App>>) -> ApiResult {
    let c = app.db.0.lock().unwrap();
    let mut q = c
        .prepare("SELECT id,name,kind,base_url FROM model_connections ORDER BY name,id")
        .map_err(anyhow::Error::from)?;
    let connections = q
        .query_map([], metadata)
        .and_then(|r| r.collect::<rusqlite::Result<Vec<_>>>())
        .map_err(anyhow::Error::from)?;
    Ok(Json(json!({"connections":connections})))
}
pub(super) async fn create(State(app): State<Arc<App>>, Json(body): Json<Create>) -> ApiResult {
    required(&body.name)?;
    let base = match body.kind.as_str() {
        "openrouter" if body.base_url.is_none() => "https://openrouter.ai/api/v1".to_owned(),
        "responses" | "anthropic" => {
            let url = url::Url::parse(body.base_url.as_deref().unwrap_or(""))
                .map_err(anyhow::Error::from)?;
            let local = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
            if !(url.scheme() == "https" || local && url.scheme() == "http")
                || url.host().is_none()
                || !url.username().is_empty()
                || url.password().is_some()
                || url.query().is_some()
                || url.fragment().is_some()
            {
                return Err(ApiError(
                    StatusCode::BAD_REQUEST,
                    "Expected HTTPS Base URL (HTTP allowed on localhost)".into(),
                ));
            }
            url.as_str().trim_end_matches('/').into()
        }
        _ => {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Choose openrouter (no Base URL), responses, or anthropic".into(),
            ))
        }
    };
    let id = uuid::Uuid::new_v4().to_string();
    let c = app.db.0.lock().unwrap();
    save_key(&app.data, &id, &body.api_key)?;
    if let Err(e) = c.execute(
        "INSERT INTO model_connections VALUES(?,?,?,?)",
        params![id, body.name, body.kind, base],
    ) {
        let _ = std::fs::remove_file(key_path(&app.data, &id));
        return Err(anyhow::Error::from(e).into());
    }
    Ok(Json(
        json!({"id":id,"name":body.name,"kind":body.kind,"base_url":base}),
    ))
}
pub(super) async fn update(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Update>,
) -> ApiResult {
    if let Some(name) = &body.name {
        required(name)?;
    }
    let c = app.db.0.lock().unwrap();
    let mut item = c
        .query_row(
            "SELECT id,name,kind,base_url FROM model_connections WHERE id=?",
            [&id],
            metadata,
        )
        .optional()
        .map_err(anyhow::Error::from)?
        .ok_or(ApiError(
            StatusCode::NOT_FOUND,
            "Unknown model connection".into(),
        ))?;
    if let Some(key) = body.api_key {
        save_key(&app.data, &id, &key)?;
    }
    if let Some(name) = body.name {
        c.execute(
            "UPDATE model_connections SET name=? WHERE id=?",
            params![name, id],
        )
        .map_err(anyhow::Error::from)?;
        item["name"] = json!(name);
    }
    Ok(Json(item))
}
pub(super) async fn remove(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    let mut c = app.db.0.lock().unwrap();
    let tx = c.transaction().map_err(anyhow::Error::from)?;
    let pending:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM sessions WHERE json_extract(next_config,'$.connection_id')=?)",[&id],|r|r.get(0)).map_err(anyhow::Error::from)?;
    if pending {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Connection selected for next turn".into(),
        ));
    }
    let n = tx
        .execute("DELETE FROM model_connections WHERE id=?", [&id])
        .map_err(|_| ApiError(StatusCode::CONFLICT, "Connection is in use".into()))?;
    if n == 0 {
        return Err(ApiError(
            StatusCode::NOT_FOUND,
            "Unknown model connection".into(),
        ));
    }
    match std::fs::remove_file(key_path(&app.data, &id)) {
        Ok(()) => (),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(anyhow::Error::from(e).into()),
    }
    tx.commit().map_err(anyhow::Error::from)?;
    Ok(Json(json!({})))
}
