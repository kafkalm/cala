//! Subscription modules own pairing rules. Discovery and launch consume the same route.
use crate::{agents::AgentKind, model_gateway::Gateway, App};
use anyhow::Result;
use futures_util::future::BoxFuture;
use serde_json::Value;
use std::sync::Arc;

pub(crate) struct Remote {
    pub authorized: fn(&App, &str) -> bool,
    pub authorize: fn(&App, &str) -> tokio::process::Command,
    pub account_models: for<'a> fn(&'a App, &'a str, AgentKind) -> BoxFuture<'a, Result<Value>>,
    pub account_start:
        for<'a> fn(Arc<App>, &'a str, AgentKind, Option<&'a str>) -> BoxFuture<'a, Result<Gateway>>,
    pub agents: &'static [AgentKind],
    pub models: for<'a> fn(&'a App, AgentKind) -> BoxFuture<'a, Result<Value>>,
    pub start:
        for<'a> fn(Arc<App>, &'a str, AgentKind, Option<&'a str>) -> BoxFuture<'a, Result<Gateway>>,
}
pub(crate) struct Source {
    pub id: &'static str,
    pub pool: &'static str,
    pub name: &'static str,
    pub native: AgentKind,
    pub remote: Option<Remote>,
    pub env: fn(&App, &str) -> Vec<(String, String)>,
    pub command: fn(&App, &str, bool) -> tokio::process::Command,
    pub signed_in: fn(&std::process::Output) -> Result<bool>,
    pub quota_frame: fn(&Value) -> (bool, Option<i64>),
    pub quota_error: fn(&Value) -> bool,
    pub catalog_checks_login: bool,
    pub profile_key: &'static str,
    pub default_account: &'static str,
    pub legacy_default_connection: Option<&'static str>,
    pub account_prefix: &'static str,
}
pub(crate) enum Route<'a> {
    Native,
    Gateway(&'a Remote),
}
impl Source {
    pub fn account_connection(&self, account: &str) -> String {
        if account == self.default_account {
            if let Some(alias) = self.legacy_default_connection {
                return alias.into();
            }
        }
        format!("{}{account}", self.account_prefix)
    }
    pub fn route(&self, agent: AgentKind) -> Option<Route<'_>> {
        if agent == self.native {
            return Some(Route::Native);
        }
        self.remote
            .as_ref()
            .filter(|adapter| adapter.agents.contains(&agent))
            .map(Route::Gateway)
    }
}
include!(concat!(env!("OUT_DIR"), "/subscription_sources.rs"));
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
                ..preset_chatgpt::PROVIDER
            },
            preset_chatgpt::PROVIDER,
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
