//! Bidirectional JSON lines. Control replies bypass the ordered turn stream.
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, VecDeque},
    future::Future,
    process::Stdio,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, Command},
    sync::{mpsc, oneshot},
    task::JoinHandle,
};

pub(crate) const SESSION_ENV: &[&str] = &[
    "CALA_TOKEN",
    "CALA_URL",
    "CALA_CLI_DIR",
    "CALA_ROLE",
    "CALA_TASK_ID",
    "CALA_TOPIC_ID",
    "CALA_SESSION_ID",
    "CALA_PROJECT_ID",
    "CALA_SPACE_ID",
    "CALA_FLOW_ID",
];

enum Reply {
    Control(oneshot::Sender<Value>),
    AcpPrompt,
    Replay,
}
type Waiters = Arc<Mutex<HashMap<u64, Reply>>>;

struct Events {
    incoming: mpsc::Receiver<Result<Value>>,
    deferred: VecDeque<Result<Value>>,
}

impl Events {
    // Normally the bounded channel backpressures stdout. While the session
    // itself is writing stdin or awaiting a control reply it cannot call next().
    // Keep draining then, or the agent can block on stdout before it replies.
    async fn during<F: Future>(&mut self, io: F) -> F::Output {
        tokio::pin!(io);
        loop {
            tokio::select! {
                biased;
                result = &mut io => return result,
                Some(event) = self.incoming.recv() => self.deferred.push_back(event),
            }
        }
    }
}

pub struct Rpc {
    child: Child,
    events: Events,
    waiters: Waiters,
    loading: Arc<Mutex<Option<(u64, String)>>>,
    next_id: u64,
    protocol: Protocol,
    reader: JoinHandle<()>,
    stderr: JoinHandle<()>,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Protocol {
    Codex,
    Acp,
    Claude,
}

mod frame;

impl Rpc {
    pub fn spawn(
        binary: &str,
        workdir: &str,
        args: &[String],
        env: &[(String, String)],
        kind: super::AgentKind,
    ) -> Result<Self> {
        let mut command = Command::new(binary);
        if kind == super::AgentKind::Muse {
            command
                .env("MUSE_EXPERIMENTAL_ACP", "on")
                .env("MUSE_DISABLE_APPROVAL_JUDGE", "1");
        }
        if let super::AgentKind::Custom(id) = kind {
            super::registry::configure(id, &mut command)?;
        }
        kind.configure_pi(&mut command, binary.as_ref());
        Self::start(command, workdir, args, env, kind.protocol())
    }

