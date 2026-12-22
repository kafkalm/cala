use anyhow::{Context, Result};
use serde_json::{json, Value};
fn message_text(update: &Value) -> Option<&str> {
    if update["_meta"]["pi"]["notice"] == "auto_retry" {
        return None;
    }
    update["content"]["text"].as_str()
}
pub(super) fn history_item(update: &Value) -> Option<(&'static str, String)> {
    match update["sessionUpdate"].as_str()?{
        "agent_message_chunk"=>Some(("assistant_delta",message_text(update)?.into())),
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
            options.iter().any(|o| o["optionId"] == id),
            "Choose an option offered by the agent"
        );
        return Ok(json!({"outcome":{"outcome":"selected","optionId":id}}));
    }
    anyhow::bail!("Unknown ACP request")
}

impl super::Agent {
    // Resuming an ACP session can restore its previous approval mode.
    pub(super) async fn set_agy_mode(&mut self, result: &mut Value, mode: &str) -> Result<()> {
        fn current(result: &Value) -> Option<&str> {
            result["configOptions"]
                .as_array()?
                .iter()
                .find(|item| item["id"] == "mode")?["currentValue"]
                .as_str()
        }
        match current(result) {
            Some(active) if active == mode => return Ok(()),
            None if mode == "default" && result["modes"].is_null() => return Ok(()),
            None if result["modes"]["currentModeId"] == mode => return Ok(()),
            None if result["modes"]["availableModes"]
                .as_array()
                .is_some_and(|items| items.iter().any(|item| item["id"] == mode)) =>
            {
                self.rpc
                    .request(
                        "session/set_mode",
                        json!({"sessionId":self.thread,"modeId":mode}),
                    )
                    .await?;
                return Ok(());
            }
            None => anyhow::bail!("Antigravity does not offer {mode} approval mode"),
            _ => {}
        }
        *result = self
            .rpc
            .request(
                "session/set_config_option",
                json!({"sessionId":self.thread,"configId":"mode","value":mode}),
            )
            .await?;
        anyhow::ensure!(
            current(result) == Some(mode),
            "Antigravity did not confirm {mode} mode"
        );
        Ok(())
    }

    pub(super) fn acp_event(&mut self, mut frame: Value) -> Option<Value> {
        if let Some(api) = &self.api_model {
            if frame["params"]["update"]["sessionUpdate"] == "config_option_update" {
                api.normalize(&mut frame["params"]["update"]["configOptions"]);
            }
        }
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
        let update = &params["update"];
        if self.kind == super::AgentKind::Pi && update["sessionUpdate"] == "tool_call" {
            // Pi emits progress messages before tools. Only the last reply is the answer.
            self.summary.clear();
        } else if update["sessionUpdate"] == "agent_message_chunk" {
            if let Some(text) = message_text(update) {
                self.summary.push_str(text);
            }
        }
        Some(
            json!({"method":"acp/event","params":{"threadId":self.thread,"turnId":self.turn,"event":frame}}),
        )
    }
}

#[test]
fn pi_retry_notices_are_not_assistant_history() {
    let mut update = json!({"sessionUpdate":"agent_message_chunk","content":{"text":"Retrying"}});
    assert_eq!(
        history_item(&update),
        Some(("assistant_delta", "Retrying".into()))
    );
    update["_meta"] = json!({"pi":{"notice":"auto_retry"}});
    assert_eq!(history_item(&update), None);
}
