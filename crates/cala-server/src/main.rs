mod api;
mod commands;
mod config;
mod project;
mod providers;
mod queries;
mod runtime;
mod sqlite;
mod task;
mod topic;
use crate::sqlite::Db;
use anyhow::{Context, Result};
use std::{
    fs::{self, OpenOptions},
    path::PathBuf,
    sync::Arc,
};
use tokio::sync::watch;
pub struct App {
    db: Db,
    data: PathBuf,
    codex: String,
    token: String,
    timeout: u64,
    shutdown: watch::Sender<bool>,
    sessions: crate::runtime::Sessions,
}
#[tokio::main]
async fn main() -> Result<()> {
    let (app, lock) = config::load()?;
    let router = api::router(app.clone());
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
