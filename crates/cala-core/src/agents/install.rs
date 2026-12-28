//! Host-owned CLI installation and executable discovery.
use super::{adapters::Distribution, AgentKind};
use crate::App;
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub(crate) fn directory(kind: AgentKind) -> PathBuf {
    cala_core::data_dir()
        .expect("Host data directory")
        .join("agents")
        .join(kind.name())
}
pub(super) fn binary(kind: AgentKind) -> String {
    if let AgentKind::Custom(id) = kind {
        return super::registry::command(id).unwrap_or_default();
    }
    let fallback = kind.adapter().command;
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
    if kind == AgentKind::Mimo {
        if let Some(home) = std::env::var_os("HOME") {
            let mimo = PathBuf::from(home).join(".mimocode/bin/mimo");
            if executable(&mimo) {
                return mimo.to_string_lossy().into_owned();
            }
        }
    }
    // Older Cala versions installed here. Keep those devices usable.
    let managed = dir
        .join(
            if matches!(
                kind.adapter().distribution,
                Distribution::Deferred(_) | Distribution::External
            ) {
                "bin"
            } else {
                "node_modules/.bin"
            },
        )
        .join(fallback);
    if managed.is_file() {
        return managed.to_string_lossy().into();
    }
    if kind == AgentKind::Pi {
        if let Some(path) = nvm_executable(fallback) {
            return path.to_string_lossy().into_owned();
        }
    }
    fallback.into()
}

// GUI launches often skip nvm's shell initialization. Never source user shell
// scripts or change the PATH of Core and unrelated processes.
pub(crate) fn nvm_executable(name: &str) -> Option<PathBuf> {
    let root = std::env::var_os("NVM_DIR")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".nvm")))?;
    find_nvm(&root, name)
}

fn find_nvm(root: &Path, name: &str) -> Option<PathBuf> {
    let dirs = std::fs::read_dir(root.join("versions/node")).ok()?;
    // NVM also writes aliases such as default -> lts/* -> lts/krypton -> v24.x.
    let mut alias = String::from("default");
    let mut seen = std::collections::HashSet::new();
    while (alias == "default" || alias.starts_with("lts/")) && seen.insert(alias.clone()) {
        let Ok(next) = std::fs::read_to_string(root.join("alias").join(&alias)) else {
            break;
        };
        alias = next.trim().to_owned();
    }
    let preferred = alias.trim().trim_start_matches('v');
    dirs.flatten()
        .filter_map(|dir| {
            let version =
                semver::Version::parse(dir.file_name().to_str()?.strip_prefix('v')?).ok()?;
            let bin = dir.path().join("bin").join(name);
            if !executable(&bin) {
                return None;
            }
            let default = version
                .to_string()
                .strip_prefix(preferred)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
            Some(((default, version), bin))
        })
        .max_by_key(|(key, _)| key.clone())
        .map(|(_, path)| path)
}

// npm launchers use /usr/bin/env node, even when called by absolute path.
pub(super) fn node_path(command: &mut tokio::process::Command, bin: &Path) {
    let Some(dir) = bin.parent().filter(|dir| executable(&dir.join("node"))) else {
        return;
    };
    prepend_path(command, dir);
}

pub(super) fn prepend_path(command: &mut tokio::process::Command, dir: &Path) {
    let current = command
        .as_std()
        .get_envs()
        .find(|(k, _)| *k == "PATH")
        .and_then(|(_, v)| v.map(ToOwned::to_owned))
        .or_else(|| std::env::var_os("PATH"))
        .unwrap_or_default();
    let dirs =
        std::iter::once(dir.to_owned()).chain(std::env::split_paths(&current).filter(|p| p != dir));
    if let Ok(path) = std::env::join_paths(dirs) {
        command.env("PATH", path);
    }
}
pub(super) fn executable(path: &Path) -> bool {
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
// Resolve the package that owns this executable, even when the host's active
// Node version uses a different global prefix.
pub(super) fn npm_prefix(path: &Path, package: &str) -> Option<PathBuf> {
    let real = path.canonicalize().ok()?;
    let suffix = Path::new("lib/node_modules").join(package);
    let dir = real.ancestors().find(|dir| dir.ends_with(&suffix))?;
    dir.ancestors()
        .nth(suffix.components().count())
        .map(Path::to_path_buf)
}

// A CLI can be supplied by a package manager, an explicit path, or a legacy
// private installation. Only update a package that owns the detected tool.
fn update_command(kind: AgentKind, path: &Path) -> Option<&'static str> {
    if !cfg!(unix) || path.starts_with(directory(kind)) {
        return None;
    }
    let real = path.canonicalize().ok()?;
    if real.components().any(|c| c.as_os_str() == "Caskroom") {
        return (kind.adapter().cask)(&real);
    }
    (kind.adapter().update)(path)
}

