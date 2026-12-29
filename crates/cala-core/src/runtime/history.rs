//! Import text added by another client since Cala last opened this native thread.
pub(super) mod native;
use crate::{agents::Agent, sqlite::Db};
use anyhow::{Context, Result};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};

fn anchor(db: &Db, task: &str, thread: &str) -> Result<Option<String>> {
    Ok(db
        .0
        .lock()
        .unwrap()
        .query_row(
            "SELECT payload->>'$.turn_id' FROM events WHERE task_id=?1
         AND kind IN ('turn.started','session.external') AND payload->>'$.thread_id'=?2
         ORDER BY id DESC LIMIT 1",
            params![task, thread],
            |r| r.get(0),
        )
        .optional()?)
}

fn import(db: &Db, task: &str, thread: &str, turn: &Value) -> Result<()> {
    let id = turn["id"].as_str().context("Missing Codex turn ID")?;
    let mut messages = Vec::new();
    for item in turn["items"].as_array().into_iter().flatten() {
        let (role, text) = match item["type"].as_str() {
            Some("userMessage") => (
                "user",
                item["content"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|part| part["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            Some("agentMessage") => (
                "assistant",
                item["text"].as_str().unwrap_or_default().to_owned(),
            ),
            _ => continue,
        };
        if !text.is_empty() {
            messages.push(json!({"thread_id":thread,"turn_id":id,"role":role,"text":text,"at":item["startedAtMs"]}).to_string());
        }
    }
    let mut conn = db.0.lock().unwrap();
    let tx = conn.transaction()?;
    for payload in messages {
        tx.execute(
            "INSERT INTO events(task_id,kind,payload) VALUES (?,'session.external',?)",
            params![task, payload],
        )?;
    }
    tx.commit()?;
    Ok(())
}

pub(super) async fn sync(db: &Db, task: &str, agent: &mut Agent) -> Result<()> {
    let thread = agent.thread_id().to_owned();
    let Some(last) = anchor(db, task, &thread)? else {
        return Ok(());
    };
    // Walk backwards using IDs only. Retain page cursors, never the transcript.
    let mut query =
        json!({"threadId":thread,"limit":16,"sortDirection":"desc","itemsView":"notLoaded"});
    let mut pages = Vec::new();
    loop {
        let page = agent.request("thread/turns/list", query.clone()).await?;
        let turns = page["data"].as_array().context("Missing turn list")?;
        let found = turns.iter().position(|turn| turn["id"] == last);
        let count = found.unwrap_or(turns.len());
        if count > 0 {
            pages.push((query["cursor"].clone(), count));
        }
        if found.is_some() {
            break;
        }
        // An unrelated branch or truncated history has no safe common anchor.
        let Some(next) = page["nextCursor"].as_str() else {
            // Some clients implement the list method with an empty history.
            anyhow::ensure!(pages.is_empty(), "Native conversation has no matching turn");
            return Ok(());
        };
        anyhow::ensure!(query["cursor"] != next, "Repeated turn cursor");
        query["cursor"] = next.into();
    }
    query["itemsView"] = "summary".into();
    for (cursor, count) in pages.into_iter().rev() {
        query["cursor"] = cursor;
        query["limit"] = count.into();
        let page = agent.request("thread/turns/list", query.clone()).await?;
        let turns = page["data"].as_array().context("Missing turn summaries")?;
        for turn in turns.iter().take(count).rev() {
            anyhow::ensure!(
                turn["status"] != "inProgress",
                "Native conversation is still active"
            );
            import(db, task, &thread, turn)?;
        }
    }
    Ok(())
}
