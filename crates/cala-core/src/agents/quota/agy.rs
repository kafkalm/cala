use super::*;
use std::process::Stdio;
use tokio::process::Command;

pub(crate) async fn agy_quota(env: &[(String, String)]) -> Result<Value> {
    let binary = crate::agents::AgentKind::Agy.binary();
    let mut usage = Command::new(&binary);
    usage
        .args(["usage", "--json"])
        .envs(env.iter().cloned())
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    // Identity is optional. Older clients may only support the usage command.
    let (output, email) = tokio::join!(usage.output(), login_email(&binary, env));
    let output = output?;
    ensure!(output.status.success(), "Antigravity usage query failed");
    let body: Value = serde_json::from_slice(&output.stdout)?;
    let mut quota = report("available", Some(now_ms()), agy_windows(&body)?);
    quota["email"] = json!(email);
    Ok(quota)
}

async fn login_email(binary: &str, env: &[(String, String)]) -> Option<String> {
    let mut status = Command::new(binary);
    status
        .args(["login", "--status"])
        .envs(env.iter().cloned())
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let output = tokio::time::timeout(Duration::from_secs(3), status.output())
        .await
        .ok()?
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = std::str::from_utf8(&output.stdout).ok()?;
    let email = text
        .trim()
        .strip_prefix("Signed in as ")?
        .split_whitespace()
        .next()?;
    email.contains('@').then(|| email.to_owned())
}

pub(super) fn agy_windows(body: &Value) -> Result<Vec<Value>> {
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
