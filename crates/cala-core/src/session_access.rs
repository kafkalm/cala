//! Shared by Core authorization and the CLI's role-specific help.
use reqwest::Method;

pub fn permits(method: &Method, path: &str, own: &str, commander: bool) -> bool {
    let Some(path) = path.strip_prefix("/v1/") else {
        return false;
    };
    let parts = path.split('/').collect::<Vec<_>>();
    match (method, parts.as_slice()) {
        (
            &Method::GET,
            ["spaces" | "project-sessions" | "topics" | "tasks" | "agents" | "orchestrations"]
            | ["spaces", _, "snapshot"]
            | ["agents", _, "models"]
            | ["tasks" | "orchestrations" | "races", _]
            | ["tasks", _, "requests" | "changes" | "files" | "result"]
            | ["tasks", _, "session", "context" | "history" | "compact" | "config"]
            | ["bot", "jobs", _, "wait"]
            | ["connection-catalog"]
            | ["connectors", "installations"],
        ) => true,
        (
            &Method::POST,
            ["tasks" | "topics"]
            | ["topics", "start"]
            | ["topics", _, "run" | "races"]
            | ["tasks", _, "run" | "reply" | "steer" | "interrupt" | "resume"]
            | ["bot", "ask"],
        ) => true,
        (
            &Method::POST,
            ["tasks", task, "dispatches" | "races"] | ["tasks", task, "dispatches", "rework"],
        )
        | (&Method::GET, ["tasks", task, "delegations", _]) => commander && *task == own,
        (&Method::POST, ["races", _, "adopt"]) => commander,
        (&Method::GET | &Method::POST, ["connectors", "feishu" | "slack", "setup"]) => true,
        _ => false,
    }
}
