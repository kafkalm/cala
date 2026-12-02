//! Latest context measurement of the Task's bound native conversation.
use crate::{agents::AgentKind, sqlite::Db, task::repository::Repository};
use anyhow::Result;
use rusqlite::params;
use serde_json::{json, Value};
use std::collections::HashMap;

pub(crate) type ContextCache = HashMap<String, Context>;

#[derive(Default)]
pub(crate) struct Context {
    thread: String,
    cursor: i64,
    model: Option<String>,
    task_turn: bool,
    rate_sample: Option<crate::agents::output_rate::Sample>,
    turn: Option<String>,
    sample: Option<Sample>,
}
struct Sample {
    used: u64,
    limit: Option<u64>,
    // Claude's per-model window arrives separately in the root turn result.
    claude_message: Option<(String, String)>,
}

impl Context {
    fn observe_model(&mut self, model: Option<&str>) {
        if let Some(model) = model {
            if self.model.as_deref().is_some_and(|old| old != model) {
                self.sample = None;
            }
            self.model = Some(model.into());
        }
    }

    fn observe(&mut self, agent: AgentKind, kind: &str, data: &Value) {
        if kind == "session.ready" {
            if data["thread_id"] == self.thread {
                self.observe_model(data["configuration"]["model"].as_str());
            }
            return;
        }
        if kind == "session.compact.clear" && data["thread_id"] == self.thread {
            self.sample = None;
            return;
        }
        if matches!(kind, "turn.started" | "session.compact.turn") {
            if data["thread_id"] == self.thread {
                self.observe_model(data["model"].as_str());
                self.turn = data["turn_id"].as_str().map(String::from);
                self.rate_sample = None;
                self.task_turn = kind == "turn.started";
            }
            return;
        }
        let p = &data["params"];
        if p["threadId"] != self.thread {
            return;
        }
        let method = data["method"].as_str().unwrap_or("");
        if let Some((model, _)) =
            crate::agents::reported::update(agent, method, p, self.turn.as_deref())
        {
            self.observe_model(model);
        }
        if method == "turn/completed"
            && self.task_turn
            && p["turn"]["status"] == "completed"
            && self.turn.as_deref().is_some_and(|id| p["turn"]["id"] == id)
        {
            self.rate_sample = crate::agents::output_rate::Sample::stored(
                data.get("calaOutputRate").unwrap_or(&p["turn"]["error"]),
            );
        }
        match (agent, method) {
            (AgentKind::Codex, "thread/tokenUsage/updated")
                if self.turn.as_deref().is_none_or(|id| p["turnId"] == id) =>
            {
                let usage = &p["tokenUsage"];
                self.sample = usage["last"]["totalTokens"].as_u64().map(|used| Sample {
                    used,
                    limit: positive(&usage["modelContextWindow"]),
                    claude_message: None,
                });
            }
            (AgentKind::Codex, "thread/compacted") => self.sample = None,
            (AgentKind::Codex, "item/completed") if p["item"]["type"] == "contextCompaction" => {
                self.sample = None
            }
            (AgentKind::Claude, "claude/event") => {
                let event = &p["event"];
                if !event["parent_tool_use_id"].is_null() || !event["agent_id"].is_null() {
                    return;
                }
                if event["type"] == "system" && event["subtype"] == "compact_boundary" {
                    self.sample = None
                }
                if event["type"] == "assistant" {
                    let msg = &event["message"];
                    if msg["model"] == "<synthetic>" {
                        return;
                    }
                    let usage = &msg["usage"];
                    // Missing cache counters leave the full footprint unknown.
                    let used = [
                        "input_tokens",
                        "cache_creation_input_tokens",
                        "cache_read_input_tokens",
                    ]
                    .iter()
                    .try_fold(0u64, |n, k| n.checked_add(usage[*k].as_u64()?));
                    self.sample = used.map(|used| Sample {
                        used,
                        limit: None,
                        claude_message: msg["model"]
                            .as_str()
                            .zip(p["turnId"].as_str())
                            .map(|(m, t)| (m.into(), t.into())),
                    });
                }
            }
            (AgentKind::Claude, "turn/completed") => {
                let result = &p["turn"]["error"];
                if let Some(s) = &mut self.sample {
                    if let Some((model, turn)) = &s.claude_message {
                        if p["turn"]["id"] == *turn {
                            s.limit = positive(&result["modelUsage"][model]["contextWindow"])
                        }
                    }
                }
            }
            (AgentKind::Gemini | AgentKind::OpenCode | AgentKind::Agy, "acp/event") => {
                let event = &p["event"];
                let update = &event["params"]["update"];
                if event["method"] == "session/update" && update["sessionUpdate"] == "usage_update"
                {
                    self.sample = update["used"].as_u64().zip(positive(&update["size"])).map(
                        |(used, limit)| Sample {
                            used,
                            limit: Some(limit),
                            claude_message: None,
                        },
                    );
                }
            }
            _ => {}
        }
    }
}

