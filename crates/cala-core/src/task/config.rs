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
    pub reasoning_effort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service_tier: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u64>,
    pub permission_mode: String,
}
pub(crate) fn validate_window(agent: &str, window: Option<u64>) -> Result<()> {
    if let Some(tokens) = window {
        ensure!(
            agent == "codex",
            "This agent does not support a session context window"
        );
        ensure!(
            tokens > 1 && tokens <= i64::MAX as u64,
            "Invalid context window"
        );
    }
    Ok(())
}

impl Config {
    pub fn current(t: &Task) -> Self {
        let s = &t.session;
        Self {
            provider_id: s.provider_id.clone(),
            agent: s.agent.clone(),
            model: s.model.clone(),
            reasoning_effort: s.reasoning_effort.clone(),
            service_tier: s.service_tier.clone(),
            context_window: s.context_window,
            permission_mode: t.permission_mode.clone(),
        }
    }
    // Older sessions store a pending account separately from the composer selection.
    fn pending(t: &Task) -> Result<Option<Self>> {
        if let Some(value) = &t.session.next_config {
            return Ok(Some(serde_json::from_value(value.clone())?));
        }
        let Some(account) = &t.session.next_account else {
            return Ok(None);
        };
        let source = crate::subscriptions::legacy_source(&t.session.agent).filter(|_| {
            t.status == "completed"
                && t.session
                    .provider_id
                    .as_deref()
                    .is_some_and(crate::model_providers::native)
        });
        Ok(source.map(|s| Self {
            provider_id: Some(s.account_connection(account)),
            ..Self::current(t)
        }))
    }

