use super::{handoff::Work, repository::Repository};
use anyhow::{ensure, Context, Result};
use rusqlite::params;
use serde_json::{json, Value};

impl Repository<'_> {
    pub(crate) fn resume_on(c: &rusqlite::Connection, id: &str) -> Result<Work> {
        Ok(c.query_row(
            "SELECT p.workdir, t.permission_mode, s.provider_id FROM tasks t
         JOIN sessions s ON s.task_id=t.id JOIN topics o ON o.id=t.topic_id
         JOIN projects p ON p.id=o.project_id WHERE t.id=?",
            [id],
            |r| Ok((r.get(0)?, String::new(), r.get(1)?, r.get(2)?)),
        )?)
    }

    pub fn running_tasks(&self) -> Result<Vec<String>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id FROM tasks WHERE status='running'")?;
        let rows = stmt.query_map([], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // Rebuild a turn from its durable intent. No second scheduling claim: orchestration
    // and delegation have already claimed this very task.
    pub fn recovery_work(&self, id: &str) -> Result<(Work, Value)> {
        let conn = self.0.lock().unwrap();
        let (cwd, goal, access, provider): Work = conn.query_row(
            "SELECT p.workdir,t.prompt,t.permission_mode,s.provider_id FROM tasks t
             JOIN sessions s ON s.task_id=t.id JOIN topics o ON o.id=t.topic_id
             JOIN projects p ON p.id=o.project_id WHERE t.id=? AND t.status='running'",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        use rusqlite::OptionalExtension;
        let intent: Option<(i64, Option<String>)> = conn
            .query_row(
                "SELECT id,json_extract(payload,'$.prompt') FROM metric_events WHERE task_id=?
             AND kind IN ('started','session.agent_switched') ORDER BY id DESC LIMIT 1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let (since, prompt) = intent.unwrap_or_default();
        let prompt = prompt.unwrap_or(goal);
        if provider.is_none() {
            return Ok(((cwd, prompt, access, provider), Value::Null));
        }
        let mut responses = Vec::new();
        let mut stmt = conn.prepare(
            "SELECT r.method,r.params,r.response FROM metric_events e JOIN requests r ON r.id=json_extract(e.payload,'$.id')
             WHERE e.task_id=? AND e.id>? AND e.kind='request.pending' AND r.status='answered' ORDER BY e.id")?;
        let decisions = stmt.query_map(params![id, since], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        for decision in decisions {
            let (method, fields, answer) = decision?;
            let response: Value = serde_json::from_str(&answer)?;
            if response["redacted"] == true {
                responses.push(json!({"redacted":true}));
            } else {
                responses.push(json!({"method":method,"params":serde_json::from_str::<Value>(&fields)?,"answer":response}));
            }
        }
        Ok((
            (cwd, prompt, access, provider),
            json!({"recovery":{"hostRestarted":true,"responses":responses}}),
        ))
    }

    // The old stdio channel no longer exists. Record the human decision on its
    // original Cala request; resume only once every pending request is settled.
    pub fn answer_detached(&self, task: &str, request: &str, response: &Value) -> Result<bool> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let (method,fields):(String,String) = tx.query_row(
            "SELECT r.method,r.params FROM requests r JOIN tasks t ON t.id=r.task_id
             WHERE t.id=? AND r.id=? AND r.status='pending' AND t.status IN ('waiting_for_approval','needs_input')",
            params![task,request], |r| Ok((r.get(0)?,r.get(1)?))
        ).context("Request already answered or expired")?;
        let fields: Value = serde_json::from_str(&fields)?;
        let reply = response;
        let response = crate::agents::interaction::decode(&method, &fields, response)?;
        crate::agents::response(&method, &fields, &response)?;
        ensure!(
            !crate::agents::interaction::secret(&method, &fields),
            "Private input requires a live provider request"
        );
        tx.execute(
            "UPDATE requests SET status='answered',response=? WHERE id=?",
            params![response.to_string(), request],
        )?;
        tx.execute(
            "INSERT INTO events(task_id,kind,payload) VALUES (?,'request.answered',?)",
            params![task, json!({"id":request,"reply":reply}).to_string()],
        )?;
        let cancel = response["decision"] == "cancel" || response["cancelled"] == true;
        let mut notify = false;
        let resume = if cancel {
            notify = Self::finish_on(
                &tx,
                task,
                "interrupted",
                &json!({"reason":"User cancelled recovered request"}),
                None,
            )?;
            false
        } else {
            Self::waiting_state(&tx, task)?;
            Self::task_on(&tx, task)?.status == "running"
        };
        tx.commit()?;
        if notify {
            self.1.notify_one();
        }
        Ok(resume)
    }

    pub fn stop_detached(&self, task: &str) -> Result<()> {
        let state = self.get_task(task)?.status;
        ensure!(
            matches!(state.as_str(), "waiting_for_approval" | "needs_input"),
            "No live session"
        );
        self.finish(
            task,
            "interrupted",
            json!({"reason":"User stopped suspended task"}),
        )
    }
}
