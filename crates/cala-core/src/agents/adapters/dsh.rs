use super::*;
const ARGS: &[&str] = &["--profile", "acp"];
pub(super) const ADAPTER: Adapter = Adapter {
    account_setup: Some(AccountSetup {
        args: &["web"],
        component: None,
        interactive_command: None,
    }),
    id: "dsh",
    command: "dsh",
    protocol: Protocol::Acp,
    modes: &["ask_for_approval"],
    api_sources: &["openai", "anthropic", "openrouter", "deepseek"],
    compact: false,
    handoff_on_model_change: false,
    meter: None,
    catalog: Catalog::Rpc(ARGS),
    native_quota: None,
    guide: "https://github.com/deepseek-ai/deepseek-harness",
    install: "npm install -g @deepseek-ai/dsh@latest",
    update: |path| install::npm_prefix(path, "@deepseek-ai/dsh").map(|_| ADAPTER.install),
    cask: |_| None,
    distribution: Distribution::Cli(|client, _| {
        Box::pin(versions::npm(client, "@deepseek-ai/dsh"))
    }),
    launch: |_| Ok(ARGS.iter().map(|s| s.to_string()).collect::<Vec<_>>()),
};
