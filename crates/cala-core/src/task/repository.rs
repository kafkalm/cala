use super::agent_choice::SessionChoice;
use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::sqlite::Db;

// Keep only the last stream's identity, never its output. A new session
// (including one restored after a crash) starts with a complete frame.
#[derive(Default)]
pub(crate) struct DeltaStream {
    base: i64,
    ids: [String; 3],
}

pub(crate) struct Repository<'a>(
    pub(super) &'a std::sync::Mutex<rusqlite::Connection>,
    pub(super) &'a tokio::sync::Notify,
    &'a crate::queries::board::Board,
);
// Captured before any asynchronous checkout or provider I/O.
pub(crate) struct Continuation {
    pub prompt: String,
    pub references: Vec<super::references::MessageReference>,
    pub operation: Option<String>,
    pub start: i64,
    pub thread: String,
    pub config: super::config::Config,
    pub account: String,
}

impl Db {
    pub(crate) fn tasks(&self) -> Repository<'_> {
        Repository(&self.0, &self.1, &self.2)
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
            inherit_model: false,
            provider_id: None,
            topic,
            title,
            prompt,
            permission_mode: access,
            agent: "codex",
            model: None,
            reasoning_effort: None,
            service_tier: None,
            context_window: None,
            worktree: None,
        };
        self.create(&spec, None, None, None)
    }
    #[cfg(test)]
    pub fn create(
        &self,
        spec: &NewTask<'_>,
        key: Option<&str>,
        team: Option<&SessionChoice>,
        caller: Option<&str>,
    ) -> Result<super::Task> {
        self.create_session(spec, key, team, caller, None)
    }
    #[cfg(test)]
    pub fn create_session(
        &self,
        spec: &NewTask<'_>,
        key: Option<&str>,
        team: Option<&SessionChoice>,
        caller: Option<&str>,
        fork: Option<(&super::fork::Fork, &str)>,
    ) -> Result<super::Task> {
        self.create_session_with_references(spec, key, team, caller, fork, &[])
    }
    pub fn create_session_with_references(
        &self,
        spec: &NewTask<'_>,
        key: Option<&str>,
        team: Option<&SessionChoice>,
        caller: Option<&str>,
        fork: Option<(&super::fork::Fork, &str)>,
        references: &[super::references::MessageReference],
    ) -> Result<super::Task> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        anyhow::ensure!(
            tx.query_row(
                "SELECT archived_at IS NULL FROM topics WHERE id=?",
                [spec.topic],
                |r| r.get::<_, bool>(0)
            )?,
            "Topic archived. Restore with cala topic restore {}",
            spec.topic
        );
        let id = spec.insert_session(&tx, team)?;
        Self::save_initial_references(&tx, &id, references)?;
        if let Some((point, base)) = fork {
            point.save(&tx, &id, base)?;
        }
        if let Some(parent) = fork
            .map(|(f, _)| f.source.id.as_str())
            .or(caller.filter(|_| team.is_none()))
        {
            // The parent can disappear during model discovery or checkout preparation.
            let linked = tx.execute(
                "INSERT INTO events(task_id,kind,payload)
                 SELECT id,'session.child',json_object('task_id',?) FROM visible_tasks WHERE id=? AND topic_id=?",
                params![id, parent, spec.topic],
            )?;
            anyhow::ensure!(linked == 1, "Parent session no longer exists in this Topic");
        }
        let task = Self::task_on(&tx, &id)?;
        if let Some(key) = key {
            Self::record_creation(&tx, key, &task)?;
        }
        tx.commit()?;
        Ok(task)
    }
    pub(crate) fn save_initial_references(
        tx: &rusqlite::Transaction<'_>,
        id: &str,
        references: &[super::references::MessageReference],
    ) -> Result<()> {
        if !references.is_empty() {
            tx.execute(
                "UPDATE tasks SET initial_references=? WHERE id=?",
                params![serde_json::to_string(references)?, id],
            )?;
        }
        Ok(())
    }
    pub fn task_exists(&self, id: &str) -> bool {
        Self::task_exists_on(&self.0.lock().unwrap(), id)
    }
    pub(crate) fn task_exists_on(c: &Connection, id: &str) -> bool {
        c.query_row("SELECT EXISTS(SELECT 1 FROM tasks WHERE id=?)", [id], |r| {
            r.get::<_, bool>(0)
        })
        .unwrap_or(false)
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
            &format!("{} {} WHERE t.id=?1", Self::TASK_FIELDS, Self::TASK_JOINS),
            [id],
            Self::task_row,
        )
        .context("Task not found")
    }
    pub(crate) fn for_topics(
        c: &Connection,
        topics: &str,
        mut project_prompt: impl FnMut(&mut Value),
    ) -> Result<(Vec<Value>, Vec<Option<String>>)> {
        let mut stmt = c.prepare_cached(&format!(
            "{},s.usage_state,t.unread_event,(SELECT count(*) FROM schedules WHERE task=t.id) schedule_count,
            (SELECT count(*) FROM schedules WHERE target_task=t.id) external_schedule_count {} WHERE t.topic_id IN (SELECT value FROM json_each(?)) ORDER BY t.rowid",
            Self::TASK_FIELDS, Self::TASK_JOINS
        ))?;
        let mut rows = stmt.query([topics])?;
        let mut tasks = Vec::new();
        let mut checkpoints = Vec::new();
        while let Some(row) = rows.next()? {
            // Convert one row at a time so a large board never holds a
            // second complete collection of prompts and session metadata.
            let mut task = serde_json::to_value(Self::task_row(row)?)?;
            if let Some(event) = row.get::<_, Option<i64>>("unread_event")? {
                task["unread_event"] = json!(event);
            }
            for field in ["schedule_count", "external_schedule_count"] {
                let count: i64 = row.get(field)?;
                if count > 0 {
                    task[field] = count.into();
                }
            }
            project_prompt(&mut task);
            tasks.push(task);
            checkpoints.push(row.get("usage_state")?);
        }
        Ok((tasks, checkpoints))
    }
    const TASK_FIELDS: &'static str = "SELECT t.id,t.topic_id,t.title,t.prompt,t.status,t.permission_mode,s.id,provider_id,s.active_turn_id,s.provider_name,e.model,e.worktree,
        COALESCE(root.task_id,(SELECT commander_id FROM delegations WHERE task_id=t.id AND rework=0 LIMIT 1)),root.task_id IS NOT NULL,
        a.account,a.auto_switch,a.next_account,s.next_config,s.effective_config,
        COALESCE(s.connection_id,CASE WHEN s.provider_name='codex' AND a.account!='default' THEN 'account-'||a.account ELSE 'native-'||s.provider_name END),
        e.reasoning_effort,root.provider,root.connection_id,root.model,root.permission_mode,root.reasoning_effort,
        (SELECT state FROM race_checkouts WHERE tree=e.worktree),
        COALESCE(t.reply_review, CASE WHEN t.status IN ('failed','interrupted') THEN
          (SELECT json_object('kind','issue','id','issue:'||id) FROM events
           WHERE task_id=t.id AND kind=t.status ORDER BY id DESC LIMIT 1) END),
        (SELECT task_id FROM events WHERE kind='session.child' AND json_extract(payload,'$.task_id')=+t.id),f.parent,f.cutoff,
        CASE WHEN t.status='completed' THEN (SELECT id FROM events WHERE task_id=t.id AND kind='completed' ORDER BY id DESC LIMIT 1) END, e.service_tier,root.service_tier,e.context_window,root.context_window";
    const TASK_JOINS: &'static str = "FROM visible_tasks t JOIN sessions s ON s.task_id=t.id
        JOIN task_accounts a ON a.task_id=t.id LEFT JOIN task_execution e ON e.task_id=t.id
        LEFT JOIN orchestration_roots root ON root.task_id=t.id LEFT JOIN session_forks f ON f.task=t.id";
    fn task_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<super::Task> {
        let mode: String = r.get(5)?;
        let orchestrate = r.get(13)?;
        Ok(super::Task {
            id: r.get(0)?,
            topic_id: r.get(1)?,
            title: r.get(2)?,
            prompt: r.get(3)?,
            status: r.get(4)?,
            permission_mode: mode.to_owned(),
            parent_task_id: r.get(28)?,
            fork_from: r.get(29)?,
            fork_at: r.get(30)?,
            completed_event: r.get(31)?,
            orchestration_id: r.get(12)?,
            orchestrate,
            race_state: r.get(26)?,
            attention: r
                .get::<_, Option<String>>(27)?
                .and_then(|s| serde_json::from_str(&s).ok()),
            worker_config: if orchestrate {
                Some(super::config::Config {
                    agent: r.get(21)?,
                    provider_id: r.get(22)?,
                    model: r.get(23)?,
                    permission_mode: r.get(24)?,
                    reasoning_effort: r.get(25)?,
                    service_tier: r.get(33)?,
                    context_window: r.get(35)?,
                })
            } else {
                None
            },
            worktree: r.get::<_, Option<String>>(11)?.map(Into::into),
            session: super::session::Session {
                provider_id: r.get(19)?,
                permission_mode: mode.to_owned(),
                next_config: r
                    .get::<_, Option<String>>(17)?
                    .and_then(|s| serde_json::from_str(&s).ok()),
                effective_config: r
                    .get::<_, Option<String>>(18)?
                    .and_then(|s| serde_json::from_str(&s).ok()),
                account: r.get(14)?,
                next_account: r.get(16)?,
                auto_switch: r.get(15)?,
                model: r.get(10)?,
                reasoning_effort: r.get(20)?,
                service_tier: r.get(32)?,
                context_window: r.get(34)?,
                id: r.get(6)?,
                agent: r.get(9)?,
                native_session_id: r.get(7)?,
                active_turn_id: r.get(8)?,
            },
        })
    }
    pub fn event(&self, id: &str, kind: &str, payload: impl serde::Serialize) -> Result<()> {
        let payload = serde_json::to_string(&payload)?;
        self.insert_event(id, kind, &payload, None)?;
        Ok(())
    }

    pub(crate) fn frame(&self, task: &str, frame: &Value, stream: &mut DeltaStream) -> Result<()> {
        let params = &frame["params"];
        if !matches!(
            frame["method"].as_str(),
            Some("item/agentMessage/delta" | "item/commandExecution/outputDelta")
        ) || !params["delta"].is_string()
            || !params.as_object().is_some_and(|p| p.len() == 4)
        {
            return self.event(task, "agent.frame", frame);
        }
        let names = ["itemId", "threadId", "turnId"];
        let [Some(item), Some(thread), Some(turn)] = names.map(|k| params[k].as_str()) else {
            return self.event(task, "agent.frame", frame);
        };
        let ids = [item, thread, turn];
        if stream.base != 0 && stream.ids == ids {
            let mut compact = frame.clone();
            let fields = compact["params"].as_object_mut().unwrap();
            for k in names {
                fields.remove(k);
            }
            self.insert_event(task, "agent.frame", &compact.to_string(), Some(stream.base))?;
        } else {
            let base = self.insert_event(task, "agent.frame", &frame.to_string(), None)?;
            stream.base = base;
            stream.ids = ids.map(str::to_owned);
        }
        Ok(())
    }

    fn insert_event(&self, id: &str, kind: &str, payload: &str, base: Option<i64>) -> Result<i64> {
        let conn = self.0.lock().unwrap();
        let inserted = conn
            .prepare_cached(
                "INSERT INTO events(task_id,kind,payload,frame_base) VALUES (?1,?2,?3,?4)",
            )?
            .execute(params![id, kind, payload, base])?;
        if kind == "agent.frame" && inserted == 1 {
            self.2.frame_written();
        } else if kind == "file.opened" {
            self.2
                .file_requested(id, conn.last_insert_rowid(), payload)?;
        }
        Ok(conn.last_insert_rowid())
    }
    pub fn turn_start(&self, id: &str) -> Result<i64> {
        Self::turn_start_on(&self.0.lock().unwrap(), id)?.context("No session turn")
    }
    fn turn_start_on(c: &Connection, id: &str) -> Result<Option<i64>> {
        Ok(c.query_row(
            "SELECT id FROM metric_events WHERE task_id=? AND kind IN ('started','session.agent_switched') ORDER BY id DESC LIMIT 1",
            [id], |r| r.get(0)).optional()?)
    }
    pub(crate) fn reply_target(&self, id: &str) -> Result<(super::Task, Option<i64>)> {
        let c = self.0.lock().unwrap();
        Ok((Self::task_on(&c, id)?, Self::turn_start_on(&c, id)?))
    }
    pub(crate) fn accept_reply(&self, id: &str, request: &Continuation) -> Result<(Value, String)> {
        let mut db = self.0.lock().unwrap();
        let tx = db.transaction()?;
        let current = Self::task_on(&tx, id)?;
        anyhow::ensure!(
            Self::turn_start_on(&tx, id)? == Some(request.start)
                && current.session.native_session_id.as_ref() == Some(&request.thread)
                && current.session.next_config.is_none()
                && current.session.next_account.is_none()
                && super::config::Config::current(&current) == request.config
                && current.session.account == request.account,
            "Session changed while preparing reply"
        );
        let (_, agent_prompt, _, _) = Self::claim_on_with_references(
            &tx,
            id,
            Some(&request.prompt),
            false,
            &request.references,
            request.operation.as_deref(),
        )?;
        let start = tx.last_insert_rowid();
        let mut result = json!(Self::task_on(&tx, id)?);
        result["start"] = start.into();
        if let Some(key) = &request.operation {
            anyhow::ensure!(
                tx.execute(
                    "UPDATE peer_operations SET status=200,result=? WHERE id=? AND status IS NULL",
                    params![serde_json::to_vec(&result)?, key]
                )? == 1,
                "Reply already settled"
            );
        }
        tx.commit()?;
        Ok((result, agent_prompt))
    }

    pub fn claim(
        &self,
        id: &str,
        reply: Option<&str>,
        dispatch: bool,
    ) -> Result<(String, String, String, Option<String>)> {
        self.claim_with_references(id, reply, dispatch, &[], None)
    }
    pub fn claim_with_references(
        &self,
        id: &str,
        reply: Option<&str>,
        dispatch: bool,
        references: &[super::references::MessageReference],
        operation: Option<&str>,
    ) -> Result<(String, String, String, Option<String>)> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        let work = Self::claim_on_with_references(&tx, id, reply, dispatch, references, operation)?;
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
    pub(crate) fn ensure_runnable(tx: &Connection, id: &str) -> Result<()> {
        if let Some(topic) = tx.query_row("SELECT o.id FROM topics o JOIN visible_tasks t ON o.id=t.topic_id WHERE t.id=? AND o.archived_at IS NOT NULL",[id],|r|r.get::<_,String>(0)).optional()? {
            anyhow::bail!("Topic archived. Restore with cala topic restore {topic}");
        }
        anyhow::ensure!(
            !tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM inactive_racers WHERE id=?)",
                [id],
                |r| r.get::<_, bool>(0)
            )?,
            "This race entry is read-only"
        );
        Ok(())
    }
    pub(crate) fn needs_first_start(tx: &Connection, id: &str) -> Result<bool> {
        let unbound: bool = tx.query_row(
            "SELECT provider_id IS NULL FROM sessions WHERE task_id=?",
            [id],
            |r| r.get(0),
        )?;
        Ok(unbound && Self::last_clear(tx, id, i64::MAX)? == 0)
    }

    pub(crate) fn claim_on(
        tx: &rusqlite::Transaction<'_>,
        id: &str,
        reply: Option<&str>,
        dispatch: bool,
    ) -> Result<super::handoff::Work> {
        Self::claim_on_with_references(tx, id, reply, dispatch, &[], None)
    }
    pub(crate) fn claim_on_with_references(
        tx: &rusqlite::Transaction<'_>,
        id: &str,
        reply: Option<&str>,
        dispatch: bool,
        references: &[super::references::MessageReference],
        operation: Option<&str>,
    ) -> Result<super::handoff::Work> {
        Self::ensure_runnable(tx, id)?;
        super::compact::ensure_idle(tx, id)?;
        let (workdir,prompt,status,provider,stored_refs): (String,String,String,Option<String>,Option<String>) = tx.query_row("SELECT p.workdir,COALESCE((SELECT prompt FROM session_switches WHERE task_id=t.id AND state IN ('prepared','injected') LIMIT 1),t.prompt),t.status,s.provider_id,t.initial_references FROM visible_tasks t JOIN topics o ON o.id=t.topic_id JOIN projects p ON p.id=o.project_id JOIN sessions s ON s.task_id=t.id WHERE t.id=?1", [id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?;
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
        // A stop before session.ready leaves no native thread carrying the original goal.
        let cleared = provider.is_none() && Self::last_clear(tx, id, i64::MAX)? > 0;
        let first_reply = reply
            .filter(|_| {
                !dispatch
                    && matches!(status.as_str(), "queued" | "interrupted")
                    && provider.is_none()
                    && !cleared
            })
            .map(|message| {
                if prompt.trim().is_empty() {
                    message.to_owned()
                } else if message.trim().is_empty() {
                    prompt.clone()
                } else {
                    format!("{prompt}\n\n{message}")
                }
            });
        let continuing = provider.is_some() || cleared;
        let resume = reply.is_some() && first_reply.is_none() && (!dispatch || continuing);
        super::validate_start(&status, resume, continuing)?;
        let effective_refs: Vec<super::references::MessageReference> = if !references.is_empty() {
            references.to_vec()
        } else if reply.is_none() {
            stored_refs
                .as_deref()
                .and_then(|raw| serde_json::from_str(raw).ok())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let (access, provider) = Self::apply_next_config(tx, id)?;
        tx.execute(
            "UPDATE tasks SET status='running',reply_review=NULL,unread_event=NULL WHERE id=?1",
            [id],
        )?;
        let user_prompt = reply.unwrap_or(&prompt);
        let mut started_payload = json!({"prompt":user_prompt,"resumed":provider.is_some()});
        if let Some(key) = operation {
            // A client can see this event before the HTTP receipt.
            started_payload["operation_id"] = key.into();
        }
        if let Some(input) = &first_reply {
            // Keep the displayed reply separate from the full input needed on restart.
            started_payload["input"] = json!(input);
        }
        if !effective_refs.is_empty() {
            started_payload["references"] = serde_json::to_value(&effective_refs)?;
        }
        tx.execute(
            "INSERT INTO events(task_id,kind,payload) VALUES (?1,'started',?2)",
            params![id, started_payload.to_string()],
        )?;
        let raw_agent_prompt = first_reply.unwrap_or_else(|| user_prompt.to_owned());
        let agent_prompt =
            super::references::format_for_agent(&effective_refs, &raw_agent_prompt, |src| {
                Self::task_exists_on(tx, src)
            });
        Ok((workdir, agent_prompt, access, provider))
    }
    pub fn finish(&self, id: &str, status: &str, payload: Value) -> Result<()> {
        self.finish_with_frame(id, status, payload, None)
            .map(|_| ())
    }

    // The provider's last usage report, terminal status and daily ledger
    // must be observed together, even if the host exits during the commit.
    pub fn finish_with_frame(
        &self,
        id: &str,
        status: &str,
        payload: Value,
        frame: Option<&Value>,
    ) -> Result<Option<crate::api::bot::reply_review::Review>> {
        let frame = frame.map(Value::to_string);
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        let review = if status == "completed" && frame.is_some() {
            crate::api::bot::reply_review::prepare(&tx, id, &payload)?
        } else {
            None
        };
        let dispatch = Self::finish_on(&tx, id, status, &payload, frame.as_deref())?;
        tx.commit()?;
        if dispatch || status == "completed" {
            self.1.notify_one();
        }
        Ok(review)
    }
    pub(super) fn finish_on(
        tx: &rusqlite::Transaction<'_>,
        id: &str,
        status: &str,
        payload: &Value,
        frame: Option<&str>,
    ) -> Result<bool> {
        let changed = tx.execute(
            "UPDATE tasks SET status=?1 WHERE id=?2 AND status IN ('running','waiting_for_approval','needs_input')",
            params![status, id],
        )?;
        if changed == 0 {
            return Ok(false);
        }
        if let Some(frame) = frame {
            tx.execute(
                "INSERT INTO events(task_id,kind,payload) VALUES (?,'agent.frame',?)",
                params![id, frame],
            )?;
        }
        tx.execute(
            "INSERT INTO events(task_id,kind,payload) VALUES (?1,?2,?3)",
            params![id, status, payload.to_string()],
        )?;
        if status == "completed" {
            tx.execute(
                "UPDATE tasks SET unread_event=? WHERE id=?",
                params![tx.last_insert_rowid(), id],
            )?;
        }
        crate::queries::cards::history::close(tx, id)?;
        tx.execute("UPDATE requests SET status='expired' WHERE task_id=?1 AND status IN ('pending','answering')", [id])?;
        Self::settle_assignment(tx, id, status, payload)
    }

    pub(crate) fn settle_assignment(
        tx: &rusqlite::Transaction<'_>,
        id: &str,
        status: &str,
        payload: &Value,
    ) -> Result<bool> {
        let settled = tx.execute(
            "UPDATE delegations SET state=?2,result=?3 WHERE task_id=?1 AND state='running'",
            params![id, status, payload.to_string()],
        )?;
        Ok(settled > 0)
    }

    pub(crate) fn recover(&self) -> Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        super::compact::recover(&tx)?;
        tx.execute("UPDATE tasks SET reply_review=json_set(reply_review,'$.kind','unknown') WHERE reply_review->>'$.kind'='checking'", [])?;
        // Resolve ambiguous, in-flight writes before recomputing any waiting
        // states. Only the sparse set of open requests can need recovery.
        let stale = {
            let mut stmt = tx.prepare(
                "SELECT id,task_id,method,params,status='answering' FROM requests
                 WHERE status IN ('pending','answering') ORDER BY status, rowid",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, bool>(4)?,
                ))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        for (id, task, method, fields, answering) in stale {
            if answering {
                // The old CLI may have received this write. Never replay it.
                tx.execute("UPDATE requests SET status='expired' WHERE id=?", [&id])?;
                tx.execute(
                    "INSERT INTO events(task_id,kind,payload) VALUES(?,'request.expired',json_object('id',?))",
                    params![task, id],
                )?;
                continue;
            }
            // Keep blocking questions unless they require a live CLI.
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
                AND NOT EXISTS (SELECT 1 FROM requests WHERE task_id=tasks.id AND status IN ('pending','answering'))")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        for id in orphaned {
            Self::finish_on(
                &tx,
                &id,
                "interrupted",
                &json!({"reason":"No outstanding request; previous delivery unknown"}),
                None,
            )?;
        }
        tx.execute(
            "UPDATE session_switches SET state='interrupted' WHERE state='pending'",
            [],
        )?;
        let active = tx
            .prepare("SELECT task_id FROM sessions WHERE active_turn_id IS NOT NULL")?
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for task in active {
            crate::queries::cards::history::close(&tx, &task)?;
        }
        tx.commit()?;
        Ok(())
    }
}

pub(crate) struct NewTask<'a> {
    pub inherit_model: bool,
    pub provider_id: Option<&'a str>,
    pub topic: &'a str,
    pub title: &'a str,
    pub prompt: &'a str,
    pub permission_mode: &'a str,
    pub agent: &'a str,
    pub model: Option<&'a str>,
    pub reasoning_effort: Option<&'a str>,
    pub service_tier: Option<&'a str>,
    pub context_window: Option<u64>,
    pub worktree: Option<&'a std::path::Path>,
}
impl NewTask<'_> {
    pub fn insert_session(
        &self,
        tx: &rusqlite::Transaction<'_>,
        team: Option<&SessionChoice>,
    ) -> Result<String> {
        let Some(choice) = team else {
            return self.insert(tx);
        };
        let project;
        let commander = if let Some(commander) = &choice.commander {
            commander
        } else {
            project = tx
                .query_row(
                    "SELECT o.provider,o.model,o.reasoning_effort,o.service_tier FROM project_orchestrators o
                 JOIN topics t ON t.project_id=o.project_id WHERE t.id=?",
                    [self.topic],
                    |r| {
                        Ok(super::agent_choice::AgentChoice {
                            agent: Some(r.get(0)?),
                            model: r.get::<_, Option<String>>(1)?.map(Some),
                            reasoning_effort:r.get(2)?,
                            service_tier:r.get(3)?,
                            permission_mode: choice.commander_permission_mode.clone(),
                            ..Default::default()
                        })
                    },
                )
                .context("Configure a Project orchestrator before running this Topic")?;
            &project
        };
        commander
            .spec(
                &(self.agent.into(), None),
                self.topic,
                self.title,
                self.prompt,
                self.worktree,
            )?
            .insert_team(tx, self)
    }

    pub fn insert_team(
        &self,
        tx: &rusqlite::Transaction<'_>,
        worker: &NewTask<'_>,
    ) -> Result<String> {
        let task = self.insert(tx)?;
        let (connection, model, effort, tier) = worker.resolved(tx)?;
        tx.execute(
            "INSERT INTO orchestration_roots(task_id,provider,model,permission_mode,connection_id,reasoning_effort,service_tier,context_window) VALUES(?,?,?,?,?,?,?,?)",
            params![task, worker.agent, model, worker.permission_mode, connection, effort, tier,worker.context_window],
        )?;
        Ok(task)
    }

    pub fn resolved(&self, tx: &Connection) -> Result<crate::model_providers::ResolvedChoice> {
        super::config::validate_window(self.agent, self.context_window)?;
        let (default_connection, default_model, default_effort, default_tier) =
            crate::model_providers::default_choice(tx, self.topic, self.agent)?;
        let connection = self.provider_id.unwrap_or(&default_connection);
        crate::model_providers::validate(tx, connection, self.agent)?;
        let inherit = self.inherit_model && connection == default_connection;
        let model = self.model.or(default_model.as_deref().filter(|_| inherit));
        let effort = self.reasoning_effort.or(default_effort
            .as_deref()
            .filter(|_| inherit && model == default_model.as_deref()));
        let tier = self.service_tier.or(default_tier
            .as_deref()
            .filter(|_| inherit && model == default_model.as_deref()));

        Ok((
            connection.to_owned(),
            model.map(str::to_owned),
            effort.map(str::to_owned),
            tier.map(str::to_owned),
        ))
    }
    pub fn insert(&self, tx: &rusqlite::Transaction<'_>) -> Result<String> {
        let id = Uuid::new_v4().to_string();
        let (connection, model, effort, tier) = self.resolved(tx)?;
        tx.execute(
            "INSERT INTO tasks(id,topic_id,title,prompt,status,permission_mode) VALUES (?1,?2,?3,?4,'queued',?5)",
            params![
                id,
                self.topic,
                self.title,
                self.prompt,
                self.permission_mode
            ],
        )?;
        tx.execute(
            "INSERT INTO sessions(id,task_id,provider_id,provider_name,connection_id) VALUES (?1,?2,NULL,?3,?4)",
            params![Uuid::new_v4().to_string(), id, self.agent,crate::model_providers::stored_connection(&connection, self.agent)],
        )?;
        tx.execute(
            "INSERT INTO task_execution(task_id,model,worktree,reasoning_effort,service_tier,context_window) VALUES (?1,?2,?3,?4,?5,?6)",
            params![id, model, self.worktree.map(|p| p.to_string_lossy()),effort,tier,self.context_window],
        )?;
        if let Some(account) = crate::model_providers::account(&connection) {
            if self.provider_id.is_some() {
                tx.execute(
                    "UPDATE task_accounts SET auto_switch=0 WHERE task_id=?",
                    [&id],
                )?;
            }
            tx.execute(
                "UPDATE task_accounts SET account=? WHERE task_id=?",
                params![account, id],
            )?;
        }
        if let Some(source) = crate::model_providers::pool_source(&connection) {
            tx.execute("UPDATE task_accounts SET account=(SELECT id FROM subscription_accounts WHERE source=?1 ORDER BY priority,id LIMIT 1),auto_switch=(SELECT auto_switch FROM source_policies WHERE id=?1) WHERE task_id=?2",params![source,id])?;
        }
        Ok(id)
    }
}
