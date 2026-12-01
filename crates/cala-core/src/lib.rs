//! HTTP client shared by Cala terminal interfaces.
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

#[derive(Clone)]
pub struct CoreClient {
    http: reqwest::Client,
    base: Url,
    token: Option<String>,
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
        Ok(Self { http, base, token })
    }

    pub fn from_env() -> Result<Self> {
        let base = env::var("CALA_URL").unwrap_or_else(|_| "http://127.0.0.1:4318".into());
        let token = match env::var("CALA_TOKEN") {
            Ok(token) => Some(token),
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
        let url = self.base.join(path)?;
        ensure!(
            path.starts_with('/') && url.origin() == self.base.origin(),
            "Expected a path on the configured Core"
        );
        let public = matches!(url.path(), "/v1/pairing/host" | "/v1/pairing/claim");
        let mut request = self.http.request(method, url);
        if !public {
            request = request.bearer_auth(
                self.token
                    .as_deref()
                    .context("Set CALA_TOKEN or point CALA_DATA_DIR at the running Core")?,
            );
        }
        if let Some(id) = key {
            request = request.header("Idempotency-Key", id.to_string());
        }
        if let Some(body) = body {
            request = request.json(body);
        }
        let response = request.send().await.context("Could not reach Cala Core")?;
        if !response.status().is_success() {
            bail!("HTTP {}: {}", response.status(), response.text().await?);
        }
        Ok(response)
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
