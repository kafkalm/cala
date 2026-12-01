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
    let (file, mime) = app.preview_file(&task, &input.path).await?;
    let bytes = tokio::fs::read(file).await.map_err(anyhow::Error::from)?;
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
