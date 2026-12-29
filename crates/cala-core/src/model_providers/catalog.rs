//! API catalogs vary from bare IDs to per-model protocol and tool declarations.
//! A missing declaration is not a denial: private gateways often only return IDs.
use super::Wire;
use crate::agents::{models::efforts, AgentKind};
use serde_json::{json, Value};

fn supports_text(modalities: &Value) -> bool {
    modalities
        .as_array()
        .is_none_or(|items| items.iter().any(|v| v == "text" || v["type"] == "text"))
}

fn supports_endpoint(row: &Value, wire: Wire) -> bool {
    let capability = match wire {
        Wire::Responses => &row["capabilities"]["responses"],
        Wire::Messages => &row["capabilities"]["messages"],
        Wire::Chat => &row["capabilities"]["chat_completions"],
    };
    if capability == false || capability["supported"] == false {
        return false;
    }
    let Some(endpoints) = row["supported_endpoints"]
        .as_array()
        .or_else(|| row["supported_endpoint_types"].as_array())
    else {
        return true;
    };
    endpoints.iter().filter_map(Value::as_str).any(|endpoint| {
        let endpoint = endpoint.trim_end_matches('/');
        let name = endpoint.rsplit('/').next().unwrap_or_default();
        match wire {
            Wire::Responses => {
                matches!(name, "responses" | "openai-responses" | "openai-response")
            }
            Wire::Messages => matches!(name, "messages" | "anthropic" | "anthropic-messages"),
            Wire::Chat => {
                endpoint == "chat/completions"
                    || endpoint.ends_with("/chat/completions")
                    || matches!(
                        name,
                        "chat-completions"
                            | "openai-completions"
                            | "chat_completions"
                            | "openai-chat-completions"
                    )
            }
        }
    })
}

fn supports_tools(row: &Value) -> Option<bool> {
    let caps = &row["capabilities"];
    let mut declared = None;
    for flag in [
        &row["supports_tools"],
        &row["supports_tool_calling"],
        &row["supports_function_calling"],
        &caps["tools"],
        &caps["tool_calling"],
        &caps["function_calling"],
    ] {
        match flag.as_bool().or_else(|| flag["supported"].as_bool()) {
            Some(false) => return Some(false),
            Some(true) => declared = Some(true),
            None => {}
        }
    }
    if let Some(params) = row["supported_parameters"].as_array() {
        return Some(params.iter().any(|p| p == "tools"));
    }
    declared
}

// Only use ID hints for catalogs without a tool declaration.
fn non_agent_id(id: &str) -> bool {
    let name = id.rsplit('/').next().unwrap_or(id).to_ascii_lowercase();
    name.split(['-', '_', ':', '.']).any(|s| {
        matches!(
            s,
            "embed"
                | "embedding"
                | "embeddings"
                | "rerank"
                | "reranker"
                | "moderation"
                | "whisper"
                | "tts"
                | "transcribe"
                | "realtime"
                | "audio"
                | "sora"
                | "veo"
        )
    }) || name.starts_with("gpt-image")
        || name.starts_with("dall-e")
        || name.starts_with("chatgpt-image")
        || name.ends_with("-image")
        || name.contains("-image-preview")
        || name.starts_with("text-to-image")
        || name.starts_with("text-to-video")
        || name.starts_with("stable-diffusion")
        || matches!(
            name.as_str(),
            "babbage-002" | "davinci-002" | "gpt-3.5-turbo-instruct" | "gpt-3.5-turbo" | "gpt-4"
        )
}

