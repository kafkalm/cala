use crate::runtime::{Action, Control};
use crate::App;
use serde_json::json;
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};
#[derive(Debug)]
pub enum CommandError {
    Unavailable(String),
    Conflict(String),
    Timeout(String),
    Invalid(anyhow::Error),
}
impl From<anyhow::Error> for CommandError {
    fn from(e: anyhow::Error) -> Self {
        Self::Invalid(e)
    }
}
type CommandResult = Result<serde_json::Value, CommandError>;
pub(crate) fn launch(app: Arc<App>, id: String, prompt: Option<String>) -> CommandResult {
    launch_turn(app, id, prompt, false)
}
pub(crate) fn launch_turn(
    app: Arc<App>,
    id: String,
    prompt: Option<String>,
    dispatch: bool,
) -> CommandResult {
    let shutdown = app.shutdown.subscribe();
    if *shutdown.borrow() {
        return Err(CommandError::Unavailable("Host is shutting down".into()));
    }
    let mut sessions = app.sessions.lock().unwrap();
    // Keep claim + enqueue atomic with runtime cleanup and competing starts.
    let existing = sessions.get(&id).cloned();
    if existing.as_ref().is_some_and(|tx| tx.capacity() == 0) {
        return Err(CommandError::Conflict(
            "Session command queue is full".into(),
        ));
    }
    let work = app
        .db
        .tasks()
        .claim(&id, prompt.as_deref(), dispatch)
        .map_err(conflict)?;
    let message = work.1.clone();
    let sender = if let Some(sender) = existing {
        sender
    } else {
        let (tx, rx) = mpsc::channel(32);
        sessions.insert(id.clone(), tx.clone());
        tokio::spawn(crate::runtime::run(
            app.clone(),
            id.clone(),
            work,
            rx,
            shutdown,
        ));
        tx
    };
    if sender
        .try_send(Control {
            action: Action::Start(message),
            reply: None,
        })
        .is_err()
    {
        app.db.tasks().finish(
            &id,
            "failed",
            json!({"error":"Session closed before submission"}),
        )?;
        return Err(CommandError::Conflict(
            "Session closed; refresh before retrying".into(),
        ));
    }
    Ok(json!(app.db.tasks().get_task(&id)?))
}
pub(crate) fn conflict(error: impl std::fmt::Display) -> CommandError {
    CommandError::Conflict(error.to_string())
}
pub(crate) async fn command(app: &App, id: &str, action: Action) -> CommandResult {
    let sender = app
        .sessions
        .lock()
        .unwrap()
        .get(id)
        .cloned()
        .ok_or_else(|| conflict("No live session"))?;
    let (tx, rx) = oneshot::channel();
    sender
        .try_send(Control {
            action,
            reply: Some(tx),
        })
        .map_err(|_| conflict("Session closed or busy"))?;
    let response = tokio::time::timeout(std::time::Duration::from_secs(45), rx)
        .await
        .map_err(|_| {
            CommandError::Timeout(
                "Delivery unknown; refresh state, do not automatically retry".into(),
            )
        })?
        .map_err(|_| conflict("Session closed; refresh state"))?
        .map_err(conflict)?;
    Ok(response)
}
