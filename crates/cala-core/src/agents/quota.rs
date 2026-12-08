//! Subscription meters reported by the provider. No inference or new turn is needed.
use super::stdio::{Protocol, Rpc};
use crate::App;
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

type Identity = [u8; 32];
pub(crate) type ClaudeObservations = Mutex<HashMap<Identity, BTreeMap<String, Value>>>;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn report(status: &str, at: Option<i64>, windows: Vec<Value>) -> Value {
    json!({"status":status,"observed_at_ms":at,"windows":windows})
}

fn seconds_ms(v: &Value) -> Option<i64> {
    v.as_i64()?.checked_mul(1000)
}

fn percentage(v: &Value) -> Option<f64> {
    v.as_f64().filter(|n| (0.0..=100.0).contains(n))
}

pub(crate) async fn subscription_quota(app: &App, provider_id: &str) -> Value {
    let read = async {
        match provider_id {
            "native-agy" => agy_quota().await,
            "native-claude" => claude_quota(app).await,
            "native-opencode" => opencode_quota().await,
            id => match crate::model_providers::codex_account(id) {
                Some(account) => codex_quota(app, account).await,
                None => Ok(report("unsupported", None, vec![])),
            },
        }
    };
    let timeout_secs = if provider_id == "native-agy" { 30 } else { 8 };
    tokio::time::timeout(Duration::from_secs(timeout_secs), read)
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_else(|| report("unavailable", None, vec![]))
}

async fn agy_quota() -> Result<Value> {
    let output = tokio::process::Command::new(
        std::env::var_os("CALA_AGY_BIN").unwrap_or_else(|| "agy".into()),
    )
    .args(["usage", "--json"])
    .stdin(std::process::Stdio::null())
    .stderr(std::process::Stdio::null())
    .kill_on_drop(true)
    .output()
    .await?;
    ensure!(output.status.success(), "Antigravity usage query failed");
    let body: Value = serde_json::from_slice(&output.stdout)?;
    let windows = agy_windows(&body)?;
    Ok(report("available", Some(now_ms()), windows))
}

fn agy_windows(body: &Value) -> Result<Vec<Value>> {
    ensure!(
        body["status"] == "SUCCESS" && body["command"]["name"] == "usage",
        "Expected Antigravity usage result"
    );
    let groups = body["command"]["data"]["groups"]
        .as_array()
        .context("Missing quota groups")?;
    let mut windows = Vec::new();
    for group in groups {
        let Some(buckets) = group["buckets"].as_array() else {
            continue;
        };
        for bucket in buckets {
            let Some(id) = bucket["id"].as_str().filter(|id| !id.is_empty()) else {
                continue;
            };
            let Some(remaining) = bucket["remaining_fraction"]
                .as_f64()
                .filter(|v| (0.0..=1.0).contains(v))
            else {
                continue;
            };
            if bucket["disabled"] == true {
                continue;
            }
            let window = bucket["window"].as_str();
            let minutes = match window {
                Some("5h") => Some(300),
                Some("weekly") => Some(10080),
                _ => None,
            };
            let name = group["name"].as_str().unwrap_or(id);
            let label = match bucket["name"].as_str().or(window) {
                Some(w) if w != name => format!("{name} · {w}"),
                _ => name.to_owned(),
            };
            let reset = bucket["reset_time"]
                .as_str()
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                .map(|t| t.timestamp_millis());
            windows.push(json!({"id":id,"label":label,"used_percent":100.0-remaining*100.0,"window_minutes":minutes,"resets_at_ms":reset,"status":null}));
        }
    }
    ensure!(!windows.is_empty(), "No Antigravity quota windows reported");
    Ok(windows)
}

async fn codex_quota(app: &App, account: &str) -> Result<Value> {
    let env = super::accounts::profile_env(app, account);
    if let Some(home) = super::accounts::home(app, account) {
        ensure!(
            PathBuf::from(home).join("auth.json").is_file(),
            "Account not signed in"
        );
    }
    let mut args = vec!["app-server".into(), "--listen".into(), "stdio://".into()];
    if !env.is_empty() {
        args.extend(["-c".into(), "cli_auth_credentials_store=\"file\"".into()]);
    }
    let mut rpc = Rpc::spawn(
        &super::install::binary(super::AgentKind::Codex, &app.codex),
        app.data.to_str().context("Invalid data path")?,
        &args,
        &env,
        Protocol::Codex,
    )?;
    rpc.request(
        "initialize",
        json!({"clientInfo":{"name":"cala","version":env!("CARGO_PKG_VERSION")}}),
    )
    .await?;
    rpc.send(json!({"method":"initialized"})).await?;
    let identity = rpc
        .request("account/read", json!({"refreshToken":false}))
        .await?;
    ensure!(
        identity["account"]["type"] == "chatgpt",
        "No subscription login"
    );
    let limits = rpc.request("account/rateLimits/read", Value::Null).await?;
    let windows = codex_windows(&limits);
    ensure!(!windows.is_empty(), "No quota windows reported");
    Ok(report("available", Some(now_ms()), windows))
}

