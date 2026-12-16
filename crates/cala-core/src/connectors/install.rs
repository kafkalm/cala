//! Optional connector packages are installed on the Core hosting the accounts.
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::process::Command;

const SERVICES: [&str; 2] = ["feishu", "slack"];
const RELEASES: &str = "https://github.com/kafkalm/cala/releases/download";

fn directory(root: &Path) -> PathBuf {
    root.join("extensions/connectors")
}

pub(crate) fn node(root: &Path) -> PathBuf {
    if let Some(exe) = env::var_os("CALA_CONNECTOR_ELECTRON") {
        return exe.into();
    }
    let private = directory(root).join("node");
    if private.is_file() {
        private
    } else {
        "node".into()
    }
}

async fn supported(exe: &Path) -> bool {
    let Ok(output) = Command::new(exe)
        .env("ELECTRON_RUN_AS_NODE", "1")
        .args(["-e", "require('node:sqlite')"])
        .kill_on_drop(true)
        .output()
        .await
    else {
        return false;
    };
    output.status.success()
}

fn external(service: &str) -> bool {
    service == "feishu" && env::var_os("CALA_FEISHU_WORKER").is_some()
}

pub fn command(root: &Path, service: &str) -> Result<Command> {
    let script = directory(root).join(format!("{service}-worker.mjs"));
    ensure!(script.is_file(), "Install the {service} connector in Setup");
    let mut command = Command::new(node(root));
    // Feishu compares import.meta.url with argv[1] to detect a direct launch.
    command
        .env("ELECTRON_RUN_AS_NODE", "1")
        .arg(script.canonicalize()?);
    Ok(command)
}

pub async fn status(root: &Path) -> Value {
    let dir = directory(root);
    let installed = SERVICES.map(|id| dir.join(format!("{id}-worker.mjs")).is_file());
    let ready = installed.contains(&true) && supported(&node(root)).await;
    let mut result = json!({});
    for (id, present) in SERVICES.into_iter().zip(installed) {
        result[id] = json!(external(id) || (present && ready));
    }
    result
}

async fn download(asset: &str) -> Result<Vec<u8>> {
    let base = env::var("CALA_CONNECTOR_RELEASE_BASE_URL").unwrap_or_else(|_| RELEASES.into());
    let release = format!(
        "{}/v{}",
        base.trim_end_matches('/'),
        env!("CARGO_PKG_VERSION")
    );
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

pub async fn install(root: &Path, service: &str) -> Result<Value> {
    ensure!(SERVICES.contains(&service), "Unknown connector");
    let dir = directory(root);
    fs::create_dir_all(&dir)?;
    let name = format!("{service}-worker.mjs");
    // Source checkouts can install offline. A distributed Core has no checkout.
    let local = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../connectors/dist")
        .join(&name);
    let bytes = if cfg!(debug_assertions)
        && env::var_os("CALA_CONNECTOR_RELEASE_BASE_URL").is_none()
        && local.is_file()
    {
        fs::read(local)?
    } else {
        download(&name).await?
    };
    if !supported(&node(root)).await {
        static INSTALL_RUNTIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _guard = INSTALL_RUNTIME.lock().await;
        if !supported(&node(root)).await {
            runtime(&dir).await?;
        }
    }
    let mut file = tempfile::NamedTempFile::new_in(&dir)?;
    file.write_all(&bytes)?;
    file.persist(dir.join(name))?;
    Ok(status(root).await)
}
