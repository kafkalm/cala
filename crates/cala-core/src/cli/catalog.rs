//! Route descriptions drive both help and execution, including the API shortcut list.
use clap::{arg, value_parser, Arg, ArgAction, Command};

type Route = (&'static str, &'static str, &'static str, &'static str);

#[rustfmt::skip]
pub const ROUTES: &[Route] = &[
    ("board", "GET", "/v1/workspace/snapshot", "Show project progress across devices"),
    ("space list", "GET", "/v1/spaces", "List spaces"),
    ("project list", "GET", "/v1/snapshot", "List projects"),
    ("project sessions", "GET", "/v1/project-sessions", "Find native Agent sessions and their working directories"),
    ("project create", "POST", "/v1/projects", "Create a project from a name or JSON"),
    ("project set", "PATCH", "/v1/projects/{project}", "Change project defaults"),
    ("topic list", "GET", "/v1/topics", "List topics in a project"),
    ("topic rename", "PATCH", "/v1/topics/{topic}", "Rename a Topic"),
    ("topic changes", "GET", "/v1/topics/{topic}/changes", "Show checkout changes or a file patch"),
    ("topic sources", "GET", "/v1/topics/{topic}/sources", "List linked sources"),
    ("topic add-source", "POST", "/v1/topics/{topic}/sources", "Link a URL"),
    ("topic remove-source", "DELETE", "/v1/topics/{topic}/sources/{source}", "Remove a linked source"),
    ("topic create", "POST", "/v1/topics", "Save a draft without starting work"),
    ("topic start", "POST", "/v1/topics/start", "Create a topic and start its first task"),
    ("topic run", "POST", "/v1/topics/{topic}/run", "Start a saved topic"),
    ("topic archive", "POST", "/v1/topics/{topic}/archive", "Move a topic to the archive"),
    ("topic restore", "DELETE", "/v1/topics/{topic}/archive", "Restore an archived topic"),
    ("task list", "GET", "/v1/tasks", "List tasks in a topic"),
    ("task search", "GET", "/v1/tasks", "Find tasks by title, prompts or final replies"),
    ("task wait", "GET", "/v1/tasks/{task}/result", "Wait for this turn to end or need input"),
    ("task changes", "GET", "/v1/tasks/{task}/changes", "List worktree changes or show one patch"),
    ("task mark-read", "POST", "/v1/tasks/{task}/read", "Mark a session as read"),
    ("task handled", "POST", "/v1/tasks/{task}/reply-review", "Mark a failure or reply reminder as handled"),
    ("task context", "GET", "/v1/tasks/{task}/session/context", "Inspect context usage"),
    ("task processes", "GET", "/v1/tasks/{task}/session/processes", "List session processes and stop targets"),
    ("task stop-process", "POST", "/v1/tasks/{task}/session/processes/stop", "Stop a process listed by task processes"),
    ("task account", "POST", "/v1/tasks/{task}/account", "Set the native account or automatic account switching policy"),
    ("task file", "GET", "/v1/tasks/{task}/file", "Read a workspace file to stdout"),
    ("task files", "GET", "/v1/tasks/{task}/files", "Browse, find by name or search file contents"),
    ("task get", "GET", "/v1/tasks/{task}", "Show a task and its session"),
    ("task config", "GET", "/v1/tasks/{task}/session/config", "Show or change model, reasoning effort, speed and context window for the next turn"),
    ("task delete", "DELETE", "/v1/tasks/{task}", "Move an idle session to trash. Keeps its Topic and files"),
    ("task retention","GET","/v1/session-retention","View or change how long deleted sessions stay recoverable"),
    ("task purge","POST","/v1/session-trash/purge","Permanently purge a trashed session or empty this executor's trash"),
    ("task restore", "POST", "/v1/tasks/{task}/restore", "Restore a deleted session without starting it"),
    ("task read", "GET", "/v1/tasks/{task}/session/history", "Read history oldest first, or --last for the latest turn"),
    ("task send", "POST", "/v1/tasks/{task}/reply", "Steer an active turn or start a follow-up when idle"),
    ("task requests", "GET", "/v1/tasks/{task}/requests", "List questions and approvals"),
    ("task respond", "POST", "/v1/tasks/{task}/requests/{request}/respond", "Answer a pending request from JSON"),
    ("task create", "POST", "/v1/tasks", "Queue a task without running it"),
    ("task run", "POST", "/v1/tasks/{task}/run", "Run a queued task"),
    ("task interrupt", "POST", "/v1/tasks/{task}/interrupt", "Stop the active turn"),
    ("task resume", "POST", "/v1/tasks/{task}/resume", "Continue an interrupted session"),
    ("task switch-agent", "POST", "/v1/tasks/{task}/switch-agent", "Switch agent and hand off history"),
    ("task dispatch", "POST", "/v1/tasks/{commander}/dispatches", "Assign work to a new worker"),
    ("task rework", "POST", "/v1/tasks/{commander}/dispatches/rework", "Continue a worker’s previous session"),
    ("task result", "GET", "/v1/tasks/{commander}/delegations/{request}", "Check one assignment by request ID"),
    ("task compact", "POST", "/v1/tasks/{task}/session/compact", "Compact session history"),
    ("task compact-status", "GET", "/v1/tasks/{task}/session/compact", "Check compaction status"),
    ("task history", "GET", "/v1/tasks/{task}/session/history", "Read session history as JSON"),
    ("task reply", "POST", "/v1/tasks/{task}/reply", "Send a structured message"),
    ("race start", "POST", "/v1/tasks/{commander}/races", "Start a Topic race or a Commander worker race"),
    ("race get", "GET", "/v1/races/{race}", "Review race entries"),
    ("race choose", "POST", "/v1/races/{race}/adopt", "Apply an entry or keep the original"),
    ("radar scanners", "GET", "/v1/radar/scanners", "List scanner concurrency"),
    ("radar concurrency", "PATCH", "/v1/radar/scanners/{channel}", "Set concurrent scans for a channel"),
    ("radar start", "POST", "/v1/projects/{project}/radar/start", "Start monitoring a project"),
    ("radar stop", "POST", "/v1/projects/{project}/radar/stop", "Stop monitoring a project"),
    ("radar restart", "POST", "/v1/projects/{project}/radar/restart", "Restart pending analysis without pausing collection"),
    ("radar github add", "POST", "/v1/projects/{project}/radar/sources", "Monitor a GitHub repository"),
    ("radar github list", "GET", "/v1/projects/{project}/radar/channels/github", "List monitored sources"),
    ("radar github remove", "POST", "/v1/projects/{project}/radar/channels/github/{target}/remove", "Remove a monitored source"),
    ("radar feishu add", "POST", "/v1/projects/{project}/radar/sources", "Monitor a chat or the project's bound group"),
    ("radar feishu list", "GET", "/v1/projects/{project}/radar/channels/feishu", "List monitored sources"),
    ("radar feishu remove", "POST", "/v1/projects/{project}/radar/channels/feishu/{target}/remove", "Remove a monitored source"),
    ("radar email list", "GET", "/v1/projects/{project}/radar/channels/email", "List monitored sources"),
    ("radar email remove", "POST", "/v1/projects/{project}/radar/channels/email/{target}/remove", "Remove a monitored source"),
    ("radar email add", "POST", "/v1/projects/{project}/radar/sources", "Monitor an IMAP folder (default INBOX)"),
    ("radar show", "GET", "/v1/projects/{project}/radar", "Review sources and findings"),
    ("radar evidence", "GET", "/v1/projects/{project}/radar/findings/{finding}/evidence", "Read all evidence for a finding"),
    ("radar open", "POST", "/v1/projects/{project}/radar/findings/{finding}/start", "Start a topic from a finding"),
    ("radar archive", "POST", "/v1/projects/{project}/radar/findings/{finding}/archive", "Archive a finding"),
    ("radar restore", "POST", "/v1/projects/{project}/radar/findings/{finding}/restore", "Restore an archived finding"),
    ("bot ask", "POST", "/v1/bot/ask", "Ask Cala Bot to help from this task"),
    ("bot attention", "GET", "/v1/bot/attention", "Review tasks that need attention"),
    ("bot jobs", "GET", "/v1/bot/jobs", "List unfinished Bot jobs"),
    ("bot context", "GET", "/v1/bot/context", "Read earlier messages in the originating chat or topic"),
    ("bot wait", "GET", "/v1/bot/jobs/{flow}/wait", "Wait for a verified result from an earlier Bot job"),
    ("schedule list", "GET", "/v1/schedules", "List schedules for a project, Topic or session"),
    ("schedule get", "GET", "/v1/schedules/{schedule}", "Show the prompt, timing and next run"),
    ("schedule create", "POST", "/v1/schedules", "Schedule project, Topic or session work"),
    ("schedule update", "POST", "/v1/schedules", "Change only the supplied fields"),
    ("schedule pause", "POST", "/v1/schedules", "Pause future runs"),
    ("schedule resume", "POST", "/v1/schedules", "Resume future runs"),
    ("schedule run", "POST", "/v1/schedules/{schedule}/run", "Run once without changing the schedule"),
    ("schedule runs", "GET", "/v1/schedules/{schedule}/runs", "List past runs and delivery IDs"),
    ("schedule delete", "DELETE", "/v1/schedules/{schedule}", "Remove a schedule and retain its runs"),
    ("schedule history","GET","/v1/schedule-runs","List runs for a project"),
    ("schedule result","GET","/v1/schedule-runs/{run}","Show the exact scheduled turn and outcome"),
    ("bot schedules", "GET", "/v1/bot/schedules", "List scheduled work"),
    ("bot run-schedule", "POST", "/v1/bot/schedules/{schedule}/run", "Run a schedule now"),
    ("bot delete-schedule", "DELETE", "/v1/bot/schedules/{schedule}", "Delete a schedule and retain its runs"),
    ("bot schedule", "POST", "/v1/bot/schedules", "Create or edit a schedule with JSON"),
    ("bot runs", "GET", "/v1/bot/schedules/{schedule}/runs", "List runs of a schedule"),
    ("bot files", "GET", "/v1/bot/files", "Find delivered files and earlier versions"),
    ("bot file", "GET", "/v1/bot/files/{file}", "Read a delivered text file"),
    ("bot deliver", "POST", "/v1/bot/files", "Deliver text or an existing Task file"),
    ("bot question", "POST", "/v1/bot/question", "Ask the user one or more questions"),
    ("bot link", "POST", "/v1/bot/link", "Reference an existing Cala object in this reply"),
    ("bot progress", "POST", "/v1/bot/progress", "Report progress for this Bot job"),
    ("bot delegate", "POST", "/v1/bot/delegate", "Start an independent part of this request"),
    ("bot forward", "POST", "/v1/bot/jobs/{flow}/forward", "Relay this message to a running Bot job in the same space and channel"),
    ("bot stop", "POST", "/v1/bot/jobs/{flow}/stop", "Stop one Bot job"),
    ("bot activity", "GET", "/v1/workspace/activity", "Search activity, decisions and follow-ups"),
    ("bot operations", "GET", "/v1/bot/operations", "Trace writes in a bot conversation"),
    ("bot watches", "GET", "/v1/bot/watches", "List followed topics and pending questions"),
    ("bot watch", "POST", "/v1/bot/watches", "Follow a topic, mark read or stop following"),
    ("bot capabilities", "GET", "/v1/bot/capabilities", "Discover Core operations available to the bot"),
    ("memory list", "GET", "/v1/bot/memory", "Search saved preferences, facts and decisions"),
    ("memory set", "PUT", "/v1/bot/memory", "Save a value or replace a known revision"),
    ("memory forget", "DELETE", "/v1/bot/memory/{revision}", "Forget only the specified revision"),
    ("agent registry", "GET", "/v1/agents/registry", "List ACP packages for this executor"),
    ("agent install", "POST", "/v1/agents/registrations", "Install an ACP registry package (latest by default)"),
    ("agent register", "POST", "/v1/agents/registrations", "Register a local ACP executable and its arguments"),
    ("agent remove", "DELETE", "/v1/agents/registrations/{agent}", "Remove a custom ACP registration"),
    ("agent list", "GET", "/v1/agents", "List supported agents"),
    ("agent defaults", "GET", "/v1/agents/{agent}/defaults", "Show model defaults"),
    ("agent set-defaults", "PUT", "/v1/agents/{agent}/defaults", "Set the default provider, model and reasoning effort"),
    ("agent reset-defaults", "DELETE", "/v1/agents/{agent}/defaults", "Clear the agent override"),
    ("agent installations", "GET", "/v1/agents/installations", "Show installed agents and launch settings"),
    ("agent versions", "GET", "/v1/agents/{agent}/versions", "Check installed and available versions"),
    ("agent update", "POST", "/v1/agents/{agent}/update", "Update an agent"),
    ("agent install-log", "GET", "/v1/agents/{agent}/install/log", "Read the installation log"),
    ("agent launch", "PUT", "/v1/agents/{agent}/launch", "Set launch arguments, environment and permission_mode from JSON"),
    ("agent executable", "PUT", "/v1/agents/{agent}/executable", "Set the executable path"),
    ("agent models", "GET", "/v1/agents/{agent}/models", "List models for an agent"),
    ("models", "GET", "/v1/agents/{agent}/models", "List models for an agent"),
    ("provider usage", "GET", "/v1/providers/usage", "Show subscription quotas and API spend"),
    ("provider accounts", "GET", "/v1/subscriptions/{source}/accounts", "List subscription accounts and their provider IDs"),
    ("provider list", "GET", "/v1/providers", "List configured providers"),
    ("cloud connect", "POST", "/v1/pairing/cloud", "Register this computer using a Cala account key"),
    ("cloud status", "GET", "/v1/pairing/cloud", "Show this computer's managed Relay status"),
    ("cloud disconnect", "DELETE", "/v1/pairing/cloud", "Release this computer's managed Relay slot"),
    ("provider add", "POST", "/v1/providers", "Add an API provider. In a session or Bot, Cala asks the user for the key"),
    ("provider update", "PATCH", "/v1/providers/{provider}", "Update a provider from JSON"),
    ("provider remove", "DELETE", "/v1/providers/{provider}", "Remove a provider"),
    ("extension list", "GET", "/v1/extensions", "List extensions on this Core"),
    ("extension install", "POST", "/v1/extensions/{service}/install", "Install Feishu/Lark or Slack"),
    ("extension update", "POST", "/v1/extensions/{service}/update", "Update one or all installed extensions"),
    ("extension uninstall", "DELETE", "/v1/extensions/{service}", "Uninstall an extension and retain its account data"),
    ("connector installations", "GET", "/v1/connectors/installations", "Check installed connector packages"),
    ("connector install", "POST", "/v1/connectors/{service}/install", "Install Feishu/Lark or Slack on this Core"),
    ("connector list", "GET", "/v1/connection-catalog", "List local connector accounts"),
    ("connector status", "GET", "/v1/connectors/{service}/setup", "Check connection status (feishu, lark, slack)"),
    ("connector connect", "POST", "/v1/connectors/{service}/setup", "Start or reconnect an account (feishu, lark, slack)"),
    ("email connect", "POST", "/v1/connectors/email/accounts", "Connect a mailbox from JSON"),
    ("email list", "GET", "/v1/connectors/email/accounts", "List connected mailboxes"),
    ("peer ssh", "POST", "/v1/peers/ssh", "Connect an executor through OpenSSH"),
    ("peer list", "GET", "/v1/peers", "List paired executors"),
    ("peers", "GET", "/v1/peers", "List paired executors"),
    ("changes", "GET", "/v1/events", "Read one page of execution events"),
    ("operation get", "GET", "/v1/operations/{id}", "Check a write by operation UUID"),
    ("snapshot", "GET", "/v1/snapshot", "Read the local snapshot"),
    ("workspace", "GET", "/v1/workspace/snapshot", "Read the federated snapshot"),
    ("events", "GET", "/v1/events", "Read raw execution events"),
];

