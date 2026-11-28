mod agents;
mod db;
mod rpc;
mod runner;

use anyhow::{Context, Result};
use axum::{
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{Request, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use db::Db;
use runner::{Action, Control};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    fs::{self, OpenOptions},
    path::PathBuf,
    sync::Arc,
};
use tokio::sync::{mpsc, oneshot, watch};

pub struct App {
    db: Db,
    data: PathBuf,
    codex: String,
    token: String,
    timeout: u64,
    shutdown: watch::Sender<bool>,
    sessions: runner::Sessions,
}
type ApiResult = std::result::Result<Json<Value>, ApiError>;
struct ApiError(StatusCode, String);
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error":self.1}))).into_response()
    }
}
impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        Self(StatusCode::BAD_REQUEST, e.to_string())
    }
}
fn required(s: &str) -> Result<()> {
    anyhow::ensure!(
        !s.trim().is_empty() && s.len() <= 100_000,
        "Expected non-empty text up to 100000 bytes"
    );
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let data = PathBuf::from(std::env::var("CALA_DATA_DIR").unwrap_or_else(|_| ".cala".into()));
    fs::create_dir_all(&data)?;
    let data = data.canonicalize()?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(data.join("host.lock"))?;
    fs2::FileExt::try_lock_exclusive(&lock)
        .context("Another Cala host is using this data directory")?;
    let token_path = data.join("token");
    let token = match std::env::var("CALA_TOKEN") {
        Ok(token) => token,
        Err(_) if token_path.exists() => fs::read_to_string(&token_path)?.trim().into(),
        Err(_) => {
            let token = format!(
                "{}{}",
                uuid::Uuid::new_v4().simple(),
                uuid::Uuid::new_v4().simple()
            );
            let mut opts = OpenOptions::new();
            opts.create_new(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600);
            }
            use std::io::Write;
            opts.open(&token_path)?.write_all(token.as_bytes())?;
            token
        }
    };
    anyhow::ensure!(
        token.len() >= 32,
        "CALA_TOKEN must contain at least 32 characters"
    );
    fs::create_dir_all(data.join("inspiration"))?;
    let db = Db::open(&data.join("cala.sqlite"), &data.join("inspiration"))?;
    let (shutdown, _) = watch::channel(false);
    let app = Arc::new(App {
        db,
        data,
        token,
        codex: std::env::var("CALA_CODEX_BIN").unwrap_or_else(|_| "codex".into()),
        timeout: std::env::var("CALA_RUN_TIMEOUT_SECS")
            .unwrap_or_else(|_| "1800".into())
            .parse()?,
        shutdown,
        sessions: Default::default(),
    });
    let router = Router::new()
        .route("/health", get(|| async { Json(json!({"status":"ok"})) }))
        .route("/v1/snapshot", get(snapshot))
        .route("/v1/providers", get(providers))
        .route("/v1/projects", post(project))
        .route("/v1/topics", post(topic))
        .route("/v1/tasks", post(task))
        .route("/v1/tasks/{id}", get(get_task))
        .route("/v1/tasks/{id}/run", post(start))
        .route("/v1/tasks/{id}/reply", post(reply))
        .route("/v1/tasks/{id}/steer", post(steer))
        .route("/v1/tasks/{id}/stop", post(stop))
        .route("/v1/tasks/{id}/requests", get(requests))
        .route("/v1/tasks/{id}/requests/{request}/respond", post(respond))
        .route("/v1/events", get(events))
        .layer(DefaultBodyLimit::max(128 * 1024))
        .layer(middleware::from_fn_with_state(app.clone(), auth))
        .with_state(app.clone());
    let addr = std::env::var("CALA_LISTEN").unwrap_or_else(|_| "127.0.0.1:4318".into());
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    eprintln!(
        "Cala host listening on {} · data {}",
        listener.local_addr()?,
        app.data.display()
    );
    axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            #[cfg(unix)]
            {
                let mut term =
                    tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                        .expect("SIGTERM handler");
                tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = term.recv() => {} }
            }
            #[cfg(not(unix))]
            {
                let _ = tokio::signal::ctrl_c().await;
            }
            app.shutdown.send_replace(true);
            // Wait for execution cancellation and its database write before releasing the host lock.
            while app.shutdown.receiver_count() > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        })
        .await?;
    drop(lock);
    Ok(())
}
async fn auth(State(app): State<Arc<App>>, req: Request<axum::body::Body>, next: Next) -> Response {
    if req
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        != Some(format!("Bearer {}", app.token).as_str())
    {
        return ApiError(StatusCode::UNAUTHORIZED, "Bearer token required".into()).into_response();
    }
    next.run(req).await
}
async fn snapshot(State(app): State<Arc<App>>) -> ApiResult {
    Ok(Json(app.db.snapshot()?))
}
#[derive(Deserialize)]
struct NewProject {
    name: String,
    workdir: PathBuf,
}
async fn project(State(app): State<Arc<App>>, Json(body): Json<NewProject>) -> ApiResult {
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
    Ok(Json(app.db.project(&body.name, &dir)?))
}
#[derive(Deserialize)]
struct NewTopic {
    project_id: String,
    title: String,
}
async fn topic(State(app): State<Arc<App>>, Json(body): Json<NewTopic>) -> ApiResult {
    required(&body.title)?;
    Ok(Json(app.db.topic(&body.project_id, &body.title)?))
}
#[derive(Deserialize)]
struct NewTask {
    topic_id: String,
    title: String,
    prompt: String,
    #[serde(default)]
    autonomy: Option<String>,
    #[serde(default = "codex_provider")]
    provider: String,
}
fn codex_provider() -> String {
    "codex".into()
}
async fn task(State(app): State<Arc<App>>, Json(body): Json<NewTask>) -> ApiResult {
    required(&body.title)?;
    required(&body.prompt)?;
    let provider = agents::Provider::parse(&body.provider)?;
    let mode = body.autonomy.as_deref().unwrap_or(provider.default_mode());
    let valid = if provider == agents::Provider::Codex {
        matches!(mode, "read-only" | "workspace-write")
    } else {
        mode == "supervised"
    };
    if !valid {
        return Err(ApiError(StatusCode::BAD_REQUEST,"Unsupported autonomy mode for this provider; non-Codex providers support supervised (native permissions, not an OS sandbox)".into()));
    }
    Ok(Json(app.db.task_for_provider(
        &body.topic_id,
        &body.title,
        &body.prompt,
        mode,
        provider.name(),
    )?))
}
async fn providers() -> Json<Value> {
    let providers=[agents::Provider::Codex,agents::Provider::Claude,agents::Provider::OpenCode,agents::Provider::Gemini].map(|p|json!({"id":p.name(),"default_autonomy":p.default_mode(),"capabilities":p.capabilities()}));
    Json(json!({"providers":providers}))
}

