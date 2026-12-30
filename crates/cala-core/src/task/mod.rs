pub(crate) mod agent_choice;
pub(crate) mod compact;
pub(crate) mod config;
pub(crate) mod fork;
pub(crate) mod handoff;
mod recovery;
pub(crate) mod references;
pub(crate) mod repository;
mod request;
mod session;
pub(crate) mod side;
mod trash;
use anyhow::{bail, Result};

pub(crate) fn session_title(topic: &str, task: &str) -> String {
    if topic == task {
        topic.to_owned()
    } else {
        format!("{topic} · {task}")
    }
}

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
    pub permission_mode: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_task_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fork_from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fork_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed_event: Option<i64>,
    pub orchestration_id: Option<String>,
    pub orchestrate: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worker_config: Option<config::Config>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub race_state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attention: Option<serde_json::Value>,
    pub worktree: Option<std::path::PathBuf>,
    pub session: session::Session,
}
