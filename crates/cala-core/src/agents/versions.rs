use super::adapters::Distribution;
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

pub(super) async fn metadata(client: &Client, url: &str) -> Result<Value> {
    Ok(client
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?)
}

pub(super) async fn npm(client: &Client, package: &str) -> Result<Version> {
    let data = metadata(
        client,
        &format!("https://registry.npmjs.org/{package}/latest"),
    )
    .await?;
    version(data["version"].as_str().context("Missing npm version")?)
}

pub(super) fn comparison(name: &str, current: &Version, latest: &Version) -> Value {
    json!({"name":name,"current":current.to_string(),"latest":latest.to_string(),
           "available":latest.cmp_precedence(current).is_gt()})
}

pub async fn check(app: &App, kind: AgentKind) -> Result<Value> {
    let row = install::detect(app, kind).await;
    let client = Client::builder().timeout(Duration::from_secs(5)).build()?;
    let (latest, deferred) = match kind.adapter().distribution {
        Distribution::Cli(latest) => (latest, false),
        Distribution::Deferred(latest) => (latest, true),
        Distribution::Components { check, .. } => return check(&client, &row).await,
    };
    let path = Path::new(row["path"].as_str().context("Executable missing")?);
    let current = if deferred {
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
        latest(&client, &current).await?
    };
    Ok(json!({"components":[comparison(kind.name(),&current,&latest)]}))
}
