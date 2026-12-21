use super::*;
pub(crate) async fn opencode_quota(env: &[(String, String)]) -> Result<Value> {
    // The Go endpoint accepts only its own subscription credential. A generic
    // OpenCode install may be using a completely different provider.
    // Override support differs by version. The on-disk account cannot be
    // identified as the active account when an override is present.
    ensure!(
        !env.is_empty() || std::env::var_os("OPENCODE_AUTH_CONTENT").is_none(),
        "Auth override present"
    );
    let version = tokio::process::Command::new(crate::agents::AgentKind::OpenCode.binary())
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
    let data = env
        .iter()
        .find(|(k, _)| k == "XDG_DATA_HOME")
        .map(|(_, v)| PathBuf::from(v))
        .or_else(|| std::env::var_os("XDG_DATA_HOME").map(PathBuf::from))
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

pub(super) fn go_windows(body: &Value) -> Vec<Value> {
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