fn codex_windows(limits: &Value) -> Vec<Value> {
    let mut snapshots = BTreeMap::new();
    let base = &limits["rateLimits"];
    if base.is_object() {
        snapshots.insert(base["limitId"].as_str().unwrap_or("codex"), base);
    }
    if let Some(by_id) = limits["rateLimitsByLimitId"].as_object() {
        snapshots.extend(by_id.iter().map(|(id, snapshot)| (id.as_str(), snapshot)));
    }
    let mut windows = Vec::new();
    for (limit, snapshot) in snapshots {
        for key in ["primary", "secondary"] {
            let data = &snapshot[key];
            if let Some(used) = percentage(&data["usedPercent"]) {
                let label = snapshot["limitName"].as_str().unwrap_or(limit);
                windows.push(
                    json!({"id":format!("{limit}/{key}"),"label":format!("{label} · {key}"),
                    "used_percent":used,"resets_at_ms":seconds_ms(&data["resetsAt"]),
                    "window_minutes":data["windowDurationMins"].as_u64(),"status":null}),
                );
            }
        }
    }
    windows
}

pub(crate) fn claude_identity(init: &Value) -> Option<Identity> {
    let acct = &init["account"];
    if !matches!(
        acct["subscriptionType"].as_str(),
        Some(
            "pro"
                | "max"
                | "team"
                | "enterprise"
                | "Claude Pro"
                | "Claude Max"
                | "Claude Team"
                | "Claude Enterprise"
        )
    ) || acct["apiProvider"]
        .as_str()
        .is_some_and(|v| v != "firstParty")
        || acct["apiKeySource"].as_str().is_some_and(|v| v != "none")
    {
        return None;
    }
    let email = acct["email"].as_str().filter(|s| !s.is_empty())?;
    Some(
        Sha256::digest(json!([email, acct["organization"], acct["subscriptionType"]]).to_string())
            .into(),
    )
}

pub(crate) fn observe_claude(cache: &ClaudeObservations, identity: &Identity, event: &Value) {
    if event["type"] != "rate_limit_event" {
        return;
    }
    let info = &event["rate_limit_info"];
    let Some(status) = info["status"]
        .as_str()
        .filter(|s| matches!(*s, "allowed" | "allowed_warning" | "rejected"))
    else {
        return;
    };
    let key = info["rateLimitType"].as_str().unwrap_or("subscription");
    let minutes = match key {
        "five_hour" => Some(300),
        "seven_day" | "seven_day_opus" | "seven_day_sonnet" => Some(10080),
        _ => None,
    };
    let at = now_ms();
    let window = json!({"id":key,"label":key,"used_percent":info["utilization"].as_f64().filter(|n|(0.0..=1.0).contains(n)).map(|n|n*100.0),
       "window_minutes":minutes,"resets_at_ms":seconds_ms(&info["resetsAt"]),"status":status,"observed_at_ms":at});
    cache
        .lock()
        .unwrap()
        .entry(*identity)
        .or_default()
        .insert(key.to_owned(), window);
}

async fn claude_quota(app: &App) -> Result<Value> {
    if app.claude_quota.lock().unwrap().is_empty() {
        return Ok(report("unavailable", None, vec![]));
    }
    let args = [
        "--print",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--tools",
        "",
        "--strict-mcp-config",
    ]
    .map(String::from);
    let mut rpc = Rpc::spawn(
        &super::install::binary(super::AgentKind::Claude, "claude"),
        app.data.to_str().context("Invalid data path")?,
        &args,
        &[],
        Protocol::Claude,
    )?;
    let init = rpc.request("initialize", json!({"hooks":null})).await?;
    let id = claude_identity(&init).context("No subscription identity")?;
    let cache = app.claude_quota.lock().unwrap();
    let values = cache.get(&id).context("No observed quota")?;
    Ok(claude_report(values, now_ms()))
}

fn claude_report(values: &BTreeMap<String, Value>, now: i64) -> Value {
    let windows: Vec<_> = values
        .values()
        .filter(|w| w["resets_at_ms"].as_i64().is_none_or(|t| t > now))
        .cloned()
        .collect();
    if windows.is_empty() {
        return report("unavailable", None, vec![]);
    }
    let latest = windows
        .iter()
        .filter_map(|w| w["observed_at_ms"].as_i64())
        .max();
    report("observed", latest, windows)
}

