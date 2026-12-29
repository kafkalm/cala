use crate::{agents::AgentKind, App};
use futures_util::{stream, StreamExt};
use serde_json::{json, Value};

pub(crate) fn supports_options(m: &Value, effort: Option<&str>, tier: Option<&str>) -> bool {
    if let Some(accounts) = m["accounts"].as_array() {
        return accounts.iter().any(|a| supports_options(a, effort, tier));
    }
    tier.is_none_or(|id| {
        m["service_tiers"].as_array().is_some_and(|tiers| {
            if id == "default" {
                !tiers.is_empty()
            } else {
                tiers.iter().any(|t| t["id"] == id)
            }
        })
    }) && effort.is_none_or(|level| {
        m["reasoning_efforts"]
            .as_array()
            .is_some_and(|levels| levels.iter().any(|v| v == level))
    })
}

fn offers(m: &Value, model: Option<&str>, effort: Option<&str>, tier: Option<&str>) -> bool {
    model.map_or(tier.is_none() || m["is_default"] == true, |id| {
        m["id"] == id || m["resolved_model"] == id
    }) && supports_options(m, effort, tier)
}

// Keep the first account's display order and default. The union is for display
// only: keep effort and speed capabilities on each account for routing.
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
                item["service_tiers"] = json!([]);
                models.push(item);
                models.len() - 1
            });
            let item = &mut models[i];
            let levels = entry["reasoning_efforts"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let mut offer = json!({"id":account,"reasoning_efforts":levels});
            for field in ["context_window", "effective_context_window_percent"] {
                if let Some(n) = entry.get(field) {
                    offer[field] = n.clone();
                }
            }
            if let Some(tiers) = entry["service_tiers"].as_array() {
                offer["service_tiers"] = json!(tiers);
                offer["default_service_tier"] = entry["default_service_tier"].clone();
                let all = item["service_tiers"].as_array_mut().unwrap();
                for tier in tiers {
                    if !all.iter().any(|t| t["id"] == tier["id"]) {
                        all.push(tier.clone());
                    }
                }
                if item["default_service_tier"] != entry["default_service_tier"] {
                    item["default_service_tier"] = Value::Null;
                }
            }
            item["accounts"].as_array_mut().unwrap().push(offer);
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
            let models = catalog(app, source, &id, None, None, None).await.ok()?;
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
    let tier = task.session.service_tier.as_deref();
    for account in ordered(app, source.id)? {
        if exhausted.contains_key(&account)
            || catalog(app, source, &account, model, effort, tier)
                .await
                .is_err()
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
                        && offers(m, None, effort, tier)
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
    tier: Option<&str>,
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
    let value = tokio::time::timeout(kind.catalog_timeout(), query).await??;
    anyhow::ensure!(
        value["models"]
            .as_array()
            .is_some_and(|ms| ms.iter().any(|m| offers(m, model, effort, tier))),
        "Account does not offer the selected model, reasoning effort and speed"
    );
    Ok(value)
}
pub(crate) async fn first_available(
    app: &App,
    source: &str,
    model: Option<&str>,
    effort: Option<&str>,
    tier: Option<&str>,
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
        if catalog(app, spec, &id, model, effort, tier).await.is_ok() {
            return Ok(id);
        }
    }
    anyhow::bail!("No signed-in {source} account offers this model, reasoning effort and speed.")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn effort_and_speed_require_one_matching_account() {
        let model = json!({"accounts":[
            {"reasoning_efforts":["high"],"service_tiers":[{"id":"priority"}]},
            {"reasoning_efforts":["low"],"service_tiers":[{"id":"ultrafast"}]}
        ]});
        assert!(supports_options(&model, Some("high"), Some("priority")));
        assert!(!supports_options(&model, Some("high"), Some("ultrafast")));
        assert!(supports_options(&model, Some("low"), Some("ultrafast")));
        assert!(supports_options(&model, Some("low"), Some("default")));
        assert!(!supports_options(&json!({}), None, Some("ultrafast")));
    }

    #[test]
    fn speed_tiers_are_scoped_to_the_offering_account() {
        let a = json!({"models":[{"id":"same","service_tiers":[
            {"id":"priority","name":"Fast","description":"1.5x"}
        ]}]});
        let b = json!({"models":[{"id":"same","default_service_tier":"priority","service_tiers":[
            {"id":"priority","name":"Fast","description":"2x"},
            {"id":"ultrafast","name":"Ultrafast"}
        ]}]});
        let merged = merge(vec![("a".into(), a.clone()), ("b".into(), b.clone())]).unwrap();
        let model = &merged["models"][0];
        assert_eq!(model["service_tiers"].as_array().unwrap().len(), 2);
        assert_eq!(model["service_tiers"][1]["id"], "ultrafast");
        assert!(model["default_service_tier"].is_null());
        for (offer, catalog) in model["accounts"].as_array().unwrap().iter().zip([a, b]) {
            for key in ["service_tiers", "default_service_tier"] {
                assert_eq!(offer[key], catalog["models"][0][key]);
            }
        }
    }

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
        assert!(!offers(&a["models"][0], Some("normal"), Some("high"), None));
        assert!(offers(&b["models"][0], Some("normal"), Some("high"), None));
        assert!(!offers(&b["models"][1], Some("normal"), None, None));
        assert!(merge(vec![]).is_err());
    }
}
