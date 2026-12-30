//! Cala's terminal and agent entry point. All business operations run in Core.
mod catalog;
mod input;
mod output;
mod wait;

use crate::{host_path, CoreClient, CoreError, SKILL};
use anyhow::{ensure, Context, Result};
use reqwest::Method;
use serde_json::{json, Value};
use std::{
    env,
    io::{self, Write},
    process::ExitCode,
};

#[tokio::main(flavor = "current_thread")]
pub async fn cli_main() -> ExitCode {
    let args = env::args_os().collect::<Vec<_>>();
    if args.len() == 1 {
        catalog::cli().print_help().unwrap();
        return ExitCode::SUCCESS;
    }
    if args.len() == 3 && args[1] == "help" && args[2] == "api" {
        let role = env::var("CALA_ROLE").unwrap_or_default();
        let width = catalog::ROUTES.iter().map(|r| r.0.len()).max().unwrap_or(0);
        for &(name, method, path, _) in catalog::ROUTES {
            if !catalog::visible(&role, name, method, path) {
                continue;
            }
            if matches!(name, "task config" | "task retention") {
                println!("{name:width$}  PATCH  {path}");
            }
            if name == "race start" {
                println!("{name:width$}  {method:6} /v1/topics/{{topic}}/races");
                if matches!(role.as_str(), "task" | "worker" | "bot") {
                    continue;
                }
            }
            println!("{name:width$}  {method:6} {path}")
        }
        return ExitCode::SUCCESS;
    }
    let matches = match catalog::cli().try_get_matches_from(&args) {
        Ok(matches) => matches,
        Err(e) if e.use_stderr() && args.iter().any(|arg| arg == "--json") => {
            eprintln!("{}", json!({"error":e.to_string().trim()}));
            return ExitCode::from(2);
        }
        Err(e) => e.exit(),
    };
    let machine = matches.get_flag("json");
    let mut operation = None;
    match run(&matches, machine, &mut operation).await {
        Ok(()) => {
            if machine {
                if let Some(id) = operation {
                    eprintln!("{}", json!({"operation_id":id}));
                }
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            if machine {
                let mut error = json!({"error":format!("{e:#}")});
                if let Some(response) = e.downcast_ref::<CoreError>() {
                    error["status"] = response.status.as_u16().into();
                    error["body"] = serde_json::from_str(&response.body)
                        .unwrap_or_else(|_| json!(response.body));
                }
                if let Some(id) = operation {
                    error["operation_id"] = json!(id);
                }
                eprintln!("{error}");
            } else {
                eprintln!("error: {e:#}")
            }
            ExitCode::FAILURE
        }
    }
}

fn command(matches: &clap::ArgMatches) -> (String, &clap::ArgMatches) {
    let mut args = matches;
    let mut words = vec![];
    while let Some((name, sub)) = args.subcommand() {
        words.push(name);
        args = sub;
    }
    (words.join(" "), args)
}

async fn run(
    matches: &clap::ArgMatches,
    machine: bool,
    operation: &mut Option<uuid::Uuid>,
) -> Result<()> {
    let (command, args) = command(matches);
    let name = command.as_str();
    let host = matches.get_one::<String>("host").map(String::as_str);
    // Pin the command and its arguments to one lease, including long waits.
    #[cfg(unix)]
    let (pipe, scope) = match env::var_os("CALA_CLI_DIR") {
        Some(dir) => match std::fs::read_link(&dir) {
            Ok(target) => {
                let fields = serde_json::from_slice(&std::fs::read(target.join("context.json"))?)?;
                (Some(target), fields)
            }
            Err(e) if e.kind() == io::ErrorKind::InvalidInput => (Some(dir.into()), Value::Null),
            Err(e) => return Err(e.into()),
        },
        None => (None, Value::Null),
    };
    #[cfg(not(unix))]
    let scope = Value::Null;
    let ctx = if host.is_none() {
        input::context(&scope)
    } else {
        json!({})
    };
    if name == "context" {
        ensure!(
            host.is_none(),
            "The current session is local to its executor"
        );
        if machine {
            println!("{ctx}")
        } else if ctx == json!({}) {
            println!("No active Cala session")
        } else {
            println!("{ctx:#}")
        }
        return Ok(());
    }
    if name == "skill" {
        if machine {
            println!("{}", json!({"name":"cala","content":SKILL}))
        } else {
            print!("{SKILL}")
        }
        return Ok(());
    }
    let input::Request {
        method,
        path,
        mut body,
    } = input::prepare(name, args, &ctx)?;
    if name.starts_with("cloud ") {
        ensure!(host.is_none(), "Manage Cloud on the local computer");
    }
    if name == "cloud connect" {
        body.as_mut().unwrap()["account_key"] = input::secret("Cala account key: ")?.into();
    }
    let path = host_path(host, &path)?;
    let mut key = matches.get_one::<uuid::Uuid>("key").copied();
    let mut client = CoreClient::from_env()?;
    #[cfg(unix)]
    {
        client.pipe = pipe;
    }
    if let Some(reason) = matches.get_one::<String>("reason") {
        client = client.with_reason(reason)
    }
    if key.is_some() {
        ensure!(method != Method::GET, "--key requires a write");
        ensure!(
            !matches!(name, "cloud connect" | "cloud disconnect" | "peer ssh"),
            "This local setup command does not support --key"
        );
    }
    if method != Method::GET {
        if path.starts_with("/v1/hosts/")
            || matches!(name, "task compact" | "bot ask")
            || client.is_bot()
        {
            key.get_or_insert_with(uuid::Uuid::new_v4);
        }
        if let Some(id) = key {
            *operation = Some(id);
            if !machine {
                eprintln!("Idempotency-Key: {id}");
            }
        }
    }
    if name == "radar evidence" {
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
        println!("{}", json!({"evidence":all}));
        return Ok(());
    }

    let mut res = client
        .request(method, &path, body.as_ref(), key)
        .await
        .with_context(|| {
            match body
                .as_ref()
                .and_then(|v| v.get("request_id"))
                .and_then(Value::as_str)
            {
                Some(id) => format!("Request {id}"),
                None => name.to_string(),
            }
        })?;
    if name == "task file" && machine {
        let bytes = res.bytes().await?;
        let result = match std::str::from_utf8(&bytes) {
            Ok(text) => json!({"text":text}),
            Err(_) => json!({"base64":base64::encode(bytes)}),
        };
        println!("{result}");
        return Ok(());
    }
    if name == "api" || name == "task file" {
        let json = name == "api"
            && res
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .is_some_and(|s| s.starts_with("application/json"));
        while let Some(chunk) = res.chunk().await? {
            io::stdout().write_all(&chunk)?;
        }
        if json {
            println!()
        }
        return Ok(());
    }
    let mut data: Value = res.json().await?;
    if name == "task context" && data.is_null() {
        let task = path.strip_suffix("/session/context").unwrap();
        let metrics: Value = client
            .request(Method::GET, &format!("{task}?metrics=true"), None, None)
            .await?
            .json()
            .await?;
        data = metrics["session"]["context_usage"].clone();
    }
    match name {
        "connector connect" | "connector status" => {
            if let Some(fields) = data.as_object_mut() {
                fields.remove("qr");
                fields.remove("size");
            }
        }
        "project list" => data = data["projects"].take(),
        _ => {}
    }
    let waiting =
        name == "task wait" || matches!(args.try_get_one::<bool>("wait"), Ok(Some(&true)));
    if waiting {
        let timeout = args.get_one::<u64>("timeout").copied();
        data = match name {
            "task dispatch" | "task rework" | "task result" | "race start" | "race get" => {
                wait::result(&client, host, data, timeout).await?
            }
            "task compact" => wait::compact(&client, &path, &data, timeout).await?,
            "task send" if data["status"] == "compacting" => {
                wait::compact(&client, &path, &data, timeout).await?
            }
            "schedule run" => {
                wait::schedule(
                    &client,
                    host,
                    args.get_one::<String>("schedule").unwrap(),
                    data,
                    timeout,
                )
                .await?
            }
            "bot ask" => wait::bot(&client, data, timeout).await?,
            _ => wait::task(&client, host, data, timeout).await?,
        };
    }
    if matches!(name, "task dispatch" | "task rework" | "task result") {
        // The native turn repeats tool output and billing details. The receipt
        // already has a summary. Keep errors and leave raw events to the API.
        if let Some(result) = data.get_mut("result").and_then(Value::as_object_mut) {
            if let Some(turn) = result.remove("turn") {
                if !turn["error"].is_null() {
                    result
                        .entry("error")
                        .or_insert_with(|| turn["error"].clone());
                }
            }
        }
    }
    output::show(name, &data, machine, host, &path);
    if waiting
        && matches!(
            data["status"].as_str(),
            Some("failed" | "interrupted" | "cancelled")
        )
    {
        anyhow::bail!(
            "{} ended with status {}. {}",
            name,
            data["status"],
            data["error"].as_str().unwrap_or_default()
        );
    }
    if waiting && name == "schedule run" {
        ensure!(
            matches!(data["state"].as_str(), Some("idle" | "waiting")),
            "Scheduled run ended in state {}",
            data["state"]
        );
    }
    if waiting && matches!(name, "task dispatch" | "task rework" | "task result") {
        ensure!(
            data["status"] == "completed",
            "Worker ended with status {}",
            data["status"]
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_tree_is_valid() {
        catalog::cli().debug_assert();
    }

    fn parse(args: &[&str], ctx: Value) -> Result<input::Request> {
        let matches = catalog::cli()
            .try_get_matches_from(std::iter::once("cala").chain(args.iter().copied()))?;
        let (name, matches) = command(&matches);
        input::prepare(&name, matches, &ctx)
    }

    #[test]
    fn registry_install_accepts_latest_or_pinned_version() {
        let install = |args: &[&str]| parse(args, json!({}));
        let latest = install(&["agent", "install", "vendor.pkg"]).unwrap();
        assert_eq!(latest.path, "/v1/agents/registrations");
        assert_eq!(
            latest.body.unwrap(),
            json!({"source":"registry","id":"vendor.pkg"})
        );
        let package = install(&["agent", "install", "vendor.pkg", "1.2.3"]).unwrap();
        assert_eq!(package.path, "/v1/agents/registrations");
        assert_eq!(
            package.body.unwrap(),
            json!({"source":"registry","id":"vendor.pkg","version":"1.2.3"})
        );
    }

    #[test]
    fn schedule_selects_one_rule() {
        let create = |options: &[&str]| {
            let mut args = vec!["schedule", "create", "watch", "--prompt", "check"];
            args.extend_from_slice(options);
            parse(&args, json!({}))
        };
        for invalid in [
            &[][..],
            &["--every", "0"],
            &["--time", "10:00", "--every", "5"],
            &["--cron", "0 8 * * *", "--days", "daily"],
        ] {
            assert!(create(invalid).is_err());
        }
        for (args, expected) in [
            (["--every", "5"], json!({"every":5})),
            (["--cron", "0 8 * * *"], json!({"cron":"0 8 * * *"})),
            (
                ["--at", "2028-10-02T10:00"],
                json!({"at":"2028-10-02T10:00"}),
            ),
        ] {
            assert_eq!(create(&args).unwrap().body.unwrap()["rule"], expected);
            assert_eq!(
                parse(&["schedule", "update", "job", args[0], args[1]], json!({}))
                    .unwrap()
                    .body
                    .unwrap(),
                json!({"id":"job","rule":expected})
            );
        }
    }

    #[test]
    fn schedule_edits_leave_unrelated_fields_alone() {
        let ctx = json!({"project_id":"current","space_id":"personal"});
        let patch = |args: &[&str]| parse(args, ctx.clone()).unwrap().body.unwrap();
        assert_eq!(
            patch(&[
                "schedule",
                "update",
                "job",
                "--days",
                "weekends",
                "--updated",
                "42"
            ]),
            json!({"id":"job","days":[6,7],"updated":42})
        );
        assert_eq!(
            patch(&["schedule", "pause", "job"]),
            json!({"id":"job","enabled":false})
        );
        assert_eq!(
            patch(&["schedule", "update", "job", "--global"]),
            json!({"id":"job","project":null,"task":null})
        );
        assert!(parse(
            &["schedule", "update", "job", "--updated", "42"],
            ctx.clone()
        )
        .is_err());
        assert!(parse(
            &["schedule", "update", "job", "--global", "--project", "p"],
            ctx
        )
        .is_err());
    }

    #[test]
    fn session_config_omits_unchanged_fields_and_delete_needs_an_id() {
        let ctx = json!({"task_id":"current"});
        let read = parse(&["task", "config"], ctx.clone()).unwrap();
        assert_eq!(read.method, Method::GET);
        assert_eq!(read.path, "/v1/tasks/current/session/config");
        let write = parse(
            &["session", "config", "other", "--reasoning-effort", "auto"],
            ctx.clone(),
        )
        .unwrap();
        assert_eq!(write.path, "/v1/tasks/other/session/config");
        assert_eq!(write.method, Method::PATCH);
        assert_eq!(write.body.unwrap(), json!({"reasoning_effort":null}));
        let both = parse(
            &["task", "config", "--model", "model-a", "--effort", "high"],
            ctx.clone(),
        )
        .unwrap();
        assert_eq!(
            both.body.unwrap(),
            json!({"model":"model-a","reasoning_effort":"high"})
        );
        assert!(parse(&["task", "delete"], ctx.clone()).is_err());
        assert!(parse(&["task", "delete", "--cascade"], ctx.clone()).is_err());
        let preview = parse(
            &["task", "delete", "a", "--dry-run", "--cascade"],
            ctx.clone(),
        )
        .unwrap();
        assert_eq!(preview.method, Method::GET);
        assert_eq!(preview.path, "/v1/tasks/a?delete_preview=true");
        let cascade = parse(
            &["task", "delete", "a", "--cascade", "--expected", "rev"],
            ctx,
        )
        .unwrap();
        assert_eq!(cascade.method, Method::DELETE);
        assert_eq!(cascade.path, "/v1/tasks/a?cascade=true&expected=rev");
    }

    #[test]
    fn task_creation_defaults_to_peer_and_accepts_explicit_child() {
        let ctx = json!({"role":"task","task_id":"source","topic_id":"id"});
        let create = |args: &[&str]| parse(args, ctx.clone()).unwrap().body.unwrap();
        let peer = create(&["task", "create", "id", "Preview"]);
        assert!(peer.get("child").is_none());
        for child in [
            create(&["task", "create", "--child", "id", "Preview"]),
            create(&["task", "create", "--child", &peer.to_string()]),
        ] {
            assert_eq!(child["child"], true);
            assert_eq!(child["topic_id"], "id");
        }
    }

    #[test]
    fn fork_at_uses_the_same_completion_for_tasks_and_races() {
        let ctx = json!({"role":"task","task_id":"source","topic_id":"topic"});
        let read = parse(&["task", "read", "--turns"], ctx.clone()).unwrap();
        assert_eq!(read.path, "/v1/tasks/source/session/history?turns=true");
        for mut args in [
            vec!["task", "create", "topic", "Continue"],
            vec![
                "race", "start", "--agent", "claude", "--agent", "pi", "Compare",
            ],
        ] {
            args.extend(["--fork-at", "42"]);
            assert!(parse(&args, ctx.clone()).is_err());
            args.extend(["--fork-from", "source"]);
            let body = parse(&args, ctx.clone()).unwrap().body.unwrap();
            assert_eq!(body["fork_from"], "source");
            assert_eq!(body["fork_at"], 42);
        }
    }

    #[test]
    fn every_shortcut_builds_the_declared_request() {
        let app = catalog::cli();
        let ctx = json!({"role":"commander","task_id":"id","flow_id":"id","project_id":"id","topic_id":"id"});
        for &(name, method, path, _) in catalog::ROUTES {
            let mut cmd = &app;
            let mut words: Vec<_> = name.split_whitespace().collect();
            for word in &words {
                cmd = cmd.find_subcommand(*word).unwrap();
            }
            for arg in cmd.get_positionals().filter(|arg| arg.is_required_set()) {
                let input = match arg.get_id().as_str() {
                    "JSON" | "SOURCE" => "{}",
                    "PID" | "N" | "revision" => "1",
                    "service" => "feishu",
                    "PROJECT" if name.starts_with("topic ") && name != "topic list" => "{}",
                    "TOPIC" if name == "task create" => "{}",
                    _ => "id",
                };
                words.push(input);
            }
            if name == "extension update" {
                assert_eq!(
                    parse(&words, ctx.clone()).unwrap().path,
                    "/v1/extensions/update"
                );
                words.push("feishu");
            }
            if name == "race start" {
                words.extend(["--agent", "codex", "--agent", "pi"]);
            }
            if name == "schedule history" {
                words.extend(["--project", "id"]);
            }
            if name == "schedule create" {
                words.extend(["--prompt", "test", "--time", "12:00"]);
            }
            if name == "schedule update" {
                words.extend(["--time", "12:00"]);
            }
            if name == "task purge" {
                words.extend(["id", "--yes"]);
            }
            if name == "task account" {
                words.push("id");
            }
            if name == "bot deliver" {
                words.extend(["--text", "A delivery"]);
            }
            let req = parse(&words, ctx.clone()).unwrap_or_else(|e| panic!("{name} {e}"));
            assert_eq!(req.method.as_str(), method, "{name}");
            let expected = path
                .split('/')
                .map(|part| match part {
                    "{revision}" => "1",
                    "{service}" => "feishu",
                    id if id.starts_with('{') => "id",
                    other => other,
                })
                .collect::<Vec<_>>()
                .join("/");
            assert_eq!(req.path.split('?').next().unwrap(), expected, "{name}");
        }
    }

    #[test]
    fn bot_delivery_requires_exactly_one_source() {
        let context = json!({"role":"bot","flow_id":"id"});
        let deliver = |flags: &[&str]| {
            parse(
                &[&["bot", "deliver", "report.md"][..], flags].concat(),
                context.clone(),
            )
        };
        assert!(deliver(&[]).is_err());
        assert!(deliver(&["--task", "id"]).is_err());
        assert!(deliver(&["--path", "a.md"]).is_err());
        assert!(deliver(&["--text", "x", "--task", "id", "--path", "a.md"]).is_err());
        let req = deliver(&["--task", "id", "--path", "a.md", "--previous", "file"]).unwrap();
        assert_eq!(
            req.body.unwrap(),
            json!({"name":"report.md","task":"id","path":"a.md","previous":"file","text":null})
        );
        let req = parse(&["bot", "wait", "id", "--until", "project"], context).unwrap();
        assert_eq!(req.path, "/v1/bot/jobs/id/wait?until=project");
    }

    #[test]
    fn assignments_keep_the_original_commander_and_request_id() {
        let commander = json!({"task_id":"parent","role":"commander"});
        let request = parse(
            &["task", "rework", "worker", "--request", "fix", "Do this"],
            commander,
        )
        .unwrap();
        assert_eq!(request.path, "/v1/tasks/parent/dispatches/rework");
        assert_eq!(
            request.body,
            Some(json!({"task_id":"worker","request_id":"fix","instructions":"Do this"}))
        );
        let worker = json!({"task_id":"child","role":"worker"});
        assert!(parse(&["task", "dispatch", "Run"], worker.clone()).is_err());
        assert_eq!(
            parse(&["task", "read", "--limit", "7", "--after", "9"], worker)
                .unwrap()
                .path,
            "/v1/tasks/child/session/history?after=9&limit=7"
        );
        let receipt = parse(
            &["task", "result", "fix", "--commander", "parent"],
            Value::Null,
        )
        .unwrap();
        assert_eq!(receipt.path, "/v1/tasks/parent/delegations/fix");
    }

    #[test]
    fn long_form_requests_are_unambiguous() {
        assert!(parse(
            &[
                "task",
                "dispatch",
                "--commander",
                "c",
                "--timeout",
                "2",
                "run"
            ],
            Value::Null
        )
        .is_err());
        assert!(parse(
            &[
                "race",
                "start",
                "--commander",
                "c",
                "--agent",
                "codex",
                "run"
            ],
            Value::Null
        )
        .is_err());
        let race = parse(
            &[
                "race",
                "start",
                "--commander",
                "c",
                "--request",
                "race",
                "--agent",
                "codex:o3",
                "--agent",
                "pi",
                "work",
            ],
            Value::Null,
        )
        .unwrap();
        assert_eq!(
            race.body.unwrap()["agents"],
            json!([{"agent":"codex","model":"o3"},{"agent":"pi"}])
        );
        assert!(parse(&["task", "read", "abc", "3", "--after", "4"], Value::Null).is_err());
        assert!(parse(&["task", "read", "a/../b"], Value::Null).is_err());
        assert!(parse(&["task", "read", "x", "--limit", "101"], Value::Null).is_err());
    }
}
