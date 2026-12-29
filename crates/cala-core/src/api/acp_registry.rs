//! Resolve distributions on the selected executor.
//! Clients select an ID and optional version, never a download URL or install script.
use super::*;
use crate::agents::{
    install,
    launch::Settings,
    registry::{self, Entry},
    AgentKind,
};
use anyhow::{ensure, Context};
use sha2::{Digest, Sha256};
use std::{fs, path::Path as FsPath, time::Duration};
use tokio::process::Command;

const URL: &str = "https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json";

fn platform() -> String {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        os => os,
    };
    format!("{os}-{}", std::env::consts::ARCH)
}
fn builtin(id: &str) -> bool {
    let alias = match id {
        "antigravity-acp" => "agy",
        "github-copilot-cli" => "copilot",
        "grok-build" => "grok",
        "codebuddy-code" => "codebuddy",
        "kimi-code" => "kimi",
        "qwen-code" => "qwen",
        "pi-acp" => "pi",
        "opencode-v2" => "opencode",
        "muse-code" => "muse",
        "minimax-code" => "minimax",
        "claude-acp" => "claude",
        "codex-acp" => "codex",
        _ => id,
    };
    AgentKind::ALL.iter().any(|k| k.name() == alias)
}
fn distribution<'a>(row: &'a Value, platform: &str) -> Option<(&'static str, &'a Value)> {
    let dist = &row["distribution"];
    [
        ("binary", &dist["binary"][platform]),
        ("npx", &dist["npx"]),
        ("uvx", &dist["uvx"]),
    ]
    .into_iter()
    .find(|(_, d)| d.is_object())
}
async fn fetch() -> Result<Vec<Value>> {
    let data: Value = reqwest::Client::new()
        .get(URL)
        .timeout(Duration::from_secs(20))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let mut rows: Vec<Value> = serde_json::from_value(data["agents"].clone())?;
    rows.retain(|r| r["id"].as_str().is_some_and(|id| !builtin(id)));
    Ok(rows)
}
pub(super) async fn catalog() -> ApiResult {
    let platform = platform();
    let agents: Vec<_> = fetch()
        .await?
        .into_iter()
        .filter_map(|row| {
            let (kind, dist) = distribution(&row, &platform)?;
            let id = row["id"].as_str()?;
            Some(json!({
                "id":id, "name":row["name"], "version":row["version"],
                "description":row["description"], "repository":row["repository"],
                "authors":row["authors"], "distribution":kind, "package":dist["package"],
                "registered":registry::lookup(&format!("acp-{id}")).is_some()
            }))
        })
        .collect();
    Ok(Json(json!({"agents":agents,"platform":platform})))
}
#[derive(Deserialize)]
#[serde(tag = "source", rename_all = "lowercase", deny_unknown_fields)]
pub(super) enum Registration {
    Local {
        name: String,
        command: String,
        #[serde(default)]
        arguments: String,
        #[serde(default)]
        environment: std::collections::BTreeMap<String, String>,
    },
    Registry {
        id: String,
        version: Option<String>,
    },
}
// The latest registry publishes the current release for each ID.
fn package(rows: Vec<Value>, id: &str, version: Option<&str>) -> Result<Value> {
    rows.into_iter()
        .find(|row| row["id"] == id && version.is_none_or(|v| row["version"] == v))
        .context("Package or version unavailable. Check cala agent registry")
}

