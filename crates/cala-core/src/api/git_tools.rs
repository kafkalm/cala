use super::*;
use crate::{agents::install::locate, worktree::git_version};
use anyhow::{ensure, Context};
use std::time::Duration;
use tokio::process::Command;

struct Update {
    current: String,
    latest: Option<String>,
    program: PathBuf,
    args: Vec<String>,
}

async fn output(program: &str, args: &[&str]) -> Result<String> {
    let result = tokio::time::timeout(
        Duration::from_secs(40),
        Command::new(program)
            .args(args)
            .env("LC_ALL", "C")
            .kill_on_drop(true)
            .output(),
    )
    .await??;
    ensure!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(String::from_utf8(result.stdout)?)
}

async fn plan() -> Result<Option<Update>> {
    let Some(current) = git_version().await? else {
        return Ok(None);
    };
    let git = locate("git").context("Git not found")?.canonicalize()?;
    if let Some(cellar) = git.ancestors().find(|p| p.ends_with("Cellar/git")) {
        let prefix = cellar
            .parent()
            .and_then(|p| p.parent())
            .context("Invalid Homebrew prefix")?;
        let data: Value = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .build()?
            .get("https://formulae.brew.sh/api/formula/git.json")
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let latest = data["versions"]["stable"]
            .as_str()
            .context("Missing Git version")?;
        let available = semver::Version::parse(latest)? > semver::Version::parse(&current)?;
        return Ok(Some(Update {
            current,
            latest: available.then(|| latest.to_owned()),
            program: prefix.join("bin/brew"),
            args: vec!["upgrade".into(), "git".into()],
        }));
    }
    if cfg!(target_os = "macos") && git.starts_with("/usr/bin") {
        let list = output("/usr/sbin/softwareupdate", &["--list"]).await?;
        let label = list
            .lines()
            .filter_map(|line| line.trim().strip_prefix("* Label: "))
            .filter(|s| s.starts_with("Command Line Tools for Xcode"))
            .next_back();
        return Ok(Some(Update {
            current,
            latest: label.map(str::to_owned),
            program: "/usr/sbin/softwareupdate".into(),
            args: vec!["--install".into(), label.unwrap_or_default().into()],
        }));
    }
    if cfg!(target_os = "linux") && git.starts_with("/usr/bin") && locate("apt-cache").is_some() {
        let packages = output("apt-cache", &["policy", "git"]).await?;
        let field = |name: &str| {
            packages
                .lines()
                .find_map(|line| line.trim().strip_prefix(name))
                .map(str::trim)
        };
        let candidate = field("Candidate:").context("Missing Git candidate")?;
        let installed = field("Installed:").context("Missing Git package")?;
        let available = candidate != "(none)" && installed != "(none)" && candidate != installed;
        return Ok(Some(Update {
            current,
            latest: available.then(|| candidate.to_owned()),
            program: "pkexec".into(),
            args: vec![
                "apt-get".into(),
                "install".into(),
                "--only-upgrade".into(),
                "-y".into(),
                "git".into(),
            ],
        }));
    }
    Ok(None)
}

pub(super) async fn versions(State(app): State<Arc<App>>) -> ApiResult {
    let job = app.agent_installs.lock().unwrap().get("git").cloned();
    if job.as_ref().is_some_and(|v| v["status"] == "running") {
        return Ok(Json(json!({"operation":job})));
    }
    let Some(update) = plan().await? else {
        return Ok(Json(json!({"supported":false})));
    };
    let command = std::iter::once(
        update
            .program
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned(),
    )
    .chain(update.args)
    .collect::<Vec<_>>()
    .join(" ");
    Ok(Json(
        json!({"supported":true,"current":update.current,"latest":update.latest,"command":command,"operation":job}),
    ))
}

pub(super) async fn update(State(app): State<Arc<App>>) -> ApiResult {
    let running = json!({"status":"running","stage":"updating"});
    {
        let mut jobs = app.agent_installs.lock().unwrap();
        if jobs.get("git").is_some_and(|v| v["status"] == "running") {
            return Ok(Json(running));
        }
        jobs.insert("git".into(), running.clone());
    }
    tokio::spawn(async move {
        let result = run().await;
        let job = match result {
            Ok(()) => json!({"status":"complete"}),
            Err(error) => json!({"status":"failed","error":error.to_string()}),
        };
        app.agent_installs.lock().unwrap().insert("git".into(), job);
    });
    Ok(Json(running))
}

async fn run() -> Result<()> {
    let update = plan().await?.context("No Git package manager detected")?;
    if update.latest.is_none() {
        return Ok(());
    }
    let result = Command::new(update.program)
        .args(update.args)
        .stdin(std::process::Stdio::null())
        .output()
        .await?;
    ensure!(
        result.status.success(),
        "Git: {}",
        String::from_utf8_lossy(&result.stderr).trim()
    );
    let after = plan().await?.context("Git not found after update")?;
    ensure!(
        after.latest.is_none() || after.latest != update.latest,
        "Git update did not apply: {}",
        after.current
    );
    Ok(())
}
