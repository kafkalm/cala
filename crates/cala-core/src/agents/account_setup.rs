//! Interactive logins run on the executor. Only the registered CLI owns credentials.
use super::{install, AgentKind};
use crate::App;
use anyhow::{ensure, Context, Result};
use std::path::Path;
use tokio::process::Command;

impl AgentKind {
    pub(crate) async fn open_account_setup(
        self,
        app: &App,
        env: &[(String, String)],
    ) -> Result<Option<&'static str>> {
        let setup = self
            .adapter()
            .account_setup
            .as_ref()
            .context("No native account setup")?;
        let installation = install::detect(app, self).await;
        ensure!(
            installation["installed"] == true,
            "{} is not installed",
            self.name()
        );
        let target = match setup.component {
            Some(id) => &installation["components"][id],
            None => &installation,
        };
        let path = Path::new(target["path"].as_str().context("Missing account tool")?);
        open_terminal(path, setup.args, env).await?;
        Ok(setup.interactive_command)
    }
}

#[cfg(target_os = "macos")]
async fn open_terminal(path: &Path, args: &[&str], env: &[(String, String)]) -> Result<()> {
    // Quote each argument in Terminal's shell, never interpolate it into AppleScript.
    let result = Command::new("/usr/bin/osascript")
        .args([
            "-e",
            r#"on run argv
        set cmd to ""
        repeat with arg in argv
            set cmd to cmd & " " & quoted form of (contents of arg)
        end repeat
        tell application "Terminal"
            do script cmd
            activate
        end tell
    end run"#,
        ])
        .arg("/usr/bin/env")
        .args(env.iter().map(|(k, v)| format!("{k}={v}")))
        .arg(path)
        .args(args)
        .output()
        .await?;
    ensure!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr).trim()
    );
    Ok(())
}

#[cfg(all(unix, not(target_os = "macos")))]
async fn open_terminal(path: &Path, args: &[&str], env: &[(String, String)]) -> Result<()> {
    let terminal = ["x-terminal-emulator", "gnome-terminal", "konsole", "xterm"]
        .into_iter()
        .find(|name| install::locate(name).is_some())
        .context("No graphical terminal found")?;
    let mut child = Command::new(terminal)
        .arg(if terminal == "gnome-terminal" {
            "--"
        } else {
            "-e"
        })
        .arg("/usr/bin/env")
        .args(env.iter().map(|(k, v)| format!("{k}={v}")))
        .arg(path)
        .args(args)
        .spawn()?;
    tokio::spawn(async move {
        let _ = child.wait().await;
    });
    Ok(())
}

#[cfg(windows)]
async fn open_terminal(path: &Path, args: &[&str], env: &[(String, String)]) -> Result<()> {
    let mut child = Command::new(path)
        .envs(env.iter().cloned())
        .args(args)
        .creation_flags(0x10)
        .spawn()?;
    tokio::spawn(async move {
        let _ = child.wait().await;
    });
    Ok(())
}
