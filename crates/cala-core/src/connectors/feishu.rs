use crate::sqlite::Db;
use anyhow::{ensure, Result};
use rusqlite::params;
use serde::{Deserialize, Serialize};

// Keep existing IDs and bindings intact. Lark has a separate first slot
// and namespaced UUIDs so a draft already identifies its authorization host.
pub(crate) fn brand(account: &str) -> &'static str {
    if account == "lark" || account.starts_with("lark-") {
        "lark"
    } else {
        "feishu"
    }
}
pub(crate) fn draft_account(id: &str) -> Result<String> {
    if matches!(id, "default" | "lark") {
        return Ok(id.to_owned());
    }
    if let Some(uuid) = id.strip_prefix("lark-") {
        return Ok(format!("lark-{}", uuid::Uuid::parse_str(uuid)?));
    }
    Ok(uuid::Uuid::parse_str(id)?.to_string())
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Binding {
    #[serde(default)]
    pub project_id: String,
    pub account: Option<String>,
    pub space_id: Option<String>,
    pub kind: String,
    pub target: String,
}

pub(crate) fn ensure_project_bot(db: &rusqlite::Connection, account: &str) -> Result<()> {
    let personal: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM feishu_routes WHERE account=? AND role='personal')",
        [account],
        |r| r.get(0),
    )?;
    ensure!(!personal, "Cala Bot 不能绑定项目群");
    Ok(())
}

