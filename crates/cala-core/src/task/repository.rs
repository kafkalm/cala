use anyhow::{Context, Result};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::sqlite::Db;
pub(crate) struct Repository<'a>(
    pub(super) &'a std::sync::Mutex<rusqlite::Connection>,
    pub(super) &'a tokio::sync::Notify,
);
impl Db {
    pub(crate) fn tasks(&self) -> Repository<'_> {
        Repository(&self.0, &self.1)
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
        let spec = NewTask {
            topic,
            title,
            prompt,
            autonomy,
            provider: "codex",
            model: None,
            worktree: None,
        };
        self.create(&spec, None)
    }
    pub fn create(&self, spec: &NewTask<'_>, key: Option<&str>) -> Result<super::Task> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        let id = spec.insert(&tx)?;
        let task = Self::task_on(&tx, &id)?;
        if let Some(key) = key {
            Self::record_creation(&tx, key, &task)?;
        }
        tx.commit()?;
        Ok(task)
    }
    pub(crate) fn record_creation(
        tx: &rusqlite::Transaction<'_>,
        key: &str,
        task: &super::Task,
    ) -> Result<()> {
        tx.execute(
            "UPDATE peer_operations SET status=200,result=? WHERE id=?",
            params![serde_json::to_vec(task)?, key],
        )?;
        Ok(())
    }
    pub fn get_task(&self, id: &str) -> Result<super::Task> {
        Self::task_on(&self.0.lock().unwrap(), id)
    }
    pub(crate) fn task_on(c: &Connection, id: &str) -> Result<super::Task> {
        c.query_row("SELECT t.id,t.topic_id,t.title,t.prompt,t.status,t.autonomy,s.id,provider_id,s.active_turn_id,s.provider_name,e.model,e.worktree,COALESCE(root.task_id,(SELECT commander_id FROM delegations WHERE task_id=t.id AND rework=0 LIMIT 1),o.id),root.task_id IS NOT NULL OR COALESCE(o.worker=t.id,0),a.account,a.auto_switch,a.next_account FROM tasks t JOIN sessions s ON s.task_id=t.id JOIN task_accounts a ON a.task_id=t.id LEFT JOIN task_execution e ON e.task_id=t.id LEFT JOIN orchestrations o ON t.id=o.worker OR t.id=o.commander LEFT JOIN orchestration_roots root ON root.task_id=t.id WHERE t.id=?1", [id], |r| {
            Ok(super::Task { id:r.get(0)?, topic_id:r.get(1)?, title:r.get(2)?, prompt:r.get(3)?, status:r.get(4)?, autonomy:r.get(5)?, orchestration_id:r.get(12)?,orchestrate:r.get(13)?,worktree:r.get::<_,Option<String>>(11)?.map(Into::into),session:super::session::Session {account:r.get(14)?,next_account:r.get(16)?,auto_switch:r.get(15)?,model:r.get(10)?, id:r.get(6)?,provider:r.get(9)?,provider_id:r.get(7)?,active_turn_id:r.get(8)? } })
        }).context("Task not found")
    }
    pub fn event(&self, id: &str, kind: &str, payload: Value) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT INTO events(task_id,kind,payload) VALUES (?1,?2,?3)",
            params![id, kind, payload.to_string()],
        )?;
        Ok(())
    }
    pub fn claim(
        &self,
        id: &str,
        reply: Option<&str>,
        dispatch: bool,
    ) -> Result<(String, String, String, Option<String>)> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        let work = Self::claim_on(&tx, id, reply, dispatch)?;
        tx.commit()?;
        Ok(work)
    }
    pub fn resume_interrupted(&self, id: &str) -> Result<super::handoff::Work> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        let task = Self::task_on(&tx, id)?;
        anyhow::ensure!(
            task.status == "interrupted",
            "Only an interrupted Task can resume"
        );
        let reply = task.session.provider_id.as_ref().map(|_| {
            "Continue the interrupted task. Check existing work before repeating actions."
        });
        let work = Self::claim_on(&tx, id, reply, false)?;
        tx.commit()?;
        Ok(work)
    }
    pub(crate) fn claim_on(
        tx: &rusqlite::Transaction<'_>,
        id: &str,
        reply: Option<&str>,
        dispatch: bool,
    ) -> Result<super::handoff::Work> {
        let (workdir,prompt,autonomy,status,provider): (String,String,String,String,Option<String>) = tx.query_row("SELECT p.workdir,COALESCE((SELECT prompt FROM session_switches WHERE task_id=t.id AND state IN ('prepared','injected') LIMIT 1),t.prompt),t.autonomy,t.status,s.provider_id FROM tasks t JOIN topics o ON o.id=t.topic_id JOIN projects p ON p.id=o.project_id JOIN sessions s ON s.task_id=t.id WHERE t.id=?1", [id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?;
        anyhow::ensure!(
            !tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM session_switches WHERE task_id=? AND state='pending')",
                [id],
                |r| r.get::<_, bool>(0)
            )?,
            "Agent switch pending"
        );
        crate::orchestration::claim(tx, id, dispatch)?;
        // A failed first launch may not have acquired a provider thread yet.
        let resume = reply.is_some() && (!dispatch || provider.is_some());
        super::validate_start(&status, resume, provider.is_some())?;
        tx.execute("UPDATE tasks SET status='running' WHERE id=?1", [id])?;
        tx.execute(
            "INSERT INTO events(task_id,kind,payload) VALUES (?1,'started',?2)",
            params![
                id,
                json!({"prompt":reply.unwrap_or(&prompt),"resumed":provider.is_some()}).to_string()
            ],
        )?;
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
        let dispatch = Self::finish_on(&tx, id, status, &payload)?;
        tx.commit()?;
        if dispatch {
            self.1.notify_one();
        }
        Ok(())
    }
    pub(super) fn finish_on(
        tx: &rusqlite::Transaction<'_>,
        id: &str,
        status: &str,
        payload: &Value,
    ) -> Result<bool> {
        let changed = tx.execute(
            "UPDATE tasks SET status=?1 WHERE id=?2 AND status IN ('running','waiting_for_approval','needs_input')",
            params![status, id],
        )?;
        if changed == 0 {
            return Ok(false);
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
        tx.execute(
            "UPDATE delegations SET state=?2,result=?3 WHERE task_id=?1 AND state='running'",
            params![id, status, payload.to_string()],
        )?;
        crate::orchestration::advance(tx, id, status, payload)
    }

    pub(crate) fn recover(&self) -> Result<()> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        tx.execute("UPDATE orchestrations SET phase='interrupted',result='Host restarted during active turn' WHERE phase IN ('planning','executing','reviewing') AND dispatch=0",[])?;
        tx.execute("INSERT INTO events(task_id,kind,payload) SELECT id,'interrupted','{\"reason\":\"Host restarted before execution completed\"}' FROM tasks WHERE status IN ('running','waiting_for_approval','needs_input')", [])?;
        tx.execute(
                "UPDATE tasks SET status='interrupted' WHERE status IN ('running','waiting_for_approval','needs_input')",
                [],
            )?;
        tx.execute(
            "UPDATE requests SET status='expired' WHERE status IN ('pending','answering')",
            [],
        )?;
        tx.execute("INSERT INTO events(task_id,kind,payload) SELECT task_id,'interrupted','{}' FROM delegations WHERE state='pending'",[])?;
        tx.execute("UPDATE tasks SET status='interrupted' WHERE id IN (SELECT task_id FROM delegations WHERE state='pending')",[])?;
        tx.execute("UPDATE delegations SET state='interrupted',result='{}' WHERE state IN ('pending','running')", [])?;
        tx.execute("UPDATE sessions SET active_turn_id=NULL", [])?;
        tx.commit()?;
        Ok(())
    }
}

pub(crate) struct NewTask<'a> {
    pub topic: &'a str,
    pub title: &'a str,
    pub prompt: &'a str,
    pub autonomy: &'a str,
    pub provider: &'a str,
    pub model: Option<&'a str>,
    pub worktree: Option<&'a std::path::Path>,
}
impl NewTask<'_> {
    pub fn insert(&self, tx: &rusqlite::Transaction<'_>) -> Result<String> {
        let id = Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO tasks VALUES (?1,?2,?3,?4,'queued',?5)",
            params![id, self.topic, self.title, self.prompt, self.autonomy],
        )?;
        tx.execute(
            "INSERT INTO sessions(id,task_id,provider_id,provider_name) VALUES (?1,?2,NULL,?3)",
            params![Uuid::new_v4().to_string(), id, self.provider],
        )?;
        tx.execute(
            "INSERT INTO task_execution VALUES (?1,?2,?3)",
            params![id, self.model, self.worktree.map(|p| p.to_string_lossy())],
        )?;
        Ok(id)
    }
}
