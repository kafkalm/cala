use anyhow::{ensure, Result};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Mutex,
};
use tokio::process::Command;

#[derive(Default)]
pub(crate) struct Worker(Mutex<HashMap<PathBuf, super::Process>>);
impl Worker {
    pub fn directory(root: &Path, id: &str) -> Result<PathBuf> {
        if id == "default" {
            return Ok(root.to_owned());
        }
        let id = uuid::Uuid::parse_str(id)?;
        Ok(root.join("slack-accounts").join(id.to_string()))
    }
    pub fn accounts(root: &Path) -> Result<Vec<(String, PathBuf)>> {
        let mut accounts = Vec::new();
        if Self::configured(root) {
            accounts.push(("default".into(), root.to_owned()));
        }
        let dir = root.join("slack-accounts");
        if dir.is_dir() {
            for entry in std::fs::read_dir(dir)? {
                let entry = entry?;
                let id = entry.file_name().to_string_lossy().into_owned();
                if uuid::Uuid::parse_str(&id).is_ok() && Self::configured(&entry.path()) {
                    accounts.push((id, entry.path()));
                }
            }
        }
        accounts.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(accounts)
    }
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
        let mut workers = self.0.lock().unwrap();
        if let Some(child) = workers.get_mut(data) {
            ensure!(
                !child.running()?,
                "Stop the Slack connector before replacing its installation"
            );
        }
        workers.remove(data);
        std::fs::create_dir_all(data)?;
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
        let mut workers = self.0.lock().unwrap();
        let running = match workers.get_mut(data) {
            Some(child) => child.running()?,
            None => false,
        };
        let pid = workers.get(data).and_then(|p| p.child.as_ref()?.id());
        let identity = std::fs::read(data.join("slack-identity.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
        let ready = running
            && identity
                .as_ref()
                .is_some_and(|row| row["pid"] == serde_json::json!(pid));
        let configured = Self::configured(data);
        let mut status = serde_json::json!({
            "configured":configured,"enabled":configured && !data.join("slack.disabled").exists(),"running":running
        });
        if running {
            status["ready"] = ready.into()
        }
        if let Some(row) = identity {
            status["name"] = row["name"].clone()
        }
        Ok(status)
    }
    pub fn start(&self, account: &str, data: &Path, url: &str, token: &str) -> Result<()> {
        ensure!(
            Self::configured(data),
            "Configure Slack credentials on this host"
        );
        let mut workers = self.0.lock().unwrap();
        if let Some(child) = workers.get_mut(data) {
            if child.running()? {
                return Ok(());
            }
        }
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../connectors/slack/index.js");
        let installation: Installation =
            serde_json::from_slice(&std::fs::read(data.join("slack-installation.json"))?)?;
        let mut command = Command::new("node");
        command
            .arg(script)
            .env("CALA_SLACK_ACCOUNT", account)
            .env("SLACK_APP_TOKEN", installation.app_token)
            .env("SLACK_BOT_TOKEN", installation.bot_token)
            .env("SLACK_OWNER_ID", installation.owner_id)
            .env("CALA_URL", url)
            .env("CALA_TOKEN", token)
            .env("CALA_DATA_DIR", data)
            .kill_on_drop(true);
        let mut process = super::Process::new(command);
        let started = process.start();
        workers.insert(data.to_owned(), process);
        started?;
        let disabled = data.join("slack.disabled");
        if disabled.exists() {
            std::fs::remove_file(disabled)?
        }
        Ok(())
    }
    pub fn supervise(&self) {
        for (dir, process) in self.0.lock().unwrap().iter_mut() {
            process.supervise(
                || Self::configured(dir) && !dir.join("slack.disabled").exists(),
                || Ok(()),
            );
        }
    }
    pub fn stop(&self, data: &Path) -> Result<()> {
        let mut workers = self.0.lock().unwrap();
        std::fs::write(data.join("slack.disabled"), [])?;
        if let Some(mut child) = workers.remove(data) {
            if child.running()? {
                child.child.as_mut().unwrap().start_kill()?
            }
        }
        Ok(())
    }
}

#[derive(serde::Deserialize, serde::Serialize)]
pub(crate) struct Installation {
    #[serde(default)]
    pub(crate) name: String,
    app_token: String,
    bot_token: String,
    owner_id: String,
}
