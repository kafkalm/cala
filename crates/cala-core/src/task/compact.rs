//! Manual compaction is a maintenance operation on an idle native conversation.
use crate::task::repository::Repository;
use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

fn latest(c: &Connection, id: &str) -> Result<Value> {
    let raw: Option<String> = c.query_row(
        "SELECT payload FROM events WHERE task_id=? AND kind='session.compact' ORDER BY id DESC LIMIT 1",
        [id], |r| r.get(0)
    ).optional()?;
    Ok(raw
        .map(|s| serde_json::from_str(&s))
        .transpose()?
        .unwrap_or(Value::Null))
}

pub(crate) fn ensure_idle(c: &Connection, id: &str) -> Result<()> {
    anyhow::ensure!(
        latest(c, id)?["status"] != "running",
        "Session compaction in progress"
    );
    Ok(())
}

pub(crate) fn record(c: &Connection, id: &str, operation: &Value) -> Result<()> {
    c.execute(
        "INSERT INTO events(task_id,kind,payload) VALUES(?,'session.compact',?)",
        params![id, operation.to_string()],
    )?;
    Ok(())
}

// session_ready_by_task makes this a single indexed lookup. A Core restart
// still requires a normal turn before a manual compaction can be requested.
pub(crate) fn can_resume(c: &Connection, id: &str, startup: i64) -> Result<bool> {
    Ok(c.query_row(
        "SELECT e.payload->>'$.capabilities.resume'='supported'
                AND e.payload->>'$.thread_id'=s.provider_id
                AND e.payload->>'$.agent'=s.provider_name
         FROM events e JOIN sessions s ON s.task_id=e.task_id
         WHERE e.task_id=? AND e.kind='session.ready' AND e.id>?
         ORDER BY e.id DESC LIMIT 1",
        params![id, startup],
        |r| r.get::<_, Option<bool>>(0),
    )
    .optional()?
    .flatten()
    .unwrap_or(false))
}

pub(crate) fn view(c: &Connection, id: &str, live: bool) -> Result<Value> {
    let task = Repository::task_on(c, id)?;
    let last = latest(c, id)?;
    let kind = crate::agents::AgentKind::parse(&task.session.agent).ok();
    let supported = kind.is_some() && (kind.is_some_and(|agent|agent.native_compact()) || c.query_row(
        "SELECT CASE WHEN kind='session.ready' THEN payload->>'$.capabilities.manual_compact'
         ELSE EXISTS(SELECT 1 FROM json_each(payload,'$.params.event.params.update.availableCommands') WHERE value->>'$.name'='compact') END
         FROM metric_events WHERE task_id=?1 AND (
           (kind='session.ready' AND payload->>'$.thread_id'=?2 AND payload->>'$.agent'=?3) OR
           (kind='agent.frame' AND payload->>'$.method'='acp/event' AND payload->>'$.params.threadId'=?2
             AND payload->>'$.params.event.method'='session/update' AND payload->>'$.params.event.params.update.sessionUpdate'='available_commands_update'))
         ORDER BY id DESC LIMIT 1", params![id,task.session.native_session_id,task.session.agent], |r|r.get::<_,Option<bool>>(0),
    ).optional()?.flatten().unwrap_or(false));
    let reason = if !supported {
        Some("unsupported")
    } else if last["status"] == "running" {
        Some("compacting")
    } else if matches!(task.status.as_str(), "needs_input" | "waiting_for_approval") {
        Some("waiting_for_user")
    } else if task.status == "running" {
        Some("running")
    } else if task.session.native_session_id.is_none() {
        Some("no_session")
    } else if !live {
        Some("session_offline")
    } else if c.query_row(
        "SELECT EXISTS(SELECT 1 FROM session_switches WHERE task_id=? AND state='pending')",
        [id],
        |r| r.get::<_, bool>(0),
    )? {
        Some("switch_pending")
    } else {
        None
    };
    Ok(
        json!({"supported":supported,"can_compact":reason.is_none(),"reason":reason,"operation":last}),
    )
}

pub(crate) fn fail_pending(c: &Connection, id: &str, error: &str) -> Result<()> {
    let mut op = latest(c, id)?;
    if op["status"] == "running" {
        op["status"] = json!("failed");
        op["error"] = json!(error);
        record(c, id, &op)?;
    }
    Ok(())
}

pub(crate) fn recover(c: &Connection) -> Result<()> {
    c.execute("INSERT INTO events(task_id,kind,payload)
        SELECT task_id,'session.compact',json_set(payload,'$.status','failed','$.error','Core restarted before completion was confirmed')
        FROM events WHERE id IN (SELECT max(id) FROM events WHERE kind='session.compact' GROUP BY task_id)
        AND payload->>'$.status'='running'",[])?;
    Ok(())
}
