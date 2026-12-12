//! Turn-local measurement. Count only native output tokens and retain the denominator's meaning.
use super::{adapters::Meter as Measurement, AgentKind, ModelApiUsage};
use crate::agents::stdio::Protocol;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashSet,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Basis {
    ModelApi,
    ObservedActiveTurn,
    ObservedFinalStep,
    NativeResponse,
    NativeModelStep,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(crate) struct Sample {
    pub basis: Basis,
    #[serde(flatten)]
    pub usage: ModelApiUsage,
}

impl Sample {
    pub fn rate(self) -> Option<f64> {
        self.usage.rate()
    }
    pub fn claude(result: &Value) -> Option<Self> {
        Some(Self {
            basis: Basis::ModelApi,
            usage: super::model_api_sample(result)?,
        })
    }
    pub fn stored(value: &Value) -> Option<Self> {
        if value["type"] == "result" {
            Self::claude(value)
        } else {
            serde_json::from_value(value.clone()).ok()
        }
    }
    fn new(basis: Basis, output_tokens: u64, duration_ms: u64) -> Option<Self> {
        (duration_ms > 0).then_some(Self {
            basis,
            usage: ModelApiUsage {
                output_tokens,
                duration_ms,
            },
        })
    }
}

pub(crate) struct Meter {
    start: Instant,
    wall_ms: i64,
    paused: Duration,
    pause_start: Option<Instant>,
    blockers: HashSet<String>,
    saw_tool: bool,
    last_tool_active_ms: Option<u64>,
    codex_base: Option<u64>,
    codex_latest: Option<u64>,
    counter_reset: bool,
}

impl Meter {
    pub fn start(codex_base: Option<u64>) -> Self {
        Self {
            start: Instant::now(),
            wall_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as i64,
            paused: Duration::ZERO,
            pause_start: None,
            blockers: HashSet::new(),
            saw_tool: false,
            last_tool_active_ms: None,
            codex_base,
            codex_latest: None,
            counter_reset: false,
        }
    }
    pub fn blocking(&mut self, id: String, active: bool) {
        if active {
            if self.blockers.insert(id) && self.pause_start.is_none() {
                self.pause_start = Some(Instant::now());
            }
        } else if self.blockers.remove(&id) && self.blockers.is_empty() {
            if let Some(start) = self.pause_start.take() {
                self.paused += start.elapsed();
            }
        }
    }
    pub fn frame(&mut self, kind: AgentKind, method: &str, p: &Value) {
        if kind.protocol() == Protocol::Codex && method == "thread/tokenUsage/updated" {
            let u = &p["tokenUsage"];
            if let (Some(total), Some(last)) = (
                u["total"]["outputTokens"].as_u64(),
                u["last"]["outputTokens"].as_u64(),
            ) {
                if self.codex_latest.is_some_and(|prev| total < prev) || last > total {
                    self.counter_reset = true;
                }
                self.codex_base.get_or_insert(total.saturating_sub(last));
                self.codex_latest = Some(total);
            }
        }
        let tool =
            match kind.protocol() {
                Protocol::Codex if matches!(method, "item/started" | "item/completed") => {
                    let item = &p["item"];
                    match item["type"].as_str() {
                        Some(
                            "commandExecution"
                            | "fileChange"
                            | "mcpToolCall"
                            | "dynamicToolCall"
                            | "collabAgentToolCall"
                            | "webSearch"
                            | "imageGeneration",
                        ) => item["id"].as_str().map(|id| (id, method == "item/started")),
                        _ => None,
                    }
                }
                Protocol::Acp if method == "acp/event" => {
                    let u = &p["event"]["params"]["update"];
                    match u["sessionUpdate"].as_str() {
                        Some("tool_call" | "tool_call_update") => u["toolCallId"]
                            .as_str()
                            .and_then(|id| match u["status"].as_str() {
                                Some("completed" | "failed") => Some((id, false)),
                                Some("pending" | "in_progress") => Some((id, true)),
                                None if u["sessionUpdate"] == "tool_call" => Some((id, true)),
                                _ => None,
                            }),
                        _ => None,
                    }
                }
                _ => None,
            };
        if let Some((id, active)) = tool {
            self.saw_tool = true;
            self.last_tool_active_ms = None;
            self.blocking(format!("tool:{id}"), active);
            if !active && self.blockers.is_empty() {
                self.last_tool_active_ms = self
                    .start
                    .elapsed()
                    .checked_sub(self.paused)
                    .map(|d| d.as_millis() as u64);
            }
        }
    }
    pub async fn finish(&self, kind: AgentKind, thread: &str, turn: &Value) -> Option<Sample> {
        if turn["status"] != "completed" {
            return None;
        }
        let elapsed = self.start.elapsed().checked_sub(self.paused)?.as_millis() as u64;
        if kind.adapter().meter == Some(Measurement::FinalStep) {
            let thread = thread.to_owned();
            let since = self.wall_ms;
            if let Ok(Some(sample)) =
                tokio::task::spawn_blocking(move || open_code_step(&thread, since)).await
            {
                return Some(sample);
            }
        }
        if !self.blockers.is_empty() {
            return None;
        }
        let output = match kind.adapter().meter? {
            Measurement::Cumulative if !self.counter_reset => {
                self.codex_latest?.checked_sub(self.codex_base?)?
            }
            Measurement::Turn => turn["error"]["usage"]["outputTokens"].as_u64()?,
            Measurement::FinalStep => {
                let output = turn["error"]["usage"]["outputTokens"].as_u64()?;
                if self.saw_tool {
                    // ACP returns only the final assistant step. Match it to the interval
                    // after its preceding tool batch, not to all calls in this prompt.
                    return Sample::new(
                        Basis::ObservedFinalStep,
                        output,
                        elapsed.checked_sub(self.last_tool_active_ms?)?,
                    );
                }
                output
            }
            _ => return None,
        };
        Sample::new(Basis::ObservedActiveTurn, output, elapsed)
    }
}

// OpenCode 1.x ACP returns only the final assistant message's usage. Match its native step
// by session and dispatch time. Read a bounded projection, never an exported transcript.
fn open_code_step(thread: &str, since: i64) -> Option<Sample> {
    use rusqlite::{Connection, OpenFlags};
    let root = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::home_dir().map(|p| p.join(".local/share")))?;
    let db = Connection::open_with_flags(
        root.join("opencode/opencode.db"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .ok()?;
    db.busy_timeout(Duration::ZERO).ok()?;
    native_step(&db, thread, since)
}

fn native_step(db: &rusqlite::Connection, thread: &str, since: i64) -> Option<Sample> {
    let (output,reasoning,start,first,streamed,end,tool):(u64,u64,i64,Option<i64>,Option<i64>,i64,bool)=db.query_row(
        "SELECT m.data->>'$.tokens.output',m.data->>'$.tokens.reasoning',m.data->>'$.time.created',
        m.data->>'$.time.firstToken',m.data->>'$.time.streamed',m.data->>'$.time.completed',
        EXISTS(SELECT 1 FROM part p WHERE p.session_id=m.session_id AND p.message_id=m.id AND p.data->>'$.type'='tool')
        FROM message m WHERE m.session_id=?1 AND m.data->>'$.role'='assistant' AND m.data->>'$.time.created'>=?2
        ORDER BY m.time_created DESC,m.id DESC LIMIT 1",rusqlite::params![thread,since],
        |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?))).ok()?;
    if tool || end <= start {
        return None;
    }
    let (basis, ms) = match (first, streamed) {
        (Some(a), Some(b)) if start <= a && a < b && b <= end => (Basis::NativeResponse, b - a),
        _ => (Basis::NativeModelStep, end - start),
    };
    Sample::new(basis, output.checked_add(reasoning)?, ms.try_into().ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn codex_counts_new_output_once_and_excludes_waits() {
        let mut meter = Meter::start(Some(100));
        meter.start -= Duration::from_secs(5);
        meter.paused = Duration::from_secs(3);
        for (total, last) in [(100, 9), (102, 2), (102, 2), (108, 6)] {
            meter.frame(AgentKind::Codex,"thread/tokenUsage/updated",&json!({"tokenUsage":{"total":{"outputTokens":total},"last":{"outputTokens":last}}}));
        }
        let done = json!({"status":"completed"});
        let sample = meter.finish(AgentKind::Codex, "t", &done).await.unwrap();
        assert_eq!(sample.usage.output_tokens, 8);
        assert!((2000..2500).contains(&sample.usage.duration_ms));
        meter.blocking("pending".into(), true);
        assert!(meter.finish(AgentKind::Codex, "t", &done).await.is_none());
        meter.blocking("pending".into(), false);
        meter.frame(
            AgentKind::Codex,
            "thread/tokenUsage/updated",
            &json!({"tokenUsage":{"total":{"outputTokens":1},"last":{"outputTokens":1}}}),
        );
        assert!(meter.finish(AgentKind::Codex, "t", &done).await.is_none());
    }

    #[tokio::test]
    async fn acp_final_step_is_not_divided_by_previous_model_or_tool_time() {
        let mut meter = Meter::start(None);
        meter.start -= Duration::from_secs(10);
        meter.saw_tool = true;
        meter.last_tool_active_ms = Some(8000);
        let result = json!({"status":"completed","error":{"stopReason":"end_turn","usage":{"outputTokens":200}}});
        let sample = meter
            .finish(AgentKind::OpenCode, "nonexistent-test-session", &result)
            .await
            .unwrap();
        assert_eq!(sample.basis, Basis::ObservedFinalStep);
        assert!((2000..2500).contains(&sample.usage.duration_ms));
        assert_eq!(sample.usage.output_tokens, 200);
    }
    #[test]
    fn opencode_uses_matching_step_and_native_stream_boundaries() -> anyhow::Result<()> {
        let db = rusqlite::Connection::open_in_memory()?;
        db.execute_batch("CREATE TABLE message(id,session_id,time_created,data);CREATE TABLE part(message_id,session_id,data);")?;
        let row = json!({"role":"assistant","time":{"created":50,"firstToken":60,"streamed":90,"completed":100},"tokens":{"output":2,"reasoning":1}});
        db.execute(
            "INSERT INTO message VALUES('m','t',50,?)",
            [row.to_string()],
        )?;
        assert!(native_step(&db, "t", 51).is_none());
        assert!(native_step(&db, "other", 10).is_none());
        let sample = native_step(&db, "t", 50).unwrap();
        assert_eq!(sample.basis, Basis::NativeResponse);
        assert_eq!(sample.rate(), Some(100.0));
        db.execute(
            "UPDATE message SET data=json_remove(data,'$.time.firstToken')",
            [],
        )?;
        assert_eq!(
            native_step(&db, "t", 50).unwrap().basis,
            Basis::NativeModelStep
        );
        db.execute("INSERT INTO part VALUES('m','t','{\"type\":\"tool\"}')", [])?;
        assert!(native_step(&db, "t", 50).is_none());
        Ok(())
    }
}
