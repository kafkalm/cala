use crate::{agents::AgentKind, App};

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

pub(crate) async fn fallback(
    app: &App,
    task: &crate::task::Task,
    model: Option<&str>,
    exhausted: &std::collections::HashMap<String, Option<i64>>,
) -> anyhow::Result<Option<crate::task::handoff::Switch>> {
    if !task.session.auto_switch {
        return Ok(None);
    }
    let kind = AgentKind::parse(&task.session.agent)?;
    let id = task.session.provider_id.as_deref().unwrap_or("");
    let Some(source) = crate::subscriptions::pool(id)
        .or_else(|| crate::subscriptions::pinned(id).map(|p| p.0))
        .filter(|s| s.native == kind)
    else {
        return Ok(None);
    };
    for account in ordered(app, source.id)? {
        if exhausted.contains_key(&account) || catalog(app, source, &account, model).await.is_err()
        {
            continue;
        }
        let change = crate::task::handoff::Switch {
            request_id: format!("account-fallback-{}", uuid::Uuid::new_v4()),
            agent: kind.name().into(),
            model: model.map(str::to_owned),
            provider_id: Some(crate::model_providers::account_connection(
                source.id, &account,
            )),
            prompt: None,
        };
        // The manual switch wins if it arrived during model discovery.
        let sessions = app.sessions.lock().unwrap();
        if sessions.get(&task.id).is_none()
            || !app.db.tasks().get_task(&task.id)?.session.auto_switch
        {
            return Ok(None);
        }
        if app
            .db
            .tasks()
            .reserve_switch(&task.id, &change)
            .is_ok_and(|reserved| reserved)
        {
            return Ok(Some(change));
        }
        return Ok(None);
    }
    Ok(None)
}

pub(crate) fn resets_at(limits: &serde_json::Value) -> Option<i64> {
    ["primary", "secondary"]
        .iter()
        .filter_map(|window| {
            let value = &limits[window];
            (value["usedPercent"].as_i64()? >= 100)
                .then(|| value["resetsAt"].as_i64())
                .flatten()
        })
        .max()
}

/// Only the native CLI reads its credentials. Cala owns account IDs and ordering.
pub(crate) fn ordered(app: &App, source: &str) -> anyhow::Result<Vec<String>> {
    let c = app.db.0.lock().unwrap();
    let mut q =
        c.prepare("SELECT id FROM subscription_accounts WHERE source=? ORDER BY priority,id")?;
    let rows = q
        .query_map([source], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}
pub(crate) async fn native_status(
    app: &App,
    source: &crate::subscriptions::Source,
    id: &str,
) -> anyhow::Result<serde_json::Value> {
    let mut cmd = (source.command)(app, id, false);
    cmd.envs((source.env)(app, id)).kill_on_drop(true);
    let output = tokio::time::timeout(std::time::Duration::from_secs(8), cmd.output()).await??;
    let ready = (source.signed_in)(&output)?;
    Ok(serde_json::json!({"ready":ready}))
}
pub(crate) async fn catalog(
    app: &App,
    source: &crate::subscriptions::Source,
    account: &str,
    model: Option<&str>,
) -> anyhow::Result<serde_json::Value> {
    if !source.catalog_checks_login {
        anyhow::ensure!(
            native_status(app, source, account).await?["ready"] == true,
            "Claude subscription is not signed in"
        );
    }
    let env = (source.env)(app, account);
    let kind = source.native;
    let query = super::models::list_with_env(
        kind,
        &app.codex,
        &app.data,
        &env,
        source.catalog_checks_login,
    );
    let value = tokio::time::timeout(std::time::Duration::from_secs(10), query).await??;
    anyhow::ensure!(
        value["models"].as_array().is_some_and(
            |ms| !ms.is_empty() && model.is_none_or(|id| ms.iter().any(|m| m["id"] == id))
        ),
        "Account does not offer the selected model"
    );
    Ok(value)
}
pub(crate) async fn first_available(
    app: &App,
    source: &str,
    model: Option<&str>,
    preferred: Option<&str>,
) -> anyhow::Result<(String, serde_json::Value)> {
    let spec = crate::subscriptions::source(source)
        .ok_or_else(|| anyhow::anyhow!("Unknown subscription"))?;
    let mut ids = ordered(app, source)?;
    if let Some(id) = preferred {
        if let Some(pos) = ids.iter().position(|x| x == id) {
            let first = ids.remove(pos);
            ids.insert(0, first);
        }
    }
    for id in ids {
        if let Ok(models) = catalog(app, spec, &id, model).await {
            return Ok((id, models));
        }
    }
    anyhow::bail!(
        "No signed-in {source} account offers this model. Sign in on the execution device."
    )
}
