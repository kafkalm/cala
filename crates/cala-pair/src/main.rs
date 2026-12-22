//! Single-node, in-memory implementation of the Cala Pair HTTP protocol.
//! Only the issuing Core consumes an invitation and grants device access.
use axum::{
    body::Bytes,
    extract::{rejection::BytesRejection, ConnectInfo, DefaultBodyLimit, Path, State},
    http::{header::CACHE_CONTROL, HeaderMap, Method, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use rand::distr::{Distribution, Uniform};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[cfg(test)]
mod tests;

struct Invitation {
    owner: String,
    expires_at: u64,
    payload: Value,
    name: String,
}

#[derive(Default)]
struct Registry {
    codes: HashMap<String, Invitation>,
    owners: HashMap<String, String>,
    attempts: HashMap<IpAddr, (u64, u32)>,
}

fn reply(status: StatusCode, body: Value) -> Response {
    (status, [(CACHE_CONTROL, "no-store")], Json(body)).into_response()
}

fn error(status: StatusCode, message: &str) -> Response {
    reply(status, json!({"error": message}))
}

impl Registry {
    fn expire(&mut self, now: u64) {
        self.codes.retain(|_, row| row.expires_at > now);
        self.owners.retain(|_, code| self.codes.contains_key(code));
        self.attempts.retain(|_, (until, _)| *until > now);
    }

    fn allow(&mut self, ip: IpAddr, now: u64) -> bool {
        let window = self.attempts.entry(ip).or_default();
        if window.0 <= now {
            *window = (now + 60, 0);
        }
        window.1 += 1;
        window.1 <= 30
    }

    fn register(&mut self, mut body: Value, now: u64) -> Response {
        let Some(payload) = body.get_mut("qr_payload").map(Value::take) else {
            return error(StatusCode::BAD_REQUEST, "Invalid invitation");
        };
        let owner = body["owner"].as_str().unwrap_or_default();
        let name = body["name"].as_str().unwrap_or_default();
        let expires_at = body["expires_at"].as_u64().unwrap_or_default();
        if !matches!(payload["version"].as_u64(), Some(1 | 2))
            || !payload["host_id"].is_string()
            || !payload["code"].is_string()
            || !payload["local_url"].is_string()
            // The Worker measures JS string lengths in UTF-16 code units.
            || payload.to_string().encode_utf16().count() > 8192
            || name.trim().is_empty()
            || name.encode_utf16().count() > 80
            || owner.len() != 32
            || !owner
                .bytes()
                .all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
            || expires_at <= now
            || expires_at > now + 300
        {
            return error(StatusCode::BAD_REQUEST, "Invalid invitation");
        }
        if let Some(code) = self.owners.get(owner) {
            let row = &self.codes[code];
            if row.expires_at > now {
                return reply(
                    StatusCode::OK,
                    json!({"code":code,"expires_at":row.expires_at}),
                );
            }
            self.codes.remove(code);
        }
        let range = Uniform::new(0u32, 100_000_000).unwrap();
        let code = loop {
            let candidate = format!("{:08}", range.sample(&mut rand::rng()));
            if !self.codes.contains_key(&candidate) {
                break candidate;
            }
        };
        self.owners.insert(owner.to_owned(), code.clone());
        self.codes.insert(
            code.clone(),
            Invitation {
                owner: owner.to_owned(),
                expires_at,
                name: name.trim().to_owned(),
                payload,
            },
        );
        reply(
            StatusCode::CREATED,
            json!({"code":code,"expires_at":expires_at}),
        )
    }

    fn resolve(&self, code: &str, now: u64) -> Response {
        if code.len() != 8 || !code.bytes().all(|c| c.is_ascii_digit()) {
            return error(StatusCode::BAD_REQUEST, "Enter an eight-digit code");
        }
        let Some(row) = self.codes.get(code).filter(|r| r.expires_at > now) else {
            return error(StatusCode::NOT_FOUND, "Code expired or not found");
        };
        reply(
            StatusCode::OK,
            json!({
                "qr_payload":row.payload, "name":row.name, "expires_at":row.expires_at
            }),
        )
    }

    fn cancel(&mut self, code: &str, owner: &Value) -> Response {
        if let Some(row) = self.codes.get(code) {
            if owner != &row.owner {
                return error(StatusCode::FORBIDDEN, "Invalid owner");
            }
            self.owners.remove(&row.owner);
            self.codes.remove(code);
        }
        reply(StatusCode::OK, json!({"ok":true}))
    }
}

struct Pair {
    registry: Mutex<Registry>,
    proxy_secret: Option<String>,
}

impl Pair {
    fn client_ip(&self, peer: IpAddr, headers: &HeaderMap) -> IpAddr {
        let Some(secret) = &self.proxy_secret else {
            return peer;
        };
        if headers
            .get("x-pair-proxy")
            .is_none_or(|value| value != secret)
        {
            return peer;
        }
        headers
            .get("x-pair-client")
            .and_then(|value| value.to_str().ok()?.parse().ok())
            .unwrap_or(peer)
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

async fn handle(
    State(pair): State<Arc<Pair>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(action): Path<String>,
    method: Method,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    let bytes = match body {
        Ok(bytes) => bytes,
        Err(err) if err.status() == StatusCode::PAYLOAD_TOO_LARGE => {
            return error(StatusCode::PAYLOAD_TOO_LARGE, "Request too large");
        }
        Err(_) => return error(StatusCode::BAD_REQUEST, "Invalid request"),
    };
    let Ok(body) = serde_json::from_slice::<Value>(&bytes) else {
        return error(StatusCode::BAD_REQUEST, "Invalid request");
    };
    let ip = pair.client_ip(peer.ip(), &headers);
    let mut registry = pair.registry.lock().unwrap();
    let now = now();
    if !registry.allow(ip, now) {
        return error(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many attempts. Try again in a minute.",
        );
    }
    let code = body["code"].as_str().unwrap_or_default();
    match (method, action.as_str()) {
        (Method::POST, "codes") => registry.register(body, now),
        (Method::POST, "resolve") => registry.resolve(code, now),
        (Method::DELETE, "codes") => registry.cancel(code, &body["owner"]),
        _ => error(StatusCode::NOT_FOUND, "Not found"),
    }
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let pair = Arc::new(Pair {
        registry: Mutex::default(),
        proxy_secret: std::env::var("PAIR_PROXY_SECRET")
            .ok()
            .filter(|s| !s.is_empty()),
    });
    let cleanup = pair.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            cleanup.registry.lock().unwrap().expire(now());
        }
    });
    let app = Router::new()
        .route(
            "/v1/pair/health",
            get(async || reply(StatusCode::OK, json!({"service":"Cala Pair"}))),
        )
        .route("/v1/pair/{action}", post(handle).delete(handle))
        .layer(DefaultBodyLimit::max(12 * 1024))
        .with_state(pair);
    let addr = std::env::var("CALA_PAIR_LISTEN").unwrap_or_else(|_| "127.0.0.1:8799".into());
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
}
