pub(crate) type Work = (String, String, String, Option<String>);
use super::repository::Repository;
use anyhow::{ensure, Result};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

impl Repository<'_> {
    pub fn history(&self, id: &str, after: i64, limit: usize) -> Result<Value> {
        let c = self.0.lock().unwrap();
        Self::task_on(&c, id)?;
        history_page(&c, id, after, limit)
    }
}

const HISTORY:&str="SELECT id,kind,payload,
    (SELECT json_extract(ready.payload,'$.provider') FROM events ready
     WHERE ready.task_id=e.task_id AND ready.kind='session.ready' AND ready.id<=e.id ORDER BY ready.id DESC LIMIT 1)
    FROM events e WHERE task_id=?1 AND (kind IN ('started','message.steered','session.agent_switched','task.delegated','request.pending','request.expired','request.answered','failed','interrupted') OR (kind='provider' AND json_extract(payload,'$.method') IN ('item/completed','item/agentMessage/delta','claude/event','acp/event')))";

fn entry(row: &rusqlite::Row<'_>) -> Result<Option<Value>> {
    let id: i64 = row.get(0)?;
    let kind: String = row.get(1)?;
    let payload: Value = serde_json::from_str(&row.get::<_, String>(2)?)?;
    let (role, text) = match kind.as_str() {
        "started" | "message.steered" => {
            ("user", payload["prompt"].as_str().unwrap_or("").to_owned())
        }
        "session.agent_switched" => ("handoff", payload.to_string()),
        "provider" => {
            let Some(item) = crate::providers::history_item(&payload) else {
                return Ok(None);
            };
            item
        }
        "request.pending" => (
            "activity",
            format!("Awaiting {} (request {})", payload["method"], payload["id"]),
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
    Ok((!text.is_empty())
        .then(|| json!({"event_id":id,"role":role,"text":text,"provider":provider})))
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
