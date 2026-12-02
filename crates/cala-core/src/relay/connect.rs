//! Operator configuration stays outside invitations. Only a connector credential
//! scoped to this executor is passed to cloudflared.
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::HashMap, path::Path, time::Duration};
use url::Url;

pub(super) struct Settings {
    pub relay: Url,
    pub key: String,
    pub connect: Option<Url>,
}

impl Settings {
    pub fn load(dir: &Path) -> Result<Option<Self>> {
        let local = dir.join("remote.env");
        let legacy = std::env::home_dir().map(|p| p.join(".config/cala-relay/cala.net.cn.env"));
        let config = if !local.exists() && std::env::var_os("CALA_DATA_DIR").is_none() {
            legacy.unwrap_or(local)
        } else {
            local
        };
        let contents = match std::fs::read_to_string(config) {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e.into()),
        };
        let file: HashMap<_, _> = contents
            .lines()
            .filter_map(|line| {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    return None;
                }
                line.split_once('=')
            })
            .collect();
        let get = |name: &str| {
            std::env::var(name)
                .ok()
                .or_else(|| file.get(name).map(|v| v.to_string()))
        };
        let relay = get("CALA_RELAY_URL");
        let Some(key) = get("CALA_RELAY_HOST_KEY") else {
            ensure!(relay.is_none(), "Missing Relay registration key");
            return Ok(None);
        };
        let relay = relay.unwrap_or_else(|| "https://cala.net.cn".into());
        let relay = crate::peers::origin(&relay, false)?;
        let connect = get("CALA_CONNECT_URL").or_else(|| {
            (relay.as_str() == "https://cala.net.cn/").then(|| "https://cala.now".into())
        });
        let connect = connect
            .filter(|s| !s.is_empty())
            .map(|s| crate::peers::origin(&s, true))
            .transpose()?;
        Ok(Some(Self {
            relay,
            key,
            connect,
        }))
    }
}

pub(super) fn proof(key: &str) -> String {
    format!("{:x}", Sha256::digest(format!("cala-connect-v1:{key}")))
}

pub(super) fn endpoint(control: &Url, key: &str) -> Result<Url> {
    let id = format!("{:x}", Sha256::digest(proof(key)));
    let mut url = control.clone();
    url.set_host(Some(&format!(
        "core-{}.{}",
        &id[..32],
        control.domain().context("Connect requires a DNS domain")?
    )))?;
    Ok(url)
}

#[derive(Deserialize)]
struct Allocation {
    token: String,
    hostname: String,
}

pub(super) async fn run(host: std::sync::Arc<super::Host>, control: Url, port: u16) {
    let Ok(client) = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(20))
        .build()
    else {
        return;
    };
    let mut delay = 1;
    loop {
        let result: Result<()> = async {
            let allocation: Allocation = client
                .post(control.join("/v1/connect/tunnel")?)
                .bearer_auth(proof(&host.key))
                .json(&serde_json::json!({"port":port}))
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            ensure!(
                host.managed.as_ref().and_then(Url::domain) == Some(allocation.hostname.as_str()),
                "Unexpected tunnel hostname"
            );
            let mut child = tokio::process::Command::new(
                std::env::var_os("CALA_CLOUDFLARED_BIN").unwrap_or_else(|| "cloudflared".into()),
            )
            .args(["tunnel", "--no-autoupdate", "run"])
            .env("TUNNEL_TOKEN", allocation.token)
            .env_remove("CALA_TOKEN")
            .env_remove("CALA_RELAY_HOST_KEY")
            .kill_on_drop(true)
            .spawn()
            .context("Start cloudflared")?;
            let start = std::time::Instant::now();
            child.wait().await?;
            if start.elapsed() > Duration::from_secs(60) {
                delay = 1
            }
            Ok(())
        }
        .await;
        if let Err(error) = result {
            eprintln!("Cala managed tunnel: {error}");
        }
        tokio::time::sleep(Duration::from_secs(delay)).await;
        delay = (delay * 2).min(60);
    }
}
