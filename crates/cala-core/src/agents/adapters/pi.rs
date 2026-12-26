use super::*;
pub(super) const ADAPTER: Adapter = Adapter {
    account_setup: Some(AccountSetup {
        args: &[],
        component: Some("pi"),
        interactive_command: Some("/login"),
    }),
    id: "pi",
    command: "openma-pi-acp",
    protocol: Protocol::Acp,
    modes: &["full_access"],
    api_sources: &["openai", "anthropic", "openrouter", "deepseek"],
    compact: true,
    handoff_on_model_change: false,
    meter: None,
    catalog: Catalog::Rpc(&[]),
    native_quota: None,
    guide: "https://github.com/openma-ai/pi-acp",
    install: "npm install -g @earendil-works/pi-coding-agent@^1 @openma/pi-acp",
    update: |_| None,
    cask: |_| None,
    distribution: Distribution::Components {
        detect: |path| Box::pin(detect(path)),
        check: |client, row| Box::pin(check(client, row)),
    },
    launch: |ctx| {
        if ctx
            .env
            .iter()
            .any(|(key, value)| key == "CALA_ROLE" && value == "bot")
        {
            ctx.env.push(("PI_ACP_QUIET_STARTUP".into(), "1".into()));
        }
        Ok(vec![])
    },
};
use super::install::{executable, locate, npm_prefix};
use super::versions::{comparison, metadata, npm, version};
use std::path::PathBuf;
const PI_INSTALL: &str = "npm install -g @earendil-works/pi-coding-agent@^1";
const ADAPTER_INSTALL: &str = "npm install -g @openma/pi-acp";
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
    locate("pi")
        .or_else(|| {
            let sibling = adapter?.parent()?.join("pi");
            executable(&sibling).then_some(sibling)
        })
        .or_else(|| install::nvm_executable("pi"))
}

impl AgentKind {
    pub(crate) fn executables_installed(self) -> bool {
        let Some(path) = locate(&self.binary()) else {
            return false;
        };
        match self {
            Self::Pi => pi_executable(Some(&path)).is_some(),
            Self::ZCode => install::zcode_engine(),
            _ => true,
        }
    }

    pub(in crate::agents) fn configure_pi(
        self,
        command: &mut tokio::process::Command,
        binary: &Path,
    ) {
        if self != Self::Pi {
            return;
        }
        command.env("PI_ACP_QUIET_STARTUP", "1");
        install::node_path(command, binary);
        if let Some(pi) = pi_executable(Some(binary)) {
            install::node_path(command, &pi);
            // A separately installed adapter can resolve a different SDK from its own prefix.
            if std::env::var_os("PI_ACP_PI_PACKAGE_DIR").is_none()
                && !command
                    .as_std()
                    .get_envs()
                    .any(|(k, _)| k == "PI_ACP_PI_PACKAGE_DIR")
            {
                if let Some(prefix) = npm_prefix(&pi, "@earendil-works/pi-coding-agent") {
                    command.env(
                        "PI_ACP_PI_PACKAGE_DIR",
                        prefix.join("lib/node_modules/@earendil-works/pi-coding-agent"),
                    );
                }
            }
        }
    }
}

fn pi_components(pi: Option<&str>, adapter: Option<&Path>, version: Option<&str>) -> Value {
    let component = |path: Option<&Path>, package: &str, command: &str, current: Option<&str>| {
        let owned = cfg!(unix) && path.and_then(|p| npm_prefix(p, package)).is_some();
        json!({"installed":path.is_some(),"path":path,"version":current,
            "install_command": (cfg!(unix) && path.is_none()).then_some(command),
            "update_command":owned.then_some(command)})
    };
    let mut sdk = component(
        pi.map(Path::new),
        "@earendil-works/pi-coding-agent",
        PI_INSTALL,
        version,
    );
    if cfg!(unix) && pi.is_some() && sdk["update_command"].is_null() {
        // Pi's standalone installer manages its own releases outside npm's prefix.
        sdk["update_command"] = json!("pi update");
    }
    let adapter_version = adapter
        .and_then(|p| adapter_version(p).ok())
        .map(|v| v.to_string());
    json!({
        "pi":sdk,
        "openma-pi-acp":component(adapter,"@openma/pi-acp",ADAPTER_INSTALL,adapter_version.as_deref())
    })
}

async fn detect(path: Option<&Path>) -> Value {
    let probe = pi_executable(path).map(|p| p.to_string_lossy().into_owned());
    let (version, mut error) = install::probe_version(probe.as_deref()).await;
    let mut command = match (probe.is_some(), path.is_some()) {
        (true, true) => None,
        (true, false) => Some(ADAPTER_INSTALL),
        (false, true) => Some(PI_INSTALL),
        (false, false) => Some(ADAPTER.install),
    }
    .filter(|_| cfg!(unix));
    let mut parts = pi_components(probe.as_deref(), path, version.as_deref());
    let incompatible = version
        .as_deref()
        .and_then(|v| super::versions::version(v).ok())
        .is_some_and(|v| v.major != 1 || v.minor < 3 || !v.pre.is_empty());
    let invalid_override = probe.is_none() && std::env::var_os("PI_ACP_PI_PACKAGE_DIR").is_some();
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

    let update = parts["pi"]["update_command"]
        .as_str()
        .zip(parts["openma-pi-acp"]["update_command"].as_str())
        .filter(|_| error.is_none())
        .map(|(pi, adapter)| format!("{pi} && {adapter}"));
    json!({"components":parts,"installed":path.is_some() && error.is_none(),"version":version,"error":error,"installable":command.is_some(),"install_command":command,"update_command":update})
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

async fn check(client: &Client, row: &Value) -> Result<Value> {
    let checks = row["components"]
        .as_object()
        .context("Missing Pi components")?
        .iter()
        .filter(|(_, part)| part["installed"] == true)
        .map(|(id, part)| async move {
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
        });
    Ok(json!({"components":futures_util::future::join_all(checks).await}))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    #[test]
    fn pi_updates_the_detected_package_or_uses_its_own_updater() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let prefix = dir.path().canonicalize()?;
        let package = prefix.join("lib/node_modules/@earendil-works/pi-coding-agent");
        std::fs::create_dir_all(&package)?;
        let cli = package.join("cli.js");
        std::fs::write(&cli, "")?;
        let pi = prefix.join("pi");
        std::os::unix::fs::symlink(&cli, &pi)?;
        assert_eq!(
            npm_prefix(&pi, "@earendil-works/pi-coding-agent"),
            Some(prefix)
        );
        let parts = pi_components(pi.to_str(), None, Some("1.8.0"));
        assert_eq!(parts["pi"]["update_command"], PI_INSTALL);
        assert_eq!(parts["openma-pi-acp"]["install_command"], ADAPTER_INSTALL);
        let native = pi_components(Some("/opt/pi/bin/pi"), None, Some("1.8.0"));
        assert_eq!(native["pi"]["update_command"], "pi update");
        Ok(())
    }
}
