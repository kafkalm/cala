use anyhow::{bail, ensure, Context, Result};
use cala_core::{host_path, CoreClient};
use reqwest::Method;
use serde_json::{json, Value};
use std::{
    env,
    io::{self, IsTerminal, Write},
};

struct Route(&'static str, &'static str, &'static str);

const ROUTES: &[Route] = &[
    Route("extension list", "GET", "/v1/extensions"),
    Route(
        "extension install",
        "POST",
        "/v1/extensions/{service}/install",
    ),
    Route(
        "extension update",
        "POST",
        "/v1/extensions/{service}/update",
    ),
    Route("extension uninstall", "DELETE", "/v1/extensions/{service}"),
    Route(
        "connector installations",
        "GET",
        "/v1/connectors/installations",
    ),
    Route(
        "connector install",
        "POST",
        "/v1/connectors/{service}/install",
    ),
    Route("connector list", "GET", "/v1/connection-catalog"),
    Route("connector status", "GET", "/v1/connectors/{service}/setup"),
    Route(
        "connector connect",
        "POST",
        "/v1/connectors/{service}/setup",
    ),
    Route("radar scanners", "GET", "/v1/radar/scanners"),
    Route("radar concurrency", "PATCH", "/v1/radar/scanners/{channel}"),
    Route("email connect", "POST", "/v1/connectors/email/accounts"),
    Route("email list", "GET", "/v1/connectors/email/accounts"),
    Route("radar start", "POST", "/v1/projects/{project}/radar/start"),
    Route("radar stop", "POST", "/v1/projects/{project}/radar/stop"),
    Route(
        "radar github add",
        "POST",
        "/v1/projects/{project}/radar/sources",
    ),
    Route(
        "radar github list",
        "GET",
        "/v1/projects/{project}/radar/channels/github",
    ),
    Route(
        "radar github remove",
        "POST",
        "/v1/projects/{project}/radar/channels/github/{target}/remove",
    ),
    Route(
        "radar feishu add",
        "POST",
        "/v1/projects/{project}/radar/sources",
    ),
    Route(
        "radar feishu list",
        "GET",
        "/v1/projects/{project}/radar/channels/feishu",
    ),
    Route(
        "radar feishu remove",
        "POST",
        "/v1/projects/{project}/radar/channels/feishu/{target}/remove",
    ),
    Route(
        "radar email list",
        "GET",
        "/v1/projects/{project}/radar/channels/email",
    ),
    Route(
        "radar email remove",
        "POST",
        "/v1/projects/{project}/radar/channels/email/{target}/remove",
    ),
    Route(
        "radar email add",
        "POST",
        "/v1/projects/{project}/radar/sources",
    ),
    Route("radar show", "GET", "/v1/projects/{project}/radar"),
    Route(
        "radar evidence",
        "GET",
        "/v1/projects/{project}/radar/findings/{finding}/evidence",
    ),
    Route(
        "radar open",
        "POST",
        "/v1/projects/{project}/radar/findings/{finding}/start",
    ),
    Route(
        "radar archive",
        "POST",
        "/v1/projects/{project}/radar/findings/{finding}/archive",
    ),
    Route(
        "radar restore",
        "POST",
        "/v1/projects/{project}/radar/findings/{finding}/restore",
    ),
    Route("snapshot", "GET", "/v1/snapshot"),
    Route("workspace", "GET", "/v1/workspace/snapshot"),
    Route("events", "GET", "/v1/events"),
    Route("peer ssh", "POST", "/v1/peers/ssh"),
    Route("peers", "GET", "/v1/peers"),
    Route("agent list", "GET", "/v1/agents"),
    Route("models", "GET", "/v1/agents/{agent}/models"),
    Route("project create", "POST", "/v1/projects"),
    Route("project set", "PATCH", "/v1/projects/{project}"),
    Route("topic create", "POST", "/v1/topics"),
    Route("topic archive", "POST", "/v1/topics/{topic}/archive"),
    Route("topic restore", "DELETE", "/v1/topics/{topic}/archive"),
    Route("topic start", "POST", "/v1/topics/start"),
    Route("topic run", "POST", "/v1/topics/{topic}/run"),
    Route("task create", "POST", "/v1/tasks"),
    Route("task compact", "POST", "/v1/tasks/{task}/session/compact"),
    Route(
        "task compact-status",
        "GET",
        "/v1/tasks/{task}/session/compact",
    ),
    Route("task get", "GET", "/v1/tasks/{task}"),
    Route("task run", "POST", "/v1/tasks/{task}/run"),
    Route("provider usage", "GET", "/v1/providers/usage"),
    Route("provider list", "GET", "/v1/providers"),
    Route("provider add", "POST", "/v1/providers"),
    Route("provider update", "PATCH", "/v1/providers/{provider}"),
    Route("provider remove", "DELETE", "/v1/providers/{provider}"),
    Route("task reply", "POST", "/v1/tasks/{task}/reply"),
    Route("task interrupt", "POST", "/v1/tasks/{task}/interrupt"),
    Route("task resume", "POST", "/v1/tasks/{task}/resume"),
    Route("task history", "GET", "/v1/tasks/{task}/session/history"),
    Route(
        "task respond",
        "POST",
        "/v1/tasks/{task}/requests/{request}/respond",
    ),
    Route("task switch-agent", "POST", "/v1/tasks/{task}/switch-agent"),
    Route("task requests", "GET", "/v1/tasks/{task}/requests"),
];

fn help() {
    println!(
        "cala [--host ID] [--key UUID] [--json] COMMAND
  peer ssh TARGET               Connect an executor through OpenSSH
  board                         Project progress across devices
  radar scanners                 List Scanner concurrency on this Core
  radar concurrency CHANNEL N    Set simultaneous Source scans for one channel
  radar start|stop PROJECT      Start or stop monitoring a Project
  radar open PROJECT FINDING    Start work on one finding
  radar github add PROJECT OWNER/REPO
  radar github list PROJECT
  radar github remove PROJECT SOURCE_ID
  radar feishu add PROJECT [CHAT_ID]  Monitor a group (defaults to the bound group)
  radar feishu list PROJECT
  radar feishu remove PROJECT CHAT_OR_SOURCE_ID
  email connect -               Connect a mailbox using a JSON request on stdin
  email list                    List connected email addresses
  radar email add PROJECT EMAIL [FOLDER]  Monitor an IMAP folder (default INBOX)
  radar email list PROJECT
  radar email remove PROJECT SOURCE_ID
  radar show PROJECT            Review Radar findings and sources
  topic list PROJECT            List Topics in a Project
  task list TOPIC                List Tasks and execution status
  topic archive TOPIC           Archive a Topic
  topic restore TOPIC           Restore a Topic to the board
  topic start PROJECT TITLE     Save a Topic and start its first Task
  task read TASK [CURSOR]       Read the task conversation
  extension list                Show extensions on the selected Core
  extension install SERVICE     Install feishu or slack
  extension update [SERVICE]    Update one or all installed extensions
  extension uninstall SERVICE   Stop the extension and retain account data
  connector installations       Check optional connector extensions
  connector install SERVICE     Install feishu or slack on this Core
  connector list                List local connector accounts
  connector status SERVICE [ID]   Inspect a Feishu or Slack connection
  connector connect SERVICE [ID]  Start or reconnect an account
  agent list                    List supported agents
  provider add <openrouter|openai|anthropic> [NAME] [--project ID]  Connect with a hidden API key prompt
  provider usage                Subscription quotas and API token spend
  provider list [--agent AGENT] | add - | update ID - | remove ID
  models AGENT [--provider ID]  List models for a Provider
  task send TASK TEXT           Send a message to the agent
  task interrupt TASK           Interrupt the active turn
  task resume TASK              Continue the same Session
  changes [CURSOR]              Read one page of execution events
  api METHOD /path [JSON|-]     Call any Core API
  help api                      List additional API shortcuts"
    );
}

fn endpoint(args: &[String]) -> Result<(Method, String, &[String])> {
    if let [api, method, path, rest @ ..] = args {
        if api == "api" {
            return Ok((
                Method::from_bytes(method.to_ascii_uppercase().as_bytes())?,
                path.clone(),
                rest,
            ));
        }
    }
    for Route(name, method, template) in ROUTES {
        let mut words = args.iter();
        if !name
            .split_whitespace()
            .all(|word| words.next().is_some_and(|arg| arg == word))
        {
            continue;
        }
        let mut path = String::new();
        for segment in template.split('/').skip(1) {
            path.push('/');
            if segment.starts_with('{') {
                let value = words.next().with_context(|| format!("Missing {segment}"))?;
                ensure!(
                    !value.is_empty()
                        && value
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)),
                    "Invalid {segment}"
                );
                path.push_str(value);
            } else {
                path.push_str(segment);
            }
        }
        return Ok((
            Method::from_bytes(method.as_bytes())?,
            path,
            words.as_slice(),
        ));
    }
    bail!("Unknown command. See cala --help")
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = env::args().skip(1).peekable();
    let mut machine = false;
    let mut host = None;
    let mut key = None;
    while let Some(flag) = args.peek().map(String::as_str) {
        match flag {
            "--json" => {
                args.next();
                machine = true;
            }
            "--host" => {
                args.next();
                host = Some(args.next().context("Missing host ID")?);
            }
            "--key" => {
                args.next();
                key = Some(uuid::Uuid::parse_str(
                    &args.next().context("Missing operation UUID")?,
                )?);
            }
            "-h" | "--help" => {
                help();
                return Ok(());
            }
            _ => break,
        }
    }
    let args = args.collect::<Vec<_>>();
    if args.is_empty() {
        help();
        return Ok(());
    }
    let words: Vec<_> = args.iter().map(String::as_str).collect();
    if words == ["help", "api"] {
        for Route(name, method, path) in ROUTES {
            println!("{name:18} {method:6} {path}");
        }
        return Ok(());
    }
    let client = CoreClient::from_env()?;
    let mut normalized = args.clone();
    let mut view = "";
    let mut query = None;
    match words.as_slice() {
        ["extension", "update"] => {
            normalized = vec!["api".into(), "POST".into(), "/v1/extensions/update".into()]
        }
        ["peer", "ssh", target] => normalized[2] = json!({"target":target}).to_string(),
        ["connector", "connect" | "status", "feishu" | "slack"] => {}
        ["connector", "connect" | "status", "slack" | "feishu", id] => {
            normalized.truncate(3);
            query = Some(("account", *id));
        }
        ["connector", "connect" | "status", ..] => {
            bail!("Expected feishu or slack and an account ID")
        }
        ["provider", "usage"] => view = "usage",
        ["provider", "list", "--agent", agent] => {
            normalized.truncate(2);
            query = Some(("agent", *agent));
        }
        ["models", _, "--provider", id] => {
            normalized.truncate(2);
            query = Some(("provider_id", *id));
        }
        ["provider", "add", source @ ("openrouter" | "openai" | "anthropic"), rest @ ..] => {
            let (name, project) = match *rest {
                [] => (None, None),
                [name] if !name.starts_with('-') => (Some(name), None),
                ["--project", id] => (None, Some(id)),
                [name, "--project", id] => (Some(name), Some(id)),
                _ => bail!(
                    "Usage: cala provider add <openrouter|openai|anthropic> [NAME] [--project ID]"
                ),
            };
            let key = if io::stdin().is_terminal() {
                rpassword::prompt_password("API key: ")?
            } else {
                let mut line = String::new();
                io::stdin().read_line(&mut line)?;
                line
            };
            let key = key.trim();
            ensure!(!key.is_empty(), "Enter an API key");
            normalized = vec![
                "provider".into(),
                "add".into(),
                json!({"kind":"api","source":source,"api_key":key,"name":name,"project_id":project})
                    .to_string(),
            ];
        }
        ["radar", "concurrency", _, limit] => {
            let n = limit
                .parse::<std::num::NonZeroU16>()
                .context("Expected a positive Scanner concurrency (1-65535)")?;
            normalized[3] = json!({"concurrency":n}).to_string();
        }
        ["radar", "github", "add", _, repo] => {
            normalized[4] = json!({"kind":"github","target":repo}).to_string();
        }
        ["radar", "feishu", "add", project, rest @ ..] if rest.len() <= 1 => {
            normalized = vec![
                "radar".into(),
                "feishu".into(),
                "add".into(),
                (*project).into(),
                json!({"kind":"feishu","target":rest.first()}).to_string(),
            ];
        }
        ["radar", "email", "add", project, account, rest @ ..] if rest.len() <= 1 => {
            normalized = vec![
                "radar".into(),
                "email".into(),
                "add".into(),
                (*project).into(),
                json!({"kind":"email","account":account,"target":rest.first().unwrap_or(&"INBOX")})
                    .to_string(),
            ];
        }
        ["radar", "email" | "feishu" | "github", "add", ..] => {
            bail!("Invalid arguments. See cala --help")
        }
        ["radar", "start", _, _] => {
            normalized[1] = "open".into();
        }
        ["board"] => {
            normalized = vec![if host.is_some() {
                "snapshot"
            } else {
                "workspace"
            }
            .into()];
            view = "board";
        }
        [kind @ ("topic" | "task"), "list", parent] => {
            let path = host_path(host.as_deref(), "/v1/snapshot")?;
            let data: Value = client
                .request(Method::GET, &path, None, None)
                .await?
                .json()
                .await?;
            let (collection, parent_key) = if *kind == "topic" {
                ("topics", "project_id")
            } else {
                ("tasks", "topic_id")
            };
            let items: Vec<_> = rows(&data, collection)
                .iter()
                .filter(|r| text(r, parent_key) == *parent)
                .collect();
            if machine {
                println!("{}", serde_json::to_string(&items)?);
            } else if items.is_empty() {
                println!("No {collection}");
            } else {
                for item in items {
                    println!(
                        "{}  {}  {}",
                        text(item, "id"),
                        text(item, "title"),
                        text(item, "status")
                    );
                }
            }
            return Ok(());
        }
        ["topic", "start", project, title] => {
            normalized = vec![
                "topic".into(),
                "start".into(),
                json!({"project_id":project,"title":title}).to_string(),
            ];
            view = "start";
        }
        ["task" | "session", "send", task, message] => {
            normalized = vec![
                "task".into(),
                "reply".into(),
                (*task).into(),
                json!({"prompt":message}).to_string(),
            ];
        }
        ["task" | "session", "read", task] | ["task" | "session", "read", task, _] => {
            normalized = vec!["task".into(), "history".into(), (*task).into()];
            view = "history";
        }
        ["changes"] | ["changes", _] => {
            let cursor = words.get(1).map(|s| s.parse()).transpose()?.unwrap_or(0);
            println!("{}", client.events_after(host.as_deref(), cursor).await?);
            return Ok(());
        }
        _ => {}
    }
    let (method, path, body) = endpoint(&normalized)?;
    ensure!(body.len() <= 1, "Supply one JSON argument or - for stdin");
    let mut path = host_path(host.as_deref(), &path)?;
    if let Some((key, value)) = query {
        path.push('?');
        path.push_str(
            &url::form_urlencoded::Serializer::new(String::new())
                .append_pair(key, value)
                .finish(),
        );
    }
    if view == "history" {
        if let Some(after) = words.get(3) {
            path.push_str(&format!("?after={}", after.parse::<u64>()?));
        }
    }
    if (path.starts_with("/v1/hosts/") && method != Method::GET)
        || matches!(words.as_slice(), ["task", "compact", _])
    {
        key = Some(key.unwrap_or_else(uuid::Uuid::new_v4));
    }
    if let Some(id) = key {
        eprintln!("Idempotency-Key: {id}");
    }
    let body = body
        .first()
        .map(|input| -> Result<Value> {
            if input == "-" {
                Ok(serde_json::from_reader(io::stdin().lock())?)
            } else {
                Ok(serde_json::from_str(input).context("Invalid JSON body")?)
            }
        })
        .transpose()?;
    if matches!(words.as_slice(), ["radar", "evidence", _, _]) {
        let mut all = Vec::new();
        let mut page_path = format!("{path}?limit=100");
        loop {
            let page: Value = client
                .request(Method::GET, &page_path, None, None)
                .await?
                .json()
                .await?;
            all.extend(
                page["evidence"]
                    .as_array()
                    .context("Missing evidence")?
                    .iter()
                    .cloned(),
            );
            let next = page
                .get("next_cursor")
                .context("Missing Radar evidence cursor")?;
            if next.is_null() {
                break;
            }
            let cursor = next.as_i64().context("Invalid Radar evidence cursor")?;
            page_path = format!("{path}?limit=100&before={cursor}");
        }
        all.reverse();
        println!("{}", serde_json::json!({"evidence":all}));
        return Ok(());
    }
    let mut res = client.request(method, &path, body.as_ref(), key).await?;
    if matches!(words.as_slice(), ["connector", "connect" | "status", ..]) {
        let mut state: Value = res.json().await?;
        if let Some(fields) = state.as_object_mut() {
            // Keep the authorization matrix in Settings, out of agent transcripts.
            fields.remove("qr");
            fields.remove("size");
        }
        println!("{state}");
        return Ok(());
    }
    if !view.is_empty() {
        let data: Value = res.json().await?;
        if machine {
            println!("{data}");
            return Ok(());
        }
        if data.get("operation_id").is_some() {
            println!("{data}");
            return Ok(());
        }
        match view {
            "start" => println!(
                "Topic  {}  {}\nTask   {}  {}",
                text(&data["topic"], "id"),
                text(&data["topic"], "title"),
                text(&data["task"], "id"),
                text(&data["task"], "status")
            ),
            "usage" => print_provider_usage(&data),
            "history" => {
                for row in rows(&data, "entries") {
                    println!("{}  {}", text(row, "role"), text(row, "text"));
                }
                if let Some(cursor) = data["next_after"].as_i64() {
                    println!(
                        "Next page: cala{} task read {} {}",
                        host.as_ref()
                            .map(|h| format!(" --host {h}"))
                            .unwrap_or_default(),
                        words[2],
                        cursor
                    );
                }
            }
            "board" => {
                if host.is_some() {
                    board(&data);
                } else {
                    for device in rows(&data, "hosts") {
                        let peer = &device["peer"];
                        println!(
                            "{}  {}  {}",
                            text(peer, "host_id"),
                            text(peer, "name"),
                            if device["stale"] == true {
                                "(cached)"
                            } else {
                                ""
                            }
                        );
                        if device["snapshot"].is_null() {
                            println!("  Snapshot unavailable");
                        } else {
                            board(&device["snapshot"]);
                        }
                    }
                }
            }
            _ => unreachable!(),
        }
        return Ok(());
    }
    let json = res
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|s| s.starts_with("application/json"));
    while let Some(chunk) = res.chunk().await? {
        io::stdout().write_all(&chunk)?;
    }
    if json {
        println!();
    }
    Ok(())
}

