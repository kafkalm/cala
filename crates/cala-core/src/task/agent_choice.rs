use anyhow::Result;
use serde::Deserialize;
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AgentChoice {
    pub(crate) provider_id: Option<String>,
    pub(crate) agent: Option<String>,
    #[serde(default, deserialize_with = "optional_selection")]
    pub(crate) model: Option<Option<String>>,
    pub(crate) permission_mode: Option<String>,
    pub(crate) reasoning_effort: Option<String>,
    pub(crate) service_tier: Option<String>,
    #[serde(default, deserialize_with = "optional_selection")]
    pub(crate) context_window: Option<Option<u64>>,
}
pub(crate) fn optional_selection<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SessionChoice {
    #[serde(flatten)]
    pub(crate) worker: AgentChoice,
    pub(crate) commander: Option<AgentChoice>,
    // Older clients only override the project commander's permissions.
    pub(crate) commander_permission_mode: Option<String>,
}

impl SessionChoice {
    pub(crate) fn check_session(&self, session: bool) -> Result<()> {
        anyhow::ensure!(
            !session
                || (self.worker.permission_mode.is_none()
                    && self.commander_permission_mode.is_none()
                    && self
                        .commander
                        .as_ref()
                        .is_none_or(|c| c.permission_mode.is_none())),
            "Choose permissions in Cala"
        );
        Ok(())
    }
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
        let access = self
            .permission_mode
            .as_deref()
            .unwrap_or_else(|| provider.default_mode());
        provider.validate_mode(access)?;
        if let Some(Some(model)) = &self.model {
            anyhow::ensure!(
                !model.trim().is_empty() && model.len() <= 100_000,
                "Invalid model ID"
            );
        }

        Ok(crate::task::repository::NewTask {
            inherit_model: self.model.is_none() && self.provider_id.is_none(),
            provider_id: self.provider_id.as_deref(),
            topic,
            title,
            prompt,
            worktree,
            agent: provider.name(),
            model: self
                .model
                .as_ref()
                .map(Option::as_deref)
                .unwrap_or_else(|| {
                    if default.0 == provider.name() && self.provider_id.is_none() {
                        default.1.as_deref()
                    } else {
                        None
                    }
                }),
            permission_mode: access,
            reasoning_effort: self.reasoning_effort.as_deref(),
            service_tier: self.service_tier.as_deref(),
            context_window: self.context_window.flatten(),
        })
    }
}
