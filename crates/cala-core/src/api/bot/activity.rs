//! Bounded, public execution summaries on the originating chat request.
//! A fast tool may start and finish between two connector polls. Its result
//! must still be there after the transient draft has been cleared.
use super::*;
use crate::agents::{tool_transition, AgentKind};
use crate::queries::cards::{plan_preview, unwrap_shell};

const LIMIT: usize = 40;

pub(super) fn load(db: &Connection, id: &str) -> Result<Option<Value>> {
    let raw: Option<String> = db
        .prepare_cached("SELECT json_extract(data,'$.activity') FROM bot_items WHERE id=?")?
        .query_row([id], |r| r.get(0))?;
    Ok(raw.as_deref().map(serde_json::from_str).transpose()?)
}

pub(super) fn record(db: &Connection, flow: &str, entry: Value) -> Result<()> {
    let Some(id) = requests::anchor(db, flow, "update")? else {
        return Ok(());
    };
    let mut activity = load(db, &id)?.unwrap_or_else(|| json!({"items":[],"total":0}));
    let items = activity["items"]
        .as_array_mut()
        .context("Missing activity items")?;
    if let Some(previous) = entry["key"]
        .as_str()
        .and_then(|key| items.iter_mut().rev().find(|old| old["key"] == key))
    {
        if previous["state"] == entry["state"] {
            return Ok(());
        }
        previous["state"] = entry["state"].clone();
    } else {
        if entry["kind"] == "step" && items.last() == Some(&entry) {
            return Ok(());
        }
        items.push(entry);
        items.drain(..items.len().saturating_sub(LIMIT));
        activity["total"] = json!(activity["total"].as_u64().unwrap_or_default() + 1);
    }
    db.execute(
        "UPDATE bot_items SET data=json_set(coalesce(data,'{}'),'$.activity',json(?)) WHERE id=?",
        params![activity.to_string(), id],
    )?;
    Ok(())
}

// Keep command arguments, tool inputs, output and reasoning out of chat.
fn tool(flow: &str, id: &str, label: &str, active: bool, failed: bool) -> Value {
    let state = if active {
        "running"
    } else if failed {
        "failed"
    } else {
        "done"
    };
    json!({"kind":"tool","key":format!("{flow}:{id}"),"text":label.chars().take(96).collect::<String>(),"state":state})
}

pub(super) fn observe(
    db: &crate::sqlite::Db,
    flow: &str,
    kind: AgentKind,
    frame: &Value,
) -> Result<()> {
    let method = frame["method"].as_str().unwrap_or_default();
    let p = &frame["params"];
    let event = &p["event"];
    let update = &event["params"]["update"];
    let push = |entry| record(&db.0.lock().unwrap(), flow, entry);
    if let Some((id, active)) = tool_transition(kind, method, p) {
        let item = if method == "acp/event" {
            update
        } else {
            &p["item"]
        };
        let failed = matches!(
            item["status"].as_str(),
            Some("failed" | "declined" | "cancelled")
        ) || item["exitCode"].as_i64().is_some_and(|n| n != 0)
            || item["success"] == false;
        let label = match item["type"].as_str() {
            Some("commandExecution") => unwrap_shell(item["command"].as_str().unwrap_or_default())
                .split_whitespace()
                .next()
                .filter(|s| !s.contains('='))
                .and_then(|s| s.rsplit('/').next())
                .unwrap_or("commandExecution"),
            _ => item["tool"]
                .as_str()
                .or_else(|| item["kind"].as_str())
                .or_else(|| item["type"].as_str())
                .unwrap_or("tool"),
        };
        return push(tool(flow, id, label, active, failed));
    }
    let step = match method {
        "turn/plan/updated" => plan_preview(&p["plan"], "step"),
        "acp/event" if update["sessionUpdate"] == "plan" => {
            plan_preview(&update["entries"], "content")
        }
        "item/completed"
            if p["item"]["type"] == "agentMessage" && p["item"]["phase"] == "commentary" =>
        {
            p["item"]["text"]
                .as_str()
                .map(|text| text.chars().take(180).collect())
        }
        "claude/event" => {
            for block in event["message"]["content"].as_array().into_iter().flatten() {
                match block["type"].as_str() {
                    Some("tool_use") => {
                        if let (Some(id), Some(name)) =
                            (block["id"].as_str(), block["name"].as_str())
                        {
                            push(tool(flow, id, name, true, false))?;
                        }
                    }
                    Some("tool_result") => {
                        if let Some(id) = block["tool_use_id"].as_str() {
                            push(tool(flow, id, "tool", false, block["is_error"] == true))?;
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        _ => None,
    };
    if let Some(text) = step {
        push(json!({"kind":"step","text":text}))?;
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn calls_survive_polls_and_keep_the_original_anchor() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = crate::sqlite::Db::open(std::path::Path::new(":memory:"), dir.path())?;
    db.0.lock().unwrap().execute_batch(
        r#"
        INSERT INTO bot_flows(id,state,settings) VALUES
        ('home','running','{"feishu":{"conversation":"dm","interactive":true}}'),
        ('child','running','{"feishu":{"conversation":"dm","interactive":true}}'),
        ('local','running','{}');
        INSERT INTO bot_items(id,flow,kind,text,data) VALUES
        ('home','home','user','original',NULL),
        ('child','child','assignment','subtask','{"anchor":"home"}'),
        ('steer','home','user','more','{"dispatch":"delivered"}'),
        ('local','local','user','elsewhere',NULL);
    "#,
    )?;
    let claude = |role: &str, block: Value| json!({"method":"claude/event","params":{"event":{"type":role,"message":{"content":[block]}}}});
    let acp = |status: &str| {
        json!({"method":"acp/event","params":{"event":{"params":{"update":{
            "sessionUpdate":"tool_call_update","toolCallId":"one","kind":"read","status":status
        }}}}})
    };
    observe(
        &db,
        "home",
        AgentKind::Claude,
        &claude(
            "assistant",
            json!({"type":"tool_use","name":"Grep","id":"one","input":"hidden"}),
        ),
    )?;
    observe(&db, "child", AgentKind::OpenCode, &acp("in_progress"))?;
    observe(
        &db,
        "home",
        AgentKind::Claude,
        &claude(
            "user",
            json!({"type":"tool_result","tool_use_id":"one","content":"hidden"}),
        ),
    )?;
    observe(&db, "local", AgentKind::OpenCode, &acp("in_progress"))?;
    db.0.lock().unwrap().execute(
        "INSERT INTO bot_items(id,flow,kind,text) VALUES('next','home','user','next turn')",
        [],
    )?;
    observe(&db, "child", AgentKind::OpenCode, &acp("failed"))?;
    let conn = db.0.lock().unwrap();
    let history = load(&conn, "home")?.unwrap();
    assert_eq!(history["total"], 2);
    assert_eq!(history["items"][0]["text"], "Grep");
    assert_eq!(history["items"][0]["state"], "done");
    assert_eq!(history["items"][1]["state"], "failed");
    assert!(!history.to_string().contains("hidden"));
    for id in ["next", "steer", "local"] {
        assert!(load(&conn, id)?.is_none());
    }
    for n in 0..100 {
        record(&conn, "home", json!({"kind":"step","text":n.to_string()}))?;
    }
    let next = load(&conn, "next")?.unwrap();
    assert_eq!(next["items"].as_array().unwrap().len(), LIMIT);
    assert_eq!(next["total"], 100);
    assert_eq!(next["items"][LIMIT - 1]["text"], "99");
    Ok(())
}
