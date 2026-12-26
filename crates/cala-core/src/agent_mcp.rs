//! One loopback MCP endpoint per Core. Each live agent owns one tool catalog.
mod computer_use;
#[cfg(test)]
mod tests;
use crate::App;
use anyhow::{Context, Result};
use axum::{
    extract::State,
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use computer_use::Desktop;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, Weak},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    task::{JoinHandle, JoinSet},
};

pub(crate) const RELAY_NAME: &str = "cala-mcp";
const KEY: &str = "x-cala-mcp-key";

type Sessions = Arc<Mutex<HashMap<String, Arc<Server>>>>;

fn endpoint(port: u16) -> String {
    format!("http://127.0.0.1:{port}/mcp")
}

pub struct Hub {
    port: u16,
    sessions: Sessions,
    listener: JoinHandle<()>,
    #[cfg(unix)]
    relay: tokio::sync::OnceCell<tempfile::TempDir>,
}

impl Hub {
    pub async fn start() -> Result<Arc<Self>> {
        // The main API can be exposed over LAN. Agent tools are local only.
        let socket = TcpListener::bind(("127.0.0.1", 0)).await?;
        let port = socket.local_addr()?.port();
        let sessions = Sessions::default();
        let router = Router::new()
            .route("/mcp", post(request))
            .with_state(sessions.clone());
        let listener = tokio::spawn(async move {
            if let Err(error) = axum::serve(socket, router).await {
                eprintln!("MCP listener: {error}");
            }
        });
        Ok(Arc::new(Self {
            port,
            sessions,
            listener,
            #[cfg(unix)]
            relay: Default::default(),
        }))
    }

    // Only ACP peers without HTTP support need an executable. Share its alias
    // across all such peers, including single-binary SSH installations.
    #[cfg(unix)]
    async fn relay_command(&self) -> Result<std::path::PathBuf> {
        let bin = self
            .relay
            .get_or_try_init(|| async {
                let bin = tempfile::tempdir()?;
                let relay = bin.path().join(RELAY_NAME);
                let command = std::env::current_exe()?;
                std::fs::hard_link(&command, &relay)
                    .or_else(|_| std::os::unix::fs::symlink(&command, &relay))?;
                Ok::<_, std::io::Error>(bin)
            })
            .await?;
        Ok(bin.path().join(RELAY_NAME))
    }
}

impl Drop for Hub {
    fn drop(&mut self) {
        self.listener.abort();
    }
}

enum Target {
    Context,
    Preview(String),
    Frontend(Mutex<Weak<crate::api::bot::Frontend>>),
}

struct Server {
    instructions: std::sync::OnceLock<String>,
    app: Weak<App>,
    target: Target,
    schemas: Vec<Value>,
    desktop: Option<Desktop>,
}

