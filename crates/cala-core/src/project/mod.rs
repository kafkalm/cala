pub(crate) mod repository;
pub type ProjectId = String;
#[derive(serde::Serialize)]
pub struct Project {
    pub id: ProjectId,
    pub name: String,
    pub icon: Option<String>,
    pub default_provider_id: Option<String>,
    pub default_agent: String,
    pub default_model: Option<String>,
    pub default_worktree: bool,
    pub workdir: std::path::PathBuf,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct Orchestrator {
    pub agent: String,
    pub model: Option<String>,
}
