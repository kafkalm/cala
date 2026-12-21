//! Terminal-owned logins. A named account has a private CLI profile on its executor.
use super::*;
#[cfg(test)]
use serde_json::json;
use std::path::{Path, PathBuf};

macro_rules! profile {
    ($kind:ident, $id:literal, $label:literal, $key:literal, $credential:literal) => {
        Source {
            id: $id,
            name: $label,
            native: AgentKind::$kind,
            pool: concat!($id, "-pool"),
            default_account: concat!($id, "-default"),
            account_prefix: concat!($id, "-account-"),
            legacy_default_connection: Some(concat!("native-", $id)),
            profile_key: $key,
            login: Login::Terminal,
            env: |app, id| {
                if id == concat!($id, "-default") {
                    return vec![];
                }
                let path = app.data.join(concat!($id, "-accounts")).join(id);
                profile_env(AgentKind::$kind, $key, &path)
            },
            quota: |app, source, id| {
                Box::pin(crate::agents::quota::profile_quota(
                    source.native,
                    (source.env)(app, id),
                ))
            },
            quota_error: limited,
            quota_frame: |frame| {
                let error = &frame["params"]["turn"]["error"];
                (frame["method"] == "turn/completed" && limited(error), None)
            },
            legacy_task_accounts: false,
            pool_env: |_| {},
            catalog_checks_login: false,
            profile_ready: |_, _| true,
            credential_file: $credential,
        }
    };
}
pub(super) const AGY: Source = profile!(Agy, "agy", "Antigravity", "HOME", "");
pub(super) const PI: Source = profile!(Pi, "pi", "Pi", "PI_CODING_AGENT_DIR", "auth.json");
pub(super) const OPENCODE: Source = profile!(
    OpenCode,
    "opencode",
    "OpenCode",
    "XDG_DATA_HOME",
    "opencode/auth.json"
);
pub(super) const DSH: Source = profile!(Dsh, "dsh", "DSH", "DSH_HOME", ".credentials.yaml");

fn profile_env(kind: AgentKind, key: &str, root: &Path) -> Vec<(String, String)> {
    let mut env = vec![(key.into(), root.to_string_lossy().into_owned())];
    match kind {
        AgentKind::Agy => {
            // An alternate HOME alone would still use the OS keychain.
            env.push(("AGY_CLI_FORCE_FILE_TOKEN_STORAGE".into(), "true".into()));
            env.push(("USERPROFILE".into(), root.to_string_lossy().into_owned()));
        }
        AgentKind::OpenCode => {
            env.push((
                "OPENCODE_DB".into(),
                root.join("opencode/opencode.db")
                    .to_string_lossy()
                    .into_owned(),
            ));
            env.push(("OPENCODE_AUTH_CONTENT".into(), String::new()));
        }
        _ => {}
    }
    env
}

fn populated(path: PathBuf) -> bool {
    path.metadata().is_ok_and(|m| m.is_file() && m.len() > 3)
}

pub(crate) async fn ready(app: &App, source: &Source, id: &str) -> Result<bool> {
    let env = (source.env)(app, id);
    let root = env
        .iter()
        .find(|(key, _)| key == source.profile_key)
        .map(|(_, path)| PathBuf::from(path));
    if root.as_ref().is_some_and(|path| !path.is_dir()) {
        return Ok(false);
    }
    let dir = |fallback: &str| {
        root.clone()
            .or_else(|| std::env::var_os(source.profile_key).map(PathBuf::from))
            .or_else(|| std::env::home_dir().map(|p| p.join(fallback)))
    };
    Ok(match source.native {
        AgentKind::Pi => dir(".pi/agent")
            .and_then(|p| std::fs::read(p.join("auth.json")).ok())
            .and_then(|data| serde_json::from_slice::<Value>(&data).ok())
            .is_some_and(|v| {
                v.as_object().is_some_and(|entries| {
                    entries
                        .values()
                        .any(|entry| matches!(entry["type"].as_str(), Some("api_key" | "oauth")))
                })
            }),
        AgentKind::Dsh => dir(".dsh").is_some_and(|p| populated(p.join(".credentials.yaml"))),
        AgentKind::OpenCode => {
            let output = tokio::process::Command::new(source.native.binary())
                .args(["auth", "list"])
                .envs(env)
                .env("NO_COLOR", "1")
                .env("OPENCODE_DISABLE_MODELS_FETCH", "true")
                .kill_on_drop(true)
                .output()
                .await?;
            let list = String::from_utf8_lossy(&output.stdout);
            output.status.success()
                && list.lines().any(|l| {
                    l.split_whitespace()
                        .any(|word| matches!(word, "oauth" | "api" | "wellknown"))
                })
        }
        AgentKind::Agy => crate::agents::models::acp_ready(source.native, &app.data, &env).await?,
        _ => unreachable!(),
    })
}

// Quota signals come only from a rejected ACP request, never from message text.
fn limited(e: &Value) -> bool {
    let code = &e["data"]["code"];
    e["code"] == 429
        || code == 429
        || e["data"]["status"] == 429
        || [code, &e["data"]["type"], &e["data"]["status"], &e["code"]]
            .iter()
            .any(|v| {
                matches!(
                    v.as_str(),
                    Some(
                        "RESOURCE_EXHAUSTED"
                            | "rate_limit_exceeded"
                            | "rate_limit_error"
                            | "insufficient_quota"
                            | "usage_limit_reached"
                            | "quota_exceeded"
                    )
                )
            })
        || e["message"].as_str().is_some_and(|message| {
            let msg = message.to_ascii_lowercase();
            [
                "quota exceeded",
                "quota exhausted",
                "exhausted your quota",
                "rate limit exceeded",
                "usage limit reached",
                "resource_exhausted",
                "insufficient_quota",
            ]
            .iter()
            .any(|pattern| msg.contains(pattern))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_quota_failures_switch_accounts() {
        for e in [
            json!({"code":429}),
            json!({"data":{"status":"RESOURCE_EXHAUSTED"}}),
            json!({"message":"Quota exceeded for model"}),
        ] {
            assert!(limited(&e))
        }
        for e in [
            json!({"code":-32000,"message":"Authentication required"}),
            json!({"message":"Connection lost"}),
            json!({"code":403}),
        ] {
            assert!(!limited(&e))
        }
    }
}
