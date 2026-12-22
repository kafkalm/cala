use super::git_available;
use anyhow::{ensure, Context, Result};
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{io::AsyncReadExt, process::Command, time::timeout};

fn repository_url(source: &str) -> bool {
    let ssh;
    let url =
        if let Some((host, path)) = source.strip_prefix("git@").and_then(|s| s.split_once(':')) {
            ssh = format!("ssh://git@{host}/{path}");
            &ssh
        } else {
            source
        };
    let Ok(parsed) = url::Url::parse(url) else {
        return false;
    };
    matches!(parsed.scheme(), "https" | "http" | "ssh")
        && url.starts_with(&format!("{}://", parsed.scheme()))
        && parsed.host_str().is_some()
        && parsed.password().is_none()
        && (parsed.scheme() == "ssh" || parsed.username().is_empty())
        && parsed.query().is_none()
        && parsed.fragment().is_none()
        && !parsed.path().trim_matches('/').is_empty()
        && !source.chars().any(char::is_whitespace)
}

// Git can spawn a transport helper. A stopped clone must leave neither a
// credential prompt nor a downloader running against the staging directory.
struct CloneProcess(tokio::process::Child);
impl Drop for CloneProcess {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(pid) = self.0.id() {
            // SAFETY: the child is the leader of the dedicated group below.
            unsafe {
                libc::kill(-(pid as i32), libc::SIGKILL);
            }
        }
    }
}

async fn download(source: &str, staging: &Path, idle: Duration) -> Result<()> {
    let mut cmd = Command::new("git");
    cmd.current_dir(staging)
        .args(["clone", "--progress", "--", source, "checkout"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    cmd.process_group(0);
    let mut child = CloneProcess(cmd.spawn().context("Starting git")?);
    let mut stderr = child.0.stderr.take().unwrap();
    let mut buffer = [0; 4096];
    let mut tail = Vec::new();
    // An active large repository may take arbitrarily long. Bound only silence
    // and retained diagnostics, not total download size or elapsed time.
    loop {
        let n = timeout(idle, stderr.read(&mut buffer))
            .await
            .context("Git clone stalled")??;
        if n == 0 {
            break;
        }
        tail.extend_from_slice(&buffer[..n]);
        if tail.len() > 8192 {
            tail.drain(..tail.len() - 4096);
        }
    }
    let status = timeout(idle, child.0.wait())
        .await
        .context("Git clone stalled")??;
    if !status.success() {
        let message = String::from_utf8_lossy(&tail);
        let reason = message
            .lines()
            .rev()
            .find(|line| line.starts_with("fatal:") || line.starts_with("error:"))
            .or_else(|| message.trim().rsplit(['\r', '\n']).next())
            .unwrap_or_default();
        anyhow::bail!("git clone: {reason}");
    }
    Ok(())
}

pub(crate) async fn clone_project(source: &str, destination: &Path) -> Result<()> {
    ensure!(repository_url(source), "Invalid Git repository URL");
    ensure!(
        !destination.try_exists()?,
        "Clone destination already exists"
    );
    let parent = destination.parent().context("Missing clone directory")?;
    ensure!(parent.is_dir(), "workdir must be a directory");
    ensure!(git_available().await?, "Git is not installed");

    // Only ever clean up our private directory. The requested name remains
    // untouched on failure, including when a checkout fails after fetching.
    let stage = tempfile::Builder::new()
        .prefix(".cala-clone-")
        .tempdir_in(parent)?;
    download(source, stage.path(), Duration::from_secs(90)).await?;
    ensure!(
        !destination.try_exists()?,
        "Clone destination already exists"
    );
    std::fs::rename(stage.path().join("checkout"), destination)?;
    Ok(())
}

#[test]
fn git_repository_addresses() {
    for url in [
        "https://github.com/owner/repo",
        "git@github.com:owner/repo.git",
        "ssh://git@host:2222/project.git",
    ] {
        assert!(repository_url(url));
    }
    for url in [
        "",
        "/tmp/local",
        "file:///tmp/local",
        "--help",
        "ext::command",
        "https://token@host/repo",
        "https://host/",
    ] {
        assert!(!repository_url(url));
    }
}
