use anyhow::{Context, Result};
use serde_json::{json, Value};
pub(super) fn history_item(update: &Value) -> Option<(&'static str, String)> {
    match update["sessionUpdate"].as_str()?{
        "agent_message_chunk"=>Some(("assistant_delta",update["content"]["text"].as_str()?.into())),
        "tool_call"|"tool_call_update"=>Some(("tool",json!({"tool_call_id":update["toolCallId"],"title":update["title"],"status":update["status"]}).to_string())),
        _=>None
    }
}
pub fn response(method: &str, params: &Value, response: &Value) -> Result<Value> {
    if method == "acp/requestApproval" {
        anyhow::ensure!(
            response.as_object().is_some_and(|r| r.len() == 1),
            "Expected option_id or cancelled"
        );
        if response["cancelled"] == true {
            return Ok(json!({"outcome":{"outcome":"cancelled"}}));
        }
        let id = response["option_id"]
            .as_str()
            .context("Expected option_id")?;
        let options = params["options"]
            .as_array()
            .context("Missing permission options")?;
        anyhow::ensure!(
            options.iter().any(|o| o["optionId"] == id
                && matches!(o["kind"].as_str(), Some("allow_once" | "reject_once"))),
            "Choose an offered once-only option; persistent grants are unsupported"
        );
        return Ok(json!({"outcome":{"outcome":"selected","optionId":id}}));
    }
    anyhow::bail!("Unknown ACP request")
}

impl super::Agent {
    pub(super) fn acp_event(&mut self, frame: Value) -> Option<Value> {
        let params = &frame["params"];
        if params.get("sessionId").is_some_and(|id| id != &self.thread) {
            if frame.get("id").is_some() {
                return Some(
                    json!({"id":frame["id"],"method":"acp/unsupported","params":{"threadId":params["sessionId"]}}),
                );
            }
            return None;
        }
        if frame.get("id").is_some() {
            let mut params = params.clone();
            params["threadId"] = json!(self.thread);
            params["turnId"] = json!(self.turn);
            let method = if frame["method"] == "session/request_permission" {
                "acp/requestApproval"
            } else {
                "acp/unsupported"
            };
            return Some(json!({"id":frame["id"],"method":method,"params":params}));
        }
        if frame["method"] == "session/update"
            && params["update"]["sessionUpdate"] == "available_commands_update"
        {
            self.manual_compact = super::offers_compact(&params["update"]["availableCommands"]);
        }
        if params["update"]["sessionUpdate"] == "agent_message_chunk" {
            if let Some(text) = params["update"]["content"]["text"].as_str() {
                self.summary.push_str(text);
            }
        }
        Some(
            json!({"method":"acp/event","params":{"threadId":self.thread,"turnId":self.turn,"event":frame}}),
        )
    }
}
