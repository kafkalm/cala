use super::*;
pub(super) const PROVIDER: Source = Source {
    id: "chatgpt",
    pool: "chatgpt-pool",
    name: "ChatGPT",
    native: AgentKind::Codex,
    env: profile_env,
    legacy_task_accounts: true,
    profile_ready: |app, id| {
        home(app, id).is_none_or(|home| std::path::Path::new(&home).join("auth.json").is_file())
    },
    pool_env: |env| env.push(("CALA_NATIVE_SUBSCRIPTION".into(), "1".into())),
    credential_file: "auth.json",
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
    quota: |app, _, id| Box::pin(crate::agents::quota::codex_quota(app, id)),
    login: Login::Child {
        command: |_, id, login| {
            let mut cmd = tokio::process::Command::new(AgentKind::Codex.binary());
            if id != "default" {
                cmd.args(["-c", "cli_auth_credentials_store=\"file\""]);
            }
            cmd.arg("login");
            if !login {
                cmd.arg("status");
            }
            cmd
        },
        status: |o| {
            let message = String::from_utf8_lossy(&o.stderr).to_lowercase();
            anyhow::ensure!(
                o.status.success() || message.contains("not logged in"),
                "Codex login status unavailable"
            );
            Ok(serde_json::json!({"ready":o.status.success() && message.contains("chatgpt")}))
        },
    },
};

pub(crate) fn home(app: &App, id: &str) -> Option<String> {
    (id != "default").then(|| {
        app.data
            .join("codex-accounts")
            .join(id)
            .to_string_lossy()
            .into_owned()
    })
}
pub(crate) fn profile_env(app: &App, id: &str) -> Vec<(String, String)> {
    home(app, id)
        .map(|path| vec![("CODEX_HOME".into(), path)])
        .unwrap_or_default()
}
