mod idle;
pub(crate) use idle::BotProcessPool;
mod instructions;
pub(crate) use instructions::Instructions;
mod account_setup;
pub(crate) mod accounts;
mod acp;
mod acp_api;
pub(crate) mod adapters;
mod claude;
pub(crate) mod install;
pub(crate) mod launch;
pub(crate) mod output_rate;
pub(crate) mod probes;
mod session;
pub(crate) mod versions;
pub(crate) use claude::model_api_sample;
mod codex;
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

pub use adapters::AgentKind;
impl AgentKind {
    pub fn parse(name: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.name() == name)
            .with_context(|| format!("Unknown agent: {name}"))
    }
    pub fn name(self) -> &'static str {
        self.adapter().id
    }
    pub fn default_mode(self) -> &'static str {
        launch::Settings::read(self)
            .map(|s| s.mode(self))
            .unwrap_or(self.permission_modes()[0])
    }
    pub fn permission_modes(self) -> &'static [&'static str] {
        self.adapter().modes
    }
    pub(crate) fn requires_compact_boundary(self) -> bool {
        self.protocol() == Protocol::Claude
    }
    pub(crate) fn reuse_reported_model(self) -> bool {
        self.protocol() != Protocol::Claude
    }
    pub(crate) fn reports_turn_reroutes(self) -> bool {
        self.protocol() == Protocol::Codex
    }
    pub(crate) fn native_compact(self) -> bool {
        self.protocol() == Protocol::Codex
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
        let a = self.adapter();
        json!({"manual_compact":a.compact,"provider_kinds":if a.api_sources.is_empty(){json!(["subscription"])}else{json!(["subscription","api"])},
        "steer":a.protocol==Protocol::Codex,"interrupt":true,"approvals":a.modes.contains(&"ask_for_approval"),"user_questions":a.protocol!=Protocol::Acp,
        "resume":if a.protocol==Protocol::Acp{"negotiated"}else{"supported"},"os_sandbox":a.protocol==Protocol::Codex,"permission_modes":a.modes,"model_catalog":true})
    }
    pub(crate) fn protocol(self) -> Protocol {
        self.adapter().protocol
    }
}
fn offers_compact(commands: &Value) -> bool {
    commands
        .as_array()
        .is_some_and(|items| items.iter().any(|item| item["name"] == "compact"))
}

/// Each launch gets exactly one tool surface. Bot sessions never inherit the
/// Task's preview or computer-use server.
pub(crate) enum Tools {
    Preview(Value),
    Frontend(crate::agent_mcp::Bridge),
    Dynamic(Vec<Value>),
}

/// The original project is stable even when the task runs in a separate checkout.
pub(crate) struct TaskProject {
    pub root: String,
    pub name: String,
    pub title: String,
}

#[derive(Default)]
pub(crate) struct SessionOptions<'a> {
    pub project: Option<TaskProject>,
    pub saved: Option<&'a str>,
    pub model: Option<&'a str>,
    pub reasoning_effort: Option<&'a str>,
    pub tools: Option<Tools>,
    pub instructions: Instructions,
    pub env: Vec<(String, String)>,
    pub service: Option<&'a model_providers::Service>,
    pub bot_pool: Option<&'a BotProcessPool>,
}

