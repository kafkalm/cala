use anyhow::Result;
use serde::Deserialize;
#[derive(Default, Deserialize)]
pub(crate) struct AgentChoice {
    pub(crate) provider: Option<String>,
    pub(crate) model: Option<String>,
    #[serde(alias = "access")]
    pub(crate) autonomy: Option<String>,
    pub(crate) reviewer: Option<String>,
    pub(crate) account: Option<String>,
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
        let reviewer = self.reviewer.as_deref().unwrap_or("user");
        validate(provider, autonomy, reviewer, self.account.as_deref())?;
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
            reviewer,
            account: self.account.as_deref(),
        })
    }
}

pub(crate) fn validate(
    provider: crate::providers::Provider,
    access: &str,
    reviewer: &str,
    account: Option<&str>,
) -> Result<()> {
    let codex = provider == crate::providers::Provider::Codex;
    anyhow::ensure!(
        if codex {
            matches!(access, "read-only" | "workspace-write" | "full-access")
        } else {
            access == "supervised"
        },
        "Unsupported access for this provider"
    );
    anyhow::ensure!(
        reviewer == "user" || (codex && reviewer == "auto_review"),
        "Unsupported reviewer for this provider"
    );
    anyhow::ensure!(
        account.is_none() || codex,
        "Account selection requires Codex"
    );
    Ok(())
}
