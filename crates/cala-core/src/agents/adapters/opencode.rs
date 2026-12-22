use super::*;
pub(super) const ADAPTER: Adapter = Adapter {
    account_setup: Some(AccountSetup {
        args: &["auth", "login"],
        component: None,
        interactive_command: None,
    }),
    id: "opencode",
    command: "opencode",
    protocol: Protocol::Acp,
    modes: &["ask_for_approval", "full_access"],
    api_sources: &[],
    compact: true,
    handoff_on_model_change: true,
    meter: Some(Meter::FinalStep),
    catalog: Catalog::Command(|bin, dir, env| {
        Box::pin(async move {
            let output = tokio::process::Command::new(bin)
                .arg("models").envs(env.iter().cloned())
                .current_dir(dir)
                .kill_on_drop(true)
                .output()
                .await?;
            anyhow::ensure!(output.status.success(), "OpenCode model discovery failed");
            let models = std::str::from_utf8(&output.stdout)?
                .lines()
                .map(str::trim)
                .filter(|id| id.contains('/') && !id.contains(char::is_whitespace))
                .map(|id| json!({"id":id,"name":id}))
                .collect::<Vec<_>>();
            Ok(models)
        })
    }),
    native_quota: Some((8, |env| Box::pin(quota::opencode_quota(env)))),
    guide: "https://opencode.ai/docs/",
    install: "npm install -g @opencode/cli",
    update: |_| Some("opencode upgrade"),
    cask: |_| None,
    distribution: Distribution::Cli(|client, current| {
        Box::pin(async move {
            versions::npm(
                client,
                if current.major == 1 {
                    "opencode-ai"
                } else {
                    "@opencode/cli"
                },
            )
            .await
        })
    }),
    launch: |ctx| {
        let env = ctx.env;
        let permission_mode = ctx.mode; // Native permission rules, not host-side auto-approval. No changes to user config files.
        let mut config =
            if let Some(i) = env.iter().position(|(k, _)| k == "OPENCODE_CONFIG_CONTENT") {
                serde_json::from_str(&env.remove(i).1)?
            } else {
                json!({})
            };
        config["permission"] = if env
            .iter()
            .any(|(name, value)| name == "CALA_ROLE" && value == "bot")
        {
            json!({"*":"deny","bash":{"*":"deny","cala":"allow","cala *":"allow"}})
        } else if permission_mode == "full_access" {
            json!("allow")
        } else {
            json!("ask")
        };
        if ctx.bridge.is_some_and(|b| b.name() == "cala_ui") {
            config["permission"]["cala_ui_*"] = json!("allow");
        }
        env.push(("OPENCODE_CONFIG_CONTENT".into(), config.to_string()));
        Ok(vec!["acp".into()])
    },
};
