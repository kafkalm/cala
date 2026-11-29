use crate::{
    providers::stdio::RpcRejected,
    providers::{Agent, Provider},
    App,
};
use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, oneshot, watch};

pub type Sessions = Mutex<HashMap<String, mpsc::Sender<Control>>>;
pub enum Action {
    Start(String),
    Steer {
        prompt: String,
        expected: Option<String>,
    },
    Respond {
        request: String,
        response: Value,
    },
    Interrupt,
}
pub struct Control {
    pub action: Action,
    pub reply: Option<oneshot::Sender<Result<Value>>>,
}
struct Pending {
    rpc_id: Value,
    method: String,
    params: Value,
}
struct Session {
    app: Arc<App>,
    task: String,
    rpc: Agent,
    thread: String,
    turn: Option<String>,
    pending: HashMap<String, Pending>,
    started: Option<Instant>,
    summary: String,
}

pub async fn run(
    app: Arc<App>,
    task: String,
    work: (String, String, String, Option<String>),
    rx: mpsc::Receiver<Control>,
    mut shutdown: watch::Receiver<bool>,
) {
    let result = tokio::select! {
        result = serve(app.clone(),task.clone(),work,rx) => result,
        _ = shutdown.wait_for(|value| *value) => Err(anyhow!("Host shutting down")),
    };
    // Match launch's lock order; no new claim can race this runtime's final state write.
    let mut sessions = app.sessions.lock().unwrap();
    sessions.remove(&task);
    let status = if *shutdown.borrow() {
        "interrupted"
    } else {
        "failed"
    };
    if let Err(error) = result {
        if let Err(error) = app
            .db
            .tasks()
            .finish(&task, status, json!({"error":error.to_string()}))
        {
            eprintln!("Cannot persist runtime failure: {error}");
        }
    }
}

