use super::*;
pub(super) const PROVIDER: Source = Source {
    id: "claude",
    pool: "claude-pool",
    name: "Claude",
    native: AgentKind::Claude,
    env,
    legacy_task_accounts: false,
    profile_ready: |_, _| true,
    pool_env: |_| {},
    credential_file: ".credentials.json",
    profile_key: "CLAUDE_CONFIG_DIR",
    default_account: "claude-default",
    legacy_default_connection: Some("native-claude"),
    account_prefix: "claude-account-",
    quota_error: |_| false,
    quota_frame: |f| {
        let event = &f["params"]["event"];
        if event["type"] == "rate_limit_event" && event["rate_limit_info"]["status"] == "rejected" {
            (true, event["rate_limit_info"]["resetsAt"].as_i64())
        } else {
            (
                event["type"] == "assistant" && event["error"] == "rate_limit",
                None,
            )
        }
    },
    catalog_checks_login: false,
    quota: |app, source, id| Box::pin(crate::agents::quota::claude_quota(app, source, id)),
    login: Login::Child {
        command: |_, _, login| {
            let mut cmd = tokio::process::Command::new(AgentKind::Claude.binary());
            cmd.args(["auth", if login { "login" } else { "status" }]);
            cmd
        },
        status: |o| {
            let v: Value = serde_json::from_slice(&o.stdout)?;
            let ready =
                o.status.success() && v["loggedIn"] == true && v["authMethod"] == "claude.ai";
            Ok(if ready {
                serde_json::json!({"ready":true,"email":v["email"],"plan":v["subscriptionType"]})
            } else {
                serde_json::json!({"ready":false})
            })
        },
    },
};
fn env(app: &App, id: &str) -> Vec<(String, String)> {
    let mut env = Vec::new();
    if id != "claude-default" {
        env.push((
            "CLAUDE_CONFIG_DIR".into(),
            app.data
                .join("claude-accounts")
                .join(id)
                .to_string_lossy()
                .into_owned(),
        ));
    }
    // An explicit subscription must not inherit API/cloud credentials from the Host.
    for key in [
        "ANTHROPIC_API_KEY",
        "ANTHROPIC_AUTH_TOKEN",
        "CLAUDE_CODE_OAUTH_TOKEN",
        "ANTHROPIC_BASE_URL",
    ] {
        env.push((key.into(), String::new()));
    }
    for key in [
        "CLAUDE_CODE_USE_BEDROCK",
        "CLAUDE_CODE_USE_VERTEX",
        "CLAUDE_CODE_USE_FOUNDRY",
    ] {
        env.push((key.into(), "0".into()));
    }
    env
}
