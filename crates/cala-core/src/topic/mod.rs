pub(crate) mod repository;
pub(crate) mod sources;
pub type TopicId = String;
#[derive(serde::Serialize)]
pub struct Topic {
    pub id: TopicId,
    pub project_id: crate::project::ProjectId,
    pub title: String,
    pub prompt: Option<String>,
    pub worktree: bool,
    pub orchestrate: bool,
    pub status: String,
    pub archived_at: Option<i64>,
    pub entry_task_id: Option<String>,
}

#[derive(serde::Deserialize, Default)]
pub(crate) struct NewTopic {
    #[serde(skip)]
    pub base_oid: Option<String>,
    pub source: Option<sources::CapturedSource>,
    pub project_id: String,
    pub title: String,
    pub prompt: Option<String>,
    // Accepted for older clients; new Topics are always isolated.
    #[serde(rename = "worktree")]
    pub _worktree: Option<bool>,
    #[serde(default)]
    pub orchestrate: bool,
}
