use anyhow::Result;
use serde::Deserialize;
#[derive(Default, Deserialize)]
pub(crate) struct AgentChoice {
    pub(crate) provider_id: Option<String>,
    pub(crate) agent: Option<String>,
    pub(crate) model: Option<String>,
    pub(crate) access: Option<String>,
    pub(crate) reviewer: Option<String>,
}
pub(crate) fn optional_selection<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(d).map(Some)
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
            crate::agents::AgentKind::parse(self.agent.as_deref().unwrap_or(&default.0))?;
        let access = self.access.as_deref().unwrap_or(provider.default_mode());
        if let Some(model) = &self.model {
            anyhow::ensure!(
                !model.trim().is_empty() && model.len() <= 100_000,
                "Invalid model ID"
            );
        }
        let reviewer = self.reviewer.as_deref().unwrap_or("user");
        validate(provider, access, reviewer, None)?;
        Ok(crate::task::repository::NewTask {
            provider_id: self.provider_id.as_deref().map(Some),
            topic,
            title,
            prompt,
            worktree,
            agent: provider.name(),
            model: self.model.as_deref().or_else(|| {
                if default.0 == provider.name() && self.provider_id.is_none() {
                    default.1.as_deref()
                } else {
                    None
                }
            }),
            access,
            reviewer,
            account: None,
        })
    }
}

pub(crate) fn validate(
    agent: crate::agents::AgentKind,
    access: &str,
    reviewer: &str,
    account: Option<&str>,
) -> Result<()> {
    let codex = agent == crate::agents::AgentKind::Codex;
    anyhow::ensure!(
        if codex {
            matches!(access, "read-only" | "workspace-write" | "full-access")
        } else {
            access == "supervised"
        },
        "Unsupported access for this agent"
    );
    anyhow::ensure!(
        reviewer == "user" || (codex && reviewer == "auto_review"),
        "Unsupported reviewer for this agent"
    );
    anyhow::ensure!(
        account.is_none() || codex,
        "Account selection requires Codex"
    );
    Ok(())
}
