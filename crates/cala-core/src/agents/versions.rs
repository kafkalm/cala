use super::{install, AgentKind};
use crate::App;
use anyhow::{Context, Result};
use reqwest::Client;
use semver::Version;
use serde_json::{json, Value};
use std::{path::Path, time::Duration};

pub(super) fn version(text: &str) -> Result<Version> {
    text.split_whitespace()
        .find_map(|word| {
            Version::parse(word.trim_matches(|c| matches!(c, 'v' | '(' | ')' | ','))).ok()
        })
        .context("Unrecognized version")
}

async fn metadata(client: &Client, url: &str) -> Result<Value> {
    Ok(client
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?)
}

async fn npm(client: &Client, package: &str) -> Result<Version> {
    let data = metadata(
        client,
        &format!("https://registry.npmjs.org/{package}/latest"),
    )
    .await?;
    version(data["version"].as_str().context("Missing npm version")?)
}

fn comparison(name: &str, current: &Version, latest: &Version) -> Value {
    json!({"name":name,"current":current.to_string(),"latest":latest.to_string(),
           "available":latest.cmp_precedence(current).is_gt()})
}

pub(super) fn adapter_version(path: &Path) -> Result<Version> {
    let real = path.canonicalize()?;
    for dir in real.ancestors().skip(1) {
        let Ok(bytes) = std::fs::read(dir.join("package.json")) else {
            continue;
        };
        let data: Value = serde_json::from_slice(&bytes)?;
        if data["name"] == "@openma/pi-acp" {
            return version(
                data["version"]
                    .as_str()
                    .context("Missing adapter version")?,
            );
        }
    }
    anyhow::bail!("Cannot identify installed openma-pi-acp version")
}

async fn pi_latest(client: &Client) -> Result<Version> {
    let latest = npm(client, "@earendil-works/pi-coding-agent").await?;
    if latest.major == 1 && latest.pre.is_empty() {
        return Ok(latest);
    }
    let data = metadata(
        client,
        "https://registry.npmjs.org/@earendil-works/pi-coding-agent",
    )
    .await?;
    data["versions"]
        .as_object()
        .context("Missing Pi releases")?
        .keys()
        .filter_map(|v| Version::parse(v).ok())
        .filter(|v| v.major == 1 && v.pre.is_empty())
        .max()
        .context("No compatible Pi release")
}

pub async fn check(app: &App, kind: AgentKind) -> Result<Value> {
    let row = install::detect(app, kind).await;
    let client = Client::builder().timeout(Duration::from_secs(5)).build()?;
    if kind == AgentKind::Pi {
        let checks = row["components"]
            .as_object()
            .context("Missing Pi components")?
            .iter()
            .filter(|(_, part)| part["installed"] == true)
            .map(|(id, part)| {
                let client = &client;
                async move {
                    let name = if id == "pi" { "Pi" } else { id.as_str() };
                    let current = part["version"].as_str().and_then(|v| version(v).ok());
                    let latest = if id == "pi" {
                        pi_latest(client).await
                    } else {
                        npm(client, "@openma/pi-acp").await
                    };
                    let mut result = match (current, latest) {
                        (Some(from), Ok(to)) => comparison(name, &from, &to),
                        _ => json!({"name":name,"error":true}),
                    };
                    result["id"] = json!(id);
                    result
                }
            });
        return Ok(json!({"components":futures_util::future::join_all(checks).await}));
    }
    let path = Path::new(row["path"].as_str().context("Executable missing")?);
    let current = if kind == AgentKind::Agy {
        let output = tokio::time::timeout(
            Duration::from_secs(3),
            tokio::process::Command::new(path)
                .arg("--version")
                .kill_on_drop(true)
                .output(),
        )
        .await??;
        anyhow::ensure!(output.status.success(), "Version check failed");
        version(&String::from_utf8_lossy(&output.stdout))?
    } else {
        version(
            row["version"]
                .as_str()
                .context("Installed version unavailable")?,
        )?
    };
    let latest = if let Some(cask) = row["update_command"]
        .as_str()
        .and_then(|c| c.strip_prefix("brew upgrade --cask "))
    {
        let data = metadata(
            &client,
            &format!("https://formulae.brew.sh/api/cask/{cask}.json"),
        )
        .await?;
        version(data["version"].as_str().context("Missing cask version")?)?
    } else {
        match kind {
            AgentKind::Codex => npm(&client, "@openai/codex").await?,
            AgentKind::Dsh => npm(&client, "@deepseek-ai/dsh").await?,
            AgentKind::OpenCode => {
                npm(
                    &client,
                    if current.major == 1 {
                        "opencode-ai"
                    } else {
                        "@opencode/cli"
                    },
                )
                .await?
            }
            AgentKind::Claude => {
                let dir = std::env::var_os("CLAUDE_CONFIG_DIR")
                    .map(std::path::PathBuf::from)
                    .or_else(|| std::env::var_os("HOME").map(|p| Path::new(&p).join(".claude")));
                let settings = dir
                    .and_then(|p| std::fs::read(p.join("settings.json")).ok())
                    .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
                let channel = if settings
                    .as_ref()
                    .is_some_and(|s| s["autoUpdatesChannel"] == "stable")
                {
                    "stable"
                } else {
                    "latest"
                };
                let url = format!("https://downloads.claude.ai/claude-code-releases/{channel}");
                version(
                    &client
                        .get(url)
                        .send()
                        .await?
                        .error_for_status()?
                        .text()
                        .await?,
                )?
            }
            AgentKind::Agy => {
                let os = if cfg!(target_os = "macos") {
                    "darwin"
                } else {
                    std::env::consts::OS
                };
                let arch = match std::env::consts::ARCH {
                    "aarch64" => "arm64",
                    "x86_64" => "amd64",
                    _ => anyhow::bail!("Unsupported architecture"),
                };
                let libc = if cfg!(target_env = "musl") {
                    "_musl"
                } else {
                    ""
                };
                let url=format!("https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/{os}_{arch}{libc}.json");
                let data = metadata(&client, &url).await?;
                version(data["version"].as_str().context("Missing agy version")?)?
            }
            AgentKind::Pi => unreachable!(),
        }
    };
    Ok(json!({"components":[comparison(kind.name(),&current,&latest)]}))
}
