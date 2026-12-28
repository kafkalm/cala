//! Optional connector packages are installed on the Core hosting the accounts.
use crate::App;
use anyhow::{ensure, Context, Result};
use semver::Version;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::process::Command;

const SERVICES: [&str; 2] = ["feishu", "slack"];
const VERSION: &str = env!("CARGO_PKG_VERSION");
const RELEASES: &str = "https://github.com/kafkalm/cala/releases/download";

fn directory(root: &Path) -> PathBuf {
    root.join("extensions/connectors")
}

pub(crate) fn node(root: &Path) -> PathBuf {
    let private = directory(root).join("node");
    if private.is_file() {
        private
    } else {
        crate::agents::install::locate("node")
            .or_else(|| crate::agents::install::nvm_executable("node"))
            .unwrap_or_else(|| "node".into())
    }
}

async fn supported(exe: &Path) -> bool {
    let Ok(output) = Command::new(exe)
        .args(["-e", "require('node:sqlite')"])
        .kill_on_drop(true)
        .output()
        .await
    else {
        return false;
    };
    output.status.success()
}

pub fn external(root: &Path, account: &str) -> bool {
    account == "default"
        && env::var_os("CALA_FEISHU_WORKER").is_some()
        && !root.join("feishu-account.json").exists()
}

pub fn supports_lark(root: &Path) -> bool {
    use std::io::BufRead;
    let Ok(file) = fs::File::open(directory(root).join("feishu-worker.mjs")) else {
        return false;
    };
    std::io::BufReader::new(file)
        .lines()
        .take(3)
        .map_while(Result::ok)
        .any(|line| line == "// Supports Lark")
}

pub fn command(root: &Path, service: &str) -> Result<Command> {
    let script = directory(root).join(format!("{service}-worker.mjs"));
    ensure!(script.is_file(), "Install the {service} connector in Setup");
    let mut command = Command::new(node(root));
    // Feishu compares import.meta.url with argv[1] to detect a direct launch.
    command.arg(script.canonicalize()?);
    Ok(command)
}

pub fn legacy(status: Value) -> Value {
    let mut result = json!({});
    for id in SERVICES {
        result[id] = status[id]["ready"].clone();
    }
    result
}

fn version(path: &Path) -> Option<String> {
    use std::io::BufRead;
    let header = std::io::BufReader::new(fs::File::open(path).ok()?)
        .lines()
        .next()?
        .ok()?;
    header.strip_prefix("// Cala extension ").map(str::to_owned)
}

pub async fn status(root: &Path) -> Value {
    let dir = directory(root);
    let installed = SERVICES.map(|id| dir.join(format!("{id}-worker.mjs")).is_file());
    let ready = installed.contains(&true) && supported(&node(root)).await;
    let mut result = json!({});
    for (id, present) in SERVICES.into_iter().zip(installed) {
        let external = id == "feishu" && external(root, "default");
        let current = version(&dir.join(format!("{id}-worker.mjs")));
        result[id] = json!({"installed":external||present,"ready":external||(present&&ready),
            "external":external,"current":current,"latest":VERSION});
    }
    result
}

async fn download(asset: &str) -> Result<Vec<u8>> {
    let base = env::var("CALA_CONNECTOR_RELEASE_BASE_URL").unwrap_or_else(|_| RELEASES.into());
    let release = format!("{}/v{VERSION}", base.trim_end_matches('/'));
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()?;
    let sums = client
        .get(format!("{release}/SHA256SUMS"))
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let digest = sums
        .lines()
        .find_map(|line| {
            let mut parts = line.split_whitespace();
            let hash = parts.next()?;
            (parts.next()? == asset).then_some(hash)
        })
        .context("Connector missing from release")?;
    let bytes = client
        .get(format!("{release}/{asset}"))
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    ensure!(
        format!("{:x}", Sha256::digest(&bytes)) == digest,
        "Connector checksum mismatch"
    );
    Ok(bytes.to_vec())
}

async fn runtime(dir: &Path) -> Result<()> {
    let name = format!("cala-node-{}-{}.zip", env::consts::OS, env::consts::ARCH);
    let bytes = download(&name).await?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    std::io::copy(&mut zip.by_name("node")?, &mut file)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.as_file()
            .set_permissions(fs::Permissions::from_mode(0o700))?;
    }
    let path = file.into_temp_path();
    ensure!(supported(&path).await, "Cannot start connector runtime");
    std::io::copy(
        &mut zip.by_name("LICENSE")?,
        &mut fs::File::create(dir.join("NODE-LICENSE"))?,
    )?;
    path.persist(dir.join("node"))?;
    Ok(())
}

