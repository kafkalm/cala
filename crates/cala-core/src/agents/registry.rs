//! A Core owns one executor catalog. Persist the command, never the result of
//! model discovery. Catalog probes and task processes use the same argv.
use super::{
    install,
    launch::Settings,
    stdio::{Protocol, Rpc},
    AgentKind,
};
use crate::sqlite::Db;
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeMap, sync::RwLock};
use tokio::process::Command;

#[derive(Serialize, Deserialize)]
pub(crate) struct Entry {
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub version: Option<String>,
}

// The rest of Core uses Copy handles and static cache keys. Intern only the
// stable ID, never arguments, environment values or downloaded metadata.
static ENTRIES: RwLock<BTreeMap<&'static str, Option<Entry>>> = RwLock::new(BTreeMap::new());
fn publish(id: String, entry: Entry) {
    let mut entries = ENTRIES.write().unwrap();
    if let Some(slot) = entries.get_mut(id.as_str()) {
        *slot = Some(entry);
    } else {
        entries.insert(id.leak(), Some(entry));
    }
}

pub(crate) fn load(db: &Db) -> Result<()> {
    let c = db.0.lock().unwrap();
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS acp_agents(id TEXT PRIMARY KEY,definition TEXT NOT NULL)",
    )?;
    let mut stmt = c.prepare("SELECT id,definition FROM acp_agents")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        publish(
            row.get(0)?,
            serde_json::from_str(&row.get::<_, String>(1)?)?,
        );
    }
    Ok(())
}
pub(super) fn registered() -> Vec<AgentKind> {
    ENTRIES
        .read()
        .unwrap()
        .iter()
        .filter_map(|(&id, v)| v.as_ref().map(|_| AgentKind::Custom(id)))
        .collect()
}
pub(crate) fn lookup(name: &str) -> Option<AgentKind> {
    let entries = ENTRIES.read().unwrap();
    let (&id, v) = entries.get_key_value(name)?;
    v.as_ref().map(|_| AgentKind::Custom(id))
}
pub(crate) fn source(kind: AgentKind) -> &'static str {
    let AgentKind::Custom(id) = kind else {
        return "builtin";
    };
    let entries = ENTRIES.read().unwrap();
    if entries
        .get(id)
        .and_then(Option::as_ref)
        .is_some_and(|e| e.version.is_some())
    {
        "registry"
    } else {
        "local"
    }
}
pub(crate) fn display(kind: AgentKind) -> Option<String> {
    let AgentKind::Custom(id) = kind else {
        return None;
    };
    Some(ENTRIES.read().unwrap().get(id)?.as_ref()?.name.clone())
}
pub(super) fn command(id: &str) -> Option<String> {
    Some(ENTRIES.read().unwrap().get(id)?.as_ref()?.command.clone())
}
pub(super) fn configure(id: &str, command: &mut Command) -> Result<()> {
    let entries = ENTRIES.read().unwrap();
    let entry = entries
        .get(id)
        .and_then(Option::as_ref)
        .context("ACP registration removed")?;
    command.args(&entry.args).envs(&entry.env);
    Ok(())
}
pub(super) fn installation(id: &str) -> Value {
    let entries = ENTRIES.read().unwrap();
    let Some(entry) = entries.get(id).and_then(Option::as_ref) else {
        return json!({"id":id,"installed":false});
    };
    let path = install::locate(&entry.command);
    json!({"id":id,"name":entry.name,"custom":true,"installed":path.is_some(),"path":path,
    "version":entry.version,"installable":false,"api_sources":[],"native_quota":false})
}

impl Entry {
    pub async fn verify(&self, launch: Option<&Settings>) -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut cmd = Command::new(&self.command);
        cmd.envs(&self.env);
        if let Some(settings) = launch {
            let args =
                shell_words::split(&settings.arguments).context("Invalid launch arguments")?;
            cmd.args(args).envs(&settings.environment);
        }
        let mut rpc = Rpc::start(
            cmd,
            dir.path().to_str().context("Invalid directory")?,
            &self.args,
            &[],
            Protocol::Acp,
        )?;
        let result = rpc
            .request(
                "initialize",
                json!({
                    "protocolVersion": 1, "clientCapabilities": {},
                    "clientInfo": {"name":"cala","version":env!("CARGO_PKG_VERSION")}
                }),
            )
            .await;
        let _ = rpc.terminate().await;
        ensure!(
            result?["protocolVersion"] == 1,
            "This command does not support ACP v1"
        );
        Ok(())
    }
    pub fn register(
        self,
        db: &Db,
        id: String,
        launch: Option<&Settings>,
        data: &std::path::Path,
    ) -> Result<()> {
        let mut c = db.0.lock().unwrap();
        let tx = c.transaction()?;
        ensure!(
            tx.execute(
                "INSERT OR IGNORE INTO acp_agents VALUES(?,?)",
                rusqlite::params![id, serde_json::to_string(&self)?]
            )? == 1,
            "Agent already registered"
        );
        tx.execute(
            "INSERT OR IGNORE INTO model_connections VALUES(?,'Default login','native','')",
            [format!("native-{id}")],
        )?;
        if let Some(settings) = launch {
            settings.persist(&data.join("agents").join(&id))?;
        }
        tx.commit()?;
        publish(id, self);
        Ok(())
    }
}
pub(crate) fn remove(db: &Db, id: &str) -> Result<Entry> {
    let mut c = db.0.lock().unwrap();
    let tx = c.transaction()?;
    ensure!(
        tx.execute("DELETE FROM acp_agents WHERE id=?", [id])? == 1,
        "Unknown ACP registration"
    );
    tx.execute("DELETE FROM agent_defaults WHERE agent=?", [id])?;
    tx.commit()?;
    // Old sessions retain their provider ID and history.
    ENTRIES
        .write()
        .unwrap()
        .get_mut(id)
        .and_then(Option::take)
        .context("Unknown registration")
}
