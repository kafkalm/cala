use super::*;
use crate::agents::stdio::Protocol;
use rusqlite::OptionalExtension;
use std::{fs, io::Read, path::Path as FsPath};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Prediction {
    turn: String,
}

pub(super) async fn prediction(
    State(app): State<Arc<App>>,
    Path(task): Path<String>,
    Json(input): Json<Prediction>,
) -> ApiResult {
    // Offline sessions and older Codex versions have no prediction.
    let text = crate::commands::command(&app, &task, Action::Predict(input.turn))
        .await
        .unwrap_or(Value::Null);
    Ok(Json(json!({"text":text})))
}

pub(super) async fn skills(State(app): State<Arc<App>>, Path(task): Path<String>) -> ApiResult {
    let session = app.db.tasks().get_task(&task)?.session;
    let kind = crate::agents::AgentKind::parse(&session.agent)?;
    let env = crate::subscriptions::session_env(
        &app,
        kind,
        session.provider_id.as_deref(),
        &session.account,
    );
    let mut suggestions = match app.session_directory(&task, true).await? {
        Some((root, _, guard)) => discover(root, guard, &session.agent, env).await?,
        None => Json(json!({"headers":[]})),
    };
    if let Some(thread) = session
        .native_session_id
        .filter(|_| kind.protocol() != Protocol::Codex)
    {
        let commands = report(app, move |db| {
            db.read_session(|c, _| session_commands(c, &task, &thread))
        })
        .await?;
        suggestions.0["commands"] = commands;
    }
    Ok(suggestions)
}

// Each announcement replaces the list, including when the agent withdraws all commands.
fn session_commands(c: &rusqlite::Connection, task: &str, thread: &str) -> Result<Value> {
    let raw: Option<String> = c.query_row(
        "SELECT CASE payload->>'$.method'
           WHEN 'acp/event' THEN payload->'$.params.event.params.update.availableCommands'
           WHEN 'claude/event' THEN payload->'$.params.event.slash_commands' END
         FROM metric_events WHERE task_id=?1 AND kind='agent.frame' AND payload->>'$.params.threadId'=?2 AND (
           (payload->>'$.method'='acp/event' AND payload->>'$.params.event.method'='session/update'
            AND payload->>'$.params.event.params.update.sessionUpdate'='available_commands_update') OR
           (payload->>'$.method'='claude/event' AND payload->>'$.params.event.subtype'='init'
            AND payload->>'$.params.event.parent_tool_use_id' IS NULL
            AND json_type(payload,'$.params.event.slash_commands')='array'))
         ORDER BY id DESC LIMIT 1",
        [task, thread], |r| r.get(0),
    ).optional()?.flatten();
    let commands: Vec<Value> = serde_json::from_str(raw.as_deref().unwrap_or("[]"))?;
    Ok(Value::Array(commands.iter().filter_map(|cmd| {
        let name = cmd.as_str().or_else(|| cmd["name"].as_str())?;
        Some(json!({"name":name,"description":cmd["description"],"hint":cmd["input"]["hint"]}))
    }).collect()))
}

#[derive(Deserialize)]
pub(super) struct ProjectSkills {
    agent: String,
    provider_id: Option<String>,
}

pub(super) async fn project_skills(
    State(app): State<Arc<App>>,
    Path(project): Path<String>,
    Query(input): Query<ProjectSkills>,
) -> ApiResult {
    let root = app.project_directory(&project).await?;
    let mut env = Vec::new();
    if let Some((source, account)) = input
        .provider_id
        .as_deref()
        .and_then(crate::subscriptions::pinned)
        .filter(|(source, _)| source.native.name() == input.agent)
    {
        let exists: bool = app
            .db
            .0
            .lock()
            .unwrap()
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM subscription_accounts WHERE id=?)",
                [account],
                |r| r.get(0),
            )
            .map_err(anyhow::Error::from)?;
        if exists {
            env = (source.env)(&app, account);
        }
    }
    discover(root, None, &input.agent, env).await
}

async fn discover(
    root: PathBuf,
    guard: Option<tokio::sync::OwnedMutexGuard<u64>>,
    agent: &str,
    env: Vec<(String, String)>,
) -> ApiResult {
    let mut dirs = vec![root.join(".agents/skills")];
    let home = std::env::home_dir();
    if let Some(home) = &home {
        dirs.push(home.join(".agents/skills"));
    }
    let profile = match agent {
        "codex" => Some(("CODEX_HOME", ".codex")),
        "claude" => Some(("CLAUDE_CONFIG_DIR", ".claude")),
        "opencode" => Some(("OPENCODE_CONFIG_DIR", ".config/opencode")),
        "pi" => Some(("PI_CODING_AGENT_DIR", ".pi/agent")),
        _ => None,
    };
    if let Some((key, folder)) = profile {
        dirs.insert(
            1,
            root.join(match agent {
                "opencode" => ".opencode",
                "pi" => ".pi",
                _ => folder,
            })
            .join("skills"),
        );
        if let Some(base) = env
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| PathBuf::from(v))
            .or_else(|| std::env::var_os(key).map(PathBuf::from))
            .or_else(|| home.map(|path| path.join(folder)))
        {
            dirs.push(base.join("skills"));
            if agent == "codex" {
                dirs.push(base.join("skills/.system"));
            }
        }
    }
    let headers = tokio::task::spawn_blocking(move || {
        let _guard = guard;
        dirs.iter()
            .flat_map(|dir| fs::read_dir(dir).into_iter().flatten().flatten())
            .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
            .filter_map(|entry| header(&entry.path().join("SKILL.md")))
            .collect::<Vec<_>>()
    })
    .await
    .map_err(anyhow::Error::from)?;
    Ok(Json(json!({"headers":headers})))
}

// Return only the YAML block. The client already has a Markdown frontmatter parser.
fn header(path: &FsPath) -> Option<String> {
    if !path.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(16384)
        .read_to_end(&mut bytes)
        .ok()?;
    let mut lines = bytes.split(|b| *b == b'\n');
    if std::str::from_utf8(lines.next()?)
        .ok()?
        .trim_start_matches('\u{feff}')
        .trim_end()
        != "---"
    {
        return None;
    }
    let mut block = String::from("---\n");
    for line in lines {
        let text = std::str::from_utf8(line).ok()?;
        block.push_str(text);
        block.push('\n');
        if matches!(text.trim_end(), "---" | "...") {
            return Some(block);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_return_closed_skill_headers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("SKILL.md");
        for text in [
            "# No header",
            "---\nname: open\n",
            "intro\n---\nname: invalid\n---",
        ] {
            fs::write(&path, text).unwrap();
            assert_eq!(header(&path), None);
        }
        fs::write(&path,"\u{feff}---\r\nname: test\r\ndescription: >-\r\n  One\r\n  Two\r\n---\r\nPrivate instructions").unwrap();
        let block = header(&path).unwrap();
        assert!(block.contains("  Two"));
        assert!(!block.contains("Private"));
    }
}