pub struct Agent {
    pub kind: AgentKind,
    project: Option<TaskProject>,
    rpc: Rpc,
    launch: Option<idle::Launch>,
    initialized: bool,
    binding: Option<tempfile::TempDir>,
    bridge: Option<crate::agent_mcp::Bridge>,
    sessions_opened: u32,
    can_close: bool,
    shell_config: Value,
    thread: String,
    turn: Option<String>,
    rerouted_model: Option<String>,
    cwd: String,
    reasoning_effort: Option<String>,
    restore_method: Option<&'static str>,
    image_prompt: bool,
    manual_compact: bool,
    dynamic_tools: Vec<Value>,
    mcp_servers: serde_json::Map<String, Value>,
    instructions: Instructions,
    profile: Option<tempfile::TempDir>,
    api_model: Option<acp_api::ApiModel>,
    prompt: Option<oneshot::Receiver<Value>>,
    queue: VecDeque<Value>,
    summary: String,
    interrupted: bool,
}
impl Agent {
    pub(crate) async fn spawn(
        kind: AgentKind,
        permission_mode: &str,
        cwd: &str,
        options: SessionOptions<'_>,
    ) -> Result<Self> {
        let SessionOptions {
            project,
            saved,
            model,
            reasoning_effort,
            tools,
            mut instructions,
            mut env,
            service,
            bot_pool,
        } = options;
        let binary = kind.binary();
        let thread = saved
            .map(str::to_owned)
            .unwrap_or_else(|| Uuid::new_v4().to_string());

        let mut mcp_servers = serde_json::Map::new();
        let mut dynamic_tools = vec![];
        let mut bridge = None;
        match tools {
            Some(Tools::Preview(tool)) => {
                mcp_servers.insert("cala".into(), tool);
            }
            Some(Tools::Frontend(b)) => {
                let mut server = b.config.clone();
                bridge = Some(b);
                // A pre-existing Codex thread can only acquire the window
                // catalog over MCP. Give this turn-local bridge the same
                // behavior as dynamicTools. Core still validates each call.
                if kind == AgentKind::Codex {
                    server["default_tools_approval_mode"] = "approve".into();
                }
                mcp_servers.insert("cala_ui".into(), server);
            }
            Some(Tools::Dynamic(tools)) => dynamic_tools = tools,
            None => {}
        }
        let mut args = (kind.adapter().launch)(adapters::Launch {
            mode: permission_mode,
            project: project.as_ref(),
            thread: &thread,
            resume: saved.is_some(),
            model,
            effort: reasoning_effort,
            env: &mut env,
            servers: &mcp_servers,
        })?;
        let launch = launch::Settings::read(kind)?;
        args.extend(launch.args(kind)?);
        // The selected account and adapter protocol take precedence over custom variables.
        env.splice(
            0..0,
            launch
                .environment
                .into_iter()
                .filter(|(key, _)| !stdio::SESSION_ENV.contains(&key.as_str())),
        );
        if let Some(service) = service {
            service.configure(&mut args, &mut env)?;
        }
        let api_model = match service {
            Some(service) if kind.protocol() == Protocol::Acp => Some(acp_api::ApiModel::new(
                kind,
                service,
                model.context("Select an API model ID")?,
                reasoning_effort,
            )),
            _ => None,
        };
        let mut shell_config = Value::Null;
        let mut binding = None;
        let mut launch = None;
        if let Some(pool) = bot_pool.filter(|_| cfg!(unix) || kind == AgentKind::Codex) {
            let mut key = idle::Launch {
                permission: permission_mode.into(),
                kind,
                binary: binary.clone(),
                cwd: cwd.into(),
                args: args.clone(),
                env: env.clone(),
                guide: instructions.guide.clone(),
                schemas: bridge
                    .as_ref()
                    .map(|b| b.schemas().to_vec())
                    .unwrap_or_default(),
                data: Value::Null,
            };
            shell_config = key.split(&instructions.data)?;
            env = key.env.clone();
            if let Some(mut cached) = pool.take(&key, &thread, api_model.as_ref()).await? {
                #[cfg(unix)]
                if let Some(dir) = &cached.binding {
                    idle::bind(dir, &shell_config)?;
                }
                if kind == AgentKind::Dsh {
                    instructions.refresh_dsh(cached.profile.as_ref().unwrap())?;
                }
                if let (Some(live), Some(next)) = (&cached.bridge, &bridge) {
                    live.bind(next);
                    mcp_servers = std::mem::take(&mut cached.mcp_servers);
                } else {
                    cached.bridge = bridge;
                }
                cached.instructions = instructions;
                cached.thread = thread;
                cached.cwd = cwd.into();
                cached.reasoning_effort = reasoning_effort.map(str::to_owned);
                cached.shell_config = shell_config;
                cached.dynamic_tools = dynamic_tools;
                cached.mcp_servers = mcp_servers;
                cached.queue.clear();
                cached.summary.clear();
                if kind.protocol() == Protocol::Acp {
                    cached.manual_compact = false;
                }
                return Ok(cached);
            }
            #[cfg(unix)]
            if kind != AgentKind::Codex {
                let dir = tempfile::tempdir()?;
                env.push(("CALA_CLI_DIR".into(), idle::bind(&dir, &shell_config)?));
                binding = Some(dir);
            }
            launch = Some(key);
        }
        let profile = instructions.configure(kind, &mut args, &mut env, api_model.as_ref())?;
        let workdir = launch.as_ref().map_or(cwd, |key| key.cwd.as_str());
        let rpc = Rpc::spawn(&binary, workdir, &args, &env, kind)?;
        Ok(Self {
            kind,
            project,
            rpc,
            launch,
            initialized: false,
            shell_config,
            binding,
            bridge,
            sessions_opened: 0,
            can_close: false,
            thread,
            turn: None,
            rerouted_model: None,
            cwd: cwd.into(),
            reasoning_effort: reasoning_effort.map(str::to_owned),
            restore_method: None,
            image_prompt: false,
            manual_compact: kind.protocol() == Protocol::Codex,
            dynamic_tools,
            mcp_servers,
            instructions,
            profile,
            api_model,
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
    pub(crate) fn record_api_success(
        &self,
        app: &crate::App,
        service: Option<&model_providers::Service>,
        model: Option<&str>,
    ) {
        if let Some(service) = service {
            service.record_success(app, self.rerouted_model.as_deref().or(model));
        }
    }
    pub async fn request(&mut self, method: &str, mut params: Value) -> Result<Value> {
        if self.kind.protocol() == Protocol::Codex {
            if method == "thread/start" && !self.dynamic_tools.is_empty() {
                params["dynamicTools"] = json!(self.dynamic_tools);
            }
            if matches!(method, "thread/start" | "thread/resume") {
                if let Some(config) = self.shell_config.as_object() {
                    for (key, value) in config {
                        params["config"][format!("shell_environment_policy.set.{key}")] =
                            value.clone();
                    }
                }
                if !self.instructions.guide.is_empty() {
                    params["developerInstructions"] = json!(self.instructions.guide);
                }
                for (name, server) in &self.mcp_servers {
                    params["config"]["mcp_servers"][name] = server.clone();
                }
            }
            if method == "turn/start" {
                self.instructions.attach(&mut params);
                let result = self.rpc.request(method, params).await?;
                self.turn = result["turn"]["id"].as_str().map(str::to_owned);
                self.rerouted_model = None;
                return Ok(result);
            }
            return self.rpc.request(method, params).await;
        }
        let acp = self.kind.protocol() == Protocol::Acp;
        match method {
            "initialize"=> {
                let result=if acp {self.rpc.request("initialize",json!({"protocolVersion":1,"clientInfo":{"name":"cala","version":env!("CARGO_PKG_VERSION")},"clientCapabilities":{"fs":{"readTextFile":false,"writeTextFile":false},"terminal":false}})).await?} else {self.rpc.request("initialize",json!({"hooks":null})).await?};
                if acp {anyhow::ensure!(result["protocolVersion"]==1,"Agent does not support ACP v1");self.image_prompt=result["agentCapabilities"]["promptCapabilities"]["image"]==true;let caps=&result["agentCapabilities"];
                    if self.kind==AgentKind::Agy && !self.instructions.guide.is_empty() {
                        anyhow::ensure!(caps["_meta"]["antigravity"]["systemPrompt"]["append"]==true,"Update Antigravity to support system instructions");
                    }
                    self.can_close=caps["sessionCapabilities"]["close"].is_object();
                    self.restore_method=if caps["sessionCapabilities"]["resume"].is_object(){Some("session/resume")}
                        else if caps["loadSession"]==true{Some("session/load")}else{None};}
                if !acp { self.manual_compact = offers_compact(&result["commands"]); }
                Ok(result)
            },
            "thread/start"|"thread/resume"=> {
                if acp {
                    let resume=method=="thread/resume";
                    let method=if resume {self.restore_method.context("Agent did not advertise session/load or session/resume; refusing to replace conversation history")?}else{"session/new"};
                    let servers: Vec<_> = self.mcp_servers.iter().map(|(name, config)| {
                        let mut server = config.clone();
                        server["name"] = json!(name);
                        server["env"] = json!([]);
                        server
                    }).collect();
                    let mut payload=json!({"cwd":self.cwd,"mcpServers":servers});
                    if self.kind==AgentKind::Agy && !self.instructions.guide.is_empty() {
                        payload["_meta"]=json!({"antigravity":{"systemPrompt":{"append":self.instructions.guide}}});
                    }
                    if resume {payload["sessionId"]=params["threadId"].clone();}
                    let mut result=self.rpc.request(method,payload).await?;
                    self.thread=if resume {params["threadId"].as_str().context("Missing saved session")?.into()}else{result["sessionId"].as_str().context("Missing ACP session ID")?.into()};
                    if self.kind==AgentKind::Agy && params["approvalPolicy"]!="never" {
                        let mode=if params["approvalsReviewer"]=="auto_review" {"auto"} else {"default"};
                        self.set_agy_mode(&mut result, mode).await?;
                    }
                    if let Some(model)=self.api_model.as_ref().map(|api|api.selector.as_str()).or_else(||params["model"].as_str()) {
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
                    if let Some(api)=&self.api_model {
                        anyhow::ensure!(reported::acp(&result["configOptions"]).0 == Some(api.selector.as_str()),"Agent did not select the requested API model");
                        api.normalize(&mut result["configOptions"]);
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
        if self.kind.protocol() == Protocol::Codex {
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
    pub(crate) async fn finish(mut self, idle: &BotProcessPool) -> Result<()> {
        if self.launch.is_some() {
            return idle.put(self).await;
        }
        self.rpc.finish().await
    }
    pub async fn terminate(&mut self) -> Result<()> {
        self.rpc.terminate().await
    }
    pub async fn send(&mut self, frame: Value) -> Result<()> {
        if self.kind.protocol() == Protocol::Codex {
            return self.rpc.send(frame).await;
        }
        if frame["method"] == "initialized" {
            return Ok(());
        }
        if self.kind.protocol() == Protocol::Claude {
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
        if self.kind.protocol() == Protocol::Codex {
            let frame = self
                .rpc
                .events
                .recv()
                .await
                .context("Agent disconnected")??;
            if frame["method"] == "model/rerouted" {
                if let Some((Some(model), _)) = reported::update(
                    self.kind,
                    "model/rerouted",
                    &frame["params"],
                    self.turn.as_deref(),
                ) {
                    self.rerouted_model = Some(model.to_owned());
                }
            }
            return Ok(frame);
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
                            Err(error)=>("failed",error.downcast_ref::<stdio::RpcRejected>().map(|e|e.0.clone()).unwrap_or_else(||json!({"message":error.to_string()}))),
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
            if self.kind.protocol() == Protocol::Claude {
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
    async fn agy_switches_native_mode_without_sending_a_prompt() {
        let mut agent = Agent::spawn(
            AgentKind::Agy,
            "approve_for_me",
            "/tmp",
            SessionOptions::default(),
        )
        .await
        .unwrap();
        agent
            .open_thread("approve_for_me", None, None)
            .await
            .unwrap();
        // Simulate the mode returned when resuming an Auto session in Ask mode.
        let mut result = json!({"configOptions":[{"id":"mode","currentValue":"auto"}]});
        agent.set_agy_mode(&mut result, "default").await.unwrap();
        agent.terminate().await.unwrap();
    }

    #[tokio::test]
    #[ignore = "Requires a locally authenticated agy ACP installation"]
    async fn agy_applies_model_and_effort_without_sending_a_prompt() {
        let mut agent = Agent::spawn(
            AgentKind::Agy,
            "ask_for_approval",
            "/tmp",
            SessionOptions {
                model: Some("gemini-4-carbon"),
                reasoning_effort: Some("low"),
                ..Default::default()
            },
        )
        .await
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
    fn permissions_preserve_inputs_and_accept_only_offered_grants() {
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
        .is_ok());
        assert!(response(
            "acp/requestApproval",
            &params,
            &json!({"option_id":"invented"})
        )
        .is_err());
    }
}
