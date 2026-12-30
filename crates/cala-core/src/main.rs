mod agent_cli;
mod agent_mcp;
mod agents;
mod api;
mod attachments;
mod awake;
mod browser;
mod card_extensions;
mod commands;
mod config;
mod connectors;
mod delegation;
mod extensions;
mod model_providers;
mod orchestration;
mod peers;
mod preview;
mod pricing;
mod processes;
mod project;
mod queries;
mod radar;
mod relay;
mod remote;
mod runtime;
mod schedules;
mod space;
mod sqlite;
mod subscriptions;
mod task;
mod topic;
mod worktree;
use crate::sqlite::Db;
use anyhow::{Context, Result};
use std::process::ExitCode;
use std::{
    fs::{self, OpenOptions},
    path::PathBuf,
    sync::Arc,
};
use tokio::sync::watch;
pub struct App {
    pairing_lan: std::sync::Mutex<Option<String>>,
    remote: remote::Remote,
    awake: awake::KeepAwake,
    db: Db,
    peers: Arc<peers::Peers>,
    ports: api::ports::Previews,
    terminals: api::terminal::Terminals,
    device_activity: std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>,
    devices_revoked: watch::Sender<()>,
    browsers: browser::Browsers,
    extensions: card_extensions::Extensions,
    extension_changes: tokio::sync::Mutex<()>,
    slack: connectors::slack::Worker,
    feishu: connectors::feishu::Worker,
    data: PathBuf,
    agent_probes: agents::probes::Probes,
    model_catalogs: api::ModelCatalogs,
    provider_usage: std::sync::Mutex<api::UsageCache>,
    agent_installs: std::sync::Mutex<std::collections::HashMap<String, serde_json::Value>>,
    subscription_drafts: std::sync::Mutex<std::collections::HashMap<String, &'static str>>,
    subscription_logins: std::sync::Mutex<std::collections::HashMap<String, tokio::process::Child>>,
    token: String,
    session_idle_secs: u64,
    startup_event_id: i64,
    shutdown: watch::Sender<bool>,
    criteria_drafts:
        std::sync::Mutex<std::collections::HashMap<String, tokio::sync::oneshot::Sender<()>>>,
    topic_start: std::sync::Mutex<()>,
    processes: processes::Processes,
    sessions: crate::runtime::Sessions,
    side_chats: api::side_chat::Questions,
    radar_analyses: radar::Analyses,
    cli_sessions: agent_cli::Sessions,
    mcp: Arc<agent_mcp::Hub>,
    bot_updates: tokio::sync::Notify,
    bot_processes: agents::BotProcessPool,
    bot_home_processes: agents::BotProcessPool,
    bot_context_reads: api::bot::ContextReads,
    bot_streams: api::bot::Streams,
    bot_revision: watch::Sender<u64>,
    worktrees: worktree::Worktrees,
    compress_sessions: tokio::sync::Notify,
    default_cleanup_minutes: i64,
    disk_scan: api::DiskScan,
}
fn main() -> Result<ExitCode> {
    // Core-only SSH installations expose the same CLI via a session-local link.
    if std::env::args_os().next().is_some_and(|arg| {
        std::path::Path::new(&arg)
            .file_stem()
            .is_some_and(|s| s == "cala")
    }) {
        return Ok(cala_core::cli_main());
    }
    serve()?;
    Ok(ExitCode::SUCCESS)
}

#[tokio::main]
async fn serve() -> Result<()> {
    if std::env::args().nth(1).as_deref() == Some("agent-mcp") {
        return agent_mcp::relay().await;
    }
    let _ = tokio_rustls::rustls::crypto::ring::default_provider().install_default();
    let (app, lock) = config::load().await?;
    tokio::spawn(api::device_info::warm());
    let router = api::router(app.clone());
    let addr = std::env::var("CALA_LISTEN").unwrap_or_else(|_| "127.0.0.1:4318".into());
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    let mut local_addr = listener.local_addr()?;
    if local_addr.ip().is_unspecified() {
        local_addr.set_ip(if local_addr.is_ipv4() {
            std::net::Ipv4Addr::LOCALHOST.into()
        } else {
            std::net::Ipv6Addr::LOCALHOST.into()
        });
    }
    if app.data.join("pairing-lan").exists() {
        if let Err(error) = api::restore_pairing_access(&app) {
            eprintln!("Pairing LAN: {}", error.1);
        }
    }
    app.remote.start(local_addr);
    #[cfg(target_os = "macos")]
    {
        app.refresh_keep_awake()?;
        let host = app.clone();
        tokio::spawn(async move {
            if let Err(err) = awake::watch(&host.awake).await {
                eprintln!("Power source notifications: {err}");
            }
        });
    }
    app.feishu
        .url
        .set(format!("http://{local_addr}"))
        .expect("first listener");
    extensions::sync_installed(&app);
    let accounts = {
        let conn = app.db.0.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id FROM feishu_accounts")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    for account in accounts {
        if connectors::feishu::Worker::directory(&app.data, &account)
            .join("feishu.disabled")
            .exists()
        {
            continue;
        }
        if connectors::feishu::Worker::configured(&app.data, &account) {
            if let Err(err) = app.feishu.start(&app.data, &app.token, &account) {
                eprintln!("Feishu connector: {err}");
            }
        }
    }
    for (id, dir) in connectors::slack::Worker::accounts(&app.data)? {
        if !dir.join("slack.disabled").exists() {
            if let Err(err) =
                app.slack
                    .start(&id, &app.data, app.feishu.url.get().unwrap(), &app.token)
            {
                eprintln!("Slack connector: {err}");
            }
        }
    }
    eprintln!(
        "Cala host listening on {} · data {}",
        listener.local_addr()?,
        app.data.display()
    );
    api::races::acceptance::recover(&app)?;
    commands::resume_running(&app)?;
    tokio::spawn(connectors::supervise(app.clone()));
    tokio::spawn(api::receipts::cleanup(app.clone()));
    tokio::spawn(sqlite::frames::run(app.clone()));
    tokio::spawn(worktree::run_cleanup(app.clone()));
    tokio::spawn(radar::run(app.clone()));
    tokio::spawn(pricing::run(app.clone()));
    tokio::spawn(api::mesh_memory::run(app.clone()));
    tokio::spawn(schedules::run(app.clone(), api::schedules::start));
    tokio::spawn(api::bot::warm(app.clone()));
    tokio::spawn(orchestration::run(app.clone()));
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