async fn opencode_quota() -> Result<Value> {
    // The Go endpoint accepts only its own subscription credential. A generic
    // OpenCode install may be using a completely different provider.
    // Override support differs by version. The on-disk account cannot be
    // identified as the active account when an override is present.
    ensure!(
        std::env::var_os("OPENCODE_AUTH_CONTENT").is_none(),
        "Auth override present"
    );
    let version = tokio::process::Command::new(super::install::binary(
        super::AgentKind::OpenCode,
        "opencode",
    ))
    .arg("--version")
    .env("OPENCODE_DISABLE_MODELS_FETCH", "true")
    .stdin(std::process::Stdio::null())
    .stderr(std::process::Stdio::null())
    .kill_on_drop(true)
    .output()
    .await?;
    ensure!(version.status.success(), "Version unavailable");
    if !String::from_utf8_lossy(&version.stdout)
        .trim()
        .starts_with("1.")
    {
        // V2 imports auth.json once, then uses a selected account in SQLite.
        return Ok(report("unsupported", None, vec![]));
    }
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".local/share")))
        .context("No data directory")?;
    let credentials = tokio::fs::read_to_string(data.join("opencode/auth.json")).await?;
    let auth: Value = serde_json::from_str(&credentials)?;
    let go = &auth["opencode-go"];
    ensure!(go["type"] == "api", "No OpenCode Go credential");
    let key = go["key"]
        .as_str()
        .filter(|k| !k.is_empty())
        .context("No Go key")?;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let usage: Value = client
        .get("https://opencode.ai/inference/go/v1/usage")
        .bearer_auth(key)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let windows = go_windows(&usage);
    ensure!(!windows.is_empty(), "No OpenCode Go meters");
    Ok(report("available", Some(now_ms()), windows))
}

fn go_windows(body: &Value) -> Vec<Value> {
    let mut windows = Vec::new();
    for (id, minutes) in [
        ("rolling", Some(300)),
        ("weekly", Some(10080)),
        ("monthly", None),
    ] {
        let meter = &body["usage"][id];
        if let Some(used) = percentage(&meter["percent"]) {
            let reset = meter["resetsAt"]
                .as_str()
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                .map(|t| t.timestamp_millis());
            windows.push(json!({"id":id,"label":format!("OpenCode Go · {id}"),"window_minutes":minutes,"used_percent":used,"resets_at_ms":reset,"status":meter["status"].as_str()}));
        }
    }
    windows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_prefers_bucket_map_deduplicates_default_and_keeps_zero() {
        let limits = json!({"rateLimits":{"limitId":"codex","primary":{"usedPercent":91}},
            "rateLimitsByLimitId":{"codex":{"primary":{"usedPercent":0,"resetsAt":1700000000,"windowDurationMins":300}},
            "review":{"secondary":{"usedPercent":35,"windowDurationMins":10080}},"missing":{"primary":null}}});
        let windows = codex_windows(&limits);
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0]["used_percent"], 0.0);
        assert_eq!(windows[0]["resets_at_ms"], 1_700_000_000_000_i64);
        assert!(windows[1]["resets_at_ms"].is_null());
    }

    #[test]
    fn claude_observations_require_matching_subscription_and_expire() {
        let identity = |email: &str| json!({"account":{"email":email,"organization":"one","subscriptionType":"Claude Max","apiProvider":"firstParty"}});
        let id = claude_identity(&identity("first@example.com")).unwrap();
        assert_ne!(Some(id), claude_identity(&identity("second@example.com")));
        assert!(claude_identity(
            &json!({"account":{"email":"test","subscriptionType":"Claude API"}})
        )
        .is_none());
        let cache = ClaudeObservations::default();
        observe_claude(
            &cache,
            &id,
            &json!({"type":"rate_limit_event","rate_limit_info":{"rateLimitType":"five_hour","utilization":0.35,"status":"allowed_warning","resetsAt":11}}),
        );
        let cache = cache.lock().unwrap();
        let before = claude_report(&cache[&id], 10_000);
        assert_eq!(before["status"], "observed");
        assert_eq!(before["windows"][0]["used_percent"], 35.0);
        assert_eq!(claude_report(&cache[&id], 11_000)["status"], "unavailable");
    }

    #[test]
    fn opencode_go_reads_only_documented_meters() {
        let windows = go_windows(
            &json!({"usage":{"monthly":{"status":"rate-limited","percent":100,"resetsAt":"2026-12-01T00:00:00Z"},"weekly":{"status":"ok","percent":0},"extra":{"percent":50}}}),
        );
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0]["used_percent"], 0.0);
        assert_eq!(windows[1]["resets_at_ms"], 1796083200000_i64);
        assert!(windows[1]["window_minutes"].is_null());
    }
}
