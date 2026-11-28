//! Provider-specific wire protocols. The session runner consumes common lifecycle frames.
use crate::rpc::{Protocol, Rpc, RpcRejected};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::collections::VecDeque;
use tokio::sync::oneshot;
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Provider {
    Codex,
    Claude,
    OpenCode,
    Gemini,
}
impl Provider {
    pub fn parse(name: &str) -> Result<Self> {
        match name {
            "codex" => Ok(Self::Codex),
            "claude" => Ok(Self::Claude),
            "opencode" => Ok(Self::OpenCode),
            "gemini" => Ok(Self::Gemini),
            _ => bail!("Unknown provider; choose codex, claude, opencode, or gemini"),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::OpenCode => "opencode",
            Self::Gemini => "gemini",
        }
    }
    pub fn default_mode(self) -> &'static str {
        if self == Self::Codex {
            "read-only"
        } else {
            "supervised"
        }
    }
    pub fn capabilities(self) -> Value {
        json!({"steer":self==Self::Codex,"interrupt":true,"approvals":true,"user_questions":matches!(self,Self::Codex|Self::Claude),"resume":if matches!(self,Self::OpenCode|Self::Gemini){"negotiated"}else{"supported"},"os_sandbox":self==Self::Codex})
    }
    fn protocol(self) -> Protocol {
        match self {
            Self::Codex => Protocol::Codex,
            Self::Claude => Protocol::Claude,
            _ => Protocol::Acp,
        }
    }
}
pub struct Agent {
    pub kind: Provider,
    rpc: Rpc,
    thread: String,
    turn: Option<String>,
    cwd: String,
    load_session: bool,
    prompt: Option<oneshot::Receiver<Value>>,
    queue: VecDeque<Value>,
    summary: String,
    interrupted: bool,
}
impl Agent {
    pub fn spawn(
        kind: Provider,
        codex_binary: &str,
        cwd: &str,
        saved: Option<&str>,
    ) -> Result<Self> {
        let binary = if kind == Provider::Codex {
            codex_binary.into()
        } else {
            std::env::var(format!("CALA_{}_BIN", kind.name().to_uppercase()))
                .unwrap_or_else(|_| kind.name().into())
        };
        let thread = saved
            .map(str::to_owned)
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let mut env = vec![];
        let args: Vec<String> = match kind {
            Provider::Codex => vec!["app-server".into(), "--listen".into(), "stdio://".into()],
            Provider::Claude => {
                let mut args = vec![
                    "--print",
                    "--input-format",
                    "stream-json",
                    "--output-format",
                    "stream-json",
                    "--verbose",
                    "--include-partial-messages",
                    "--permission-mode",
                    "default",
                    "--permission-prompt-tool",
                    "stdio",
                ]
                .into_iter()
                .map(String::from)
                .collect::<Vec<_>>();
                args.push(format!(
                    "--{}={thread}",
                    if saved.is_some() {
                        "resume"
                    } else {
                        "session-id"
                    }
                ));
                args
            }
            Provider::OpenCode => {
                // Native permission rules, not host-side auto-approval. No changes to user config files.
                env.push((
                    "OPENCODE_CONFIG_CONTENT".into(),
                    json!({"permission":"ask"}).to_string(),
                ));
                vec!["acp".into()]
            }
            Provider::Gemini => vec![
                "--experimental-acp".into(),
                "--approval-mode".into(),
                "default".into(),
            ],
        };
        let rpc = Rpc::spawn(&binary, cwd, &args, &env, kind.protocol())?;
        Ok(Self {
            kind,
            rpc,
            thread,
            turn: None,
            cwd: cwd.into(),
            load_session: false,
            prompt: None,
            queue: VecDeque::new(),
            summary: String::new(),
            interrupted: false,
        })
    }
    pub fn capabilities(&self) -> Value {
        let mut value = self.kind.capabilities();
        if self.kind.protocol() == Protocol::Acp {
            value["resume"] = json!(if self.load_session {
                "supported"
            } else {
                "unsupported"
            });
        }
        value
    }
    pub async fn request(&mut self, method: &str, params: Value) -> Result<Value> {
        if self.kind == Provider::Codex {
            return self.rpc.request(method, params).await;
        }
        let acp = self.kind.protocol() == Protocol::Acp;
        match method {
            "initialize"=> {
                let result=if acp {self.rpc.request("initialize",json!({"protocolVersion":1,"clientInfo":{"name":"cala","version":env!("CARGO_PKG_VERSION")},"clientCapabilities":{"fs":{"readTextFile":false,"writeTextFile":false},"terminal":false}})).await?} else {self.rpc.request("initialize",json!({"hooks":null})).await?};
                if acp {anyhow::ensure!(result["protocolVersion"]==1,"Agent does not support ACP v1");self.load_session=result["agentCapabilities"]["loadSession"]==true;}
                Ok(result)
            },
            "thread/start"|"thread/resume"=> {
                if acp {
                    let resume=method=="thread/resume";
                    if resume && !self.load_session {bail!("Agent did not advertise session/load; refusing to replace conversation history");}
                    let mut payload=json!({"cwd":self.cwd,"mcpServers":[]});
                    if resume {payload["sessionId"]=params["threadId"].clone();}
                    let result=self.rpc.request(if resume {"session/load"}else{"session/new"},payload).await?;
                    self.thread=if resume {params["threadId"].as_str().context("Missing saved session")?.into()}else{result["sessionId"].as_str().context("Missing ACP session ID")?.into()};
                }
                Ok(json!({"thread":{"id":self.thread}}))
            },
            "turn/start"=> {
                let turn=Uuid::new_v4().to_string();
                self.turn=Some(turn.clone());self.summary.clear();self.interrupted=false;
                let text=params["input"][0]["text"].as_str().context("Expected prompt text")?;
                if acp {
                    // ACP's prompt RPC ends at turn completion, not prompt acceptance. Keep reading
                    // events and permissions while its response is outstanding.
                    self.prompt=Some(self.rpc.begin("session/prompt",json!({"sessionId":self.thread,"prompt":[{"type":"text","text":text}]})).await?);
                } else {
                    self.rpc.send(json!({"type":"user","session_id":self.thread,"parent_tool_use_id":null,"message":{"role":"user","content":text}})).await?;
                }
                Ok(json!({"turn":{"id":turn,"status":"inProgress","items":[]}}))
            },
            "turn/steer"=>Err(RpcRejected(json!({"message":"This provider adapter does not support in-turn steering; wait for completion or stop the turn"})).into()),
            "turn/interrupt"=> {
                if acp {self.rpc.send(json!({"method":"session/cancel","params":{"sessionId":self.thread}})).await?;}else {self.rpc.request("interrupt",json!({})).await?;}
                self.interrupted=true;Ok(json!({}))
            },
            _=>bail!("Unsupported adapter operation: {method}"),
        }
    }
    pub async fn send(&mut self, frame: Value) -> Result<()> {
        if self.kind == Provider::Codex {
            return self.rpc.send(frame).await;
        }
        if frame["method"] == "initialized" {
            return Ok(());
        }
        if self.kind == Provider::Claude {
            if frame["result"]["interrupt"] == true {
                self.interrupted = true;
            }
            let response = if frame.get("error").is_some() {
                json!({"subtype":"error","request_id":frame["id"],"error":frame["error"].to_string()})
            } else {
                json!({"subtype":"success","request_id":frame["id"],"response":frame["result"]})
            };
            return self
                .rpc
                .send(json!({"type":"control_response","response":response}))
                .await;
        }
        self.rpc.send(frame).await
    }
    fn completed(&mut self, status: &str, error: Value) -> Value {
        let turn = self.turn.take();
        self.queue.push_back(json!({"method":"turn/completed","params":{"threadId":self.thread,"turn":{"id":turn,"status":status,"items":[],"error":error}}}));
        json!({"method":"item/completed","params":{"threadId":self.thread,"turnId":turn,"item":{"type":"agentMessage","text":self.summary}}})
    }
    pub async fn next(&mut self) -> Result<Value> {
        if let Some(event) = self.queue.pop_front() {
            return Ok(event);
        }
        if self.kind == Provider::Codex {
            return self.rpc.events.recv().await.context("Agent disconnected")?;
        }
        loop {
            let frame = if let Some(prompt) = self.prompt.as_mut() {
                tokio::select! {
                    // Drain already received updates before settling the prompt result.
                    biased;
                    frame=self.rpc.events.recv()=>frame.context("Agent disconnected")??,
                    response=prompt=> {
                        self.prompt=None;
                        let response=response.context("ACP prompt connection lost")?;
                        let result=Rpc::result(response);
                        let (status,error)=match result {
                            Ok(result)=>(if result["stopReason"]=="cancelled" {"interrupted"} else if result["stopReason"]=="end_turn" {"completed"} else {"failed"},result),
                            Err(error)=>("failed",json!({"message":error.to_string()})),
                        };
                        return Ok(self.completed(status,error));
                    }
                }
            } else {
                self.rpc
                    .events
                    .recv()
                    .await
                    .context("Agent disconnected")??
            };
            if self.kind == Provider::Claude {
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
                        return Ok(
                            json!({"id":frame["request_id"],"method":method,"params":params}),
                        );
                    }
                    Some("control_cancel_request") => {
                        return Ok(
                            json!({"method":"serverRequest/resolved","params":{"threadId":self.thread,"requestId":frame["request_id"]}}),
                        )
                    }
                    Some("result")
                        if self.turn.is_some() && frame["parent_tool_use_id"].is_null() =>
                    {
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
                return Ok(
                    json!({"method":"claude/event","params":{"threadId":self.thread,"turnId":self.turn,"event":frame}}),
                );
            }
            let params = &frame["params"];
            if params.get("sessionId").is_some_and(|id| id != &self.thread) {
                if frame.get("id").is_some() {
                    return Ok(
                        json!({"id":frame["id"],"method":"acp/unsupported","params":{"threadId":params["sessionId"]}}),
                    );
                }
                continue;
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
                return Ok(json!({"id":frame["id"],"method":method,"params":params}));
            }
            if params["update"]["sessionUpdate"] == "agent_message_chunk" {
                if let Some(text) = params["update"]["content"]["text"].as_str() {
                    self.summary.push_str(text);
                }
            }
            return Ok(
                json!({"method":"acp/event","params":{"threadId":self.thread,"turnId":self.turn,"event":frame}}),
            );
        }
    }
}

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
    Ok(response.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permissions_preserve_inputs_and_reject_persistent_grants() {
        let params = json!({"input":{"command":"echo hello"}});
        let result = response(
            "claude/requestApproval",
            &params,
            &json!({"decision":"accept"}),
        )
        .unwrap();
        assert_eq!(result["updatedInput"], params["input"]);
        assert!(response(
            "claude/requestApproval",
            &params,
            &json!({"decision":"accept","updatedInput":{"command":"other"}})
        )
        .is_err());
        let params = json!({"options":[{"optionId":"once","kind":"allow_once"},{"optionId":"forever","kind":"allow_always"}]});
        assert!(response("acp/requestApproval", &params, &json!({"option_id":"once"})).is_ok());
        assert!(response(
            "acp/requestApproval",
            &params,
            &json!({"option_id":"forever"})
        )
        .is_err());
        assert!(response(
            "acp/requestApproval",
            &params,
            &json!({"option_id":"invented"})
        )
        .is_err());
    }
}
