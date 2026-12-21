use crate::{agents::AgentKind, App};
use futures_util::{stream, StreamExt};
use serde_json::{json, Value};

fn offers(m: &Value, model: Option<&str>, effort: Option<&str>) -> bool {
    model.is_none_or(|id| m["id"] == id || m["resolved_model"] == id)
        && effort.is_none_or(|level| {
            m["reasoning_efforts"]
                .as_array()
                .is_some_and(|levels| levels.iter().any(|v| v == level))
        })
}

// Keep the first account's display order and default. The union is for display
// only: each account has its own set of valid (model, effort) pairs.
fn merge(rows: Vec<(String, Value)>) -> anyhow::Result<Value> {
    let mut models = Vec::<Value>::new();
    let mut index = std::collections::HashMap::<String, usize>::new();
    let mut result = rows
        .first()
        .map(|(_, v)| v.clone())
        .ok_or_else(|| anyhow::anyhow!("No signed-in account offers models"))?;
    for (rank, (account, catalog)) in rows.iter().enumerate() {
        for entry in catalog["models"].as_array().into_iter().flatten() {
            let Some(id) = entry["id"].as_str() else {
                continue;
            };
            let i = *index.entry(id.to_owned()).or_insert_with(|| {
                let mut item = entry.clone();
                if rank != 0 {
                    item["is_default"] = false.into();
                }
                item["accounts"] = json!([]);
                item["reasoning_efforts"] = json!([]);
                models.push(item);
                models.len() - 1
            });
            let item = &mut models[i];
            let levels = entry["reasoning_efforts"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            item["accounts"]
                .as_array_mut()
                .unwrap()
                .push(json!({"id":account,"reasoning_efforts":levels}));
            let all = item["reasoning_efforts"].as_array_mut().unwrap();
            for level in levels {
                if !all.contains(&level) {
                    all.push(level);
                }
            }
        }
    }
    result["models"] = models.into();
    Ok(result)
}

pub(crate) async fn pool_catalog(
    app: &App,
    source: &crate::subscriptions::Source,
) -> anyhow::Result<Value> {
    let rows = stream::iter(ordered(app, source.id)?)
        .map(|id| async move {
            let models = catalog(app, source, &id, None, None).await.ok()?;
            Some((id, models))
        })
        .buffered(4)
        .filter_map(std::future::ready)
        .collect()
        .await;
    merge(rows)
}

pub(crate) async fn fallback(
    app: &std::sync::Arc<App>,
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
    let effort = task.session.reasoning_effort.as_deref();
    for account in ordered(app, source.id)? {
        if exhausted.contains_key(&account)
            || catalog(app, source, &account, model, effort).await.is_err()
        {
            continue;
        }
        return reserve(
            app,
            task,
            source.account_connection(&account),
            model.map(str::to_owned),
        );
    }
    // Only a subscription pool can spend an explicitly enabled API key.
    if id == source.pool {
        if let Some(model) = model {
            let apis = api_fallbacks(&app.db.0.lock().unwrap(), source.id)?;
            for api in apis {
                let Ok(data) = app.model_catalogs.get(app, kind, api.clone()).await else {
                    continue;
                };
                let Some(entry) = data["models"].as_array().into_iter().flatten().find(|m| {
                    m["match_id"].as_str().or(m["id"].as_str()) == Some(model)
                        && offers(m, None, effort)
                }) else {
                    continue;
                };
                if api_fallbacks(&app.db.0.lock().unwrap(), source.id)?.contains(&api) {
                    return reserve(app, task, api, entry["id"].as_str().map(str::to_owned));
                }
            }
        }
    }
    Ok(None)
}

pub(crate) fn api_fallbacks(
    c: &rusqlite::Connection,
    source: &str,
) -> rusqlite::Result<Vec<String>> {
    let mut q = c.prepare(
        "SELECT connection_id FROM source_api_fallbacks WHERE source=? ORDER BY priority",
    )?;
    let rows = q.query_map([source], |r| r.get(0))?.collect();
    rows
}

fn reserve(
    app: &App,
    task: &crate::task::Task,
    provider: String,
    model: Option<String>,
) -> anyhow::Result<Option<crate::task::handoff::Switch>> {
    let change = crate::task::handoff::Switch {
        request_id: format!("account-fallback-{}", uuid::Uuid::new_v4()),
        agent: task.session.agent.clone(),
        model,
        provider_id: Some(provider),
        prompt: None,
    };
    let sessions = app.sessions.lock().unwrap();
    if !sessions.contains_key(&task.id) || !app.db.tasks().get_task(&task.id)?.session.auto_switch {
        return Ok(None);
    }
    Ok(app
        .db
        .tasks()
        .reserve_switch(&task.id, &change)
        .is_ok_and(|v| v)
        .then_some(change))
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
    let crate::subscriptions::Login::Child { command, status } = source.login else {
        let ready = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            crate::subscriptions::profiles::ready(app, source, id),
        )
        .await??;
        return Ok(json!({"ready":ready}));
    };
    let mut cmd = command(app, id, false);
    cmd.envs((source.env)(app, id)).kill_on_drop(true);
    let output = tokio::time::timeout(std::time::Duration::from_secs(8), cmd.output()).await??;
    status(&output)
}
pub(crate) async fn catalog(
    app: &App,
    source: &crate::subscriptions::Source,
    account: &str,
    model: Option<&str>,
    effort: Option<&str>,
) -> anyhow::Result<serde_json::Value> {
    let env = (source.env)(app, account);
    // A single native CLI can also run with environment credentials or local models.
    // Within a pool, an unconfigured profile must never be a fallback candidate.
    let direct = source.terminal()
        && account == source.default_account
        && ordered(app, source.id)?.len() == 1;
    if !direct && !source.catalog_checks_login && source.native != AgentKind::Agy {
        anyhow::ensure!(
            native_status(app, source, account).await?["ready"] == true,
            "Subscription is not signed in"
        );
    }
    if source.native == AgentKind::Agy && account != source.default_account {
        anyhow::ensure!(env.iter().any(|(key,path)|key==source.profile_key&&std::path::Path::new(path).is_dir()),"Profile is not configured");
    }
    let kind = source.native;
    let query = super::models::list_with_env(kind, &app.data, &env, source.catalog_checks_login);
    let value = tokio::time::timeout(std::time::Duration::from_secs(10), query).await??;
    anyhow::ensure!(
        value["models"]
            .as_array()
            .is_some_and(|ms| ms.iter().any(|m| offers(m, model, effort))),
        "Account does not offer the selected model and reasoning effort"
    );
    Ok(value)
}
pub(crate) async fn first_available(
    app: &App,
    source: &str,
    model: Option<&str>,
    effort: Option<&str>,
    preferred: Option<&str>,
) -> anyhow::Result<String> {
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
        if catalog(app, spec, &id, model, effort).await.is_ok() {
            return Ok(id);
        }
    }
    anyhow::bail!("No signed-in {source} account offers this model and reasoning effort.")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn merged_models_retain_per_account_efforts() {
        let a = json!({"models":[{"id":"normal","is_default":true,"reasoning_efforts":["low"]}]});
        let b = json!({"models":[{"id":"normal","reasoning_efforts":["low","high"]},{"id":"pro","is_default":true}]});
        let merged = merge(vec![
            ("personal".into(), a.clone()),
            ("work".into(), b.clone()),
        ])
        .unwrap();
        let models = &merged["models"];
        assert_eq!(models[0]["reasoning_efforts"], json!(["low", "high"]));
        assert_eq!(
            models[0]["accounts"][0]["reasoning_efforts"],
            json!(["low"])
        );
        assert_eq!(models[1]["accounts"][0]["id"], "work");
        assert_eq!(models[1]["is_default"], false);
        assert!(!offers(&a["models"][0], Some("normal"), Some("high")));
        assert!(offers(&b["models"][0], Some("normal"), Some("high")));
        assert!(!offers(&b["models"][1], Some("normal"), None));
        assert!(merge(vec![]).is_err());
    }
}
