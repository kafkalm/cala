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
    if let Some(path) = locate(fallback) {
        return path.to_string_lossy().into_owned();
    }
    // Older Cala versions installed here. Keep those devices usable.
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
        path.metadata()
            .is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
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
        .chain(std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/bin")))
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
const PI_INSTALL: &str = "npm install -g @earendil-works/pi-coding-agent@^1";
const ADAPTER_INSTALL: &str = "npm install -g @openma/pi-acp";
const PI_BOTH: &str = "npm install -g @earendil-works/pi-coding-agent@^1 @openma/pi-acp";

fn pi_executable(adapter: Option<&Path>) -> Option<PathBuf> {
    if let Some(explicit) = std::env::var_os("PI_ACP_PI_PACKAGE_DIR") {
        let path = PathBuf::from(explicit);
        if executable(&path) {
            return Some(path);
        }
        // The adapter accepts a package directory, node_modules, or a project.
        return [
            "",
            "@earendil-works/pi-coding-agent",
            "node_modules/@earendil-works/pi-coding-agent",
        ]
        .into_iter()
        .find_map(|suffix| {
            let dir = path.join(suffix);
            let manifest: Value =
                serde_json::from_slice(&std::fs::read(dir.join("package.json")).ok()?).ok()?;
            if manifest["name"] != "@earendil-works/pi-coding-agent" {
                return None;
            }
            let bin = dir.join(manifest["bin"]["pi"].as_str()?);
            executable(&bin).then_some(bin)
        });
    }
    locate("pi").or_else(|| {
        let sibling = adapter?.parent()?.join("pi");
        executable(&sibling).then_some(sibling)
    })
}

fn install_command(kind: AgentKind, has_pi: bool, has_adapter: bool) -> Option<&'static str> {
    Some(match kind {
        AgentKind::Codex => "npm install -g @openai/codex",
        AgentKind::Claude => "curl -fsSL https://claude.ai/install.sh | bash",
        AgentKind::OpenCode => "npm install -g @opencode/cli",
        AgentKind::Pi if has_pi && has_adapter => return None,
        AgentKind::Pi if has_pi => ADAPTER_INSTALL,
        AgentKind::Pi if has_adapter => PI_INSTALL,
        AgentKind::Pi => PI_BOTH,
        AgentKind::Agy => "curl -fsSL https://antigravity.google/cli/install.sh | bash",
        AgentKind::Dsh => return None,
    })
}
async fn npm_root() -> Option<PathBuf> {
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        tokio::process::Command::new("npm")
            .args(["root", "-g"])
            .kill_on_drop(true)
            .output(),
    )
    .await
    .ok()?
    .ok()?;
    if !output.status.success() {
        return None;
    }
    let root = PathBuf::from(std::str::from_utf8(&output.stdout).ok()?.trim())
        .canonicalize()
        .ok()?;
    Some(root)
}

async fn pi_components(pi: Option<&str>, adapter: Option<&Path>, version: Option<&str>) -> Value {
    let root = if cfg!(unix) && (pi.is_some() || adapter.is_some()) {
        npm_root().await
    } else {
        None
    };
    let component = |path: Option<&Path>, package: &str, command: &str, current: Option<&str>| {
        let owned = path
            .and_then(|p| p.canonicalize().ok())
            .zip(root.as_ref())
            .is_some_and(|(file, root)| file.starts_with(root.join(package)));
        json!({"installed":path.is_some(),"version":current,
            "install_command": (cfg!(unix) && path.is_none()).then_some(command),
            "update_command":owned.then_some(command)})
    };
    let adapter_version = adapter
        .and_then(|p| super::versions::adapter_version(p).ok())
        .map(|v| v.to_string());
    json!({
        "pi":component(pi.map(Path::new),"@earendil-works/pi-coding-agent",PI_INSTALL,version),
        "openma-pi-acp":component(adapter,"@openma/pi-acp",ADAPTER_INSTALL,adapter_version.as_deref())
    })
}

// A CLI can be supplied by a package manager, an explicit path, or a legacy
// private installation. Only update a package that owns the detected tool.
async fn update_command(kind: AgentKind, path: &Path) -> Option<&'static str> {
    if !cfg!(unix) || path.starts_with(directory(kind)) {
        return None;
    }
    let real = path.canonicalize().ok()?;
    if real.components().any(|c| c.as_os_str() == "Caskroom") {
        return match kind {
            AgentKind::Codex => Some("brew upgrade --cask codex"),
            AgentKind::Claude
                if real
                    .components()
                    .any(|c| c.as_os_str() == "claude-code@latest") =>
            {
                Some("brew upgrade --cask claude-code@latest")
            }
            AgentKind::Claude => Some("brew upgrade --cask claude-code"),
            _ => None,
        };
    }
    match kind {
        AgentKind::Pi => None,
        AgentKind::Dsh => real
            .starts_with(npm_root().await?.join("@deepseek-ai/dsh"))
            .then_some("npm install -g @deepseek-ai/dsh@latest"),
        AgentKind::Codex => Some("codex update"),
        AgentKind::Claude => Some("claude update"),
        AgentKind::OpenCode => Some("opencode upgrade"),
        AgentKind::Agy => Some("agy update"),
    }
}