pub struct Bridge {
    hub: Arc<Hub>,
    key: String,
    server: Arc<Server>,
}
impl Drop for Bridge {
    fn drop(&mut self) {
        self.hub.sessions.lock().unwrap().remove(&self.key);
    }
}
impl Bridge {
    pub fn set_instructions(&self, guide: &str) {
        self.server.instructions.get_or_init(|| guide.to_owned());
    }
    pub fn context(app: &Arc<App>) -> Self {
        Self::register(
            &app.mcp,
            Server {
                instructions: Default::default(),
                app: Arc::downgrade(app),
                target: Target::Context,
                schemas: vec![],
                desktop: None,
            },
        )
    }
    pub fn preview(app: &Arc<App>, task: String) -> Self {
        Self::register(
            &app.mcp,
            Server {
                instructions: Default::default(),
                app: Arc::downgrade(app),
                target: Target::Preview(task),
                schemas: crate::preview::schemas(),
                desktop: Desktop::detect(),
            },
        )
    }
    pub fn frontend(app: &Arc<App>, tools: &Arc<crate::api::bot::Frontend>) -> Self {
        Self::register(
            &app.mcp,
            Server {
                instructions: Default::default(),
                app: Arc::downgrade(app),
                schemas: tools.schemas.clone(),
                target: Target::Frontend(Mutex::new(Arc::downgrade(tools))),
                desktop: None,
            },
        )
    }
    fn register(hub: &Arc<Hub>, server: Server) -> Self {
        let key = uuid::Uuid::new_v4().to_string();
        let server = Arc::new(server);
        hub.sessions
            .lock()
            .unwrap()
            .insert(key.clone(), server.clone());
        Self {
            hub: hub.clone(),
            key,
            server,
        }
    }
    pub fn name(&self) -> &'static str {
        match self.server.target {
            Target::Context | Target::Preview(_) => "cala",
            Target::Frontend(_) => "cala_ui",
        }
    }
    pub fn codex(&self) -> Value {
        let mut config = json!({"url":endpoint(self.hub.port),"http_headers":{(KEY):self.key}});
        if self.name() == "cala_ui" {
            config["default_tools_approval_mode"] = "approve".into();
        }
        config
    }
    pub fn claude(&self) -> Value {
        json!({"type":"http","url":endpoint(self.hub.port),"headers":{(KEY):self.key}})
    }
    pub async fn acp(&self, http: bool) -> Result<Value> {
        if http {
            return Ok(
                json!({"name":self.name(),"type":"http","url":endpoint(self.hub.port),
                             "headers":[{"name":KEY,"value":self.key}]}),
            );
        }
        #[cfg(unix)]
        let command = self.hub.relay_command().await?;
        #[cfg(not(unix))]
        let command = std::env::current_exe()?;
        Ok(
            json!({"name":self.name(),"command":command,"args":["agent-mcp",self.hub.port.to_string(),self.key],"env":[]}),
        )
    }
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
}

async fn request(
    State(sessions): State<Sessions>,
    headers: HeaderMap,
    Json(frame): Json<Value>,
) -> Response {
    // Only native clients connect. Do not accept requests from web origins.
    if headers.contains_key(header::ORIGIN) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(key) = headers.get(KEY).and_then(|h| h.to_str().ok()) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Some(server) = sessions.lock().unwrap().get(key).cloned() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Some(id) = frame.get("id") else {
        return StatusCode::ACCEPTED.into_response();
    };
    Json(respond(&server, id.clone(), &frame).await).into_response()
}

pub async fn relay() -> Result<()> {
    let mut args = std::env::args().skip(2);
    let url = endpoint(args.next().context("Missing port")?.parse()?);
    let key = args.next().context("Missing capability")?;
    let client = reqwest::Client::builder().no_proxy().build()?;
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut output = tokio::io::stdout();
    let mut calls = JoinSet::new();
    loop {
        tokio::select! {
            line = lines.next_line() => {
                let Some(line) = line? else { return Ok(()) };
                let request = client.post(&url).header(KEY, &key)
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::ACCEPT, "application/json, text/event-stream")
                    .body(line);
                calls.spawn(async move { request.send().await?.error_for_status()?.text().await });
            }
            Some(reply) = calls.join_next() => {
                let reply = reply??;
                if !reply.is_empty() {
                    output.write_all(format!("{reply}\n").as_bytes()).await?;
                    output.flush().await?;
                }
            }
        }
    }
}

async fn respond(server: &Server, id: Value, frame: &Value) -> Value {
    let desktop = server.desktop.as_ref();
    let params = &frame["params"];
    let result = match frame["method"].as_str() {
        Some("initialize") => {
            let version = params["protocolVersion"]
                .as_str()
                .filter(|v| ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"].contains(v))
                .unwrap_or("2025-06-18");
            let mut init = json!({"protocolVersion":version,"capabilities":{"tools":{}},
                   "serverInfo":{"name":"cala","version":env!("CARGO_PKG_VERSION")}});
            if let Some(guide) = server.instructions.get() {
                init["instructions"] = json!(guide);
            }
            init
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
                    Target::Context => unreachable!("context-only servers expose no tools"),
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
