use super::catalog::{id, ROUTES};
use anyhow::{bail, ensure, Context, Result};
use clap::ArgMatches;
use reqwest::Method;
use serde_json::{json, Value};
use std::{
    env,
    io::{self, IsTerminal, Read},
};

pub struct Request {
    pub method: Method,
    pub path: String,
    pub body: Option<Value>,
}

fn input(raw: &str) -> Result<String> {
    if raw != "-" {
        return Ok(raw.into());
    }
    let mut text = String::new();
    io::stdin().read_to_string(&mut text)?;
    Ok(text)
}

fn weekdays(raw: &str) -> Result<Vec<u8>> {
    match raw {
        "daily" => Ok((1..=7).collect()),
        "weekdays" => Ok((1..=5).collect()),
        "weekends" => Ok(vec![6, 7]),
        _ => raw
            .split(',')
            .map(|part| {
                part.trim()
                    .parse::<u8>()
                    .ok()
                    .filter(|day| (1..=7).contains(day))
                    .context(
                        "Use daily, weekdays, weekends or weekday numbers 1–7 separated by commas",
                    )
            })
            .collect(),
    }
}

fn data(raw: &str) -> Result<Value> {
    serde_json::from_str(&input(raw)?).context("Expected JSON or - for stdin")
}

pub fn secret(prompt: &str) -> Result<String> {
    let key = if io::stdin().is_terminal() {
        rpassword::prompt_password(prompt)?
    } else {
        let mut line = String::new();
        io::stdin().read_line(&mut line)?;
        line
    };
    ensure!(!key.trim().is_empty(), "Enter a key");
    Ok(key.trim().to_owned())
}

fn provider(args: &ArgMatches, role: &str) -> Result<Value> {
    let source = args.get_one::<String>("SOURCE").unwrap().as_str();
    let name = args.get_one::<String>("NAME");
    let project = args.get_one::<String>("project");
    ensure!(
        project.is_none() || !matches!(role, "bot" | "task" | "worker" | "commander"),
        "Create a separate provider without --project"
    );
    let interactive = matches!(role, "bot" | "task" | "worker" | "commander");
    if let Some(protocol) = args.get_one::<String>("protocol") {
        ensure!(
            source == "custom",
            "Use provider add custom with --protocol"
        );
        let reuse = args.get_one::<String>("reuse-key-from");
        let base = args.get_one::<String>("base-url");
        ensure!(
            base.is_some() || reuse.is_some(),
            "Specify --base-url or --reuse-key-from"
        );
        let mut input = json!({"kind":"api","source":source,"name":name,"protocol":protocol,"base_url":base,"project_id":project});
        if let Some(id) = reuse {
            input["reuse_key_from"] = json!(id);
        } else if !interactive {
            input["api_key"] = json!(secret("API key: ")?);
        }
        return Ok(input);
    }
    ensure!(source != "custom", "Specify --protocol for custom APIs");
    if !matches!(source, "openrouter" | "openai" | "anthropic" | "deepseek") {
        ensure!(
            name.is_none() && project.is_none(),
            "Pass provider settings in the JSON body"
        );
        return data(source);
    }
    let mut input = json!({"kind":"api","source":source,"name":name,"project_id":project});
    if !interactive {
        input["api_key"] = json!(secret("API key: ")?);
    }
    Ok(input)
}

pub fn context(scope: &Value) -> Value {
    let mut result = json!({});
    for field in [
        "role",
        "task_id",
        "session_id",
        "topic_id",
        "project_id",
        "space_id",
        "flow_id",
    ] {
        let key = format!("CALA_{}", field.to_uppercase());
        if let Some(value) = scope[&key]
            .as_str()
            .map(str::to_owned)
            .or_else(|| env::var(&key).ok())
        {
            if !value.is_empty() {
                result[field] = value.into();
            }
        }
    }
    result
}

