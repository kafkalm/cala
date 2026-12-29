use super::{
    stdio::{Protocol, Rpc},
    AgentKind,
};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::{collections::HashSet, path::Path};

pub(crate) async fn list_with_env(
    provider: AgentKind,
    dir: &Path,
    env: &[(String, String)],
    subscription_only: bool,
) -> Result<Value> {
    let unsupported = || json!({"agent":provider.name(),"status":"unsupported","models":[]});
    let bin = provider.binary();
    let protocol = provider.protocol();
    use super::adapters::Catalog;
    let mut args = match provider.adapter().catalog {
        Catalog::Rpc(args) => args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        Catalog::Command(query) => {
            let models = query(&bin, dir, env).await?;
            return Ok(json!({"agent":provider.name(),"status":"available","models":models}));
        }
    };
    if protocol == Protocol::Codex && env.iter().any(|(key, _)| key == "CODEX_HOME") {
        args.extend(["-c".into(), "cli_auth_credentials_store=\"file\"".into()]);
    }
    if subscription_only && protocol == Protocol::Codex {
        args.extend(["-c".into(), "model_provider=\"openai\"".into()]);
    }
    let mut variables = env.to_vec();
    if provider.uses_mcp_instructions() {
        let settings = super::launch::Settings::read(provider)?;
        args.extend(settings.args(provider)?);
        variables.splice(
            0..0,
            settings
                .environment
                .into_iter()
                .filter(|(key, _)| !super::stdio::SESSION_ENV.contains(&key.as_str())),
        );
    }
    let mut rpc = Rpc::spawn(
        &bin,
        dir.to_str().context("Invalid data path")?,
        &args,
        &variables,
        provider,
    )?;
    let mut models = Vec::new();
    if protocol == Protocol::Codex {
        rpc.request(
            "initialize",
            json!({"clientInfo":{"name":"cala","version":env!("CARGO_PKG_VERSION")}}),
        )
        .await?;
        rpc.send(json!({"method":"initialized"})).await?;
        if subscription_only {
            let identity = rpc
                .request("account/read", json!({"refreshToken":false}))
                .await?;
            if identity["account"]["type"] != "chatgpt" {
                return Ok(unsupported());
            }
        }
        let mut cursor = None::<String>;
        let mut seen = HashSet::new();
        loop {
            let page = rpc.request("model/list", json!({"cursor":cursor})).await?;
            for model in page["data"].as_array().context("Invalid model list")? {
                let id = model["model"]
                    .as_str()
                    .context("Missing model identifier")?;
                let mut entry = json!({
                    "id": id,
                    "name": model["displayName"].as_str().unwrap_or(id),
                    "resolved_model": model["resolvedModel"],
                    "reasoning_efforts": efforts(model),
                    "default_reasoning_effort": model["defaultReasoningEffort"],
                    "is_default": model["isDefault"],
                    "service_tiers": codex_service_tiers(model),
                    "default_service_tier": model["defaultServiceTier"],
                });
                for (source, field) in [
                    ("contextWindow", "context_window"),
                    (
                        "effectiveContextWindowPercent",
                        "effective_context_window_percent",
                    ),
                ] {
                    if let Some(n) = model[source]
                        .as_u64()
                        .or_else(|| model[field].as_u64())
                        .filter(|&n| n > 0)
                    {
                        entry[field] = n.into();
                    }
                }
                models.push(entry);
            }
            let Some(next) = page["nextCursor"].as_str() else {
                break;
            };
            ensure!(seen.insert(next.to_owned()), "Repeated model cursor");
            cursor = Some(next.to_owned());
        }
    } else if protocol == Protocol::Acp {
        let session = acp_session(&mut rpc, dir).await?;
        let options = session["configOptions"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let Some(model_option) = options.iter().find(|o| o["category"] == "model") else {
            let Some(entries) = session["models"]["availableModels"].as_array() else {
                return Ok(unsupported());
            };
            for entry in entries {
                let id = entry["modelId"].as_str().context("Missing ACP model ID")?;
                models.push(json!({"id":id,"name":entry["name"].as_str().unwrap_or(id),
                    "is_default":entry["modelId"] == session["models"]["currentModelId"],"reasoning_efforts":[]}));
            }
            return Ok(json!({"agent":provider.name(),"status":"available","models":models}));
        };
        let entries = model_option["options"]
            .as_array()
            .context("Missing ACP models")?;
        for entry in entries.iter().flat_map(|entry| {
            entry["options"]
                .as_array()
                .map_or_else(|| vec![entry], |group| group.iter().collect())
        }) {
            let id = entry["value"].as_str().context("Missing ACP model ID")?;
            // Some CLIs persist model changes globally. Do not cycle through
            // their catalog if there are no per-model thinking levels.
            if !options.iter().any(super::reported::acp_effort) {
                models.push(acp_model(
                    entry,
                    &Value::Null,
                    &model_option["currentValue"],
                ));
                continue;
            }
            // Changing the model returns its own supported thinking levels.
            let configured = rpc.request("session/set_config_option", json!({"sessionId":session["sessionId"],"configId":model_option["id"],"value":id})).await?;
            models.push(acp_model(
                entry,
                &configured["configOptions"],
                &model_option["currentValue"],
            ));
        }
    } else {
        let init = rpc.request("initialize", json!({})).await?;
        let Some(entries) = init["models"].as_array() else {
            return Ok(unsupported());
        };
        for model in entries {
            let id = model["value"]
                .as_str()
                .context("Missing model identifier")?;
            models.push(json!({
                "id": id,
                "name": model["displayName"].as_str().unwrap_or(id),
                "resolved_model": model["resolvedModel"],
                "reasoning_efforts": efforts(model),
                "default_reasoning_effort": model["defaultReasoningEffort"],
                "is_default": id == "default",
                "service_tiers": claude_service_tiers(model),
            }));
        }
    }
    Ok(json!({"agent":provider.name(),"status":"available","models":models}))
}

fn codex_service_tiers(model: &Value) -> Vec<Value> {
    if let Some(tiers) = model["serviceTiers"].as_array().filter(|v| !v.is_empty()) {
        return tiers.clone();
    }
    // Older app-servers can publish bare speed IDs alongside an empty serviceTiers.
    model["additionalSpeedTiers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|id| {
            let name = match id {
                "fast" | "priority" => "Fast",
                "ultrafast" => "Ultrafast",
                _ => id,
            };
            json!({"id":id,"name":name})
        })
        .collect()
}

