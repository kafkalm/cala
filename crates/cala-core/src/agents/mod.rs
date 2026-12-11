pub(crate) mod accounts;
mod acp;
mod claude;
pub(crate) mod gateway;
pub(crate) mod install;
pub(crate) mod versions;
pub(crate) mod output_rate;
pub(crate) use claude::model_api_sample;
mod codex;
mod computer_use;
use crate::model_providers;
pub(crate) mod models;
pub(crate) mod quota;
pub(crate) mod reported;
pub mod stdio;
// AgentKind-specific wire protocols. The session runner consumes common lifecycle frames.
use self::stdio::{Protocol, Rpc, RpcRejected};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::collections::VecDeque;
use tokio::sync::oneshot;
use uuid::Uuid;

/// Paired counters for a single timing basis. Never add durations across bases.
#[derive(Debug, Default, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(crate) struct ModelApiUsage {
    pub output_tokens: u64,
    pub duration_ms: u64,
}

impl ModelApiUsage {
    pub fn rate(self) -> Option<f64> {
        (self.duration_ms > 0).then(|| self.output_tokens as f64 * 1000.0 / self.duration_ms as f64)
    }
}
/// Project stored provider frames into messages for Session history and handoff.
pub(crate) fn history_item(frame: &Value) -> Option<(&'static str, String)> {
    let p = &frame["params"];
    match frame["method"].as_str()? {
        "acp/event" => acp::history_item(&p["event"]["params"]["update"]),
        "claude/event" => claude::history_item(&p["event"]),
        method => codex::history_item(method, p),
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum AgentKind {
    Codex,
    Claude,
    OpenCode,
    Agy,
    Pi,
    Dsh,
}
impl AgentKind {
    pub const ALL: [Self; 6] = [
        Self::Codex,
        Self::Claude,
        Self::OpenCode,
        Self::Agy,
        Self::Pi,
        Self::Dsh,
    ];
    pub fn parse(name: &str) -> Result<Self> {
        match name {
            "codex" => Ok(Self::Codex),
            "claude" => Ok(Self::Claude),
            "opencode" => Ok(Self::OpenCode),
            "agy" => Ok(Self::Agy),
            "pi" => Ok(Self::Pi),
            "dsh" => Ok(Self::Dsh),
            _ => bail!("Unknown agent: {name}"),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::OpenCode => "opencode",
            Self::Agy => "agy",
            Self::Pi => "pi",
            Self::Dsh => "dsh",
        }
    }
    pub fn default_mode(self) -> &'static str {
        if self == Self::Pi {
            "full_access"
        } else {
            "ask_for_approval"
        }
    }
    pub fn permission_modes(self) -> &'static [&'static str] {
        match self {
            Self::Codex | Self::Claude => &["ask_for_approval", "approve_for_me", "full_access"],
            Self::OpenCode | Self::Agy => &["ask_for_approval", "full_access"],
            Self::Pi => &["full_access"],
            Self::Dsh => &["ask_for_approval"],
        }
    }
    pub fn validate_mode(self, mode: &str) -> Result<()> {
        anyhow::ensure!(
            self.permission_modes().contains(&mode),
            "Unsupported permission mode for {}",
            self.name()
        );
        Ok(())
    }
    pub fn capabilities(self) -> Value {
        json!({"manual_compact":self!=Self::Dsh,"provider_kinds":if self!=Self::Agy{json!(["subscription","api"])}else{json!(["subscription"])}, "steer":self==Self::Codex,"interrupt":true,"approvals":self!=Self::Pi,"user_questions":matches!(self,Self::Codex|Self::Claude),"resume":if self.protocol()==Protocol::Acp{"negotiated"}else{"supported"},"os_sandbox":self==Self::Codex,"permission_modes":self.permission_modes(),"model_catalog":matches!(self,Self::Codex|Self::Claude|Self::Agy|Self::Pi|Self::Dsh)})
    }
    fn protocol(self) -> Protocol {
        match self {
            Self::Codex => Protocol::Codex,
            Self::Claude => Protocol::Claude,
            _ => Protocol::Acp,
        }
    }
}
fn offers_compact(commands: &Value) -> bool {
    commands
        .as_array()
        .is_some_and(|items| items.iter().any(|item| item["name"] == "compact"))
}