fn context_window(value: &str) -> Result<Value> {
    if value.eq_ignore_ascii_case("auto") {
        return Ok(Value::Null);
    }
    let digits = if let Some(number) = value.strip_suffix(['k', 'K', 'm', 'M']) {
        let places = if value.ends_with(['m', 'M']) { 6 } else { 3 };
        let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
        ensure!(
            !whole.is_empty() && fraction.len() <= places,
            "Expected a window such as 272k or 1M"
        );
        format!("{whole}{fraction:0<places$}")
    } else {
        value.to_owned()
    };
    let tokens = digits
        .parse::<i64>()
        .ok()
        .filter(|n| *n > 1)
        .context("Expected a positive token count, 272k, 1M or auto")?;
    Ok(tokens.into())
}

#[test]
fn cli_window_accepts_raw_tokens_or_decimal_units() {
    assert_eq!(context_window("auto").unwrap(), Value::Null);
    for (v, digits) in [
        ("272000", 272000),
        ("272k", 272000),
        ("200.504K", 200504),
        ("200.5k", 200500),
        ("1M", 1000000),
        ("1.25m", 1250000),
    ] {
        assert_eq!(context_window(v).unwrap(), digits);
    }
    for v in [
        "0",
        "-1",
        "1.2345k",
        "1.0000001M",
        "random",
        "9223372036854776k",
    ] {
        assert!(context_window(v).is_err(), "{v}");
    }
}

