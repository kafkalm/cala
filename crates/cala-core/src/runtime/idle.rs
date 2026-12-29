//! An idle timeout releases a dedicated process, never the conversation.
use super::{Action, Control, Sessions};
use serde_json::Value;
use std::collections::HashSet;
use std::time::Duration;
use tokio::{sync::mpsc, time::Instant};

#[derive(Default)]
pub(super) struct Deadline {
    due: Option<Instant>,
    retry: u64,
}
impl Deadline {
    pub fn update(&mut self, idle: bool, timeout: Duration) -> Option<Instant> {
        if !idle {
            *self = Self::default();
            return None;
        }
        if self.due.is_none() {
            self.due = Instant::now().checked_add(timeout);
        }
        self.due
    }
    pub fn expedite(&mut self) {
        if self.retry == 0 && self.due.is_some() {
            self.due = Some(Instant::now());
        }
    }
    pub fn defer(&mut self) {
        self.retry = (self.retry * 2).clamp(30, 300);
        self.due = Some(Instant::now() + Duration::from_secs(self.retry));
    }
    pub fn retrying(&self) -> bool {
        self.retry > 0
    }
    pub fn expired(&self) -> bool {
        self.due.is_some_and(|due| due <= Instant::now())
    }
}

// All producers enqueue while holding the registry lock. Commands accepted
// during process teardown either wake this runtime, or find no entry and
// launch a fresh one. Nothing waits in memory after an idle retirement.
pub(super) fn retire(
    sessions: &Sessions,
    task: &str,
    rx: &mut mpsc::Receiver<Control>,
    clear: impl Fn() -> anyhow::Result<Value>,
) -> Option<Control> {
    let mut sessions = sessions.lock().unwrap();
    while let Ok(control) = rx.try_recv() {
        match control.action {
            Action::Start(_) | Action::Compact(_) | Action::Switch(_) | Action::Continue(_) => {
                return Some(control);
            }
            action => {
                if let Some(reply) = control.reply {
                    let _ = reply.send(match action {
                        Action::Predict(_) | Action::ContextUsage => Ok(Value::Null),
                        Action::Clear => clear(),
                        _ => Err(anyhow::anyhow!("No active turn")),
                    });
                }
            }
        }
    }
    sessions.remove(task);
    None
}

// Native background agents can run entirely inside the provider process.
#[derive(Default)]
pub(super) struct Background(HashSet<String>);
impl Background {
    pub fn active(&self) -> bool {
        !self.0.is_empty()
    }

    fn set(&mut self, id: &str, running: bool) {
        if running {
            self.0.insert(id.into());
        } else {
            self.0.remove(id);
        }
    }