fn text<'a>(obj: &'a Value, field: &str) -> &'a str {
    obj[field].as_str().unwrap_or("")
}
fn rows<'a>(obj: &'a Value, field: &str) -> &'a [Value] {
    obj[field].as_array().map(Vec::as_slice).unwrap_or_default()
}

fn print_provider_usage(data: &Value) {
    for account in rows(data, "providers") {
        let name = text(account, "name");
        if account["kind"] == "api" {
            let usage = &account["usage"];
            let tokens = usage["total_tokens"]
                .as_u64()
                .map(|n| n.to_string())
                .unwrap_or_else(|| "—".into());
            let cost = usage["cost_usd"]
                .as_f64()
                .map(|n| format!("${n:.4}"))
                .unwrap_or_else(|| "—".into());
            println!(
                "{name}  {tokens} tokens{}  {cost}{}  {}",
                if usage["complete"] == false {
                    " (partial)"
                } else {
                    ""
                },
                if usage["cost_complete"] == false {
                    " (partial)"
                } else {
                    ""
                },
                text(usage, "cost_source")
            );
            continue;
        }
        let quota = &account["quota"];
        println!(
            "{name} ({})  {}",
            rows(account, "agents")
                .first()
                .and_then(Value::as_str)
                .unwrap_or(""),
            text(quota, "status")
        );
        for window in rows(quota, "windows") {
            let period = match window["window_minutes"].as_u64() {
                Some(n) if n > 0 && n % 1440 == 0 => format!(" ({}d)", n / 1440),
                Some(n) if n > 0 && n % 60 == 0 => format!(" ({}h)", n / 60),
                Some(n) if n > 0 => format!(" ({n}m)"),
                _ => String::new(),
            };
            let remaining = window["used_percent"]
                .as_f64()
                .map(|n| format!("{:.1}% left", (100.0 - n).max(0.0)));
            let reset = window["resets_at_ms"]
                .as_i64()
                .and_then(chrono::DateTime::from_timestamp_millis)
                .map(|time| format!("  resets {}", time.format("%Y-%m-%d %H:%M UTC")))
                .unwrap_or_default();
            println!(
                "  {}{period}  {}{reset}",
                text(window, "label"),
                remaining
                    .as_deref()
                    .unwrap_or_else(|| text(window, "status"))
            );
        }
    }
}

fn board(snapshot: &Value) {
    use std::collections::{BTreeMap, HashMap};
    let topics: HashMap<_, _> = rows(snapshot, "topics")
        .iter()
        .map(|t| (text(t, "id"), text(t, "project_id")))
        .collect();
    let mut progress: HashMap<&str, BTreeMap<&str, usize>> = HashMap::new();
    for task in rows(snapshot, "tasks") {
        if let Some(project) = topics.get(text(task, "topic_id")) {
            *progress
                .entry(project)
                .or_default()
                .entry(text(task, "status"))
                .or_default() += 1;
        }
    }
    for project in rows(snapshot, "projects") {
        let id = text(project, "id");
        let stages = progress
            .get(id)
            .map(|counts| {
                counts
                    .iter()
                    .map(|(s, n)| format!("{n} {s}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_else(|| "No tasks".into());
        println!(
            "  {} / {}  [{id}]  {stages}",
            text(project, "space_name"),
            text(project, "name")
        );
    }
}