pub(super) fn entry(row: &Value, id: &str, agent: AgentKind, wire: Wire) -> Option<Value> {
    if id.trim().is_empty() || !supports_endpoint(row, wire) || row["available"] == false {
        return None;
    }
    for key in ["input_modalities", "output_modalities"] {
        if !supports_text(&row[key]) || !supports_text(&row["architecture"][key]) {
            return None;
        }
    }
    if let Some((input, output)) = row["architecture"]["modality"]
        .as_str()
        .and_then(|s| s.split_once("->"))
    {
        if [input, output]
            .iter()
            .any(|m| !m.split('+').any(|kind| kind == "text"))
        {
            return None;
        }
    }
    if !supports_tools(row).unwrap_or_else(|| !non_agent_id(id)) {
        return None;
    }

    let mut levels = if let Some(supported) = row["reasoning"]["supported_efforts"]
        .as_array()
        .or_else(|| row["reasoning_efforts"].as_array())
    {
        supported
            .iter()
            .filter_map(Value::as_str)
            .filter(|level| !level.is_empty())
            .map(String::from)
            .collect()
    } else {
        efforts(row)
    };
    if row["capabilities"]["effort"]["supported"] == false || row["supportsEffort"] == false {
        levels.clear();
    }
    if agent == AgentKind::Claude {
        levels.retain(|v| matches!(v.as_str(), "low" | "medium" | "high" | "xhigh" | "max"));
    }
    if matches!(agent, AgentKind::Pi | AgentKind::Dsh) {
        levels.retain(|v| {
            matches!(
                v.as_str(),
                "minimal" | "low" | "medium" | "high" | "xhigh" | "max"
            )
        });
    }
    let mut entry = json!({
        "id": id,
        "name": row["name"].as_str().or(row["display_name"].as_str()).unwrap_or(id),
        "reasoning_efforts": levels,
    });
    if let Some(window) = ["context_length", "context_window"]
        .iter()
        .find_map(|key| row[*key].as_i64().filter(|n| *n > 0))
    {
        entry["context_window"] = window.into();
    }
    // An input-only budget is already usable, so keep it separate from total context.
    if let Some(input) = row["max_input_tokens"].as_i64().filter(|n| *n > 0) {
        entry["max_input_tokens"] = input.into();
    }
    if agent == AgentKind::Codex {
        if let Some(limit) = row["auto_compact_token_limit"].as_i64().filter(|n| *n > 0) {
            entry["auto_compact_token_limit"] = limit.into();
        }
        if let Some(percent) = row["effective_context_window_percent"]
            .as_u64()
            .filter(|p| (1..=100).contains(p))
        {
            entry["effective_context_window_percent"] = percent.into();
        }
        if let Some(search) = row["supports_search_tool"].as_bool() {
            entry["supports_search_tool"] = search.into();
        }
        if let Some(inputs) = row["input_modalities"]
            .as_array()
            .or_else(|| row["architecture"]["input_modalities"].as_array())
        {
            let image = inputs.iter().any(|v| v == "image" || v["type"] == "image");
            entry["input_modalities"] = if image {
                json!(["text", "image"])
            } else {
                json!(["text"])
            };
        }
    }
    Some(entry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::AgentKind::{Claude, Codex};

    #[test]
    fn codex_keeps_total_input_and_compaction_independent() {
        let metadata = json!({"context_window":1050000,"max_input_tokens":922000,
            "auto_compact_token_limit":800000,"effective_context_window_percent":95});
        let model = entry(&metadata, "alias", Codex, Wire::Responses).unwrap();
        for (key, value) in metadata.as_object().unwrap() {
            assert_eq!(&model[key], value);
        }
        let input = entry(
            &json!({"max_input_tokens":128000}),
            "alias",
            Codex,
            Wire::Responses,
        )
        .unwrap();
        assert!(input.get("context_window").is_none());
        assert_eq!(input["max_input_tokens"], 128000);
    }

    #[test]
    fn missing_metadata_keeps_gateway_aliases_but_filters_non_agent_models() {
        for id in [
            "private-deployment",
            "anthropic/claude-sonnet-4.6",
            "vision-chat",
            "openai/gpt-4o",
        ] {
            assert!(
                entry(&json!({}), id, Codex, Wire::Responses).is_some(),
                "{id}"
            );
        }
        for id in [
            "gpt-image-1",
            "dall-e-3",
            "text-embedding-3-large",
            "vendor/bge-reranker-v2",
            "whisper-1",
            "tts-1",
            "omni-moderation-latest",
            "gpt-4o-realtime-preview",
            "sora-2",
        ] {
            assert!(
                entry(&json!({}), id, Codex, Wire::Responses).is_none(),
                "{id}"
            );
        }
    }

    #[test]
    fn explicit_capabilities_take_precedence_over_names() {
        for model in [
            json!({"available":false}),
            json!({"architecture":{"input_modalities":["audio"]}}),
            json!({"architecture":{"modality":"text->image"}}),
            json!({"capabilities":{"messages":{"supported":false}}}),
            json!({"output_modalities":["image"],"supported_parameters":["tools"]}),
            json!({"supported_parameters":["temperature"]}),
            json!({"capabilities":{"tool_calling":{"supported":false}}}),
            json!({"supports_function_calling":false}),
        ] {
            assert!(
                entry(&model, "chat", Claude, Wire::Messages).is_none(),
                "{model}"
            );
        }
        let multi = json!({"input_modalities":["image","text"],"output_modalities":["text"],"supports_tools":true});
        assert!(entry(&multi, "private/audio-chat", Codex, Wire::Responses).is_some());
    }

    #[tokio::test]
    async fn openrouter_requests_user_catalog_for_each_harness() {
        use crate::model_providers::Service;
        use axum::{extract::Query, http::HeaderMap, routing::get, Json, Router};
        use std::collections::HashMap;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/api/v1", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let router=Router::new().route("/api/v1/models/user", get(|headers: HeaderMap, Query(q): Query<HashMap<String,String>>| async move {
                assert_eq!(headers["authorization"], "Bearer test-key");
                Json(json!({"data":[
                    {"id":"anthropic/claude-sonnet-4.6", "name":q.get("client").map(String::as_str).unwrap_or("chat"),
                     "architecture":{"input_modalities":["text","image"],"output_modalities":["text"]},
                     "context_length":1048576,"supported_parameters":["tools","reasoning"],"reasoning":{"supported_efforts":["high","low","minimal"]}},
                    {"id":"text-only", "supported_parameters":["temperature"]}
                ]}))
            }));
            axum::serve(listener, router).await.unwrap();
        });
        let dir = tempfile::tempdir().unwrap();
        let db = crate::sqlite::Db::open(&dir.path().join("db"), dir.path()).unwrap();
        for (agent, client, levels) in [
            (Codex, "codex", json!(["high", "low", "minimal"])),
            (Claude, "claude_code", json!(["high", "low"])),
            (AgentKind::Pi, "chat", json!(["high", "low", "minimal"])),
            (AgentKind::Dsh, "chat", json!(["high", "low", "minimal"])),
        ] {
            let service = Service {
                id: "router".into(),
                agent,
                adapter: "openrouter".into(),
                base: base.clone(),
                key: "test-key".into(),
            };
            let result = service.models(&db).await.unwrap();
            let mut expected = json!({"id":"anthropic/claude-sonnet-4.6","name":client,"reasoning_efforts":levels});
            expected["context_window"] = json!(1048576);
            if agent == Codex {
                expected["input_modalities"] = json!(["text", "image"]);
            }
            assert_eq!(result["models"], json!([expected]));
        }
        server.abort();
    }
}
