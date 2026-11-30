use crate::sqlite::Db;
use anyhow::{ensure, Result};
use rusqlite::params;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub(crate) struct Binding {
    #[serde(default)]
    pub project_id: String,
    pub account: Option<String>,
    pub space_id: Option<String>,
    pub kind: String,
    pub target: String,
}

impl Db {
    pub(crate) fn feishu_bindings(&self, account: Option<&str>) -> Result<Vec<Binding>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT b.project_id,b.kind,b.target,b.base_space,COALESCE(a.account,'default') FROM (SELECT project_id,kind,target,NULL AS base_space FROM feishu_bindings
             UNION ALL SELECT s.inspiration_id,'base',b.target,b.space_id FROM feishu_space_bases b JOIN spaces s ON s.id=b.space_id) b JOIN space_projects sp ON sp.project_id=b.project_id JOIN spaces s ON s.id=sp.space_id LEFT JOIN feishu_binding_accounts a ON a.kind=b.kind AND a.target=b.target WHERE ?1 IS NULL OR ((s.feishu_connections IS NULL OR ?1 IN (SELECT value FROM json_each(s.feishu_connections))) AND COALESCE(a.account,'default')=?1)",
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
    pub(crate) fn bind_feishu(&self, b: &Binding) -> Result<()> {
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
        let space: String = match (b.kind.as_str(), &b.space_id) {
            ("base", Some(id)) => id.clone(),
            _ => tx.query_row(
                "SELECT space_id FROM space_projects WHERE project_id=?",
                [&b.project_id],
                |r| r.get(0),
            )?,
        };
        let account:String=tx.query_row("SELECT COALESCE(?2,feishu_account) FROM spaces WHERE id=?1 AND (feishu_connections IS NULL OR COALESCE(?2,feishu_account) IN (SELECT value FROM json_each(feishu_connections)))",params![space,b.account],|r|r.get(0))?;
        tx.execute("INSERT INTO feishu_binding_accounts VALUES (?1,?2,?3) ON CONFLICT(kind,target) DO UPDATE SET account=excluded.account",params![b.kind,b.target,account])?;
        if b.kind == "base" {
            tx.execute("DELETE FROM feishu_bindings WHERE kind='base' AND target=?1 AND project_id IN (SELECT project_id FROM space_projects WHERE space_id=?2)",params![b.target,space])?;
            let legacy: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM feishu_bindings WHERE kind='base' AND target=?)",
                [&b.target],
                |r| r.get(0),
            )?;
            ensure!(!legacy, "Base belongs to another Space");
            tx.execute("INSERT INTO feishu_space_bases VALUES (?1,?2) ON CONFLICT(space_id) DO UPDATE SET target=excluded.target",params![space,b.target])?;
            tx.commit()?;
            return Ok(());
        }
        tx.execute("INSERT INTO feishu_bindings VALUES (?1,?2,?3) ON CONFLICT(project_id,kind) DO UPDATE SET target=excluded.target",params![b.project_id,b.kind,b.target])?;
        tx.commit()?;
        Ok(())
    }
    pub(crate) fn unbind_feishu(&self, project: &str, kind: &str) -> Result<()> {
        if kind == "base" {
            self.0
                .lock()
                .unwrap()
                .execute("DELETE FROM feishu_space_bases WHERE space_id=?", [project])?;
        }
        self.0.lock().unwrap().execute(
            "DELETE FROM feishu_bindings WHERE project_id=? AND kind=?",
            params![project, kind],
        )?;
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct Worker {
    pub url: std::sync::OnceLock<String>,
    process: std::sync::Mutex<std::collections::HashMap<String, (tokio::process::Child, bool)>>,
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
        let mut slot = self.process.lock().unwrap();
        if let Some((child, history_setup)) = slot.get_mut(account) {
            if child.try_wait()?.is_none() {
                if !history || *history_setup {
                    return Ok(());
                }
                child.start_kill()?;
            }
        }
        let data = Self::directory(data, account);
        std::fs::create_dir_all(&data)?;
        let managed = account != "default"
            || std::env::var_os("CALA_FEISHU_WORKER").is_none()
            || data.join("feishu-account.json").exists();
        let script = if managed {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../connectors/feishu/onboarding.js")
        } else {
            std::env::var_os("CALA_FEISHU_WORKER").unwrap().into()
        };
        ensure!(script.is_file(), "未找到飞书连接器");
        let status = data.join("feishu-status.json");
        std::fs::write(
            status,
            if managed {
                r#"{"phase":"starting"}"#
            } else {
                r#"{"phase":"external"}"#
            },
        )?;
        slot.insert(
            account.to_owned(),
            (
                tokio::process::Command::new("node")
                    .arg(script)
                    .env("CALA_DATA_DIR", &data)
                    .env("CALA_FEISHU_ACCOUNT", account)
                    .env("CALA_FEISHU_RADAR", if history { "1" } else { "0" })
                    .env("CALA_URL", self.url.get().unwrap())
                    .env("CALA_TOKEN", token)
                    .kill_on_drop(true)
                    .spawn()?,
                history,
            ),
        );
        let disabled = data.join("feishu.disabled");
        if disabled.exists() {
            std::fs::remove_file(disabled)?
        }
        Ok(())
    }
    pub fn stop(&self, data: &std::path::Path, account: &str) -> Result<()> {
        let mut slot = self.process.lock().unwrap();
        let dir = Self::directory(data, account);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("feishu.disabled"), [])?;
        if let Some((mut child, _)) = slot.remove(account) {
            if child.try_wait()?.is_none() {
                child.start_kill()?
            }
        }
        Ok(())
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
            return Ok(json!({"phase":"idle"}));
        };
        let state: serde_json::Value = serde_json::from_slice(&std::fs::read(
            Self::directory(data, account).join("feishu-status.json"),
        )?)?;
        if child.try_wait()?.is_some() && state["phase"] != "error" {
            return Ok(
                json!({"phase":"error","message":"连接器已退出，请检查 Host 上的 Node.js 与飞书 SDK 安装并重试"}),
            );
        }
        Ok(state)
    }
}