fn group(name: &'static str, about: &'static str) -> Command {
    Command::new(name)
        .about(about)
        .subcommand_required(true)
        .arg_required_else_help(true)
}

pub fn visible(role: &str, name: &str, method: &str, path: &str) -> bool {
    match role {
        "task" | "worker" | "commander" => {
            matches!(
                name,
                "board" | "project list" | "connector status" | "connector connect" | "race start"
            ) || crate::session_access::permits(
                &method.parse().unwrap(),
                path,
                "{commander}",
                role == "commander",
            )
        }
        "bot" => {
            !matches!(
                name.split_whitespace().next(),
                Some("cloud" | "peer" | "extension" | "email")
            ) && !matches!(
                name,
                "bot ask"
                    | "events"
                    | "changes"
                    | "workspace"
                    | "peers"
                    | "task switch-agent"
                    | "task mark-read"
                    | "task handled"
                    | "task stop-process"
                    | "task processes"
                    | "task file"
                    | "topic add-source"
                    | "topic remove-source"
                    | "agent install-log"
                    | "task dispatch"
                    | "task rework"
                    | "task result"
                    | "race choose"
            )
        }
        _ => !matches!(
            name,
            "bot delegate"
                | "bot deliver"
                | "bot forward"
                | "bot progress"
                | "bot question"
                | "bot link"
                | "bot ask"
                | "bot context"
        ),
    }
}

