// A commander gets a private stdio MCP server. The relay only forwards bytes;
// task ownership, execution and results remain in the host.
use crate::App;
use anyhow::{ensure, Context, Result};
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
    pub async fn start(app: Arc<App>, parent: String) -> Result<Self> {
        let socket = TcpListener::bind(("127.0.0.1", 0)).await?;
        let port = socket.local_addr()?.port();
        let key = uuid::Uuid::new_v4().to_string();
        let config =
            json!({"command":std::env::current_exe()?,"args":["worker-mcp",port.to_string(),key]});
        let listener = tokio::spawn(async move {
            let mut clients = JoinSet::new();
            loop {
                tokio::select! {
                    Ok((stream,_))=socket.accept()=>{clients.spawn(connection(stream,app.clone(),parent.clone(),key.clone()));},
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
async fn connection(stream: TcpStream, app: Arc<App>, parent: String, key: String) -> Result<()> {
    let (rx, mut tx) = stream.into_split();
    let mut lines = BufReader::new(rx).lines();
    ensure!(
        lines.next_line().await?.as_ref() == Some(&key),
        "Invalid capability"
    );
    let mut calls = JoinSet::new();
    loop {
        tokio::select! {
            line = lines.next_line() => {
                let Some(line) = line? else { return Ok(()) };
                let frame: Value = serde_json::from_str(&line)?;
                if let Some(id) = frame.get("id").cloned() {
                    let app = app.clone();
                    let parent = parent.clone();
                    calls.spawn(async move { respond(&app,&parent,id,&frame).await });
                }
            },
            Some(response) = calls.join_next() => {
                tx.write_all(format!("{}\n",response?).as_bytes()).await?;
            },
        }
    }
}

async fn respond(app: &App, parent: &str, id: Value, frame: &Value) -> Value {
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
            let mut schema = json!({"type":"object","properties":{
                "request_id":{"type":"string","description":"New key for this assignment. Reuse only for an identical retry."},
                "instructions":{"type":"string"}
            },"required":["request_id","instructions"],"additionalProperties":false});
            let create = json!({"name":"create_task","description":"Start an independent child Task with a new Session and return its result.","inputSchema":schema});
            schema["properties"]["task_id"] = json!({"type":"string","minLength":1,"description":"The child task_id returned with the result to revise."});
            schema["required"] = json!(["request_id", "instructions", "task_id"]);
            let rework = json!({"name":"rework_task","description":"Revise the specified child's result in its existing Session.","inputSchema":schema});
            json!({"tools":[create,rework]})
        }
        Some("tools/call")
            if matches!(params["name"].as_str(), Some("create_task" | "rework_task")) =>
        {
            let (error, text) = match delegate(app, parent, params).await {
                Ok(receipt) => (receipt["status"] != "completed", receipt.to_string()),
                Err(error) => (true, error.to_string()),
            };
            json!({"isError":error,"content":[{"type":"text","text":text}]})
        }
        _ => {
            return json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unknown method or tool"}})
        }
    };
    json!({"jsonrpc":"2.0","id":id,"result":result})
}
async fn delegate(app: &App, parent: &str, params: &Value) -> Result<Value> {
    let args = params["arguments"].clone();
    let (mut result, request_id) = match params["name"].as_str() {
        Some("create_task") => {
            let input = serde_json::from_value(args)?;
            (app.db.create_child(parent, &input)?, input.request_id)
        }
        Some("rework_task") => {
            let input = serde_json::from_value(args)?;
            (app.db.rework_child(parent, &input)?, input.request_id)
        }
        _ => anyhow::bail!("Unknown worker tool"),
    };
    while matches!(result["status"].as_str(), Some("pending" | "running")) {
        tokio::time::sleep(Duration::from_millis(150)).await;
        result = app.db.assignment(parent, &request_id)?;
    }
    Ok(result)
}
