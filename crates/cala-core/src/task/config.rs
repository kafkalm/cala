//! A selection made in the composer applies at the next explicit turn boundary.
use super::{repository::Repository, Task};
use crate::agents::AgentKind;
use anyhow::{ensure, Result};
use rusqlite::{params, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Config {
    pub agent: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
    pub model: Option<String>,
    pub permission_mode: String,
}
impl Config {
    pub fn current(t: &Task) -> Self {
        let s = &t.session;
        Self {
            provider_id: s.provider_id.clone(),
            agent: s.agent.clone(),
            model: s.model.clone(),
            permission_mode: t.permission_mode.clone(),
        }
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.model
                .as_ref()
                .is_none_or(|m| !m.trim().is_empty() && m.len() <= 100_000),
            "Invalid model"
        );
        AgentKind::parse(&self.agent)?.validate_mode(&self.permission_mode)
    }
}
fn state(t: &Task, pending_switch: bool) -> Value {
    json!({"selected":t.session.next_config.clone().unwrap_or_else(||json!(Config::current(t))),
        "effective":t.session.effective_config,"can_update":!pending_switch,
        "activation":"next_turn","pending":t.session.next_config.is_some() || t.session.effective_config.is_none()})
}
impl Repository<'_> {
    pub fn configuration(&self, id: &str, selection: Option<Config>) -> Result<Value> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        let task = Self::task_on(&tx, id)?;
        let switching: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM session_switches WHERE task_id=? AND state='pending')",
            [id],
            |r| r.get(0),
        )?;
        if let Some(mut config) = selection {
            if config.provider_id.is_none() {
                let previous = task
                    .session
                    .next_config
                    .as_ref()
                    .map(|v| serde_json::from_value::<Config>(v.clone()))
                    .transpose()?
                    .unwrap_or_else(|| Config::current(&task));
                if previous.agent == config.agent {
                    config.provider_id = previous.provider_id;
                } else {
                    config.provider_id = Some(crate::model_providers::inherited(
                        &tx,
                        &task.topic_id,
                        &config.agent,
                    )?);
                }
            }
            let provider = config
                .provider_id
                .get_or_insert_with(|| format!("native-{}", config.agent));
            crate::model_providers::validate(&tx, provider, &config.agent)?;
            ensure!(!switching, "Agent switch already pending");
            config.validate()?;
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
        let current = Config::current(&t);
        let selected = if let Some(value) = t.session.next_config.as_ref() {
            serde_json::from_value(value.clone())?
        } else if let Some(account) = t.session.next_account.as_ref().filter(|_| {
            t.status == "completed"
                && current.agent == "codex"
                && current
                    .provider_id
                    .as_deref()
                    .is_some_and(crate::model_providers::native)
        }) {
            Config {
                provider_id: Some(crate::model_providers::for_account(account)),
                ..current.clone()
            }
        } else {
            return Ok((t.access, t.session.native_session_id));
        };
        // ACP load is optional. A model change there uses Cala's existing history handoff.
        let handoff = t.session.native_session_id.is_some()
            && (selected.agent != current.agent
                || selected.provider_id != current.provider_id
                || matches!(selected.agent.as_str(), "gemini" | "opencode"));
        let provider = selected.provider_id.as_deref().unwrap_or("");
        let account = crate::model_providers::codex_account(provider);
        if handoff {
            let key = uuid::Uuid::new_v4().to_string();
            tx.execute("UPDATE session_switches SET state='superseded' WHERE task_id=? AND state IN ('prepared','injected')",[id])?;
            tx.execute("INSERT INTO session_switches(task_id,request_id,provider,model,state,account) VALUES(?,?,?,?,'prepared',?)",params![id,key,selected.agent,selected.model,account])?;
            tx.execute("INSERT INTO events(task_id,kind,payload) VALUES(?,'session.agent_switched',?)",params![id,json!({"request_id":key,"from":current.agent,"from_thread_id":t.session.native_session_id,"to":selected.agent,"model":selected.model}).to_string()])?;
        }
        tx.execute("UPDATE sessions SET provider_name=?,reviewer=?,connection_id=?,provider_id=CASE WHEN ? THEN NULL ELSE provider_id END,next_config=NULL,effective_config=NULL WHERE task_id=?",params![selected.agent,"user",selected.provider_id.as_deref().filter(|id| !crate::model_providers::native(id)),handoff,id])?;
        // Preserve a pre-preset read-only sandbox on model-only changes.
        let access = if t.access == "read-only"
            && selected.agent == current.agent
            && selected.permission_mode == current.permission_mode
        {
            t.access
        } else {
            selected.permission_mode
        };
        tx.execute(
            "UPDATE tasks SET autonomy=? WHERE id=?",
            params![access, id],
        )?;
        tx.execute("INSERT INTO task_execution(task_id,model) VALUES(?,?) ON CONFLICT(task_id) DO UPDATE SET model=excluded.model",params![id,selected.model])?;
        if let Some(account) = account {
            tx.execute(
                "UPDATE task_accounts SET account=?,next_account=NULL WHERE task_id=?",
                params![account, id],
            )?;
        }
        Ok((
            access,
            if handoff {
                None
            } else {
                t.session.native_session_id
            },
        ))
    }
}
