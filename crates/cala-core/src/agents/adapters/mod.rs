//! The registration boundary. A CLI owns its launch, model discovery and host
//! integration. Wire behavior is shared by all clients of the same protocol.
use super::{install, quota, stdio::Protocol, versions};
use anyhow::{Context, Result};
use futures_util::future::BoxFuture;
use reqwest::Client;
use semver::Version;
use serde_json::{json, Value};
use std::path::Path;

// Keep discovery, parsing and dispatch exhaustive with one entry per CLI.
macro_rules! register_agents {
    ($($kind:ident => $module:ident),+ $(,)?) => {
        $(mod $module;)+
        #[derive(Clone, Copy, PartialEq, Debug)]
        pub enum AgentKind { $($kind),+ }
        impl AgentKind {
            pub const ALL: [Self; [$(stringify!($kind)),+].len()] = [$(Self::$kind),+];
            pub(crate) fn adapter(self)->&'static Adapter {
                match self { $(Self::$kind=>&$module::ADAPTER),+ }
            }
        }
    };
}
register_agents! {
    Codex => codex,
    Claude => claude,
    OpenCode => opencode,
    Agy => agy,
    Pi => pi,
    Dsh => dsh,
}

pub(crate) struct Launch<'a> {
    pub mode: &'a str,
    pub project: Option<&'a super::TaskProject>,
    pub thread: &'a str,
    pub resume: bool,
    pub model: Option<&'a str>,
    pub effort: Option<&'a str>,
    pub service_tier: Option<&'a str>,
    pub env: &'a mut Vec<(String, String)>,
    pub bridge: Option<&'a crate::agent_mcp::Bridge>,
}
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Meter {
    Cumulative,
    Turn,
    FinalStep,
}
pub(crate) type Latest = for<'a> fn(&'a Client, &'a Version) -> BoxFuture<'a, Result<Version>>;
type CatalogCommand =
    for<'a> fn(&'a str, &'a Path, &'a [(String, String)]) -> BoxFuture<'a, Result<Vec<Value>>>;
pub(crate) enum Catalog {
    Rpc(&'static [&'static str]),
    Command(CatalogCommand),
}
pub(crate) enum Distribution {
    Cli(Latest),
    Deferred(Latest),
    Components {
        detect: fn(Option<&Path>) -> BoxFuture<'_, Value>,
        check: for<'a> fn(&'a Client, &'a Value) -> BoxFuture<'a, Result<Value>>,
    },
}
pub(crate) struct AccountSetup {
    pub args: &'static [&'static str],
    pub component: Option<&'static str>,
    pub interactive_command: Option<&'static str>,
}
type QuotaReader = fn(&[(String, String)]) -> BoxFuture<'_, Result<Value>>;

pub(crate) struct Adapter {
    pub account_setup: Option<AccountSetup>,
    pub id: &'static str,
    pub command: &'static str,
    pub protocol: Protocol,
    pub modes: &'static [&'static str],
    pub api_sources: &'static [&'static str],
    pub compact: bool,
    pub handoff_on_model_change: bool,
    pub meter: Option<Meter>,
    pub launch: fn(Launch<'_>) -> Result<Vec<String>>,
    pub catalog: Catalog,
    pub native_quota: Option<(u64, QuotaReader)>,
    pub guide: &'static str,
    pub install: &'static str,
    pub update: fn(&Path) -> Option<&'static str>,
    pub cask: fn(&Path) -> Option<&'static str>,
    pub distribution: Distribution,
}
impl AgentKind {
    pub(crate) fn binary(self) -> String {
        install::binary(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registry_matches_advertised_capabilities() {
        for kind in AgentKind::ALL {
            let a = kind.adapter();
            assert_eq!(AgentKind::parse(a.id).unwrap(), kind);
            assert!(kind.validate_mode(kind.default_mode()).is_ok());
            assert_eq!(
                kind.capabilities()["provider_kinds"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|v| v == "api"),
                !a.api_sources.is_empty()
            );
            for source in a.api_sources {
                assert!(crate::model_providers::endpoint(source).is_some());
                assert!(crate::model_providers::supports(source, a.id));
            }
            assert!(!a.command.is_empty() && !a.install.is_empty());
        }
    }
}
