use super::repository::Repository;
use anyhow::{Context, Result};
use rusqlite::params;
impl Repository<'_> {
    pub(crate) fn set_auto_switch(
        tx: &rusqlite::Transaction,
        task: &str,
        enabled: bool,
    ) -> Result<usize> {
        if !enabled
            && tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM quota_wait WHERE task_id=?)",
                [task],
                |r| r.get::<_, bool>(0),
            )?
        {
            Self::settle_assignment(
                tx,
                task,
                "interrupted",
                &serde_json::json!({"reason":"Automatic quota resume disabled"}),
            )?;
        }
        Ok(tx.execute(
            "UPDATE task_accounts SET auto_switch=? WHERE task_id=?",
            params![enabled, task],
        )?)
    }

    pub fn pause_for_quota(
        &self,
        task: &str,
        model: Option<&str>,
        retry: Option<(&str, i64)>,
    ) -> Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let scheduled = retry.is_some()
            && tx.query_row(
                "SELECT auto_switch FROM task_accounts WHERE task_id=?",
                [task],
                |r| r.get::<_, bool>(0),
            )?;
        let payload = serde_json::json!({"reason":"Subscription usage limit reached","resets_at":retry.map(|(_,time)|time),"auto_resume":scheduled});
        if scheduled {
            let (account, time) = retry.unwrap();
            tx.execute("UPDATE tasks SET status='interrupted' WHERE id=?", [task])?;
            tx.execute("INSERT INTO quota_wait VALUES (?,?,?,?) ON CONFLICT(task_id) DO UPDATE SET account=excluded.account,model=excluded.model,resets_at=excluded.resets_at",params![task,account,model,time])?;
            tx.execute(
                "INSERT INTO events(task_id,kind,payload) VALUES (?,'interrupted',?)",
                params![task, payload.to_string()],
            )?;
            crate::queries::cards::history::close(&tx, task)?;
        } else {
            Self::finish_on(&tx, task, "interrupted", &payload, None)?;
        }
        tx.commit()?;
        self.1.notify_one();
        Ok(())
    }
    /// Keep the Task, checkout and event log. The next reply opens a new native thread.
    pub(crate) fn clear_context(&self, id: &str) -> Result<serde_json::Value> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        let task = Self::task_on(&tx, id)?;
        anyhow::ensure!(
            matches!(task.status.as_str(), "completed" | "failed" | "interrupted"),
            "Task is still active"
        );
        anyhow::ensure!(
            task.race_state.as_deref() != Some("inactive"),
            "This race entry is read-only"
        );
        super::compact::ensure_idle(&tx, id)?;
        anyhow::ensure!(
            !tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM session_switches WHERE task_id=? AND state='pending')",
                [id],
                |r| r.get::<_, bool>(0)
            )?,
            "Agent switch pending"
        );
        tx.execute("UPDATE session_switches SET state='superseded' WHERE task_id=? AND state IN ('prepared','injected')",[id])?;
        tx.execute("UPDATE sessions SET provider_id=NULL,active_turn_id=NULL,effective_config=NULL WHERE task_id=?", [id])?;
        tx.execute(
            "INSERT INTO events(task_id,kind,payload) VALUES (?,'session.cleared','{}')",
            [id],
        )?;
        tx.commit()?;
        Ok(serde_json::json!({"id":id,"task_id":id,"status":"cleared"}))
    }

    pub(super) fn last_clear(c: &rusqlite::Connection, id: &str, before: i64) -> Result<i64> {
        Ok(c.query_row(
            "SELECT coalesce(max(id),0) FROM events WHERE task_id=? AND kind='session.cleared' AND id<?",
            params![id,before], |r|r.get(0))?)
    }

    pub fn bind_native_session(&self, id: &str, provider: &str) -> Result<()> {
        let c = self.0.lock().unwrap();
        let changed = c.execute("UPDATE sessions SET provider_id=?1 WHERE task_id=?2 AND (provider_id IS NULL OR provider_id=?1)", params![provider,id])?;
        anyhow::ensure!(
            changed == 1,
            "Provider attempted to replace the existing session"
        );
        Ok(())
    }
    pub fn start_turn(
        &self,
        task: &str,
        thread: &str,
        native: &serde_json::Value,
        config: &serde_json::Value,
    ) -> Result<String> {
        let turn = native["id"].as_str().context("Missing active turn ID")?;
        let mut start = serde_json::json!({
            "thread_id":thread, "turn_id":turn, "agent":config["agent"],
            "provider_id":config["provider_id"], "model":config["model"]
        });
        if let Some(tier) = native["serviceTier"]
            .as_str()
            .or_else(|| native["service_tier"].as_str())
        {
            start["service_tier"] = tier.into();
        }
        let start = start.to_string();
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        tx.execute(
            "UPDATE sessions SET active_turn_id=?2 WHERE task_id=?1",
            params![task, turn],
        )?;
        tx.execute(
            "INSERT INTO events(task_id,kind,payload) VALUES (?,'turn.started',?)",
            params![task, start],
        )?;
        tx.execute("UPDATE session_switches SET state='delivered' WHERE task_id=? AND state IN ('prepared','injected')",[task])?;
        tx.commit()?;
        Ok(turn.to_owned())
    }
}

#[derive(serde::Serialize)]
pub(crate) struct Session {
    pub permission_mode: String,
    pub next_config: Option<serde_json::Value>,
    pub provider_id: Option<String>,
    pub effective_config: Option<serde_json::Value>,
    pub id: String,
    pub agent: String,
    #[serde(skip_serializing)]
    pub account: String,
    #[serde(skip_serializing)]
    pub next_account: Option<String>,
    pub auto_switch: bool,
    pub model: Option<String>,
    pub reasoning_effort: Option<String>,
    pub service_tier: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u64>,
    pub native_session_id: Option<String>,
    pub active_turn_id: Option<String>,
}
