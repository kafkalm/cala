use crate::{
    agents::stdio::RpcRejected,
    agents::{Agent, AgentKind},
    App,
};
use anyhow::{anyhow, bail, Context, Result};
use futures_util::future::{BoxFuture, FutureExt, Shared};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::{mpsc, oneshot, watch};

pub type Sessions = Mutex<HashMap<String, mpsc::Sender<Control>>>;
pub enum Action {
    Continue(Box<crate::task::repository::Continuation>),
    Clear,
    Predict(String),
    ContextUsage,
    Compact(String),
    CancelCompact(String),
    Start(String),
    Switch(crate::task::handoff::Switch),
    Steer {
        prompt: String,
        references: Vec<crate::task::references::MessageReference>,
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
struct Prediction {
    turn: String,
    result: Option<Shared<BoxFuture<'static, Value>>>,
}

impl Prediction {
    // Reopening the same turn or pairing another device shares even a pending sample.
    async fn request(&mut self, agent: &mut Agent) -> Shared<BoxFuture<'static, Value>> {
        if let Some(result) = &self.result {
            return result.clone();
        }
        let turn = self.turn.clone();
        let response = agent.sample_reply(&turn).await.ok();
        let result = async move {
            let Some(rx) = response else {
                return Value::Null;
            };
            let Ok(Ok(frame)) = tokio::time::timeout(Duration::from_secs(15), rx).await else {
                return Value::Null;
            };
            let sample = &frame["result"];
            if sample["sourceTurnId"] != turn {
                return Value::Null;
            }
            match sample["text"].as_str().map(str::trim) {
                Some(text)
                    if !text.is_empty()
                        && text != "NONE"
                        && text.lines().count() == 1
                        && text.chars().count() <= 160 =>
                {
                    json!(text)
                }
                _ => Value::Null,
            }
        }
        .boxed()
        .shared();
        self.result = Some(result.clone());
        result
    }
}

struct Session {
    prediction: Option<Prediction>,
    app: Arc<App>,
    task: String,
    rpc: Agent,
    transcript: Option<std::path::PathBuf>,
    thread: String,
    turn: Option<String>,
    pending: HashMap<String, Pending>,
    summary: String,
    deltas: crate::task::repository::DeltaStream,
    rate_meter: Option<crate::agents::output_rate::Meter>,
    output_watermark: Option<u64>,
    thread_config: Value,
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
    mut recovery: Value,
) {
    let mut active = None;
    let mut queued = None;
    let result: Result<()> = tokio::select! {
        result = async {
            let mut work = work;
            let mut initial = None;
            let mut exhausted=HashMap::new();
            loop {
                let next = serve(app.clone(), task.clone(), work, &mut rx,
                    (initial.take(), recovery.take(), &mut queued), &mut exhausted, &mut active).await?;
                active = None;
                match next {
                    Some(mut next) => {
                        initial = Some(Action::Start(std::mem::take(&mut next.1)));
                        work = next;
                    }
                    None => {
                        exhausted.clear();
                        let control = loop {
                            let Some(control) = super::idle::retire(&app.sessions, &task, &mut rx, ||app.db.tasks().clear_context(&task)) else {
                                return Ok(());
                            };
                            if let Action::Continue(request) = &control.action {
                                if control.reply.as_ref().is_none_or(|r|r.is_closed()) { continue }
                                if app.db.tasks().get_task(&task)?.session.native_session_id.as_ref()!=Some(&request.thread){
                                    if let Some(reply)=control.reply {let _=reply.send(Err(anyhow!("Session changed while preparing reply")));}
                                    continue
                                }
                            }
                            break control;
                        };
                        if let Action::Switch(change) = control.action {
                            work = app.db.tasks().apply_switch(&task, &change)?;
                            initial = Some(Action::Start(std::mem::take(&mut work.1)));
                        } else {
                            work = crate::task::repository::Repository::resume_on(&app.db.0.lock().unwrap(), &task)?;
                            queued = Some(control);
                        }
                    }
                }
            }

        } => result,
        _ = shutdown.wait_for(|value| *value) => Err(anyhow!("Host shutting down")),
    };
    if let Some(mut session) = active {
        let _ = session.close().await;
    }
    // Idle retirement already detached this runtime. Another reply may
    // already own the same task ID.
    let Err(error) = result else { return };
    // Match launch's lock order; no new claim can race this runtime's final state write.
    let mut sessions = app.sessions.lock().unwrap();
    sessions.remove(&task);
    for control in queued
        .into_iter()
        .chain(std::iter::from_fn(|| rx.try_recv().ok()))
    {
        if let Some(reply) = control.reply {
            let _ = reply.send(Err(anyhow!("{error:#}")));
        }
    }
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
    if let Err(error) = app
        .db
        .tasks()
        .finish(&task, "failed", json!({"error":error.to_string()}))
    {
        eprintln!("Cannot persist runtime failure: {error}");
    }
}

async fn serve(
    app: Arc<App>,
    task: String,
    (cwd, _, sandbox, provider): (String, String, String, Option<String>),
    rx: &mut mpsc::Receiver<Control>,
    (initial, mut data, queued): (Option<Action>, Value, &mut Option<Control>),
    exhausted: &mut HashMap<String, Option<i64>>,
    active: &mut Option<Session>,
) -> Result<Option<crate::task::handoff::Work>> {
    let mut activity = app.awake.work();
    let task_data = app.db.tasks().get_task(&task)?;
    let kind = AgentKind::parse(&task_data.session.agent)?;
    if let Some(id) = task_data.session.provider_id.as_deref() {
        crate::model_providers::validate(&app.db.0.lock().unwrap(), id, kind.name())?;
    }
    // A new Task can reuse a previously cleaned Topic tree, even after
    // clearing its own native thread. Only first use may create a new branch.
    let mut reuse = provider.is_some();
    if let Some(tree) = task_data.worktree.as_ref().filter(|_| !reuse) {
        let precreated = tree.file_name().is_some_and(|name| {
            let name = name.to_string_lossy();
            name.starts_with("race-") || name.starts_with("session-")
        });
        reuse = precreated
            || app.db.0.lock().unwrap().query_row(
                "SELECT EXISTS(SELECT 1 FROM task_execution x JOIN tasks t ON t.id=x.task_id
             WHERE t.topic_id=? AND x.worktree=? AND EXISTS(SELECT 1 FROM events
             WHERE task_id=t.id AND kind='session.ready'))",
                rusqlite::params![task_data.topic_id, tree.to_str()],
                |row| row.get(0),
            )?;
    }
    let project_dir = cwd.clone();
    let (cwd, checkout) = match &task_data.worktree {
        Some(tree) if !crate::worktree::git_available().await? => {
            // A resumed session must never silently switch away from its checkout.
            anyhow::ensure!(
                !reuse && !tree.try_exists()?,
                "Install Git to continue this existing worktree session"
            );
            app.db.0.lock().unwrap().execute(
                "UPDATE task_execution SET worktree=NULL WHERE task_id=?",
                [&task],
            )?;
            (cwd, None)
        }
        Some(tree) => {
            let (fetch,base): (bool,Option<String>) = app.db.0.lock().unwrap().query_row(
                "SELECT fetch_before_create,(SELECT oid FROM topic_git_base WHERE topic_id=?) FROM worktree_settings",
                [&task_data.topic_id],
                |r| Ok((r.get(0)?,r.get(1)?)),
            )?;
            let (cwd, checkout) = app
                .worktrees
                .prepare_agent(&cwd, tree, fetch, base.as_deref(), reuse)
                .await?;
            if let Some(oid) = &checkout.initial_head {
                app.db.save_git_base(&task_data.topic_id, oid)?;
            }
            (cwd, Some(checkout))
        }
        None => (cwd, None),
    };
    let connection = task_data.session.provider_id.as_deref();
    // Recreate the same ACP profile on resume even if the catalog changed.
    let requested = task_data.session.model.as_deref().or_else(|| {
        if provider.is_some()
            && matches!(kind, AgentKind::Pi | AgentKind::Dsh)
            && connection.is_some_and(|id| !crate::model_providers::native(id))
        {
            task_data.session.effective_config.as_ref()?["model"].as_str()
        } else {
            None
        }
    });
    let (service, model) =
        crate::model_providers::Service::selection(&app, kind, connection, requested).await?;
    let model = model.as_deref();
    let subscription = task_data
        .session
        .provider_id
        .as_deref()
        .and_then(crate::subscriptions::pool);
    let native_account = if let Some(source) = subscription {
        let account = if provider.is_some() {
            crate::agents::accounts::catalog(
                &app,
                source,
                &task_data.session.account,
                model,
                task_data.session.reasoning_effort.as_deref(),
                task_data.session.service_tier.as_deref(),
            )
            .await?;
            task_data.session.account.clone()
        } else {
            crate::agents::accounts::first_available(
                &app,
                source.id,
                model,
                task_data.session.reasoning_effort.as_deref(),
                task_data.session.service_tier.as_deref(),
                Some(&task_data.session.account),
            )
            .await?
        };
        app.db.0.lock().unwrap().execute(
            "UPDATE task_accounts SET account=? WHERE task_id=?",
            rusqlite::params![account, task],
        )?;
        account
    } else {
        task_data.session.account.clone()
    };
    // Resolve against this account, not the union used to populate the picker.
    // A resumed Codex thread may still contain more text than the new model
    // accepts. Compact with its previous profile before opening the smaller one.
    let requested_window = task_data.session.context_window;
    let changing = kind == AgentKind::Codex
        && provider.is_some()
        && task_data.status == "running"
        && task_data.session.effective_config.is_none();
    let used = if changing {
        app.db.task_metrics(&task)?["session"]["context_usage"]["used_tokens"].as_u64()
    } else {
        None
    };
    let resolve_window = |model, requested| {
        crate::model_providers::codex::session_window(
            &app,
            connection.unwrap_or("native-codex"),
            &native_account,
            model,
            requested,
        )
    };
    let target = if requested_window.is_some() {
        Some(resolve_window(model, requested_window).await?)
    } else if used.is_some() {
        resolve_window(model, None).await.ok()
    } else {
        None
    };
    let before = if used
        .zip(target)
        .is_some_and(|(used, window)| used >= window.usable())
    {
        let body: String = app.db.0.lock().unwrap().query_row(
            "SELECT payload FROM events WHERE task_id=? AND kind='session.ready' ORDER BY id DESC LIMIT 1",
            [&task], |r|r.get(0))?;
        let ready: Value = serde_json::from_str(&body)?;
        anyhow::ensure!(
            ready["thread_id"].as_str() == provider.as_deref(),
            "Cannot identify the previous context window"
        );
        Some(ready)
    } else {
        None
    };
    let model = before
        .as_ref()
        .and_then(|v| v["configuration"]["model"].as_str())
        .or(model);
    let context_window = if let Some(ready) = &before {
        if let Some(n) = ready["configuration"]["context_window"].as_u64() {
            Some(resolve_window(model, Some(n)).await?)
        } else {
            None
        }
    } else {
        target.filter(|_| requested_window.is_some())
    };
    let mut env = crate::subscriptions::session_env(
        &app,
        kind,
        task_data.session.provider_id.as_deref(),
        &native_account,
    );
    let _cli = crate::agent_cli::task(&app, &mut env, &task_data)?;
    let fork = if provider.is_none() && kind == AgentKind::Codex {
        if task_data.fork_from.is_some() {
            app.db.tasks().codex_fork(&task, &native_account)?
        } else {
            app.db.tasks().external_fork(&task, &native_account)?
        }
    } else {
        None
    };
    let handoff = || {
        let (app, task) = (app.clone(), task.clone());
        tokio::task::spawn_blocking(move || app.db.handoff(&task))
    };
    let mut history = if fork.is_none() {
        handoff().await??
    } else {
        None
    };
    if kind != AgentKind::Codex {
        if let Some(records) = history.take() {
            data["history"] = records.into();
        }
    }
    let mut guide = crate::agent_cli::instructions(&env).context("Missing Cala session skill")?;
    if task_data.race_state.as_deref() == Some("candidate") {
        if let Some(items) =
            crate::api::races::acceptance::for_task(&app.db.0.lock().unwrap(), &task)?
        {
            data["acceptance"] = items;
            guide.push_str("\nMeet the agreed criteria in Cala acceptance context. Include specific verification evidence for each in your final answer.");
        }
    }
    let project = if matches!(kind, AgentKind::Codex | AgentKind::Claude) {
        let (name, topic): (String, String) = app.db.0.lock().unwrap().query_row(
            "SELECT p.name, t.title FROM topics t JOIN projects p ON p.id=t.project_id WHERE t.id=?",
            [&task_data.topic_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        Some(crate::agents::TaskProject {
            root: project_dir.clone(),
            name,
            title: crate::task::session_title(&topic, &task_data.title),
        })
    } else {
        None
    };
    let claude_dir = if kind == AgentKind::Claude {
        super::history::native::claude_dir(&env, &cwd)
    } else {
        None
    };
    let mut rpc = Agent::spawn(
        kind,
        &task_data.permission_mode,
        &cwd,
        crate::agents::SessionOptions {
            project,
            saved: provider.as_deref(),
            model,
            reasoning_effort: task_data.session.reasoning_effort.as_deref(),
            service_tier: task_data.session.service_tier.as_deref(),
            context_window,
            tools: Some(crate::agents::Tools::Mcp(
                crate::agent_mcp::Bridge::preview(&app, task.clone()),
            )),
            instructions: crate::agents::Instructions::new(guide, data),
            env,
            service: service.as_ref().map(|service| (&app, service)),
            ..Default::default()
        },
    )
    .await?;
    let pid = rpc.pid();
    let process = app
        .processes
        .register(&task, crate::processes::Kind::Agent, pid);
    let mut opened = crate::task::config::Config::current(&task_data);
    let result = match rpc
        .open_from(&sandbox, provider.as_deref(), model, fork.as_ref())
        .await
    {
        Err(error)
            if fork.is_some()
                && task_data.fork_from.is_some()
                && error.is::<crate::agents::stdio::RpcRejected>() =>
        {
            history = handoff().await??;
            rpc.open_thread(&sandbox, None, model).await?
        }
        result => result?,
    };
    let selected_model = result["model"].as_str().or(model).map(str::to_owned);
    let thread = rpc.thread_id().to_owned();
    if let Some((parent, _)) = &fork {
        anyhow::ensure!(thread != *parent, "Unable to create an independent session");
    }
    let mut effective = json!(opened);
    effective["model"] = json!(selected_model);
    if let Some(window) = context_window {
        effective["context_window"] = window.raw.into();
        effective["context_limit_tokens"] = window.usable().into();
    }
    effective["reasoning_effort"] =
        json!(crate::agents::reported::label(&result["reasoningEffort"])
            .or(task_data.session.reasoning_effort.as_deref()));
    if let Some(saved) = provider.as_deref() {
        anyhow::ensure!(thread == saved, "Agent resumed a different conversation");
    }
    app.db.tasks().bind_native_session(&task, &thread)?;
    let transcript = super::history::native::path(kind, claude_dir, &thread, &result);
    if let Some(records) = history {
        if rpc.inject_history(&records).await? {
            app.db.tasks().history_injected(&task)?;
        }
    }
    let session = active.insert(Session {
        prediction: None,
        transcript,
        app: app.clone(),
        task,
        rpc,
        thread,
        turn: None,
        pending: HashMap::new(),
        summary: String::new(),
        deltas: Default::default(),
        rate_meter: None,
        output_watermark: None,
        thread_config: effective,
        selected_model,
        reset_at: None,
        quota_limited: false,
    });
    if provider.is_some() {
        session.sync_history().await?;
    }
    if before.is_some() {
        // On a warm reopen the pending Start is in initial. On a cold launch
        // the same Start was queued by enqueue_start before this task ran.
        let start = match initial {
            Some(action) => action,
            None => {
                rx.recv()
                    .await
                    .context("Session closed before resize")?
                    .action
            }
        };
        let Action::Start(prompt) = start else {
            bail!("Context resize interrupted")
        };
        let id = uuid::Uuid::new_v4().to_string();
        session.app.db.tasks().event(
            &session.task,
            "session.compact",
            json!({"id":id,"status":"running"}),
        )?;
        let result = session.control(Action::Compact(id), rx).await?;
        anyhow::ensure!(result["status"] == "succeeded", "Context resize cancelled");
        if let Some(used) = session.app.db.task_metrics(&session.task)?["session"]["context_usage"]
            ["used_tokens"]
            .as_u64()
        {
            anyhow::ensure!(
                target.is_some_and(|w| used < w.usable()),
                "Compacted context still exceeds the window. Select a larger window or Auto."
            );
        }
        session.close().await?;
        return Ok(Some((
            project_dir,
            prompt,
            task_data.permission_mode,
            provider,
        )));
    }
    session.ready(&cwd, model, &native_account)?;
    let native_source = task_data
        .session
        .provider_id
        .as_deref()
        .and_then(|id| {
            crate::subscriptions::pool(id).or_else(|| crate::subscriptions::pinned(id).map(|p| p.0))
        })
        .filter(|s| s.native == kind && service.is_none());
    let quota_rejection = |error: &anyhow::Error| {
        native_source.is_some_and(|s| {
            error
                .downcast_ref::<RpcRejected>()
                .is_some_and(|e| (s.quota_error)(&e.0))
        })
    };
    // Automatic retries keep track of exhausted accounts across launches.
    if let Some(action) = initial {
        if let Err(error) = session.control(action, rx).await {
            if service.is_some() || !quota_rejection(&error) {
                return Err(error);
            }
            if let Some(work) = session.usage_limit(exhausted).await? {
                return Ok(Some(work));
            }
        }
    }
    let timeout = Duration::from_secs(session.app.session_idle_secs);
    let can_park = !timeout.is_zero()
        && session.rpc.can_park()
        && crate::task::compact::can_resume(&session.app.db.0.lock().unwrap(), &session.task, 0)?;
    let mut idle = super::idle::Deadline::default();
    let mut used_repl = false;
    let mut reported = None;
    let host = session.app.clone();
    let processes = &host.processes;
    let mut checking: Option<BoxFuture<'_, _>> = None;
    let mut fresh = provider.is_some() && session.turn.is_none();
    let mut background = super::idle::Background::default();
    loop {
        let blocked = session
            .pending
            .values()
            .any(|p| p.params["isBlocking"] != false);
        // The first Start is already queued during launch. Don't briefly drop the
        // assertion between opening the provider and submitting that turn.
        if rx.is_empty() {
            activity.set_active(background.active() || (session.turn.is_some() && !blocked));
        }
        let due = idle.update(
            can_park
                && session.turn.is_none()
                && session.pending.is_empty()
                && !session.quota_limited
                && !background.active(),
            timeout,
        );
        if due.is_none() {
            checking = None;
        }
        let state = if !can_park {
            "disabled_or_unsupported"
        } else if due.is_none() {
            "native_busy"
        } else if idle.retrying() {
            "child_or_rpc_busy"
        } else {
            "idle"
        };
        if reported != Some((state, due)) {
            process.note(state, due);
            reported = Some((state, due));
        }
        tokio::select! {
            frame=session.rpc.next()=> {
                let frame=frame?;
                if can_park || cfg!(target_os = "macos") { background.observe(&session.thread,&frame); }
                if can_park {
                    let item = &frame["params"]["item"];
                    if kind == AgentKind::Codex && matches!(frame["method"].as_str(),Some("item/started"|"item/completed"))
                        && matches!(item["type"].as_str(),Some("mcpToolCall"|"dynamicToolCall")) {
                        // MCP server aliases are user configurable. Only our own stateless
                        // relay can be excluded without guessing which tool a name denotes.
                        used_repl |= item["type"] == "dynamicToolCall" || item["server"] != "cala_ui";
                        checking=None;
                    }
                }
                if let Some(source)=native_source {
                    let (limited,reset)=(source.quota_frame)(&frame);
                    session.quota_limited |= limited;
                    if reset.is_some(){session.reset_at=reset;}
                }
                let turn=&frame["params"]["turn"];
                let terminal=frame["method"]=="turn/completed" && frame["params"]["threadId"]==session.thread && session.turn.is_some() && turn["id"].as_str()==session.turn.as_deref();
                if terminal && turn["status"]=="completed" {
                    session.rpc.record_api_success(&session.app, service.as_ref(), model.or(session.selected_model.as_deref()));
                }
                let limited=service.is_none() && terminal && turn["status"]=="failed" && session.quota_limited;
                if limited {
                    session.app.db.tasks().event(&session.task,"agent.frame",&frame)?;
                    if let Some(work)=session.usage_limit(exhausted).await?{return Ok(Some(work))}
                    continue;
                }
                session.frame(frame).await?;
            },
            control=async {if queued.is_some() {queued.take()} else {rx.recv().await}}=> {
                let Some(mut control) = control else {
                    session.rpc.retire().await;
                    return Ok(None);
                };
                if matches!(control.action, Action::Predict(_) | Action::ContextUsage) {
                    if idle.expired() || checking.is_some() {
                        if let Some(reply) = control.reply { let _ = reply.send(Ok(Value::Null)); }
                        continue
                    }
                } else {
                    checking = None;
                    idle.update(false,timeout);
                }
                if let Action::Continue(request)=control.action {
                    let Some(reply)=control.reply.take() else {continue};
                    if reply.is_closed() { continue; }
                    if !fresh {
                        if let Err(error) = session.sync_history().await {
                            let _=reply.send(Err(error));
                            continue
                        }
                    }
                    let accepted = {
                        let _lock = host.sessions.lock().unwrap();
                        if reply.is_closed() || *host.shutdown.borrow() {continue}
                        host.db.tasks().accept_reply(&session.task,&request)
                    };
                    let agent_prompt = match accepted {
                        Ok((result, prompt)) => {
                            let _ = reply.send(Ok(result));
                            prompt
                        }
                        Err(err) => {
                            let _ = reply.send(Err(err));
                            continue;
                        }
                    };
                    control.action = Action::Start(agent_prompt);
                }
                fresh=false;
                if matches!(control.action,Action::Start(_) | Action::Switch(_)){exhausted.clear();}
                if let Action::Clear = control.action {
                    // Serialize with native restore and retire before accepting another turn.
                    let result = session.app.db.tasks().clear_context(&session.task);
                    let cleared = result.is_ok();
                    if let Some(reply) = control.reply { let _ = reply.send(result); }
                    if cleared {
                        session.rpc.retire().await;
                        return Ok(None);
                    }
                    continue;
                }
                if let Action::ContextUsage = control.action {
                    // Counting can take seconds. Leave the session loop free for approvals and output.
                    let Some(reply) = control.reply else { continue };
                    let response = session.rpc.claude_context_usage().await;
                    tokio::spawn(async move {
                        let value = match response {
                            Ok(rx) => tokio::time::timeout(Duration::from_secs(12), rx).await
                                .ok().and_then(Result::ok).map(|mut frame| frame["result"].take()),
                            Err(_) => None,
                        };
                        let _ = reply.send(Ok(value.unwrap_or(Value::Null)));
                    });
                    continue;
                }
                if let Action::Predict(turn) = control.action {
                    let Some(reply) = control.reply else { continue };
                    if let Some(sample) = session.prediction.as_mut().filter(|p| p.turn == turn) {
                        let result = sample.request(&mut session.rpc).await;
                        tokio::spawn(async move { let _ = reply.send(Ok(result.await)); });
                    } else {
                        let _ = reply.send(Ok(Value::Null));
                    }
                    continue;
                }
                let is_start=matches!(control.action,Action::Start(_));
                if is_start || matches!(control.action, Action::Compact(_) | Action::Switch(_)) {
                    activity.set_active(true);
                }
                let result=match control.action {
                    Action::Switch(change)=>{
                        session.close().await?;
                        return session.app.db.tasks().apply_switch(&session.task,&change).map(Some);
                    }
                    Action::Start(prompt)=>{
                        let current=session.app.db.tasks().get_task(&session.task)?;
                        let retired=match &checkout {Some(c)=>c.retired().await?,None=>false};
                        let next=crate::task::config::Config::current(&current);
                        let mut launch=opened.clone();
                        // Codex accepts effort on turn/start without reopening the native thread.
                        if kind==AgentKind::Codex {
                            launch.reasoning_effort.clone_from(&next.reasoning_effort);
                            launch.service_tier.clone_from(&next.service_tier);
                        }
                        let reopen=retired || launch!=next || current.session.native_session_id.as_deref()!=Some(&session.thread)
                            || current.session.provider_id.as_deref().filter(|id| !crate::model_providers::native(id)).map(|id|crate::model_providers::Service::load(&session.app,id,kind)).transpose()? != service;
                        let changed=next.reasoning_effort!=opened.reasoning_effort;
                        let speed_changed=next.service_tier!=opened.service_tier;
                        if !reopen && (changed || speed_changed) {
                            if let Some(source)=subscription {
                                crate::agents::accounts::catalog(&session.app,source,&native_account,model,next.reasoning_effort.as_deref(),next.service_tier.as_deref()).await?;
                            }
                        }
                        let effort=if !reopen && changed {
                            session.rpc.codex_effort(model,next.reasoning_effort.clone()).await?
                        } else {None};
                        if reopen || (changed && effort.is_none()) {
                            session.close().await?;
                            return Ok(Some((project_dir.clone(),prompt,current.permission_mode,current.session.native_session_id)));
                        }
                        session.rpc.service_tier.clone_from(&next.service_tier);
                        let result=session.start(prompt,effort.as_deref()).await;
                        if (changed || speed_changed) && result.is_ok() {
                            if let Some(tier)=&next.service_tier {
                                session.thread_config["service_tier"]=json!(tier);
                            } else if let Some(config)=session.thread_config.as_object_mut() {
                                config.remove("service_tier");
                            }
                            opened=next;
                            session.ready(&cwd,model,&native_account)?;
                        }
                        result
                    },
                    action=>session.control(action, rx).await,
                };
                if is_start && service.is_none() && result.as_ref().is_err_and(quota_rejection){
                    if let Some(reply)=control.reply{let _=reply.send(Ok(json!({"limited":true})));}
                    if let Some(work)=session.usage_limit(exhausted).await?{return Ok(Some(work))}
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
            _=async {checkout.as_ref().unwrap().retirement_requested().await}, if checkout.is_some() => {
                idle.expedite();
            }
            _=async {tokio::time::sleep_until(due.unwrap()).await}, if due.is_some() && checking.is_none() => {
                if session.rpc.quiet() {
                    checking=Some(processes.release_check(pid, kind==AgentKind::Codex && !used_repl).boxed());
                } else {
                    idle.defer();
                }
            }
            result=async {checking.as_mut().unwrap().await}, if checking.is_some() => {
                checking=None;
                let Some(children)=result else {idle.defer();continue};
                let closing={
                    let _lock=host.sessions.lock().unwrap();
                    queued.is_none() && rx.is_empty() && session.rpc.quiet() && !*host.shutdown.borrow()
                        && crate::task::compact::can_resume(&host.db.0.lock().unwrap(), &session.task, 0)?
                };
                if !closing {idle.defer();continue}
                process.note("closing",None);
                let exit=async {
                    session.rpc.drain_exit().await?;
                    processes.wait_children(children).await;
                    Ok::<_,anyhow::Error>(())
                };
                tokio::pin!(exit);
                match tokio::time::timeout(Duration::from_secs(3),&mut exit).await {
                    Ok(status)=>status?,
                    Err(_)=>{
                        process.note("exit_timeout",None);
                        eprintln!("Session {} still closing after 3s",session.task);
                        let _waiting=processes.waiting(&session.task);
                        exit.await?;
                    }
                }
                return Ok(None)
            }
        }
    }
}
impl Session {
    fn ready(&self, cwd: &str, model: Option<&str>, account: &str) -> Result<()> {
        // Keep changes readable even when the previous turn falls outside the history page.
        let previous: Option<String> = {
            let db = self.app.db.0.lock().unwrap();
            let previous = db.query_row(
                "SELECT (SELECT payload->'$.configuration' FROM events
                 WHERE task_id=? AND kind='session.ready' ORDER BY id DESC LIMIT 1)",
                [&self.task],
                |row| row.get(0),
            )?;
            db.execute(
                "UPDATE sessions SET effective_config=? WHERE task_id=?",
                rusqlite::params![self.thread_config.to_string(), self.task],
            )?;
            previous
        };
        let mut ready = json!({"thread_id":self.thread,"account":account,"agent":self.rpc.kind.name(),"model":model,"cwd":cwd,
            "configuration":self.thread_config,"capabilities":self.rpc.capabilities()});
        if let Some(before) = previous.and_then(|s| serde_json::from_str::<Value>(&s).ok()) {
            if before != self.thread_config {
                ready["previous_configuration"] = before;
            }
        }
        self.app
            .db
            .tasks()
            .event(&self.task, "session.ready", ready)
    }

    async fn sync_history(&mut self) -> Result<()> {
        if let Some(path) = self.transcript.clone() {
            let (app, task, thread) = (self.app.clone(), self.task.clone(), self.thread.clone());
            tokio::task::spawn_blocking(move || {
                super::history::native::sync(&app.db, &task, &thread, &path)
            })
            .await??;
        }
        if self.rpc.kind == AgentKind::Codex {
            super::history::sync(&self.app.db, &self.task, &mut self.rpc).await?;
        }
        Ok(())
    }

    async fn close(&mut self) -> Result<()> {
        // Claude emits its result before flushing the transcript. EOF lets an idle
        // process persist the last turn before shutdown or a configuration change.
        if self.rpc.kind == AgentKind::Claude && self.turn.is_none() {
            self.rpc.retire().await;
            Ok(())
        } else {
            self.rpc.terminate().await
        }
    }

    async fn interrupt_turn(&mut self, id: &str) -> Result<Value> {
        self.rpc
            .request(
                "turn/interrupt",
                json!({"threadId":self.thread,"turnId":id}),
            )
            .await
    }

    async fn compact(
        &mut self,
        operation: &str,
        rx: &mut mpsc::Receiver<Control>,
    ) -> Result<&'static str> {
        anyhow::ensure!(
            self.turn.is_none() && self.pending.is_empty(),
            "Session is busy"
        );
        // ACP advertises slash commands asynchronously after idle resume.
        let mut waiting = self.rpc.kind.protocol() == crate::agents::stdio::Protocol::Acp
            && self.rpc.capabilities()["manual_compact"] != true;
        if !waiting {
            self.rpc.begin_compact(&self.thread).await?;
        }
        let mut turn: Option<String> = None;
        let mut cleared = false;
        let mut stopping = false;
        loop {
            let frame = tokio::select! {
                frame = self.rpc.next() => frame?,
                control = rx.recv() => {
                    let control = control.context("Session command channel closed")?;
                    let cancel = match control.action {
                        Action::Interrupt => true,
                        Action::CancelCompact(id) => id == operation,
                        _ => false,
                    };
                    let result = if !cancel {
                        Err(client("Session compaction in progress"))
                    } else {
                        if !stopping {
                            // A late interrupt can race successful completion. A rejected
                            // interrupt does not settle the operation, the native turn does.
                            if let Some(id) = &turn {
                                if let Err(e) = self.interrupt_turn(id).await {
                                    if !e.is::<RpcRejected>() { return Err(e); }
                                    if let Some(reply) = control.reply { let _ = reply.send(Err(e)); }
                                    continue;
                                }
                            }
                            stopping = true;
                        }
                        Ok(json!({"id":operation,"status":"stopping"}))
                    };
                    if let Some(reply) = control.reply { let _ = reply.send(result); }
                    if waiting && stopping { return Ok("cancelled"); }
                    continue;
                }
            };
            if waiting {
                let commands = frame["params"]["event"]["params"]["update"]["sessionUpdate"]
                    == "available_commands_update";
                self.frame(frame).await?;
                if commands {
                    self.rpc.begin_compact(&self.thread).await?;
                    waiting = false;
                }
                continue;
            }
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
                            json!({"thread_id":self.thread,"turn_id":id,"id":operation}),
                        )?;
                        turn = Some(id.to_owned());
                        if stopping {
                            if let Err(e) = self.interrupt_turn(id).await {
                                if !e.is::<RpcRejected>() {
                                    return Err(e);
                                }
                                stopping = false;
                            }
                        }
                    }
                    Some("item/completed" | "thread/compacted")
                        if turn.is_some() && p["turnId"].as_str() == turn.as_deref() =>
                    {
                        cleared |= frame["method"] == "thread/compacted"
                            || p["item"]["type"] == "contextCompaction";
                    }
                    _ if self.rpc.compaction_boundary(&frame) => {
                        cleared = true;
                    }
                    Some("turn/completed")
                        if turn.is_some() && p["turn"]["id"].as_str() == turn.as_deref() =>
                    {
                        self.frame(frame.clone()).await?;
                        if p["turn"]["status"] == "interrupted" {
                            return Ok("cancelled");
                        }
                        if p["turn"]["status"] != "completed" {
                            return Err(client(
                                p["turn"]["error"]["message"]
                                    .as_str()
                                    .unwrap_or("Compaction did not complete"),
                            ));
                        }
                        if self.rpc.kind.requires_compact_boundary() && !cleared {
                            return Err(client("Agent did not confirm a compaction boundary"));
                        }
                        if !cleared {
                            self.app.db.tasks().event(
                                &self.task,
                                "session.compact.clear",
                                json!({"thread_id":self.thread}),
                            )?;
                        }
                        return Ok("succeeded");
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
            (self.rpc.kind.reuse_reported_model())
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
        Ok(None)
    }

    async fn start(&mut self, prompt: String, effort: Option<&str>) -> Result<Value> {
        self.quota_limited = false;
        if self.turn.is_some() {
            return Err(client("A turn is already active"));
        }
        let meter = self
            .rpc
            .kind
            .adapter()
            .meter
            .map(|_| crate::agents::output_rate::Meter::start(self.output_watermark));
        let params = json!({
            "threadId":self.thread,
            "input":crate::attachments::input(&self.app.data,&prompt),
            "effort":effort.or_else(||self.thread_config["reasoning_effort"].as_str())
        });
        let result = self.rpc.request("turn/start", params).await?;
        if let Some(effort) = effort {
            self.thread_config["reasoning_effort"] = json!(effort);
        } else if self.rpc.kind.reports_turn_reroutes() {
            // A model/rerouted report describes only the preceding turn.
            self.persist_report(&self.thread_config)?;
        }
        let turn = self.app.db.tasks().start_turn(
            &self.task,
            &self.thread,
            &result["turn"],
            &self.thread_config,
        )?;
        self.rate_meter = meter;
        self.prediction = None;
        self.turn = Some(turn);
        self.summary.clear();
        Ok(result)
    }
    async fn control(&mut self, action: Action, rx: &mut mpsc::Receiver<Control>) -> Result<Value> {
        match action {
            Action::Switch(_) | Action::ContextUsage | Action::Predict(_) | Action::Clear => {
                unreachable!("Handled by runtime supervisor")
            }
            Action::Continue(_) => unreachable!("Handled before claim"),
            Action::Start(prompt) => self.start(prompt, None).await,
            Action::CancelCompact(_) => Err(client("Compaction is no longer active")),
            Action::Compact(id) => {
                self.prediction = None;
                let result = self.compact(&id, rx).await;
                let op = match &result {
                    Ok(status) => json!({"id":id,"status":status,"error":null}),
                    Err(e) => json!({"id":id,"status":"failed","error":e.to_string()}),
                };
                self.app
                    .db
                    .tasks()
                    .event(&self.task, "session.compact", &op)?;
                result?;
                Ok(op)
            }
            Action::Steer {
                prompt,
                references,
                expected,
            } => {
                let turn = self
                    .turn
                    .as_ref()
                    .ok_or_else(|| client("No active turn to steer"))?
                    .clone();
                if expected.as_ref().is_some_and(|id| id != &turn) {
                    return Err(client("Active turn changed; refresh before steering"));
                }
                let agent_prompt = crate::task::references::format_for_agent(
                    &references,
                    &prompt,
                    |src| self.app.db.tasks().task_exists(src),
                );
                let result = self.rpc.request("turn/steer", json!({"threadId":self.thread,"expectedTurnId":turn,"input":crate::attachments::input(&self.app.data,&agent_prompt)})).await?;
                let mut payload = json!({"turn_id":turn,"prompt":prompt});
                if !references.is_empty() {
                    payload["references"] = serde_json::to_value(&references)?;
                }
                self.app
                    .db
                    .tasks()
                    .event(&self.task, "message.steered", payload)?;
                Ok(result)
            }
            Action::Interrupt => {
                let turn = self
                    .turn
                    .as_ref()
                    .ok_or_else(|| client("No active turn to interrupt"))?
                    .clone();
                let result = self.interrupt_turn(&turn).await?;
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
        if self.rpc.kind.adapter().meter == Some(crate::agents::adapters::Meter::Cumulative)
            && p["threadId"] == self.thread
            && frame["method"] == "thread/tokenUsage/updated"
        {
            if let Some(total) = p["tokenUsage"]["total"]["outputTokens"].as_u64() {
                self.output_watermark = Some(total);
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
        if let Some(id) = frame.get("id") {
            if params["threadId"] != self.thread
                || params["turnId"].as_str() != self.turn.as_deref()
                || self.turn.is_none()
            {
                self.rpc.send(json!({"id":id,"error":{"code":-32602,"message":"No matching active Cala turn"}})).await?;
                return Ok(());
            }
            if !crate::agents::interaction::supported(method, params) {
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
            let mut payload = json!({"turn":params["turn"],"summary":self.summary});
            if let Some(path) = &self.transcript {
                if let Ok(meta) = tokio::fs::metadata(path).await {
                    payload["thread_id"] = json!(self.thread);
                    payload["offset"] = json!(meta.len());
                }
            }
            let review =
                self.app
                    .db
                    .tasks()
                    .finish_with_frame(&self.task, status, payload, Some(&frame))?;
            if let Some(review) = review {
                tokio::spawn(review.run(self.app.clone()));
            } else if status == "completed" {
                self.app.compress_if_archived(&self.task);
            }
            if self.rpc.kind == AgentKind::Codex && status == "completed" {
                self.prediction = self
                    .turn
                    .take()
                    .map(|turn| Prediction { turn, result: None });
            }
            self.turn = None;
            self.pending.clear();
            return Ok(());
        }
        self.app
            .db
            .tasks()
            .frame(&self.task, &frame, &mut self.deltas)?;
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