pub(super) fn zcode_engine() -> bool {
    std::env::var_os("ZCODE_CJS")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from("/Applications/ZCode.app/Contents/Resources/glm/zcode.cjs")
        })
        .is_file()
}

pub async fn detect(app: &App, kind: AgentKind) -> Value {
    if let AgentKind::Custom(id) = kind {
        return super::registry::installation(id);
    }
    let mut row = probe_installation(app, kind).await;
    if kind == AgentKind::ZCode && !zcode_engine() {
        row["installed"] = json!(false);
        row["path"] = Value::Null;
        row["installable"] = json!(false);
        row["install_command"] = Value::Null;
        row["guide_url"] = json!("https://zcode.z.ai/");
        row["requirement"] = json!("ZCode Desktop");
    }
    if kind == AgentKind::ZCode && row["installable"] == true && locate("pipx").is_none() {
        if locate("uv").is_some() {
            row["install_command"] = json!("uv tool install zcode-acp");
        } else {
            row["installable"] = json!(false);
            row["install_command"] = Value::Null;
        }
    }
    row["api_sources"] = json!(kind.adapter().api_sources);
    row["native_quota"] = json!(kind.adapter().native_quota.is_some());
    // The installer exited successfully, but its first version probe failed.
    // Use the next live probe to verify it without re-running the installer.
    if row["operation"]["status"] == "unverified" {
        let pending = &row["operation"];
        if verified(&row, pending["component"].as_str()) {
            let mut jobs = app.agent_installs.lock().unwrap();
            if let Some(job) = jobs.get_mut(kind.name()).filter(|job| *job == pending) {
                job["status"] = json!("complete");
            }
            row["operation"]["status"] = json!("complete");
        } else {
            row["operation"]["status"] = json!("failed");
            row["operation"]["error"] = json!(row["error"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("Could not verify the installed executable"));
        }
    }
    row
}
async fn probe_installation(app: &App, kind: AgentKind) -> Value {
    // Keep a running snapshot until a probe starts after the installer exits.
    let operation = app.agent_installs.lock().unwrap().get(kind.name()).cloned();
    let bin = kind.binary();
    let path = locate(&bin);
    let mut row = if let Distribution::Components { detect, .. } = kind.adapter().distribution {
        detect(path.as_deref()).await
    } else {
        let command = (path.is_none() && cfg!(unix)).then_some(kind.adapter().install);
        let update = path.as_deref().and_then(|p| update_command(kind, p));
        let (version, error) = if matches!(
            kind.adapter().distribution,
            Distribution::Deferred(_) | Distribution::External
        ) {
            (None, None)
        } else {
            probe_version(path.as_deref()).await
        };
        json!({"installed":path.is_some()&&error.is_none(),"version":version,"error":error,"installable":command.is_some(),"install_command":command,"update_command":update})
    };
    row["id"] = json!(kind.name());
    row["path"] = json!(path);
    row["guide_url"] = json!(kind.adapter().guide);
    row["operation"] = json!(operation);
    row
}
pub(super) async fn version_output(path: &Path, timeout: Duration) -> Result<std::process::Output> {
    let mut command = tokio::process::Command::new(path);
    node_path(&mut command, path);
    command.arg("--version").kill_on_drop(true);
    // A cold start can time out just after an upgrade. Retry only the read.
    match tokio::time::timeout(timeout, command.output()).await {
        Ok(output) => Ok(output?),
        Err(_) => Ok(tokio::time::timeout(timeout, command.output())
            .await
            .context("Version check timed out")??),
    }
}

pub(super) async fn probe_version(path: Option<&Path>) -> (Option<String>, Option<String>) {
    let Some(path) = path else {
        return (None, None);
    };
    match version_output(path, Duration::from_secs(5)).await {
        Ok(out) if out.status.success() => {
            let version = String::from_utf8_lossy(&out.stdout)
                .trim()
                .chars()
                .take(120)
                .collect();
            (Some(version), None)
        }
        Ok(out) => {
            let error = String::from_utf8_lossy(&out.stderr)
                .chars()
                .take(300)
                .collect();
            (None, Some(error))
        }
        Err(e) => (None, Some(e.to_string())),
    }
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
    app.agent_probes.invalidate(kind);
    let host = app.clone();
    tokio::spawn(async move {
        let result = run(kind, &command, &detection, update).await;
        let status = match result {
            Ok(()) => {
                let detected = detect(&host, kind).await;
                let status = if verified(&detected, component.as_deref()) {
                    "complete"
                } else {
                    "unverified"
                };
                host.model_catalogs.invalidate_agent(kind);
                json!({"status":status,"stage":stage,"component":component})
            }
            Err(e) => {
                json!({"status":"failed","stage":stage,"component":component,"error":e.to_string()})
            }
        };
        host.agent_installs
            .lock()
            .unwrap()
            .insert(kind.name().into(), status);
        host.agent_probes.invalidate(kind);
    });
    Ok(operation)
}
async fn run(kind: AgentKind, command: &str, detection: &Value, update: bool) -> Result<()> {
    let dir = directory(kind);
    tokio::fs::create_dir_all(&dir).await?;
    let log = std::fs::File::create(dir.join("install.log"))?;
    for command in command.split(" && ") {
        let mut process = if update {
            let mut words = command.split_ascii_whitespace();
            let name = words.next().context("Missing update command")?;
            let path = detection["components"]
                .as_object()
                .and_then(|parts| parts.values().find(|p| p["update_command"] == command))
                .and_then(|part| part["path"].as_str())
                .or_else(|| detection["path"].as_str());
            let exe = if name == kind.name() {
                path.context("Missing executable")?
            } else {
                name
            };
            let mut process = tokio::process::Command::new(exe);
            process.args(words);
            if name == "npm" {
                let package = command
                    .split_ascii_whitespace()
                    .next_back()
                    .context("Missing npm package")?;
                let package = package
                    .rsplit_once('@')
                    .filter(|(name, _)| !name.is_empty())
                    .map_or(package, |(name, _)| name);
                let prefix = path
                    .and_then(|p| npm_prefix(Path::new(p), package))
                    .context("Global npm package not found")?;
                node_path(&mut process, &prefix.join("bin/npm"));
                process.env("npm_config_prefix", prefix);
            }
            process
        } else {
            let mut process = tokio::process::Command::new("bash");
            process.args(["-o", "pipefail", "-c", command]);
            process
        };
        let status = process
            .stdin(std::process::Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log.try_clone()?)
            .kill_on_drop(true)
            .status()
            .await?;
        anyhow::ensure!(
            status.success(),
            "{command} failed ({status}); see the operation log"
        );
    }
    Ok(())
}
fn verified(detected: &Value, component: Option<&str>) -> bool {
    match component {
        None => detected["installed"] == true,
        Some(id) => {
            let part = &detected["components"][id];
            part["installed"] == true
                && part["version"].is_string()
                && part["requirement"].is_null()
        }
    }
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

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn nvm_prefers_default_then_newest_version_containing_the_tool() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        for version in ["v20.9.0", "v20.10.0", "v22.1.0", "v24.0.0"] {
            let bin = root.join("versions/node").join(version).join("bin");
            std::fs::create_dir_all(&bin)?;
            if version != "v24.0.0" {
                std::os::unix::fs::symlink("/bin/sh", bin.join("pi"))?;
            }
        }
        assert_eq!(
            find_nvm(root, "pi"),
            Some(root.join("versions/node/v22.1.0/bin/pi"))
        );
        std::fs::create_dir(root.join("alias"))?;
        std::fs::write(root.join("alias/default"), "v20\n")?;
        assert_eq!(
            find_nvm(root, "pi"),
            Some(root.join("versions/node/v20.10.0/bin/pi"))
        );
        std::fs::create_dir(root.join("alias/lts"))?;
        std::fs::write(root.join("alias/default"), "lts/*\n")?;
        std::fs::write(root.join("alias/lts/*"), "lts/iron\n")?;
        std::fs::write(root.join("alias/lts/iron"), "v20.9.0\n")?;
        assert_eq!(
            find_nvm(root, "pi"),
            Some(root.join("versions/node/v20.9.0/bin/pi"))
        );
        assert!(find_nvm(root, "openma-pi-acp").is_none());
        Ok(())
    }

    #[test]
    fn deepseek_installs_and_updates_the_same_package() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let package = dir.path().join("lib/node_modules/@deepseek-ai/dsh");
        std::fs::create_dir_all(&package)?;
        let cli = package.join("bin.js");
        std::fs::write(&cli, "")?;
        let install = AgentKind::Dsh.adapter().install;
        assert_eq!(install, "npm install -g @deepseek-ai/dsh@latest");
        assert_eq!(update_command(AgentKind::Dsh, &cli), Some(install));
        Ok(())
    }
}
