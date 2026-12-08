use super::AgentKind;
use anyhow::Result;
use serde_json::{json, Value};

pub(crate) fn configure(
    kind: AgentKind,
    files: &tempfile::TempDir,
    api: &str,
    base: &str,
    capability: &str,
    models: &[Value],
    selected: &str,
) -> Result<Vec<(String, String)>> {
    if kind == AgentKind::Codex {
        return Ok(vec![
            ("CALA_CODEX_GATEWAY_URL".into(), base.into()),
            ("CALA_MODEL_API_KEY".into(), capability.into()),
        ]);
    }
    if kind == AgentKind::OpenCode {
        let catalog: serde_json::Map<_, _> = models
            .iter()
            .filter_map(|m| Some((m["id"].as_str()?.into(), json!({"name":m["name"]}))))
            .collect();
        let npm = if api == "openai-responses" {
            "@ai-sdk/openai"
        } else {
            "@ai-sdk/openai-compatible"
        };
        return Ok(vec![("OPENCODE_CONFIG_CONTENT".into(),json!({"model":format!("cala/{selected}"),"provider":{"cala":{"npm":npm,"name":"Cala","options":{"baseURL":base,"apiKey":capability},"models":catalog}}}).to_string())]);
    }
    if kind == AgentKind::Claude {
        return Ok([
            ("ANTHROPIC_BASE_URL", base),
            ("ANTHROPIC_AUTH_TOKEN", capability),
            ("ANTHROPIC_API_KEY", ""),
            ("CLAUDE_CODE_OAUTH_TOKEN", ""),
            ("CLAUDE_CODE_USE_BEDROCK", "0"),
            ("CLAUDE_CODE_USE_VERTEX", "0"),
            ("CLAUDE_CODE_USE_FOUNDRY", "0"),
            ("ANTHROPIC_MODEL", selected),
            ("ANTHROPIC_DEFAULT_OPUS_MODEL", selected),
            ("ANTHROPIC_DEFAULT_SONNET_MODEL", selected),
            ("ANTHROPIC_DEFAULT_HAIKU_MODEL", selected),
        ]
        .into_iter()
        .map(|(k, v)| (k.into(), v.into()))
        .collect());
    }
    Ok(if kind == AgentKind::Dsh {
        let patch = files.path().join("gateway.yaml");
        std::fs::write(&patch,json!([{"id":"llm-pi-ai","config":{"providers":{"cala":{"displayName":"Cala","apiKeyEnv":"CALA_GATEWAY_TOKEN","api":api,"baseURL":base,"models":models.iter().map(|m|json!({"id":m["id"],"name":m["name"]})).collect::<Vec<_>>()}}}},{"id":"agent-default-model","config":{"provider":"cala","model":selected}}]).to_string())?;
        vec![
            (
                "CALA_DSH_PATCH".into(),
                patch.to_string_lossy().into_owned(),
            ),
            ("CALA_GATEWAY_TOKEN".into(), capability.to_owned()),
        ]
    } else {
        let configs: Vec<Value> = models.iter().map(|m| {
            let efforts = m["reasoning_efforts"].as_array();
            let levels: serde_json::Map<String, Value> = ["off", "minimal", "low", "medium", "high", "xhigh", "max"].into_iter().map(|level| {
                let wire = if level == "off" { "none" } else { level };
                (level.into(), if efforts.is_some_and(|items| items.iter().any(|e| e == wire)) { json!(wire) } else { Value::Null })
            }).collect();
            json!({"id":m["id"],"name":m["name"],"reasoning":true,"input":["text","image"],"thinkingLevelMap":levels})
        }).collect();
        std::fs::write(files.path().join("models.json"), json!({"providers":{"cala":{"api":api,"baseUrl":base,"apiKey":capability,"models":configs}}}).to_string())?;
        std::fs::write(files.path().join("pi.mjs"), include_str!("pi_gateway.mjs"))?;
        vec![
            (
                "CALA_PI_GATEWAY_DIR".into(),
                files.path().to_string_lossy().into_owned(),
            ),
            ("PI_ACP_MODEL".into(), format!("cala/{selected}")),
        ]
    })
}
