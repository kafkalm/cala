use super::repository::Repository;
use crate::agents::AgentKind;
use anyhow::{ensure, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Switch {
    pub request_id: String,
    pub agent: String,
    pub provider_id: Option<String>,
    pub model: Option<String>,
    pub prompt: Option<String>,
}

pub(crate) type Work = (String, String, String, Option<String>);

impl Repository<'_> {
    pub fn switch_status(&self, id: &str, request_id: &str) -> rusqlite::Result<Option<Value>> {
        self.0.lock().unwrap().query_row(
            "SELECT provider,state FROM session_switches WHERE task_id=? AND request_id=?",
            params![id,request_id],
            |r| Ok(json!({"task_id":id,"request_id":request_id,"agent":r.get::<_,String>(0)?,"status":r.get::<_,String>(1)?})),
        ).optional()
    }

    // Called under the runtime registry lock, before enqueueing any control.
    pub fn reserve_switch(&self, id: &str, change: &Switch) -> Result<bool> {
        let c = self.0.lock().unwrap();
        if let Some((provider, model, prompt,provider_id)) = c.query_row(
            "SELECT provider,model,prompt,model_provider_id FROM session_switches WHERE task_id=? AND request_id=?",
            params![id,change.request_id], |r| Ok((r.get::<_,String>(0)?,r.get::<_,Option<String>>(1)?,r.get::<_,Option<String>>(2)?,r.get::<_,Option<String>>(3)?))
        ).optional()? {
            ensure!((provider,model,prompt,provider_id)==(change.agent.clone(),change.model.clone(),change.prompt.clone(),change.provider_id.clone()), "request_id already used for a different switch");
            return Ok(false);
        }
        super::compact::ensure_idle(&c, id)?;
        let task = Self::task_on(&c, id)?;
        if let Some(id) = &change.provider_id {
            crate::model_providers::validate(&c, id, &change.agent)?;
        }
        let account = change
            .provider_id
            .as_deref()
            .and_then(crate::model_providers::account);
        let quota_resume:bool=c.query_row("SELECT EXISTS(SELECT 1 FROM quota_wait WHERE task_id=?1 AND account=?2 AND resets_at<=unixepoch() AND ?3='quota-reset-'||resets_at||'-'||task_id)",params![id,account,change.request_id],|r|r.get(0))?;
        ensure!(
            quota_resume
                || change
                    .model
                    .as_ref()
                    .is_some_and(|m| Some(m) != task.session.model.as_ref())
                || task.session.agent != change.agent
                || change
                    .provider_id
                    .as_ref()
                    .is_some_and(|p| Some(p) != task.session.provider_id.as_ref()),
            "Agent is already selected"
        );
        ensure!(
            !c.query_row(
                "SELECT EXISTS(SELECT 1 FROM delegations WHERE task_id=? AND state='pending')",
                [id],
                |r| r.get::<_, bool>(0)
            )?,
            "Assignment is awaiting dispatch"
        );
        c.execute(
            "INSERT INTO session_switches(task_id,request_id,provider,model,prompt,state,account,model_provider_id) VALUES(?,?,?,?,?,'pending',?,?)",
            params![
                id,
                change.request_id,
                change.agent,
                change.model,
                change.prompt,account,change.provider_id
            ],
        )?;
        Ok(true)
    }

    pub fn apply_switch(&self, id: &str, change: &Switch) -> Result<Work> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        let task = Self::task_on(&tx, id)?;
        let cwd = tx.query_row(
            "SELECT p.workdir FROM projects p JOIN topics t ON t.project_id=p.id WHERE t.id=?",
            [&task.topic_id],
            |r| r.get(0),
        )?;
        let access = if change.agent == task.session.agent {
            &task.permission_mode
        } else {
            AgentKind::parse(&change.agent)?.default_mode()
        };
        let prompt=change.prompt.as_deref().unwrap_or("Continue the original task from the recorded progress. Verify any interrupted operation before repeating it.");
        tx.execute(
            "UPDATE session_switches SET state='superseded' WHERE task_id=? AND state IN ('prepared','injected')",
            [id],
        )?;
        ensure!(tx.execute("UPDATE session_switches SET state='prepared' WHERE task_id=? AND request_id=? AND state='pending'",params![id,change.request_id])?==1,"Switch is no longer pending");
        let (mut id_for_turn, model, mut effort) = match &change.provider_id {
            Some(id) => (id.clone(), change.model.clone(), None),
            None if change.agent == task.session.agent => (
                task.session
                    .provider_id
                    .clone()
                    .unwrap_or_else(|| format!("native-{}", change.agent)),
                change.model.clone(),
                None,
            ),
            None => {
                let (id, m, e) = crate::model_providers::switch_choice(
                    &tx,
                    &task.topic_id,
                    &task.session.agent,
                    &change.agent,
                    task.session.provider_id.as_deref(),
                    task.session.model.as_deref(),
                )?;
                if let Some(selected) = &change.model {
                    (id, Some(selected.clone()), None)
                } else {
                    (id, m, e)
                }
            }
        };
        let account = crate::model_providers::account(&id_for_turn).map(str::to_owned);
        if change.request_id.starts_with("account-fallback-")
            || change.request_id.starts_with("quota-reset-")
        {
            effort = task.session.reasoning_effort.clone();
            if let Some(pool) =
                task.session.provider_id.as_deref().filter(|id| {
                    account.is_some() && crate::model_providers::pool_source(id).is_some()
                })
            {
                id_for_turn = pool.into();
            }
        }
        if let Some(account) = &account {
            tx.execute(
                "UPDATE task_accounts SET account=?,next_account=NULL WHERE task_id=?",
                params![account, id],
            )?;
        }
        if let Some(source) = crate::model_providers::pool_source(&id_for_turn)
            .filter(|_| task.session.provider_id.as_deref() != Some(&id_for_turn))
        {
            tx.execute("UPDATE task_accounts SET account=(SELECT id FROM subscription_accounts WHERE source=?1 ORDER BY priority,id LIMIT 1),auto_switch=(SELECT auto_switch FROM source_policies WHERE id=?1) WHERE task_id=?2",params![source,id])?;
        } else if account.is_some()
            && crate::model_providers::pool_source(&id_for_turn).is_none()
            && task
                .session
                .provider_id
                .as_deref()
                .is_some_and(|id| crate::model_providers::pool_source(id).is_some())
        {
            Self::set_auto_switch(&tx, id, false)?;
        }
        crate::queries::cards::history::close(&tx, id)?;
        tx.execute("UPDATE sessions SET connection_id=?3, next_config=NULL,effective_config=NULL,provider_name=?1,provider_id=NULL WHERE task_id=?2",params![change.agent,id,crate::model_providers::stored_connection(&id_for_turn, &change.agent)])?;
        tx.execute("INSERT INTO task_execution(task_id,model,reasoning_effort) VALUES(?,?,?) ON CONFLICT(task_id) DO UPDATE SET model=excluded.model,reasoning_effort=excluded.reasoning_effort",params![id,model,effort])?;
        tx.execute(
            "UPDATE tasks SET permission_mode=?,status='running',reply_review=NULL,unread_event=NULL WHERE id=?",
            params![access, id],
        )?;
        tx.execute("INSERT INTO events(task_id,kind,payload) SELECT task_id,'request.expired',json_object('id',id,'reason','Agent switched') FROM requests WHERE task_id=? AND status IN ('pending','answering')",[id])?;
        tx.execute("UPDATE requests SET status='expired' WHERE task_id=? AND status IN ('pending','answering')",[id])?;
        let event = json!({"request_id":change.request_id,"session_id":task.session.id,"from":task.session.agent,"from_account":task.session.account,"to_provider_id":id_for_turn,"to_account":account,"from_thread_id":task.session.native_session_id,"from_turn_id":task.session.active_turn_id,"to":change.agent,"model":model,"prompt":change.prompt});
        tx.execute(
            "INSERT INTO events(task_id,kind,payload) VALUES(?,'session.agent_switched',?)",
            params![id, event.to_string()],
        )?;
        tx.commit()?;
        Ok((cwd, prompt.into(), access.into(), None))
    }

    pub fn abort_pending_switch(&self, id: &str) -> Result<()> {
        self.0.lock().unwrap().execute(
            "UPDATE session_switches SET state='interrupted' WHERE task_id=? AND state='pending'",
            [id],
        )?;
        Ok(())
    }
    pub fn history_injected(&self, id: &str) -> Result<()> {
        self.0.lock().unwrap().execute(
            "UPDATE session_switches SET state='injected' WHERE task_id=? AND state='prepared'",
            [id],
        )?;
        Ok(())
    }
    pub fn handoff(&self, id: &str) -> Result<Option<Vec<Value>>> {
        let c = self.0.lock().unwrap();
        let switch:Option<i64>=c.query_row("SELECT e.id FROM events e JOIN session_switches s ON s.task_id=e.task_id AND s.request_id=json_extract(e.payload,'$.request_id') WHERE e.task_id=? AND e.kind='session.agent_switched' AND s.state='prepared' ORDER BY e.id DESC LIMIT 1",[id],|r|r.get(0)).optional()?;
        let Some(before) = switch else {
            return Ok(None);
        };
        Self::context_before(&c, id, before).map(Some)
    }

    pub(crate) fn side_context(&self, id: &str) -> Result<Vec<Value>> {
        Self::context_before(&self.0.lock().unwrap(), id, i64::MAX)
    }

    fn context_before(c: &Connection, id: &str, before: i64) -> Result<Vec<Value>> {
        let goal: String =
            c.query_row("SELECT prompt FROM tasks WHERE id=?", [id], |r| r.get(0))?;
        let mut q = c.prepare(&format!("{HISTORY} AND id<?2 ORDER BY id DESC"))?;
        let mut rows = q.query(params![id, before])?;
        let mut selected = Vec::new();
        let mut end = goal.len().min(48_000);
        while !goal.is_char_boundary(end) {
            end -= 1;
        }
        let goal_excerpt = &goal[..end];
        let mut remaining = 64_000 - goal_excerpt.len();
        while remaining > 0 {
            let Some(row) = rows.next()? else { break };
            let Some(record) = entry(row)? else { continue };
            if record["role"] == "user" && record["text"] == goal {
                continue;
            }
            let size = record.to_string().len() + 1;
            if size <= remaining {
                selected.push(record);
                remaining -= size;
            } else if remaining > 200 {
                let excerpt: String = record["text"]
                    .as_str()
                    .unwrap_or("")
                    .chars()
                    .take((remaining - 200) / 8)
                    .collect();
                selected.push(json!({"event_id":record["event_id"],"role":record["role"],"text":excerpt,"truncated":true}));
                break;
            } else {
                break;
            }
        }
        selected.push(json!({"role":"user","text":goal_excerpt}));
        selected.reverse();
        Ok(selected)
    }
    pub fn history(&self, id: &str, after: i64, limit: usize) -> Result<Value> {
        let c = self.0.lock().unwrap();
        Self::task_on(&c, id)?;
        history_page(&c, id, after, limit)
    }
}