pub async fn detect(app: &App, kind: AgentKind) -> Value {
    let operation = || app.agent_installs.lock().unwrap().get(kind.name()).cloned();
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
        pi_executable(path.as_deref()).map(|p| p.to_string_lossy().into_owned())
    } else {
        path.as_ref().map(|p| p.to_string_lossy().into_owned())
    };
    let mut command = install_command(kind, probe.is_some(), path.is_some()).filter(|_| cfg!(unix));
    let update = match &path {
        Some(p) => update_command(kind, p).await,
        None => None,
    };
    if kind == AgentKind::Agy {
        return json!({"id":kind.name(),"installed":path.is_some(),"path":path,"installable":command.is_some(),"install_command":command,"update_command":update,"guide_url":guide(kind),"operation":operation()});
    }
    if let Some(probe) = &probe {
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
    }

    let components = if kind == AgentKind::Pi {
        let mut parts = pi_components(probe.as_deref(), path.as_deref(), version.as_deref()).await;
        let incompatible = version
            .as_deref()
            .and_then(|v| super::versions::version(v).ok())
            .is_some_and(|v| v.major != 1 || v.minor < 3 || !v.pre.is_empty());
        let invalid_override =
            probe.is_none() && std::env::var_os("PI_ACP_PI_PACKAGE_DIR").is_some();
        if incompatible || invalid_override || error.is_some() {
            let reason = if incompatible { "Pi >=1.3.0 <2" } else { "Pi" };
            parts["pi"]["requirement"] = json!(reason);
            if invalid_override {
                parts["pi"]["install_command"] = Value::Null;
            }
            parts["openma-pi-acp"]["install_command"] = Value::Null;
            command = None;
            error.get_or_insert_with(|| format!("openma-pi-acp requires {reason}"));
        } else if probe.is_none() && path.is_some() {
            error = Some("Pi SDK executable missing".into());
        }
        Some(parts)
    } else {
        None
    };
    let update = match &components {
        Some(parts)
            if error.is_none()
                && parts["pi"]["update_command"].is_string()
                && parts["openma-pi-acp"]["update_command"].is_string() =>
        {
            Some(PI_BOTH)
        }
        _ => update,
    };
    json!({"components":components,"id":kind.name(),"installed":path.is_some() && error.is_none(),"path":path,"version":version,"error":error,"installable":command.is_some(),"install_command":command,"update_command":update,"guide_url":guide(kind),"operation":operation()})
}
pub async fn install(
    app: std::sync::Arc<App>,
    kind: AgentKind,
    update: bool,
    component: Option<String>,
) -> Result<Value> {
    anyhow::ensure!(
        cfg!(unix),
        "Use the official installation guide on this platform"
    );
    let detection = detect(&app, kind).await;
    let target = match component.as_deref() {
        Some(id) => detection["components"]
            .get(id)
            .context("Unknown agent component")?,
        None => &detection,
    };
    if update {
        anyhow::ensure!(
            target["installed"] == true,
            "Agent must be installed before updating"
        );
    } else if target["installed"] == true {
        return Ok(json!({"status":"complete"}));
    }
    let stage = if update { "updating" } else { "installing" };
    let command = target[if update {
        "update_command"
    } else {
        "install_command"
    }]
    .as_str()
    .context("See the official guide for this installation")?
    .to_owned();
    let operation = json!({"status":"running","stage":stage,"component":component});
    {
        let mut jobs = app.agent_installs.lock().unwrap();
        if let Some(job) = jobs.get(kind.name()).filter(|j| j["status"] == "running") {
            anyhow::ensure!(
                job["component"] == operation["component"],
                "Another component is already being installed or updated"
            );
            return Ok(job.clone());
        }
        jobs.insert(kind.name().into(), operation.clone());
    }
    let host = app.clone();
    tokio::spawn(async move {
        let result = run(
            &host,
            kind,
            &command,
            detection["path"].as_str(),
            update,
            component.as_deref(),
        )
        .await;
        let status = match result {
            Ok(()) => json!({"status":"complete","stage":stage}),
            Err(e) => {
                json!({"status":"failed","stage":stage,"component":component,"error":e.to_string()})
            }
        };
        host.agent_installs
            .lock()
            .unwrap()
            .insert(kind.name().into(), status);
    });
    Ok(operation)
}
async fn run(
    app: &App,
    kind: AgentKind,
    command: &str,
    path: Option<&str>,
    update: bool,
    component: Option<&str>,
) -> Result<()> {
    let dir = directory(kind);
    tokio::fs::create_dir_all(&dir).await?;
    let log = std::fs::File::create(dir.join("install.log"))?;
    let mut process = if update {
        let mut words = command.split_ascii_whitespace();
        let name = words.next().context("Missing update command")?;
        let exe = if name == kind.name() {
            path.context("Missing executable")?
        } else {
            name
        };
        let mut process = tokio::process::Command::new(exe);
        process.args(words);
        process
    } else {
        let mut process = tokio::process::Command::new("bash");
        process.args(["-o", "pipefail", "-c", command]);
        process
    };
    let status = process
        .stdin(std::process::Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .kill_on_drop(true)
        .status()
        .await?;
    anyhow::ensure!(
        status.success(),
        "{command} failed ({status}); see the operation log"
    );
    app.agent_installs.lock().unwrap().insert(
        kind.name().into(),
        json!({"status":"running","stage":"checking","component":component}),
    );
    let detected = detect(app, kind).await;
    let verified = match component {
        None => detected["installed"] == true,
        Some(id) => {
            let part = &detected["components"][id];
            part["installed"] == true
                && part["version"].is_string()
                && part["requirement"].is_null()
        }
    };
    anyhow::ensure!(
        verified,
        "Executable verification failed: {}",
        detected["error"]
    );
    Ok(())
}
pub async fn log(kind: AgentKind) -> Result<String> {
    tokio::fs::read_to_string(directory(kind).join("install.log"))
        .await
        .context("No installation log on this device")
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