pub fn cli() -> Command {
    let role = std::env::var("CALA_ROLE").unwrap_or_default();
    let session = matches!(role.as_str(), "task" | "worker" | "commander");
    let mut root = group("cala", "Manage Cala projects, tasks and agents")
        .version(env!("CARGO_PKG_VERSION"))
        .arg(arg!(--json "Emit structured results").global(true).help_heading("Global options"))
        .arg(arg!(--host <ID> "Target a paired executor").global(true).help_heading("Global options"))
        .arg(arg!(--key <UUID> "Reuse this operation ID for a write").value_parser(value_parser!(uuid::Uuid)).global(true).help_heading("Global options"))
        .arg(arg!(--reason <TEXT> "Record the reason for a bot write").global(true).help_heading("Global options"))
        .after_help("Examples:\n  cala board\n  cala project list\n  cala topic start PROJECT 'Review' --prompt 'Review the latest changes'\n\nRun cala <command> --help for options. Use - for JSON or long text on stdin.");
    for (name, about) in [
        ("space", "Workspaces"),
        ("project", "Projects and defaults"),
        ("topic", "Drafts and active topics"),
        ("task", "Sessions, assignments and progress"),
        ("race", "Competing agents and selection"),
        ("radar", "Monitoring, sources and findings"),
        (
            "schedule",
            "Project, Topic and session schedules and run history",
        ),
        ("bot", "Jobs, deliveries, attention and history"),
        ("memory", "Cala Bot preferences and decisions"),
        ("agent", "Installed agents and models"),
        ("provider", "Model providers and usage"),
        ("cloud", "Manage this computer's hosted Relay"),
        ("extension", "Manage extensions on this Core"),
        ("connector", "External connections"),
        ("email", "Mailboxes"),
        ("peer", "SSH executors"),
        ("operation", "Write receipts"),
    ] {
        root = root.subcommand(group(name, about));
    }
    root = root.mut_subcommand("task",|c|c.alias("session").after_help(
        "Examples:\n  cala task read --limit 5\n  cala task dispatch --request lint --wait 'Check formatting'\n  cala task result lint"
    )).mut_subcommand("race",|c|c.after_help(
        "Example:\n  cala race start --agent codex --agent claude --wait 'Review the change'"
    )).mut_subcommand("radar",|c|c
        .subcommand(group("github","GitHub sources"))
        .subcommand(group("feishu","Feishu chats"))
        .subcommand(group("email","Mailbox folders")));
    if session || role == "bot" {
        root = root.after_help(
            "Use cala context for current IDs. Run cala task --help for collaboration commands.",
        );
        root=root.mut_subcommand("task", |c|c.after_help("Use Task or Session IDs. Examples:\n  cala task search login\n  cala task read ID --last\n  cala task send ID --if-idle --wait 'Check the fix'"));
    }
    for &(name, method, path, about) in ROUTES {
        let mut words = name.split_whitespace().collect::<Vec<_>>();
        let verb = words.pop().unwrap();
        let mut command = Command::new(verb).about(about);
        for part in path.split('/') {
            if let Some(field) = part.strip_prefix('{').and_then(|p| p.strip_suffix('}')) {
                let label = match field {
                    "project" => "PROJECT",
                    "topic" => "TOPIC",
                    "task" => "TASK",
                    "race" => "RACE",
                    "agent" => "AGENT",
                    "provider" => "PROVIDER",
                    "service" => "SERVICE",
                    "source" if name == "provider accounts" => "SOURCE",
                    "source" => "MANUAL_ID",
                    "schedule" => "SCHEDULE",
                    "finding" => "FINDING",
                    "revision" => "REVISION",
                    "channel" => "CHANNEL",
                    "request" => "REQUEST",
                    "target" => "TARGET",
                    "flow" => "FLOW",
                    _ => "ID",
                };
                let mut arg = Arg::new(field)
                    .value_name(label)
                    .required(true)
                    .value_parser(id);
                if name == "extension update" {
                    arg = arg.required(false);
                }
                if field == "commander" {
                    arg = arg
                        .long("commander")
                        .value_name("ID")
                        .required(false)
                        .help("Defaults to the current commander");
                }
                if matches!(
                    name,
                    "task read"
                        | "task get"
                        | "task config"
                        | "task files"
                        | "task context"
                        | "task processes"
                        | "task changes"
                        | "task requests"
                        | "task compact-status"
                ) && field == "task"
                {
                    arg = arg.required(false).help("Defaults to the current task");
                }
                command = command.arg(arg);
            }
        }
        let mut command = options(command, name, method);
        if !visible(&role, name, method, path) {
            command = command.hide(true);
        }
        match words.as_slice() {
            [] => root = root.subcommand(command),
            [group] => root = root.mut_subcommand(*group, |c| c.subcommand(command)),
            [group, sub] => {
                root = root.mut_subcommand(*group, |c| {
                    c.mut_subcommand(*sub, |s| s.subcommand(command))
                })
            }
            _ => unreachable!(),
        }
    }
    // Hide groups whose commands are all unavailable to this caller.
    fn hide_empty(group: Command) -> Command {
        if !group.has_subcommands() {
            return group;
        }
        let group = group.mut_subcommands(hide_empty);
        if group.get_subcommands().all(|c| c.is_hide_set()) {
            group.hide(true)
        } else {
            group
        }
    }
    root.mut_subcommands(hide_empty)
        .subcommand(Command::new("context").about("Show the injected session context"))
        .subcommand(Command::new("skill").about("Print the bundled Cala skill"))
        .subcommand(
            Command::new("api")
                .about("Call a Core endpoint")
                .arg(arg!(<METHOD>))
                .arg(arg!(<PATH>))
                .arg(arg!([JSON])),
        )
}

