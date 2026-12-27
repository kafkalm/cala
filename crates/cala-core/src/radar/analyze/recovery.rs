//! Only Radar's read-only classifier can be replayed. A turn may run for as
//! long as it keeps producing output. Idle transports may still send heartbeats.
use super::Result;
use serde_json::Value;
use std::{future::Future, time::Duration};
use tokio::sync::Notify;

#[derive(Default)]
pub(super) struct Progress {
    usage: u64,
    pub signal: std::sync::Arc<Notify>,
}

impl Progress {
    pub fn observe(&mut self, frame: &Value) {
        let p = &frame["params"];
        let event = &p["event"];
        let update = &event["params"]["update"];
        let text = |v: &Value| v.as_str().is_some_and(|s| !s.is_empty());
        let advanced = match frame["method"].as_str() {
            Some(
                "item/agentMessage/delta"
                | "item/reasoning/textDelta"
                | "item/reasoning/summaryTextDelta",
            ) => text(&p["delta"]),
            Some("item/completed") => {
                p["item"]["type"] == "agentMessage" && text(&p["item"]["text"])
            }
            Some("thread/tokenUsage/updated") => {
                self.advance(&p["tokenUsage"]["total"]["outputTokens"])
            }
            Some("acp/event") => match update["sessionUpdate"].as_str() {
                Some("agent_message_chunk" | "agent_thought_chunk") => {
                    update["_meta"]["pi"]["notice"] != "auto_retry"
                        && text(&update["content"]["text"])
                }
                Some("usage_update") => self.advance(&update["used"]),
                _ => false,
            },
            Some("claude/event") => match event["type"].as_str() {
                Some("assistant") => event["message"]["content"]
                    .as_array()
                    .is_some_and(|blocks| {
                        blocks
                            .iter()
                            .any(|b| text(&b["text"]) || text(&b["thinking"]))
                    }),
                Some("stream_event") => {
                    let delta = &event["event"]["delta"];
                    text(&delta["text"]) || text(&delta["thinking"])
                }
                _ => false,
            },
            _ => false,
        };
        if advanced {
            self.signal.notify_one();
        }
    }

    fn advance(&mut self, value: &Value) -> bool {
        let current = value.as_u64().unwrap_or(0);
        if current <= self.usage {
            return false;
        }
        self.usage = current;
        true
    }
}

// None means no observable progress. Dropping the request releases only this
// temporary classifier. The caller retains all input rows for a smaller retry.
pub(super) async fn monitor(
    request: impl Future<Output = Result<String>>,
    progress: &Notify,
    quiet: Duration,
) -> Result<Option<String>> {
    tokio::pin!(request);
    loop {
        tokio::select! {
            biased;
            answer = &mut request => return answer.map(Some),
            _ = progress.notified() => {},
            _ = tokio::time::sleep(quiet) => return Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio::time::{sleep, Instant};

    #[tokio::test(start_paused = true)]
    async fn progress_renews_even_after_many_idle_windows() {
        let mut progress = Progress::default();
        let signal = progress.signal.clone();
        let request = async {
            for _ in 0..30 {
                sleep(Duration::from_secs(100)).await;
                progress.observe(
                    &json!({"method":"item/reasoning/textDelta","params":{"delta":"more"}}),
                );
            }
            Ok("finished".into())
        };
        assert_eq!(
            monitor(request, &signal, Duration::from_secs(120))
                .await
                .unwrap()
                .as_deref(),
            Some("finished")
        );
    }

    #[tokio::test(start_paused = true)]
    async fn heartbeats_and_repeated_usage_never_keep_a_stuck_turn_alive() {
        let mut progress = Progress::default();
        let signal = progress.signal.clone();
        let start = Instant::now();
        let request = async {
            for _ in 0..10 {
                sleep(Duration::from_secs(40)).await;
                progress.observe(&json!({"method":"heartbeat"}));
                progress.observe(&json!({"method":"thread/tokenUsage/updated","params":{"tokenUsage":{"total":{"outputTokens":10}}}}));
            }
            Ok("too late".into())
        };
        assert!(monitor(request, &signal, Duration::from_secs(120))
            .await
            .unwrap()
            .is_none());
        assert_eq!(start.elapsed().as_secs(), 160);
    }
}
