//! Latest context measurement of the Task's bound native conversation.
use crate::agents::stdio::Protocol;
use crate::{agents::AgentKind, sqlite::Db, task::repository::Repository};
use anyhow::Result;
use hashlink::LruCache;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

pub(crate) type ContextCache = LruCache<String, Context>;

#[derive(Default)]
pub(crate) struct Context {
    thread: String,
    cursor: i64,
    model: Option<String>,
    window: Option<u64>,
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
    // A start with a known model resets the turn, model and rate. Only
    // the context sample can survive it, so include the previous turn when
    // the current one is still streaming. Fall back if neither reported one.
    fn restore(c: &Connection, id: &str, thread: &str, agent: AgentKind) -> Result<Self> {
        let cursor = c
            .prepare_cached(
                "SELECT id - 1 FROM (
                    SELECT id,payload FROM metric_events
                    WHERE task_id=? AND kind='turn.started' ORDER BY id DESC LIMIT 1 OFFSET 1
                 ) WHERE payload->>'$.thread_id'=? AND json_type(payload,'$.model')='text'",
            )?
            .query_row(params![id, thread], |r| r.get::<_, i64>(0))
            .optional()?
            .unwrap_or(0);
        let mut state = Self {
            thread: thread.into(),
            cursor,
            ..Default::default()
        };
        state.advance(c, id, agent)?;
        if cursor > 0 && state.sample.is_none() {
            state = Self {
                thread: state.thread,
                ..Default::default()
            };
            state.advance(c, id, agent)?;
        }
        Ok(state)
    }

    fn advance(&mut self, c: &Connection, id: &str, agent: AgentKind) -> Result<()> {
        let mut stmt = c.prepare_cached(
            "SELECT id,kind,payload FROM metric_events WHERE task_id=? AND id>? AND (
                kind IN ('session.ready','turn.started','session.compact.turn','session.compact.clear')
                OR (kind='agent.frame' AND (
                    payload->>'$.method' IN ('thread/tokenUsage/updated','thread/compacted','model/rerouted',
                        'thread/settings/updated','item/completed','claude/event')
                    OR (payload->>'$.method'='turn/completed' AND
                        (payload->>'$.params.turn.error.type'='result' OR json_type(payload,'$.calaOutputRate')='object'))
                    OR (payload->>'$.method'='acp/event' AND
                        payload->>'$.params.event.params.update.sessionUpdate' IN ('usage_update','config_option_update'))
                ))
            ) ORDER BY id",
        )?;
        let mut rows = stmt.query(params![id, self.cursor])?;
        while let Some(row) = rows.next()? {
            let data: Value = serde_json::from_str(row.get_ref(2)?.as_str()?)?;
            self.observe(agent, row.get_ref(1)?.as_str()?, &data);
            self.cursor = row.get(0)?;
        }
        Ok(())
    }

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
                let window = data["configuration"]["context_window"].as_u64();
                if self.window != window {
                    self.sample = None;
                    self.window = window;
                }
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
        match (agent.protocol(), method) {
            (Protocol::Codex, "thread/tokenUsage/updated")
                if self.turn.as_deref().is_none_or(|id| p["turnId"] == id) =>
            {
                let usage = &p["tokenUsage"];
                self.sample = usage["last"]["totalTokens"].as_u64().map(|used| Sample {
                    used,
                    limit: positive(&usage["modelContextWindow"]),
                    claude_message: None,
                });
            }
            (Protocol::Codex, "thread/compacted") => self.sample = None,
            (Protocol::Codex, "item/completed") if p["item"]["type"] == "contextCompaction" => {
                self.sample = None
            }
            (Protocol::Claude, "claude/event") => {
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
            (Protocol::Claude, "turn/completed") => {
                let result = &p["turn"]["error"];
                if let Some(s) = &mut self.sample {
                    if let Some((model, turn)) = &s.claude_message {
                        if p["turn"]["id"] == *turn {
                            s.limit = positive(&result["modelUsage"][model]["contextWindow"])
                        }
                    }
                }
            }
            (Protocol::Acp, "acp/event") => {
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
    let baseline = if agent.protocol() == Protocol::Codex {
        12_000
    } else {
        0
    };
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
        self.read_session(|c, cache| {
            let task = Repository::task_on(c, id)?;
            let mut result = json!(task);
            add_metrics(
                c,
                cache,
                id,
                task.session.native_session_id.as_deref(),
                &task.session.agent,
                &mut result["session"],
            )?;
            Ok(result)
        })
    }

    // Context polls and steering need the current turn and live metrics
    // only. Avoid fetching the original prompt and all task configuration.
    pub(crate) fn task_metrics(&self, id: &str) -> Result<Value> {
        self.read_session(|c, cache| {
            let (thread, agent, turn): (Option<String>, String, Option<String>) = c
                .prepare_cached(
                    "SELECT provider_id,provider_name,active_turn_id FROM sessions WHERE task_id=?",
                )?
                .query_row([id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
            let mut result = json!({"session":{"active_turn_id":turn}});
            add_metrics(
                c,
                cache,
                id,
                thread.as_deref(),
                &agent,
                &mut result["session"],
            )?;
            Ok(result)
        })
    }
}

fn add_metrics(
    c: &Connection,
    cache: &mut ContextCache,
    id: &str,
    thread: Option<&str>,
    agent: &str,
    session: &mut Value,
) -> Result<()> {
    let (context, sample) = if let (Some(thread), Ok(agent)) = (thread, AgentKind::parse(agent)) {
        if let Some(state) = cache.get_mut(id).filter(|s| s.thread == thread) {
            state.advance(c, id, agent)?;
        } else {
            cache.insert(id.to_owned(), Context::restore(c, id, thread, agent)?);
        }
        let state = cache.peek(id).unwrap();
        let context = state
                .sample
                .as_ref()
                .map(|s| json!({"used_tokens":s.used,"limit_tokens":s.limit,"remaining_percent":s.limit.map(|limit| remaining_percent(agent,s.used,limit))}));
        (context, state.rate_sample)
    } else {
        (None, None)
    };
    if session["active_turn_id"].is_string() {
        if let Some(id) = crate::api::bot::schedules::turn_schedule(c, id)? {
            session["active_schedule"] = id.into();
        }
    }
    session["output_tokens_per_second"] = json!(sample.and_then(|s| s.rate()));
    session["output_rate"] = json!(sample);
    session["model_api_usage"] = json!(sample
        .filter(|s| s.basis == crate::agents::output_rate::Basis::ModelApi)
        .map(|s| s.usage));
    session["context_usage"] = json!(context);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remaining_percentage_matches_the_agent_window() {
        assert_eq!(remaining_percent(AgentKind::Codex, 32000, 200000), 89);
        assert_eq!(remaining_percent(AgentKind::Codex, 100, 200000), 100);
        for agent in [AgentKind::Agy, AgentKind::Claude, AgentKind::OpenCode] {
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
        let metrics = db.task_metrics(&task)?;
        let detail = db.task_detail(&task)?;
        assert!(metrics.get("prompt").is_none());
        for field in [
            "active_turn_id",
            "context_usage",
            "output_tokens_per_second",
            "model_api_usage",
            "output_rate",
        ] {
            assert_eq!(metrics["session"][field], detail["session"][field]);
        }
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
    fn cold_metrics_match_incremental_reads_during_gaps_and_model_changes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Db::open(&dir.path().join("db"), dir.path())?;
        let topic = db.topics().topic("inspiration", "Topic")?;
        let task = db
            .tasks()
            .task(&topic.id, "Task", "prompt", "ask_for_approval")?
            .id;
        db.tasks().bind_native_session(&task, "root")?;
        let start = |turn: &str, model: &str| {
            db.tasks().event(
                &task,
                "turn.started",
                json!({"thread_id":"root","turn_id":turn,"model":model}),
            )
        };
        let sample = |turn: &str, used: u64| {
            db.tasks().event(&task, "agent.frame", json!({
                "method":"thread/tokenUsage/updated",
                "params":{"threadId":"root","turnId":turn,"tokenUsage":{"last":{"totalTokens":used}}}
            }))
        };
        let check = |used: Option<u64>| -> Result<()> {
            let warm = db.task_metrics(&task)?;
            assert_eq!(
                warm["session"]["context_usage"]["used_tokens"].as_u64(),
                used
            );
            db.read_session(|_, cache| {
                cache.clear();
                Ok(())
            })?;
            assert_eq!(warm, db.task_metrics(&task)?);
            Ok(())
        };
        start("1", "a")?;
        sample("1", 17)?;
        check(Some(17))?;
        start("2", "a")?;
        start("3", "a")?;
        check(Some(17))?;
        sample("3", 41)?;
        db.tasks().event(
            &task,
            "agent.frame",
            json!({
                "method":"turn/completed",
                "params":{"threadId":"root","turn":{"id":"3","status":"completed"}},
                "calaOutputRate":{"basis":"native_response","output_tokens":30,"duration_ms":500}
            }),
        )?;
        check(Some(41))?;
        assert_eq!(
            db.task_metrics(&task)?["session"]["output_tokens_per_second"],
            60.
        );
        start("4", "a")?;
        sample("3", 999)?;
        check(Some(41))?;
        assert!(db.task_metrics(&task)?["session"]["output_rate"].is_null());
        start("5", "b")?;
        check(None)?;
        sample("5", 0)?;
        check(Some(0))?;
        db.tasks()
            .event(&task, "session.compact.clear", json!({"thread_id":"root"}))?;
        check(None)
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
        for agent in [AgentKind::OpenCode, AgentKind::Agy] {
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
