//! Host-owned CLI installation and executable discovery.
use super::AgentKind;
use crate::App;
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub fn command(kind: AgentKind) -> &'static str {
    if kind == AgentKind::Pi {
        "openma-pi-acp"
    } else {
        kind.name()
    }
}
fn directory(kind: AgentKind) -> PathBuf {
    cala_core::data_dir()
        .expect("Host data directory")
        .join("agents")
        .join(kind.name())
}
pub fn binary(kind: AgentKind, fallback: &str) -> String {
    if let Ok(value) = std::env::var(format!("CALA_{}_BIN", kind.name().to_uppercase())) {
        return value;
    }
    let dir = directory(kind);
    if let Ok(value) = std::fs::read_to_string(dir.join("executable")) {
        if !value.trim().is_empty() {
            return value.trim().into();
        }
    }
    let managed = dir
        .join(if kind == AgentKind::Agy {
            "bin"
        } else {
            "node_modules/.bin"
        })
        .join(command(kind));
    if managed.is_file() {
        return managed.to_string_lossy().into();
    }
    fallback.into()
}
fn executable(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        return path
            .metadata()
            .is_ok_and(|m| m.permissions().mode() & 0o111 != 0);
    }
    #[cfg(not(unix))]
    {
        true
    }
}
pub fn locate(bin: &str) -> Option<PathBuf> {
    if Path::new(bin).components().count() > 1 {
        return executable(Path::new(bin)).then(|| PathBuf::from(bin));
    }
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .map(|p| p.join(bin))
        .find(|p| executable(p))
}
pub fn guide(kind: AgentKind) -> &'static str {
    match kind {
        AgentKind::Codex => "https://developers.openai.com/codex/cli/",
        AgentKind::Claude => "https://code.claude.com/docs/en/setup",
        AgentKind::OpenCode => "https://opencode.ai/docs/",
        AgentKind::Pi => "https://github.com/openma-ai/pi-acp",
        AgentKind::Dsh => "https://github.com/deepseek-ai/deepseek-harness",
        AgentKind::Agy => "https://antigravity.google/docs/cli-getting-started",
    }
}
fn packages(kind: AgentKind) -> &'static [&'static str] {
    match kind {
        AgentKind::Codex => &["@openai/codex"],
        AgentKind::Claude => &["@anthropic-ai/claude-code"],
        AgentKind::OpenCode => &["opencode-ai"],
        AgentKind::Pi => &["@openma/pi-acp", "@earendil-works/pi-coding-agent@^1"],
        AgentKind::Dsh => &["@deepseek-ai/dsh"],
        AgentKind::Agy => &[],
    }
}
pub async fn detect(app: &App, kind: AgentKind) -> Value {
    let operation = app.agent_installs.lock().unwrap().get(kind.name()).cloned();
    let bin = binary(
        kind,
        if kind == AgentKind::Codex {
            &app.codex
        } else {
            command(kind)
        },
    );
    let path = locate(&bin);
    let mut version = None;
    let mut error = None;
    // ACP shims may start a server for --version; probe Pi's SDK instead.
    let probe = if kind == AgentKind::Pi {
        let sibling = path.as_ref().and_then(|p| p.parent()).map(|p| p.join("pi"));
        sibling
            .filter(|p| executable(p))
            .map(|p| p.to_string_lossy().into_owned())
            .or_else(|| locate("pi").map(|p| p.to_string_lossy().into_owned()))
    } else {
        path.as_ref().map(|p| p.to_string_lossy().into_owned())
    };
    if kind == AgentKind::Agy {
        return json!({"id":kind.name(),"installed":path.is_some(),"path":path,"installable":cfg!(unix),"guide_url":guide(kind),"operation":operation});
    }
    if let Some(probe) = probe {
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            tokio::process::Command::new(probe)
                .arg("--version")
                .kill_on_drop(true)
                .output(),
        )
        .await;
        match result {
            Ok(Ok(out)) if out.status.success() => {
                version = Some(
                    String::from_utf8_lossy(&out.stdout)
                        .trim()
                        .chars()
                        .take(120)
                        .collect::<String>(),
                )
            }
            Ok(Ok(out)) => {
                error = Some(
                    String::from_utf8_lossy(&out.stderr)
                        .chars()
                        .take(300)
                        .collect::<String>(),
                )
            }
            Ok(Err(e)) => error = Some(e.to_string()),
            Err(_) => error = Some("Version check timed out".into()),
        }
    } else if path.is_some() {
        error = Some("Pi SDK executable missing".into());
    }

    json!({"id":kind.name(),"installed":path.is_some() && error.is_none(),"path":path,"version":version,"error":error,"installable":cfg!(unix),"guide_url":guide(kind),"operation":operation})
}
pub async fn install(app: std::sync::Arc<App>, kind: AgentKind) -> Result<Value> {
    anyhow::ensure!(
        cfg!(unix),
        "Use the official installation guide on this platform"
    );
    anyhow::ensure!(
        kind == AgentKind::Agy || locate("npm").is_some(),
        "Install Node.js (including npm) on this device first"
    );
    {
        let mut jobs = app.agent_installs.lock().unwrap();
        if let Some(job) = jobs.get(kind.name()).filter(|j| j["status"] == "running") {
            return Ok(job.clone());
        }
        jobs.insert(
            kind.name().into(),
            json!({"status":"running","stage":"installing"}),
        );
    }
    let host = app.clone();
    tokio::spawn(async move {
        let result = run(&host, kind).await;
        let status = match result {
            Ok(()) => json!({"status":"complete"}),
            Err(e) => json!({"status":"failed","error":e.to_string()}),
        };
        host.agent_installs
            .lock()
            .unwrap()
            .insert(kind.name().into(), status);
    });
    Ok(json!({"status":"running","stage":"installing"}))
}
async fn run(app: &App, kind: AgentKind) -> Result<()> {
    let dir = directory(kind);
    tokio::fs::create_dir_all(&dir).await?;
    let log = std::fs::File::create(dir.join("install.log"))?;
    let mut installer = if kind == AgentKind::Agy {
        // Use Google's bootstrapper and its supported custom destination.
        let script = reqwest::get("https://antigravity.google/cli/install.sh")
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        let path = dir.join("install.sh");
        tokio::fs::write(&path, script).await?;
        let mut cmd = tokio::process::Command::new("bash");
        cmd.arg(path).arg("--dir").arg(dir.join("bin"));
        cmd
    } else {
        let mut cmd = tokio::process::Command::new("npm");
        cmd.args(["install", "--no-audit", "--no-fund", "--prefix"])
            .arg(&dir)
            .args(packages(kind));
        cmd
    };
    let status = installer
        .stdin(std::process::Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .kill_on_drop(true)
        .status()
        .await?;
    anyhow::ensure!(
        status.success(),
        "Installation failed ({status}); open the installation log"
    );
    app.agent_installs.lock().unwrap().insert(
        kind.name().into(),
        json!({"status":"running","stage":"checking"}),
    );
    let detected = detect(app, kind).await;
    anyhow::ensure!(
        detected["installed"] == true,
        "Executable verification failed: {}",
        detected["error"]
    );
    Ok(())
}
pub async fn log(kind: AgentKind) -> Result<String> {
    Ok(
        tokio::fs::read_to_string(directory(kind).join("install.log"))
            .await
            .context("No installation log on this device")?,
    )
}
pub async fn set_path(kind: AgentKind, path: &str) -> Result<()> {
    let dir = directory(kind);
    tokio::fs::create_dir_all(&dir).await?;
    if !path.trim().is_empty() {
        anyhow::ensure!(
            Path::new(path).is_absolute() && executable(Path::new(path)),
            "Enter an executable's absolute path on this device"
        );
    }
    tokio::fs::write(dir.join("executable"), path.trim()).await?;
    Ok(())
}