const HISTORY:&str="SELECT id,kind,payload,
    (SELECT json_extract(ready.payload,'$.agent') FROM events ready
     WHERE ready.task_id=e.task_id AND ready.kind='session.ready' AND ready.id<=e.id ORDER BY ready.id DESC LIMIT 1)
    FROM events e WHERE task_id=?1 AND (kind IN ('started','message.steered','session.external','session.agent_switched','task.delegated','request.pending','request.expired','request.answered','failed','interrupted') OR (kind='agent.frame' AND json_extract(payload,'$.method') IN ('item/completed','item/agentMessage/delta','claude/event','acp/event')))";

fn entry(row: &rusqlite::Row<'_>) -> Result<Option<Value>> {
    let id: i64 = row.get(0)?;
    let kind: String = row.get(1)?;
    let payload: Value = serde_json::from_str(&row.get::<_, String>(2)?)?;
    let (role, text) = match kind.as_str() {
        "started" | "message.steered" => {
            ("user", payload["prompt"].as_str().unwrap_or("").to_owned())
        }
        "session.external" => (
            payload["role"].as_str().unwrap_or("assistant"),
            payload["text"].as_str().unwrap_or_default().to_owned(),
        ),
        "session.agent_switched" => ("handoff", payload.to_string()),
        "agent.frame" => {
            let Some(item) = crate::agents::history_item(&payload) else {
                return Ok(None);
            };
            item
        }
        "request.pending" => (
            "activity",
            format!(
                "Awaiting {} (request {})",
                payload["interaction"]["kind"], payload["id"]
            ),
        ),
        "failed" | "interrupted" => (
            "activity",
            format!(
                "{}: {}",
                kind,
                payload["error"]
                    .as_str()
                    .or(payload["reason"].as_str())
                    .unwrap_or("")
            ),
        ),
        _ => ("activity", payload.to_string()),
    };
    let provider: Option<String> = row.get(3)?;
    Ok((!text.is_empty()).then(|| json!({"event_id":id,"role":role,"text":text,"agent":provider})))
}
fn history_page(c: &Connection, id: &str, after: i64, limit: usize) -> Result<Value> {
    ensure!(
        (1..=100).contains(&limit) && after >= 0,
        "Invalid history page"
    );
    let mut q = c.prepare(&format!("{HISTORY} AND id>?2 ORDER BY id"))?;
    let mut rows = q.query(params![id, after])?;
    let mut entries = Vec::new();
    let mut next = None;
    while let Some(row) = rows.next()? {
        if let Some(item) = entry(row)? {
            if entries.len() == limit {
                next = entries.last().and_then(|v: &Value| v["event_id"].as_i64());
                break;
            }
            entries.push(item);
        }
    }
    Ok(json!({"entries":entries,"next_after":next}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sqlite::Db;

    #[test]
    fn reply_after_early_interrupt_preserves_goal() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db");
        let db = Db::open(&path, dir.path()).unwrap();
        let topic = db.topics().topic("inspiration", "test").unwrap();
        let task = db
            .tasks()
            .task(&topic.id, "Fix", "Original goal", "ask_for_approval")
            .unwrap();
        let id = &task.id;
        db.tasks().claim(id, None, false).unwrap();
        db.tasks().finish(id, "interrupted", json!({})).unwrap();
        let (_, prompt, _, provider) = db.tasks().claim(id, Some("Use blue"), false).unwrap();
        assert_eq!(prompt, "Original goal\n\nUse blue");
        assert!(provider.is_none());
    }

    #[test]
    fn failed_launch_keeps_bounded_history_and_the_requested_retry_prompt() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db");
        let db = Db::open(&path, dir.path()).unwrap();
        let topic = db.topics().topic("inspiration", "test").unwrap();
        let task = db
            .tasks()
            .task(&topic.id, "Fix", "Original goal", "ask_for_approval")
            .unwrap();
        let id = &task.id;
        db.tasks().claim(id, None, false).unwrap();
        let output = "日志".repeat(25_000);
        db.tasks().event(id,"agent.frame",json!({"method":"item/completed","params":{"item":{"type":"commandExecution","aggregatedOutput":output}}})).unwrap();
        db.tasks()
            .event(
                id,
                "message.steered",
                json!({"prompt":"Keep this constraint"}),
            )
            .unwrap();
        let change = Switch {
            request_id: "first".into(),
            agent: "claude".into(),
            provider_id: None,
            model: None,
            prompt: Some("Review only".into()),
        };
        assert!(db.tasks().reserve_switch(id, &change).unwrap());
        db.tasks().apply_switch(id, &change).unwrap();
        db.tasks()
            .finish(id, "failed", json!({"error":"CLI unavailable"}))
            .unwrap();
        drop(db);
        let db = Db::open(&path, dir.path()).unwrap();
        let work = db.tasks().claim(id, None, false).unwrap();
        assert_eq!(work.1, "Review only");
        assert!(work.3.is_none());
        let history = db.tasks().handoff(id).unwrap().unwrap();
        assert_eq!(history.first().unwrap()["text"], task.prompt);
        assert_eq!(history.last().unwrap()["text"], "Keep this constraint");
        assert!(history.iter().any(|e| e["truncated"] == true));
        let page = db.tasks().history(id, 0, 10).unwrap();
        assert!(page["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["role"] == "tool" && e["text"].as_str().unwrap().contains(&output)));
    }
}
