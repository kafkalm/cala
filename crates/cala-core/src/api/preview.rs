use super::*;
use crate::preview::FileInput;

pub(super) async fn open_file(
    State(app): State<Arc<App>>,
    Path(task): Path<String>,
    Json(input): Json<FileInput>,
) -> ApiResult {
    Ok(Json(app.open_file(&task, input).await?))
}
pub(super) async fn file(
    State(app): State<Arc<App>>,
    Path(task): Path<String>,
    Query(input): Query<FileInput>,
) -> Result<Response, ApiError> {
    let (mut file, mime) = app.preview_file(&task, &input.path).await?;
    use tokio::io::AsyncReadExt;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .await
        .map_err(anyhow::Error::from)?;
    Ok((
        [
            ("content-type", mime),
            ("x-content-type-options", "nosniff"),
            ("cache-control", "no-store"),
        ],
        bytes,
    )
        .into_response())
}
pub(super) async fn action(
    State(app): State<Arc<App>>,
    Path((task, action)): Path<(String, String)>,
    Json(args): Json<Value>,
) -> ApiResult {
    Ok(Json(
        app.preview_tool(&task, &format!("browser_{action}"), args)
            .await?,
    ))
}
pub(super) async fn close(State(app): State<Arc<App>>, Path(task): Path<String>) -> ApiResult {
    app.db.tasks().get_task(&task)?;
    app.browsers.close(&task);
    Ok(Json(json!({"closed":true})))
}

#[derive(Deserialize)]
pub(super) struct Upload {
    name: String,
    data: String,
}
pub(super) async fn upload(State(app): State<Arc<App>>, Json(body): Json<Upload>) -> ApiResult {
    Ok(Json(json!(
        crate::attachments::store(&app.data, body.name, &body.data).await?
    )))
}

pub(super) async fn read_browser(
    State(app): State<Arc<App>>,
    Path((task, action)): Path<(String, String)>,
) -> ApiResult {
    if !matches!(action.as_str(), "snapshot" | "screenshot") {
        return Err(ApiError(
            StatusCode::NOT_FOUND,
            "Unknown browser view".into(),
        ));
    }
    Ok(Json(
        app.preview_tool(&task, &format!("browser_{action}"), json!({}))
            .await?,
    ))
}
