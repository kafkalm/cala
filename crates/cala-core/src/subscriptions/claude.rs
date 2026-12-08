use super::*;
pub(super) const PROVIDER: Source = Source {
    id: "claude",
    pool: "claude-pool",
    name: "Claude",
    native: AgentKind::Claude,
    env,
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
    command: |_, _, login| {
        let mut cmd = tokio::process::Command::new(crate::agents::install::binary(
            AgentKind::Claude,
            "claude",
        ));
        cmd.args(["auth", if login { "login" } else { "status" }]);
        cmd
    },
    signed_in: |o| {
        let v: Value = serde_json::from_slice(&o.stdout)?;
        Ok(o.status.success() && v["loggedIn"] == true && v["authMethod"] == "claude.ai")
    },
    remote: None,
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
