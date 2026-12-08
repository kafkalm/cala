use super::*;
pub(super) const PROVIDER: Source = Source {
    id: "chatgpt",
    pool: "chatgpt-pool",
    name: "ChatGPT",
    native: AgentKind::Codex,
    env: crate::agents::accounts::profile_env,
    profile_key: "CODEX_HOME",
    default_account: "default",
    legacy_default_connection: Some("native-codex"),
    account_prefix: "account-",
    quota_error: |e| {
        e["data"]["codexErrorInfo"] == "usageLimitExceeded"
            || e["data"]["code"] == "usage_limit_reached"
    },
    quota_frame: |f| {
        let p = &f["params"];
        let limits = &p["rateLimits"];
        let reset = if f["method"] == "account/rateLimits/updated"
            && limits["limitId"].as_str().is_none_or(|id| id == "codex")
        {
            crate::agents::accounts::resets_at(limits)
        } else {
            None
        };
        (
            p["turn"]["error"]["codexErrorInfo"] == "usageLimitExceeded",
            reset,
        )
    },
    catalog_checks_login: true,
    command: |app, id, login| {
        let mut cmd = tokio::process::Command::new(crate::agents::install::binary(
            AgentKind::Codex,
            &app.codex,
        ));
        if id != "default" {
            cmd.args(["-c", "cli_auth_credentials_store=\"file\""]);
        }
        cmd.arg("login");
        if !login {
            cmd.arg("status");
        }
        cmd
    },
    signed_in: |o| {
        Ok(o.status.success()
            && String::from_utf8_lossy(&o.stderr)
                .to_lowercase()
                .contains("chatgpt"))
    },
    remote: Some(Remote {
        authorized: |app, account| {
            app.data
                .join("chatgpt")
                .join(format!("{account}.json"))
                .is_file()
        },
        authorize: |app, account| {
            let mut cmd = tokio::process::Command::new("node");
            cmd.args([
                "--input-type=module",
                "-e",
                include_str!("../../../../scripts/chatgpt-login.mjs"),
            ])
            .env("CALA_CHATGPT_ACCOUNT", account)
            .env("CALA_DATA_DIR", &app.data);
            cmd
        },
        account_models: |app, account, kind| {
            Box::pin(Gateway::subscription_models(app, account, kind))
        },
        account_start: |app, account, kind, model| {
            Box::pin(Gateway::start(app, account, kind, model))
        },
        agents: &[
            AgentKind::Claude,
            AgentKind::Pi,
            AgentKind::Dsh,
            AgentKind::OpenCode,
        ],
        models: |app, kind| Box::pin(Gateway::pool_models(app, kind)),
        start: |app, task, kind, model| Box::pin(Gateway::pool(app, task, kind, model)),
    }),
};