pub struct Agent {
    pub kind: AgentKind,
    rpc: Rpc,
    thread: String,
    turn: Option<String>,
    cwd: String,
    reasoning_effort: Option<String>,
    restore_method: Option<&'static str>,
    image_prompt: bool,
    manual_compact: bool,
    worker_tool: Option<Value>,
    mcp_servers: serde_json::Map<String, Value>,
    prompt: Option<oneshot::Receiver<Value>>,
    queue: VecDeque<Value>,
    summary: String,
    interrupted: bool,
}
impl Agent {
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        kind: AgentKind,
        permission_mode: &str,
        codex_binary: &str,
        cwd: &str,
        saved: Option<&str>,
        model: Option<&str>,
        reasoning_effort: Option<&str>,
        worker_tool: Option<Value>,
        mut env: Vec<(String, String)>,
        service: Option<&model_providers::Service>,
    ) -> Result<Self> {
        let mut binary = install::binary(
            kind,
            if kind == AgentKind::Codex {
                codex_binary
            } else {
                install::command(kind)
            },
        );
        let thread = saved
            .map(str::to_owned)
            .unwrap_or_else(|| Uuid::new_v4().to_string());

        let mut args: Vec<String> = match kind {
            AgentKind::Codex => vec!["app-server".into(), "--listen".into(), "stdio://".into()],
            AgentKind::Claude => {
                let mut args = vec![
                    "--print",
                    "--input-format",
                    "stream-json",
                    "--output-format",
                    "stream-json",
                    "--verbose",
                    "--include-partial-messages",
                    "--permission-mode",
                    match permission_mode {
                        "approve_for_me" => "auto",
                        "full_access" => "bypassPermissions",
                        _ => "default",
                    },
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
            AgentKind::OpenCode => {
                // Native permission rules, not host-side auto-approval. No changes to user config files.
                let mut config =
                    if let Some(i) = env.iter().position(|(k, _)| k == "OPENCODE_CONFIG_CONTENT") {
                        serde_json::from_str(&env.remove(i).1)?
                    } else {
                        json!({})
                    };
                config["permission"] = json!(if permission_mode == "full_access" {
                    "allow"
                } else {
                    "ask"
                });
                env.push(("OPENCODE_CONFIG_CONTENT".into(), config.to_string()));
                vec!["acp".into()]
            }
            AgentKind::Pi => vec![],
            AgentKind::Dsh => vec!["--profile".into(), "acp".into()],
            AgentKind::Agy => {
                let mut args = vec!["acp".into()];
                if permission_mode == "full_access" {
                    args.push("--dangerously-skip-permissions".into());
                }
                args
            }
        };
        if kind == AgentKind::Claude {
            if let Some(effort) = reasoning_effort {
                args.extend(["--effort".into(), effort.into()]);
            }
            if let Some(model) = model {
                args.extend(["--model".into(), model.into()]);
            }
        }
        let mut mcp_servers = serde_json::Map::new();
        if matches!(kind, AgentKind::Claude | AgentKind::Codex) {
            if let Some(mut tool) = worker_tool.clone() {
                if kind == AgentKind::Codex {
                    tool["tool_timeout_sec"] = json!(86400);
                }
                mcp_servers.insert("cala".into(), tool);
            }
            if let Some(driver) = worker_tool.as_ref().and_then(|_| computer_use::driver()) {
                mcp_servers.insert(
                    "cua-driver".into(),
                    json!({"command":driver,"args":["mcp"]}),
                );
            }
        }
        if kind == AgentKind::Claude && worker_tool.is_none() {
            args.extend([
                "--tools".into(),
                String::new(),
                "--strict-mcp-config".into(),
            ]);
        }
        if kind == AgentKind::Claude && !mcp_servers.is_empty() {
            args.extend([
                "--mcp-config".into(),
                json!({"mcpServers":mcp_servers}).to_string(),
            ]);
        }
        if kind == AgentKind::Codex && env.iter().any(|(key, _)| key == "CODEX_HOME") {
            args.extend(["-c".into(), "cli_auth_credentials_store=\"file\"".into()]);
        }
        if kind == AgentKind::Codex && env.iter().any(|(key, _)| key == "CALA_NATIVE_SUBSCRIPTION")
        {
            args.extend(["-c".into(), "model_provider=\"openai\"".into()]);
        }
        if let Some(service) = service {
            service.configure(kind, &mut args, &mut env)?;
        }
        if kind == AgentKind::Dsh {
            if let Some((_, patch)) = env.iter().find(|(key, _)| key == "CALA_DSH_PATCH") {
                args.extend(["--patch".into(), patch.clone()]);
            }
        }
        if kind == AgentKind::Pi {
            if let Some((_, dir)) = env.iter().find(|(key, _)| key == "CALA_PI_GATEWAY_DIR") {
                args = vec![format!("{dir}/pi.mjs"), binary];
                binary = "node".into();
            }
        }
        if kind == AgentKind::Codex {
            if let Some((_, base)) = env.iter().find(|(k, _)| k == "CALA_CODEX_GATEWAY_URL") {
                let local = model_providers::Service {
                    adapter: "responses".into(),
                    base: base.clone(),
                    key: env
                        .iter()
                        .find(|(k, _)| k == "CALA_MODEL_API_KEY")
                        .unwrap()
                        .1
                        .clone(),
                };
                local.configure(kind, &mut args, &mut env)?;
            }
        }
        let rpc = Rpc::spawn(&binary, cwd, &args, &env, kind.protocol())?;
        Ok(Self {
            kind,
            rpc,
            thread,
            turn: None,
            cwd: cwd.into(),
            reasoning_effort: reasoning_effort.map(str::to_owned),
            restore_method: None,
            image_prompt: false,
            manual_compact: kind == AgentKind::Codex,
            worker_tool,
            mcp_servers,
            prompt: None,
            queue: VecDeque::new(),
            summary: String::new(),
            interrupted: false,
        })
    }
    pub fn capabilities(&self) -> Value {
        let mut value = self.kind.capabilities();
        value["manual_compact"] = json!(self.manual_compact);
        if self.kind.protocol() == Protocol::Acp {
            value["resume"] = json!(if self.restore_method.is_some() {
                "supported"
            } else {
                "unsupported"
            });
        }
        value
    }
    pub async fn request(&mut self, method: &str, mut params: Value) -> Result<Value> {
        if self.kind == AgentKind::Codex {
            if matches!(method, "thread/start" | "thread/resume") && !self.mcp_servers.is_empty() {
                for (name, server) in &self.mcp_servers {
                    params["config"]["mcp_servers"][name] = server.clone();
                }
            }
            return self.rpc.request(method, params).await;
        }
        let acp = self.kind.protocol() == Protocol::Acp;
        match method {
            "initialize"=> {
                let result=if acp {self.rpc.request("initialize",json!({"protocolVersion":1,"clientInfo":{"name":"cala","version":env!("CARGO_PKG_VERSION")},"clientCapabilities":{"fs":{"readTextFile":false,"writeTextFile":false},"terminal":false}})).await?} else {self.rpc.request("initialize",json!({"hooks":null})).await?};
                if acp {anyhow::ensure!(result["protocolVersion"]==1,"Agent does not support ACP v1");self.image_prompt=result["agentCapabilities"]["promptCapabilities"]["image"]==true;let caps=&result["agentCapabilities"];
                    self.restore_method=if caps["sessionCapabilities"]["resume"].is_object(){Some("session/resume")}
                        else if caps["loadSession"]==true{Some("session/load")}else{None};}
                if !acp { self.manual_compact = offers_compact(&result["commands"]); }
                Ok(result)
            },
            "thread/start"|"thread/resume"=> {
                if acp {
                    let resume=method=="thread/resume";
                    let method=if resume {self.restore_method.context("Agent did not advertise session/load or session/resume; refusing to replace conversation history")?}else{"session/new"};
                    let mut payload=json!({"cwd":self.cwd,"mcpServers":[]});
                    if let Some(tool)=&self.worker_tool{let mut server=tool.clone();server["name"]=json!("cala");server["env"]=json!([]);payload["mcpServers"]=json!([server]);}
                    if resume {payload["sessionId"]=params["threadId"].clone();}
                    let mut result=self.rpc.request(method,payload).await?;
                    self.thread=if resume {params["threadId"].as_str().context("Missing saved session")?.into()}else{result["sessionId"].as_str().context("Missing ACP session ID")?.into()};
                    if let Some(model)=params["model"].as_str().filter(|_|matches!(self.kind,AgentKind::OpenCode|AgentKind::Agy|AgentKind::Pi|AgentKind::Dsh)) {
                        let option=result["configOptions"].as_array().and_then(|options|options.iter().find(|o|o["category"]=="model")).and_then(|o|o["id"].as_str());
                        if let Some(key)=option {
                            result=self.rpc.request("session/set_config_option",json!({"sessionId":self.thread,"configId":key,"value":model})).await?;
                        }else{
                            result=self.rpc.request("session/set_model",json!({"sessionId":self.thread,"modelId":model})).await?;
                        }
                    }
                    if let Some(effort)=&self.reasoning_effort {
                        let key=result["configOptions"].as_array().and_then(|options|options.iter().find(|o|o["category"]=="thought_level")).and_then(|o|o["id"].as_str()).context("Agent does not offer thinking levels")?;
                        result=self.rpc.request("session/set_config_option",json!({"sessionId":self.thread,"configId":key,"value":effort})).await?;
                    }
                    let (model,effort)=reported::acp(&result["configOptions"]);
                    return Ok(json!({"thread":{"id":self.thread},"model":model,"reasoningEffort":effort}));
                }
                Ok(json!({"thread":{"id":self.thread}}))
            },
            "turn/start"=> {
                let turn=Uuid::new_v4().to_string();
                self.turn=Some(turn.clone());self.summary.clear();self.interrupted=false;
                let text=params["input"][0]["text"].as_str().context("Expected prompt text")?;
                let mut content=vec![json!({"type":"text","text":text})];
                if !acp || self.image_prompt {
                    for block in params["input"].as_array().into_iter().flatten().skip(1) {
                        if let Some(path)=block["path"].as_str(){
                            let mime=crate::attachments::mime(std::path::Path::new(path)).context("Unsupported image")?;
                            let data=base64::encode(tokio::fs::read(path).await?);
                            content.push(if acp {json!({"type":"image","mimeType":mime,"data":data})}else{json!({"type":"image","source":{"type":"base64","media_type":mime,"data":data}})});
                        }
                    }
                }
                if acp {
                    // ACP's prompt RPC ends at turn completion, not prompt acceptance. Keep reading
                    // events and permissions while its response is outstanding.
                    self.prompt=Some(self.rpc.begin("session/prompt",json!({"sessionId":self.thread,"prompt":content})).await?);
                } else {
                    self.rpc.send(json!({"type":"user","session_id":self.thread,"parent_tool_use_id":null,"message":{"role":"user","content":if content.len()==1 {json!(text)}else{json!(content)}}})).await?;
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
    pub async fn begin_compact(&mut self, thread: &str) -> Result<()> {
        if self.kind == AgentKind::Codex {
            self.request("thread/compact/start", json!({"threadId":thread}))
                .await?;
        } else {
            anyhow::ensure!(self.manual_compact, "Agent did not advertise /compact");
            // Both wire protocols invoke a negotiated slash command as a standalone user message.
            let result = self
                .request(
                    "turn/start",
                    json!({"input":[{"type":"text","text":"/compact"}]}),
                )
                .await?;
            self.queue.push_back(
                json!({"method":"turn/started","params":{"threadId":thread,"turn":result["turn"]}}),
            );
        }
        Ok(())
    }
    pub async fn terminate(&mut self) -> Result<()> {
        self.rpc.terminate().await
    }
    pub async fn send(&mut self, frame: Value) -> Result<()> {
        if self.kind == AgentKind::Codex {
            return self.rpc.send(frame).await;
        }
        if frame["method"] == "initialized" {
            return Ok(());
        }
        if self.kind == AgentKind::Claude {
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
        if self.kind == AgentKind::Codex {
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
            if self.kind == AgentKind::Claude {
                return self.claude_event(frame);
            }
            if let Some(event) = self.acp_event(frame) {
                return Ok(event);
            }
        }
    }
}

pub(crate) mod interaction;
pub fn response(method: &str, params: &Value, response: &Value) -> Result<Value> {
    if method.starts_with("claude/") {
        return claude::response(method, params, response);
    }
    if method.starts_with("acp/") {
        return acp::response(method, params, response);
    }
    codex::validate_response(method, params, response)?;
    Ok(response.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "Requires a locally authenticated agy ACP installation"]
    async fn agy_applies_model_and_effort_without_sending_a_prompt() {
        let mut agent = Agent::spawn(
            AgentKind::Agy,
            "ask_for_approval",
            "codex",
            "/tmp",
            None,
            Some("gemini-4-carbon"),
            Some("low"),
            None,
            vec![],
            None,
        )
        .unwrap();
        agent.request("initialize", json!({})).await.unwrap();
        let result = agent
            .request("thread/start", json!({"model":"gemini-4-carbon"}))
            .await
            .unwrap();
        assert_eq!(result["model"], "gemini-4-carbon");
        assert_eq!(result["reasoningEffort"], "low");
        agent.terminate().await.unwrap();
    }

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