async fn get_task(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    app.db
        .get_task(&id)
        .map(Json)
        .map_err(|e| ApiError(StatusCode::NOT_FOUND, e.to_string()))
}
#[derive(Deserialize)]
struct Cursor {
    #[serde(default)]
    after: i64,
}
async fn events(State(app): State<Arc<App>>, Query(cursor): Query<Cursor>) -> ApiResult {
    let events = app.db.events(cursor.after)?;
    Ok(Json(
        json!({"next_cursor":events.last().map(|v|v["id"].as_i64().unwrap()).unwrap_or(cursor.after),"events":events}),
    ))
}
fn launch(app: Arc<App>, id: String, prompt: Option<String>) -> ApiResult {
    let shutdown = app.shutdown.subscribe();
    if *shutdown.borrow() {
        return Err(ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "Host is shutting down".into(),
        ));
    }
    let mut sessions = app.sessions.lock().unwrap();
    // Keep claim + enqueue atomic with runtime cleanup and competing starts.
    let existing = sessions.get(&id).cloned();
    if existing.as_ref().is_some_and(|tx| tx.capacity() == 0) {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Session command queue is full".into(),
        ));
    }
    let work = app.db.claim(&id, prompt.as_deref()).map_err(conflict)?;
    let message = work.1.clone();
    let sender = if let Some(sender) = existing {
        sender
    } else {
        let (tx, rx) = mpsc::channel(32);
        sessions.insert(id.clone(), tx.clone());
        tokio::spawn(runner::run(app.clone(), id.clone(), work, rx, shutdown));
        tx
    };
    if sender
        .try_send(Control {
            action: Action::Start(message),
            reply: None,
        })
        .is_err()
    {
        app.db.finish(
            &id,
            "failed",
            json!({"error":"Session closed before submission"}),
        )?;
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Session closed; refresh before retrying".into(),
        ));
    }
    Ok(Json(app.db.get_task(&id)?))
}
fn conflict(error: impl std::fmt::Display) -> ApiError {
    ApiError(StatusCode::CONFLICT, error.to_string())
}
async fn command(app: &App, id: &str, action: Action) -> ApiResult {
    let sender = app
        .sessions
        .lock()
        .unwrap()
        .get(id)
        .cloned()
        .ok_or_else(|| conflict("No live session"))?;
    let (tx, rx) = oneshot::channel();
    sender
        .try_send(Control {
            action,
            reply: Some(tx),
        })
        .map_err(|_| conflict("Session closed or busy"))?;
    let response = tokio::time::timeout(std::time::Duration::from_secs(45), rx)
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::GATEWAY_TIMEOUT,
                "Delivery unknown; refresh state, do not automatically retry".into(),
            )
        })?
        .map_err(|_| conflict("Session closed; refresh state"))?
        .map_err(conflict)?;
    Ok(Json(response))
}
async fn start(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    launch(app, id, None)
}
#[derive(Deserialize)]
struct Reply {
    prompt: String,
}
async fn reply(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Reply>,
) -> ApiResult {
    required(&body.prompt)?;
    let task = app.db.get_task(&id)?;
    if matches!(
        task["status"].as_str(),
        Some("running" | "waiting_for_approval" | "needs_input")
    ) {
        command(
            &app,
            &id,
            Action::Steer {
                prompt: body.prompt,
                expected: None,
            },
        )
        .await
    } else {
        launch(app, id, Some(body.prompt))
    }
}
#[derive(Deserialize)]
struct Steer {
    prompt: String,
    expected_turn_id: String,
}
async fn steer(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Steer>,
) -> ApiResult {
    required(&body.prompt)?;
    required(&body.expected_turn_id)?;
    command(
        &app,
        &id,
        Action::Steer {
            prompt: body.prompt,
            expected: Some(body.expected_turn_id),
        },
    )
    .await
}
async fn stop(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    command(&app, &id, Action::Interrupt).await
}
async fn requests(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    Ok(Json(json!({"requests":app.db.requests(&id)?})))
}
#[derive(Deserialize)]
struct Respond {
    response: Value,
}
async fn respond(
    State(app): State<Arc<App>>,
    Path((id, request)): Path<(String, String)>,
    Json(body): Json<Respond>,
) -> ApiResult {
    command(
        &app,
        &id,
        Action::Respond {
            request,
            response: body.response,
        },
    )
    .await
}
