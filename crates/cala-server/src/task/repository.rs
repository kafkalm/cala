use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::path::Path;
use uuid::Uuid;

use crate::sqlite::Db;
pub(crate) struct Repository<'a>(pub(super) &'a std::sync::Mutex<rusqlite::Connection>);
impl Db {
    pub(crate) fn tasks(&self) -> Repository<'_> {
        Repository(&self.0)
    }
}
impl Repository<'_> {
    #[cfg(test)]
    pub fn task(
        &self,
        topic: &str,
        title: &str,
        prompt: &str,
        autonomy: &str,
    ) -> Result<super::Task> {
        self.task_for_provider(topic, title, prompt, autonomy, "codex")
    }
    pub fn task_for_provider(
        &self,
        topic: &str,
        title: &str,
        prompt: &str,
        autonomy: &str,
        provider: &str,
    ) -> Result<super::Task> {
        let id = Uuid::new_v4().to_string();
        let session = Uuid::new_v4().to_string();
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        tx.execute(
            "INSERT INTO tasks VALUES (?1,?2,?3,?4,'queued',?5)",
            params![id, topic, title, prompt, autonomy],
        )?;
        tx.execute(
            "INSERT INTO sessions(id,task_id,provider_id,provider_name) VALUES (?1,?2,NULL,?3)",
            params![session, id, provider],
        )?;
        tx.commit()?;
        drop(c);
        self.get_task(&id)
    }
    pub fn get_task(&self, id: &str) -> Result<super::Task> {
        Self::task_on(&self.0.lock().unwrap(), id)
    }
    pub(crate) fn task_on(c: &Connection, id: &str) -> Result<super::Task> {
        c.query_row("SELECT t.id,topic_id,title,prompt,status,autonomy,s.id,provider_id,s.active_turn_id,s.provider_name FROM tasks t JOIN sessions s ON s.task_id=t.id WHERE t.id=?1", [id], |r| {
            Ok(super::Task { id:r.get(0)?, topic_id:r.get(1)?, title:r.get(2)?, prompt:r.get(3)?, status:r.get(4)?, autonomy:r.get(5)?, session:super::session::Session { id:r.get(6)?,provider:r.get(9)?,provider_id:r.get(7)?,active_turn_id:r.get(8)? } })
        }).context("Task not found")
    }
    pub fn event(&self, id: &str, kind: &str, payload: Value) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT INTO events(task_id,kind,payload) VALUES (?1,?2,?3)",
            params![id, kind, payload.to_string()],
        )?;
        Ok(())
    }
    // Claim and workdir exclusion happen in the same SQLite transaction.
    pub fn claim(
        &self,
        id: &str,
        reply: Option<&str>,
    ) -> Result<(String, String, String, Option<String>)> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        let (workdir,prompt,autonomy,status,provider): (String,String,String,String,Option<String>) = tx.query_row("SELECT p.workdir,t.prompt,t.autonomy,t.status,s.provider_id FROM tasks t JOIN topics o ON o.id=t.topic_id JOIN projects p ON p.id=o.project_id JOIN sessions s ON s.task_id=t.id WHERE t.id=?1", [id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?;
        super::validate_start(&status, reply.is_some(), provider.is_some())?;
        let dirs = tx.prepare("SELECT p.workdir FROM tasks t JOIN topics o ON o.id=t.topic_id JOIN projects p ON p.id=o.project_id WHERE t.status IN ('running','waiting_for_approval','needs_input')")?.query_map([], |r| r.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        if dirs
            .iter()
            .any(|d| Path::new(d).starts_with(&workdir) || Path::new(&workdir).starts_with(d))
        {
            bail!("Another task is using this workdir; use separate workdirs for parallel tasks");
        }
        tx.execute("UPDATE tasks SET status='running' WHERE id=?1", [id])?;
        tx.execute(
            "INSERT INTO events(task_id,kind,payload) VALUES (?1,'started',?2)",
            params![
                id,
                json!({"prompt":reply.unwrap_or(&prompt),"resumed":provider.is_some()}).to_string()
            ],
        )?;
        tx.commit()?;
        Ok((
            workdir,
            reply.unwrap_or(&prompt).to_owned(),
            autonomy,
            provider,
        ))
    }
    pub fn finish(&self, id: &str, status: &str, payload: Value) -> Result<()> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        let changed = tx.execute(
            "UPDATE tasks SET status=?1 WHERE id=?2 AND status IN ('running','waiting_for_approval','needs_input')",
            params![status, id],
        )?;
        if changed == 0 {
            return Ok(());
        }
        tx.execute(
            "UPDATE sessions SET active_turn_id=NULL WHERE task_id=?1",
            [id],
        )?;
        tx.execute(
            "INSERT INTO events(task_id,kind,payload) VALUES (?1,?2,?3)",
            params![id, status, payload.to_string()],
        )?;
        tx.execute("UPDATE requests SET status='expired' WHERE task_id=?1 AND status IN ('pending','answering')", [id])?;
        tx.commit()?;
        Ok(())
    }
    pub(crate) fn recover(&self) -> Result<()> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        tx.execute("INSERT INTO events(task_id,kind,payload) SELECT id,'interrupted','{\"reason\":\"Host restarted before execution completed\"}' FROM tasks WHERE status IN ('running','waiting_for_approval','needs_input')", [])?;
        tx.execute(
                "UPDATE tasks SET status='interrupted' WHERE status IN ('running','waiting_for_approval','needs_input')",
                [],
            )?;
        tx.execute(
            "UPDATE requests SET status='expired' WHERE status IN ('pending','answering')",
            [],
        )?;
        tx.execute("UPDATE sessions SET active_turn_id=NULL", [])?;
        tx.commit()?;
        Ok(())
    }
}