pub fn prepare(name: &str, args: &ArgMatches, ctx: &Value) -> Result<Request> {
    let get = |key| args.get_one::<String>(key).map(String::as_str);
    let required = |key| get(key).unwrap();
    let number = |key| args.get_one::<u64>(key).copied();
    if name == "api" {
        return Ok(Request {
            method: Method::from_bytes(required("METHOD").to_uppercase().as_bytes())?,
            path: required("PATH").to_owned(),
            body: get("JSON").map(data).transpose()?,
        });
    }
    let &(_, method, template, _) = ROUTES
        .iter()
        .find(|r| r.0 == name)
        .context("Unknown Core command")?;
    let template = if name == "extension update" && get("service").is_none() {
        "/v1/extensions/update"
    } else {
        template
    };
    let template = if name == "race start"
        && (get("fork-from").is_some()
            || get("topic").is_some()
            || (get("commander").is_none() && ctx["role"] != "commander"))
    {
        "/v1/topics/{topic}/races"
    } else if name == "task read" && args.get_flag("last") {
        "/v1/tasks/{task}/result"
    } else {
        template
    };
    let mut path = String::new();
    for segment in template.split('/').skip(1) {
        path.push('/');
        if let Some(field) = segment.strip_prefix('{').and_then(|v| v.strip_suffix('}')) {
            let value = match field {
                "service" if required("service") == "lark" => {
                    ensure!(
                        name != "extension uninstall",
                        "Lark shares the Feishu extension. Uninstall feishu to remove both."
                    );
                    "feishu"
                }
                "task" => get("task")
                    .or_else(|| ctx["task_id"].as_str())
                    .context("Specify a task ID outside a Cala session")?,
                "topic" if name == "race start" => {
                    get("topic").or_else(|| ctx["topic_id"].as_str()).context(
                        "Specify --topic ID for a Topic race or --commander ID for a worker race",
                    )?
                }
                "commander" => get("commander")
                    .or_else(|| {
                        ctx["task_id"]
                            .as_str()
                            .filter(|_| ctx["role"] == "commander")
                    })
                    .context("Use a Commander session or specify --commander ID")?,
                _ => required(field),
            };
            path.push_str(&id(value).map_err(anyhow::Error::msg)?)
        } else {
            path.push_str(segment);
        }
    }
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    let mut param = |field: &str, value: Option<&str>| {
        if let Some(v) = value {
            query.append_pair(field, v);
        }
    };
    let mut body = None;
    match name {
        "cloud connect" => body = Some(json!({"url":required("URL")})),
        "peer ssh" => body = Some(json!({"target":required("TARGET")})),
        "connector connect" | "connector status" => {
            let service = required("service");
            ensure!(
                matches!(service, "feishu" | "lark" | "slack"),
                "Expected feishu, lark or slack"
            );
            if service == "lark" {
                match get("ACCOUNT") {
                    None | Some("default") => param("draft", Some("lark")),
                    Some(id) => {
                        ensure!(
                            id == "lark" || id.starts_with("lark-"),
                            "Expected a Lark account"
                        );
                        param("account", Some(id));
                    }
                }
            } else {
                ensure!(
                    service != "feishu"
                        || !get("ACCOUNT")
                            .is_some_and(|id| id == "lark" || id.starts_with("lark-")),
                    "Expected a Feishu account"
                );
                param("account", get("ACCOUNT"));
            }
        }
        "connector install" => body = get("EXTRA").map(data).transpose()?,
        "agent install" => {
            let mut package = json!({"source":"registry","id":required("ID")});
            if let Some(version) = get("VERSION") {
                package["version"] = version.into();
            }
            body = Some(package);
        }
        "agent register" => {
            body = Some(
                json!({"source":"local","name":required("NAME"),"command":required("COMMAND"),"arguments":get("ARGUMENTS").unwrap_or_default()}),
            )
        }
        "provider list" => param("agent", get("agent")),
        "models" | "agent models" => param("provider_id", get("provider")),
        "provider add" => body = Some(provider(args, ctx["role"].as_str().unwrap_or_default())?),
        "radar concurrency" => body = Some(json!({"concurrency":args.get_one::<u16>("N")})),
        "radar github add" => body = Some(json!({"kind":"github","target":required("REPO")})),
        "radar feishu add" => body = Some(json!({"kind":"feishu","target":get("CHAT")})),
        "radar email add" => {
            body = Some(
                json!({"kind":"email","account":required("ACCOUNT"),"target":get("FOLDER").unwrap_or("INBOX")}),
            )
        }
        "radar start" => {
            if let Some(finding) = get("EXTRA") {
                path = format!(
                    "/v1/projects/{}/radar/findings/{}/start",
                    required("project"),
                    id(finding).map_err(anyhow::Error::msg)?
                );
            }
        }
        "board" => {
            if let Some(space) = get("space").or_else(|| ctx["space_id"].as_str()) {
                path = if ctx["role"] == "bot"
                    || (ctx["role"].is_null() && !args.contains_id("host"))
                {
                    format!("/v1/workspace/spaces/{space}/snapshot")
                } else {
                    format!("/v1/spaces/{space}/snapshot")
                };
            } else if args.contains_id("host") {
                path = "/v1/snapshot".into();
            }
        }
        "topic list" => param(
            "project_id",
            Some(
                get("PROJECT")
                    .or_else(|| ctx["project_id"].as_str())
                    .context("Specify a project ID")?,
            ),
        ),
        "task list" => {
            if args.get_flag("deleted") {
                param("deleted", Some("true"));
            }
            param(
                "topic_id",
                Some(
                    get("TOPIC")
                        .or_else(|| ctx["topic_id"].as_str())
                        .context("Specify a topic ID")?,
                ),
            );
        }
        "task search" => {
            param("q", get("TEXT"));
            param("topic_id", get("topic"));
            param("project_id", get("project"));
            param(
                "space",
                get("space").or_else(|| {
                    if get("project").is_none() && get("topic").is_none() {
                        ctx["space_id"].as_str()
                    } else {
                        None
                    }
                }),
            );
            param("limit", number("limit").map(|n| n.to_string()).as_deref());
            param(
                "before",
                args.get_one::<i64>("before")
                    .map(|n| n.to_string())
                    .as_deref(),
            );
        }
        "task wait" => param(
            "start",
            args.get_one::<i64>("start")
                .map(|n| n.to_string())
                .as_deref(),
        ),
        "task changes" | "topic changes" => {
            param("path", get("path"));
            param("scope", get("scope"));
            if args.get_flag("head") {
                param("head", Some("true"))
            }
        }
        "task handled" => {
            body = Some(
                json!({"current":get("review").is_none(),"review":get("review"),"dismissed":!args.get_flag("undo")}),
            )
        }
        "task account" => {
            body = Some(
                json!({"account":get("ACCOUNT"),"auto_switch":args.get_one::<bool>("auto-switch").copied().unwrap_or(false)}),
            )
        }
        "task stop-process" => {
            body = Some(
                json!({"pid":args.get_one::<u32>("PID"),"target":required("TARGET"),"tree":args.get_flag("tree"),"force":get("force")}),
            )
        }
        "task file" => {
            param("path", get("PATH"));
            param("event", number("event").map(|n| n.to_string()).as_deref());
        }
        "topic rename" => body = Some(json!({"title":required("TITLE")})),
        "topic sources" => {
            param("offset", number("offset").map(|n| n.to_string()).as_deref());
            param("target", get("target"));
        }
        "topic add-source" => body = Some(json!({"url":required("URL"),"label":get("LABEL")})),
        "agent set-defaults" => {
            body = Some(
                json!({"provider_id":required("PROVIDER"),"model":get("model"),"reasoning_effort":get("effort"),"service_tier":get("service-tier")}),
            )
        }
        "agent executable" => body = Some(json!({"path":required("PATH")})),
        "agent update" => body = Some(json!({"component":get("component")})),
        "agent installations" | "agent versions" | "provider accounts" => {
            if args.get_flag("refresh") {
                param("refresh", Some("true"))
            }
        }
        "task files" => {
            param("path", get("path"));
            if let Some(q) = get("query") {
                param("mode", Some("name"));
                param("q", Some(q));
            }
            if let Some(q) = get("content") {
                param("mode", Some("content"));
                param("q", Some(q));
            }
            param("cursor", get("cursor"));
        }
        "bot ask" => body = Some(json!({"prompt":input(required("TEXT"))?})),
        "project list" => {
            param("projects_only", Some("true"));
            if let Some(space) = get("space").or_else(|| ctx["space_id"].as_str()) {
                path = format!("/v1/spaces/{space}/snapshot")
            }
        }
        "project sessions" => {
            if let Some(project) = get("PROJECT").or_else(|| ctx["project_id"].as_str()) {
                param("project_id", Some(project));
            } else {
                ensure!(!args.contains_id("host"), "Specify the remote project ID");
                let cwd = env::current_dir()?.canonicalize()?;
                param("workdir", Some(&cwd.to_string_lossy()));
            }
        }
        "project create" => {
            let name = required("NAME");
            body = Some(if name == "-" || name.trim_start().starts_with('{') {
                ensure!(
                    get("workdir").is_none() && get("space").is_none(),
                    "Pass project settings in the JSON body"
                );
                data(name)?
            } else {
                json!({"name":name,"space_id":get("space").or_else(||ctx["space_id"].as_str()),"workdir":get("workdir")})
            });
        }
        "topic create" | "topic start" => {
            let project = required("PROJECT");
            body = Some(if let Some(title) = get("TITLE") {
                json!({"project_id":id(project).map_err(anyhow::Error::msg)?,"title":title,"prompt":get("prompt").map(input).transpose()?})
            } else {
                ensure!(
                    project == "-" || project.trim_start().starts_with('{'),
                    "Expected PROJECT TITLE, JSON or -"
                );
                data(project)?
            });
        }
        "task create" => {
            let topic = required("TOPIC");
            let mut task = if let Some(title) = get("TITLE") {
                let prompt = get("prompt")
                    .map(input)
                    .transpose()?
                    .unwrap_or_else(|| title.into());
                json!({"topic_id":id(topic).map_err(anyhow::Error::msg)?,"title":title,"prompt":prompt})
            } else {
                ensure!(
                    topic == "-" || topic.trim_start().starts_with('{'),
                    "Expected TOPIC TITLE, JSON or -"
                );
                data(topic)?
            };
            if args.get_flag("child") {
                task.as_object_mut()
                    .context("Expected a task object")?
                    .insert("child".into(), true.into());
            }
            if let Some(parent) = get("parent") {
                task.as_object_mut()
                    .context("Expected a task object")?
                    .insert("parent_task_id".into(), parent.into());
            }
            body = Some(task);
        }
        "task delete" if args.get_flag("dry-run") => {
            return Ok(Request {
                method: Method::GET,
                path: format!("{path}?delete_preview=true"),
                body: None,
            });
        }
        "task delete" if args.get_flag("cascade") => {
            param("cascade", Some("true"));
            param("expected", get("expected"));
        }
        "task purge" => {
            body = Some(if args.get_flag("all") {
                json!({"all":true})
            } else {
                json!({"task_id":required("ID")})
            })
        }
        "task retention" => {
            if let Some(days) = number("days") {
                return Ok(Request {
                    method: Method::PATCH,
                    path,
                    body: Some(json!({"trash_days":days})),
                });
            }
        }
        "task config" => {
            let mut patch = json!({});
            if let Some(provider) = get("provider") {
                patch["provider_id"] = provider.into()
            }
            for (flag, field) in [
                ("model", "model"),
                ("effort", "reasoning_effort"),
                ("service-tier", "service_tier"),
            ] {
                if let Some(value) = get(flag) {
                    patch[field] = json!((value != "auto").then_some(value));
                }
            }
            if let Some(value) = get("context-window") {
                patch["context_window"] = context_window(value)?;
            }
            if patch != json!({}) {
                return Ok(Request {
                    method: Method::PATCH,
                    path,
                    body: Some(patch),
                });
            }
        }
        "task send" => {
            let mut message = json!({"prompt":input(required("TEXT"))?});
            if args.get_flag("if-idle") {
                message["expected_idle"] = true.into();
            }
            body = Some(message);
        }
        "race get" => param("summary", Some("true")),
        "task read" => {
            if args.get_flag("turns") {
                param("turns", Some("true"));
            }
            let after = number("after").or_else(|| number("CURSOR"));
            param(
                "before",
                args.get_one::<i64>("before")
                    .map(|v| v.to_string())
                    .as_deref(),
            );
            param("after", after.map(|v| v.to_string()).as_deref());
            param("limit", number("limit").map(|v| v.to_string()).as_deref());
        }
        "task dispatch" | "task rework" | "race start" => {
            let request = get("request").map(str::to_owned).unwrap_or_else(|| {
                args.get_one::<uuid::Uuid>("key")
                    .copied()
                    .unwrap_or_else(uuid::Uuid::new_v4)
                    .to_string()
            });
            let mut job = json!({"request_id":request,"instructions":input(required("TEXT"))?});
            if name == "task rework" {
                job["task_id"] = required("WORKER").into();
            }
            if name == "race start" {
                let mut agents = Vec::new();
                for value in args.get_many::<String>("agent").unwrap() {
                    if value == "-" || value.trim_start().starts_with('{') {
                        let entry = data(value)?;
                        ensure!(
                            entry["agent"].is_string(),
                            "Expected an agent in each entry"
                        );
                        agents.push(entry);
                        continue;
                    }
                    let (kind, model) = value
                        .split_once(':')
                        .map_or((value.as_str(), None), |(k, m)| (k, Some(m)));
                    ensure!(
                        !kind.is_empty() && model != Some(""),
                        "Expected AGENT or AGENT:MODEL"
                    );
                    let mut choice = json!({"agent":kind});
                    if let Some(m) = model {
                        choice["model"] = m.into()
                    }
                    agents.push(choice);
                }
                ensure!(agents.len() >= 2, "Use --agent at least twice");
                if let Some(values) = args.get_many::<String>("branch") {
                    ensure!(values.len() == agents.len(), "Use one --branch per agent");
                    for (entry, part) in agents.iter_mut().zip(values) {
                        entry["prompt"] = part.clone().into();
                    }
                }
                job["agents"] = agents.into();
            }
            body = Some(job);
        }
        "race choose" => {
            body = Some(json!({"task_id":required("WINNER"),"confirm":args.get_flag("confirm")}))
        }
        "changes" => param("after", Some(&number("CURSOR").unwrap_or(0).to_string())),
        "bot capabilities" => param("group", get("GROUP")),
        "schedule create" | "schedule update" | "schedule pause" | "schedule resume" => {
            let create = name == "schedule create";
            let mut draft = if create {
                json!({"name":required("NAME"),"enabled":!args.get_flag("paused")})
            } else {
                let mut patch = json!({"id":required("ID")});
                if let Some(revision) = number("updated") {
                    patch["updated"] = revision.into()
                }
                patch
            };
            if matches!(name, "schedule pause" | "schedule resume") {
                draft["enabled"] = json!(name == "schedule resume");
            } else {
                if !create {
                    if let Some(title) = get("name") {
                        draft["name"] = title.into()
                    }
                }
                if let Some(minutes) = number("every") {
                    draft["rule"] = json!({"every":minutes});
                } else if let Some(pattern) = get("cron") {
                    draft["rule"] = json!({"cron":pattern});
                } else if let Some(local) = get("at") {
                    draft["rule"] = json!({"at":local});
                }
                for key in ["time", "zone"] {
                    if let Some(value) = get(key) {
                        draft[key] = value.into()
                    }
                }
                if let Some(prompt) = get("prompt") {
                    draft["prompt"] = input(prompt)?.into()
                }
                if let Some(days) = get("days") {
                    draft["days"] = json!(weekdays(days)?)
                }
                for (flag, field) in [
                    ("execution", "execution"),
                    ("topic", "topic"),
                    ("target-topic", "target_topic"),
                    ("target-session", "target_task"),
                    ("session", "task"),
                    ("project", "project"),
                    ("agent", "agent"),
                    ("provider", "provider_id"),
                    ("model", "model"),
                ] {
                    if let Some(value) = get(flag) {
                        draft[field] = value.into();
                    }
                }
                let mode = get("execution").is_some()
                    || get("topic").is_some()
                    || get("target-topic").is_some()
                    || get("target-session").is_some();
                if get("project").is_some() && mode {
                    draft["owner"] = "project".into();
                }
                let independent = args.get_flag("independent") || args.get_flag("global");
                if args.get_flag("global") {
                    draft["project"] = Value::Null;
                } else if create
                    && get("session").is_none()
                    && get("project").is_none()
                    && get("topic").is_none()
                {
                    if let Some(project) = ctx["project_id"].as_str() {
                        draft["project"] = project.into();
                    }
                }
                if independent
                    || (create
                        && !mode
                        && get("session").is_none()
                        && get("project").is_none()
                        && (ctx["task_id"].is_null() || ctx["role"] == "bot"))
                {
                    // Preserve terminal and explicit independent Bot jobs without
                    // turning a project-scoped Core plan into a Bot job.
                    path = "/v1/bot/schedules".into();
                    draft["task"] = Value::Null;
                } else if create && !mode && get("session").is_none() && get("project").is_none() {
                    draft["task"] = ctx["task_id"].clone();
                }
                if create {
                    if let Some(space) = ctx["space_id"].as_str() {
                        draft["space"] = space.into()
                    }
                }
            }
            body = Some(draft);
        }
        "schedule list" | "schedule runs" | "schedule history" | "bot schedules" | "bot runs" => {
            if matches!(name, "schedule history" | "schedule list") {
                param("project", get("project"));
            }
            if matches!(name, "schedule runs" | "schedule history") {
                param("state", get("state"));
                for key in ["from", "to"] {
                    param(key, number(key).map(|v| v.to_string()).as_deref());
                }
            }
            if name == "schedule list" {
                param("topic", get("topic"));
                let current = ctx["task_id"].as_str().filter(|_| {
                    ctx["role"] != "bot"
                        && !args.get_flag("all")
                        && get("topic").is_none()
                        && get("project").is_none()
                });
                param("task", get("session").or(current));
            }
            if matches!(name, "schedule list" | "bot schedules") {
                param("q", get("query"));
            }
            param("before", number("before").map(|v| v.to_string()).as_deref());
            param("limit", number("limit").map(|v| v.to_string()).as_deref());
        }
        "bot file" => param("text", Some("true")),
        "bot deliver" => {
            body = Some(
                json!({"name":required("NAME"),"text":get("text").map(input).transpose()?,"task":get("task"),"path":get("path"),"previous":get("previous")}),
            )
        }
        "bot progress" => {
            body = Some(
                json!({"title":required("TITLE"),"step":required("STEP"),"completed":number("completed"),"total":number("total"),"next":args.get_many::<String>("next").into_iter().flatten().collect::<Vec<_>>() }),
            )
        }
        "bot delegate" => {
            body = Some(json!({"title":required("TITLE"),"prompt":input(required("PROMPT"))?}))
        }
        "bot stop" | "bot forward" => body = Some(json!({"anchor":get("anchor")})),
        "bot wait" => {
            param("until", get("until"));
            param("anchor", get("anchor"));
        }
        "bot context" => {
            for key in ["cursor", "scope", "attachment"] {
                param(key, get(key));
            }
        }
        "bot operations" => {
            param(
                "flow",
                Some(
                    get("FLOW")
                        .or_else(|| ctx["flow_id"].as_str())
                        .context("Specify a flow ID outside Cala Bot")?,
                ),
            );
            param("before", number("before").map(|v| v.to_string()).as_deref());
        }
        "bot watch" => {
            body = Some(
                json!({"topic":required("TOPIC"),"enabled":!args.get_flag("stop"),"read":args.get_flag("read")}),
            )
        }
        "bot attention" => {
            param(
                "space",
                Some(
                    get("space")
                        .or_else(|| ctx["space_id"].as_str())
                        .unwrap_or("personal"),
                ),
            );
            param("project", get("project"));
        }
        "bot activity" | "bot files" | "memory list" => {
            param("q", get("query"));
            param("project", get("project"));
            param("before", number("before").map(|v| v.to_string()).as_deref());
            param("limit", number("limit").map(|v| v.to_string()).as_deref());
            if name == "bot activity" {
                param("tab", get("tab"));
                param("flow", get("flow"));
            } else if name == "bot files" {
                param("series", get("series"));
                param("type", get("type"));
            } else {
                param("space", get("space"));
            }
        }
        "memory set" => {
            let (scope, owner) = if let Some(p) = get("project") {
                ("project", p)
            } else if let Some(s) = get("space") {
                ("space", s)
            } else {
                ("global", "")
            };
            body = Some(
                json!({"scope":scope,"owner":owner,"key":required("KEY"),"value":input(required("VALUE"))?,"kind":required("kind"),"expected":number("expected")}),
            );
        }
        _ if args.try_contains_id("JSON").unwrap_or(false) => {
            body = get("JSON").map(data).transpose()?
        }
        _ => {}
    }
    let query = query.finish();
    if !query.is_empty() {
        path.push('?');
        path.push_str(&query);
    }
    if name == "memory forget" && required("revision").parse::<u64>().is_err() {
        bail!("Expected a numeric revision")
    }
    if matches!(name, "task create" | "race start") {
        if let Some(id) = get("fork-from") {
            let fields = body
                .as_mut()
                .and_then(Value::as_object_mut)
                .context("Expected an object")?;
            fields.insert("fork_from".into(), id.into());
            if let Some(event) = args.get_one::<i64>("fork-at") {
                fields.insert("fork_at".into(), (*event).into());
            }
        }
    }
    if matches!(name, "task create" | "topic start") {
        if let Some(value) = get("context-window") {
            body.as_mut()
                .and_then(Value::as_object_mut)
                .context("Expected an object")?
                .insert("context_window".into(), context_window(value)?);
        }
    }
    Ok(Request {
        method: Method::from_bytes(method.as_bytes())?,
        path,
        body,
    })
}
