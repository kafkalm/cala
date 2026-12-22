//! An idle timeout releases a dedicated process, never the conversation.
use super::{Action, Control, Sessions};
use serde_json::Value;
use std::collections::HashSet;
use tokio::sync::mpsc;

// All producers enqueue while holding the registry lock. Commands accepted
// during process teardown either wake this runtime, or find no entry and
// launch a fresh one. Nothing waits in memory after an idle retirement.
pub(super) fn retire(
    sessions: &Sessions,
    task: &str,
    rx: &mut mpsc::Receiver<Control>,
) -> Option<Action> {
    let mut sessions = sessions.lock().unwrap();
    while let Ok(control) = rx.try_recv() {
        match control.action {
            action @ (Action::Start(_) | Action::Compact(_) | Action::Switch(_)) => {
                return Some(action);
            }
            action => {
                if let Some(reply) = control.reply {
                    let _ = reply.send(match action {
                        Action::Predict(_) => Ok(Value::Null),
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
            assert!(retire(&sessions, &task, &mut rx).is_none());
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
            matches!(retire(&sessions, "task", &mut rx), Some(Action::Start(p)) if p=="queued")
        );
        assert!(sessions.lock().unwrap().contains_key("task"));
        assert!(matches!(rx.try_recv().unwrap().action, Action::Interrupt));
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
        tasks.observe("a", &acp("in_progress"));
        assert!(tasks.active());
        tasks.observe("a", &acp("completed"));
        assert!(!tasks.active());
    }
}
