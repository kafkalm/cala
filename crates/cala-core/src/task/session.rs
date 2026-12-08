use super::repository::Repository;
use anyhow::Result;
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
            tx.execute(
                "UPDATE sessions SET active_turn_id=NULL WHERE task_id=?",
                [task],
            )?;
            tx.execute("INSERT INTO quota_wait VALUES (?,?,?,?) ON CONFLICT(task_id) DO UPDATE SET account=excluded.account,model=excluded.model,resets_at=excluded.resets_at",params![task,account,model,time])?;
            tx.execute(
                "INSERT INTO events(task_id,kind,payload) VALUES (?,'interrupted',?)",
                params![task, payload.to_string()],
            )?;
        } else {
            Self::finish_on(&tx, task, "interrupted", &payload)?;
        }
        tx.commit()?;
        self.1.notify_one();
        Ok(())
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
    pub fn active_turn(&self, task: &str, turn: &str) -> Result<()> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        tx.execute(
            "UPDATE sessions SET active_turn_id=?2 WHERE task_id=?1",
            params![task, turn],
        )?;
        tx.execute("UPDATE session_switches SET state='delivered' WHERE task_id=? AND state IN ('prepared','injected')",[task])?;
        tx.commit()?;
        Ok(())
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
    pub native_session_id: Option<String>,
    pub active_turn_id: Option<String>,
}
