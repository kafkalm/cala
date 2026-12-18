//! A native agent receives a process-local identity. The CLI uses ordinary
//! Core endpoints. The client-provided task ID never grants Commander rights.
use crate::{task::Task, App};
#[cfg(not(unix))]
use anyhow::Context;
use anyhow::Result;
use axum::http::Method;
use serde_json::Value;
use std::{
    collections::HashMap,
    env,
    sync::{Arc, Mutex},
};
type Environment = Vec<(String, String)>;

#[derive(Clone)]
pub(crate) struct Identity {
    pub task: String,
    commander: bool,
}
pub(crate) type Sessions = Mutex<HashMap<String, Identity>>;

pub(crate) struct Lease {
    app: Arc<App>,
    token: String,
    #[cfg(unix)]
    _server: cala_core::session_pipe::Server,
}
impl Drop for Lease {
    fn drop(&mut self) {
        self.app.cli_sessions.lock().unwrap().remove(&self.token);
    }
}

fn inject(app: &Arc<App>, env: &mut Environment, role: &str, token: &str) -> Result<Lease> {
    env.push(("CALA_ROLE".into(), role.into()));
    #[cfg(unix)]
    let server = {
        use axum::{
            extract::Request,
            http::{header, HeaderValue},
            middleware,
        };
        let auth = HeaderValue::from_str(&format!("Bearer {token}"))?;
        let router = crate::api::router(app.clone()).layer(middleware::map_request(
            move |mut req: Request| {
                req.headers_mut()
                    .insert(header::AUTHORIZATION, auth.clone());
                async move { req }
            },
        ));
        let server = cala_core::session_pipe::Server::start(router)?;
        // Publish just one executable. A single-binary SSH installation can
        // serve the identical CLI through its argv[0] entry point.
        let core = env::current_exe()?;
        let cli = core.with_file_name("cala");
        std::os::unix::fs::symlink(
            if cli.is_file() { cli } else { core },
            server.path().join("cala"),
        )?;
        env.push((
            "CALA_CLI_DIR".into(),
            server.path().to_string_lossy().into_owned(),
        ));
        server
    };
    #[cfg(not(unix))]
    env.extend([
        (
            "CALA_URL".into(),
            app.feishu
                .url
                .get()
                .context("Core URL unavailable")?
                .clone(),
        ),
        ("CALA_TOKEN".into(), token.into()),
    ]);
    Ok(Lease {
        app: app.clone(),
        token: token.into(),
        #[cfg(unix)]
        _server: server,
    })
}

