use super::repository::Repository;
use crate::agents::AgentKind;
use crate::sqlite::Db;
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
pub(super) const SWITCH_PROMPT: &str = "Continue the original task from the recorded progress. Verify any interrupted operation before repeating it.";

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
        Self::ensure_runnable(&c, id)?;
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
        let prompt = change.prompt.as_deref().unwrap_or(SWITCH_PROMPT);
        tx.execute(
            "UPDATE session_switches SET state='superseded' WHERE task_id=? AND state IN ('prepared','injected')",
            [id],
        )?;
        ensure!(tx.execute("UPDATE session_switches SET state='prepared' WHERE task_id=? AND request_id=? AND state='pending'",params![id,change.request_id])?==1,"Switch is no longer pending");
        let (mut id_for_turn, model, mut effort, mut tier) = match &change.provider_id {
            Some(id) => (id.clone(), change.model.clone(), None, None),
            None if change.agent == task.session.agent => (
                task.session
                    .provider_id
                    .clone()
                    .unwrap_or_else(|| format!("native-{}", change.agent)),
                change.model.clone(),
                None,
                None,
            ),
            None => {
                let (id, m, e, speed) = crate::model_providers::switch_choice(
                    &tx,
                    &task.topic_id,
                    &task.session.agent,
                    &change.agent,
                    task.session.provider_id.as_deref(),
                    task.session.model.as_deref(),
                )?;
                if let Some(selected) = &change.model {
                    (id, Some(selected.clone()), None, None)
                } else {
                    (id, m, e, speed)
                }
            }
        };
        let account = crate::model_providers::account(&id_for_turn).map(str::to_owned);
        if change.request_id.starts_with("account-fallback-")
            || change.request_id.starts_with("quota-reset-")
        {
            effort = task.session.reasoning_effort.clone();
            tier = task.session.service_tier.clone();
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
        tx.execute("INSERT INTO task_execution(task_id,model,reasoning_effort,service_tier) VALUES(?,?,?,?) ON CONFLICT(task_id) DO UPDATE SET model=excluded.model,reasoning_effort=excluded.reasoning_effort,service_tier=excluded.service_tier,context_window=CASE WHEN ? THEN task_execution.context_window END",params![id,model,effort,tier,change.agent==task.session.agent])?;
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
    fn handoff(c: &Connection, id: &str) -> Result<Option<Vec<Value>>> {
        let switch:Option<i64>=c.query_row("SELECT e.id FROM events e JOIN session_switches s ON s.task_id=e.task_id AND s.request_id=json_extract(e.payload,'$.request_id') WHERE e.task_id=? AND e.kind='session.agent_switched' AND s.state='prepared' ORDER BY e.id DESC LIMIT 1",[id],|r|r.get(0)).optional()?;
        if let Some(before) = switch {
            return Self::context_before(c, id, before).map(Some);
        }
        let fresh_fork: bool = c.query_row(
            "SELECT EXISTS(SELECT 1 FROM session_forks f JOIN sessions s ON s.task_id=f.task
             WHERE f.task=?1 AND s.provider_id IS NULL AND NOT EXISTS(
               SELECT 1 FROM events WHERE task_id=?1 AND kind IN ('session.agent_switched','session.cleared')
             ))",
            [id],
            |r| r.get(0),
        )?;
        if !fresh_fork {
            return external_context(c, id, i64::MAX, true);
        }
        Self::inherited(c, id, i64::MAX, vec![]).map(Some)
    }

    fn context_before(c: &Connection, id: &str, before: i64) -> Result<Vec<Value>> {
        Self::inherited(c, id, before, Self::records(c, id, before)?)
    }

    fn records(c: &Connection, id: &str, before: i64) -> Result<Vec<Value>> {
        let boundary = Self::last_clear(c, id, before)?;
        // A single answer can produce thousands of frame events. Read the
        // actual questions and final replies independently of stream volume.
        let mut q = c.prepare(&format!(
            "{COLUMNS} AND id<?2 AND id>?3 AND kind IN ({MESSAGES},'completed') ORDER BY id"
        ))?;
        let mut rows = q.query(params![id, before, boundary])?;
        let mut history = Vec::new();
        let mut start = boundary;
        let mut complete = false;
        while let Some(row) = rows.next()? {
            let kind = row.get_ref(1)?.as_str()?;
            if matches!(kind, "started" | "session.agent_switched") {
                start = row.get(0)?;
                complete = false;
            }
            if let Some(record) = entry(row)? {
                if kind == "completed" {
                    complete = true;
                }
                history.push(record);
            }
        }
        // Only the latest turn needs execution evidence. If it was interrupted,
        // carry its last progress message even when only deltas were recorded.
        let mut q = c.prepare(&format!(
            "{COLUMNS} AND id>?2 AND id<?3 AND {FRAMES} ORDER BY id DESC"
        ))?;
        let mut rows = q.query(params![id, start, before])?;
        let mut tool = false;
        let mut deltas = Vec::new();
        while let Some(row) = rows.next()? {
            let Some(record) = entry(row)? else { continue };
            match record["role"].as_str() {
                Some("tool") if !tool => tool = true,
                Some("assistant_delta") if !complete => {
                    deltas.push(record);
                    continue;
                }
                Some("assistant") if !complete => complete = true,
                _ => continue,
            }
            history.push(record);
            if tool && (complete || !deltas.is_empty()) {
                break;
            }
        }
        if let Some(first) = deltas.last() {
            let text: String = deltas
                .iter()
                .rev()
                .filter_map(|r| r["text"].as_str())
                .collect();
            history.push(json!({"event_id":first["event_id"],"role":"assistant","text":text}));
        }
        history.sort_by_key(|r| r["event_id"].as_i64());
        if boundary > 0 {
            return Ok(history);
        }
        let goal: String =
            c.query_row("SELECT prompt FROM visible_tasks WHERE id=?", [id], |r| {
                r.get(0)
            })?;
        if !history
            .first()
            .is_some_and(|first| first["role"] == "user" && first["text"] == goal)
        {
            history.insert(0, json!({"role":"user","text":goal}));
        }
        Ok(history)
    }

    fn inherited(
        c: &Connection,
        id: &str,
        mut before: i64,
        mut history: Vec<Value>,
    ) -> Result<Vec<Value>> {
        // Walk nested forks without multiplying the history budget. Read each
        // ancestor through its own cutoff, including after a later agent switch.
        let mut cursor = id.to_owned();
        let mut reads = Vec::new();
        let mut layers = Vec::new();
        while let Some((parent, cutoff)) = c
            .query_row(
                "SELECT parent,cutoff FROM session_forks WHERE task=?",
                [&cursor],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
            )
            .optional()?
        {
            if Self::last_clear(c, &cursor, before)? > 0 {
                break;
            }
            before = cutoff + 1;
            let read = format!("cala task read {parent} --before {}", cutoff + 1);
            let mut layer = Self::records(c, &parent, cutoff + 1)?;
            for row in &mut layer {
                if row["role"] == "tool" {
                    row["read"] = read.clone().into();
                }
            }
            layers.push(layer);
            reads.push(format!("`{read} --limit 20`"));
            cursor = parent;
        }
        if let Some(mut origin) = external_context(c, &cursor, before, false)? {
            origin.extend(layers.into_iter().rev().flatten());
            origin.append(&mut history);
            return Ok(external_excerpt(origin));
        }
        if reads.is_empty() {
            return Ok(excerpt(history));
        }
        let mut rows: Vec<_> = layers.into_iter().rev().flatten().collect();
        rows.append(&mut history);
        let notice=format!("Forked session. Work in the current checkout. For original parent messages and tool results run {} and follow Next page.",reads.join(", then "));
        Ok(limit_history(rows, &notice, true))
    }

    // Side questions use a short preview. They never take over the session.
    pub(super) fn side_context(c: &Connection, id: &str) -> Result<Vec<Value>> {
        let boundary = Self::last_clear(c, id, i64::MAX)?;
        let goal: String = if boundary == 0 {
            c.query_row("SELECT prompt FROM visible_tasks WHERE id=?", [id], |r| {
                r.get(0)
            })?
        } else {
            String::new()
        };
        let mut q = c.prepare(&format!(
            "{COLUMNS} AND id>?2 AND (kind IN ({MESSAGES}) OR ({FRAMES})) ORDER BY id DESC"
        ))?;
        let mut rows = q.query(params![id, boundary])?;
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
        if !goal_excerpt.is_empty() {
            selected.push(json!({"role":"user","text":goal_excerpt}));
        }
        selected.reverse();
        Ok(selected)
    }

    // Restrict an old binding to its own conversation, including its opening prompt.
    fn history_preview(
        c: &Connection,
        project: &str,
        ready: i64,
        before: Option<i64>,
    ) -> Result<Value> {
        let task:String=c.query_row("SELECT e.task_id FROM events e JOIN visible_tasks t ON t.id=e.task_id JOIN topics o ON o.id=t.topic_id WHERE e.id=? AND e.kind='session.ready' AND o.project_id=?",params![ready,project],|r|r.get(0))?;
        let (from, until): (i64, Option<i64>) = c.query_row(
            "SELECT coalesce(max(id) FILTER (WHERE id<?2),0),min(id) FILTER (WHERE id>?2)
            FROM events WHERE task_id=?1 AND kind IN ('session.agent_switched','session.cleared')",
            params![task, ready],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let end = before.unwrap_or(i64::MAX).min(until.unwrap_or(i64::MAX));
        let mut query=c.prepare(&format!("{COLUMNS} AND id>?2 AND id<?3 AND kind IN ('started','completed','message.steered','session.external') ORDER BY id DESC LIMIT 41"))?;
        let mut rows = query.query(params![task, from, end])?;
        let mut items = Vec::new();
        let mut next = None;
        while let Some(row) = rows.next()? {
            if items.len() == 40 {
                next = items.last().and_then(|v: &Value| v["event_id"].as_i64());
                break;
            }
            if let Some(item) = entry(row)? {
                items.push(item)
            }
        }
        items.reverse();
        Ok(json!({"messages":items,"next":next.map(|n|n.to_string())}))
    }
}

