use super::*;
use crate::radar::email::{self, gmail};

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/v1/connectors/gmail/start", post(start_google))
        .route("/v1/connectors/gmail/finish", post(finish_google))
        .route("/v1/connectors/gmail/accounts", get(google_accounts))
        .route("/v1/connectors/gmail/labels", get(google_labels))
        .route("/v1/connectors/gmail/preview", get(x_preview))
        .route("/v1/connectors/email/discover", get(discover))
        .route("/v1/connectors/email/accounts", get(accounts).post(connect))
        .route("/v1/connectors/email/folders", get(folders))
}

#[derive(Deserialize)]
struct Address {
    address: String,
}

async fn discover(Query(q): Query<Address>) -> ApiResult {
    Ok(Json(email::discover(&q.address).await?))
}
async fn accounts(State(app): State<Arc<App>>) -> ApiResult {
    Ok(Json(
        json!({"accounts":email::accounts(&app.data.join("imap.json"))?}),
    ))
}
async fn connect(State(app): State<Arc<App>>, Json(input): Json<email::Setup>) -> ApiResult {
    let path = app.data.join("imap.json");
    Ok(Json(
        tokio::task::spawn_blocking(move || email::connect(&path, input))
            .await
            .map_err(anyhow::Error::from)??,
    ))
}
async fn folders(State(app): State<Arc<App>>, Query(q): Query<Address>) -> ApiResult {
    let path = app.data.join("imap.json");
    let folders = tokio::task::spawn_blocking(move || email::folders(&path, q.address.trim()))
        .await
        .map_err(anyhow::Error::from)??;
    Ok(Json(json!({"folders":folders})))
}

#[derive(Deserialize)]
struct Redirect {
    redirect_uri: String,
}
async fn start_google(Json(input): Json<Redirect>) -> ApiResult {
    Ok(Json(gmail::start(&input.redirect_uri)?))
}
#[derive(Deserialize)]
struct Callback {
    state: String,
    code: String,
}
async fn finish_google(State(app): State<Arc<App>>, Json(input): Json<Callback>) -> ApiResult {
    Ok(Json(
        gmail::finish(&app.data, &input.state, &input.code).await?,
    ))
}
async fn google_accounts(State(app): State<Arc<App>>) -> ApiResult {
    Ok(Json(json!({"accounts":gmail::accounts(&app.data)?})))
}
async fn google_labels(State(app): State<Arc<App>>, Query(q): Query<Address>) -> ApiResult {
    Ok(Json(gmail::labels(&app.data, &q.address).await?))
}
async fn x_preview(State(app): State<Arc<App>>, Query(q): Query<Address>) -> ApiResult {
    Ok(Json(gmail::preview(&app.data, &q.address).await?))
}
