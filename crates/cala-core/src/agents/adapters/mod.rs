//! The registration boundary. A CLI owns its launch, model discovery and host
//! integration. Wire behavior is shared by all clients of the same protocol.
use super::{install, quota, stdio::Protocol, versions};
use anyhow::{Context, Result};
use futures_util::future::BoxFuture;
use reqwest::Client;
use semver::Version;
use serde_json::{json, Value};
use std::path::Path;

mod permissions;

// Keep discovery, parsing and dispatch exhaustive with one entry per CLI.
macro_rules! register_agents {
    ($($kind:ident => $module:ident,)+ ; $($extra:ident => $id:ident($cmd:literal, $args:expr, $login:expr, $guide:literal, $dist:ident $pkg:literal),)+) => {
        $(mod $module;)+
        $(mod $id {
            use super::*;
            const ARGS: &[&str] = $args;
            pub(super) const ADAPTER: Adapter = Adapter {
                id: stringify!($id), command: $cmd, guide: $guide,
                account_setup: Some(AccountSetup { args: $login, component: None, interactive_command: None }),
                protocol: Protocol::Acp, modes: permissions::modes(AgentKind::$extra), api_sources: &[],
                compact: false, handoff_on_model_change: false, meter: None, native_quota: None,
                catalog: Catalog::Rpc(ARGS),
                launch: |ctx| Ok(permissions::launch(AgentKind::$extra, ARGS, ctx)),
                cask: |_| None,
                install: register_agents!(@install $dist $pkg),
                update: register_agents!(@update $dist $pkg),
                distribution: register_agents!(@distribution $dist $pkg),
            };
        })+
        #[derive(Clone, Copy, PartialEq, Debug)]
        pub enum AgentKind { $($kind,)+ $($extra,)+ Custom(&'static str) }
        impl AgentKind {
            pub const ALL: [Self; [$(stringify!($kind),)+ $(stringify!($extra),)+].len()] = [$(Self::$kind,)+ $(Self::$extra,)+];
            pub(super) fn uses_mcp_instructions(self) -> bool {
                matches!(self, Self::Custom(_) | $(Self::$extra)|+)
            }
            pub(crate) fn adapter(self)->&'static Adapter {
                match self { Self::Custom(_)=>&CUSTOM, $(Self::$kind=>&$module::ADAPTER,)+ $(Self::$extra=>&$id::ADAPTER,)+ }
            }
        }
    };
    (@install command $cmd:literal) => { $cmd };
    (@update command $cmd:literal) => { |_| None };
    (@distribution command $cmd:literal) => { Distribution::External };
    (@install npm $pkg:literal) => { concat!("npm install -g ", $pkg, "@latest") };
    (@install script $url:literal) => { concat!("curl -fsSL ", $url, " | bash") };
    (@update npm $pkg:literal) => { |path| install::npm_prefix(path, $pkg).map(|_| ADAPTER.install) };
    (@update script $url:literal) => { |_| None };
    (@distribution npm $pkg:literal) => { Distribution::Deferred(|client, _| Box::pin(versions::npm(client, $pkg))) };
    (@distribution script $url:literal) => { Distribution::External };
}
register_agents! {
    Codex => codex,
    Claude => claude,
    OpenCode => opencode,
    Agy => agy,
    Pi => pi,
    Dsh => dsh,
    ;
    Copilot => copilot("copilot", &["--acp"], &[], "https://www.npmjs.com/package/@github/copilot", npm "@github/copilot"),
    Kimi => kimi("kimi", &["acp"], &[], "https://www.npmjs.com/package/@moonshot-ai/kimi-code", npm "@moonshot-ai/kimi-code"),
    Qwen => qwen("qwen", &["--acp"], &[], "https://www.npmjs.com/package/@qwen-code/qwen-code", npm "@qwen-code/qwen-code"),
    Cline => cline("cline", &["--acp"], &[], "https://www.npmjs.com/package/cline", npm "cline"),
    Kilo => kilo("kilo", &["acp"], &[], "https://www.npmjs.com/package/@kilocode/cli", npm "@kilocode/cli"),
    Kiro => kiro("kiro-cli", &["acp"], &["login"], "https://kiro.dev/cli/", script "https://cli.kiro.dev/install"),
    TraeCli => traecli("traecli", &["acp", "serve"], &["login"], "https://docs.trae.cn/cli_get-started-with-trae-cli", script "https://trae.cn/trae-cli/install.sh"),
    WorkBuddy => codebuddy("codebuddy", &["--acp"], &[], "https://www.codebuddy.cn/docs/cli/overview", npm "@tencent-ai/codebuddy-code"),
    Qoder => qoder("qodercli", &["--acp"], &[], "https://www.npmjs.com/package/@qoder-ai/qodercli", npm "@qoder-ai/qodercli"),
    Grok => grok("grok", &["agent", "stdio"], &[], "https://www.npmjs.com/package/@xai-official/grok", npm "@xai-official/grok"),
    Muse => muse("muse", &["acp"], &["login"], "https://dev.meta.ai/products/muse-code", script "https://dev.meta.ai/install.sh"),
    Mimo => mimo("mimo", &["acp"], &[], "https://mimo.xiaomi.com/mimocode/cli-options", command "curl -fsSL https://mimo.xiaomi.com/install | bash -s -- --no-modify-path"),
    MiniMax => minimax("mcode", &["acp"], &["login"], "https://code.minimax.io", npm "@minimax-ai/code"),
    ZCode => zcode("zcode-acp", &[], &["--login"], "https://github.com/Liang-HZ/zcode-acp", command "pipx install zcode-acp"),
    Hermes => hermes("hermes", &["acp"], &["setup"], "https://hermes-agent.nousresearch.com/", command r#"curl -fsSL https://hermes-agent.nousresearch.com/install.sh | bash -s -- --non-interactive --no-gateway-service --skip-browser --skip-computer-use && (set -e
cd "${HERMES_INSTALL_DIR:-${HERMES_HOME:-$HOME/.hermes}/hermes-agent}"
if ! .hermes/bin/hermes acp --check; then
  python3 -c "import pm; pm.sync_venv(['acp'], explicit=True)"
  .hermes/bin/hermes acp --check
fi)"#),
}

const CUSTOM: Adapter = Adapter {
    id: "acp",
    command: "",
    guide: "",
    install: "",
    account_setup: None,
    protocol: Protocol::Acp,
    modes: &["ask_for_approval"],
    api_sources: &[],
    compact: false,
    handoff_on_model_change: false,
    meter: None,
    native_quota: None,
    catalog: Catalog::Rpc(&[]),
    launch: |_| Ok(vec![]),
    cask: |_| None,
    update: |_| None,
    distribution: Distribution::External,
};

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
    External,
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
