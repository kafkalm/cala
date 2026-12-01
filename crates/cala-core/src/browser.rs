use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::{collections::HashMap, path::PathBuf, process::Stdio, sync::Mutex};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, Command},
    sync::{mpsc, oneshot, watch},
};

struct Request {
    input: Value,
    reply: oneshot::Sender<Result<Value>>,
}
#[derive(Default)]
pub struct Browsers(Mutex<HashMap<String, mpsc::Sender<Request>>>);

impl Browsers {
    pub async fn call(
        &self,
        task: &str,
        name: &str,
        args: Value,
        shutdown: watch::Receiver<bool>,
    ) -> Result<Value> {
        let sender = {
            let mut pages = self.0.lock().unwrap();
            if pages.get(task).is_some_and(|s| s.is_closed()) {
                pages.remove(task);
            }
            if let Some(sender) = pages.get(task) {
                sender.clone()
            } else {
                anyhow::ensure!(name == "browser_open", "Open this Task browser first");
                let script = std::env::var_os("CALA_BROWSER_WORKER")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| {
                        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("browser/worker.mjs")
                    });
                let child = Command::new("node")
                    .arg(script)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .kill_on_drop(true)
                    .spawn()
                    .context("Launching browser worker (requires Node and playwright-core)")?;
                let (tx, rx) = mpsc::channel(16);
                tokio::spawn(serve(child, rx, shutdown));
                pages.insert(task.into(), tx.clone());
                tx
            }
        };
        let (tx, rx) = oneshot::channel();
        sender
            .send(Request {
                input: json!({"name":name,"arguments":args}),
                reply: tx,
            })
            .await
            .context("Browser closed")?;
        rx.await.context("Browser worker disconnected")?
    }
    pub fn close(&self, task: &str) {
        self.0.lock().unwrap().remove(task);
    }
}
async fn serve(
    mut child: Child,
    mut requests: mpsc::Receiver<Request>,
    mut shutdown: watch::Receiver<bool>,
) {
    let mut input = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    loop {
        let request = tokio::select! {
            _=shutdown.wait_for(|v|*v)=>break,
            next=requests.recv()=>match next{Some(request)=>request,None=>break},
        };
        let exchange = async {
            input
                .write_all(format!("{}\n", request.input).as_bytes())
                .await?;
            let line = lines
                .next_line()
                .await?
                .context("Browser worker exited. Check the Node/Playwright installation")?;
            Ok::<Value, anyhow::Error>(serde_json::from_str(&line)?)
        };
        let result = tokio::time::timeout(std::time::Duration::from_secs(45), exchange)
            .await
            .context("Browser worker timed out")
            .and_then(|x| x);
        let disconnected = result.is_err();
        let _ = request.reply.send(result.and_then(|frame| {
            if let Some(error) = frame["error"].as_str() {
                bail!("{error}");
            }
            frame
                .get("result")
                .cloned()
                .context("Missing browser result")
        }));
        if disconnected {
            break;
        }
    }
    drop(input);
    let _ = tokio::time::timeout(std::time::Duration::from_secs(3), child.wait()).await;
}