pub(crate) fn task(app: &Arc<App>, env: &mut Environment, t: &Task) -> Result<Lease> {
    let (project, space, worker): (String, String, bool) = app.db.0.lock().unwrap().query_row(
        "SELECT o.project_id, sp.space_id, EXISTS(
             SELECT 1 FROM racers x JOIN races r ON r.id=x.race
             WHERE x.task=?2 AND r.commander IS NOT NULL
         ) FROM topics o JOIN space_projects sp ON sp.project_id=o.project_id WHERE o.id=?1",
        [&t.topic_id, &t.id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    let role = if t.orchestrate {
        "commander"
    } else if worker || t.orchestration_id.is_some() {
        "worker"
    } else {
        "task"
    };
    let token = format!("session-{}", uuid::Uuid::new_v4());
    let lease = inject(app, env, role, &token)?;
    env.extend([
        ("CALA_TASK_ID".into(), t.id.clone()),
        ("CALA_SESSION_ID".into(), t.session.id.clone()),
        ("CALA_TOPIC_ID".into(), t.topic_id.clone()),
        ("CALA_PROJECT_ID".into(), project),
        ("CALA_SPACE_ID".into(), space),
    ]);
    let identity = Identity {
        task: t.id.clone(),
        commander: t.orchestrate,
    };
    app.cli_sessions
        .lock()
        .unwrap()
        .insert(token.clone(), identity);
    Ok(lease)
}

pub(crate) fn bot(
    app: &Arc<App>,
    env: &mut Environment,
    token: &str,
    settings: &Value,
) -> Result<Lease> {
    for (field, name) in [
        ("flow", "CALA_FLOW_ID"),
        ("space", "CALA_SPACE_ID"),
        ("project", "CALA_PROJECT_ID"),
    ] {
        if let Some(value) = settings[field].as_str() {
            env.push((name.into(), value.into()));
        }
    }
    inject(app, env, "bot", token)
}

impl Identity {
    pub fn permits(&self, method: &Method, path: &str) -> bool {
        let Some(path) = path.strip_prefix("/v1/") else {
            return false;
        };
        let parts = path.split('/').collect::<Vec<_>>();
        match (method, parts.as_slice()) {
            (&Method::GET, ["tasks", task, "session", "history"] | ["tasks", task]) => {
                *task == self.task
            }
            (
                &Method::POST,
                ["tasks", task, "dispatches" | "races"] | ["tasks", task, "dispatches", "rework"],
            )
            | (&Method::GET, ["tasks", task, "delegations", _]) => {
                self.commander && *task == self.task
            }
            (&Method::GET, ["races", _]) | (&Method::POST, ["races", _, "adopt"]) => self.commander,
            // The existing "Connect with an agent" flow uses the local connector CLI.
            (&Method::GET, ["connection-catalog"] | ["connectors", "installations"]) => true,
            (&Method::GET | &Method::POST, ["connectors", "feishu" | "slack", "setup"]) => true,
            _ => false,
        }
    }
}

// Keep role-specific instructions in the packaged Skill, including in builds
// with no source checkout. Only load the section the agent can actually use.
pub(crate) fn instructions(env: &Environment) -> Option<String> {
    let role = &env.iter().find(|(k, _)| k == "CALA_ROLE")?.1;
    let skill = cala_core::SKILL.split_once("# Cala\n")?.1;
    let (intro, sections) = skill.split_once("## Task sessions")?;
    let (tasks, bot) = sections.split_once("## Workspace and Cala Bot")?;
    let section = match role.as_str() {
        "commander" => tasks,
        "bot" => bot,
        _ => tasks.split_once("## Commander")?.0,
    };
    Some(format!(
        "Cala Skill ({role}). Run `cala skill` for the full reference. {}\n{}",
        intro.trim(),
        section.trim()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caller_scope_is_independent_of_cli_arguments() {
        let mut identity = Identity {
            task: "a".into(),
            commander: false,
        };
        assert!(identity.permits(&Method::GET, "/v1/tasks/a/session/history"));
        assert!(!identity.permits(&Method::GET, "/v1/tasks/b/session/history"));
        assert!(!identity.permits(&Method::POST, "/v1/tasks/a/dispatches"));
        assert!(!identity.permits(&Method::POST, "/v1/races/q/adopt"));
        identity.commander = true;
        assert!(identity.permits(&Method::POST, "/v1/tasks/a/dispatches"));
        assert!(!identity.permits(&Method::POST, "/v1/tasks/b/dispatches"));
        assert!(!identity.permits(&Method::POST, "/v1/tasks/a/requests/1/respond"));
        assert!(!identity.permits(&Method::GET, "/v1/hosts/other/tasks/a/session/history"));
    }

    #[test]
    fn role_guides_come_from_the_bundled_skill() {
        assert!(instructions(&vec![]).is_none());
        for role in ["commander", "task", "worker", "bot"] {
            let section = instructions(&vec![("CALA_ROLE".into(), role.into())]).unwrap();
            assert!(section.contains("cala context"));
            assert_eq!(section.contains("cala task dispatch"), role == "commander");
            assert_eq!(section.contains("cala bot attention"), role == "bot");
            assert_eq!(section.contains("client_settings"), role == "bot");
            assert_eq!(section.contains("cala task read --limit"), role != "bot");
            assert_eq!(section.contains("`visualize`"), role != "bot");
            assert_eq!(section.contains("cala task read TASK"), role == "bot");
            assert_eq!(section.contains("cala connector status"), role != "bot");
        }
    }
}
