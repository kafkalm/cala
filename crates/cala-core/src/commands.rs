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
    launch_claim(app, id, |repo, id| {
        repo.claim(id, prompt.as_deref(), dispatch)
    })
}

pub(crate) fn resume_interrupted(app: Arc<App>, id: String) -> CommandResult {
    launch_claim(app, id, |repo, id| repo.resume_interrupted(id))
}

fn launch_claim(
    app: Arc<App>,
    id: String,
    claim: impl FnOnce(
        &crate::task::repository::Repository<'_>,
        &str,
    ) -> anyhow::Result<crate::task::handoff::Work>,
) -> CommandResult {
    let mut sessions = app.sessions.lock().unwrap();
    if *app.shutdown.borrow() {
        return Err(CommandError::Unavailable("Host is shutting down".into()));
    }
    if sessions.get(&id).is_some_and(|tx| tx.capacity() == 0) {
        return Err(conflict("Session command queue is full"));
    }
    let work = claim(&app.db.tasks(), &id).map_err(conflict)?;
    enqueue_start(&app, &mut sessions, &id, work)?;
    Ok(json!(app.db.tasks().get_task(&id)?))
}

pub(crate) fn start_topic(
    app: &Arc<App>,
    input: &crate::topic::NewTopic,
    worker: &crate::task::agent_choice::AgentChoice,
    key: Option<&str>,
) -> CommandResult {
    let mut sessions = app.sessions.lock().unwrap();
    if *app.shutdown.borrow() {
        return Err(CommandError::Unavailable("Host is shutting down".into()));
    }
    let (id, response, work) = app.db.topics().start(input, worker, &app.data, key)?;
    enqueue_start(app, &mut sessions, &id, work)?;
    Ok(response)
}

fn enqueue_start(
    app: &Arc<App>,
    sessions: &mut std::collections::HashMap<String, mpsc::Sender<Control>>,
    id: &str,
    work: crate::task::handoff::Work,
) -> Result<(), CommandError> {
    let message = work.1.clone();
    let sender = sessions
        .get(id)
        .cloned()
        .unwrap_or_else(|| spawn_session(app, sessions, id, work, app.shutdown.subscribe()));
    if sender
        .try_send(Control {
            action: Action::Start(message),
            reply: None,
        })
        .is_err()
    {
        app.db.tasks().finish(
            id,
            "failed",
            json!({"error":"Session closed before submission"}),
        )?;
        return Err(CommandError::Conflict(
            "Session closed; refresh before retrying".into(),
        ));
    }
    Ok(())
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
fn spawn_session(
    app: &Arc<App>,
    sessions: &mut std::collections::HashMap<String, mpsc::Sender<Control>>,
    id: &str,
    work: crate::task::handoff::Work,
    shutdown: tokio::sync::watch::Receiver<bool>,
) -> mpsc::Sender<Control> {
    let (tx, rx) = mpsc::channel(32);
    sessions.insert(id.to_owned(), tx.clone());
    tokio::spawn(crate::runtime::run(
        app.clone(),
        id.to_owned(),
        work,
        rx,
        shutdown,
    ));
    tx
}
