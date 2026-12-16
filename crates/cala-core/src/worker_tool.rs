// Each task gets a private stdio MCP server. The relay only forwards bytes;
// task ownership, execution and results remain in the host.
mod computer_use;
use crate::App;
use anyhow::{ensure, Context, Result};
use computer_use::Desktop;
use serde_json::{json, Value};
use std::{sync::Arc, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    task::{JoinHandle, JoinSet},
};

pub struct Bridge {
    pub config: Value,
    listener: JoinHandle<()>,
}
impl Drop for Bridge {
    fn drop(&mut self) {
        self.listener.abort();
    }
}
impl Bridge {
    pub async fn start(app: Arc<App>, task: String, commander: bool) -> Result<Self> {
        let socket = TcpListener::bind(("127.0.0.1", 0)).await?;
        let port = socket.local_addr()?.port();
        let key = uuid::Uuid::new_v4().to_string();
        let config =
            json!({"command":std::env::current_exe()?,"args":["worker-mcp",port.to_string(),key]});
        let listener = tokio::spawn(async move {
            let mut clients = JoinSet::new();
            loop {
                tokio::select! {
                    Ok((stream,_))=socket.accept()=>{clients.spawn(connection(stream,app.clone(),task.clone(),key.clone(),commander));},
                    Some(_)=clients.join_next()=>{}
                }
            }
        });
        Ok(Self { config, listener })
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
async fn connection(
    stream: TcpStream,
    app: Arc<App>,
    task: String,
    key: String,
    commander: bool,
) -> Result<()> {
    let (rx, mut tx) = stream.into_split();
    let mut lines = BufReader::new(rx).lines();
    ensure!(
        lines.next_line().await?.as_ref() == Some(&key),
        "Invalid capability"
    );
    let desktop = Desktop::detect().map(Arc::new);
    let mut calls = JoinSet::new();
    loop {
        tokio::select! {
            line = lines.next_line() => {
                let Some(line) = line? else { return Ok(()) };
                let frame: Value = serde_json::from_str(&line)?;
                if let Some(id) = frame.get("id").cloned() {
                    let app = app.clone();
                    let task = task.clone();
                    let desktop = desktop.clone();
                    calls.spawn(async move { respond(&app,&task,id,&frame,commander,desktop.as_deref()).await });
                }
            },
            Some(response) = calls.join_next() => {
                tx.write_all(format!("{}\n",response?).as_bytes()).await?;
            },
        }
    }
}

async fn respond(
    app: &Arc<App>,
    task: &str,
    id: Value,
    frame: &Value,
    commander: bool,
    desktop: Option<&Desktop>,
) -> Value {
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
            let mut tools = crate::preview::schemas();
            tools.push(json!({"name":"read_session_history","description":"Read this Task’s saved messages and activity. Pass next_after as after for the next page.","inputSchema":{"type":"object","properties":{"after":{"type":"integer","minimum":0},"limit":{"type":"integer","minimum":1,"maximum":100}},"additionalProperties":false}}));
            if commander {
                let mut schema = json!({"type":"object","properties":{
                "request_id":{"type":"string","description":"New key for this assignment. Reuse only for an identical retry."},
                "instructions":{"type":"string"}
            },"required":["request_id","instructions"],"additionalProperties":false});
                let create = json!({"name":"create_task","description":"Start an peer Task in this Topic with a new Session and return its result.","inputSchema":schema});
                schema["properties"]["task_id"] = json!({"type":"string","minLength":1,"description":"The dispatched task_id returned with the result to revise."});
                schema["required"] = json!(["request_id", "instructions", "task_id"]);
                let rework = json!({"name":"rework_task","description":"Revise the specified Task's result in its existing Session.","inputSchema":schema});
                tools.extend([create, rework]);
                tools.push(json!({"name":"race_workers","description":"Only when requested, race multiple workers independently on the same assignment. Review returned entries, then call choose_race.","inputSchema":{"type":"object","properties":{"request_id":{"type":"string"},"instructions":{"type":"string"},"agents":{"type":"array","minItems":2,"items":{"type":"object","properties":{"agent":{"type":"string"},"model":{"type":"string"}},"required":["agent"],"additionalProperties":false}}},"required":["request_id","instructions","agents"],"additionalProperties":false}}));
                tools.push(json!({"name":"choose_race","description":"Apply a completed worker's changes to your workspace, or use original to keep the current implementation.","inputSchema":{"type":"object","properties":{"race_id":{"type":"string"},"task_id":{"type":"string"}},"required":["race_id","task_id"],"additionalProperties":false}}));
            }
            if let Some(desktop) = desktop {
                match desktop.tools().await {
                    Ok(extra) => tools.extend(extra),
                    Err(error) => eprintln!("CuaDriver tools unavailable: {error:#}"),
                }
            }
            json!({"tools":tools})
        }
        Some("tools/call")
            if commander
                && matches!(
                    params["name"].as_str(),
                    Some("race_workers" | "choose_race")
                ) =>
        {
            match crate::api::races::tool(
                app,
                task,
                params["name"].as_str().unwrap(),
                params["arguments"].clone(),
            )
            .await
            {
                Ok(data) => json!({"content":[{"type":"text","text":data.to_string()}]}),
                Err(e) => json!({"isError":true,"content":[{"type":"text","text":e.to_string()}]}),
            }
        }
        Some("tools/call") if params["name"] == "read_session_history" => {
            #[derive(serde::Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Page {
                after: Option<i64>,
                limit: Option<usize>,
            }
            let result = serde_json::from_value::<Page>(
                params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({})),
            )
            .map_err(anyhow::Error::from)
            .and_then(|p| {
                app.db
                    .tasks()
                    .history(task, p.after.unwrap_or(0), p.limit.unwrap_or(30))
            });
            match result {
                Ok(page) => json!({"content":[{"type":"text","text":page.to_string()}]}),
                Err(e) => json!({"isError":true,"content":[{"type":"text","text":e.to_string()}]}),
            }
        }
        Some("tools/call")
            if commander
                && matches!(params["name"].as_str(), Some("create_task" | "rework_task")) =>
        {
            let (error, text) = match delegate(app, task, params).await {
                Ok(receipt) => (receipt["status"] != "completed", receipt.to_string()),
                Err(error) => (true, error.to_string()),
            };
            json!({"isError":error,"content":[{"type":"text","text":text}]})
        }
        Some("tools/call")
            if params["name"]
                .as_str()
                .is_some_and(|n| crate::preview::TOOLS.iter().any(|t| t.0 == n)) =>
        {
            match app
                .preview_tool(
                    task,
                    params["name"].as_str().unwrap(),
                    params["arguments"].clone(),
                )
                .await
            {
                Ok(image) if image["type"] == "image" => json!({"content":[image]}),
                Ok(value) => json!({"content":[{"type":"text","text":value.to_string()}]}),
                Err(error) => {
                    json!({"isError":true,"content":[{"type":"text","text":error.to_string()}]})
                }
            }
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
        _ => {
            return json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unknown method or tool"}})
        }
    };
    json!({"jsonrpc":"2.0","id":id,"result":result})
}
async fn delegate(app: &App, task: &str, params: &Value) -> Result<Value> {
    let args = params["arguments"].clone();
    let (mut result, request_id) = match params["name"].as_str() {
        Some("create_task") => {
            let input = serde_json::from_value(args)?;
            (app.db.dispatch_task(task, &input)?, input.request_id)
        }
        Some("rework_task") => {
            let input = serde_json::from_value(args)?;
            (app.db.rework_task(task, &input)?, input.request_id)
        }
        _ => anyhow::bail!("Unknown worker tool"),
    };
    while matches!(result["status"].as_str(), Some("pending" | "running")) {
        tokio::time::sleep(Duration::from_millis(150)).await;
        result = app.db.assignment(task, &request_id)?;
    }
    Ok(result)
}
