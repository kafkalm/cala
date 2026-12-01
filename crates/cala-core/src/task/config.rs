//! A selection made in the composer applies at the next explicit turn boundary.
use super::{agent_choice, repository::Repository, Task};
use crate::providers::Provider;
use anyhow::{ensure, Result};
use rusqlite::{params, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Config {
    pub provider: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection_id: Option<String>,
    pub model: Option<String>,
    pub account: Option<String>,
    pub reviewer: String,
    pub access: String,
}
impl Config {
    pub fn current(t: &Task) -> Self {
        let s = &t.session;
        Self {
            connection_id: s.connection_id.clone(),
            provider: s.provider.clone(),
            model: s.model.clone(),
            account: (s.provider == "codex" && s.connection_id.is_none())
                .then(|| s.account.clone()),
            reviewer: s.reviewer.clone(),
            access: t.autonomy.clone(),
        }
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.model
                .as_ref()
                .is_none_or(|m| !m.trim().is_empty() && m.len() <= 100_000),
            "Invalid model"
        );
        agent_choice::validate(
            Provider::parse(&self.provider)?,
            &self.access,
            &self.reviewer,
            self.account.as_deref(),
        )
    }
}
fn state(t: &Task, pending_switch: bool) -> Value {
    json!({"selected":t.session.next_config.clone().unwrap_or_else(||json!(Config::current(t))),
        "effective":t.session.effective_config,"can_update":!pending_switch,
        "activation":"next_turn","pending":t.session.next_config.is_some() || t.session.effective_config.is_none()})
}
impl Repository<'_> {
    pub fn configuration(&self, id: &str, selection: Option<(Config, bool)>) -> Result<Value> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        let task = Self::task_on(&tx, id)?;
        let switching: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM session_switches WHERE task_id=? AND state='pending')",
            [id],
            |r| r.get(0),
        )?;
        if let Some((mut config, preserve_connection)) = selection {
            if preserve_connection && config.account.is_none() {
                let previous: Config = match &task.session.next_config {
                    Some(v) => serde_json::from_value(v.clone())?,
                    None => Config::current(&task),
                };
                if previous.provider == config.provider {
                    config.connection_id = previous.connection_id;
                }
            }
            ensure!(!switching, "Agent switch already pending");
            config.validate()?;
            if let Some(connection) = &config.connection_id {
                ensure!(
                    config.account.is_none(),
                    "Choose either account or connection"
                );
                crate::providers::connections::validate(&tx, connection, &config.provider)?;
            }
            if config.connection_id.is_none()
                && config.provider == "codex"
                && config.account.is_none()
            {
                config.account = Some(task.session.account.clone());
            }
            if let Some(account) = &config.account {
                ensure!(
                    tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM codex_accounts WHERE id=?)",
                        [account],
                        |r| r.get::<_, bool>(0)
                    )?,
                    "Unknown Codex account"
                );
            }
            let next = (config != Config::current(&task)).then(|| json!(config));
            if next != task.session.next_config {
                tx.execute(
                    "UPDATE sessions SET next_config=? WHERE task_id=?",
                    params![next.as_ref().map(Value::to_string), id],
                )?;
                tx.execute("INSERT INTO events(task_id,kind,payload) VALUES(?,'session.config_selected',?)",params![id,json!(config).to_string()])?;
            }
        }
        let result = state(&Self::task_on(&tx, id)?, switching);
        tx.commit()?;
        Ok(result)
    }

    pub(super) fn apply_next_config(
        tx: &Transaction,
        id: &str,
    ) -> Result<(String, Option<String>)> {
        let t = Self::task_on(tx, id)?;
        let Some(v) = t.session.next_config.clone() else {
            return Ok((t.autonomy, t.session.provider_id));
        };
        let selected: Config = serde_json::from_value(v)?;
        let current = Config::current(&t);
        // ACP load is optional. A model change there uses Cala's existing history handoff.
        let handoff = t.session.provider_id.is_some()
            && (selected.provider != current.provider
                || selected.connection_id != current.connection_id
                || selected.account != current.account
                || matches!(selected.provider.as_str(), "gemini" | "opencode"));
        if handoff {
            let key = uuid::Uuid::new_v4().to_string();
            tx.execute("UPDATE session_switches SET state='superseded' WHERE task_id=? AND state IN ('prepared','injected')",[id])?;
            tx.execute("INSERT INTO session_switches(task_id,request_id,provider,model,state,account) VALUES(?,?,?,?,'prepared',?)",params![id,key,selected.provider,selected.model,selected.account])?;
            tx.execute("INSERT INTO events(task_id,kind,payload) VALUES(?,'session.agent_switched',?)",params![id,json!({"request_id":key,"from":current.provider,"from_thread_id":t.session.provider_id,"to":selected.provider,"model":selected.model}).to_string()])?;
        }
        tx.execute("UPDATE sessions SET provider_name=?,reviewer=?,connection_id=?,provider_id=CASE WHEN ? THEN NULL ELSE provider_id END,next_config=NULL,effective_config=NULL WHERE task_id=?",params![selected.provider,selected.reviewer,selected.connection_id,handoff,id])?;
        tx.execute(
            "UPDATE tasks SET autonomy=? WHERE id=?",
            params![selected.access, id],
        )?;
        tx.execute("INSERT INTO task_execution(task_id,model) VALUES(?,?) ON CONFLICT(task_id) DO UPDATE SET model=excluded.model",params![id,selected.model])?;
        if let Some(account) = selected.account {
            tx.execute(
                "UPDATE task_accounts SET account=?,next_account=NULL WHERE task_id=?",
                params![account, id],
            )?;
        }
        Ok((
            selected.access,
            if handoff { None } else { t.session.provider_id },
        ))
    }
}
