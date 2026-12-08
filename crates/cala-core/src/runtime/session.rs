use crate::{
    agents::stdio::RpcRejected,
    agents::{Agent, AgentKind},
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
    Compact(String),
    Start(String),
    Switch(crate::task::handoff::Switch),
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
    rate_meter: Option<crate::agents::output_rate::Meter>,
    codex_output_watermark: Option<u64>,
    thread_config: Value,
    claude_identity: Option<[u8; 32]>,
    selected_model: Option<String>,
    reset_at: Option<i64>,
    quota_limited: bool,
}

pub async fn run(
    app: Arc<App>,
    task: String,
    work: (String, String, String, Option<String>),
    mut rx: mpsc::Receiver<Control>,
    mut shutdown: watch::Receiver<bool>,
) {
    let result: Result<()> = tokio::select! {
        result = async {
            let mut work = work;
            let mut initial = None;
            let mut exhausted=HashMap::new();
            loop {
                work = match serve(app.clone(), task.clone(), work, &mut rx, initial.take(), &mut exhausted).await {
                    Ok(next)=>next, Err(error)=>break Err(error)
                };
                initial = Some(work.1.clone());
            }

        } => result,
        _ = shutdown.wait_for(|value| *value) => Err(anyhow!("Host shutting down")),
    };
    // Match launch's lock order; no new claim can race this runtime's final state write.
    let mut sessions = app.sessions.lock().unwrap();
    sessions.remove(&task);
    if let Err(e) = crate::task::compact::fail_pending(
        &app.db.0.lock().unwrap(),
        &task,
        "Session closed before compaction was confirmed",
    ) {
        eprintln!("Cannot settle compaction: {e}");
    }
    if let Err(error) = app.db.tasks().abort_pending_switch(&task) {
        eprintln!("Cannot settle agent switch: {error}");
    }
    if *shutdown.borrow() {
        return;
    }
    if let Err(error) = result {
        if let Err(error) =
            app.db
                .tasks()
                .finish(&task, "failed", json!({"error":error.to_string()}))
        {
            eprintln!("Cannot persist runtime failure: {error}");
        }
    }
}

