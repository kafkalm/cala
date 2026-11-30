use anyhow::{ensure, Result};
use std::{path::Path, sync::Mutex};
use tokio::process::{Child, Command};

#[derive(Default)]
pub(crate) struct Worker(Mutex<Option<Child>>);
impl Worker {
    pub fn configured(data: &Path) -> bool {
        data.join("slack-installation.json").is_file()
    }
    pub fn configure(&self, data: &Path, installation: &Installation) -> Result<()> {
        use std::io::Write;
        ensure!(
            [
                &installation.app_token,
                &installation.bot_token,
                &installation.owner_id
            ]
            .iter()
            .all(|v| !v.trim().is_empty()),
            "Expected app_token, bot_token and owner_id"
        );
        let mut slot = self.0.lock().unwrap();
        if let Some(child) = slot.as_mut() {
            ensure!(
                child.try_wait()?.is_some(),
                "Stop the Slack connector before replacing its installation"
            );
        }
        let path = data.join(format!("slack-{}.tmp", uuid::Uuid::new_v4()));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        if !Self::configured(data) {
            std::fs::write(data.join("slack.disabled"), [])?;
        }
        let mut file = options.open(&path)?;
        let result = (|| -> Result<()> {
            file.write_all(&serde_json::to_vec(installation)?)?;
            file.sync_all()?;
            drop(file);
            std::fs::rename(&path, data.join("slack-installation.json"))?;
            Ok(())
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(path);
        }
        result
    }
    pub fn status(&self, data: &Path) -> Result<serde_json::Value> {
        let mut slot = self.0.lock().unwrap();
        let running = match slot.as_mut() {
            Some(child) => child.try_wait()?.is_none(),
            None => false,
        };
        Ok(
            serde_json::json!({"configured":Self::configured(data),"enabled":Self::configured(data) && !data.join("slack.disabled").exists(),"running":running}),
        )
    }
    pub fn start(&self, data: &Path, url: &str, token: &str) -> Result<()> {
        ensure!(
            Self::configured(data),
            "Configure Slack credentials on this host"
        );
        let mut slot = self.0.lock().unwrap();
        if let Some(child) = slot.as_mut() {
            if child.try_wait()?.is_none() {
                return Ok(());
            }
        }
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../connectors/slack/index.js");
        let installation: Installation =
            serde_json::from_slice(&std::fs::read(data.join("slack-installation.json"))?)?;
        *slot = Some(
            Command::new("node")
                .arg(script)
                .env("SLACK_APP_TOKEN", installation.app_token)
                .env("SLACK_BOT_TOKEN", installation.bot_token)
                .env("SLACK_OWNER_ID", installation.owner_id)
                .env("CALA_URL", url)
                .env("CALA_TOKEN", token)
                .env("CALA_DATA_DIR", data)
                .kill_on_drop(true)
                .spawn()?,
        );
        let disabled = data.join("slack.disabled");
        if disabled.exists() {
            std::fs::remove_file(disabled)?
        }
        Ok(())
    }
    pub fn stop(&self, data: &Path) -> Result<()> {
        let mut slot = self.0.lock().unwrap();
        std::fs::write(data.join("slack.disabled"), [])?;
        if let Some(mut child) = slot.take() {
            if child.try_wait()?.is_none() {
                child.start_kill()?
            }
        }
        Ok(())
    }
}

#[derive(serde::Deserialize, serde::Serialize)]
pub(crate) struct Installation {
    app_token: String,
    bot_token: String,
    owner_id: String,
}
