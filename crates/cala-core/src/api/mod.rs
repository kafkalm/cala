mod acp_registry;
mod agent_defaults;
mod agent_install;
pub(crate) mod bot;
mod branches;
mod card_extensions;
mod compression;
mod context;
pub(crate) mod device_info;
mod federation;
mod git_graph;
mod git_tools;
pub(crate) use git_tools::DiskScan;
pub(crate) mod terminal;
mod topic_sources;
use crate::extensions::{self, Action as ExtensionAction};
use crate::runtime::Action;
use crate::App;
use anyhow::Result;
use axum::{
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{Request, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{path::PathBuf, sync::Arc};
pub(crate) mod accounts;
mod channels;
mod email;
mod events;
mod feishu;
mod model_catalogs;
mod model_providers;
pub(crate) use model_catalogs::ModelCatalogs;
mod subscriptions;
pub(crate) use model_providers::UsageCache;
mod orchestrations;
mod pair_code;
mod pairing;
mod remote_routes;
pub(crate) use pairing::enable_lan as restore_pairing_access;
mod collaboration;
mod file_actions;
mod mesh;
pub(crate) mod mesh_memory;
mod peers;
pub(crate) mod ports;
mod preview;
mod project_history;
pub(crate) mod races;
mod radar;
pub(crate) mod receipts;
pub(crate) mod schedules;
mod session_changes;
mod session_files;
mod session_suggestions;
pub(crate) mod side_chat;
mod slack_bindings;
pub(crate) mod tasks;
mod workspace;
use crate::commands::{command, launch};
use events::*;
use tasks::*;
use workspace::*;
// Keep blocking analytical reads off the async request workers.
async fn report<T: Send + 'static>(
    app: Arc<App>,
    query: impl FnOnce(&crate::sqlite::Db) -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(move || query(&app.db)).await?
}

pub(crate) type ApiResult = std::result::Result<Json<Value>, ApiError>;
#[derive(Clone, Debug)]
pub(crate) struct ApiError(pub(crate) StatusCode, pub(crate) String);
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

pub fn router(app: Arc<App>) -> Router {
    let large_reads = Router::new()
        .route("/v1/snapshot", get(snapshot))
        .route("/v1/spaces/{id}/snapshot", get(space_snapshot))
        .route(
            "/v1/workspace/spaces/{id}/snapshot",
            get(federation::snapshot),
        )
        .route(
            "/v1/spaces/{id}/token-activity",
            get(workspace::token_activity),
        )
        .route(
            "/v1/workspace/spaces/{id}/token-activity",
            get(federation::activity),
        )
        .route("/v1/events", get(events))
        .route(
            "/v1/tasks/{id}/session/side/history",
            get(side_chat::history)
                .post(side_chat::import)
                .layer(DefaultBodyLimit::max(side_chat::IMPORT_LIMIT)),
        )
        .layer(middleware::from_fn(compression::large_json));
    Router::new()
        .merge(large_reads)
        .route("/v1/extensions", get(extension_list))
        .route("/v1/extensions/{service}/install",post(extension_install))
        .route("/v1/extensions/{service}/update",post(extension_update))
        .route("/v1/extensions/update",post(extension_update_all))
        .route("/v1/extensions/{service}",axum::routing::delete(extension_uninstall))
        .route("/v1/connectors/installations",get(connector_installations))
        .route("/v1/connectors/{service}/install",post(install_connector))
        .route("/v1/connectors/slack/setup",
            get(slack_status).put(slack_configure).post(slack_start).delete(slack_stop)
            .route_layer(middleware::from_fn_with_state(app.clone(), pairing::host_or_peer)))

        .route(
            "/v1/connectors/feishu/setup",
            get(feishu::status)
                .post(feishu::connect)
                .delete(feishu::stop),
        )
        .route(
            "/v1/attachments",
            post(preview::upload).layer(DefaultBodyLimit::max(crate::attachments::BODY_LIMIT)),
        )
        .merge(bot::routes())
        .merge(schedules::routes())
        .merge(mesh::routes())
        .merge(card_extensions::routes())
        .merge(email::routes())
        .merge(radar::routes())
        .route(
            "/v1/git",
            get(|| async {
                let version = crate::worktree::git_version().await?;
                Ok::<_, ApiError>(Json(
                    json!({"installed":version.is_some(),"version":version,"platform":std::env::consts::OS}),
                ))
            }),
        )
        .route("/v1/git/worktrees",get(git_tools::settings).patch(git_tools::save_settings))
        .route("/v1/git/worktrees/usage",get(git_tools::usage))
        .route("/v1/git/worktrees/expiry",get(git_tools::preview_expiry))
        .route("/v1/git/versions", get(git_tools::versions))
        .route("/v1/git/update", post(git_tools::update))
        .route("/health", get(|| async { Json(json!({"status":"ok"})) }))
        .route(
            "/v1/connectors/feishu/accounts",
            get(feishu::accounts).post(feishu::add_account),
        )
        .route(
            "/v1/connectors/slack/bindings",
            get(slack_bindings::list).post(slack_bindings::bind),
        )
        .route(
            "/v1/connectors/slack/bindings/{project}",
            axum::routing::delete(slack_bindings::remove),
        )
        .route(
            "/v1/workspace/spaces/{id}/monitor",
            get(federation::monitor),
        )
        .route(
            "/v1/workspace/topics/{id}/sources",
            get(topic_sources::workspace),
        )
        .route(
            "/v1/topics/{id}/sources",
            get(topic_sources::list).post(topic_sources::add),
        )
        .route(
            "/v1/topics/{topic}/sources/{id}",
            axum::routing::delete(topic_sources::remove),
        )
        .route("/v1/workspace/connections", get(federation::catalog))
        .route("/v1/spaces", get(spaces).post(create_space))
        .route("/v1/spaces/{id}", axum::routing::patch(update_space))
        .route("/v1/spaces/{id}/archive",get(workspace::archive))
        .route("/v1/spaces/{id}/monitor", get(workspace::monitor))
        .route("/v1/device/info", get(device_info::get))
        .route("/v1/connectors/feishu/groups", get(feishu::groups))
        .route(
            "/v1/connectors/feishu/route",
            get(feishu::route).post(feishu::save_route),
        )
        .route(
            "/v1/connectors/feishu/bindings",
            get(feishu::list).post(feishu::bind),
        )
        .route(
            "/v1/connectors/feishu/bindings/{project}/{kind}",
            axum::routing::delete(feishu::remove),
        )
        .route(
            "/v1/orchestrations",
            post(orchestrations::create).get(orchestrations::list),
        )
        .route("/v1/orchestrations/{id}", get(orchestrations::get))
        .route(
            "/v1/tasks/{id}/dispatches",
            post(orchestrations::dispatch_task),
        )
        .route(
            "/v1/tasks/{id}/dispatches/rework",
            post(orchestrations::rework_task),
        )
        .route(
            "/v1/tasks/{id}/delegations/{key}",
            get(orchestrations::assignment),
        )
        .route("/v1/tasks/{id}/changes", get(session_changes::changes))
        .route("/v1/tasks/{id}/git-graph", get(git_graph::read))
        .route("/v1/topics/{id}/changes", get(session_changes::topic_changes))
        .route("/v1/projects/{id}/skills", get(session_suggestions::project_skills))
        .route("/v1/projects/{id}/branches", get(branches::list))
        .route("/v1/projects/{id}/files", get(session_files::project_files))
        .route("/v1/tasks/{id}/skills", get(session_suggestions::skills))
        .route(
            "/v1/tasks/{id}/session/side/{request}",
            post(side_chat::ask).get(side_chat::status).delete(side_chat::stop),
        )
        .route("/v1/tasks/{id}/session/restore", post(tasks::restore))
        .route("/v1/tasks/{id}/session/prediction", post(session_suggestions::prediction))
        .route(
            "/v1/tasks/{id}/files",
            get(session_files::files)
                .post(session_files::existing)
                .merge(put(file_actions::edit).layer(DefaultBodyLimit::max(24 * 1024 * 1024))),
        )
        .route(
            "/v1/tasks/{id}/file",
            get(preview::file).post(preview::open_file).merge(put(preview::save).layer(DefaultBodyLimit::max(preview::EDIT_LIMIT))),
        )
        .route(
            "/v1/tasks/{id}/browser/{action}",
            post(preview::action).get(preview::read_browser),
        )
        .route(
            "/v1/tasks/{id}/browser",
            axum::routing::delete(preview::close),
        )
        .route("/v1/connection-catalog", get(channels::catalog))
        .route("/v1/external-channels", get(channels::external))
        .route("/v1/connectors/feishu/external", get(channels::registered).post(channels::register_external))
        .route("/v1/codex-accounts", get(accounts::list))
        .route(
            "/v1/projects/{id}/account",
            get(accounts::project).post(accounts::save_project),
        )
        .route("/v1/tasks/read", post(workspace::mark_read))
        .route("/v1/tasks/{id}/read", post(workspace::read_task))
        .route("/v1/tasks/{id}/account", post(accounts::save_task))
        .route("/v1/tasks/{id}/session/context", get(context::breakdown))
        .route("/v1/tasks/{id}/session/processes", get(tasks::processes))
        .route("/v1/tasks/{id}/session/processes/stop",post(tasks::stop_process))
        .route(
            "/v1/tasks/{id}/session/config",
            get(tasks::config).put(tasks::set_config).patch(tasks::patch_config),
        )
        .route(
            "/v1/tasks/{id}/session/compact",
            get(tasks::compact_state).post(tasks::compact),
        )
        .route("/v1/providers/usage", get(model_providers::usage))
        .route(
            "/v1/subscriptions/{source}/accounts",
            get(subscriptions::list).post(subscriptions::add),
        )
        .route(
            "/v1/subscriptions/{source}/accounts/order",
            put(subscriptions::reorder),
        )
        .route(
            "/v1/subscriptions/{source}/accounts/{id}",
            axum::routing::patch(subscriptions::rename).delete(subscriptions::remove),
        )
        .route(
            "/v1/subscriptions/{source}/accounts/{id}/login",
            get(subscriptions::login_status).post(subscriptions::login).delete(subscriptions::cancel_login),
        )
        .route(
            "/v1/subscriptions/{source}/policy",
            get(subscriptions::policy).put(subscriptions::save_policy),
        )
        .route("/v1/providers/{id}/login", post(model_providers::login))
        .route("/v1/provider-presets", get(model_providers::sources))
        .route("/v1/agents", get(tasks::agents))
        .route(
            "/v1/providers/chatgpt/policy",
            get(accounts::source_policy).put(accounts::save_source_policy),
        )
        .route(
            "/v1/providers/chatgpt/accounts/order",
            put(accounts::reorder),
        )
        .route("/v1/agents/registry", get(acp_registry::catalog))
        .route("/v1/agents/registrations", post(acp_registry::register))
        .route("/v1/agents/registrations/{id}", axum::routing::delete(acp_registry::remove))
        .route("/v1/agents/installations", get(agent_install::list))
        .route("/v1/agents/{id}/install", post(agent_install::start))
        .route("/v1/agents/{id}/versions", get(agent_install::versions))
        .route("/v1/agents/{id}/update", post(agent_install::update))
        .route("/v1/agents/{id}/install/log", get(agent_install::logs))
        .route("/v1/agents/{id}/launch", put(agent_install::launch))
        .route("/v1/agents/{id}/executable", put(agent_install::configure))
        .route(
            "/v1/agents/{id}/defaults",
            get(agent_defaults::get_default)
                .put(agent_defaults::save)
                .delete(agent_defaults::reset),
        )
        .route("/v1/agents/{id}/models", get(tasks::models))
        .route(
            "/v1/providers",
            get(model_providers::list).post(model_providers::create),
        )
        .route(
            "/v1/providers/{id}",
            axum::routing::patch(model_providers::update).delete(model_providers::remove),
        )
        .route(
            "/v1/projects/{id}",
            axum::routing::patch(workspace::settings),
        )
        .route("/v1/topics/{id}/races", post(races::start_existing))
        .route("/v1/tasks/{id}/races", post(races::dispatch))
        .route("/v1/race-criteria/{id}", axum::routing::delete(races::acceptance::cancel))
        .route("/v1/race-criteria", post(races::acceptance::draft))
        .route("/v1/races/{id}/checks/{root}",get(races::acceptance::detail))
        .route("/v1/races/{id}", get(races::details))
        .route("/v1/races/{id}/adopt", post(races::adopt))
        .route("/v1/topics/start", post(workspace::start_topic))
        .route("/v1/topics/{id}/run", post(workspace::run_topic))
        .route(
            "/v1/projects/{id}/orchestrator",
            get(project_orchestrator).put(set_project_orchestrator),
        )
        .route("/v1/projects", post(project))
        .route("/v1/project-sessions", get(workspace::project_sessions))
        .route(
            "/v1/topics/{id}/archive",
            post(workspace::set_archived).delete(workspace::set_archived),
        )
        .route("/v1/topics", get(collaboration::topics).post(topic))
        .route("/v1/topics/{id}", axum::routing::patch(rename))
        .route("/v1/tasks", get(collaboration::tasks).post(task))
        .route("/v1/tasks/{id}/result", get(collaboration::result))
        .route("/v1/session-retention", get(tasks::retention).patch(tasks::save_retention))
        .route("/v1/session-trash/purge", post(tasks::purge))
        .route("/v1/tasks/{id}/restore", post(tasks::restore_session))
        .route("/v1/tasks/{id}", get(get_task).delete(tasks::delete_session))
        .route(
            "/v1/tasks/{id}/switch-agent",
            get(tasks::switch_status).post(tasks::switch_agent),
        )
        .route("/v1/tasks/{id}/session/history", get(tasks::history))
        .route("/v1/tasks/{id}/preview-stream/{port}", get(ports::executor))
        .route("/v1/terminal", post(terminal::home_ticket))
        .route("/v1/tasks/{id}/terminal", post(terminal::ticket).get(terminal::executor))
        .route("/v1/tasks/{id}/run", post(start))
        .route("/v1/tasks/{id}/reply", post(reply))
        .route("/v1/tasks/{id}/steer", post(steer))
        .route("/v1/tasks/{id}/interrupt", post(interrupt))
        .route("/v1/tasks/{id}/resume", post(tasks::resume))
        .route("/v1/tasks/{id}/requests", get(requests))
        .route("/v1/tasks/{id}/requests/{request}/respond", post(respond))
        .route("/v1/operations/{id}", get(receipts::get_receipt))
        .route_layer(middleware::from_fn_with_state(
            app.clone(),
            receipts::record,
        ))
        .route_layer(middleware::from_fn_with_state(app.clone(), auth))
        .merge(
            Router::new()
                .route(
                    "/v1/connector-channels",
                    get(channels::remote).post(channels::save),
                )
                .route(
                    "/v1/device/codex-accounts",
                    post(accounts::add).put(accounts::reorder),
                )
                .route(
                    "/v1/device/codex-accounts/{id}/login",
                    post(accounts::login),
                )
                .route("/v1/device/processes", get(tasks::resources))
                .route("/v1/device/processes/stop", post(tasks::stop_resource))
                .route("/v1/card-extensions/inspect", post(card_extensions::inspect))
                .route("/v1/card-extensions/install", post(card_extensions::install))
                .route("/v1/connectors/slack/accounts", get(slack_accounts))
                .route_layer(middleware::from_fn_with_state(
                    app.clone(),
                    pairing::host_only,
                )),
        )
        .merge(mesh::management(app.clone()))
        .merge(peers::routes(app.clone()))
        .merge(pairing::routes(app.clone()))
        .merge(pair_code::routes(app.clone()))
        .route("/v1/terminal/{ticket}", get(terminal::connect))
        .layer(DefaultBodyLimit::max(128 * 1024))
        .with_state(app)
}
fn bearer(req: &Request<axum::body::Body>) -> Option<&str> {
    req.headers()
        .get("authorization")?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
}
fn unauthorized() -> Response {
    ApiError(
        StatusCode::UNAUTHORIZED,
        "Valid bearer token required".into(),
    )
    .into_response()
}
fn schedule_write(method: &axum::http::Method, path: &str) -> bool {
    *method != axum::http::Method::GET
        && (path.starts_with("/v1/bot/schedules") || path.starts_with("/v1/schedules"))
}

async fn auth(
    State(app): State<Arc<App>>,
    mut req: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let Some(token) = bearer(&req) else {
        return unauthorized();
    };
    let mut bot_read = None;
    if token.starts_with("bot-") && token != app.token {
        let Some(path) = mesh::bot_path(req.method(), req.uri().path()) else {
            return unauthorized();
        };
        let Some(turn) = bot::authorized(&app, token, &path) else {
            return unauthorized();
        };
        if !bot::permitted(req.method(), &path) {
            return ApiError(
                StatusCode::FORBIDDEN,
                "Unavailable to Cala Bot. See cala bot capabilities".into(),
            )
            .into_response();
        }
        // Check the original caller before a remote request loses its local BotTurn.
        if schedule_write(req.method(), &path)
            && !bot::schedules::interactive(&app.db.0.lock().unwrap(), &turn)
        {
            return ApiError(
                StatusCode::FORBIDDEN,
                "Manage schedules from an interactive request".into(),
            )
            .into_response();
        }
        if req.method() == "GET" {
            bot_read =
                bot::read_kind(&path, req.uri().query()).map(|kind| (token.to_owned(), kind));
        }
        req.extensions_mut().insert(turn);
    } else if token.starts_with("session-") && token != app.token {
        let Some(identity) = app.cli_sessions.lock().unwrap().get(token).cloned() else {
            return unauthorized();
        };
        if !identity.permits(req.method(), req.uri().path()) {
            return ApiError(
                StatusCode::FORBIDDEN,
                "Unavailable to this session. See cala task --help or ask Cala Bot with cala bot ask".into(),
            )
            .into_response();
        }
        if schedule_write(req.method(), req.uri().path())
            && !matches!(
                crate::schedules::turn_schedule(&app.db.0.lock().unwrap(), &identity.task),
                Ok(None)
            )
        {
            return ApiError(
                StatusCode::FORBIDDEN,
                "Manage schedules from an interactive request".into(),
            )
            .into_response();
        }
        req.extensions_mut().insert(identity);
    } else if token != app.token {
        match pairing::authorize_client(&app, token, req.headers()) {
            Ok(true) => (),
            Ok(false) => return unauthorized(),
            Err(err) => return err.into_response(),
        }
    }
    if req.method() == "POST"
        && req.extensions().get::<bot::BotTurn>().is_none()
        && (matches!(
            req.uri().path(),
            "/v1/bot/delegate" | "/v1/bot/progress" | "/v1/bot/files"
        ) || (req.uri().path().starts_with("/v1/bot/jobs/")
            && req.uri().path().ends_with("/forward")))
    {
        return ApiError(
            StatusCode::FORBIDDEN,
            "Requires a running Cala Bot job".into(),
        )
        .into_response();
    }
    if let Err(e) = mesh::authenticate(&app, &mut req) {
        return e.into_response();
    }
    let response = next.run(req).await;
    if let Some((token, kind)) = bot_read {
        if response.status().is_success() {
            bot::record_read(&app, &token, kind);
        }
    }
    response
}

impl From<crate::commands::CommandError> for ApiError {
    fn from(error: crate::commands::CommandError) -> Self {
        use crate::commands::CommandError::*;
        match error {
            Unavailable(m) => Self(StatusCode::SERVICE_UNAVAILABLE, m),
            Conflict(m) => Self(StatusCode::CONFLICT, m),
            Timeout(m) => Self(StatusCode::GATEWAY_TIMEOUT, m),
            Invalid(e) => e.into(),
        }
    }
}

async fn extension_list(State(app): State<Arc<App>>) -> ApiResult {
    Ok(Json(extensions::status(&app.data).await))
}
async fn extension_install(State(app): State<Arc<App>>, Path(service): Path<String>) -> ApiResult {
    Ok(Json(
        extensions::change(&app, Some(&service), ExtensionAction::Install).await?,
    ))
}
async fn extension_update(State(app): State<Arc<App>>, Path(service): Path<String>) -> ApiResult {
    Ok(Json(
        extensions::change(&app, Some(&service), ExtensionAction::Update).await?,
    ))
}
async fn extension_update_all(State(app): State<Arc<App>>) -> ApiResult {
    Ok(Json(
        extensions::change(&app, None, ExtensionAction::Update).await?,
    ))
}
async fn extension_uninstall(
    State(app): State<Arc<App>>,
    Path(service): Path<String>,
) -> ApiResult {
    Ok(Json(
        extensions::change(&app, Some(&service), ExtensionAction::Uninstall).await?,
    ))
}
// Compatibility for clients predating the extension API.
async fn connector_installations(state: State<Arc<App>>) -> ApiResult {
    Ok(Json(extensions::legacy(extension_list(state).await?.0)))
}
async fn install_connector(state: State<Arc<App>>, service: Path<String>) -> ApiResult {
    Ok(Json(extensions::legacy(
        extension_install(state, service).await?.0,
    )))
}

#[derive(Deserialize)]
struct SlackAccount {
    account: Option<String>,
}
impl SlackAccount {
    fn directory(&self, app: &App) -> anyhow::Result<std::path::PathBuf> {
        crate::connectors::slack::Worker::directory(
            &app.data,
            self.account.as_deref().unwrap_or("default"),
        )
    }
}
async fn slack_accounts(State(app): State<Arc<App>>) -> ApiResult {
    use crate::connectors::slack::{Installation, Worker};
    let mut list = Vec::new();
    for (id, dir) in Worker::accounts(&app.data)? {
        let config: Installation = serde_json::from_slice(
            &std::fs::read(dir.join("slack-installation.json")).map_err(anyhow::Error::from)?,
        )
        .map_err(anyhow::Error::from)?;
        let status = app.slack.status(&dir)?;
        let name = if config.name.is_empty() {
            status["name"].as_str().unwrap_or("Slack")
        } else {
            &config.name
        };
        list.push(json!({"id":id,"name":name,"status":status}));
    }
    Ok(Json(json!(list)))
}
async fn slack_status(
    State(app): State<Arc<App>>,
    Query(account): Query<SlackAccount>,
) -> ApiResult {
    Ok(Json(app.slack.status(&account.directory(&app)?)?))
}
async fn slack_start(
    State(app): State<Arc<App>>,
    Query(account): Query<SlackAccount>,
) -> ApiResult {
    app.slack.start(
        account.account.as_deref().unwrap_or("default"),
        &app.data,
        app.feishu.url.get().unwrap(),
        &app.token,
    )?;
    slack_status(State(app), Query(account)).await
}
async fn slack_stop(State(app): State<Arc<App>>, Query(account): Query<SlackAccount>) -> ApiResult {
    app.slack.stop(&account.directory(&app)?)?;
    slack_status(State(app), Query(account)).await
}

async fn slack_configure(
    State(app): State<Arc<App>>,
    Query(account): Query<SlackAccount>,
    Json(config): Json<crate::connectors::slack::Installation>,
) -> ApiResult {
    app.slack.configure(&account.directory(&app)?, &config)?;
    slack_status(State(app), Query(account)).await
}