async fn serve(
    app: Arc<App>,
    task: String,
    (cwd, _, sandbox, provider): (String, String, String, Option<String>),
    rx: &mut mpsc::Receiver<Control>,
    initial: Option<String>,
    exhausted: &mut HashMap<String, Option<i64>>,
) -> Result<crate::task::handoff::Work> {
    let task_data = app.db.tasks().get_task(&task)?;
    let kind = AgentKind::parse(&task_data.session.agent)?;
    let project_dir = cwd.clone();
    let (cwd, checkout) = match &task_data.worktree {
        Some(tree) if !crate::worktree::git_available().await? => {
            // A resumed session must never silently switch away from its checkout.
            anyhow::ensure!(
                provider.is_none() && !tree.try_exists()?,
                "Install Git to continue this existing worktree session"
            );
            app.db.0.lock().unwrap().execute(
                "UPDATE task_execution SET worktree=NULL WHERE task_id=?",
                [&task],
            )?;
            (cwd, None)
        }
        Some(tree) => {
            let (cwd, checkout) = app.worktrees.prepare(&cwd, tree).await?;
            (cwd, Some(checkout))
        }
        None => (cwd, None),
    };
    let service = task_data
        .session
        .provider_id
        .as_deref()
        .filter(|id| !crate::model_providers::native(id))
        .map(|id| crate::model_providers::Service::load(&app, id, kind))
        .transpose()?;
    let model = task_data.session.model.as_deref().or_else(|| {
        service
            .as_ref()
            .filter(|s| s.adapter == "openrouter")
            .map(|_| "openrouter/auto")
    });
    let subscription = task_data
        .session
        .provider_id
        .as_deref()
        .and_then(crate::subscriptions::pool);
    let route = subscription.and_then(|s| s.route(kind));
    let gateway = if let Some(crate::subscriptions::Route::Gateway(adapter)) = route {
        Some((adapter.start)(app.clone(), &task, kind, model).await?)
    } else if let (true, Some(service), Some(id)) = (
        matches!(kind, AgentKind::Pi | AgentKind::Dsh | AgentKind::OpenCode)
            || (kind == AgentKind::Claude
                && service.as_ref().is_some_and(|s| {
                    crate::model_gateway::preset(&s.adapter)
                        .is_some_and(|p| p.api == "openai-responses")
                })),
        service.as_ref(),
        task_data.session.provider_id.as_deref(),
    ) {
        Some(crate::model_gateway::Gateway::api(&app, service, id, kind, model).await?)
    } else if let Some((adapter, account)) = task_data
        .session
        .provider_id
        .as_deref()
        .and_then(crate::subscriptions::pinned)
        .and_then(|(s, a)| match s.route(kind) {
            Some(crate::subscriptions::Route::Gateway(remote)) => Some((remote, a)),
            _ => None,
        })
    {
        Some((adapter.account_start)(app.clone(), account, kind, model).await?)
    } else {
        None
    };
    let gateway_model = model
        .filter(|_| {
            matches!(kind, AgentKind::Pi | AgentKind::Dsh | AgentKind::OpenCode)
                && gateway.is_some()
                && (service.is_some() || subscription.is_some())
        })
        .map(|id| {
            if kind == AgentKind::Dsh {
                json!(["cala", id]).to_string()
            } else {
                format!("cala/{id}")
            }
        });
    let model = gateway_model.as_deref().or(model);
    let native_pool = task_data
        .session
        .provider_id
        .as_deref()
        .is_some_and(|id| crate::model_providers::native_pool(id, kind));
    let native_account = if native_pool {
        let source =
            crate::model_providers::pool_source(task_data.session.provider_id.as_deref().unwrap())
                .unwrap();
        let account = if provider.is_some() {
            crate::agents::accounts::catalog(
                &app,
                subscription.unwrap(),
                &task_data.session.account,
                model,
            )
            .await?;
            task_data.session.account.clone()
        } else {
            crate::agents::accounts::first_available(
                &app,
                source,
                model,
                Some(&task_data.session.account),
            )
            .await?
            .0
        };
        app.db.0.lock().unwrap().execute(
            "UPDATE task_accounts SET account=? WHERE task_id=?",
            rusqlite::params![account, task],
        )?;
        account
    } else {
        task_data.session.account.clone()
    };
    let commander = task_data.orchestrate;
    let bridge = crate::worker_tool::Bridge::start(app.clone(), task.clone(), commander).await?;
    let mut rpc = Agent::spawn(
        kind,
        &task_data.permission_mode,
        &app.codex,
        &cwd,
        provider.as_deref(),
        model,
        task_data.session.reasoning_effort.as_deref(),
        Some(bridge.config.clone()),
        if service.is_none()
            && gateway.is_none()
            && (kind == AgentKind::Codex
                || native_pool
                || task_data.session.provider_id.as_deref().is_some_and(|id| {
                    crate::subscriptions::pinned(id)
                        .is_some_and(|(s, _)| s.native == kind && !id.starts_with("native-"))
                }))
        {
            {
                let spec = subscription.or_else(|| {
                    task_data
                        .session
                        .provider_id
                        .as_deref()
                        .and_then(crate::subscriptions::pinned)
                        .map(|p| p.0)
                });
                let mut env = spec
                    .map(|s| (s.env)(&app, &native_account))
                    .unwrap_or_default();
                if native_pool && kind == AgentKind::Codex {
                    env.push(("CALA_NATIVE_SUBSCRIPTION".into(), "1".into()));
                }
                env
            }
        } else {
            gateway.as_ref().map(|g| g.env.clone()).unwrap_or_default()
        },
        service.as_ref().filter(|_| gateway.is_none()),
    )?;
    let init = rpc.request("initialize",json!({"clientInfo":{"name":"cala","version":env!("CARGO_PKG_VERSION")},"capabilities":{"experimentalApi":true}})).await?;
    rpc.send(json!({"method":"initialized"})).await?;
    let opened = crate::task::config::Config::current(&task_data);
    let (sandbox, policy, reviewer) = match sandbox.as_str() {
        "full_access" => ("danger-full-access", "never", "user"),
        "approve_for_me" => ("workspace-write", "on-request", "auto_review"),
        "ask_for_approval" => ("workspace-write", "on-request", "user"),
        mode => bail!("Unknown permission mode: {mode}"),
    };
    let mut params =
        json!({"cwd":cwd,"sandbox":sandbox,"approvalPolicy":policy,"approvalsReviewer":reviewer});
    if let Some(model) = model {
        params["model"] = json!(model);
    }
    if kind == AgentKind::Codex {
        let mut cursor = None::<String>;
        let default_effort = loop {
            let catalog = rpc.request("model/list", json!({"cursor":cursor})).await?;
            if let Some(selected) = catalog["data"].as_array().and_then(|models| {
                models
                    .iter()
                    .find(|m| model.map_or(m["isDefault"] == true, |id| m["model"] == id))
            }) {
                break selected["defaultReasoningEffort"]
                    .as_str()
                    .map(str::to_owned);
            }
            let Some(next) = catalog["nextCursor"].as_str() else {
                break None;
            };
            cursor = Some(next.to_owned());
        };
        let effort = task_data
            .session
            .reasoning_effort
            .as_deref()
            .or(default_effort.as_deref());
        if let Some(effort) = effort {
            params["config"] = json!({"model_reasoning_effort":effort});
        }
    }
    let method = if let Some(id) = provider.as_ref() {
        params["threadId"] = json!(id);
        "thread/resume"
    } else {
        "thread/start"
    };
    let result = rpc.request(method, params).await?;
    let selected_model = result["model"].as_str().or(model).map(str::to_owned);
    let thread = result["thread"]["id"]
        .as_str()
        .context("Missing provider thread ID")?
        .to_owned();
    if let Some(id) = provider {
        anyhow::ensure!(thread == id, "Provider resumed a different thread");
    }
    if kind == AgentKind::Codex {
        let actual = result["approvalsReviewer"].as_str();
        anyhow::ensure!(
            actual.is_none_or(
                |v| v == reviewer || (v == "guardian_subagent" && reviewer == "auto_review")
            ) && (reviewer == "user" || actual.is_some()),
            "Codex did not confirm the requested reviewer"
        );
        let expected = if sandbox == "danger-full-access" {
            "dangerFullAccess"
        } else {
            "workspaceWrite"
        };
        let actual = result["sandbox"]["type"].as_str();
        anyhow::ensure!(
            actual.is_none_or(|v| v == expected)
                && (sandbox != "danger-full-access" || actual.is_some()),
            "Codex did not confirm the requested sandbox"
        );
        anyhow::ensure!(
            result.get("approvalPolicy").is_none_or(|v| v == policy),
            "Codex changed approval policy"
        );
    }
    let mut effective = json!(opened);
    effective["model"] = json!(selected_model);
    effective["reasoning_effort"] =
        json!(crate::agents::reported::label(&result["reasoningEffort"])
            .or(task_data.session.reasoning_effort.as_deref()));
    app.db.tasks().bind_native_session(&task, &thread)?;
    app.db.0.lock().unwrap().execute(
        "UPDATE sessions SET effective_config=? WHERE task_id=?",
        rusqlite::params![effective.to_string(), task],
    )?;
    app.db.tasks().event(
        &task,
        "session.ready",
        json!({"thread_id":thread,"agent":kind.name(),"model":model,"cwd":cwd,"configuration":effective,"capabilities":rpc.capabilities()}),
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
        rate_meter: None,
        codex_output_watermark: None,
        claude_identity: (kind == AgentKind::Claude && service.is_none() && gateway.is_none())
            .then(|| crate::agents::quota::claude_identity(&init))
            .flatten(),
        thread_config: effective,
        selected_model,
        reset_at: None,
        quota_limited: false,
    };
    let native_source = task_data
        .session
        .provider_id
        .as_deref()
        .and_then(|id| {
            crate::subscriptions::pool(id).or_else(|| crate::subscriptions::pinned(id).map(|p| p.0))
        })
        .filter(|s| s.native == kind && gateway.is_none() && service.is_none());
    let quota_rejection = |error: &anyhow::Error| {
        native_source.is_some_and(|s| {
            error
                .downcast_ref::<RpcRejected>()
                .is_some_and(|e| (s.quota_error)(&e.0))
        })
    };
    if let Some(prompt) = initial {
        if let Err(error) = session.start(prompt, commander).await {
            if gateway.is_some() || service.is_some() || !quota_rejection(&error) {
                return Err(error);
            }
            if let Some(work) = session.usage_limit(exhausted).await? {
                return Ok(work);
            }
        }
    }
    let mut tick = tokio::time::interval(Duration::from_millis(200));
    loop {
        tokio::select! {
            frame=session.rpc.next()=> {
                let frame=frame?;
                if let Some(source)=native_source {
                    let (limited,reset)=(source.quota_frame)(&frame);
                    session.quota_limited |= limited;
                    if reset.is_some(){session.reset_at=reset;}
                }
                let turn=&frame["params"]["turn"];
                let limited=gateway.is_none() && service.is_none() && frame["method"]=="turn/completed" && frame["params"]["threadId"]==session.thread && session.turn.is_some() && turn["id"].as_str()==session.turn.as_deref() && turn["status"]=="failed" && session.quota_limited;
                if limited {
                    session.app.db.tasks().event(&session.task,"agent.frame",frame.clone())?;
                    if let Some(work)=session.usage_limit(exhausted).await?{return Ok(work)}
                    continue;
                }
                session.frame(frame).await?;
            },
            control=rx.recv()=> {
                let control=control.context("Session command channel closed")?;
                if matches!(control.action,Action::Start(_) | Action::Switch(_)){exhausted.clear();}
                let is_start=matches!(control.action,Action::Start(_));
                let result=match control.action {
                    Action::Switch(change)=>{
                        session.rpc.terminate().await?;
                        return session.app.db.tasks().apply_switch(&session.task,&change);
                    }
                    Action::Start(prompt)=>{
                        let current=session.app.db.tasks().get_task(&session.task)?;
                        let retired=match &checkout {Some(c)=>c.retired().await?,None=>false};
                        if retired || crate::task::config::Config::current(&current)!=opened || current.session.native_session_id.as_deref()!=Some(&session.thread)
                            || current.session.provider_id.as_deref().filter(|id| !crate::model_providers::native(id)).map(|id|crate::model_providers::Service::load(&session.app,id,kind)).transpose()? != service {
                            session.rpc.terminate().await?;
                            return Ok((project_dir.clone(),prompt,current.permission_mode,current.session.native_session_id));
                        }
                        session.start(prompt,commander).await
                    },
                    action=>session.control(action).await,
                };
                if is_start && gateway.is_none() && service.is_none() && result.as_ref().is_err_and(|e|quota_rejection(e)){
                    if let Some(reply)=control.reply{let _=reply.send(Ok(json!({"limited":true})));}
                    if let Some(work)=session.usage_limit(exhausted).await?{return Ok(work)}
                    continue;
                }
                // A provider rejection is definitive; transport errors are ambiguous and end the runtime.
                let fatal=result.as_ref().err().filter(|e|e.downcast_ref::<ClientError>().is_none() && e.downcast_ref::<RpcRejected>().is_none()).map(ToString::to_string);
                if is_start {
                    if let Err(error)=&result { session.app.db.tasks().finish(&session.task,"failed",json!({"error":error.to_string()}))?; }
                }
                if let Some(reply)=control.reply { let _=reply.send(result); }
                if let Some(error)=fatal { bail!(error); }
            },
            _=tick.tick()=> {
                if gateway.as_ref().and_then(|g|g.quota_wait.as_ref()).is_some_and(|w|w.load(std::sync::atomic::Ordering::Relaxed)) { session.started=Some(Instant::now()); }
                // Human review time is not execution time. Reset the budget after the last answer.
                if commander && session.started.is_some() && session.app.db.awaiting_worker(&session.task)? {session.started=Some(Instant::now());}
                if !session.pending.values().any(|p|p.params["isBlocking"]!=false) && session.started.is_some_and(|at|at.elapsed().as_secs()>=session.app.timeout) { bail!("Execution timed out"); }
            }
        }
    }
}
impl Session {
    async fn compact(&mut self) -> Result<()> {
        anyhow::ensure!(
            self.turn.is_none() && self.pending.is_empty(),
            "Session is busy"
        );
        self.rpc.begin_compact(&self.thread).await?;
        let mut turn = None;
        let mut cleared = false;
        loop {
            let frame = self.rpc.next().await?;
            let p = &frame["params"];
            if p["threadId"] == self.thread {
                match frame["method"].as_str() {
                    Some("turn/started") if turn.is_none() => {
                        let id = p["turn"]["id"]
                            .as_str()
                            .context("Missing compaction turn ID")?;
                        self.app.db.tasks().event(
                            &self.task,
                            "session.compact.turn",
                            json!({"thread_id":self.thread,"turn_id":id}),
                        )?;
                        turn = Some(id.to_owned());
                    }
                    Some("item/completed" | "thread/compacted")
                        if turn.is_some() && p["turnId"].as_str() == turn.as_deref() =>
                    {
                        cleared |= frame["method"] == "thread/compacted"
                            || p["item"]["type"] == "contextCompaction";
                    }
                    Some("claude/event")
                        if p["event"]["subtype"] == "compact_boundary"
                            && p["event"]["parent_tool_use_id"].is_null()
                            && p["event"]["agent_id"].is_null() =>
                    {
                        cleared = true;
                    }
                    Some("turn/completed")
                        if turn.is_some() && p["turn"]["id"].as_str() == turn.as_deref() =>
                    {
                        self.frame(frame.clone()).await?;
                        if p["turn"]["status"] != "completed" {
                            return Err(client(
                                p["turn"]["error"]["message"]
                                    .as_str()
                                    .unwrap_or("Compaction did not complete"),
                            ));
                        }
                        if self.rpc.kind == AgentKind::Claude && !cleared {
                            return Err(client("Claude did not confirm a compaction boundary"));
                        }
                        if !cleared {
                            self.app.db.tasks().event(
                                &self.task,
                                "session.compact.clear",
                                json!({"thread_id":self.thread}),
                            )?;
                        }
                        return Ok(());
                    }
                    _ => {}
                }
            }
            self.frame(frame).await?;
        }
    }
    async fn usage_limit(
        &mut self,
        exhausted: &mut HashMap<String, Option<i64>>,
    ) -> Result<Option<crate::task::handoff::Work>> {
        let task = self.app.db.tasks().get_task(&self.task)?;
        exhausted.insert(task.session.account.clone(), self.reset_at);
        let requested_model = task.session.model.as_deref().or_else(|| {
            (self.rpc.kind != AgentKind::Claude)
                .then_some(self.selected_model.as_deref())
                .flatten()
        });
        if let Some(change) =
            crate::agents::accounts::fallback(&self.app, &task, requested_model, exhausted).await?
        {
            self.rpc.terminate().await?;
            return self
                .app
                .db
                .tasks()
                .apply_switch(&self.task, &change)
                .map(Some);
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs() as i64;
        let retry = exhausted
            .iter()
            .filter_map(|(id, time)| time.filter(|t| *t > now).map(|t| (id.as_str(), t)))
            .min_by_key(|(_, t)| *t);
        self.app
            .db
            .tasks()
            .pause_for_quota(&self.task, self.selected_model.as_deref(), retry)?;
        self.turn = None;
        self.pending.clear();
        self.started = None;
        Ok(None)
    }

    async fn start(&mut self, prompt: String, commander: bool) -> Result<Value> {
        self.quota_limited = false;
        let mut input = prompt;
        if let Some(records) = self.app.db.tasks().handoff(&self.task)? {
            let guide="Earlier session history follows. Use read_session_history for omitted records. Check the workspace before repeating interrupted actions.";
            let mut injected = false;
            if self.rpc.kind == AgentKind::Codex {
                let mut items = vec![
                    json!({"type":"message","role":"user","content":[{"type":"input_text","text":guide}]}),
                ];
                for record in &records {
                    let assistant = matches!(
                        record["role"].as_str(),
                        Some("assistant" | "assistant_delta")
                    );
                    let text = if assistant || record["role"] == "user" {
                        record["text"].clone()
                    } else {
                        json!(record.to_string())
                    };
                    items.push(json!({"type":"message","role":if assistant{"assistant"}else{"user"},"content":[{"type":if assistant{"output_text"}else{"input_text"},"text":text}]}));
                }
                match self
                    .rpc
                    .request(
                        "thread/inject_items",
                        json!({"threadId":self.thread,"items":items}),
                    )
                    .await
                {
                    Ok(_) => {
                        self.app.db.tasks().history_injected(&self.task)?;
                        injected = true;
                    }
                    Err(error) if error.downcast_ref::<RpcRejected>().is_some() => {}
                    Err(error) => return Err(error),
                }
            }
            if !injected {
                input = format!(
                    "{guide}\n{}\n\nCurrent request:\n{input}",
                    serde_json::to_string(&records)?
                );
            }
        }
        if commander {
            input=format!("Act as commander. Use create_task for independent assignments in this Topic. Use rework_task with the original task_id for revisions. Review worker results before reporting completion.\n\n{input}");
        }
        self.control(Action::Start(input)).await
    }
    async fn control(&mut self, action: Action) -> Result<Value> {
        match action {
            Action::Switch(_) => unreachable!("Handled by runtime supervisor"),
            Action::Start(prompt) => {
                if self.turn.is_some() {
                    return Err(client("A turn is already active"));
                }
                let meter = matches!(
                    self.rpc.kind,
                    AgentKind::Codex | AgentKind::Agy | AgentKind::OpenCode
                )
                .then(|| crate::agents::output_rate::Meter::start(self.codex_output_watermark));
                let result = self
                    .rpc
                    .request(
                        "turn/start",
                        json!({"threadId":self.thread,"input":crate::attachments::input(&self.app.data,&prompt),"effort":self.thread_config["reasoning_effort"]}),
                    )
                    .await?;
                let turn = result["turn"]["id"]
                    .as_str()
                    .context("Missing active turn ID")?
                    .to_owned();
                if self.rpc.kind == AgentKind::Codex {
                    // A model/rerouted report describes only the preceding turn.
                    self.persist_report(&self.thread_config)?;
                }
                self.app.db.tasks().active_turn(&self.task, &turn)?;
                self.app.db.tasks().event(
                    &self.task,
                    "turn.started",
                    json!({"thread_id":self.thread,"turn_id":turn,"agent":self.thread_config["agent"],"provider_id":self.thread_config["provider_id"],"model":self.thread_config["model"]}),
                )?;
                self.rate_meter = meter;
                self.turn = Some(turn);
                self.summary.clear();
                self.started = Some(Instant::now());
                Ok(result)
            }
            Action::Compact(id) => {
                let timeout = Duration::from_secs(self.app.timeout);
                let result = tokio::time::timeout(timeout, self.compact())
                    .await
                    .map_err(|_| anyhow!("Compaction timed out before completion was confirmed"))
                    .and_then(|r| r);
                let op = match &result {
                    Ok(()) => json!({"id":id,"status":"succeeded","error":null}),
                    Err(e) => json!({"id":id,"status":"failed","error":e.to_string()}),
                };
                self.app
                    .db
                    .tasks()
                    .event(&self.task, "session.compact", op.clone())?;
                result?;
                Ok(op)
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
                let result=self.rpc.request("turn/steer",json!({"threadId":self.thread,"expectedTurnId":turn,"input":crate::attachments::input(&self.app.data,&prompt)})).await?;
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
                let public_reply = &response;
                let response =
                    crate::agents::interaction::decode(&pending.method, &pending.params, &response)
                        .map_err(|e| client(&e.to_string()))?;
                let wire_response =
                    crate::agents::response(&pending.method, &pending.params, &response)
                        .map_err(|e| client(&e.to_string()))?;
                let rpc_id = pending.rpc_id.clone();
                let private = crate::agents::interaction::secret(&pending.method, &pending.params);
                let public_reply = (!private).then_some(public_reply);
                let response = if private {
                    json!({"redacted":true})
                } else {
                    response
                };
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
                    .answered(&self.task, &request, public_reply)?;
                self.pending.remove(&request);
                if let Some(meter) = &mut self.rate_meter {
                    meter.blocking(format!("request:{request}"), false);
                }
                if self.pending.is_empty() {
                    self.started = Some(Instant::now());
                }
                Ok(json!({"request_id":request,"status":"answered"}))
            }
        }
    }
    fn persist_report(&self, config: &Value) -> Result<()> {
        self.app.db.0.lock().unwrap().execute(
            "UPDATE sessions SET effective_config=? WHERE task_id=? AND provider_id=?",
            rusqlite::params![config.to_string(), self.task, self.thread],
        )?;
        Ok(())
    }

    async fn frame(&mut self, mut frame: Value) -> Result<()> {
        let p = &frame["params"];
        if self.rpc.kind == AgentKind::Codex
            && p["threadId"] == self.thread
            && frame["method"] == "thread/tokenUsage/updated"
        {
            if let Some(total) = p["tokenUsage"]["total"]["outputTokens"].as_u64() {
                self.codex_output_watermark = Some(total);
            }
        }
        if self.turn.is_some() && p["threadId"] == self.thread {
            let method = frame["method"].as_str().unwrap_or_default();
            if method == "turn/completed" && p["turn"]["id"].as_str() == self.turn.as_deref() {
                if let Some(meter) = self.rate_meter.take() {
                    if let Some(sample) =
                        meter.finish(self.rpc.kind, &self.thread, &p["turn"]).await
                    {
                        frame["calaOutputRate"] = json!(sample);
                    }
                }
            } else if p["turnId"].as_str() == self.turn.as_deref() {
                if let Some(meter) = &mut self.rate_meter {
                    meter.frame(self.rpc.kind, method, p);
                }
            }
        }
        let method = frame["method"]
            .as_str()
            .context("App-server event missing method")?;
        let params = &frame["params"];
        if let Some(identity) = &self.claude_identity {
            crate::agents::quota::observe_claude(
                &self.app.claude_quota,
                identity,
                &params["event"],
            );
        }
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
            if params["isBlocking"] != false {
                if let Some(meter) = &mut self.rate_meter {
                    meter.blocking(format!("request:{request}"), true);
                }
            }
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
        if let Some((model, effort)) =
            crate::agents::reported::update(self.rpc.kind, method, params, self.turn.as_deref())
        {
            let mut reported = self.thread_config.clone();
            if let Some(model) = model {
                reported["model"] = json!(model);
            }
            reported["reasoning_effort"] = json!(effort);
            self.persist_report(&reported)?;
            if method != "model/rerouted" {
                self.selected_model = reported["model"].as_str().map(str::to_owned);
                self.thread_config = reported;
            }
        }
        self.app
            .db
            .tasks()
            .event(&self.task, "agent.frame", frame.clone())?;
        if method == "serverRequest/resolved" {
            let request = self
                .pending
                .iter()
                .find(|(_, p)| p.rpc_id == params["requestId"])
                .map(|(id, _)| id.clone());
            if let Some(request) = request {
                self.app.db.tasks().expire_request(&self.task, &request)?;
                self.pending.remove(&request);
                if let Some(meter) = &mut self.rate_meter {
                    meter.blocking(format!("request:{request}"), false);
                }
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
