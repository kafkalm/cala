use super::*;
pub(crate) async fn claude_quota(
    app: &App,
    spec: &crate::subscriptions::Source,
    account: &str,
) -> Result<Value> {
    let native = crate::agents::accounts::native_status(app, spec, account).await?;
    ensure!(native["ready"] == true, "No Claude subscription login");
    let output = tokio::process::Command::new(crate::agents::AgentKind::Claude.binary())
        .args([
            "-p",
            "/usage",
            "--output-format",
            "json",
            "--verbose",
            "--tools",
            "",
            "--strict-mcp-config",
            "--setting-sources",
            "",
            "--no-session-persistence",
        ])
        .envs((spec.env)(app, account))
        .current_dir(&app.data)
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output()
        .await?;
    ensure!(output.status.success(), "Claude usage query failed");
    let windows = claude_windows(&serde_json::from_slice(&output.stdout)?)?;
    let mut quota = report("available", Some(now_ms()), windows);
    quota["email"] = native["email"].clone();
    quota["plan"] = native["plan"].clone();
    Ok(quota)
}

fn claude_window(model: Option<&str>, used: f64, reset: Option<&str>) -> Value {
    let (id, minutes) = match model {
        None => ("five_hour".to_owned(), 300),
        Some("all models") => ("seven_day".to_owned(), 10080),
        Some(name) => (format!("seven_day_{name}"), 10080),
    };
    let resets_at = reset
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|t| t.timestamp_millis());
    json!({"id":id,"label":id,"window_minutes":minutes,"used_percent":used,"resets_at_ms":resets_at})
}

pub(super) fn claude_windows(body: &Value) -> Result<Vec<Value>> {
    let messages = body
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(std::slice::from_ref(body));
    let result = messages.last().context("Empty Claude response")?;
    ensure!(
        result["type"] == "result" && result["is_error"] != true,
        "Claude usage failed"
    );
    let mut windows = Vec::new();
    if let Some(rows) = messages
        .iter()
        .find_map(|m| m["usage_report"]["rate_limits"]["limits"].as_array())
    {
        for row in rows {
            let Some(used) = percentage(&row["percent"]) else {
                continue;
            };
            let model = match row["kind"].as_str() {
                Some("session") => None,
                Some("weekly_all") => Some("all models"),
                Some("weekly_scoped") => {
                    let Some(name) = row["scope"]["model"]["display_name"].as_str() else {
                        continue;
                    };
                    Some(name)
                }
                _ => continue,
            };
            windows.push(claude_window(model, used, row["resets_at"].as_str()));
        }
    }
    // Some CLI versions put the meters only in the text of the same /usage result.
    if windows.is_empty() {
        for line in result["result"].as_str().unwrap_or_default().lines() {
            let Some((label, value)) = line.trim().split_once(": ") else {
                continue;
            };
            let model = match label {
                "Current session" => None,
                "Current week" => Some("all models"),
                _ => {
                    let Some(name) = label
                        .strip_prefix("Current week (")
                        .and_then(|s| s.strip_suffix(')'))
                    else {
                        continue;
                    };
                    Some(name)
                }
            };
            let Some((percent, suffix)) = value.split_once("% used") else {
                continue;
            };
            let Some(used) = percent
                .parse::<f64>()
                .ok()
                .filter(|v| (0.0..=100.0).contains(v))
            else {
                continue;
            };
            windows.push(claude_window(
                model,
                used,
                suffix.split_once("resets ").map(|(_, s)| s),
            ));
        }
    }
    ensure!(!windows.is_empty(), "No Claude usage windows");
    Ok(windows)
}
