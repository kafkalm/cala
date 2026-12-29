use super::{handoff::Work, repository::Repository};
use anyhow::{ensure, Context, Result};
use rusqlite::params;
use serde_json::{json, Value};

const RESUME: &str = "Resume the interrupted task after a Cala host restart. \
    The recovery messages are this turn's original request and subsequent updates in chronological order. \
    They may already appear in the conversation. Later corrections take precedence. \
    Check existing results and any in-flight operations first. Continue only unfinished work. \
    Do not repeat completed actions.";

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
        let intent: Option<(i64, String)> = conn
            .query_row(
                "SELECT id,coalesce(payload->>'$.input',payload->>'$.prompt',?2)
                 FROM metric_events WHERE task_id=?1
                 AND kind IN ('started','session.agent_switched') ORDER BY id DESC LIMIT 1",
                [id, super::handoff::SWITCH_PROMPT],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let (since, prompt) = intent.unwrap_or((0, goal));
        // A saved thread may belong to a previous turn. Only turn.started
        // acknowledges the provider accepted this particular start.
        let started: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM metric_events
             WHERE task_id=? AND id>? AND kind='turn.started')",
            params![id, since],
            |r| r.get(0),
        )?;
        if provider.is_none() || !started {
            return Ok(((cwd, prompt, access, provider), Value::Null));
        }
        // Steers are absent from metric_events. They are durable after RPC
        // acceptance, even if the agent hasn't echoed the user message yet.
        // A restart creates another native turn, not a new logical request.
        let mut messages = vec![prompt];
        let mut steers = conn.prepare(
            "SELECT payload->>'$.prompt' FROM events
             WHERE task_id=? AND id>? AND kind='message.steered' ORDER BY id",
        )?;
        for steer in steers.query_map(params![id, since], |r| r.get::<_, String>(0))? {
            messages.push(steer?);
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
            (cwd, RESUME.into(), access, provider),
            json!({"recovery":{"hostRestarted":true,"messages":messages,"responses":responses}}),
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
        let cancel = response["decision"] == "cancel"
            || response["action"] == "cancel"
            || response["cancelled"] == true;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{sqlite::Db, task::handoff::Switch};

    fn running(dir: &tempfile::TempDir) -> Result<(Db, String)> {
        let db = Db::open(&dir.path().join("db"), dir.path())?;
        let topic = db.topics().topic("inspiration", "test")?;
        let task = db
            .tasks()
            .task(&topic.id, "test", "original", "ask_for_approval")?;
        db.tasks().claim(&task.id, None, false)?;
        Ok((db, task.id))
    }

    #[test]
    fn recovery_distinguishes_pending_input_from_a_started_turn() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let (db, id) = running(&dir)?;
        let tasks = db.tasks();
        let (work, data) = tasks.recovery_work(&id)?;
        assert_eq!(work.1, "original");
        assert!(data.is_null());
        tasks.bind_native_session(&id, "thread")?;
        tasks.start_turn(&id, "thread", &json!({"id":"first"}), &json!({}))?;
        tasks.event(
            &id,
            "message.steered",
            json!({"prompt":"previous correction"}),
        )?;
        tasks.finish(&id, "completed", json!({}))?;
        tasks.claim(&id, Some("next"), false)?;
        let (work, data) = tasks.recovery_work(&id)?;
        assert_eq!(work.1, "next");
        assert!(data.is_null());
        tasks.start_turn(&id, "thread", &json!({"id":"second"}), &json!({}))?;
        let (work, data) = tasks.recovery_work(&id)?;
        assert_ne!(work.1, "next");
        assert_eq!(data["recovery"]["messages"], json!(["next"]));
        Ok(())
    }

    #[test]
    fn recovery_keeps_steers_across_native_turns_until_a_switch() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let (db, id) = running(&dir)?;
        let tasks = db.tasks();
        tasks.bind_native_session(&id, "thread")?;
        for turn in ["first", "second"] {
            tasks.start_turn(&id, "thread", &json!({"id":turn}), &json!({}))?;
            tasks.event(
                &id,
                "message.steered",
                json!({"turn_id":turn,"prompt":turn}),
            )?;
            tasks.recover()?;
        }
        let (work, data) = tasks.recovery_work(&id)?;
        assert_ne!(work.1, "original");
        assert_eq!(
            data["recovery"]["messages"],
            json!(["original", "first", "second"])
        );
        assert_eq!(tasks.recovery_work(&id)?.1, data);
        let switch = Switch {
            request_id: "switch".into(),
            agent: "claude".into(),
            provider_id: None,
            model: None,
            prompt: None,
        };
        assert!(tasks.reserve_switch(&id, &switch)?);
        let pending = tasks.apply_switch(&id, &switch)?;
        assert_eq!(tasks.recovery_work(&id)?.0, pending);
        tasks.bind_native_session(&id, "new")?;
        tasks.start_turn(&id, "new", &json!({"id":"third"}), &json!({}))?;
        assert_eq!(
            tasks.recovery_work(&id)?.1["recovery"]["messages"],
            json!([pending.1])
        );
        Ok(())
    }

    #[test]
    fn recovery_keeps_answers_scoped_and_private_input_redacted() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let (db, id) = running(&dir)?;
        let tasks = db.tasks();
        tasks.bind_native_session(&id, "thread")?;
        tasks.start_turn(&id, "thread", &json!({"id":"first"}), &json!({}))?;
        let method = "item/commandExecution/requestApproval";
        let fields = json!({"command":"echo ok"});
        let approval = tasks.add_request(&id, &json!(1), method, &fields)?;
        tasks.answering(&id, &approval, &json!({"decision":"accept"}))?;
        tasks.answered(&id, &approval, None)?;
        let secret = tasks.add_request(
            &id,
            &json!(2),
            "item/tool/requestUserInput",
            &json!({"questions":[{"id":"private","isSecret":true,"question":"private"}]}),
        )?;
        tasks.answering(&id, &secret, &json!({"redacted":true}))?;
        tasks.answered(&id, &secret, None)?;
        tasks.event(&id, "message.steered", json!({"prompt":"correction"}))?;
        tasks.recover()?;
        let (_, data) = tasks.recovery_work(&id)?;
        assert_eq!(
            data["recovery"]["responses"],
            json!([
                {"method":method,"params":fields,"answer":{"decision":"accept"}},
                {"redacted":true}
            ])
        );
        assert_eq!(
            data["recovery"]["messages"],
            json!(["original", "correction"])
        );
        tasks.finish(&id, "completed", json!({}))?;
        tasks.claim(&id, Some("fresh"), false)?;
        tasks.start_turn(&id, "thread", &json!({"id":"next"}), &json!({}))?;
        assert_eq!(
            tasks.recovery_work(&id)?.1["recovery"]["responses"],
            json!([])
        );
        Ok(())
    }
}