impl Db {
    pub(crate) fn handoff(&self, id: &str) -> Result<Option<Vec<Value>>> {
        self.read_session(|c, _| Repository::handoff(c, id))
    }

    pub(crate) fn side_context(&self, id: &str) -> Result<Vec<Value>> {
        self.read_session(|c, _| Repository::side_context(c, id))
    }

    pub(crate) fn history_preview(
        &self,
        project: &str,
        ready: i64,
        before: Option<i64>,
    ) -> Result<Value> {
        self.read_session(|c, _| Repository::history_preview(c, project, ready, before))
    }

    pub(crate) fn read_history(
        &self,
        id: &str,
        after: i64,
        limit: usize,
        before: Option<i64>,
        turns: bool,
    ) -> Result<Value> {
        let start = std::time::Instant::now();
        let result = self.read_session(|c, _| {
            c.query_row("SELECT 1 FROM visible_tasks WHERE id=?", [id], |_| Ok(()))?;
            history_page(c, id, after, limit, before, turns)
        });
        let elapsed = start.elapsed();
        if elapsed.as_secs() >= 1 {
            eprintln!("Slow session history: task={id} after={after} before={before:?} limit={limit} elapsed={elapsed:?}");
        }
        result
    }
}

const HISTORY_CHARS: usize = 48_000;
const TOOL_CHARS: usize = 2_000;
const OMITTED: &str = "History excerpt. For original messages and tool results, run `cala task read --limit 20` and follow the Next page command.";

