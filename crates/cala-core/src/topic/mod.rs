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
    pub entry_task_id: Option<String>,
}