pub fn id(s: &str) -> Result<String, String> {
    if s.is_empty()
        || !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    {
        return Err("expected an ID containing letters, digits, '-' or '_'".into());
    }
    Ok(s.into())
}

fn context_window() -> clap::Arg {
    arg!(--"context-window" <TOKENS> "Codex context window in tokens (e.g. 272k or 1M), or auto")
}

fn options(c: Command, name: &str, method: &str) -> Command {
    let after = arg!(--after <CURSOR> "Continue from next_after").value_parser(value_parser!(u64));
    let before = arg!(--before <CURSOR> "Read an earlier page").value_parser(value_parser!(u64));
    let limit =
        arg!(--limit <N> "Page size, 1 to 100").value_parser(value_parser!(u64).range(1..=100));
    let project = arg!(--project <ID> "Target project").value_parser(id);
    let space = arg!(--space <ID> "Target space").value_parser(id);
    let query = arg!(--query <TEXT> "Search text");
    let body = arg!(<JSON> "JSON object or - for stdin");
    let wait = |c: Command| {
        c.arg(arg!(--wait "Wait for results")).arg(
            arg!(--timeout <SECONDS> "Stop waiting after this many seconds")
                .requires("wait")
                .value_parser(value_parser!(u64).range(1..)),
        )
    };
    let fork_from =
        arg!(--"fork-from" <TASK> "Fork a session into an independent worktree").value_parser(id);
    let fork_at = arg!(--"fork-at" <EVENT> "Include history through a completed reply from task read --turns")
        .value_parser(value_parser!(i64).range(1..)).requires("fork-from");
    let assignment = |c: Command| {
        wait(c)
            .arg(arg!(--request <ID> "Stable assignment ID for retries").value_parser(id))
            .arg(arg!(<TEXT> "Instructions or - for stdin"))
    };
    let c = if matches!(
        name,
        "task send"
            | "task compact"
            | "task run"
            | "task resume"
            | "topic start"
            | "topic run"
            | "bot ask"
    ) {
        wait(c)
    } else {
        c
    };
    match name {
        "board"=>c.arg(space),
        "bot ask"=>c.arg(arg!(<TEXT> "Request or - for stdin")),
        "snapshot" | "workspace" | "events" | "peers" | "task history" => c.hide(true),
        "task reply" => c.arg(body).hide(true),
        "peer ssh" => c.arg(arg!(<TARGET>)),
        "cloud connect" => c.arg(arg!(<URL> "Cala Cloud origin. Enter the account key at the prompt or on stdin")) ,
        "connector status" | "connector connect" => c.arg(arg!([ACCOUNT]).value_parser(id)),
        "extension install" | "extension update" => c,
        "connector install" | "radar start" => c.arg(arg!([EXTRA]).hide(true)),
        "provider list" => c.arg(arg!(--agent <AGENT>)),
        "provider add" => c
            .arg(arg!(<SOURCE> "custom, openrouter, openai, anthropic, deepseek or JSON"))
            .arg(arg!([NAME]))
            .arg(arg!(--protocol <PROTOCOL> "Custom API protocol").value_parser(["messages","openai-responses","openai-completions"]))
            .arg(arg!(--"base-url" <URL> "Custom API gateway").requires("protocol"))
            .arg(arg!(--"reuse-key-from" <ID> "Reuse this provider's key on the same gateway").value_parser(id).requires("protocol"))
            .arg(project),
        "agent install" => c.arg(arg!(<ID>)).arg(arg!([VERSION] "Defaults to the latest registry version")),
        "agent register" => c.arg(arg!(<NAME>)).arg(arg!(<COMMAND>)).arg(arg!([ARGUMENTS] "One quoted argument string").allow_hyphen_values(true)),
        "agent models" | "models" => c
            .hide(name == "models")
            .arg(arg!(--provider <ID> "Limit to one provider")),
        "radar concurrency" => c.arg(arg!(<N>).value_parser(value_parser!(u16).range(1..))),
        "radar github add" => c.arg(arg!(<REPO> "OWNER/REPO")),
        "radar feishu add" => c.arg(arg!([CHAT])),
        "radar email add" => c.arg(arg!(<ACCOUNT>)).arg(arg!([FOLDER])),
        "project list" => c.arg(space),
        "project sessions" => c.arg(arg!([PROJECT] "Project ID, defaults to the current project directory").value_parser(id)),
        "project create" => c
            .arg(arg!(<NAME> "Project name, JSON or -"))
            .arg(space)
            .arg(arg!(--workdir <PATH>)),
        "agent set-defaults"=>c.arg(arg!(<PROVIDER>)).arg(arg!(--model <ID>)).arg(arg!(--effort <LEVEL>).visible_alias("reasoning-effort").requires("model")).arg(arg!(--"service-tier" <ID>)),
        "agent installations"|"agent versions"|"provider accounts"=>c.arg(arg!(--refresh)),
        "agent update"=>c.arg(arg!(--component <NAME>)),
        "agent launch"=>c.arg(body).after_help(r#"Example:
  cala agent launch codex '{"arguments":"","environment":{},"permission_mode":"approve_for_me"}'
Read agent installations first. Use null for saved environment values to keep."#),
        "agent executable"=>c.arg(arg!(<PATH>)),
        "topic rename"=>c.arg(arg!(<TITLE>)),
        "topic sources"=>c.arg(arg!(--offset <N>).value_parser(value_parser!(u64))).arg(arg!(--target <ID>)),
        "topic add-source"=>c.arg(arg!(<URL>)).arg(arg!([LABEL])),
        "topic list" => c.arg(arg!([PROJECT] "Defaults to the current project").value_parser(id)),
        "topic create" | "topic start" => (if name == "topic start" {c.arg(context_window())} else {c})
            .arg(arg!(<PROJECT> "Project ID, JSON or -"))
            .arg(arg!([TITLE] "Topic title"))
            .arg(arg!(--prompt <TEXT> "Instructions or - for stdin").requires("TITLE")),
        "task list" => c.arg(arg!([TOPIC] "Defaults to the current topic").value_parser(id)).arg(arg!(--deleted "List recoverable sessions only")),
        "task search" => c.arg(arg!(<TEXT>)).arg(project).arg(space).arg(before.allow_negative_numbers(true).value_parser(value_parser!(i64))).arg(limit).arg(arg!(--topic <ID>).value_parser(id)),
        "task retention"=>c.arg(arg!(--days <DAYS>).value_parser(value_parser!(u64).range(1..=3650))),
        "task delete"=>c
            .arg(arg!(--"dry-run" "Preview the session, descendants, forks and blockers without deleting"))
            .arg(arg!(--cascade "Include all child sessions and dependent forks recursively"))
            .arg(arg!(--expected <REVISION> "Require the previewed selection").requires("cascade").conflicts_with("dry-run")),
        "task purge"=>c.arg(arg!([ID]).value_parser(id).required_unless_present("all")).arg(arg!(--all).conflicts_with("ID")).arg(arg!(--yes "Confirm permanent deletion").required(true)),
        "task restore"|"task mark-read"|"bot run-schedule"=>c,
        "task handled"=>c.arg(arg!(--undo "Reopen the reminder")).arg(arg!(--review <ID> "Only update this reminder")),
        "task account"=>c.arg(arg!([ACCOUNT])).arg(arg!(--"auto-switch" <BOOL>).value_parser(value_parser!(bool)).required_unless_present("ACCOUNT")),
        "task stop-process"=>c.arg(arg!(<PID>).value_parser(value_parser!(u32))).arg(arg!(<TARGET> "Target from task processes")).arg(arg!(--tree)).arg(arg!(--force <CONFIRMATION>)),
        "task changes" | "topic changes" => c.arg(arg!(--path <FILE> "Show the patch for one file")).arg(arg!(--scope <SCOPE>).value_parser(["all","uncommitted","both"])).arg(arg!(--head).requires("path")),
        "task file"=>c.arg(arg!(<PATH>)).arg(arg!(--event <ID>).value_parser(value_parser!(u64))),
        "task files" => c.arg(arg!(--path <DIR>).conflicts_with_all(["query","content","cursor"])).arg(query.conflicts_with("content")).arg(arg!(--content <TEXT> "Find literal text inside files")).arg(arg!(--cursor <CURSOR>)),
        "task wait"=>c.arg(arg!(--start <EVENT> "Pin to a previously returned turn start").value_parser(value_parser!(i64).range(1..)))
            .arg(arg!(--timeout <SECONDS>).value_parser(value_parser!(u64).range(1..))),

        "task read" => c
            .arg(arg!(--turns "List completed replies with their fork event IDs").conflicts_with("last"))
            .arg(arg!(--last "Return the latest turn and its final reply").conflicts_with_all(["after","limit","CURSOR","before"]))
            .arg(
                arg!([CURSOR])
                    .hide(true)
                    .value_parser(value_parser!(u64))
                    .conflicts_with("after"),
            )
            .arg(after).arg(arg!(--before <EVENT> "Stop before this event").value_parser(value_parser!(i64)))
            .arg(limit),
        "task config" => c
            .arg(context_window())
            .arg(arg!(--"service-tier" <ID> "Speed tier from the model catalog, or auto to reset"))
            .arg(arg!(--provider <ID> "Switch providers and reset model and effort unless specified").value_parser(id))
            .arg(arg!(--model <ID> "Switch models, or auto for the default. Switching resets effort unless specified"))
            .arg(arg!(--effort <LEVEL> "Reasoning effort, or auto for the model default").visible_alias("reasoning-effort"))
            .after_help("Without options, show the selected and effective settings. Use cala agent models AGENT --provider ID to list choices."),
        "task send" => c
            .arg(arg!(<TEXT> "Message or - for stdin"))
            .arg(arg!(--"if-idle" "Send only if the task is idle")),
        "task create" => c
            .arg(fork_from.clone()).arg(fork_at.clone())
            .arg(context_window())
            .arg(arg!(--parent <TASK> "Nest under this Task or Session ID").value_parser(id))
            .arg(arg!(--child "Nest under the calling session in the same Topic"))
            .arg(arg!(<TOPIC> "Topic ID, JSON or -"))
            .arg(arg!([TITLE] "Task title and default prompt"))
            .arg(arg!(--prompt <TEXT> "Instructions or - for stdin").requires("TITLE")),
        "task dispatch" => assignment(c),
        "task rework" => assignment(c.arg(arg!(<WORKER>).value_parser(id))),
        "task result" | "race get" => wait(c),
        "race start" => assignment(c)
            .arg(fork_from.conflicts_with("commander")).arg(fork_at)
            .arg(arg!(--branch <TEXT> "Extra instruction per entry, in agent order").action(ArgAction::Append).requires("fork-from"))
            .arg(arg!(--topic <ID> "Run on this Topic. Defaults to the current Topic outside Commander sessions")
                .value_parser(id).conflicts_with("commander"))
            .arg(
            arg!(--agent <AGENT> "Repeat at least twice. Use AGENT, AGENT:MODEL or JSON with agent, provider_id, model, reasoning_effort and optional worker")
                .action(ArgAction::Append)
                .required(true),
        ),
        "race choose" => c
            .arg(arg!(<WINNER> "Worker task ID or original").value_parser(id))
            .arg(arg!(--confirm "Apply despite a changed base after review")),
        "bot capabilities" => {
            c.arg(arg!([GROUP] "workspace, tasks, settings, connections, radar or memory"))
        }
        "bot operations" => c.arg(arg!([FLOW]).value_parser(id)).arg(before),
        "bot context" => c
            .arg(arg!(--cursor <CURSOR> "Read the previous page using next"))
            .arg(arg!(--scope <SCOPE> "Read the group before this topic started").value_parser(["ambient"]))
            .arg(arg!(--attachment <ID> "Read one attachment from this request").conflicts_with_all(["cursor", "scope"])),
        "bot attention" => c.arg(space).arg(project),
        "schedule list"=>c.arg(query).arg(before).arg(limit)
            .arg(project.conflicts_with_all(["session","topic","all"]))
            .arg(arg!(--session <ID>).value_parser(id).conflicts_with_all(["topic","all"]))
            .arg(arg!(--topic <ID>).value_parser(id).conflicts_with("all"))
            .arg(arg!(--all "Include all sessions and independent jobs")),
        "bot schedules"=>c.arg(query).arg(before).arg(limit),
        "bot runs"=>c.arg(before).arg(limit),
        "schedule result"=>c,
        "schedule runs"|"schedule history"=>{
            let c=if name=="schedule history"{c.arg(project.required(true))}else{c};
            c.arg(before).arg(limit)
              .arg(arg!(--state <STATE>).value_parser(["running","waiting","idle","error","interrupted"]))
              .arg(arg!(--from <MS> "Inclusive Unix milliseconds").value_parser(value_parser!(u64)))
              .arg(arg!(--to <MS> "Exclusive Unix milliseconds").value_parser(value_parser!(u64)))
        },
        "schedule run"=>wait(c),
        "schedule create"|"schedule update"|"schedule pause"|"schedule resume"=>{
            let create=name=="schedule create";
            let c=if create {
                c.arg(arg!(<NAME> "Schedule name")).arg(arg!(--paused "Start paused"))
            } else {
                c.arg(arg!(<ID> "Schedule ID").value_parser(id))
                  .arg(arg!(--updated <REVISION> "Only change the revision from schedule get").value_parser(value_parser!(u64).range(0..=i64::MAX as u64)))
            };
            if matches!(name,"schedule pause"|"schedule resume"){return c}
            let c=c.arg(arg!(--prompt <TEXT> "Instructions or - for stdin").required(create))
                .arg(arg!(--time <TIME> "Local time, 24-hour clock"))
                .arg(arg!(--every <MINUTES> "Repeat at a fixed interval in minutes").value_parser(value_parser!(u64).range(1..=i32::MAX as u64)))
                .arg(arg!(--cron <PATTERN> "Five cron fields: minute hour day month weekday"))
                .arg(arg!(--at <DATETIME> "Run once at local YYYY-MM-DDTHH:MM"))
                .group(clap::ArgGroup::new("timing").args(["time","every","cron","at"]).required(create))
                .arg(arg!(--zone <ZONE> "IANA time zone, e.g. Asia/Shanghai"))
                .arg(arg!(--days <DAYS> "daily, weekdays, weekends or comma-separated weekdays (Mon=1 to Sun=7)").conflicts_with_all(["every","cron","at"]))
                .arg(arg!(--execution <MODE> "Reuse a worktree or continue a session").value_parser(["new_session","continue_session"]).conflicts_with_all(["global","independent"]))
                .arg(arg!(--topic <ID> "Own this schedule in a Topic").value_parser(id).conflicts_with_all(["project","session","global","independent"]))
                .arg(arg!(--"target-topic" <ID> "Reuse an existing Topic worktree").value_parser(id).conflicts_with_all(["target-session","global","independent"]))
                .arg(arg!(--"target-session" <ID> "Reuse an existing session").value_parser(id).conflicts_with_all(["global","independent"]))
                .arg(arg!(--agent <AGENT> "Agent for new sessions"))
                .arg(arg!(--model <MODEL> "Model for new sessions"))
                .arg(arg!(--provider <ID> "Provider for new sessions").value_parser(id))
                .arg(arg!(--session <ID> "Run in this session").value_parser(id).conflicts_with_all(["independent","project","global"]))
                .arg(arg!(--independent "Run independently in Cala Bot"))
                .arg(project.conflicts_with("global"))
                .arg(arg!(--global "No project binding"));
            if create {
                c.after_help("Use --project ID or --topic ID with --execution new_session or continue_session. Without a target the first run creates it. Defaults to the current session, or legacy Bot work outside a session.\nExamples:\n  cala schedule create Brief --time 09:30 --days weekdays --prompt 'Review open questions'\n  cala schedule create Check --every 5 --prompt 'Check progress'\n  cala schedule create Review --cron '0 9,17 * * MON-FRI' --prompt 'Review changes'")
            }else{
                c.arg(arg!(--name <NAME>)).group(clap::ArgGroup::new("changes").args(["name","prompt","time","every","cron","at","zone","days","project","global","session","independent","execution","topic","target-topic","target-session","agent","model","provider"]).multiple(true).required(true))
            }
        },
        "bot schedule"=>c.arg(body).after_help(r#"Example:
  cala bot schedule '{"name":"Brief","prompt":"Review open questions","time":"09:30","zone":"Asia/Shanghai","days":[1,2,3,4,5]}'
  cala bot schedule '{"id":"...","enabled":false}'"#),
        "bot files"=>c.arg(query).arg(project).arg(before).arg(limit).arg(arg!(--series <ID>).value_parser(id)).arg(arg!(--type <MIME>)),
        "bot deliver"=>c.arg(arg!(<NAME>)).arg(arg!(--text <TEXT> "Content or - for stdin").conflicts_with("task").required_unless_present("task"))
            .arg(arg!(--task <ID>).value_parser(id).requires("path")).arg(arg!(--path <PATH>).requires("task"))
            .arg(arg!(--previous <ID> "Latest version to revise").value_parser(id)),
        "bot question" | "bot link"=>c.arg(body),
        "bot progress"=>c.arg(arg!(<TITLE>)).arg(arg!(<STEP>))
            .arg(arg!(--completed <N>).value_parser(value_parser!(u64)).requires("total"))
            .arg(arg!(--total <N>).value_parser(value_parser!(u64)).requires("completed"))
            .arg(arg!(--next <STEP>).action(ArgAction::Append)),
        "bot delegate"=>c.arg(arg!(<TITLE>)).arg(arg!(<PROMPT> "Task or - for stdin")),
        "bot wait"=>c.arg(arg!(--anchor <ID> "Original Bot request ID")).arg(arg!(--until <RESULT> "Return as soon as the job creates this kind of object")
            .value_parser(["project","topic","task","file","done"]).default_value("done")),
        "bot stop"|"bot forward"=>c.arg(arg!(--anchor <ID> "Original Bot request ID")),
        "bot activity" => c
            .arg(query)
            .arg(project)
            .arg(before)
            .arg(limit)
            .arg(arg!(--flow <ID>))
            .arg(arg!(--tab <TAB>).value_parser(["decisions", "following", "pending"])),
        "bot watch" => c
            .arg(arg!(<TOPIC>).value_parser(id))
            .arg(arg!(--read))
            .arg(arg!(--stop).conflicts_with("read")),
        "memory list" => c
            .arg(query)
            .arg(space.conflicts_with("project"))
            .arg(project)
            .arg(before)
            .arg(limit),
        "memory set" => c
            .arg(arg!(<KEY> "Stable memory name"))
            .arg(arg!(<VALUE> "Text or - for stdin"))
            .arg(space.conflicts_with("project"))
            .arg(project)
            .arg(
                arg!(--kind <KIND>)
                    .value_parser(["preference", "fact", "decision"])
                    .default_value("preference"),
            )
            .arg(
                arg!(--expected <REVISION> "Required when changing an existing value")
                    .value_parser(value_parser!(u64).range(1..)),
            ),
        "changes" => c.arg(arg!([CURSOR]).value_parser(value_parser!(u64))),
        "task run"
        | "task resume"
        | "task interrupt"
        | "task compact"
        | "topic archive"
        | "radar stop"
        | "radar restart"
        | "radar open"
        | "radar archive"
        | "radar restore"
        | "radar github remove"
        | "radar email remove"
        | "radar feishu remove" => c.arg(arg!([JSON]).hide(true)),
        "topic run" => c.arg(arg!([JSON])),
        _ if matches!(method, "POST" | "PATCH" | "PUT") => c.arg(body),
        _ => c,
    }
}