// These clients rebuild instructions on every process start. Restoring a
// native session restores its own turns, but not the copied conversation.
// Once switched, the switch's handoff already includes this prefix.
fn external_context(
    c: &Connection,
    id: &str,
    before: i64,
    direct: bool,
) -> Result<Option<Vec<Value>>> {
    let history = c.query_row(
        "SELECT payload->>'$.history' FROM events e WHERE task_id=?1 AND id<?2 AND kind='session.fork_source'
         AND NOT EXISTS(SELECT 1 FROM events WHERE task_id=?1 AND id<?2 AND id>e.id
            AND (kind='session.cleared' OR (?3 AND kind='session.agent_switched')))",
        params![id,before,direct], |r| r.get::<_,Option<String>>(0)
    ).optional()?.flatten();
    Ok(history.map(|v| serde_json::from_str(&v)).transpose()?)
}
const EXTERNAL_NOTICE: &str = "Earlier session excerpt. Only the user and assistant text is included. Work in the current checkout.";
pub(crate) fn external_excerpt(records: Vec<Value>) -> Vec<Value> {
    limit_history(records, EXTERNAL_NOTICE, false)
}
fn excerpt(records: Vec<Value>) -> Vec<Value> {
    limit_history(records, OMITTED, false)
}
fn limit_history(mut records: Vec<Value>, notice: &str, mut omitted: bool) -> Vec<Value> {
    // Preserve the original request and user corrections before spending the
    // rest on recent replies. Only reorder indices, not the conversation.
    let mut order: Vec<_> = (0..records.len()).rev().collect();
    order.sort_by_key(|&i| match records[i]["role"].as_str() {
        // On an external copy the selected answer must survive trimming.
        _ if i == 0 || (notice == EXTERNAL_NOTICE && i + 1 == records.len()) => 0,
        Some("user") => 1,
        Some("assistant") => 2,
        _ => 3,
    });
    let mut remaining = HISTORY_CHARS.saturating_sub(notice.len());
    let oversized = records
        .iter()
        .filter(|r| r["role"] == "user" || r["role"] == "assistant")
        .map(|r| r["text"].as_str().unwrap().chars().count())
        .sum::<usize>()
        > remaining;

    for i in order {
        let record = &mut records[i];
        let tool = record["role"] == "tool";
        let read = record.as_object_mut().unwrap().remove("read");
        let limit = if tool {
            remaining.min(TOOL_CHARS)
        } else if oversized {
            remaining.min(HISTORY_CHARS / 2)
        } else {
            remaining
        };
        let text = record["text"].as_str().unwrap();
        let size = text.chars().take(limit + 1).count();
        if size > limit {
            omitted = true;
            let marker = " …[omitted]… ";
            if limit < marker.chars().count() + 2 {
                *record = Value::Null;
                continue;
            }
            let keep = limit - marker.chars().count();
            let start = text.char_indices().nth(keep / 2).unwrap().0;
            let end = text
                .char_indices()
                .rev()
                .nth(keep - keep / 2 - 1)
                .unwrap()
                .0;
            record["text"] = format!("{}{marker}{}", &text[..start], &text[end..]).into();
            if tool {
                let event = record["event_id"].as_i64().unwrap();
                record["original"] = format!(
                    "{} --after {} --limit 1",
                    read.as_ref()
                        .and_then(Value::as_str)
                        .unwrap_or("cala task read"),
                    event - 1
                )
                .into();
            }
        }
        remaining -= size.min(limit);
    }
    records.retain(|r| !r.is_null());
    if omitted {
        records.push(json!({"role":"notice","text":notice}));
    }
    records
}