fn local_worker(name: &str) -> Option<PathBuf> {
    if let Some(dir) = env::var_os("CALA_EXTENSION_SOURCE_DIR") {
        return Some(PathBuf::from(dir).join(name));
    }
    if cfg!(debug_assertions) && env::var_os("CALA_CONNECTOR_RELEASE_BASE_URL").is_none() {
        let local = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../connectors/dist")
            .join(name);
        if local.is_file() {
            return Some(local);
        }
    }
    None
}

fn needs_update(path: &Path) -> bool {
    version(path)
        .and_then(|v| Version::parse(&v).ok())
        .is_none_or(|v| v < Version::parse(VERSION).unwrap())
}

fn replace_worker(path: &Path, bytes: &[u8]) -> Result<()> {
    ensure!(
        bytes.starts_with(format!("// Cala extension {VERSION}\n").as_bytes()),
        "Expected connector version {VERSION}"
    );
    let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    file.write_all(bytes)?;
    file.persist(path)?;
    Ok(())
}

pub fn sync_installed(app: &Arc<App>) {
    let dir = directory(&app.data);
    for id in SERVICES {
        let name = format!("{id}-worker.mjs");
        let path = dir.join(&name);
        if !path.is_file()
            || (id == "feishu" && external(&app.data, "default"))
            || !needs_update(&path)
        {
            continue;
        }
        if let Some(source) = local_worker(&name) {
            if let Err(err) = fs::read(source)
                .map_err(anyhow::Error::from)
                .and_then(|bytes| replace_worker(&path, &bytes))
            {
                eprintln!("Update {id} connector: {err}");
            }
        } else {
            // Offline hosts can start with the previous worker while the release downloads.
            let app = app.clone();
            tokio::spawn(async move {
                if let Err(err) = change(&app, Some(id), Action::Update).await {
                    eprintln!("Update {id} connector: {err}");
                }
            });
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    Install,
    Update,
    Uninstall,
}

pub async fn change(app: &App, service: Option<&str>, action: Action) -> Result<Value> {
    // Serialize replacements, including provision of the shared runtime.
    let _guard = app.extension_changes.lock().await;
    let root = &app.data;
    let dir = directory(root);
    if let Some(id) = service {
        ensure!(SERVICES.contains(&id), "Unknown connector");
    }
    for id in SERVICES {
        if service.is_some_and(|selected| selected != id) {
            continue;
        }
        if id == "feishu" && external(root, "default") {
            ensure!(service.is_none(), "Feishu is managed by CALA_FEISHU_WORKER");
            continue;
        }
        let name = format!("{id}-worker.mjs");
        let path = dir.join(&name);
        if action != Action::Install && !path.is_file() {
            ensure!(
                service.is_none() || action == Action::Uninstall,
                "Install the {id} connector first"
            );
            continue;
        }
        if action == Action::Uninstall {
            // Remove only this package. Never erase credentials, bindings, or shared Node.
            // Prevent a concurrent launch from finding the package as we stop workers.
            fs::remove_file(path)?;
            disconnect(app, id, false)?;
            continue;
        }
        if action == Action::Install && path.is_file() && supported(&node(root)).await {
            continue;
        }
        if action == Action::Update && !needs_update(&path) {
            continue;
        }
        let bytes = match local_worker(&name) {
            Some(source) => fs::read(source)?,
            None => download(&name).await?,
        };
        fs::create_dir_all(&dir)?;
        if !supported(&node(root)).await {
            runtime(&dir).await?;
        }
        replace_worker(&path, &bytes)?;
        if action == Action::Update {
            disconnect(app, id, true)?;
        }
    }
    Ok(status(root).await)
}

fn disconnect(app: &App, id: &str, restart: bool) -> Result<()> {
    let root = &app.data;
    if id == "feishu" {
        for account in app.feishu.managed_accounts(root) {
            if restart && !crate::connectors::feishu::Worker::configured(root, &account) {
                continue;
            }
            app.feishu.stop(root, &account)?;
            if restart {
                app.feishu.start(root, &app.token, &account)?;
            }
        }
    } else {
        for (account, dir) in crate::connectors::slack::Worker::accounts(root)? {
            if dir.join("slack.disabled").exists() {
                continue;
            }
            app.slack.stop(&dir)?;
            if restart {
                app.slack
                    .start(&account, root, app.feishu.url.get().unwrap(), &app.token)?;
            }
        }
    }
    Ok(())
}
