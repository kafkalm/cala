//! The HTTPS ingress terminates WSS. The two endpoints terminate the inner TLS
//! connection. The broker only forwards binary frames between the data sockets.
use anyhow::{ensure, Result};
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, State,
    },
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::get,
    Router,
};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

#[derive(Default)]
struct Broker {
    tokens: HashSet<String>,
    hosts: HashMap<String, mpsc::Sender<Uuid>>,
    waiting: HashMap<(String, Uuid), oneshot::Sender<WebSocket>>,
}
type Shared = Arc<Mutex<Broker>>;

fn authenticate(b: &Shared, h: &HeaderMap) -> Result<String, StatusCode> {
    let token = h
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or(StatusCode::UNAUTHORIZED)?;
    let route = format!("{:x}", Sha256::digest(token));
    b.lock()
        .unwrap()
        .tokens
        .contains(&route)
        .then_some(route)
        .ok_or(StatusCode::UNAUTHORIZED)
}

async fn control(
    State(b): State<Shared>,
    h: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<Response, StatusCode> {
    let route = authenticate(&b, &h)?;
    Ok(ws.on_upgrade(move |mut socket| async move {
        let (tx, mut rx) = mpsc::channel(32);
        b.lock().unwrap().hosts.insert(route.clone(), tx.clone());
        let mut heartbeat = tokio::time::interval(Duration::from_secs(20));
        let mut alive = true;
        loop {
            tokio::select! {
                id = rx.recv() => match id {
                    Some(id) => if socket.send(Message::Text(id.to_string().into())).await.is_err(){break},
                    None => break,
                },
                _ = heartbeat.tick() => {
                    if !alive || socket.send(Message::Ping(Default::default())).await.is_err(){break}
                    alive = false;
                }
                frame = socket.recv() => match frame {
                    Some(Ok(Message::Pong(_))) => alive = true,
                    _ => break,
                },
            }
        }
        let mut guard = b.lock().unwrap();
        if guard.hosts.get(&route).is_some_and(|v|v.same_channel(&tx)){guard.hosts.remove(&route);}
    }))
}

async fn dial(
    State(b): State<Shared>,
    Path(route): Path<String>,
    ws: WebSocketUpgrade,
) -> Result<Response, StatusCode> {
    let tx = b
        .lock()
        .unwrap()
        .hosts
        .get(&route)
        .cloned()
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(ws.on_upgrade(move |mut client| async move {
        let id = Uuid::new_v4();
        let (attach, rx) = oneshot::channel();
        let key = (route, id);
        b.lock().unwrap().waiting.insert(key.clone(), attach);
        let host = if tx.try_send(id).is_ok() {
            tokio::time::timeout(Duration::from_secs(8), rx)
                .await
                .ok()
                .and_then(Result::ok)
        } else {
            None
        };
        b.lock().unwrap().waiting.remove(&key);
        if let Some(mut host) = host {
            loop {
                tokio::select! {
                    msg = client.recv() => if !forward(msg, &mut host).await {break},
                    msg = host.recv() => if !forward(msg, &mut client).await {break},
                }
            }
        }
    }))
}

async fn forward(frame: Option<Result<Message, axum::Error>>, to: &mut WebSocket) -> bool {
    match frame {
        Some(Ok(msg @ Message::Binary(_))) => to.send(msg).await.is_ok(),
        Some(Ok(Message::Ping(_) | Message::Pong(_))) => true,
        _ => false,
    }
}

async fn attach(
    State(b): State<Shared>,
    h: HeaderMap,
    Path(id): Path<Uuid>,
    ws: WebSocketUpgrade,
) -> Result<Response, StatusCode> {
    let route = authenticate(&b, &h)?;
    let sender = b
        .lock()
        .unwrap()
        .waiting
        .remove(&(route, id))
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(ws.on_upgrade(move |socket| async move {
        let _ = sender.send(socket);
    }))
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut broker = Broker::default();
    for key in std::env::var("CALA_RELAY_HOST_KEYS")?.split(',') {
        ensure!(
            key.len() >= 32,
            "Use independent high-entropy host keys of at least 32 characters"
        );
        broker.tokens.insert(format!("{:x}", Sha256::digest(key)));
    }
    let app = Router::new()
        .route("/control", get(control))
        .route("/dial/{route}", get(dial))
        .route("/attach/{id}", get(attach))
        .with_state(Arc::new(Mutex::new(broker)));
    let listener = tokio::net::TcpListener::bind(
        std::env::var("CALA_RELAY_LISTEN").unwrap_or_else(|_| "127.0.0.1:4320".into()),
    )
    .await?;
    axum::serve(listener, app).await?;
    Ok(())
}
