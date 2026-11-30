use anyhow::Result;
use serde::Deserialize;
#[derive(Default, Deserialize)]
pub(crate) struct AgentChoice {
    pub(crate) provider: Option<String>,
    pub(crate) model: Option<String>,
    pub(crate) autonomy: Option<String>,
}
impl AgentChoice {
    pub(crate) fn spec<'a>(
        &'a self,
        default: &'a (String, Option<String>),
        topic: &'a str,
        title: &'a str,
        prompt: &'a str,
        worktree: Option<&'a std::path::Path>,
    ) -> Result<crate::task::repository::NewTask<'a>> {
        let provider =
            crate::providers::Provider::parse(self.provider.as_deref().unwrap_or(&default.0))?;
        let autonomy = self.autonomy.as_deref().unwrap_or(provider.default_mode());
        if let Some(model) = &self.model {
            anyhow::ensure!(
                !model.trim().is_empty() && model.len() <= 100_000,
                "Invalid model ID"
            );
        }
        let valid = if provider == crate::providers::Provider::Codex {
            matches!(autonomy, "read-only" | "workspace-write")
        } else {
            autonomy == "supervised"
        };
        anyhow::ensure!(valid, "Unsupported autonomy mode for this provider");
        Ok(crate::task::repository::NewTask {
            topic,
            title,
            prompt,
            worktree,
            provider: provider.name(),
            model: self.model.as_deref().or_else(|| {
                if default.0 == provider.name() {
                    default.1.as_deref()
                } else {
                    None
                }
            }),
            autonomy,
        })
    }
}