// A plan using the full task index here walks back through the same stream
// for every frame, even those that entry() later discards.
const COLUMNS: &str = "SELECT id,kind,payload,
    (SELECT json_extract(ready.payload,'$.agent') FROM events ready INDEXED BY session_ready_by_task
     WHERE ready.task_id=e.task_id AND ready.kind='session.ready' AND ready.id<=e.id ORDER BY ready.id DESC LIMIT 1)
    FROM expanded_events e WHERE task_id=?1";
const MESSAGES: &str = "'started','message.steered','session.external','session.agent_switched','task.delegated','request.pending','request.expired','request.answered','failed','interrupted'";
const FRAMES: &str = "kind='agent.frame' AND json_extract(stored,'$.method') IN ('item/completed','item/agentMessage/delta','claude/event','acp/event')";

fn entry(row: &rusqlite::Row<'_>) -> Result<Option<Value>> {
    let id: i64 = row.get(0)?;
    let kind: String = row.get(1)?;
    let payload: Value = serde_json::from_str(&row.get::<_, String>(2)?)?;
    let (role, text) = match kind.as_str() {
        "started" | "message.steered" => (
            "user",
            super::references::format_for_history(
                &payload,
                payload["prompt"].as_str().unwrap_or(""),
            ),
        ),
        "completed" => (
            "assistant",
            payload["summary"].as_str().unwrap_or_default().to_owned(),
        ),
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
fn history_page(
    c: &Connection,
    id: &str,
    after: i64,
    limit: usize,
    before: Option<i64>,
    turns: bool,
) -> Result<Value> {
    ensure!(
        (1..=100).contains(&limit) && after >= 0,
        "Invalid history page"
    );
    let kinds = if turns {
        "kind='completed'".to_owned()
    } else {
        format!("kind IN ({MESSAGES}) OR ({FRAMES})")
    };
    let mut q = c.prepare(&format!(
        "{COLUMNS} AND ({kinds}) AND id>?2 AND id<?3 ORDER BY id"
    ))?;
    let mut rows = q.query(params![id, after, before.unwrap_or(i64::MAX)])?;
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
    let mut page = json!({"entries":entries,"next_after":next});
    if turns {
        page["turns"] = true.into();
    }
    if let Some(end) = before {
        page["before"] = end.into()
    }
    Ok(page)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_lookup_stays_on_the_partial_index_with_skewed_statistics() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Db::open(&dir.path().join("db"), dir.path())?;
        let topic = db.topics().topic("inspiration", "test")?;
        let tasks = db.tasks();
        let create = || tasks.task(&topic.id, "Test", "Goal", "ask_for_approval");
        let id = create()?.id;
        // Concentrate ready events in one session. Without INDEXED BY, SQLite
        // 3.50.2 then estimates a cheaper lookup on the full history index.
        for _ in 0..100 {
            tasks.event(&id, "session.ready", json!({"agent":"claude"}))?;
        }
        for _ in 0..10 {
            tasks.event(&create()?.id, "started", json!({"prompt":"Goal"}))?;
        }
        let c = db.0.lock().unwrap();
        c.execute_batch("ANALYZE events")?;
        let plan = c
            .prepare(&format!("EXPLAIN QUERY PLAN {COLUMNS}"))?
            .query_map([id], |r| r.get::<_, String>(3))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert!(
            plan.iter()
                .any(|line| line.contains("session_ready_by_task")),
            "{plan:?}"
        );
        Ok(())
    }

    #[test]
    fn history_uses_the_last_ready_at_each_event_across_page_boundaries() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Db::open(&dir.path().join("db"), dir.path())?;
        let topic = db.topics().topic("inspiration", "test")?;
        let tasks = db.tasks();
        let id = tasks
            .task(&topic.id, "Test", "Goal", "ask_for_approval")?
            .id;
        let other = tasks.task(&topic.id, "Other", "Other", "ask_for_approval")?;
        let event = |kind, payload: Value| -> Result<i64> {
            tasks.event(&id, kind, payload)?;
            Ok(db.0.lock().unwrap().last_insert_rowid())
        };
        tasks.event(&other.id, "session.ready", json!({"agent":"pi"}))?;
        let first = event("started", json!({"prompt":"Goal"}))?;
        assert_eq!(
            db.read_history(&id, 0, 1, None, false)?["entries"][0]["agent"],
            Value::Null
        );
        event("session.ready", json!({"agent":"claude"}))?;
        let answer = event("session.external", json!({"text":"One"}))?;
        let switch = event("session.agent_switched", json!({"to":"codex"}))?;
        let ready = event("session.ready", json!({"agent":"codex"}))?;
        tasks.event(&other.id, "session.ready", json!({"agent":"pi"}))?;
        let last = event("session.external", json!({"text":"Two"}))?;
        let end = event("message.steered", json!({"prompt":"Later"}))?;

        let preview = db.history_preview("inspiration", ready, Some(end))?;
        assert_eq!(preview["messages"].as_array().unwrap().len(), 1);
        assert_eq!(preview["messages"][0]["event_id"], last);
        let page = db.read_history(&id, first, 2, Some(end), false)?;
        assert_eq!(page["entries"][0]["event_id"], answer);
        assert_eq!(page["entries"][0]["agent"], "claude");
        assert_eq!(page["entries"][1]["role"], "handoff");
        assert_eq!(page["entries"][1]["agent"], "claude");
        assert_eq!(page["next_after"], switch);
        let tail = db.read_history(&id, switch, 1, Some(end), false)?;
        assert_eq!(
            tail,
            json!({"before":end,"next_after":null,"entries":[
                {"event_id":last,"role":"assistant","text":"Two","agent":"codex"}
            ]})
        );
        assert_eq!(
            db.read_history(&id, first, 2, Some(last), false)?["next_after"],
            Value::Null
        );
        Ok(())
    }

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
        let (work, _) = db.tasks().recovery_work(id).unwrap();
        assert_eq!(work.1, prompt);
    }

    #[test]
    fn copied_context_survives_a_restart_until_explicitly_cleared() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Db::open(&dir.path().join("db"), dir.path())?;
        let topic = db.topics().topic("inspiration", "test")?;
        let tasks = db.tasks();
        let id = tasks
            .task(&topic.id, "Copy", "Continue", "ask_for_approval")?
            .id;
        let history = vec![json!({"role":"assistant","text":"Selected reply"})];
        tasks.event(&id, "session.fork_source", json!({"history":history}))?;
        tasks.claim(&id, None, false)?;
        tasks.bind_native_session(&id, "new-session")?;
        tasks.event(
            &id,
            "session.ready",
            json!({"thread_id":"new-session","agent":"pi"}),
        )?;
        tasks.finish(&id, "completed", json!({}))?;
        assert_eq!(db.handoff(&id)?, Some(history));
        tasks.clear_context(&id)?;
        assert!(db.handoff(&id)?.is_none());
        assert!(Repository::context_before(&db.0.lock().unwrap(), &id, i64::MAX)?.is_empty());
        Ok(())
    }

    #[test]
    fn clear_starts_fresh_without_deleting_earlier_history() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Db::open(&dir.path().join("db"), dir.path())?;
        let topic = db.topics().topic("inspiration", "test")?;
        let tasks = db.tasks();
        let id = tasks
            .task(&topic.id, "Test", "Original goal", "ask_for_approval")?
            .id;
        tasks.claim(&id, None, false)?;
        tasks.bind_native_session(&id, "previous")?;
        assert!(tasks.clear_context(&id).is_err());
        tasks.finish(&id, "interrupted", json!({}))?;
        tasks.clear_context(&id)?;
        let boundary = Repository::last_clear(&db.0.lock().unwrap(), &id, i64::MAX)?;
        assert_eq!(
            Repository::context_before(&db.0.lock().unwrap(), &id, boundary)?[0]["text"],
            "Original goal"
        );
        assert!(db.side_context(&id)?.is_empty());
        let (_, prompt, _, provider) = tasks.claim(&id, Some("Next"), false)?;
        assert_eq!(prompt, "Next");
        assert!(provider.is_none());
        let history = Repository::context_before(&db.0.lock().unwrap(), &id, i64::MAX)?;
        assert_eq!(history.len(), 1);
        assert_eq!(history[0]["text"], "Next");
        assert_eq!(db.side_context(&id)?[0]["text"], "Next");
        Ok(())
    }

    #[test]
    fn handoff_keeps_corrections_and_partial_replies() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Db::open(&dir.path().join("db"), dir.path())?;
        let topic = db.topics().topic("inspiration", "test")?;
        let tasks = db.tasks();
        let id = tasks
            .task(&topic.id, "Review", "Again", "ask_for_approval")?
            .id;
        tasks.claim(&id, None, false)?;
        let delta = |text: &str| {
            tasks.event(
                &id,
                "agent.frame",
                json!({"method":"item/agentMessage/delta","params":{"delta":text}}),
            )
        };
        delta("One")?;
        delta(" reply")?;
        tasks.event(
            &id,
            "agent.frame",
            json!({"method":"item/completed",
            "params":{"item":{"type":"agentMessage","text":"One reply"}}}),
        )?;
        tasks.event(&id, "message.steered", json!({"prompt":"Again"}))?;
        delta("Partial")?;
        let history = Repository::context_before(&db.0.lock().unwrap(), &id, i64::MAX)?;
        let text: Vec<_> = history
            .iter()
            .map(|e| e["text"].as_str().unwrap())
            .collect();
        assert_eq!(text, ["Again", "One reply", "Again", "Partial"]);
        Ok(())
    }

    #[test]
    fn dialogue_survives_long_streams_and_repeated_tool_calls() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Db::open(&dir.path().join("db"), dir.path())?;
        let topic = db.topics().topic("inspiration", "test")?;
        let tasks = db.tasks();
        let id = tasks
            .task(&topic.id, "Review", "Goal", "ask_for_approval")?
            .id;
        tasks.claim(&id, None, false)?;
        tasks.event(&id, "message.steered", json!({"prompt":"Correction"}))?;
        for log in ["old log", "latest log"] {
            tasks.event(&id, "agent.frame", json!({"method":"item/completed","params":{"item":{"type":"commandExecution","aggregatedOutput":log}}}))?;
        }
        for _ in 0..300 {
            tasks.event(
                &id,
                "agent.frame",
                json!({"method":"item/agentMessage/delta","params":{"delta":"part"}}),
            )?;
        }
        tasks.finish(&id, "completed", json!({"summary":"Final answer"}))?;
        let history = Repository::context_before(&db.0.lock().unwrap(), &id, i64::MAX)?;
        assert_eq!(history.len(), 4);
        assert_eq!(history[0]["text"], "Goal");
        assert_eq!(history[1]["text"], "Correction");
        assert!(history[2]["text"].as_str().unwrap().contains("latest log"));
        assert_eq!(history[3]["text"], "Final answer");
        Ok(())
    }

    #[test]
    fn long_dialogue_retains_user_corrections_and_recent_answers() {
        let mut records = vec![json!({"role":"user","text":"Original task"})];
        for _ in 0..6 {
            records.push(json!({"role":"assistant","text":"🦊".repeat(10_000)}));
        }
        records.push(json!({"role":"user","text":"Correction"}));
        records.push(json!({"role":"assistant","text":"Latest reply"}));
        let history = excerpt(records);
        let text: Vec<_> = history
            .iter()
            .map(|r| r["text"].as_str().unwrap())
            .collect();
        assert!(text.iter().map(|s| s.chars().count()).sum::<usize>() <= HISTORY_CHARS);
        assert_eq!(text[0], "Original task");
        assert!(text.ends_with(&["Correction", "Latest reply", OMITTED]));
    }

    #[test]
    fn retry_keeps_goal_and_corrections_with_access_to_originals() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db");
        let db = Db::open(&path, dir.path()).unwrap();
        let topic = db.topics().topic("inspiration", "test").unwrap();
        let task = db
            .tasks()
            .task(
                &topic.id,
                "Fix",
                &"完整目标".repeat(6000),
                "ask_for_approval",
            )
            .unwrap();
        let id = &task.id;
        db.tasks().claim(id, None, false).unwrap();
        db.tasks()
            .event(
                id,
                "message.steered",
                json!({"prompt":"Earlier correction"}),
            )
            .unwrap();
        let output = "日志".repeat(60_000);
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
        let history = db.handoff(id).unwrap().unwrap();
        assert_eq!(history[0]["text"], task.prompt);
        assert_eq!(history[1]["text"], "Earlier correction");
        assert_eq!(history[2]["role"], "tool");
        assert_eq!(
            history[2]["text"].as_str().unwrap().chars().count(),
            TOOL_CHARS
        );
        assert_eq!(history[3]["text"], "Keep this constraint");
        assert_eq!(history[4]["text"], OMITTED);
        let page = db.read_history(id, 0, 1, None, false).unwrap();
        assert_eq!(page["entries"][0]["text"], task.prompt);
        let page = db.read_history(id, 0, 10, None, false).unwrap();
        assert!(page["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["role"] == "tool" && e["text"].as_str().unwrap().contains(&output)));
    }
}