    pub fn observe(&mut self, thread: &str, frame: &Value) {
        let p = &frame["params"];
        match frame["method"].as_str() {
            Some("claude/event") => {
                let event = &p["event"];
                if let Some(id) = event["task_id"].as_str() {
                    match event["subtype"].as_str() {
                        Some("task_started" | "task_progress") => self.set(id, true),
                        Some("task_notification") => self.set(id, false),
                        _ => {}
                    }
                }
            }
            Some("acp/requestApproval") => {
                // ACP may report the pending tool before it asks for permission.
                if let Some(id) = p["toolCall"]["toolCallId"].as_str() {
                    self.set(id, false);
                }
            }
            Some("acp/event") => {
                let update = &p["event"]["params"]["update"];
                if let Some(id) = update["toolCallId"].as_str() {
                    match update["status"].as_str() {
                        Some("pending" | "in_progress") => self.set(id, true),
                        Some("completed" | "failed") => self.set(id, false),
                        _ => {}
                    }
                }
            }
            Some("item/completed") => {
                if let Some(states) = p["item"]["agentsStates"].as_object() {
                    for (id, state) in states {
                        self.set(
                            id,
                            matches!(state["status"].as_str(), Some("pendingInit" | "running")),
                        );
                    }
                }
            }
            Some(
                method @ ("turn/started"
                | "turn/completed"
                | "thread/closed"
                | "thread/status/changed"),
            ) => {
                if let Some(id) = p["threadId"].as_str().filter(|id| *id != thread) {
                    self.set(
                        id,
                        method == "turn/started" || p["status"]["type"] == "active",
                    );
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reading_does_not_extend_the_deadline_or_skip_backoff() {
        let mut d = Deadline::default();
        let ttl = Duration::from_secs(600);
        let first = d.update(true, ttl).unwrap();
        for _ in 0..100 {
            assert_eq!(d.update(true, ttl), Some(first));
        }
        d.expedite();
        assert!(d.expired());
        for seconds in [30, 60, 120, 240, 300, 300] {
            d.defer();
            d.expedite();
            assert_eq!(d.retry, seconds);
            assert!(!d.expired());
        }
        assert!(d.update(false, ttl).is_none());
        assert!(d.update(true, ttl).unwrap() > first);
    }
    #[test]
    fn retire_detaches_idle_sessions_even_when_polled() {
        let sessions = Sessions::default();
        for id in 0..10_000 {
            let (tx, mut rx) = mpsc::channel(32);
            let (reply, mut response) = tokio::sync::oneshot::channel();
            tx.try_send(Control {
                action: Action::Predict("last".into()),
                reply: Some(reply),
            })
            .unwrap();
            let task = id.to_string();
            sessions.lock().unwrap().insert(task.clone(), tx);
            assert!(retire(&sessions, &task, &mut rx, || unreachable!()).is_none());
            assert_eq!(response.try_recv().unwrap().unwrap(), Value::Null);
            assert!(rx.is_closed());
        }
        assert!(sessions.lock().unwrap().is_empty());
    }

    #[test]
    fn retirement_preserves_accepted_work_in_order() {
        let sessions = Sessions::default();
        let (tx, mut rx) = mpsc::channel(32);
        for action in [Action::Start("queued".into()), Action::Interrupt] {
            tx.try_send(Control {
                action,
                reply: None,
            })
            .unwrap();
        }
        sessions.lock().unwrap().insert("task".into(), tx);
        assert!(
            matches!(retire(&sessions, "task", &mut rx,||unreachable!()).map(|c|c.action), Some(Action::Start(p)) if p=="queued")
        );
        assert!(sessions.lock().unwrap().contains_key("task"));
        assert!(matches!(rx.try_recv().unwrap().action, Action::Interrupt));
    }

    #[test]
    fn clear_in_the_closing_queue_is_acknowledged_before_the_next_start() {
        for _ in 0..100 {
            let sessions = Sessions::default();
            let (tx, mut rx) = mpsc::channel(2);
            let (reply, mut ack) = tokio::sync::oneshot::channel();
            tx.try_send(Control {
                action: Action::Clear,
                reply: Some(reply),
            })
            .unwrap();
            tx.try_send(Control {
                action: Action::Start("next".into()),
                reply: None,
            })
            .unwrap();
            sessions.lock().unwrap().insert("task".into(), tx);
            let next = retire(&sessions, "task", &mut rx, || Ok(json!("cleared"))).unwrap();
            assert_eq!(ack.try_recv().unwrap().unwrap(), json!("cleared"));
            assert!(matches!(next.action, Action::Start(_)));
            assert!(retire(&sessions, "task", &mut rx, || unreachable!()).is_none());
        }
    }

    #[test]
    fn completing_the_parent_does_not_retire_a_child() {
        let mut tasks = Background::default();
        tasks.observe("a", &json!({"method":"item/completed","params":{"item":{"agentsStates":{"b":{"status":"running"}}}}}));
        tasks.observe(
            "a",
            &json!({"method":"turn/completed","params":{"threadId":"a"}}),
        );
        assert!(tasks.active());
        tasks.observe("a", &json!({"method":"thread/status/changed","params":{"threadId":"b","status":{"type":"idle"}}}));
        assert!(!tasks.active());
    }

    #[test]
    fn only_the_matching_background_event_clears_a_pin() {
        let mut tasks = Background::default();
        let claude = |id: &str, subtype: &str| json!({"method":"claude/event","params":{"event":{"task_id":id,"subtype":subtype}}});
        tasks.observe("a", &claude("1", "task_started"));
        tasks.observe("a", &claude("2", "task_notification"));
        assert!(tasks.active());
        tasks.observe("a", &claude("1", "task_notification"));
        assert!(!tasks.active());

        let acp = |status: &str| json!({"method":"acp/event","params":{"event":{"params":{"update":{"toolCallId":"t","status":status}}}}});
        tasks.observe("a", &acp("pending"));
        tasks.observe(
            "a",
            &json!({"method":"acp/requestApproval","params":{"toolCall":{"toolCallId":"t"}}}),
        );
        assert!(!tasks.active());
        tasks.observe("a", &acp("in_progress"));
        assert!(tasks.active());
        tasks.observe("a", &acp("completed"));
        assert!(!tasks.active());
    }
}
