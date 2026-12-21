use super::*;
pub(super) const ADAPTER: Adapter = Adapter {
    account_setup: Some(AccountSetup {
        args: &["acp", "--login"],
        component: None,
        interactive_command: None,
    }),
    id: "agy",
    command: "agy",
    protocol: Protocol::Acp,
    modes: &["ask_for_approval", "approve_for_me", "full_access"],
    api_sources: &[],
    compact: true,
    handoff_on_model_change: true,
    meter: Some(Meter::Turn),
    catalog: Catalog::Rpc(&["acp"]),
    native_quota: Some((30, |env| Box::pin(quota::agy_quota(env)))),
    guide: "https://antigravity.google/docs/cli-getting-started",
    install: "curl -fsSL https://antigravity.google/cli/install.sh | bash",
    update: |_| Some("agy update"),
    cask: |_| None,
    distribution: Distribution::Deferred(|client, _| {
        Box::pin(async move {
            let os = if cfg!(target_os = "macos") {
                "darwin"
            } else {
                std::env::consts::OS
            };
            let arch = match std::env::consts::ARCH {
                "aarch64" => "arm64",
                "x86_64" => "amd64",
                _ => anyhow::bail!("Unsupported architecture"),
            };
            let libc = if cfg!(target_env = "musl") {
                "_musl"
            } else {
                ""
            };
            let url=format!("https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/{os}_{arch}{libc}.json");
            let data = versions::metadata(client, &url).await?;
            versions::version(data["version"].as_str().context("Missing agy version")?)
        })
    }),
    launch: |ctx| {
        let mut args = vec!["acp".into()];
        if ctx.mode == "full_access" {
            args.push("--dangerously-skip-permissions".into());
        }
        Ok(args)
    },
};
