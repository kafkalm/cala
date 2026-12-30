use serde_json::Value;

pub fn show(command: &str, data: &Value, machine: bool, host: Option<&str>, path: &str) {
    if machine || data.get("operation_id").is_some() {
        println!("{data}");
        return;
    }
    match command {
        "agent list" => {
            for row in rows(data, "agents") {
                println!(
                    "{}  {}  {}  {}",
                    text(row, "id"),
                    text(row, "source"),
                    text(row, "transport"),
                    row["name"].as_str().unwrap_or("")
                );
            }
        }
        "agent registry" => {
            for row in rows(data, "agents") {
                println!(
                    "{}  {}  {}  {}{}",
                    text(row, "id"),
                    text(row, "version"),
                    text(row, "name"),
                    text(row, "distribution"),
                    if row["registered"] == true {
                        "  ✓"
                    } else {
                        ""
                    }
                );
            }
        }
        "agent register" | "agent install" => println!("{}", text(data, "id")),
        "cloud connect" | "cloud status" | "cloud disconnect" => {
            if data["enabled"] == true {
                let state = if data["connected"] == true {
                    "connected"
                } else {
                    "offline"
                };
                println!("Cala Cloud {state}  {}", text(data, "relay_url"));
            } else {
                println!("Cala Cloud is off");
            }
        }
        "bot file" => println!("{}", text(data, "text")),
        "schedule list" | "bot schedules" => {
            for row in rows(data, "items") {
                schedule(row)
            }
        }
        "schedule get" | "schedule create" | "schedule update" | "schedule pause"
        | "schedule resume" => {
            schedule(data);
            if command == "schedule get" {
                println!("updated {}\n{}", data["updated"], text(data, "prompt"))
            }
        }
        "schedule delete" => println!(
            "{}",
            if data["removed"] == true {
                "Deleted schedule"
            } else {
                "Schedule not found"
            }
        ),
        "schedule run" if data["state"].is_null() => println!("Started {}", text(data, "flow")),
        "schedule run" => run(data),
        "schedule result" => {
            run(data);
            println!("{}\n{}", text(data, "prompt"), text(data, "summary"));
        }
        "schedule runs" | "schedule history" | "bot runs" => {
            for row in rows(data, "items") {
                run(row)
            }
        }
        "bot files" => {
            for row in rows(data, "items") {
                println!(
                    "{}  {}  v{}  {}",
                    text(row, "id"),
                    text(row, "name"),
                    row["version"],
                    text(row, "projectName")
                );
            }
        }
        "bot jobs" => {
            for row in rows(data, "items") {
                println!(
                    "{}  {}  {}  {}",
                    text(row, "id"),
                    text(row, "state"),
                    text(row, "title"),
                    text(&row["progress"], "step")
                );
            }
        }
        "task context" if data.is_null() => println!("No context measurement yet"),
        "task mark-read" => println!("Marked {} as read", text(data, "task_id")),
        "task handled" => println!(
            "{}",
            if data["dismissed"] == true {
                "Marked as handled"
            } else {
                "Reminder restored"
            }
        ),
        "agent install-log" => println!("{}", text(data, "log")),
        "task config" => {
            let window = |config: &Value| {
                config["context_window"]
                    .as_u64()
                    .map(|n| match config["context_limit_tokens"].as_u64() {
                        Some(limit) => format!("{n} ({limit} usable)"),
                        None => n.to_string(),
                    })
                    .unwrap_or_else(|| "auto".into())
            };
            let selected = &data["selected"];
            println!(
                "{}  {}",
                text(selected, "agent"),
                text(selected, "provider_id")
            );
            println!(
                "Next turn  {}  effort {}  tier {}  window {}",
                selected["model"].as_str().unwrap_or("auto"),
                selected["reasoning_effort"].as_str().unwrap_or("auto"),
                selected["service_tier"].as_str().unwrap_or("auto"),
                window(selected)
            );
            let effective = &data["effective"];
            if !effective.is_null() {
                println!(
                    "Effective  {}  effort {}  tier {}  window {}",
                    effective["model"].as_str().unwrap_or("unknown"),
                    effective["reasoning_effort"].as_str().unwrap_or("unknown"),
                    effective["service_tier"].as_str().unwrap_or("unknown"),
                    window(effective)
                );
            }
        }
        "task retention" => println!(
            "Trash: {} days · {} sessions",
            data["trash_days"], data["trashed"]
        ),
        "task purge" => println!("Queued for permanent deletion: {}", data["queued"]),
        "task restore" => println!("Restored session {}", text(data, "task_id")),
        "task delete" if data["sessions"].is_array() => {
            let sessions = rows(data, "sessions");
            if data["deleted"] == true {
                println!("Moved {} sessions to trash", sessions.len());
            } else {
                println!(
                    "Preview: {} sessions · revision {}",
                    sessions.len(),
                    text(data, "revision")
                );
            }
            for item in sessions {
                let kind = if item["fork"] == true {
                    "Fork"
                } else {
                    "Session"
                };
                print!("{}  {kind}  {}", text(item, "id"), text(item, "title"));
                if let Some(blocked) = item["blocked"].as_str() {
                    print!("  · {blocked}");
                }
                println!();
            }
        }
        "task delete" if data["deleted"] == true => {
            println!("Deleted session {}", text(data, "task_id"))
        }
        "task delete" => println!("Deletion preview unavailable on this Core"),
        "task search" => {
            for item in rows(data, "items") {
                println!(
                    "{}  {}  {} / {}  {}  {}  {}",
                    text(item, "task_id"),
                    text(item, "at"),
                    text(item, "project"),
                    text(item, "topic"),
                    text(item, "agent"),
                    text(item, "role"),
                    text(item, "text")
                );
            }
        }
        "task read" | "task wait" | "task send" | "task run" | "task resume" | "topic start"
        | "topic run"
            if data.get("task_id").is_some() && data.get("status").is_some() =>
        {
            println!(
                "{}  {}  {}",
                text(data, "task_id"),
                text(data, "status"),
                text(data, "title")
            );
            if let Some(text) = data["summary"].as_str().or_else(|| data["error"].as_str()) {
                println!("{text}");
            }
        }
        "task read" => {
            let turns = data["turns"] == true;
            for row in rows(data, "entries") {
                if turns {
                    println!("{}  {}", row["event_id"], text(row, "text"));
                } else {
                    println!("{}  {}", text(row, "role"), text(row, "text"));
                }
            }
            if let Some(cursor) = data["next_after"].as_i64() {
                let id = path
                    .split("/tasks/")
                    .nth(1)
                    .unwrap()
                    .split('/')
                    .next()
                    .unwrap();
                let target = host.map(|id| format!(" --host {id}")).unwrap_or_default();
                let bound = data["before"]
                    .as_i64()
                    .map(|end| format!(" --before {end}"))
                    .unwrap_or_default();
                let mode = if turns { " --turns" } else { "" };
                println!("Next page: cala{target} task read {id}{mode} --after {cursor}{bound}");
            }
        }
        "project sessions" => {
            let sessions = data.as_array().unwrap();
            if sessions.is_empty() {
                println!("No native sessions for this project");
            }
            for item in sessions {
                println!(
                    "{}  {}  {}\n  {}",
                    text(item, "agent"),
                    text(item, "title"),
                    text(item, "native_session_id"),
                    text(item, "cwd")
                );
            }
        }
        "project list" | "topic list" | "task list" => {
            let items = data.as_array().unwrap();
            if items.is_empty() {
                println!("No {}s", command.split_whitespace().next().unwrap());
            }
            for item in items {
                if command == "project list" {
                    println!("{}  {}", text(item, "id"), text(item, "name"));
                } else if let Some(expiry) = item["purge_at"]
                    .as_i64()
                    .and_then(|s| chrono::DateTime::from_timestamp(s, 0))
                {
                    println!(
                        "{}  {}  expires {}",
                        text(item, "id"),
                        text(item, "title"),
                        expiry.format("%Y-%m-%d %H:%M UTC")
                    );
                } else {
                    println!(
                        "{}  {}  {}",
                        text(item, "id"),
                        text(item, "title"),
                        text(item, "status")
                    );
                }
            }
        }
        "topic start" => println!(
            "Topic  {}  {}\nTask   {}  {}",
            text(&data["topic"], "id"),
            text(&data["topic"], "title"),
            text(&data["task"], "id"),
            text(&data["task"], "status")
        ),
        "provider usage" => print_provider_usage(data),
        "task dispatch" | "task rework" | "task result" => {
            println!(
                "{}  {}  {}",
                text(data, "request_id"),
                text(data, "task_id"),
                text(data, "status")
            );
            if let Some(summary) = data["result"]["summary"].as_str() {
                println!("{summary}")
            }
            if let Some(error) = data["result"]["error"].as_str() {
                println!("{error}")
            }
        }
        "race get" | "race start" => {
            println!("Race  {}", text(data, "race_id"));
            for entry in rows(data, "entries") {
                println!(
                    "{}  {}  {}",
                    text(entry, "id"),
                    text(entry, "status"),
                    text(entry, "summary")
                );
            }
            if let Some(decision) = data["decision"].as_str() {
                println!("Selected  {decision}")
            }
        }
        "race choose" if data["decision"].is_string() => {
            println!("Selected  {}", text(data, "decision"))
        }
        "bot capabilities" => {
            if let Some(groups) = data["groups"].as_array() {
                for group in groups {
                    println!("{}", group.as_str().unwrap_or_default());
                }
            } else {
                for route in rows(data, "routes") {
                    println!(
                        "{:6} {}  {}",
                        text(route, "method"),
                        text(route, "path"),
                        text(route, "input")
                    );
                }
            }
        }
        "memory list" | "bot activity" | "bot operations" | "bot attention" => {
            if command == "bot attention" {
                println!(
                    "{} items, {} need your input",
                    data["total"], data["requires_user"]
                );
            }
            for item in rows(data, "items") {
                match command {
                    "memory list" => println!(
                        "{}  {}  {}  {}",
                        item["revision"],
                        text(item, "scope"),
                        text(item, "key"),
                        text(item, "value")
                    ),
                    "bot attention" => println!(
                        "{}  {}  {}  {}",
                        text(item, "kind"),
                        text(item, "project_name"),
                        text(item, "topic_title"),
                        text(item, "task")
                    ),
                    "bot operations" => println!(
                        "{}  {}  {}  {}  {}",
                        text(item, "id"),
                        text(item, "method"),
                        text(item, "path"),
                        text(item, "state"),
                        text(item, "reason")
                    ),
                    _ => println!(
                        "{}  {}  {}",
                        text(item, "id"),
                        text(item, "kind"),
                        text(item, "text")
                    ),
                }
            }
            if let Some(cursor) = data["next"].as_i64() {
                println!("Next page: --before {cursor}")
            }
            if let Some(unavailable) = data["unavailable"].as_array().filter(|v| !v.is_empty()) {
                println!("Unavailable: {}", Value::Array(unavailable.clone()));
            }
        }
        "board" if host.is_some() || data["projects"].is_array() => board(data),
        "board" => {
            for device in rows(data, "hosts") {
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
        _ => println!("{data}"),
    }
    if matches!(
        command,
        "bot files"
            | "bot schedules"
            | "bot runs"
            | "schedule list"
            | "schedule runs"
            | "schedule history"
            | "task search"
    ) {
        if let Some(cursor) = data["next"].as_i64() {
            println!("Next page: --before {cursor}");
        }
    }
}

fn instant(ms: &Value, zone: &str) -> String {
    let Some(time) = ms
        .as_i64()
        .and_then(|n| jiff::Timestamp::from_millisecond(n).ok())
    else {
        return "-".into();
    };
    time.in_tz(zone)
        .map(|local| local.strftime("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|_| time.to_string())
}

fn schedule(row: &Value) {
    let days = rows(row, "days")
        .iter()
        .filter_map(Value::as_u64)
        .collect::<Vec<_>>();
    let frequency = match days.as_slice() {
        [1, 2, 3, 4, 5, 6, 7] => "daily".into(),
        [1, 2, 3, 4, 5] => "weekdays".into(),
        [6, 7] => "weekends".into(),
        _ => days
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(","),
    };
    let rule = &row["rule"];
    let timing = if let Some(minutes) = rule["every"].as_u64() {
        format!("every {minutes} min")
    } else if let Some(pattern) = rule["cron"].as_str() {
        format!("cron {pattern}")
    } else if let Some(local) = rule["at"].as_str() {
        format!("once {local}")
    } else {
        format!("{frequency} {}", text(row, "time"))
    };
    let zone = text(row, "zone");
    let mut when = if row["archived"] == true {
        "archived".to_owned()
    } else if row["busy"] == true {
        "running".to_owned()
    } else if row["enabled"] != true {
        "paused".to_owned()
    } else if row["blocked"] == true {
        match text(row, "blockedReason") {
            "session" => "session busy",
            "target" => "target unavailable",
            "input" => "waiting for input",
            "approval" => "waiting for approval",
            "firstTurn" => "waiting for the first turn",
            "maintenance" => "session switching or compacting",
            _ => "needs attention",
        }
        .to_owned()
    } else {
        format!("next {}", instant(&row["next"], zone))
    };
    if row["deferred"] == true {
        when.push_str(" · one run pending");
    }
    println!(
        "{}  {}  {} {}  {}  {}",
        text(row, "id"),
        text(row, "name"),
        timing,
        zone,
        when,
        if let Some(task) = row["task"].as_str() {
            format!(
                "{} · {} ({task})",
                text(row, "projectName"),
                text(row, "taskName")
            )
        } else if row["execution"] == "legacy_bot" {
            format!("Bot · {}", text(row, "projectName"))
        } else {
            format!(
                "{} · {} · {} {}",
                text(row, "projectName"),
                row["topic"].as_str().unwrap_or("project"),
                text(row, "execution"),
                row["target_task"]
                    .as_str()
                    .or(row["target_topic"].as_str())
                    .unwrap_or("")
            )
        }
    );
}

fn run(row: &Value) {
    print!(
        "{}  {} UTC  {}",
        text(row, "id"),
        instant(&row["at"], "UTC"),
        text(row, "state")
    );
    for key in ["name", "trigger", "error"] {
        if let Some(v) = row[key].as_str() {
            print!("  {v}");
        }
    }
    if let Some(ms) = row["duration_ms"].as_i64() {
        print!("  {ms}ms");
    }
    if row["prompt"].is_null() {
        if let Some(v) = row["summary"].as_str().and_then(|s| s.lines().next()) {
            print!("  {v}");
        }
    }
    for key in ["result", "file"] {
        if let Some(id) = row[key].as_str() {
            print!("  {key} {id}")
        }
    }
    println!();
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
                "{name}  {tokens} tokens  {cost}  {}",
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
