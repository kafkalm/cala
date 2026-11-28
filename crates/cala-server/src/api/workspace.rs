use super::*;
pub(super) async fn snapshot(State(app): State<Arc<App>>) -> ApiResult {
    Ok(Json(app.db.snapshot()?))
}
#[derive(Deserialize)]
pub(super) struct NewProject {
    name: String,
    workdir: PathBuf,
}
pub(super) async fn project(
    State(app): State<Arc<App>>,
    Json(body): Json<NewProject>,
) -> ApiResult {
    required(&body.name)?;
    if !body.workdir.is_absolute() {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "workdir must be absolute".into(),
        ));
    }
    let dir = body.workdir.canonicalize().map_err(anyhow::Error::from)?;
    if !dir.is_dir() {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "workdir must be a directory".into(),
        ));
    }
    Ok(Json(json!(app.db.projects().project(&body.name, &dir)?)))
}
#[derive(Deserialize)]
pub(super) struct NewTopic {
    project_id: String,
    title: String,
}
pub(super) async fn topic(State(app): State<Arc<App>>, Json(body): Json<NewTopic>) -> ApiResult {
    required(&body.title)?;
    Ok(Json(json!(app
        .db
        .topics()
        .topic(&body.project_id, &body.title)?)))
}