impl Db {
    pub(crate) fn feishu_bindings(&self, account: Option<&str>) -> Result<Vec<Binding>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT b.project_id,b.kind,b.target,b.base_space,b.account FROM (
               SELECT project_id,kind,target,NULL AS base_space,account FROM feishu_bindings
               UNION ALL SELECT s.inspiration_id,'base',b.target,b.space_id,a.account
                 FROM feishu_space_bases b JOIN spaces s ON s.id=b.space_id
                 JOIN feishu_binding_accounts a ON a.kind='base' AND a.target=b.target
             ) b JOIN space_projects sp ON sp.project_id=b.project_id JOIN spaces s ON s.id=sp.space_id
             WHERE ?1 IS NULL OR (b.account=?1 AND (s.feishu_connections IS NULL OR ?1 IN (SELECT value FROM json_each(s.feishu_connections))))",
        )?;
        let rows = stmt.query_map([account], |row| {
            Ok(Binding {
                project_id: row.get(0)?,
                account: row.get(4)?,
                kind: row.get(1)?,
                target: row.get(2)?,
                space_id: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub(crate) fn bind_feishu(&self, data: &std::path::Path, b: &Binding) -> Result<()> {
        ensure!(
            matches!(b.kind.as_str(), "chat" | "base"),
            "Expected chat or base"
        );
        ensure!(
            !b.target.is_empty()
                && b.target.len() <= 128
                && b.target
                    .bytes()
                    .all(|x| x.is_ascii_alphanumeric() || x == b'_'),
            "Invalid Feishu resource ID"
        );
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let space: String = if b.kind == "base" {
            b.space_id
                .clone()
                .ok_or_else(|| anyhow::anyhow!("Expected space_id for Base"))?
        } else {
            tx.query_row(
                "SELECT space_id FROM space_projects WHERE project_id=?",
                [&b.project_id],
                |r| r.get(0),
            )?
        };
        let account:String=tx.query_row("SELECT COALESCE(?2,feishu_account) FROM spaces WHERE id=?1 AND (feishu_connections IS NULL OR COALESCE(?2,feishu_account) IN (SELECT value FROM json_each(feishu_connections)))",params![space,b.account],|r|r.get(0))?;
        ensure!(
            Worker::configured(data, &account),
            "Connect this Feishu account first"
        );
        if b.kind == "base" {
            tx.execute("INSERT INTO feishu_binding_accounts VALUES (?1,?2,?3) ON CONFLICT(kind,target) DO UPDATE SET account=excluded.account",params![b.kind,b.target,account])?;
            tx.execute("INSERT INTO feishu_space_bases VALUES (?1,?2) ON CONFLICT(space_id) DO UPDATE SET target=excluded.target",params![space,b.target])?;
        } else {
            ensure_project_bot(&tx, &account)?;
            tx.execute(
                "INSERT OR IGNORE INTO feishu_projects(account,project_id) VALUES (?,?)",
                params![account, b.project_id],
            )?;
            tx.execute("INSERT OR IGNORE INTO feishu_bindings(project_id,kind,account,target) VALUES (?,'chat',?,?)",params![b.project_id,account,b.target])?;
        }
        tx.commit()?;
        Ok(())
    }
    pub(crate) fn unbind_feishu(&self, project: &str, kind: &str) -> Result<()> {
        let sql = match kind {
            "base" => "DELETE FROM feishu_space_bases WHERE space_id=?",
            "chat" => "DELETE FROM feishu_bindings WHERE project_id=? AND kind='chat'",
            _ => anyhow::bail!("Expected chat or base"),
        };
        self.0.lock().unwrap().execute(sql, [project])?;
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct Worker {
    pub url: std::sync::OnceLock<String>,
    pub profile_requested_at: std::sync::atomic::AtomicI64,
    process: std::sync::Mutex<std::collections::HashMap<String, (super::Process, bool)>>,
}
impl Worker {
    pub fn start(&self, data: &std::path::Path, token: &str, account: &str) -> Result<()> {
        self.start_with_history(data, token, account, false)
    }
    pub fn start_with_history(
        &self,
        data: &std::path::Path,
        token: &str,
        account: &str,
        history: bool,
    ) -> Result<()> {
        self.launch(data, token, account, history, false)
    }
    pub fn start_draft(&self, data: &std::path::Path, token: &str, id: &str) -> Result<()> {
        ensure!(!Self::configured(data, id), "Account is already configured");
        self.launch(data, token, id, false, true)
    }
    pub async fn cancel_draft(&self, data: &std::path::Path, id: &str) -> Result<()> {
        let job = {
            let mut slot = self.process.lock().unwrap();
            if Self::configured(data, id) {
                return Ok(());
            }
            slot.remove(id)
        };
        if let Some((mut child, _)) = job {
            if let Some(mut running) = child.child.take() {
                running.kill().await?;
            }
            let dir = Self::directory(data, id);
            let _ = std::fs::remove_file(dir.join("feishu-status.json"));
            if id != "default" {
                let _ = std::fs::remove_dir(dir);
            }
        }
        Ok(())
    }
    fn launch(
        &self,
        root: &std::path::Path,
        token: &str,
        account: &str,
        history: bool,
        draft: bool,
    ) -> Result<()> {
        let mut slot = self.process.lock().unwrap();
        if let Some((child, history_setup)) = slot.get_mut(account) {
            if child.running()? {
                if !history || *history_setup {
                    return Ok(());
                }
                child.child.as_mut().unwrap().start_kill()?;
            }
        }
        let data = Self::directory(root, account);
        std::fs::create_dir_all(&data)?;
        if brand(account) == "lark" {
            ensure!(
                crate::extensions::supports_lark(root),
                "Update the connector for Lark"
            );
        }
        let external = std::env::var_os("CALA_FEISHU_WORKER")
            .filter(|_| crate::extensions::external(root, account));
        let mut command = if let Some(script) = &external {
            ensure!(std::path::Path::new(script).is_file(), "未找到飞书连接器");
            let mut command = tokio::process::Command::new(crate::extensions::node(root));
            command.arg(script);
            command
        } else {
            crate::extensions::command(root, "feishu")?
        };
        let status = data.join("feishu-status.json");
        std::fs::write(
            status,
            if external.is_none() {
                r#"{"phase":"starting"}"#
            } else {
                r#"{"phase":"external"}"#
            },
        )?;
        command
            .env("CALA_DATA_DIR", &data)
            .env("CALA_FEISHU_ACCOUNT", account)
            .env("FEISHU_BRAND", brand(account))
            .env("CALA_FEISHU_DRAFT", if draft { "1" } else { "0" })
            .env("CALA_FEISHU_RADAR", if history { "1" } else { "0" })
            .env("CALA_URL", self.url.get().unwrap())
            .env("CALA_TOKEN", token)
            .kill_on_drop(true);
        let mut process = super::Process::new(command);
        let started = process.start();
        slot.insert(account.to_owned(), (process, history));
        started?;
        let disabled = data.join("feishu.disabled");
        if disabled.exists() {
            std::fs::remove_file(disabled)?
        }
        Ok(())
    }
    pub fn managed_accounts(&self, root: &std::path::Path) -> Vec<String> {
        self.process
            .lock()
            .unwrap()
            .keys()
            .filter(|id| !crate::extensions::external(root, id))
            .cloned()
            .collect()
    }
    pub fn supervise(&self, root: &std::path::Path) {
        for (id, (process, _)) in self.process.lock().unwrap().iter_mut() {
            process.supervise(
                || {
                    Self::configured(root, id)
                        && !Self::directory(root, id).join("feishu.disabled").exists()
                },
                || {
                    let dir = Self::directory(root, id);
                    if dir.join("feishu-account.json").exists() {
                        std::fs::write(dir.join("feishu-status.json"), r#"{"phase":"starting"}"#)?;
                    }
                    Ok(())
                },
            );
        }
    }
    pub fn stop(&self, data: &std::path::Path, account: &str) -> Result<()> {
        let mut slot = self.process.lock().unwrap();
        let dir = Self::directory(data, account);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("feishu.disabled"), [])?;
        if let Some((mut child, _)) = slot.remove(account) {
            if child.running()? {
                child.child.as_mut().unwrap().start_kill()?
            }
        }
        Ok(())
    }
    pub fn configured(data: &std::path::Path, account: &str) -> bool {
        Self::directory(data, account)
            .join("feishu-account.json")
            .exists()
            || (account == "default" && std::env::var_os("CALA_FEISHU_WORKER").is_some())
    }
    pub fn directory(data: &std::path::Path, account: &str) -> std::path::PathBuf {
        if account == "default" {
            data.to_owned()
        } else {
            data.join("feishu-accounts").join(account)
        }
    }
    pub fn status(&self, data: &std::path::Path, account: &str) -> Result<serde_json::Value> {
        use serde_json::json;
        let mut slot = self.process.lock().unwrap();
        let Some((child, _)) = slot.get_mut(account) else {
            return Ok(json!({"phase":"idle","enabled":false}));
        };
        let mut state: serde_json::Value = serde_json::from_slice(&std::fs::read(
            Self::directory(data, account).join("feishu-status.json"),
        )?)?;
        state["enabled"] = json!(true);
        if !child.running()? && state["phase"] != "error" {
            return Ok(
                json!({"phase":"error","enabled":true,"message":"连接器已退出，请重试或查看 Host 日志"}),
            );
        }
        Ok(state)
    }
}