    pub(super) fn start(
        mut command: Command,
        workdir: &str,
        args: &[String],
        env: &[(String, String)],
        protocol: Protocol,
    ) -> Result<Self> {
        // Child agents must never inherit the Core administrator's token or
        // another session's scope. Attach only this launch's explicit context.
        for name in SESSION_ENV {
            command.env_remove(name);
        }
        command
            .args(args)
            .envs(env.iter().cloned())
            .current_dir(workdir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if let Some((_, dir)) = env.iter().find(|(key, _)| key == "CALA_CLI_DIR") {
            super::install::prepend_path(&mut command, dir.as_ref());
        }
        #[cfg(not(unix))]
        if env.iter().any(|(key, _)| key == "CALA_ROLE") {
            super::install::prepend_path(&mut command, std::env::current_exe()?.parent().unwrap());
        }
        #[cfg(unix)]
        command.process_group(0);
        let mut child = command.spawn().context("Could not start Agent process")?;
        let output = child.stdout.take().context("Missing stdout")?;
        let errors = child.stderr.take().context("Missing stderr")?;
        // Drain all stderr without retaining unbounded logs or blocking the process.
        let stderr = tokio::spawn(async move {
            let _ = tokio::io::copy(&mut BufReader::new(errors), &mut tokio::io::sink()).await;
        });
        let waiters: Waiters = Arc::new(Mutex::new(HashMap::new()));
        let pending = waiters.clone();
        let loading = Arc::new(Mutex::new(None::<(u64, String)>));
        let history = loading.clone();
        let (tx, incoming) = mpsc::channel(256);
        let reader = tokio::spawn(async move {
            let result: Result<()> = async {
                let mut output = BufReader::new(output);
                loop {
                    let mut value = frame::read(&mut output, protocol, &history).await?;
                    if protocol != Protocol::Claude {
                        // session/load replays history already stored by Cala. Discard only
                        // notifications preceding that request's response, in wire order.
                        let mut loading = history.lock().unwrap();
                        if let Some((id, session)) = loading.as_ref() {
                            if protocol == Protocol::Acp
                                && value.get("id").is_none()
                                && value["method"] == "session/update"
                                && value["params"]["sessionId"].as_str() == Some(session.as_str())
                            {
                                continue;
                            }
                            if value.get("method").is_none() && value["id"].as_u64() == Some(*id) {
                                *loading = None;
                            }
                        }
                    }
                    if protocol == Protocol::Claude && value["type"] == "control_response" {
                        let response = &value["response"];
                        let id = response["request_id"]
                            .as_str()
                            .and_then(|s| s.parse::<u64>().ok())
                            .context("Unknown Claude control response ID")?;
                        value = if response["subtype"] == "error" {
                            json!({"id":id,"error":response["error"]})
                        } else {
                            json!({"id":id,"result":response["response"]})
                        };
                    }
                    if value.get("method").is_none() && value.get("id").is_some() {
                        let Some(id) = value["id"].as_u64() else {
                            continue;
                        };
                        match pending.lock().unwrap().remove(&id) {
                            Some(Reply::Control(reply)) => {
                                let _ = reply.send(value);
                                continue;
                            }
                            // This reply ends the turn. Keep it between the last
                            // chunk and any subsequent notifications or EOF.
                            Some(Reply::AcpPrompt | Reply::Replay) => {}
                            None => continue,
                        }
                    }
                    if tx.send(Ok(value)).await.is_err() {
                        return Ok(());
                    }
                }
            }
            .await;
            if let Err(error) = result {
                let _ = tx.send(Err(error)).await;
            }
            drop(tx);
            pending.lock().unwrap().clear();
        });
        Ok(Self {
            child,
            events: Events {
                incoming,
                deferred: VecDeque::new(),
            },
            waiters,
            loading,
            next_id: 1,
            protocol,
            reader,
            stderr,
        })
    }
    pub(super) fn pid(&self) -> Option<u32> {
        self.child.id()
    }

    pub(super) fn quiet(&self) -> bool {
        self.events.deferred.is_empty()
            && self.events.incoming.is_empty()
            && self
                .waiters
                .lock()
                .unwrap()
                .values()
                .all(|reply| matches!(reply, Reply::Control(tx) if tx.is_closed()))
    }

    pub(super) fn disconnected(&self) -> bool {
        self.events.incoming.is_closed()
    }

    pub(super) fn discard_events(&mut self) -> Result<()> {
        for event in self.events.deferred.drain(..) {
            event?;
        }
        while let Ok(event) = self.events.incoming.try_recv() {
            event?;
        }
        Ok(())
    }

    pub(super) async fn next_event(&mut self) -> Result<Value> {
        if let Some(event) = self.events.deferred.pop_front() {
            return event;
        }
        self.events
            .incoming
            .recv()
            .await
            .context("Agent disconnected")?
    }

    // Automatic retirement owns the child until wait actually reaps it.
    // Dropping a timed-out Child would kill the whole dedicated group.
    pub(super) async fn drain_exit(&mut self) -> Result<()> {
        drop(self.child.stdin.take());
        loop {
            tokio::select! {
                status = self.child.wait() => {status?;return Ok(())},
                Some(_) = self.events.incoming.recv() => {}
            }
        }
    }

    pub(super) async fn close_idle(&mut self) {
        // EOF lets the client flush its native history before a queued resume.
        let _ = tokio::time::timeout(Duration::from_secs(3), self.child.wait()).await;
    }

    pub(super) async fn finish(&mut self) -> Result<()> {
        // Claude can emit its final result before persisting the conversation.
        // Child::wait closes stdin, allowing the stream-json process to flush.
        if self.protocol == Protocol::Claude {
            if let Ok(status) =
                tokio::time::timeout(Duration::from_secs(3), self.child.wait()).await
            {
                status?;
                return Ok(());
            }
        }
        self.terminate().await
    }
    pub async fn terminate(&mut self) -> Result<()> {
        #[cfg(unix)]
        if let Some(pid) = self.child.id() {
            // The agent has its own process group, including its tool subprocesses.
            unsafe {
                libc::kill(-(pid as i32), libc::SIGKILL);
            }
        }
        self.child.kill().await?;
        Ok(())
    }
    pub async fn send(&mut self, mut value: Value) -> Result<()> {
        if self.protocol == Protocol::Acp {
            value["jsonrpc"] = json!("2.0");
        }
        let mut bytes = serde_json::to_vec(&value)?;
        bytes.push(b'\n');
        let input = self.child.stdin.as_mut().context("Missing stdin")?;
        tokio::time::timeout(
            Duration::from_secs(10),
            self.events.during(async {
                input.write_all(&bytes).await?;
                input.flush().await
            }),
        )
        .await
        .context("Agent write timed out; delivery is uncertain")??;
        Ok(())
    }
    pub async fn begin(&mut self, method: &str, params: Value) -> Result<oneshot::Receiver<Value>> {
        let (tx, rx) = oneshot::channel();
        self.submit(method, params, Reply::Control(tx)).await?;
        Ok(rx)
    }
    pub(super) async fn acp_prompt(&mut self, params: Value) -> Result<()> {
        self.submit("session/prompt", params, Reply::AcpPrompt)
            .await
    }
    async fn submit(&mut self, method: &str, params: Value, reply: Reply) -> Result<()> {
        let id = self.next_id;
        self.next_id += 1;
        let saved = match (self.protocol, method) {
            _ if matches!(reply, Reply::Replay) => None,
            (Protocol::Codex, "thread/resume") => Some("threadId"),
            (Protocol::Acp, "session/load") => Some("sessionId"),
            _ => None,
        };
        if let Some(key) = saved {
            let session = params[key].as_str().context("Missing saved session ID")?;
            *self.loading.lock().unwrap() = Some((id, session.to_owned()));
        }
        {
            let mut waiters = self.waiters.lock().unwrap();
            anyhow::ensure!(!self.disconnected(), "Agent connection lost");
            waiters.insert(id, reply);
        }
        let frame = if self.protocol == Protocol::Claude {
            let mut request = params;
            request["subtype"] = json!(method);
            json!({"type":"control_request","request_id":id.to_string(),"request":request})
        } else {
            json!({"id":id,"method":method,"params":params})
        };
        if let Err(error) = self.send(frame).await {
            self.waiters.lock().unwrap().remove(&id);
            return Err(error);
        }
        Ok(())
    }
    // Only for a dedicated history reader. Consume replay notifications before the
    // matching response, in wire order, without changing normal resume behavior.
    pub(crate) async fn replay(
        &mut self,
        thread: &str,
        cwd: &str,
        mut receive: impl FnMut(&Value),
    ) -> Result<()> {
        let id = self.next_id;
        self.submit(
            "session/load",
            json!({"sessionId":thread,"cwd":cwd,"mcpServers":[]}),
            Reply::Replay,
        )
        .await?;
        loop {
            let event = self.next_event().await?;
            if event.get("method").is_none() && event["id"] == id {
                Self::result(event)?;
                return Ok(());
            }
            if event["method"] == "session/update" && event["params"]["sessionId"] == thread {
                receive(&event["params"]["update"]);
            }
        }
    }
    pub async fn request(&mut self, method: &str, params: Value) -> Result<Value> {
        self.request_with_timeout(method, params, Duration::from_secs(30))
            .await
    }
    pub(super) async fn request_with_timeout(
        &mut self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value> {
        let rx = self.begin(method, params).await?;
        let response = tokio::time::timeout(timeout, self.events.during(rx))
            .await
            .with_context(|| {
                format!(
                    "Agent RPC {method} timed out after {}s, delivery is uncertain",
                    timeout.as_secs()
                )
            })?
            .context("Agent connection lost")?;
        Self::result(response)
    }
    pub fn result(mut response: Value) -> Result<Value> {
        if let Some(error) = response.get("error") {
            return Err(RpcRejected(error.clone()).into());
        }
        response
            .get_mut("result")
            .map(Value::take)
            .context("Agent response missing result")
    }
}
#[derive(Debug)]
pub struct RpcRejected(pub Value);
impl std::fmt::Display for RpcRejected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Agent rejected request: {}", self.0)
    }
}
impl std::error::Error for RpcRejected {}
impl Drop for Rpc {
    fn drop(&mut self) {
        self.reader.abort();
        self.stderr.abort();
        #[cfg(unix)]
        if let Some(pid) = self.child.id() {
            // SAFETY: this child was started as leader of a dedicated process group.
            unsafe {
                libc::kill(-(pid as i32), libc::SIGKILL);
            }
        }
        let _ = self.child.start_kill();
    }
}
