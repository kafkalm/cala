//! The HTTPS ingress terminates WSS. The two endpoints terminate the inner TLS
//! connection. The broker only forwards binary frames between the data sockets.
mod admission;
use admission::{Admission, Grant};
use anyhow::Result;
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
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::{sleep_until, Instant},
};
use uuid::Uuid;

struct Broker {
    admission: Admission,
    sessions: Mutex<Sessions>,
}

#[derive(Clone)]
struct Control {
    tx: mpsc::Sender<Uuid>,
    deadline: watch::Receiver<Option<Instant>>,
}

// A renewed control lease covers its existing streams. If control drops, its
// last deadline still bounds the streams while the host reconnects.
async fn expired(mut deadline: watch::Receiver<Option<Instant>>) {
    loop {
        let Some(at) = *deadline.borrow_and_update() else {
            return std::future::pending().await;
        };
        tokio::select! {
            _ = sleep_until(at) => return,
            result = deadline.changed() => if result.is_err() {
                return sleep_until(at).await;
            },
        }
    }
}

#[derive(Default)]
struct Sessions {
    hosts: HashMap<String, Control>,
    waiting: HashMap<(String, Uuid), oneshot::Sender<WebSocket>>,
}
type Shared = Arc<Broker>;

fn authenticate(b: &Shared, h: &HeaderMap) -> Result<Grant, StatusCode> {
    let token = h
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or(StatusCode::UNAUTHORIZED)?;
    b.admission
        .authenticate(token)
        .ok_or(StatusCode::UNAUTHORIZED)
}

async fn control(
    State(b): State<Shared>,
    h: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<Response, StatusCode> {
    let Grant { route, deadline } = authenticate(&b, &h)?;
    Ok(ws.on_upgrade(move |mut socket| async move {
        let (tx, mut rx) = mpsc::channel(32);
        let (renew, expiry) = watch::channel(deadline);
        let control = Control {
            tx: tx.clone(),
            deadline: expiry.clone(),
        };
        b.sessions
            .lock()
            .unwrap()
            .hosts
            .insert(route.clone(), control);
        let serve = async {
            let mut heartbeat = tokio::time::interval(Duration::from_secs(20));
            let mut alive = true;
            loop {
                tokio::select! {
                    id = rx.recv() => match id {
                        Some(id) => {
                            if socket.send(Message::Text(id.to_string().into())).await.is_err() {
                                break;
                            }
                        },
                        None => break,
                    },
                    _ = heartbeat.tick() => {
                        if !alive || socket.send(Message::Ping(Default::default())).await.is_err() {
                            break;
                        }
                        alive = false;
                    }
                    frame = socket.recv() => match frame {
                        Some(Ok(Message::Pong(_))) => alive = true,
                        Some(Ok(Message::Text(token))) if deadline.is_some() => {
                            let Some(grant) = b.admission.authenticate(&token) else { break };
                            if grant.route != route || grant.deadline.is_none() { break }
                            renew.send_replace(grant.deadline);
                        }
                        _ => break,
                    },
                }
            }
        };
        tokio::select! {
            _ = expired(expiry) => {},
            _ = serve => {},
        }
        let mut guard = b.sessions.lock().unwrap();
        if guard
            .hosts
            .get(&route)
            .is_some_and(|v| v.tx.same_channel(&tx))
        {
            guard.hosts.remove(&route);
        }
    }))
}

async fn dial(
    State(b): State<Shared>,
    Path(route): Path<String>,
    ws: WebSocketUpgrade,
) -> Result<Response, StatusCode> {
    let Control { tx, deadline } = b
        .sessions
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
        b.sessions
            .lock()
            .unwrap()
            .waiting
            .insert(key.clone(), attach);
        let host = if tx.try_send(id).is_ok() {
            tokio::time::timeout(Duration::from_secs(8), rx)
                .await
                .ok()
                .and_then(Result::ok)
        } else {
            None
        };
        b.sessions.lock().unwrap().waiting.remove(&key);
        if let Some(mut host) = host {
            let pump = async {
                loop {
                    tokio::select! {
                        msg = client.recv() => if !forward(msg, &mut host).await {break},
                        msg = host.recv() => if !forward(msg, &mut client).await {break},
                    }
                }
            };
            tokio::select! {
                _ = expired(deadline) => {},
                _ = pump => {},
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
    let route = authenticate(&b, &h)?.route;
    let sender = b
        .sessions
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
    let broker = Broker {
        admission: Admission::load()?,
        sessions: Mutex::default(),
    };
    let app = Router::new()
        .route("/control", get(control))
        .route("/dial/{route}", get(dial))
        .route("/attach/{id}", get(attach))
        .with_state(Arc::new(broker));
    let listener = tokio::net::TcpListener::bind(
        std::env::var("CALA_RELAY_LISTEN").unwrap_or_else(|_| "127.0.0.1:4320".into()),
    )
    .await?;
    axum::serve(listener, app).await?;
    Ok(())
}