fn local_id(name: &str) -> String {
    let slug = name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase();
    if slug.is_empty() {
        format!("acp-local-{:x}", Sha256::digest(name.as_bytes()))
    } else {
        format!("acp-local-{slug}")
    }
}
pub(super) async fn register(
    State(app): State<Arc<App>>,
    Json(input): Json<Registration>,
) -> ApiResult {
    let id = register_on_host(&app, input).await?;
    Ok(Json(json!({"id":id,"installed":true})))
}
async fn register_on_host(app: &App, input: Registration) -> Result<String> {
    let (id, entry, staging, launch) = match input {
        Registration::Local {
            name,
            command,
            arguments,
            environment,
        } => {
            let name = name.trim().to_owned();
            ensure!(!name.is_empty() && name.len() <= 96, "Enter an agent name");
            let id = local_id(&name);
            ensure!(registry::lookup(&id).is_none(), "Agent already registered");
            let path =
                install::locate(command.trim()).context("Executable not found on this host")?;
            let command = std::path::absolute(path)
                .context("Invalid command path")?
                .to_string_lossy()
                .into_owned();
            let launch = Settings::local(arguments, environment);
            launch.validate_environment()?;
            (
                id,
                Entry {
                    name,
                    command,
                    args: vec![],
                    env: Default::default(),
                    version: None,
                },
                None,
                Some(launch),
            )
        }
        Registration::Registry { id, version } => {
            let key = format!("acp-{id}");
            ensure!(registry::lookup(&key).is_none(), "Agent already registered");
            let row = package(fetch().await?, &id, version.as_deref())?;
            let version = row["version"]
                .as_str()
                .context("Registry entry has no version")?
                .to_owned();
            let (kind, dist) =
                distribution(&row, &platform()).context("No compatible package for this host")?;
            let root = app.data.join("agents/acp-packages");
            fs::create_dir_all(&root)?;
            let dir = tempfile::tempdir_in(&root)?;
            let command = install_package(kind, dist, dir.path()).await?;
            let args = serde_json::from_value(dist.get("args").cloned().unwrap_or(json!([])))?;
            let env = serde_json::from_value(dist.get("env").cloned().unwrap_or(json!({})))?;
            let name = row["name"].as_str().unwrap_or(&id).to_owned();
            (
                key,
                Entry {
                    name,
                    command: command.to_string_lossy().into_owned(),
                    args,
                    env,
                    version: Some(version),
                },
                Some(dir),
                None,
            )
        }
    };
    entry.verify(launch.as_ref()).await?;
    entry.register(&app.db, id.clone(), launch.as_ref(), &app.data)?;
    if let Some(dir) = staging {
        let _ = dir.keep();
    }
    Ok(id)
}
async fn run(cmd: &mut Command, dir: &FsPath) -> Result<()> {
    for var in crate::agents::stdio::SESSION_ENV {
        cmd.env_remove(var);
    }
    let out = tokio::time::timeout(
        Duration::from_secs(180),
        cmd.current_dir(dir).kill_on_drop(true).output(),
    )
    .await??;
    ensure!(
        out.status.success(),
        "ACP installation failed: {}",
        String::from_utf8_lossy(&out.stderr)
            .chars()
            .take(350)
            .collect::<String>()
    );
    Ok(())
}
async fn install_package(kind: &str, d: &Value, dir: &FsPath) -> Result<PathBuf> {
    let exe = if kind == "binary" {
        let url = d["archive"].as_str().context("Missing download")?;
        let rel = FsPath::new(d["cmd"].as_str().context("Missing command")?);
        ensure!(
            rel.components().all(|c| matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )),
            "Invalid command path"
        );
        let path = dir.join(rel);
        let bytes = reqwest::Client::new()
            .get(url)
            .timeout(Duration::from_secs(180))
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        if let Some(hash) = d["sha256"].as_str() {
            ensure!(
                format!("{:x}", Sha256::digest(&bytes)).eq_ignore_ascii_case(hash),
                "ACP package checksum mismatch"
            );
        }
        if bytes.starts_with(b"PK\x03\x04") {
            zip::ZipArchive::new(std::io::Cursor::new(bytes))?.extract(dir)?;
        } else if bytes.starts_with(&[31, 139])
            || bytes.starts_with(b"BZh")
            || url.ends_with(".tar")
        {
            let archive = dir.join("package.tar");
            tokio::fs::write(&archive, bytes).await?;
            run(Command::new("tar").arg("-xf").arg(&archive), dir).await?;
            fs::remove_file(archive)?;
        } else {
            fs::create_dir_all(path.parent().unwrap())?;
            tokio::fs::write(&path, bytes).await?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            ensure!(
                path.canonicalize()?.starts_with(dir),
                "Executable outside package"
            );
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
        }
        path
    } else {
        let package = d["package"].as_str().context("Missing package")?;
        if kind == "uvx" {
            let uv = install::locate("uv").context("uv is required on the executor")?;
            let package = package.replace('@', "==");
            let name = package.split("==").next().unwrap();
            run(
                Command::new(uv)
                    .env("UV_TOOL_DIR", dir.join("tools"))
                    .env("UV_TOOL_BIN_DIR", dir.join("bin"))
                    .args(["tool", "install", &package]),
                dir,
            )
            .await?;
            dir.join("bin").join(name)
        } else {
            let npm = install::locate("npm").context("npm is required on the executor")?;
            run(
                Command::new(npm)
                    .args(["install", "--no-audit", "--no-fund", "--prefix"])
                    .arg(dir)
                    .arg(package),
                dir,
            )
            .await?;
            let name = package
                .rsplit_once('@')
                .filter(|(n, _)| !n.is_empty())
                .map_or(package, |(n, _)| n);
            let short = name.rsplit('/').next().unwrap();
            let manifest: Value = serde_json::from_slice(&fs::read(
                dir.join("node_modules").join(name).join("package.json"),
            )?)?;
            let bin = if let Some(bins) = manifest["bin"].as_object() {
                if bins.contains_key(short) {
                    short
                } else {
                    bins.keys().next().context("No executable in npm package")?
                }
            } else {
                short
            };
            dir.join("node_modules/.bin").join(bin)
        }
    };
    ensure!(exe.is_file(), "Package has no executable for this platform");
    Ok(exe)
}
pub(super) async fn remove(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    let kind = registry::lookup(&id).context("Unknown registration")?;
    let entry = registry::remove(&app.db, &id)?;
    app.agent_probes.invalidate(kind);
    app.model_catalogs.invalidate_agent(kind);
    let launch = install::directory(kind).join("launch.json");
    if launch.exists() {
        tokio::fs::remove_file(launch)
            .await
            .context("Removing launch settings")?;
    }
    // Only registry installs own a staging directory. Local commands are borrowed.
    if entry.version.is_some() {
        let root = app.data.join("agents/acp-packages");
        if let Some(dir) = FsPath::new(&entry.command)
            .ancestors()
            .find(|p| p.parent() == Some(&root))
        {
            if dir.exists() {
                tokio::fs::remove_dir_all(dir)
                    .await
                    .context("Removing ACP package")?;
            }
        }
    }
    Ok(Json(json!({"removed":true})))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latest_uses_the_registry_release_and_pins_never_fall_back() {
        let rows = vec![
            json!({"id":"other","version":"3"}),
            json!({"id":"demo","version":"2"}),
        ];
        assert_eq!(package(rows.clone(), "demo", None).unwrap()["version"], "2");
        assert!(package(rows.clone(), "demo", Some("2")).is_ok());
        assert!(package(rows.clone(), "demo", Some("1")).is_err());
        assert!(package(rows, "missing", None).is_err());
    }

    #[test]
    fn registry_matches_the_executor_and_excludes_presets() {
        let row = json!({"distribution":{"binary":{"darwin-aarch64":{"cmd":"./cli"}},"npx":{"package":"cli@1.2.3"}}});
        assert_eq!(distribution(&row, "darwin-aarch64").unwrap().0, "binary");
        assert_eq!(distribution(&row, "linux-x86_64").unwrap().0, "npx");
        assert!(distribution(&json!({}), "darwin-aarch64").is_none());
        for id in [
            "muse-code",
            "antigravity-acp",
            "github-copilot-cli",
            "opencode-v2",
            "hermes",
        ] {
            assert!(builtin(id));
        }
        assert!(!builtin("deepagents"));
    }

    #[test]
    fn local_ids_are_stable_for_cli_and_non_latin_names() {
        assert_eq!(local_id("My CLI"), "acp-local-my-cli");
        assert_ne!(local_id("助手"), local_id("编程"));
        assert_ne!(local_id("Claude"), "claude");
    }
}
