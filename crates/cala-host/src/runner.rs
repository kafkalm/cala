use crate::App;
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::{path::PathBuf, process::Stdio, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::Command,
};

pub async fn run(app: Arc<App>, id: String, work: (String, String, String, Option<String>)) {
    let result =
        tokio::time::timeout(Duration::from_secs(app.timeout), execute(&app, &id, work)).await;
    let result = match result {
        Ok(result) => result,
        Err(_) => Err(anyhow::anyhow!("Execution timed out")),
    };
    if let Err(error) = result {
        if let Err(db_error) = app
            .db
            .finish(&id, "failed", json!({"error":error.to_string()}))
        {
            eprintln!("Unable to persist task failure: {db_error}");
        }
    }
}

async fn execute(
    app: &App,
    id: &str,
    (workdir, prompt, autonomy, provider): (String, String, String, Option<String>),
) -> Result<()> {
    let output: PathBuf = app.data.join(format!("{id}-result.json"));
    let _ = tokio::fs::remove_file(&output).await;
    let mut cmd = Command::new(&app.codex);
    cmd.current_dir(&workdir)
        .args(["exec", "--ignore-user-config", "--sandbox", &autonomy]);
    if let Some(provider) = provider {
        cmd.args(["resume", &provider]);
    }
    cmd.args(["--json", "--skip-git-repo-check", "--output-schema"])
        .arg(app.data.join("outcome.schema.json"))
        .arg("--output-last-message")
        .arg(&output)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    cmd.process_group(0);
    let mut child = cmd.spawn().context("Could not start Codex CLI")?;
    #[cfg(unix)]
    let _group = ProcessGroup(child.id().context("Missing child pid")? as i32);
    let mut stdin = child.stdin.take().context("Missing stdin")?;
    let input = format!("{prompt}\n\nReturn the requested JSON outcome. Use needs_input when human judgment or information is required. Use completed only when you have completed the requested work. Include a concise summary or specific question.");
    stdin.write_all(input.as_bytes()).await?;
    drop(stdin);
    let stderr = child.stderr.take().context("Missing stderr")?;
    let stderr_task = async {
        let mut data = Vec::new();
        stderr.take(1024 * 1024).read_to_end(&mut data).await?;
        anyhow::Ok(String::from_utf8_lossy(&data).into_owned())
    };
    let stdout = child.stdout.take().context("Missing stdout")?;
    let stdout_task = async {
        let mut reader = BufReader::new(stdout);
        loop {
            let mut line = Vec::new();
            let n = (&mut reader)
                .take(1024 * 1024)
                .read_until(b'\n', &mut line)
                .await?;
            if n == 0 {
                break;
            }
            if n >= 1024 * 1024 {
                bail!("Provider event exceeded 1 MiB");
            }
            let event: Value = serde_json::from_slice(&line).context("Invalid Codex JSON event")?;
            if event["type"] == "thread.started" {
                if let Some(thread) = event["thread_id"].as_str() {
                    app.db.provider(id, thread)?;
                }
            }
            app.db.event(id, "provider", event)?;
        }
        anyhow::Ok(())
    };
    let (_, stderr) = tokio::try_join!(stdout_task, stderr_task)?;
    let status = child.wait().await?;
    if !status.success() {
        bail!(
            "Codex exited with {status}: {}",
            stderr.chars().take(4000).collect::<String>()
        );
    }
    if tokio::fs::metadata(&output).await?.len() > 1024 * 1024 {
        bail!("Provider result exceeded 1 MiB");
    }
    let result: Value = serde_json::from_slice(&tokio::fs::read(&output).await?)
        .context("Invalid structured result")?;
    let status = result["outcome"]
        .as_str()
        .filter(|s| matches!(*s, "completed" | "needs_input"))
        .context("Missing valid outcome")?;
    if result["summary"].as_str().is_none() {
        bail!("Missing summary");
    }
    app.db.finish(id, status, result.clone())?;
    let _ = tokio::fs::remove_file(output).await;
    Ok(())
}

// Terminate shell/tool descendants on normal completion, error, timeout, or cancellation.
// SIGKILL of the host itself cannot run destructors; see recovery limitations in README.
#[cfg(unix)]
struct ProcessGroup(i32);
#[cfg(unix)]
impl Drop for ProcessGroup {
    fn drop(&mut self) {
        // SAFETY: the child was created as leader of this dedicated process group.
        unsafe {
            libc::kill(-self.0, libc::SIGKILL);
        }
    }
}
