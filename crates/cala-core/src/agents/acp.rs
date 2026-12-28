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

// For clients that delegate tool authorization to ACP, never grant a persistent rule.
pub(super) fn allow_once(params: &Value) -> Option<Value> {
    let id = params["options"]
        .as_array()?
        .iter()
        .find(|o| o["kind"] == "allow_once")?["optionId"]
        .as_str()?;
    Some(json!({"outcome":{"outcome":"selected","optionId":id}}))
}

impl super::Agent {
    // Restoring a session can also restore its old permissions. Only target known
    // permission selectors: other clients use "mode" for agents or planning.
    pub(super) async fn set_acp_permission(
        &mut self,
        result: &mut Value,
        full: bool,
        auto: bool,
    ) -> Result<()> {
        use super::AgentKind::*;
        let key = if self.kind == MiniMax {
            "permissionMode"
        } else {
            "mode"
        };
        let mode = match self.kind {
            Agy if full => return Ok(()), // selected at launch
            Muse => {
                if full {
                    "allow-all"
                } else {
                    "on-request"
                }
            }
            TraeCli if full => "bypass_permissions",
            MiniMax if full => "bypassPermissions",
            Kimi | Qwen | Qoder if full => "yolo",
            Agy | Kimi | Qwen | Qoder | TraeCli | MiniMax => {
                if auto {
                    "auto"
                } else {
                    "default"
                }
            }
            _ => return Ok(()),
        };
        fn option<'a>(r: &'a Value, key: &str) -> Option<&'a Value> {
            r["configOptions"]
                .as_array()?
                .iter()
                .find(|o| o["id"] == key)
        }
        let config = option(result, key);
        let (choices, value_key) = match config {
            Some(o) => (&o["options"], "value"),
            None => (&result["modes"]["availableModes"], "id"),
        };
        let choice = choices.as_array().and_then(|items| {
            items.iter().find(|item| {
                item[value_key] == mode
                    || match self.kind {
                        Muse => item["name"] == if full { "Allow all" } else { "Ask on request" },
                        Qoder if full => matches!(
                            item[value_key].as_str(),
                            Some("bypassPermissions" | "bypass_permissions")
                        ),
                        _ => false,
                    }
            })
        });
        let mode = choice.and_then(|c| c[value_key].as_str()).unwrap_or(mode);
        if let Some(o) = config {
            if o["currentValue"] == mode {
                return Ok(());
            }
            let updated = self
                .rpc
                .request(
                    "session/set_config_option",
                    json!({"sessionId":self.thread,"configId":key,"value":mode}),
                )
                .await?;
            anyhow::ensure!(
                option(&updated, key).is_some_and(|o| o["currentValue"] == mode),
                "{:?} did not confirm {mode} mode",
                self.kind
            );
            *result = updated;
        } else if self.kind != MiniMax && !result["modes"].is_null() {
            if result["modes"]["currentModeId"] == mode {
                return Ok(());
            }
            anyhow::ensure!(
                choice.is_some(),
                "{:?} does not offer {mode} mode",
                self.kind
            );
            self.rpc
                .request(
                    "session/set_mode",
                    json!({"sessionId":self.thread,"modeId":mode}),
                )
                .await?;
        } else {
            anyhow::ensure!(!auto && !full, "{:?} does not offer {mode} mode", self.kind);
        }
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

#[test]
fn full_access_only_selects_a_one_time_grant() {
    let mut params = json!({"options":[{"kind":"allow_always","optionId":"persist"},{"kind":"reject_once","optionId":"reject"}]});
    assert!(allow_once(&params).is_none());
    params["options"]
        .as_array_mut()
        .unwrap()
        .push(json!({"kind":"allow_once","optionId":"once-42"}));
    assert_eq!(
        allow_once(&params).unwrap(),
        response(
            "acp/requestApproval",
            &params,
            &json!({"option_id":"once-42"})
        )
        .unwrap()
    );
}
