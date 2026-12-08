//! Task-scoped model transport. Agent runtimes receive only a local capability.
mod codex;
mod http;
mod messages;
mod pool;
use crate::model_providers::Service;
use crate::{agents::AgentKind, App};
use anyhow::{ensure, Context, Result};
use axum::{
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Router,
};
use serde_json::{json, Value};
use std::sync::Arc;

pub(crate) struct Gateway {
    pub env: Vec<(String, String)>,
    pub quota_wait: Option<Arc<std::sync::atomic::AtomicBool>>,
    server: tokio::task::JoinHandle<()>,
    _files: tempfile::TempDir,
    _lifetime: tokio::sync::watch::Sender<()>,
}
impl Drop for Gateway {
    fn drop(&mut self) {
        self.server.abort();
    }
}
pub(crate) trait Provider: Send + Sync {
    fn request<'a>(
        &'a self,
        client: &'a reqwest::Client,
        headers: HeaderMap,
        body: Bytes,
    ) -> futures_util::future::BoxFuture<'a, Result<reqwest::Response>>;
}
struct Connection {
    provider: Box<dyn Provider>,
    messages_model: Option<String>,
    capability: String,
    client: reqwest::Client,
    lifetime: tokio::sync::watch::Receiver<()>,
}
impl Gateway {
    async fn bind(
        kind: AgentKind,
        provider: Box<dyn Provider>,
        api: &str,
        path: &str,
        catalog: Value,
        model: Option<&str>,
    ) -> Result<Self> {
        let models = catalog["models"]
            .as_array()
            .context("Missing provider models")?;
        let dsh_id = model
            .and_then(|s| serde_json::from_str::<[String; 2]>(s).ok())
            .filter(|v| v[0] == "cala");
        let model = dsh_id.as_ref().map(|v| v[1].as_str()).or(model);
        let selected = model
            .map(|m| m.strip_prefix("cala/").unwrap_or(m))
            .or_else(|| {
                models
                    .iter()
                    .find(|m| m["is_default"] == true)
                    .or_else(|| models.first())
                    .and_then(|m| m["id"].as_str())
            })
            .context("No provider model available")?;
        ensure!(
            models.iter().any(|m| m["id"] == selected),
            "Model is not available for this account"
        );
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
        let base = format!("http://{}", listener.local_addr()?);
        let capability = uuid::Uuid::new_v4().to_string();
        let files = tempfile::tempdir()?;
        let env = crate::agents::gateway::configure(
            kind,
            &files,
            api,
            &base,
            &capability,
            models,
            selected,
        )?;
        let (lifetime, receiver) = tokio::sync::watch::channel(());
        let state = Arc::new(Connection {
            provider,
            messages_model: (kind == AgentKind::Claude).then(|| selected.to_owned()),
            lifetime: receiver,
            capability,
            client: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
        });
        let router = Router::new()
            .route(
                if kind == AgentKind::Claude {
                    "/v1/messages"
                } else {
                    path
                },
                post(responses),
            )
            .layer(DefaultBodyLimit::disable())
            .with_state(state);
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        Ok(Self {
            env,
            quota_wait: None,
            server,
            _files: files,
            _lifetime: lifetime,
        })
    }
}

async fn responses(
    State(state): State<Arc<Connection>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if headers.get("authorization").and_then(|h| h.to_str().ok())
        != Some(format!("Bearer {}", state.capability).as_str())
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let mut collect = false;
    let body = if let Some(model) = &state.messages_model {
        let request = serde_json::from_slice::<Value>(&body)
            .map_err(anyhow::Error::from)
            .and_then(|v| {
                collect = v["stream"] != true;
                messages::request(&v, model)
            });
        match request {
            Ok(v) => Bytes::from(v.to_string()),
            Err(error) => return (StatusCode::BAD_REQUEST, axum::Json(json!({
                "type":"error","error":{"type":"invalid_request_error","message":error.to_string()}
            }))).into_response(),
        }
    } else {
        body
    };
    let mut lifetime = state.lifetime.clone();
    let result = tokio::select! {
        result = state.provider.request(&state.client, headers, body) => result.and_then(|response| match &state.messages_model {Some(model) if response.status().is_success()=>Ok(messages::response(response,model.clone(),state.lifetime.clone())),_=>stream_response(response,state.lifetime.clone())}),
        _ = lifetime.changed() => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    };
    let result = match result {
        Ok(r) if collect && r.status().is_success() => messages::collected(r).await,
        other => other,
    };
    match result {
        Ok(response) => response,
        Err(error) => (
            StatusCode::BAD_GATEWAY,
            axum::Json(json!({"error":{"message":error.to_string()}})),
        )
            .into_response(),
    }
}
fn stream_response(
    upstream: reqwest::Response,
    mut lifetime: tokio::sync::watch::Receiver<()>,
) -> Result<Response> {
    use futures_util::StreamExt;
    let mut response = Response::builder().status(upstream.status());
    for name in [
        "content-type",
        "retry-after",
        "x-request-id",
        "content-encoding",
    ] {
        if let Some(value) = upstream.headers().get(name) {
            response = response.header(name, value);
        }
    }
    Ok(
        response.body(Body::from_stream(upstream.bytes_stream().take_until(
            async move {
                let _ = lifetime.changed().await;
            },
        )))?,
    )
}

pub(crate) struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub base: Option<&'static str>,
    pub api: &'static str,
    path: &'static str,
    transport: fn(&Service, &str) -> Box<dyn Provider>,
    pub catalog: for<'a> fn(
        &'a Service,
        AgentKind,
        &'a std::path::Path,
        &'a str,
    ) -> futures_util::future::BoxFuture<'a, Result<Value>>,
}
include!(concat!(env!("OUT_DIR"), "/gateway_presets.rs"));
pub(crate) fn preset(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|provider| provider.id == id)
}

pub(crate) fn sources() -> Value {
    json!(PRESETS
        .iter()
        .filter(|p| p.base.is_some())
        .map(|p| json!({"id":p.id,"name":p.name,"auth":"api_key","protocol":p.api}))
        .collect::<Vec<_>>())
}