fn claude_service_tiers(model: &Value) -> Vec<Value> {
    if model["supportsFastMode"] == true {
        vec![json!({"id":"fast","name":"Fast"})]
    } else {
        vec![]
    }
}

fn acp_model(entry: &Value, options: &Value, default: &Value) -> Value {
    let thinking = options
        .as_array()
        .and_then(|items| items.iter().find(|o| super::reported::acp_effort(o)));
    let levels: Vec<&str> = thinking
        .and_then(|o| o["options"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|v| v["value"].as_str())
        .collect();
    json!({"id":entry["value"],"name":entry["name"],"is_default":entry["value"]==*default,"reasoning_efforts":levels,"default_reasoning_effort":thinking.map(|o|&o["currentValue"])})
}

// Only advertise levels actually declared by this model's provider.
pub(crate) fn efforts(model: &Value) -> Vec<String> {
    if let Some(levels) = model["supportedReasoningEfforts"].as_array() {
        return levels
            .iter()
            .filter_map(|v| v["reasoningEffort"].as_str().map(str::to_owned))
            .collect();
    }
    if model["supportsEffort"] != false {
        if let Some(levels) = model["supportedEffortLevels"].as_array() {
            return levels
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
        }
    }
    if let Some(levels) = model["capabilities"]["effort"].as_object() {
        return ["low", "medium", "high", "xhigh", "max"]
            .into_iter()
            .filter(|level| {
                levels
                    .get(*level)
                    .is_some_and(|v| v == true || v["supported"] == true)
            })
            .map(str::to_owned)
            .collect();
    }
    vec![]
}

async fn acp_session(rpc: &mut Rpc, dir: &Path) -> Result<Value> {
    rpc.request("initialize", json!({"protocolVersion":1,"clientInfo":{"name":"cala","version":env!("CARGO_PKG_VERSION")},"clientCapabilities":{}})).await?;
    rpc.request("session/new", json!({"cwd":dir,"mcpServers":[]}))
        .await
}
pub(crate) async fn acp_ready(
    kind: AgentKind,
    dir: &Path,
    env: &[(String, String)],
) -> Result<bool> {
    let super::adapters::Catalog::Rpc(args) = kind.adapter().catalog else {
        unreachable!()
    };
    let args = args.iter().map(|v| v.to_string()).collect::<Vec<_>>();
    let mut rpc = Rpc::spawn(
        &kind.binary(),
        dir.to_str().context("Invalid data path")?,
        &args,
        env,
        kind,
    )?;
    match acp_session(&mut rpc, dir).await {
        Ok(_) => Ok(true),
        Err(e)
            if e.downcast_ref::<super::stdio::RpcRejected>()
                .is_some_and(|r| r.0["code"] == -32000) =>
        {
            Ok(false)
        }
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn codex_tiers_preserve_native_order_labels_and_future_options() {
        let model = json!({
            "serviceTiers":[
                {"id":"priority","name":"Fast","description":"2x speed"},
                {"id":"ultrafast","name":"Ultrafast"},
                {"id":"custom","name":"Other"}
            ],
            "additionalSpeedTiers":["fast"]
        });
        assert_eq!(json!(codex_service_tiers(&model)), model["serviceTiers"]);
        assert_eq!(
            codex_service_tiers(&json!({
                "serviceTiers":[], "additionalSpeedTiers":["fast","ultrafast"]
            })),
            vec![
                json!({"id":"fast","name":"Fast"}),
                json!({"id":"ultrafast","name":"Ultrafast"})
            ]
        );
        assert!(codex_service_tiers(&json!({"model":"gpt-6.2-sol"})).is_empty());
    }

    #[test]
    fn claude_requires_explicit_model_support() {
        assert!(claude_service_tiers(&json!({"value":"opus"})).is_empty());
        assert!(claude_service_tiers(&json!({"supportsFastMode":false})).is_empty());
        assert_eq!(
            claude_service_tiers(&json!({"supportsFastMode":true})),
            vec![json!({"id":"fast","name":"Fast"})]
        );
    }

    #[test]
    fn acp_levels_come_from_selected_model_configuration() {
        let model = json!({"value":"neon","name":"Neon"});
        let config = json!([{"category":"thought_level","currentValue":"high","options":[{"value":"low"},{"value":"high"}]}]);
        let result = acp_model(&model, &config, &json!("neon"));
        assert_eq!(result["reasoning_efforts"], json!(["low", "high"]));
        assert_eq!(result["default_reasoning_effort"], "high");
        assert_eq!(result["is_default"], true);
        assert_eq!(
            acp_model(&model, &json!([]), &Value::Null)["reasoning_efforts"],
            json!([])
        );
    }
    #[test]
    fn efforts_follow_each_models_declared_capabilities() {
        assert_eq!(
            efforts(
                &json!({"supportedReasoningEfforts":[{"reasoningEffort":"low"},{"reasoningEffort":"xhigh"}]})
            ),
            vec!["low", "xhigh"]
        );
        assert_eq!(
            efforts(&json!({"supportsEffort":true,"supportedEffortLevels":["high","max"]})),
            vec!["high", "max"]
        );
        assert!(
            efforts(&json!({"supportsEffort":false,"supportedEffortLevels":["high"]})).is_empty()
        );
        assert!(efforts(&json!({"id":"familiar-model-name"})).is_empty());
        assert_eq!(
            efforts(
                &json!({"capabilities":{"effort":{"low":{"supported":true},"max":{"supported":false}}}})
            ),
            vec!["low"]
        );
    }
}
