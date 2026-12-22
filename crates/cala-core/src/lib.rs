//! HTTP client shared by Cala terminal interfaces.
mod cli;
pub mod session_access;
pub use cli::cli_main;
#[cfg(unix)]
pub mod session_pipe;
use anyhow::{bail, ensure, Context, Result};
use reqwest::{Method, Response, Url};
use serde_json::Value;
use std::{env, fs, path::PathBuf};
use uuid::Uuid;

pub fn data_dir() -> Result<PathBuf> {
    if let Some(dir) = env::var_os("CALA_DATA_DIR").filter(|dir| !dir.is_empty()) {
        return Ok(dir.into());
    }
    Ok(env::home_dir()
        .context("Cannot locate the user home directory")?
        .join(".cala"))
}

pub const SKILL: &str = include_str!("../../../skills/cala/SKILL.md");

#[derive(Debug)]
pub struct CoreError {
    pub status: reqwest::StatusCode,
    pub body: String,
}

impl std::fmt::Display for CoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HTTP {}: {}", self.status, self.body)
    }
}
impl std::error::Error for CoreError {}

#[derive(Clone)]
pub struct CoreClient {
    http: reqwest::Client,
    base: Url,
    token: Option<String>,
    reason: Option<String>,
    #[cfg(unix)]
    pipe: Option<PathBuf>,
}

impl CoreClient {
    pub fn new(base: Url, token: Option<String>) -> Result<Self> {
        ensure!(
            matches!(base.scheme(), "http" | "https"),
            "Expected an HTTP Core URL"
        );
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            http,
            base,
            token,
            reason: None,
            #[cfg(unix)]
            pipe: None,
        })
    }

    pub fn is_bot(&self) -> bool {
        #[cfg(unix)]
        if self.pipe.is_some() {
            return env::var("CALA_ROLE").as_deref() == Ok("bot");
        }
        self.token.as_deref().is_some_and(|v| v.starts_with("bot-"))
    }

    pub fn with_reason(mut self, reason: &str) -> Self {
        self.reason = Some(base64::encode(reason.chars().take(320).collect::<String>()));
        self
    }

    pub fn from_env() -> Result<Self> {
        #[cfg(unix)]
        if let Some(dir) = env::var_os("CALA_CLI_DIR") {
            let mut client = Self::new(Url::parse("http://localhost")?, None)?;
            client.pipe = Some(dir.into());
            return Ok(client);
        }
        let base = env::var("CALA_URL").unwrap_or_else(|_| "http://127.0.0.1:4318".into());
        let token = match env::var("CALA_TOKEN") {
            Ok(token) => Some(token),
            Err(_) if env::var_os("CALA_ROLE").is_some() => {
                bail!("Missing Cala session credentials")
            }
            Err(_) => match fs::read_to_string(data_dir()?.join("token")) {
                Ok(t) => Some(t.trim().to_owned()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(e.into()),
            },
        };
        Self::new(Url::parse(&base)?, token)
    }

    pub async fn request(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        key: Option<Uuid>,
    ) -> Result<Response> {
        let scoped;
        let path = if self.is_bot() && path.starts_with("/v1/hosts/") {
            scoped = path.replacen("/v1/hosts/", "/v1/workspace/v2/hosts/", 1);
            scoped.as_str()
        } else {
            path
        };
        let url = self.base.join(path)?;
        ensure!(
            path.starts_with('/') && url.origin() == self.base.origin(),
            "Expected a path on the configured Core"
        );
        let pairing = matches!(url.path(), "/v1/pairing/host" | "/v1/pairing/claim");
        let mut request = self.http.request(method, url);
        if let Some(reason) = &self.reason {
            request = request.header("x-cala-reason", reason);
        }
        if let Some(id) = key {
            request = request.header("Idempotency-Key", id.to_string());
        }
        if let Some(body) = body {
            request = request.json(body);
        }
        let response = self.send(request, pairing).await?;
        if !response.status().is_success() {
            return Err(CoreError {
                status: response.status(),
                body: response.text().await?,
            }
            .into());
        }
        Ok(response)
    }

    async fn send(&self, mut request: reqwest::RequestBuilder, pairing: bool) -> Result<Response> {
        #[cfg(unix)]
        if let Some(dir) = &self.pipe {
            return session_pipe::send(dir, request.build()?)
                .await
                .context("Could not reach the current Cala session");
        }
        if !pairing {
            request = request.bearer_auth(
                self.token
                    .as_deref()
                    .context("Set CALA_TOKEN or point CALA_DATA_DIR at the running Core")?,
            );
        }
        request.send().await.context("Could not reach Cala Core")
    }

    pub async fn events_after(&self, host: Option<&str>, cursor: u64) -> Result<Value> {
        let path = host_path(host, &format!("/v1/events?after={cursor}"))?;
        Ok(self
            .request(Method::GET, &path, None, None)
            .await?
            .json()
            .await?)
    }
}

pub fn host_path(host: Option<&str>, path: &str) -> Result<String> {
    if let Some(host) = host {
        Uuid::parse_str(host).context("Invalid host ID")?;
        let suffix = path
            .strip_prefix("/v1/")
            .context("Device selection requires a /v1/ route")?;
        Ok(format!("/v1/hosts/{host}/{suffix}"))
    } else {
        Ok(path.to_owned())
    }
}
