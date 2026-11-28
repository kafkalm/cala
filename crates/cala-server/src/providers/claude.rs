use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
pub fn response(method: &str, params: &Value, response: &Value) -> Result<Value> {
    if method == "claude/requestApproval" {
        anyhow::ensure!(
            response.as_object().is_some_and(|r| r.len() == 1),
            "Expected one decision"
        );
        return match response["decision"].as_str() {
            Some("accept") => Ok(json!({"behavior":"allow","updatedInput":params["input"]})),
            Some("decline" | "cancel") => Ok(
                json!({"behavior":"deny","message":"User declined","interrupt":response["decision"]=="cancel"}),
            ),
            _ => bail!("Expected accept, decline, or cancel"),
        };
    }
    if method == "claude/question" {
        let answers = response["answers"]
            .as_object()
            .context("Expected answers keyed by question text")?;
        let questions = params["input"]["questions"]
            .as_array()
            .context("Missing questions")?;
        anyhow::ensure!(
            response.as_object().is_some_and(|r| r.len() == 1) && answers.len() == questions.len(),
            "Answer every question exactly once"
        );
        for q in questions {
            anyhow::ensure!(
                q["question"]
                    .as_str()
                    .and_then(|id| answers.get(id))
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.trim().is_empty()),
                "Missing question answer"
            );
        }
        let mut input = params["input"].clone();
        input["answers"] = json!(answers);
        return Ok(json!({"behavior":"allow","updatedInput":input}));
    }
    bail!("Unknown Claude request")
}

impl super::Agent {
    pub(super) fn claude_event(&mut self, frame: Value) -> Result<Value> {
        if let Some(id) = frame["session_id"].as_str() {
            anyhow::ensure!(id == self.thread, "Claude changed the session ID");
        }
        match frame["type"].as_str() {
            Some("control_request") => {
                let req = &frame["request"];
                let method = if req["subtype"] != "can_use_tool" {
                    "claude/unsupported"
                } else if req["tool_name"] == "AskUserQuestion" {
                    "claude/question"
                } else {
                    "claude/requestApproval"
                };
                let mut params = req.clone();
                params["threadId"] = json!(self.thread);
                params["turnId"] = json!(self.turn);
                return Ok(json!({"id":frame["request_id"],"method":method,"params":params}));
            }
            Some("control_cancel_request") => {
                return Ok(
                    json!({"method":"serverRequest/resolved","params":{"threadId":self.thread,"requestId":frame["request_id"]}}),
                )
            }
            Some("result") if self.turn.is_some() && frame["parent_tool_use_id"].is_null() => {
                let status = if self.interrupted {
                    "interrupted"
                } else if frame["is_error"] == true || frame["subtype"] != "success" {
                    "failed"
                } else {
                    "completed"
                };
                if let Some(text) = frame["result"].as_str() {
                    self.summary = text.into();
                }
                return Ok(self.completed(status, frame));
            }
            Some("assistant") if frame["parent_tool_use_id"].is_null() => {
                if let Some(content) = frame["message"]["content"].as_array() {
                    self.summary = content
                        .iter()
                        .filter_map(|c| c["text"].as_str())
                        .collect::<Vec<_>>()
                        .join("\n");
                }
            }
            _ => {}
        }
        Ok(
            json!({"method":"claude/event","params":{"threadId":self.thread,"turnId":self.turn,"event":frame}}),
        )
    }
}
