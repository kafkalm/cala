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
        access: &str,
    ) -> Result<super::Task> {
        let spec = NewTask {
            provider_id: None,
            topic,
            title,
            prompt,
            access,
            reviewer: "user",
            account: None,
            agent: "codex",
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
        c.query_row(
            &format!("{} WHERE t.id=?1", Self::TASK_SELECT),
            [id],
            Self::task_row,
        )
        .context("Task not found")
    }
    pub(crate) fn in_space(c: &Connection, space: Option<&str>) -> Result<Vec<super::Task>> {
        let mut stmt = c.prepare(&format!(
            "{} JOIN topics topic ON topic.id=t.topic_id
            JOIN space_projects sp ON sp.project_id=topic.project_id
            WHERE (?1 IS NULL OR sp.space_id=?1) ORDER BY t.rowid",
            Self::TASK_SELECT
        ))?;
        let rows = stmt.query_map([space], Self::task_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    const TASK_SELECT: &'static str = "SELECT t.id,t.topic_id,t.title,t.prompt,t.status,t.autonomy,s.id,provider_id,s.active_turn_id,s.provider_name,e.model,e.worktree,COALESCE(root.task_id,(SELECT commander_id FROM delegations WHERE task_id=t.id AND rework=0 LIMIT 1),o.id),root.task_id IS NOT NULL OR COALESCE(o.worker=t.id,0),a.account,a.auto_switch,a.next_account,s.reviewer,s.next_config,s.effective_config,COALESCE(s.connection_id,CASE WHEN s.provider_name='codex' AND a.account!='default' THEN 'account-'||a.account ELSE 'native-'||s.provider_name END) FROM tasks t JOIN sessions s ON s.task_id=t.id JOIN task_accounts a ON a.task_id=t.id LEFT JOIN task_execution e ON e.task_id=t.id LEFT JOIN orchestrations o ON t.id=o.worker OR t.id=o.commander LEFT JOIN orchestration_roots root ON root.task_id=t.id";
    fn task_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<super::Task> {
        let access: String = r.get(5)?;
        let mode = if access == "read-only" {
            "ask_for_approval"
        } else {
            &access
        };
        Ok(super::Task {
            id: r.get(0)?,
            topic_id: r.get(1)?,
            title: r.get(2)?,
            prompt: r.get(3)?,
            status: r.get(4)?,
            permission_mode: mode.to_owned(),
            access: access.clone(),
            orchestration_id: r.get(12)?,
            orchestrate: r.get(13)?,
            worktree: r.get::<_, Option<String>>(11)?.map(Into::into),
            session: super::session::Session {
                provider_id: r.get(20)?,
                permission_mode: mode.to_owned(),
                next_config: r
                    .get::<_, Option<String>>(18)?
                    .and_then(|s| serde_json::from_str(&s).ok()),
                effective_config: r
                    .get::<_, Option<String>>(19)?
                    .and_then(|s| serde_json::from_str(&s).ok()),
                account: r.get(14)?,
                next_account: r.get(16)?,
                auto_switch: r.get(15)?,
                model: r.get(10)?,
                id: r.get(6)?,
                agent: r.get(9)?,
                native_session_id: r.get(7)?,
                active_turn_id: r.get(8)?,
            },
        })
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
        let reply = task.session.native_session_id.as_ref().map(|_| {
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
        let (workdir,prompt,status,provider): (String,String,String,Option<String>) = tx.query_row("SELECT p.workdir,COALESCE((SELECT prompt FROM session_switches WHERE task_id=t.id AND state IN ('prepared','injected') LIMIT 1),t.prompt),t.status,s.provider_id FROM tasks t JOIN topics o ON o.id=t.topic_id JOIN projects p ON p.id=o.project_id JOIN sessions s ON s.task_id=t.id WHERE t.id=?1", [id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?;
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
        let (access, provider) = Self::apply_next_config(tx, id)?;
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
            access,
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
        Self::settle_assignment(tx, id, status, payload)
    }

    pub(crate) fn settle_assignment(
        tx: &rusqlite::Transaction<'_>,
        id: &str,
        status: &str,
        payload: &Value,
    ) -> Result<bool> {
        tx.execute(
            "UPDATE delegations SET state=?2,result=?3 WHERE task_id=?1 AND state='running'",
            params![id, status, payload.to_string()],
        )?;
        crate::orchestration::advance(tx, id, status, payload)
    }

    pub(crate) fn recover(&self) -> Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        // Older hosts could cancel the quota timer without settling the worker receipt.
        let cancelled = {
            let mut q = tx.prepare("SELECT t.id FROM tasks t WHERE t.status='interrupted'
                AND NOT EXISTS(SELECT 1 FROM quota_wait WHERE task_id=t.id)
                AND (EXISTS(SELECT 1 FROM delegations WHERE task_id=t.id AND state='running')
                     OR EXISTS(SELECT 1 FROM orchestrations WHERE dispatch=0 AND
                        ((worker=t.id AND phase='executing') OR (commander=t.id AND phase IN ('planning','reviewing')))))")?;
            let ids = q
                .query_map([], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            ids
        };
        for task in cancelled {
            Self::settle_assignment(
                &tx,
                &task,
                "interrupted",
                &json!({"reason":"Quota resume was cancelled"}),
            )?;
        }
        // A write may have reached the old CLI before it died. Never replay its RPC.
        tx.execute("INSERT INTO events(task_id,kind,payload) SELECT task_id,'request.expired',json_object('id',id) FROM requests WHERE status='answering'", [])?;
        tx.execute(
            "UPDATE requests SET status='expired' WHERE status='answering'",
            [],
        )?;
        // The old RPC can no longer receive a secret. Reissue it on a live thread,
        // so the user only enters it once. Retain ordinary blocking requests.
        let stale = {
            let mut stmt =
                tx.prepare("SELECT id,task_id,method,params FROM requests WHERE status='pending'")?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        for (id, task, method, fields) in stale {
            let p: Value = serde_json::from_str(&fields)?;
            if crate::agents::interaction::secret(&method, &p) || p["isBlocking"] == false {
                tx.execute("UPDATE requests SET status='expired' WHERE id=?", [&id])?;
                tx.execute("INSERT INTO events(task_id,kind,payload) VALUES(?,'request.expired',?)",params![task,json!({"id":id,"reason":"Provider connection closed; ask again if input is needed"}).to_string()])?;
                Self::waiting_state(&tx, &task)?;
            }
        }
        // Only inconsistent/ambiguous waits lack a durable question to present.
        let orphaned = {
            let mut stmt = tx.prepare("SELECT id FROM tasks WHERE status IN ('waiting_for_approval','needs_input')
                AND NOT EXISTS (SELECT 1 FROM requests WHERE task_id=tasks.id AND status='pending')")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        for id in orphaned {
            Self::finish_on(
                &tx,
                &id,
                "interrupted",
                &json!({"reason":"No outstanding request; previous delivery unknown"}),
            )?;
        }
        tx.execute(
            "UPDATE session_switches SET state='interrupted' WHERE state='pending'",
            [],
        )?;
        tx.execute("UPDATE sessions SET active_turn_id=NULL", [])?;
        tx.commit()?;
        Ok(())
    }
}

pub(crate) struct NewTask<'a> {
    pub provider_id: Option<Option<&'a str>>,
    pub topic: &'a str,
    pub title: &'a str,
    pub prompt: &'a str,
    pub access: &'a str,
    pub reviewer: &'a str,
    pub account: Option<&'a str>,
    pub agent: &'a str,
    pub model: Option<&'a str>,
    pub worktree: Option<&'a std::path::Path>,
}
impl NewTask<'_> {
    pub fn resolve_connection(&self, tx: &rusqlite::Transaction<'_>) -> Result<Option<String>> {
        if let Some(selection) = self.provider_id {
            let Some(id) = selection else {
                return Ok(None);
            };
            anyhow::ensure!(
                self.account.is_none(),
                "Choose either account or provider_id"
            );
            crate::model_providers::validate(tx, id, self.agent)?;
            return Ok(Some(id.into()));
        }
        if self.account.is_some() {
            return Ok(None);
        }
        Ok(Some(crate::model_providers::inherited(
            tx, self.topic, self.agent,
        )?))
    }
    pub fn insert(&self, tx: &rusqlite::Transaction<'_>) -> Result<String> {
        let id = Uuid::new_v4().to_string();
        let connection = self.resolve_connection(tx)?;

        tx.execute(
            "INSERT INTO tasks VALUES (?1,?2,?3,?4,'queued',?5)",
            params![id, self.topic, self.title, self.prompt, self.access],
        )?;
        tx.execute(
            "INSERT INTO sessions(id,task_id,provider_id,provider_name,reviewer,connection_id) VALUES (?1,?2,NULL,?3,?4,?5)",
            params![Uuid::new_v4().to_string(), id, self.agent,self.reviewer,connection.as_deref().filter(|id| !crate::model_providers::native(id))],
        )?;
        tx.execute(
            "INSERT INTO task_execution VALUES (?1,?2,?3)",
            params![id, self.model, self.worktree.map(|p| p.to_string_lossy())],
        )?;
        if let Some(account) = connection
            .as_deref()
            .and_then(crate::model_providers::codex_account)
            .or(self.account)
        {
            tx.execute(
                "UPDATE task_accounts SET account=? WHERE task_id=?",
                params![account, id],
            )?;
        }
        Ok(id)
    }
}
