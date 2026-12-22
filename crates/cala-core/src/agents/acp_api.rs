//! A single API route in the process-local Pi or DSH profile. ACP selectors
//! are private to that process; Cala catalogs and session history use wire IDs.
use super::AgentKind;
use crate::model_providers::{Service, Wire};
use serde_json::{json, Value};

const PROVIDER: &str = "cala-api";

#[derive(PartialEq)]
pub(super) struct ApiModel {
    model: String,
    pub selector: String,
    pub config: Value,
}

impl ApiModel {
    pub fn new(kind: AgentKind, service: &Service, model: &str, effort: Option<&str>) -> Self {
        let api = match service.wire() {
            Wire::Responses => "openai-responses",
            Wire::Messages => "anthropic-messages",
            Wire::Chat => "openai-completions",
        };
        let mut entry = json!({"id":model});
        let (selector, route) = match kind {
            AgentKind::Pi => {
                if let Some(level) = effort {
                    entry["reasoning"] = true.into();
                    entry["thinkingLevelMap"] = json!({(level):level});
                }
                let route = json!({"api":api, "baseUrl":service.base, "apiKey":"$CALA_MODEL_API_KEY", "models":[entry]});
                (format!("{PROVIDER}/{model}"), route)
            }
            AgentKind::Dsh => {
                if let Some(level) = effort {
                    entry["reasoningEfforts"] = json!({(level):level});
                }
                let route = json!({"api":api, "baseURL":service.base, "apiKeyEnv":"CALA_MODEL_API_KEY", "models":[entry]});
                (json!([PROVIDER, model]).to_string(), route)
            }
            _ => unreachable!("no API profile for this agent"),
        };
        Self {
            model: model.into(),
            selector,
            config: json!({"providers":{(PROVIDER):route}}),
        }
    }

    pub fn dsh_patch(&self) -> [Value; 2] {
        [
            json!({"id":"llm-pi-ai","config":self.config}),
            json!({"id":"acp","config":{"provider":PROVIDER,"model":self.model}}),
        ]
    }

    pub fn normalize(&self, options: &mut Value) {
        for option in options.as_array_mut().into_iter().flatten() {
            if option["category"] == "model" && option["currentValue"] == self.selector {
                option["currentValue"] = json!(self.model);
            }
        }
    }
}
