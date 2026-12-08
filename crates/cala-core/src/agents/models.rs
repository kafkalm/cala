use super::{
    stdio::{Protocol, Rpc},
    AgentKind,
};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::{collections::HashSet, path::Path};

pub(crate) async fn list_with_env(
    provider: AgentKind,
    codex: &str,
    dir: &Path,
    env: &[(String, String)],
    subscription_only: bool,
) -> Result<Value> {
    let unsupported = || json!({"agent":provider.name(),"status":"unsupported","models":[]});
    let (bin, args, protocol) = match provider {
        AgentKind::Codex => (
            codex.to_owned(),
            vec!["app-server", "--listen", "stdio://"],
            Protocol::Codex,
        ),
        AgentKind::Claude => (
            std::env::var("CALA_CLAUDE_BIN").unwrap_or_else(|_| "claude".into()),
            vec![
                "--print",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--verbose",
            ],
            Protocol::Claude,
        ),
        AgentKind::Agy => (
            std::env::var("CALA_AGY_BIN").unwrap_or_else(|_| "agy".into()),
            vec!["acp"],
            Protocol::Acp,
        ),
        AgentKind::Pi => (
            std::env::var("CALA_PI_BIN").unwrap_or_else(|_| "openma-pi-acp".into()),
            vec![],
            Protocol::Acp,
        ),
        AgentKind::Dsh => (
            std::env::var("CALA_DSH_BIN").unwrap_or_else(|_| "dsh".into()),
            vec!["--profile", "acp"],
            Protocol::Acp,
        ),
        _ => return Ok(unsupported()),
    };
    let bin = super::install::binary(provider, &bin);
    let mut args = args.into_iter().map(String::from).collect::<Vec<_>>();
    if provider == AgentKind::Codex && env.iter().any(|(key, _)| key == "CODEX_HOME") {
        args.extend(["-c".into(), "cli_auth_credentials_store=\"file\"".into()]);
    }
    if subscription_only && provider == AgentKind::Codex {
        args.extend(["-c".into(), "model_provider=\"openai\"".into()]);
    }
    let mut rpc = Rpc::spawn(
        &bin,
        dir.to_str().context("Invalid data path")?,
        &args,
        env,
        protocol,
    )?;
    let mut models = Vec::new();
    if provider == AgentKind::Codex {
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
                models.push(json!({"id":id,"name":model["displayName"].as_str().unwrap_or(id),"resolved_model":model["resolvedModel"],"reasoning_efforts":efforts(model),"default_reasoning_effort":model["defaultReasoningEffort"],"is_default":model["isDefault"]}));
            }
            let Some(next) = page["nextCursor"].as_str() else {
                break;
            };
            ensure!(seen.insert(next.to_owned()), "Repeated model cursor");
            cursor = Some(next.to_owned());
        }
    } else if protocol == Protocol::Acp {
        rpc.request("initialize", json!({"protocolVersion":1,"clientInfo":{"name":"cala","version":env!("CARGO_PKG_VERSION")},"clientCapabilities":{}})).await?;
        let session = rpc
            .request("session/new", json!({"cwd":dir,"mcpServers":[]}))
            .await?;
        let options = session["configOptions"]
            .as_array()
            .context("Missing ACP configuration")?;
        let model_option = options
            .iter()
            .find(|o| o["category"] == "model")
            .context("Missing ACP model option")?;
        let entries = model_option["options"]
            .as_array()
            .context("Missing ACP models")?;
        for entry in entries.iter().flat_map(|entry| {
            entry["options"]
                .as_array()
                .map_or_else(|| vec![entry], |group| group.iter().collect())
        }) {
            let id = entry["value"].as_str().context("Missing ACP model ID")?;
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
            models.push(json!({"id":id,"name":model["displayName"].as_str().unwrap_or(id),"resolved_model":model["resolvedModel"],"reasoning_efforts":efforts(model),"default_reasoning_effort":model["defaultReasoningEffort"],"is_default":id=="default"}));
        }
    }
    Ok(json!({"agent":provider.name(),"status":"available","models":models}))
}

fn acp_model(entry: &Value, options: &Value, default: &Value) -> Value {
    let thinking = options
        .as_array()
        .and_then(|items| items.iter().find(|o| o["category"] == "thought_level"));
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

#[cfg(test)]
mod tests {
    use super::*;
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
