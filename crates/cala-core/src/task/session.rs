use super::repository::Repository;
use anyhow::Result;
use rusqlite::params;
impl Repository<'_> {
    pub fn provider(&self, id: &str, provider: &str) -> Result<()> {
        let c = self.0.lock().unwrap();
        let changed = c.execute("UPDATE sessions SET provider_id=?1 WHERE task_id=?2 AND (provider_id IS NULL OR provider_id=?1)", params![provider,id])?;
        anyhow::ensure!(
            changed == 1,
            "Provider attempted to replace the existing session"
        );
        Ok(())
    }
    pub fn active_turn(&self, task: &str, turn: &str) -> Result<()> {
        self.0.lock().unwrap().execute(
            "UPDATE sessions SET active_turn_id=?2 WHERE task_id=?1",
            params![task, turn],
        )?;
        Ok(())
    }
}

#[derive(serde::Serialize)]
pub(crate) struct Session {
    pub id: String,
    pub provider: String,
    pub model: Option<String>,
    pub provider_id: Option<String>,
    pub active_turn_id: Option<String>,
}
