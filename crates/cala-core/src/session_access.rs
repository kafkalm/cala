//! Shared by Core authorization and the CLI's role-specific help.
use reqwest::Method;

pub fn schedule(method: &Method, parts: &[&str]) -> bool {
    let parts = match parts {
        ["bot", "schedules", ..] => &parts[1..],
        _ => parts,
    };
    matches!(
        (method, parts),
        (
            &Method::GET,
            ["schedules"]
                | ["schedules", _]
                | ["schedules", _, "runs"]
                | ["schedule-runs"]
                | ["schedule-runs", _]
        ) | (&Method::POST, ["schedules"] | ["schedules", _, "run"])
            | (&Method::DELETE, ["schedules", _])
    )
}

pub fn permits(method: &Method, path: &str, own: &str, commander: bool) -> bool {
    let Some(path) = path.strip_prefix("/v1/") else {
        return false;
    };
    let parts = path.split('/').collect::<Vec<_>>();
    match (method, parts.as_slice()) {
        (
            &Method::GET,
            ["providers" | "spaces" | "project-sessions" | "topics" | "tasks" | "agents"
            | "orchestrations"]
            | ["spaces", _, "snapshot"]
            | ["agents", _, "models"]
            | ["tasks" | "orchestrations" | "races", _]
            | ["topics", _, "changes"]
            | ["tasks", _, "requests" | "changes" | "files" | "file" | "result"]
            | ["tasks", _, "session", "context" | "history" | "compact" | "config"]
            | ["bot", "jobs", _, "wait"]
            | ["connection-catalog"]
            | ["connectors", "installations"],
        ) => true,
        (
            &Method::POST,
            ["tasks" | "topics" | "providers"]
            | ["topics", "start"]
            | ["topics", _, "run" | "races"]
            | ["tasks", _, "run" | "reply" | "steer" | "interrupt" | "resume" | "restore"]
            | ["tasks", _, "session", "compact"]
            | ["bot", "ask"],
        ) => true,
        (
            &Method::POST,
            ["tasks", task, "dispatches" | "races"] | ["tasks", task, "dispatches", "rework"],
        )
        | (&Method::GET, ["tasks", task, "delegations", _]) => commander && *task == own,
        (&Method::PATCH, ["tasks", _, "session", "config"]) | (&Method::DELETE, ["tasks", _]) => {
            true
        }
        (&Method::POST, ["races", _, "adopt"]) => commander,
        (&Method::GET | &Method::POST, ["connectors", "feishu" | "slack", "setup"]) => true,
        _ => schedule(method, &parts),
    }
}
