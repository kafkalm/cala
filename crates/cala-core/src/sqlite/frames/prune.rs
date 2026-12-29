use super::{idle, params, Connection, Db, Result};
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use std::collections::HashMap;

// The high-water marks make a no-op pass independent of transcript size.
// A concurrent new turn, Fork or policy change invalidates the pending page.
#[derive(PartialEq, Eq)]
struct Plan {
    after: i64,
    end: i64,
    trim: bool,
}

fn plan(c: &Connection, task: &str) -> Result<Option<Plan>> {
    let Some((end,done,trimmed,expired))=c.prepare_cached(
        "SELECT e.id,coalesce(m.deduped,0),coalesce(m.trimmed,0),
            unixepoch(e.created_at)<=unixepoch()-86400*(CASE WHEN
                EXISTS(SELECT 1 FROM events WHERE kind='session.child' AND json_extract(payload,'$.task_id')=?1)
                OR EXISTS(SELECT 1 FROM delegations WHERE task_id=?1)
                THEN 2 ELSE 30 END)
         FROM events e LEFT JOIN session_maintenance m ON m.task_id=?1 WHERE e.id=(SELECT max(id) FROM events WHERE task_id=?1)
         AND NOT EXISTS(SELECT 1 FROM session_forks WHERE parent=?1)")?
        .query_row([task],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?,r.get::<_,Option<bool>>(3)?))) .optional()? else {return Ok(None)};
    let trim = expired == Some(true) && trimmed < end;
    if (!trim && done >= end) || !idle(c, task, false)? {
        return Ok(None);
    }
    Ok(Some(Plan {
        after: if trim { trimmed } else { done },
        end,
        trim,
    }))
}

#[derive(Default)]
struct Stream {
    text: String,
    ids: Vec<i64>,
}

#[derive(Default)]
struct Batch {
    streams: HashMap<(String, String, String), Stream>,
    remove: Vec<i64>,
    replace: Vec<(i64, String)>,
}

impl Batch {
    fn frame(&mut self, id: i64, raw: &str, trim: bool) -> Result<()> {
        let mut frame: Value = serde_json::from_str(raw)?;
        let p = &frame["params"];
        let method = frame["method"].as_str().unwrap_or_default();
        let item = &p["item"];
        let delta = method.ends_with("Delta") || method.ends_with("/delta");
        let name = if delta { &p["itemId"] } else { &item["id"] };
        if let (Some(thread), Some(turn), Some(name)) =
            (p["threadId"].as_str(), p["turnId"].as_str(), name.as_str())
        {
            let key = (thread.to_owned(), turn.to_owned(), name.to_owned());
            if delta {
                if let Some(text) = p["delta"].as_str() {
                    let stream = self.streams.entry(key).or_default();
                    stream.text.push_str(text);
                    stream.ids.push(id);
                }
                return Ok(());
            }
            if method == "item/completed" {
                if let Some(mut stream) = self.streams.remove(&key) {
                    let full = match item["type"].as_str() {
                        Some("commandExecution") => item["aggregatedOutput"].as_str(),
                        Some("agentMessage") => item["text"].as_str(),
                        _ => None,
                    };
                    // Interrupted or truncated outputs may exist only in deltas.
                    if full != Some(stream.text.as_str()) {
                        return Ok(());
                    }
                    self.remove.append(&mut stream.ids);
                }
            }
        }
        if !trim || delta {
            return Ok(());
        }
        let item = &mut frame["params"]["item"];
        let (field, summary) = match item["type"].as_str() {
            Some("commandExecution") => {
                let Some(output) = item["aggregatedOutput"]
                    .as_str()
                    .filter(|s| s.len() >= 4096)
                else {
                    return Ok(());
                };
                ("aggregatedOutput", json!(preview(output)))
            }
            Some("mcpToolCall") if item["result"].to_string().len() >= 4096 => {
                let text = item["result"]["content"]
                    .as_array()
                    .and_then(|a| a.iter().find_map(|v| v["text"].as_str()))
                    .unwrap_or("");
                (
                    "result",
                    json!({"content":[{"type":"text","text":preview(text)}]}),
                )
            }
            Some("dynamicToolCall") if item["contentItems"].to_string().len() >= 4096 => {
                let text = item["contentItems"]
                    .as_array()
                    .and_then(|a| a.iter().find_map(|v| v["text"].as_str()))
                    .unwrap_or("");
                (
                    "contentItems",
                    json!([{"type":"inputText","text":preview(text)}]),
                )
            }
            _ => return Ok(()),
        };
        item[field] = summary;
        item["outputTruncated"] = true.into();
        self.replace.push((id, frame.to_string()));
        Ok(())
    }
}

fn preview(text: &str) -> String {
    format!("{} …", text.chars().take(256).collect::<String>())
}

fn process(db: &Db, reader: &Connection, task: &str, stopped: &impl Fn() -> bool) -> Result<()> {
    let Some(work) = plan(reader, task)? else {
        return Ok(());
    };
    let mut batch = Batch::default();
    let mut cursor = work.after;
    while !stopped() {
        let mut n = 0;
        {
            let mut q=reader.prepare_cached("SELECT id,payload FROM expanded_events
                WHERE task_id=? AND id>? AND id<=? AND kind='agent.frame'
                AND stored->>'$.method' IN ('item/agentMessage/delta','item/commandExecution/outputDelta','item/completed','item/started')
                ORDER BY id LIMIT 512")?;
            let mut rows = q.query(params![task, cursor, work.end])?;
            while let Some(row) = rows.next()? {
                cursor = row.get(0)?;
                batch.frame(cursor, row.get_ref(1)?.as_str()?, work.trim)?;
                n += 1;
            }
        }
        let last = n < 512;
        if !last && batch.remove.is_empty() && batch.replace.is_empty() {
            continue;
        }
        let mut writer = db.0.lock().unwrap();
        let tx = writer.transaction()?;
        if stopped() || plan(&tx, task)?.as_ref() != Some(&work) {
            return Ok(());
        }
        if !batch.remove.is_empty() {
            // Delete complete items atomically, including their frame_base links.
            tx.execute(
                "DELETE FROM events WHERE id IN (SELECT value FROM json_each(?))",
                [serde_json::to_string(&batch.remove)?],
            )?;
            batch.remove.clear();
        }
        for (id, payload) in batch.replace.drain(..) {
            tx.execute(
                "UPDATE events SET payload=?,frame_gzip=NULL WHERE id=?",
                params![payload, id],
            )?;
        }
        if last {
            tx.execute("INSERT INTO session_maintenance(task_id,deduped,trimmed) VALUES(?,?,?)
                ON CONFLICT(task_id) DO UPDATE SET deduped=excluded.deduped,trimmed=max(trimmed,excluded.trimmed)",
                params![task,work.end,if work.trim{work.end}else{0}])?;
        }
        tx.commit()?;
        if last {
            break;
        }
    }
    Ok(())
}

pub(super) fn sessions(db: &Db, reader: &Connection, stopped: &impl Fn() -> bool) -> Result<()> {
    let tasks = reader
        .prepare("SELECT id FROM visible_tasks WHERE status='completed'")?
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for task in tasks {
        if stopped() {
            break;
        }
        process(db, reader, &task, stopped)?;
    }
    Ok(())
}
