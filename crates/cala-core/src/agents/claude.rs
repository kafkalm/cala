use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
/// Both counters describe the main query's SDK result, including all of its model calls.
pub(crate) fn model_api_sample(result: &Value) -> Option<super::ModelApiUsage> {
    if result["type"] != "result"
        || result["subtype"] != "success"
        || result["is_error"] == true
        || !result["parent_tool_use_id"].is_null()
        || !result["agent_id"].is_null()
    {
        return None;
    }
    let duration_ms = result["duration_api_ms"].as_u64().filter(|&n| n > 0)?;
    Some(super::ModelApiUsage {
        output_tokens: result["usage"]["output_tokens"].as_u64()?,
        duration_ms,
    })
}

pub(super) fn history_item(event: &Value) -> Option<(&'static str, String)> {
    let blocks = event["message"]["content"].as_array();
    match event["type"].as_str()? {
        "assistant" => {
            let text = blocks?
                .iter()
                .filter_map(|b| match b["type"].as_str()? {
                    "text" => Some(b["text"].as_str()?.to_owned()),
                    "tool_use" => Some(format!(
                        "Called {} ({})",
                        b["name"].as_str()?,
                        b["id"].as_str()?
                    )),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n");
            Some(("assistant", text))
        }
        "user" => {
            let results = blocks?
                .iter()
                .filter(|b| b["type"] == "tool_result")
                .map(|b| {
                    let value = &b["content"];
                    let text = value.as_str().map(str::to_owned).unwrap_or_else(|| {
                        value
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|v| v["text"].as_str())
                            .collect::<Vec<_>>()
                            .join("\n")
                    });
                    json!({"id":b["tool_use_id"],"is_error":b["is_error"],"text":text}).to_string()
                })
                .collect::<Vec<_>>();
            (!results.is_empty()).then(|| ("tool", results.join("\n")))
        }
        "stream_event" if event["event"]["delta"]["type"] == "text_delta" => Some((
            "assistant_delta",
            event["event"]["delta"]["text"].as_str()?.into(),
        )),
        _ => None,
    }
}
pub fn response(method: &str, params: &Value, response: &Value) -> Result<Value> {
    if method == "claude/requestApproval" {
        anyhow::ensure!(
            super::interaction::actions(method, params)
                .iter()
                .any(|(_, value)| value == response),
            "Decision was not offered for this request"
        );
        return match response["decision"].as_str() {
            Some("accept") => {
                let mut result = json!({"behavior":"allow","updatedInput":params["input"]});
                if let Some(updates) = response.get("updatedPermissions") {
                    result["updatedPermissions"] = updates.clone();
                }
                Ok(result)
            }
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
                    .is_some_and(|v| v.as_str().is_some_and(|s| !s.trim().is_empty())
                        || (q["multiSelect"] == true
                            && v.as_array().is_some_and(|xs| !xs.is_empty()
                                && xs
                                    .iter()
                                    .all(|x| x.as_str().is_some_and(|s| !s.trim().is_empty()))))),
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
