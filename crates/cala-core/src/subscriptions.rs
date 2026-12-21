//! Each subscription belongs to its official CLI.
use crate::{agents::AgentKind, App};
use anyhow::Result;
use serde_json::Value;

pub(crate) mod chatgpt;
mod claude;
pub(crate) mod profiles;
pub(crate) static SOURCES: &[Source] = &[
    chatgpt::PROVIDER,
    claude::PROVIDER,
    profiles::AGY,
    profiles::PI,
    profiles::OPENCODE,
    profiles::DSH,
];

pub(crate) enum Login {
    Child {
        command: fn(&App, &str, bool) -> tokio::process::Command,
        status: fn(&std::process::Output) -> Result<Value>,
    },
    Terminal,
}

pub(crate) struct Source {
    pub id: &'static str,
    pub pool: &'static str,
    pub name: &'static str,
    pub native: AgentKind,
    pub env: fn(&App, &str) -> Vec<(String, String)>,
    pub login: Login,
    pub quota: for<'a> fn(
        &'a App,
        &'a Source,
        &'a str,
    ) -> futures_util::future::BoxFuture<'a, Result<Value>>,
    pub quota_frame: fn(&Value) -> (bool, Option<i64>),
    pub quota_error: fn(&Value) -> bool,
    pub pool_env: fn(&mut Vec<(String, String)>),
    pub catalog_checks_login: bool,
    pub legacy_task_accounts: bool,
    pub profile_ready: fn(&App, &str) -> bool,
    pub credential_file: &'static str,
    pub profile_key: &'static str,
    pub default_account: &'static str,
    pub legacy_default_connection: Option<&'static str>,
    pub account_prefix: &'static str,
}
impl Source {
    pub fn terminal(&self) -> bool {
        matches!(self.login, Login::Terminal)
    }
    pub fn account_connection(&self, account: &str) -> String {
        if account == self.default_account {
            if let Some(alias) = self.legacy_default_connection {
                return alias.into();
            }
        }
        format!("{}{account}", self.account_prefix)
    }
}
// Older tasks store an account column instead of a provider ID.
pub(crate) fn legacy_source(agent: &str) -> Option<&'static Source> {
    SOURCES
        .iter()
        .find(|s| s.legacy_task_accounts && s.native.name() == agent)
}
pub(crate) fn session_env(
    app: &App,
    kind: AgentKind,
    connection: Option<&str>,
    account: &str,
) -> Vec<(String, String)> {
    let Some(id) = connection else {
        return Vec::new();
    };
    if let Some(source) = pool(id) {
        let mut env = (source.env)(app, account);
        (source.pool_env)(&mut env);
        return env;
    }
    pinned(id)
        .filter(|(s, _)| s.native == kind && (!id.starts_with("native-") || s.legacy_task_accounts))
        .map(|(s, _)| (s.env)(app, account))
        .unwrap_or_default()
}
pub(crate) fn pool(id: &str) -> Option<&'static Source> {
    SOURCES.iter().find(|s| s.pool == id)
}
pub(crate) fn source(id: &str) -> Option<&'static Source> {
    SOURCES.iter().find(|s| s.id == id)
}

pub(crate) fn pinned(id: &str) -> Option<(&'static Source, &str)> {
    pinned_in(SOURCES, id)
}

fn pinned_in<'s, 'a>(sources: &'s [Source], id: &'a str) -> Option<(&'s Source, &'a str)> {
    sources.iter().find_map(|s| {
        if s.legacy_default_connection == Some(id) {
            Some((s, s.default_account))
        } else {
            id.strip_prefix(s.account_prefix)
                .map(|account| (s, account))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_accounts_round_trip_for_sources_with_the_same_native_agent() {
        let sources = [
            Source {
                id: "second",
                pool: "second-pool",
                account_prefix: "second-account-",
                default_account: "second-default",
                legacy_default_connection: None,
                ..chatgpt::PROVIDER
            },
            chatgpt::PROVIDER,
        ];
        for source in &sources {
            for account in [source.default_account, "named"] {
                let connection = source.account_connection(account);
                let (resolved, actual) = pinned_in(&sources, &connection).unwrap();
                assert_eq!((resolved.id, actual), (source.id, account));
            }
        }
        assert_eq!(pinned_in(&sources, "native-codex").unwrap().0.id, "chatgpt");
    }
}
