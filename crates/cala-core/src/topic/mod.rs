pub(crate) mod repository;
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
    pub project_id: String,
    pub title: String,
    pub prompt: Option<String>,
    pub worktree: Option<bool>,
    #[serde(default)]
    pub orchestrate: bool,
}
