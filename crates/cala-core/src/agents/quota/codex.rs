use super::*;
pub(crate) async fn codex_identity(app: &App, account: &str) -> Result<(Rpc, Value)> {
    let env = crate::subscriptions::chatgpt::profile_env(app, account);
    if let Some(home) = crate::subscriptions::chatgpt::home(app, account) {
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
        &crate::agents::AgentKind::Codex.binary(),
        app.data.to_str().context("Invalid data path")?,
        &args,
        &env,
        crate::agents::AgentKind::Codex,
    )?;
    rpc.request(
        "initialize",
        json!({"clientInfo":{"name":"cala","version":env!("CARGO_PKG_VERSION")}}),
    )
    .await?;
    rpc.send(json!({"method":"initialized"})).await?;
    let mut identity = rpc
        .request("account/read", json!({"refreshToken":false}))
        .await?;
    ensure!(
        identity["account"]["type"] == "chatgpt",
        "No subscription login"
    );
    Ok((rpc, identity["account"].take()))
}

pub(crate) async fn codex_quota(app: &App, account: &str) -> Result<Value> {
    let (mut rpc, identity) = codex_identity(app, account).await?;
    // A slow meter must not hide an already verified identity.
    let limits = tokio::time::timeout(
        Duration::from_secs(5),
        rpc.request("account/rateLimits/read", Value::Null),
    )
    .await
    .ok()
    .and_then(Result::ok)
    .unwrap_or_default();
    let windows = codex_windows(&limits);
    let mut quota = if windows.is_empty() {
        report("unavailable", None, vec![])
    } else {
        report("available", Some(now_ms()), windows)
    };
    quota["email"] = identity["email"].clone();
    quota["plan"] = json!(identity["planType"]
        .as_str()
        .or_else(|| limits["rateLimits"]["planType"].as_str()));
    Ok(quota)
}

pub(super) fn codex_windows(limits: &Value) -> Vec<Value> {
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
