use super::*;
const ARGS: &[&str] = &["app-server", "--listen", "stdio://"];
pub(super) const ADAPTER: Adapter = Adapter {
    account_setup: None,
    id: "codex",
    command: "codex",
    protocol: Protocol::Codex,
    modes: &["ask_for_approval", "approve_for_me", "full_access"],
    api_sources: &["openai", "openrouter"],
    compact: true,
    handoff_on_model_change: false,
    meter: Some(Meter::Cumulative),
    catalog: Catalog::Rpc(ARGS),
    native_quota: None,
    guide: "https://developers.openai.com/codex/cli/",
    install: "npm install -g @openai/codex",
    update: |_| Some("codex update"),
    cask: |_| Some("brew upgrade --cask codex"),
    distribution: Distribution::Cli(|client, _| Box::pin(versions::npm(client, "@openai/codex"))),
    launch: |ctx| {
        let env = ctx.env;
        let mut args = ARGS.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        if env.iter().any(|(key, _)| key == "CODEX_HOME") {
            args.extend(["-c".into(), "cli_auth_credentials_store=\"file\"".into()]);
        }
        if env.iter().any(|(key, _)| key == "CALA_NATIVE_SUBSCRIPTION") {
            args.extend(["-c".into(), "model_provider=\"openai\"".into()]);
        }
        Ok(args)
    },
};