async fn serve(
    app: Arc<App>,
    task: String,
    (cwd, _, sandbox, provider): (String, String, String, Option<String>),
    mut rx: mpsc::Receiver<Control>,
) -> Result<()> {
    let task_data = app.db.tasks().get_task(&task)?;
    let kind = Provider::parse(&task_data.session.provider)?;
    let cwd = match &task_data.worktree {
        Some(tree) => crate::worktree::prepare(&cwd, tree).await?,
        None => cwd,
    };
    let model = task_data.session.model.as_deref();
    let bridge = if task_data.orchestrate && app.db.root_flow(&task)?.is_some() {
        Some(crate::worker_tool::Bridge::start(app.clone(), task.clone()).await?)
    } else {
        None
    };
    let mut rpc = Agent::spawn(
        kind,
        &app.codex,
        &cwd,
        provider.as_deref(),
        model,
        bridge.as_ref().map(|b| b.config.clone()),
    )?;
    rpc.request("initialize",json!({"clientInfo":{"name":"cala","version":env!("CARGO_PKG_VERSION")},"capabilities":{"experimentalApi":true}})).await?;
    rpc.send(json!({"method":"initialized"})).await?;
    let mut params = json!({"cwd":cwd,"sandbox":sandbox,"approvalPolicy":"on-request","approvalsReviewer":"user"});
    if let Some(model) = model {
        params["model"] = json!(model);
    }
    let method = if let Some(id) = provider.as_ref() {
        params["threadId"] = json!(id);
        "thread/resume"
    } else {
        "thread/start"
    };
    let result = rpc.request(method, params).await?;
    let thread = result["thread"]["id"]
        .as_str()
        .context("Missing provider thread ID")?
        .to_owned();
    if let Some(id) = provider {
        anyhow::ensure!(thread == id, "Provider resumed a different thread");
    }
    app.db.tasks().provider(&task, &thread)?;
    app.db.tasks().event(
        &task,
        "session.ready",
        json!({"thread_id":thread,"provider":kind.name(),"model":model,"cwd":cwd,"capabilities":rpc.capabilities()}),
    )?;
    let mut session = Session {
        app,
        task,
        rpc,
        thread,
        turn: None,
        pending: HashMap::new(),
        started: None,
        summary: String::new(),
    };
    let mut tick = tokio::time::interval(Duration::from_millis(200));
    loop {
        tokio::select! {
            frame=session.rpc.next()=> {
                let frame=frame?;
                session.frame(frame).await?;
            },
            control=rx.recv()=> {
                let control=control.context("Session command channel closed")?;
                let is_start=matches!(control.action,Action::Start(_));
                let action=match control.action{
                    Action::Start(prompt) if bridge.is_some()=>Action::Start(format!("Act as commander. Use create_task for independent assignments. To revise a worker result, use rework_task with the task_id from that result and the new instructions. Review worker results before reporting completion.\n\n{prompt}")),
                    other=>other,
                };
                let result=session.control(action).await;
                // A provider rejection is definitive; transport errors are ambiguous and end the runtime.
                let fatal=result.as_ref().err().filter(|e|e.downcast_ref::<ClientError>().is_none() && e.downcast_ref::<RpcRejected>().is_none()).map(ToString::to_string);
                if is_start {
                    if let Err(error)=&result { session.app.db.tasks().finish(&session.task,"failed",json!({"error":error.to_string()}))?; }
                }
                if let Some(reply)=control.reply { let _=reply.send(result); }
                if let Some(error)=fatal { bail!(error); }
            },
            _=tick.tick()=> {
                // Human review time is not execution time. Reset the budget after the last answer.
                if bridge.is_some() && session.started.is_some() && session.app.db.awaiting_worker(&session.task)? {session.started=Some(Instant::now());}
                if session.pending.is_empty() && session.started.is_some_and(|at|at.elapsed().as_secs()>=session.app.timeout) { bail!("Execution timed out"); }
            }
        }
    }
}
impl Session {
    async fn control(&mut self, action: Action) -> Result<Value> {
        match action {
            Action::Start(prompt) => {
                if self.turn.is_some() {
                    return Err(client("A turn is already active"));
                }
                let result = self
                    .rpc
                    .request(
                        "turn/start",
                        json!({"threadId":self.thread,"input":input(&prompt)}),
                    )
                    .await?;
                let turn = result["turn"]["id"]
                    .as_str()
                    .context("Missing active turn ID")?
                    .to_owned();
                self.app.db.tasks().active_turn(&self.task, &turn)?;
                self.app.db.tasks().event(
                    &self.task,
                    "turn.started",
                    json!({"thread_id":self.thread,"turn_id":turn}),
                )?;
                self.turn = Some(turn);
                self.summary.clear();
                self.started = Some(Instant::now());
                Ok(result)
            }
            Action::Steer { prompt, expected } => {
                let turn = self
                    .turn
                    .as_ref()
                    .ok_or_else(|| client("No active turn to steer"))?
                    .clone();
                if expected.as_ref().is_some_and(|id| id != &turn) {
                    return Err(client("Active turn changed; refresh before steering"));
                }
                let result=self.rpc.request("turn/steer",json!({"threadId":self.thread,"expectedTurnId":turn,"input":input(&prompt)})).await?;
                self.app.db.tasks().event(
                    &self.task,
                    "message.steered",
                    json!({"turn_id":turn,"prompt":prompt}),
                )?;
                Ok(result)
            }
            Action::Interrupt => {
                let turn = self
                    .turn
                    .as_ref()
                    .ok_or_else(|| client("No active turn to interrupt"))?
                    .clone();
                let result = self
                    .rpc
                    .request(
                        "turn/interrupt",
                        json!({"threadId":self.thread,"turnId":turn}),
                    )
                    .await?;
                self.app.db.tasks().event(
                    &self.task,
                    "turn.interrupt_requested",
                    json!({"turn_id":turn}),
                )?;
                Ok(result)
            }
            Action::Respond { request, response } => {
                let pending = self
                    .pending
                    .get(&request)
                    .ok_or_else(|| client("Request already answered or expired"))?;
                let wire_response =
                    crate::providers::response(&pending.method, &pending.params, &response)
                        .map_err(|e| client(&e.to_string()))?;
                let rpc_id = pending.rpc_id.clone();
                self.app
                    .db
                    .tasks()
                    .answering(&self.task, &request, &response)?;
                // A JSON-RPC response has no acknowledgement. Persist 'answered' only after write succeeds;
                // never replay it into a new process after an ambiguous transport failure.
                self.rpc
                    .send(json!({"id":rpc_id,"result":wire_response}))
                    .await?;
                self.app
                    .db
                    .tasks()
                    .answered(&self.task, &request, &response)?;
                self.pending.remove(&request);
                if self.pending.is_empty() {
                    self.started = Some(Instant::now());
                }
                Ok(json!({"request_id":request,"status":"answered"}))
            }
        }
    }
    async fn frame(&mut self, frame: Value) -> Result<()> {
        let method = frame["method"]
            .as_str()
            .context("App-server event missing method")?;
        let params = &frame["params"];
        if let Some(id) = frame.get("id") {
            if params["threadId"] != self.thread
                || params["turnId"].as_str() != self.turn.as_deref()
                || self.turn.is_none()
            {
                self.rpc.send(json!({"id":id,"error":{"code":-32602,"message":"No matching active Cala turn"}})).await?;
                return Ok(());
            }
            if !matches!(
                method,
                "item/commandExecution/requestApproval"
                    | "item/fileChange/requestApproval"
                    | "item/permissions/requestApproval"
                    | "item/tool/requestUserInput"
                    | "claude/requestApproval"
                    | "claude/question"
                    | "acp/requestApproval"
            ) {
                self.rpc.send(json!({"id":id,"error":{"code":-32601,"message":"Cala does not support this server request"}})).await?;
                self.app
                    .db
                    .tasks()
                    .event(&self.task, "request.unsupported", frame)?;
                return Ok(());
            }
            if self.pending.values().any(|p| p.rpc_id == *id) {
                bail!("Duplicate app-server request ID");
            }
            let request = self
                .app
                .db
                .tasks()
                .add_request(&self.task, id, method, params)?;
            self.pending.insert(
                request,
                Pending {
                    rpc_id: id.clone(),
                    method: method.into(),
                    params: params.clone(),
                },
            );
            return Ok(());
        }
        // Child threads and other turns must never settle the parent task.
        if params.get("threadId").is_some_and(|id| id != &self.thread) {
            return Ok(());
        }
        self.app
            .db
            .tasks()
            .event(&self.task, "provider", frame.clone())?;
        if method == "serverRequest/resolved" {
            let request = self
                .pending
                .iter()
                .find(|(_, p)| p.rpc_id == params["requestId"])
                .map(|(id, _)| id.clone());
            if let Some(request) = request {
                self.app.db.tasks().expire_request(&self.task, &request)?;
                self.pending.remove(&request);
                if self.pending.is_empty() {
                    self.started = Some(Instant::now());
                }
            }
        }

        if method == "item/completed"
            && params["turnId"].as_str() == self.turn.as_deref()
            && params["item"]["type"] == "agentMessage"
        {
            if let Some(text) = params["item"]["text"].as_str() {
                self.summary = text.into();
            }
        }
        if method == "turn/completed"
            && self.turn.is_some()
            && params["turn"]["id"].as_str() == self.turn.as_deref()
        {
            let status = params["turn"]["status"]
                .as_str()
                .context("Missing turn status")?;
            anyhow::ensure!(
                matches!(status, "completed" | "failed" | "interrupted"),
                "Invalid terminal turn status"
            );
            self.app.db.tasks().finish(
                &self.task,
                status,
                json!({"turn":params["turn"],"summary":self.summary}),
            )?;
            self.turn = None;
            self.pending.clear();
            self.started = None;
        }
        Ok(())
    }
}
fn input(prompt: &str) -> Value {
    json!([{"type":"text","text":prompt,"text_elements":[]}])
}
#[derive(Debug)]
struct ClientError(String);
impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}
impl std::error::Error for ClientError {}
fn client(message: &str) -> anyhow::Error {
    ClientError(message.into()).into()
}