fn remaining_percent(agent: AgentKind, used: u64, limit: u64) -> u64 {
    // Codex TUI measures both the window and its occupancy above a 12k baseline.
    let baseline = if agent == AgentKind::Codex { 12_000 } else { 0 };
    let window = limit.saturating_sub(baseline);
    if window == 0 {
        return 0;
    }
    let left = window.saturating_sub(used.saturating_sub(baseline));
    (left as f64 / window as f64 * 100.0).round() as u64
}

fn positive(v: &Value) -> Option<u64> {
    v.as_u64().filter(|n| *n > 0)
}

impl Db {
    pub(crate) fn task_detail(&self, id: &str) -> Result<Value> {
        let c = self.0.lock().unwrap();
        let task = Repository::task_on(&c, id)?;
        let mut cache = self.3.lock().unwrap();
        let (context, sample) = if let Some(thread) = task.session.native_session_id.as_deref() {
            let state = cache.entry(id.to_owned()).or_default();
            if state.thread != thread {
                *state = Context {
                    thread: thread.into(),
                    ..Default::default()
                }
            }
            let agent = AgentKind::parse(&task.session.agent)?;
            let latest: i64 = c.query_row(
                "SELECT COALESCE(max(id),0) FROM events WHERE task_id=?",
                [id],
                |r| r.get(0),
            )?;
            if latest > state.cursor {
                let mut stmt=c.prepare_cached("SELECT kind,payload FROM events WHERE task_id=?1 AND id>?2 AND (kind IN ('session.ready','turn.started','session.compact.turn','session.compact.clear') OR (kind='agent.frame' AND (
                    payload->>'$.method' IN ('thread/tokenUsage/updated','thread/compacted','model/rerouted','thread/settings/updated') OR
                    (payload->>'$.method'='item/completed' AND payload->>'$.params.item.type'='contextCompaction') OR
                    (payload->>'$.method'='turn/completed' AND (payload->>'$.params.turn.error.type'='result' OR json_type(payload,'$.calaOutputRate')='object')) OR
                    (payload->>'$.method'='claude/event' AND payload->>'$.params.event.type' IN ('assistant','system')) OR
                    (payload->>'$.method'='acp/event' AND payload->>'$.params.event.params.update.sessionUpdate' IN ('usage_update','config_option_update'))
                ))) ORDER BY id")?;
                let mut rows = stmt.query(params![id, state.cursor])?;
                while let Some(row) = rows.next()? {
                    let data: Value = serde_json::from_str(row.get_ref(1)?.as_str()?)?;
                    state.observe(agent, row.get_ref(0)?.as_str()?, &data);
                }
                state.cursor = latest;
            }
            let context = state
                .sample
                .as_ref()
                .map(|s| json!({"used_tokens":s.used,"limit_tokens":s.limit,"remaining_percent":s.limit.map(|limit| remaining_percent(agent,s.used,limit))}));
            (context, state.rate_sample)
        } else {
            (None, None)
        };
        let mut result = json!(task);
        result["session"]["output_tokens_per_second"] = json!(sample.and_then(|s| s.rate()));
        result["session"]["output_rate"] = json!(sample);
        result["session"]["model_api_usage"] = json!(sample
            .filter(|s| s.basis == crate::agents::output_rate::Basis::ModelApi)
            .map(|s| s.usage));
        result["session"]["context_usage"] = json!(context);
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remaining_percentage_matches_the_agent_window() {
        assert_eq!(remaining_percent(AgentKind::Codex, 32000, 200000), 89);
        assert_eq!(remaining_percent(AgentKind::Codex, 100, 200000), 100);
        for agent in [
            AgentKind::Agy,
            AgentKind::Claude,
            AgentKind::Gemini,
            AgentKind::OpenCode,
        ] {
            assert_eq!(remaining_percent(agent, 32000, 200000), 84);
            assert_eq!(remaining_percent(agent, 210000, 200000), 0);
        }
    }

    #[test]
    fn context_follows_thread_compaction_and_survives_reopen() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("db");
        let db = Db::open(&path, dir.path())?;
        let topic = db.topics().topic("inspiration", "Topic")?;
        let task = db
            .tasks()
            .task(&topic.id, "Task", "prompt", "ask_for_approval")?
            .id;
        assert!(db.task_detail(&task)?["session"]["context_usage"].is_null());
        db.tasks().bind_native_session(&task, "native")?;
        let frame = |thread: &str, used: u64| json!({"method":"thread/tokenUsage/updated","params":{"threadId":thread,"turnId":"t","tokenUsage":{"last":{"totalTokens":used},"total":{"totalTokens":99999},"modelContextWindow":1000}}});
        db.tasks()
            .event(&task, "agent.frame", frame("native", 60))?;
        db.tasks()
            .event(&task, "agent.frame", frame("child", 999))?;
        assert_eq!(
            db.task_detail(&task)?["session"]["context_usage"],
            json!({"used_tokens":60,"limit_tokens":1000,"remaining_percent":0})
        );
        db.tasks().event(&task,"agent.frame",json!({"method":"item/completed","params":{"threadId":"native","item":{"type":"contextCompaction"}}}))?;
        assert!(db.task_detail(&task)?["session"]["context_usage"].is_null());
        db.tasks().event(&task, "agent.frame", frame("native", 0))?;
        drop(db);
        let db = Db::open(&path, dir.path())?;
        assert_eq!(
            db.task_detail(&task)?["session"]["context_usage"]["used_tokens"],
            0
        );
        db.0.lock().unwrap().execute(
            "UPDATE sessions SET provider_id='replacement' WHERE task_id=?",
            [&task],
        )?;
        assert!(db.task_detail(&task)?["session"]["context_usage"].is_null());
        Ok(())
    }

    #[test]
    fn stale_turns_and_model_changes_cannot_relabel_a_codex_sample() {
        let mut ctx = Context {
            thread: "native".into(),
            ..Default::default()
        };
        ctx.observe(
            AgentKind::Codex,
            "turn.started",
            &json!({"thread_id":"native","turn_id":"t","model":"one"}),
        );
        let mut frame = json!({"method":"thread/tokenUsage/updated","params":{"threadId":"native","turnId":"t","tokenUsage":{"last":{"totalTokens":30}}}});
        ctx.observe(AgentKind::Codex, "agent.frame", &frame);
        assert_eq!(ctx.sample.as_ref().unwrap().limit, None);
        ctx.observe(
            AgentKind::Codex,
            "turn.started",
            &json!({"thread_id":"native","turn_id":"t2","model":"two"}),
        );
        ctx.observe(AgentKind::Codex, "agent.frame", &frame);
        assert!(ctx.sample.is_none());
        frame["params"]["turnId"] = json!("t2");
        ctx.observe(AgentKind::Codex, "agent.frame", &frame);
        assert_eq!(ctx.sample.as_ref().unwrap().used, 30);
    }

    #[test]
    fn claude_only_pairs_root_input_with_its_own_turn_and_model_limit() {
        let mut ctx = Context {
            thread: "root".into(),
            ..Default::default()
        };
        let mut msg = json!({"method":"claude/event","params":{"threadId":"root","turnId":"t","event":{"type":"assistant","message":{"model":"sonnet","usage":{"input_tokens":13,"cache_creation_input_tokens":7,"cache_read_input_tokens":40,"output_tokens":800}}}}});
        ctx.observe(AgentKind::Claude, "agent.frame", &msg);
        assert_eq!(ctx.sample.as_ref().unwrap().used, 60);
        msg["params"]["event"]["parent_tool_use_id"] = json!("tool");
        msg["params"]["event"]["message"]["usage"]["input_tokens"] = json!(999);
        ctx.observe(AgentKind::Claude, "agent.frame", &msg);
        assert_eq!(ctx.sample.as_ref().unwrap().used, 60);
        let mut result = json!({"method":"turn/completed","params":{"threadId":"root","turn":{"id":"other","error":{"type":"result","usage":{"input_tokens":9999},"modelUsage":{"sonnet":{"contextWindow":200000},"haiku":{"contextWindow":42}}}}}});
        ctx.observe(AgentKind::Claude, "agent.frame", &result);
        assert!(ctx.sample.as_ref().unwrap().limit.is_none());
        result["params"]["turn"]["id"] = json!("t");
        ctx.observe(AgentKind::Claude, "agent.frame", &result);
        assert_eq!(ctx.sample.as_ref().unwrap().limit, Some(200000));
        ctx.observe(AgentKind::Claude,"agent.frame",&json!({"method":"claude/event","params":{"threadId":"root","event":{"type":"system","subtype":"compact_boundary"}}}));
        assert!(ctx.sample.is_none());
    }

    #[test]
    fn acp_context_comes_from_usage_update() {
        let mut ctx = Context {
            thread: "a".into(),
            ..Default::default()
        };
        for agent in [AgentKind::OpenCode, AgentKind::Gemini] {
            ctx.observe(agent,"agent.frame",&json!({"method":"acp/event","params":{"threadId":"a","event":{"method":"session/update","params":{"update":{"sessionUpdate":"usage_update","used":0,"size":4096}}}}}));
            let sample = ctx.sample.take().unwrap();
            assert_eq!((sample.used, sample.limit), (0, Some(4096)));
            ctx.observe(agent,"agent.frame",&json!({"method":"turn/completed","params":{"threadId":"a","turn":{"error":{"usage":{"totalTokens":100}}}}}));
            assert!(ctx.sample.is_none());
        }
    }
}

#[cfg(test)]
#[test]
fn speed_only_uses_the_bound_task_turn() {
    let mut ctx = Context {
        thread: "thread".into(),
        ..Default::default()
    };
    let start = json!({"thread_id":"thread","turn_id":"turn"});
    let mut frame = json!({"method":"turn/completed","params":{"threadId":"thread","turn":{
        "id":"turn","status":"completed","error":{"type":"result","subtype":"success","usage":{"output_tokens":0},"duration_api_ms":200}
    }}});
    ctx.observe(AgentKind::Claude, "turn.started", &start);
    ctx.observe(AgentKind::Claude, "agent.frame", &frame);
    assert_eq!(ctx.rate_sample.and_then(|s| s.rate()), Some(0.0));
    ctx.observe(AgentKind::Claude, "session.compact.turn", &start);
    ctx.observe(AgentKind::Claude, "agent.frame", &frame);
    assert!(ctx.rate_sample.is_none());
    ctx.observe(AgentKind::Claude, "turn.started", &start);
    frame["params"]["turn"]["status"] = json!("interrupted");
    ctx.observe(AgentKind::Claude, "agent.frame", &frame);
    assert!(ctx.rate_sample.is_none());
}
