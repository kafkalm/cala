//! JSON-lines bidirectional app-server transport. Responses bypass the event queue.
use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    process::Stdio,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, Command},
    sync::{mpsc, oneshot},
    task::JoinHandle,
};

type Waiters = Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>>;
pub struct Rpc {
    child: Child,
    input: ChildStdin,
    pub events: mpsc::Receiver<Result<Value>>,
    waiters: Waiters,
    next_id: u64,
    reader: JoinHandle<()>,
    stderr: JoinHandle<()>,
}
impl Rpc {
    pub fn spawn(binary: &str, workdir: &str) -> Result<Self> {
        let mut command = Command::new(binary);
        command
            .args(["app-server", "--listen", "stdio://"])
            .current_dir(workdir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(unix)]
        command.process_group(0);
        let mut child = command
            .spawn()
            .context("Could not start Codex app-server")?;
        let input = child.stdin.take().context("Missing stdin")?;
        let output = child.stdout.take().context("Missing stdout")?;
        let errors = child.stderr.take().context("Missing stderr")?;
        // Drain all stderr without retaining unbounded logs or blocking the process.
        let stderr = tokio::spawn(async move {
            let _ = tokio::io::copy(&mut BufReader::new(errors), &mut tokio::io::sink()).await;
        });
        let waiters: Waiters = Arc::new(Mutex::new(HashMap::new()));
        let pending = waiters.clone();
        let (tx, events) = mpsc::channel(256);
        let reader = tokio::spawn(async move {
            let result: Result<()> = async {
                let mut output = BufReader::new(output);
                loop {
                    let mut line = Vec::new();
                    let n = (&mut output)
                        .take(4 * 1024 * 1024)
                        .read_until(b'\n', &mut line)
                        .await?;
                    if n == 0 {
                        bail!("Codex app-server closed stdout");
                    }
                    if n >= 4 * 1024 * 1024 {
                        bail!("App-server frame exceeds 4 MiB");
                    }
                    let value: Value =
                        serde_json::from_slice(&line).context("Invalid app-server JSON")?;
                    if value.get("method").is_none() && value.get("id").is_some() {
                        if let Some(id) = value["id"].as_u64() {
                            if let Some(reply) = pending.lock().unwrap().remove(&id) {
                                let _ = reply.send(value);
                            }
                        }
                    } else {
                        tx.try_send(Ok(value)).map_err(|_| {
                            anyhow!("App-server event consumer overflowed or closed")
                        })?;
                    }
                }
            }
            .await;
            pending.lock().unwrap().clear();
            if let Err(error) = result {
                let _ = tx.send(Err(error)).await;
            }
        });
        Ok(Self {
            child,
            input,
            events,
            waiters,
            next_id: 1,
            reader,
            stderr,
        })
    }
    pub async fn send(&mut self, value: Value) -> Result<()> {
        let mut bytes = serde_json::to_vec(&value)?;
        bytes.push(b'\n');
        tokio::time::timeout(Duration::from_secs(10), async {
            self.input.write_all(&bytes).await?;
            self.input.flush().await
        })
        .await
        .context("App-server write timed out; delivery is uncertain")??;
        Ok(())
    }
    pub async fn request(&mut self, method: &str, params: Value) -> Result<Value> {
        let id = self.next_id;
        self.next_id += 1;
        let (tx, rx) = oneshot::channel();
        self.waiters.lock().unwrap().insert(id, tx);
        if let Err(error) = self
            .send(json!({"id":id,"method":method,"params":params}))
            .await
        {
            self.waiters.lock().unwrap().remove(&id);
            return Err(error);
        }
        let response = tokio::time::timeout(Duration::from_secs(30), rx).await;
        self.waiters.lock().unwrap().remove(&id);
        let response = response
            .context("App-server RPC timed out; delivery is uncertain")?
            .context("App-server connection lost")?;
        if let Some(error) = response.get("error") {
            return Err(RpcRejected(error.clone()).into());
        }
        response
            .get("result")
            .cloned()
            .context("App-server response missing result")
    }
}
#[derive(Debug)]
pub struct RpcRejected(pub Value);
impl std::fmt::Display for RpcRejected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "App-server rejected request: {}", self.0)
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
