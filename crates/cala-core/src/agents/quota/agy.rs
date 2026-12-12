use super::*;
pub(crate) async fn agy_quota() -> Result<Value> {
    let output = tokio::process::Command::new(crate::agents::AgentKind::Agy.binary())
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
