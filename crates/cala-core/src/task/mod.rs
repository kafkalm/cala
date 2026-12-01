pub(crate) mod agent_choice;
pub(crate) mod config;
pub(crate) mod handoff;
mod recovery;
pub(crate) mod repository;
mod request;
mod session;
use anyhow::{bail, Result};
fn validate_start(status: &str, resume: bool, has_session: bool) -> Result<()> {
    if matches!(status, "running" | "waiting_for_approval" | "needs_input") {
        bail!("Task is already running");
    }
    if resume && !has_session {
        bail!("No provider session to resume");
    }
    if !resume && (has_session || !matches!(status, "queued" | "failed" | "interrupted")) {
        bail!("Use reply to continue an existing session");
    }
    Ok(())
}

#[derive(serde::Serialize)]
pub(crate) struct Task {
    pub id: String,
    pub topic_id: crate::topic::TopicId,
    pub title: String,
    pub prompt: String,
    pub status: String,
    #[serde(skip_serializing)]
    pub access: String,
    pub permission_mode: String,
    pub orchestration_id: Option<String>,
    pub orchestrate: bool,
    pub worktree: Option<std::path::PathBuf>,
    pub session: session::Session,
}
