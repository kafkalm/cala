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
pub(crate) async fn model_list(app: &App, id: &str, model: &str) -> bool {
    let env = profile_env(app, id);
    let query =
        crate::agents::models::list_with_env(AgentKind::Codex, &app.codex, &app.data, &env, true);
    matches!(tokio::time::timeout(std::time::Duration::from_secs(8),query).await,Ok(Ok(result)) if result["models"].as_array().is_some_and(|items|items.iter().any(|m|m["id"]==model)))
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
    let Some(model) = model else { return Ok(None) };
    let candidates = {
        let c = app.db.0.lock().unwrap();
        let mut q = c.prepare("SELECT id FROM codex_accounts ORDER BY priority,id")?;
        let rows = q
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };
    for account in candidates {
        if exhausted.contains_key(&account)
            || home(app, &account)
                .is_some_and(|h| !std::path::Path::new(&h).join("auth.json").is_file())
        {
            continue;
        }
        if !model_list(app, &account, model).await {
            continue;
        }
        let change = crate::task::handoff::Switch {
            request_id: uuid::Uuid::new_v4().to_string(),
            agent: "codex".into(),
            model: Some(model.into()),
            provider_id: Some(crate::model_providers::for_account(&account)),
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
