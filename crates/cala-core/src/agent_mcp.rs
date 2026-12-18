//! Session-scoped stdio transport. The two catalogs are mutually exclusive.
mod computer_use;
use crate::App;
use anyhow::{ensure, Context, Result};
use computer_use::Desktop;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex, Weak};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    task::{JoinHandle, JoinSet},
};

enum Target {
    Preview(String),
    Frontend(Mutex<Weak<crate::api::bot::Frontend>>),
}

struct Server {
    app: Weak<App>,
    target: Target,
    schemas: Vec<Value>,
}

pub struct Bridge {
    pub config: Value,
    listener: JoinHandle<()>,
    server: Arc<Server>,
}
impl Drop for Bridge {
    fn drop(&mut self) {
        self.listener.abort();
    }
}
impl Bridge {
    // Some clients retain the MCP transport across session/close. Keep its
    // endpoint, but never retain a turn token after the frontend drops.
    pub fn bind(&self, other: &Self) {
        if let (Target::Frontend(current), Target::Frontend(next)) =
            (&self.server.target, &other.server.target)
        {
            *current.lock().unwrap() = next.lock().unwrap().clone();
        }
    }
    pub fn schemas(&self) -> &[Value] {
        &self.server.schemas
    }
    pub async fn preview(app: Arc<App>, task: String) -> Result<Self> {
        Self::start(Server {
            app: Arc::downgrade(&app),
            target: Target::Preview(task),
            schemas: crate::preview::schemas(),
        })
        .await
    }
    pub async fn frontend(app: Arc<App>, tools: Arc<crate::api::bot::Frontend>) -> Result<Self> {
        Self::start(Server {
            app: Arc::downgrade(&app),
            schemas: tools.schemas.clone(),
            target: Target::Frontend(Mutex::new(Arc::downgrade(&tools))),
        })
        .await
    }
    async fn start(server: Server) -> Result<Self> {
        let server = Arc::new(server);
        let binding = server.clone();
        let socket = TcpListener::bind(("127.0.0.1", 0)).await?;
        let port = socket.local_addr()?.port();
        let key = uuid::Uuid::new_v4().to_string();
        let config =
            json!({"command":std::env::current_exe()?,"args":["agent-mcp",port.to_string(),key]});
        let listener = tokio::spawn(async move {
            let mut clients = JoinSet::new();
            loop {
                tokio::select! {
                    Ok((stream,_))=socket.accept()=>{clients.spawn(connection(stream,server.clone(),key.clone()));},
                    Some(_)=clients.join_next()=>{}
                }
            }
        });
        Ok(Self {
            config,
            listener,
            server: binding,
        })
    }
}
pub async fn relay() -> Result<()> {
    let mut args = std::env::args().skip(2);
    let port: u16 = args.next().context("Missing port")?.parse()?;
    let key = args.next().context("Missing capability")?;
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await?;
    stream.write_all(format!("{key}\n").as_bytes()).await?;
    let (mut rx, mut tx) = stream.into_split();
    let (mut input, mut output) = (tokio::io::stdin(), tokio::io::stdout());
    tokio::select! {
        r=tokio::io::copy(&mut input,&mut tx)=>{r?;},
        r=tokio::io::copy(&mut rx,&mut output)=>{r?;}
    }
    Ok(())
}
async fn connection(stream: TcpStream, server: Arc<Server>, key: String) -> Result<()> {
    let (rx, mut tx) = stream.into_split();
    let mut lines = BufReader::new(rx).lines();
    ensure!(
        lines.next_line().await?.as_ref() == Some(&key),
        "Invalid capability"
    );
    let desktop = match &server.target {
        Target::Preview(_) => Desktop::detect().map(Arc::new),
        Target::Frontend(_) => None,
    };
    let mut calls = JoinSet::new();
    loop {
        tokio::select! {
            line = lines.next_line() => {
                let Some(line) = line? else { return Ok(()) };
                let frame: Value = serde_json::from_str(&line)?;
                if let Some(id) = frame.get("id").cloned() {
                    let server = server.clone();
                    let desktop = desktop.clone();
                    calls.spawn(async move { respond(&server,id,&frame,desktop.as_deref()).await });
                }
            },
            Some(response) = calls.join_next() => {
                tx.write_all(format!("{}\n",response?).as_bytes()).await?;
            },
        }
    }
}

async fn respond(server: &Server, id: Value, frame: &Value, desktop: Option<&Desktop>) -> Value {
    let params = &frame["params"];
    let result = match frame["method"].as_str() {
        Some("initialize") => {
            let version = params["protocolVersion"]
                .as_str()
                .filter(|v| ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"].contains(v))
                .unwrap_or("2025-06-18");
            json!({"protocolVersion":version,"capabilities":{"tools":{}},
                   "serverInfo":{"name":"cala","version":env!("CARGO_PKG_VERSION")}})
        }
        Some("ping") => json!({}),
        Some("tools/list") => {
            let mut tools = server.schemas.clone();
            if let Some(desktop) = desktop {
                match desktop.tools().await {
                    Ok(extra) => tools.extend(extra),
                    Err(error) => eprintln!("CuaDriver tools unavailable: {error:#}"),
                }
            }
            json!({"tools":tools})
        }
        Some("tools/call")
            if params["name"]
                .as_str()
                .is_some_and(|n| n.starts_with(computer_use::PREFIX)) =>
        {
            let Some(desktop) = desktop else {
                return json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unknown desktop tool"}});
            };
            match desktop.call(params).await {
                Ok(result) => result,
                Err(error) => {
                    json!({"isError":true,"content":[{"type":"text","text":format!("CuaDriver: {error:#}")}]})
                }
            }
        }
        Some("tools/call") if server.schemas.iter().any(|t| t["name"] == params["name"]) => {
            let name = params["name"].as_str().unwrap();
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let result = async {
                let app = server.app.upgrade().context("Core stopped")?;
                match &server.target {
                    Target::Preview(task) => app.preview_tool(task, name, args).await,
                    Target::Frontend(window) => {
                        let tools = window.lock().unwrap().upgrade().context("No active turn")?;
                        tools.call(&app, name, args).await
                    }
                }
            }
            .await;
            match result {
                Ok(image) if image["type"] == "image" => json!({"content":[image]}),
                Ok(value) => json!({"content":[{"type":"text","text":value.to_string()}]}),
                Err(error) => {
                    json!({"isError":true,"content":[{"type":"text","text":error.to_string()}]})
                }
            }
        }
        _ => {
            return json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unknown method or tool"}})
        }
    };
    json!({"jsonrpc":"2.0","id":id,"result":result})
}
