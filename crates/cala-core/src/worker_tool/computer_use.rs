//! One optional, private CuaDriver stdio session per Cala MCP connection.
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    env,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    process::{Child, ChildStdout, Command},
    sync::Mutex,
    time::timeout,
};

fn driver() -> Option<PathBuf> {
    let binary = if cfg!(windows) {
        "cua-driver.exe"
    } else {
        "cua-driver"
    };
    let candidates = match env::var_os("CALA_CUA_DRIVER_BIN") {
        Some(path) => vec![PathBuf::from(path)],
        None => {
            let mut paths = Vec::new();
            if let Some(home) = env::var_os("HOME") {
                paths.push(PathBuf::from(home).join(".local/bin").join(binary));
            }
            paths.extend(
                env::split_paths(&env::var_os("PATH").unwrap_or_default())
                    .map(|dir| dir.join(binary)),
            );
            paths
        }
    };
    candidates.into_iter().find(|path| {
        if !path.is_absolute() {
            return false;
        }
        path.metadata().is_ok_and(|m| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                m.is_file() && m.permissions().mode() & 0o111 != 0
            }
            #[cfg(not(unix))]
            {
                m.is_file()
            }
        })
    })
}

pub(super) const PREFIX: &str = "desktop_";

pub(super) struct Desktop {
    binary: PathBuf,
    client: Mutex<Option<Client>>,
}

impl Desktop {
    pub fn detect() -> Option<Self> {
        Some(Self {
            binary: driver()?,
            client: Mutex::new(None),
        })
    }

    async fn connect<'a>(&self, slot: &'a mut Option<Client>) -> Result<&'a mut Client> {
        if let Some(client) = slot {
            return Ok(client);
        }
        // Bound the entire handshake and catalog so a stalled driver cannot
        // prevent discovery of the built-in Cala tools.
        let client = timeout(Duration::from_secs(5), Client::start(&self.binary)).await??;
        Ok(slot.insert(client))
    }

    pub async fn tools(&self) -> Result<Vec<Value>> {
        let mut slot = self.client.lock().await;
        Ok(self.connect(&mut slot).await?.tools.clone())
    }

    // Serialize desktop actions without blocking other Cala tools. Discard a
    // broken session and never replay a click or keystroke on reconnect.
    pub async fn call(&self, params: &Value) -> Result<Value> {
        let mut slot = self.client.lock().await;
        let client = self.connect(&mut slot).await?;
        ensure!(
            client.tools.iter().any(|t| t["name"] == params["name"]),
            "Unknown desktop tool"
        );
        let mut native = params.clone();
        native["name"] = json!(params["name"]
            .as_str()
            .and_then(|n| n.strip_prefix(PREFIX))
            .context("Invalid desktop tool")?);
        let result = timeout(
            Duration::from_secs(120),
            client.request("tools/call", native),
        )
        .await
        .context("Desktop tool timed out")
        .and_then(|reply| reply);
        if result.is_err() {
            *slot = None;
        }
        result
    }
}

struct Client {
    child: Child,
    lines: Lines<BufReader<ChildStdout>>,
    next_id: u64,
    tools: Vec<Value>,
}

impl Client {
    async fn start(path: &Path) -> Result<Self> {
        let mut child = Command::new(path)
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .context("Could not start CuaDriver")?;
        let output = child.stdout.take().context("Missing CuaDriver stdout")?;
        let mut client = Self {
            child,
            lines: BufReader::new(output).lines(),
            next_id: 0,
            tools: Vec::new(),
        };
        client
            .request(
                "initialize",
                json!({
                    "protocolVersion":"2025-06-18","capabilities":{},
                    "clientInfo":{"name":"cala","version":env!("CARGO_PKG_VERSION")}
                }),
            )
            .await?;
        client
            .send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
            .await?;
        let mut params = json!({});
        loop {
            let mut page = client.request("tools/list", params).await?;
            for mut tool in page["tools"]
                .as_array_mut()
                .context("Missing tools")?
                .drain(..)
            {
                let name = tool["name"].as_str().context("Missing tool name")?;
                tool["name"] = json!(format!("{PREFIX}{name}"));
                client.tools.push(tool);
            }
            let Some(cursor) = page["nextCursor"].as_str().filter(|s| !s.is_empty()) else {
                return Ok(client);
            };
            params = json!({"cursor":cursor});
        }
    }

    async fn send(&mut self, message: Value) -> Result<()> {
        self.child
            .stdin
            .as_mut()
            .context("Missing CuaDriver stdin")?
            .write_all(format!("{message}\n").as_bytes())
            .await?;
        Ok(())
    }

    async fn request(&mut self, method: &str, params: Value) -> Result<Value> {
        self.next_id += 1;
        self.send(json!({"jsonrpc":"2.0","id":self.next_id,"method":method,"params":params}))
            .await?;
        while let Some(line) = self.lines.next_line().await? {
            let mut frame: Value = serde_json::from_str(&line)?;
            // Notifications can be interleaved with responses.
            if frame.get("id").is_none() {
                continue;
            }
            ensure!(
                frame["id"] == self.next_id,
                "Unexpected CuaDriver response ID"
            );
            if let Some(error) = frame.get("error") {
                bail!(
                    "{}",
                    error["message"]
                        .as_str()
                        .unwrap_or("CuaDriver request failed")
                );
            }
            return Ok(frame
                .get_mut("result")
                .context("Missing CuaDriver response")?
                .take());
        }
        bail!("CuaDriver closed its output")
    }
}
