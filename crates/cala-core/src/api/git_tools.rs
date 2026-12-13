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
            .rfind(|s| s.starts_with("Command Line Tools for Xcode"));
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

#[derive(Deserialize)]
pub(super) struct WorktreeChanges {
    root: Option<String>,
    fetch_before_create: Option<bool>,
}

pub(super) async fn settings(State(app): State<Arc<App>>) -> ApiResult {
    let conn = app.db.0.lock().unwrap();
    Ok(Json(conn.query_row("SELECT root,fetch_before_create FROM worktree_settings", [], |row| {
        Ok(json!({"root":row.get::<_,Option<String>>(0)?, "default_root":app.data.join("worktrees"), "fetch_before_create":row.get::<_,bool>(1)?}))
    }).map_err(anyhow::Error::from)?))
}

pub(super) async fn save_settings(
    State(app): State<Arc<App>>,
    Json(body): Json<WorktreeChanges>,
) -> ApiResult {
    let root = body.root.as_deref().map(str::trim);
    if let Some(dir) = root.filter(|s| !s.is_empty()) {
        if !std::path::Path::new(dir).is_absolute() {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Expected an absolute path".into(),
            ));
        }
        tokio::fs::create_dir_all(dir)
            .await
            .map_err(|err| ApiError(StatusCode::BAD_REQUEST, format!("{dir}: {err}")))?;
    }
    app.db.0.lock().unwrap().execute("UPDATE worktree_settings SET root=CASE WHEN ?1 IS NULL THEN root ELSE NULLIF(?1,'') END, fetch_before_create=coalesce(?2,fetch_before_create)",rusqlite::params![root,body.fetch_before_create]).map_err(anyhow::Error::from)?;
    settings(State(app)).await
}