    pub fn selected(t: &Task) -> Result<Self> {
        Ok(Self::pending(t)?.unwrap_or_else(|| Self::current(t)))
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.model
                .as_ref()
                .is_none_or(|m| !m.trim().is_empty() && m.len() <= 100_000),
            "Invalid model"
        );
        validate_window(&self.agent, self.context_window)?;
        AgentKind::parse(&self.agent)?.validate_mode(&self.permission_mode)
    }
}
fn state(t: &Task, pending_switch: bool) -> Result<Value> {
    let next = Config::pending(t)?;
    let pending = next.is_some() || t.session.effective_config.is_none();
    let selected = json!(next.unwrap_or_else(|| Config::current(t)));
    let provider = selected["provider_id"].as_str();
    let account_fallback = provider.and_then(crate::subscriptions::pool).is_some()
        || selected["agent"]
            .as_str()
            .and_then(crate::subscriptions::legacy_source)
            .is_some_and(|s| {
                provider.is_none_or(|id| {
                    crate::subscriptions::pinned(id).is_some_and(|(source, _)| source.id == s.id)
                })
            });
    Ok(
        json!({"selected":selected,"account_fallback":account_fallback,
        "effective":t.session.effective_config,"can_update":!pending_switch && t.race_state.as_deref()!=Some("inactive"),
        "activation":"next_turn","pending":pending}),
    )
}
impl Repository<'_> {
    pub fn configuration(&self, id: &str, selection: Option<Config>) -> Result<Value> {
        self.configuration_if(id, selection, None)
    }

    pub fn configuration_if(
        &self,
        id: &str,
        selection: Option<Config>,
        expected: Option<&Config>,
    ) -> Result<Value> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        let task = Self::task_on(&tx, id)?;
        let switching: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM session_switches WHERE task_id=? AND state='pending')",
            [id],
            |r| r.get(0),
        )?;
        if let Some(mut config) = selection {
            ensure!(
                task.race_state.as_deref() != Some("inactive"),
                "This race entry is read-only"
            );
            // Model discovery can yield while the composer saves another selection.
            if let Some(expected) = expected {
                ensure!(
                    &Config::selected(&task)? == expected,
                    "Session settings changed. Retry the edit."
                );
            }
            if config.provider_id.is_none() {
                let previous = Config::selected(&task)?;
                if previous.agent == config.agent {
                    config.provider_id = previous.provider_id;
                } else {
                    let (connection, model, effort, tier) = crate::model_providers::switch_choice(
                        &tx,
                        &task.topic_id,
                        &previous.agent,
                        &config.agent,
                        previous.provider_id.as_deref(),
                        previous.model.as_deref(),
                    )?;
                    config.provider_id = Some(connection);
                    if config.model.is_none() {
                        config.model = model;
                        if config.reasoning_effort.is_none() {
                            config.reasoning_effort = effort;
                        }
                        if config.service_tier.is_none() {
                            config.service_tier = tier;
                        }
                    }
                }
            }
            let provider = config
                .provider_id
                .get_or_insert_with(|| format!("native-{}", config.agent));
            crate::model_providers::validate(&tx, provider, &config.agent)?;
            ensure!(!switching, "Agent switch already pending");
            config.validate()?;
            let next = (config != Config::current(&task)).then(|| json!(config));
            if task.session.next_account.is_some() {
                tx.execute(
                    "UPDATE task_accounts SET next_account=NULL WHERE task_id=?",
                    [id],
                )?;
            }
            if next != task.session.next_config || task.session.next_account.is_some() {
                tx.execute(
                    "UPDATE sessions SET next_config=? WHERE task_id=?",
                    params![next.as_ref().map(Value::to_string), id],
                )?;
                tx.execute("INSERT INTO events(task_id,kind,payload) VALUES(?,'session.config_selected',?)",params![id,json!(config).to_string()])?;
            }
        }
        let result = state(&Self::task_on(&tx, id)?, switching)?;
        tx.commit()?;
        Ok(result)
    }

    pub(super) fn apply_next_config(
        tx: &Transaction,
        id: &str,
    ) -> Result<(String, Option<String>)> {
        let t = Self::task_on(tx, id)?;
        let current = Config::current(&t);
        let Some(selected) = Config::pending(&t)? else {
            return Ok((t.permission_mode, t.session.native_session_id));
        };
        let provider = selected.provider_id.as_deref().unwrap_or("");
        // DSH resolves the saved selection before it accepts ACP changes.
        // Its per-launch API profile only contains the new model and effort.
        let dsh_api_change = selected.agent == "dsh"
            && !crate::model_providers::native(provider)
            && (selected.model != current.model
                || selected.reasoning_effort != current.reasoning_effort);
        let handoff = t.session.native_session_id.is_some()
            && (selected.agent != current.agent
                || selected.provider_id != current.provider_id
                || dsh_api_change
                || AgentKind::parse(&selected.agent)?
                    .adapter()
                    .handoff_on_model_change);
        let account = crate::model_providers::account(provider);
        if handoff {
            let key = uuid::Uuid::new_v4().to_string();
            tx.execute("UPDATE session_switches SET state='superseded' WHERE task_id=? AND state IN ('prepared','injected')",[id])?;
            tx.execute("INSERT INTO session_switches(task_id,request_id,provider,model,state,account) VALUES(?,?,?,?,'prepared',?)",params![id,key,selected.agent,selected.model,account])?;
            tx.execute("INSERT INTO events(task_id,kind,payload) VALUES(?,'session.agent_switched',?)",params![id,json!({"request_id":key,"from":current.agent,"from_thread_id":t.session.native_session_id,"to":selected.agent,"model":selected.model}).to_string()])?;
        }
        tx.execute("UPDATE sessions SET provider_name=?,connection_id=?,provider_id=CASE WHEN ? THEN NULL ELSE provider_id END,next_config=NULL,effective_config=NULL WHERE task_id=?",params![selected.agent,selected.provider_id.as_deref().and_then(|id| crate::model_providers::stored_connection(id, &selected.agent)),handoff,id])?;
        if let Some(source) = crate::model_providers::pool_source(provider)
            .filter(|_| selected.provider_id != current.provider_id)
        {
            tx.execute("UPDATE task_accounts SET account=(SELECT id FROM subscription_accounts WHERE source=?1 ORDER BY priority,id LIMIT 1),auto_switch=(SELECT auto_switch FROM source_policies WHERE id=?1) WHERE task_id=?2",params![source,id])?;
        }
        let access = selected.permission_mode;
        tx.execute(
            "UPDATE tasks SET permission_mode=? WHERE id=?",
            params![access, id],
        )?;
        tx.execute("INSERT INTO task_execution(task_id,model,reasoning_effort,service_tier,context_window) VALUES(?,?,?,?,?) ON CONFLICT(task_id) DO UPDATE SET model=excluded.model,reasoning_effort=excluded.reasoning_effort,service_tier=excluded.service_tier,context_window=excluded.context_window",params![id,selected.model,selected.reasoning_effort,selected.service_tier,selected.context_window])?;
        if let Some(account) = account {
            if current
                .provider_id
                .as_deref()
                .is_some_and(|id| crate::model_providers::pool_source(id).is_some())
            {
                Self::set_auto_switch(tx, id, false)?;
            }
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
