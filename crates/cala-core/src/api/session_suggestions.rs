use super::*;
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
    let (root, _, guard) = app.task_directory(&task).await?;
    let mut dirs = vec![root.join(".agents/skills")];
    let home = std::env::home_dir();
    if let Some(home) = &home {
        dirs.push(home.join(".agents/skills"));
    }
    let profile = match session.agent.as_str() {
        "codex" => Some(("CODEX_HOME", ".codex")),
        "claude" => Some(("CLAUDE_CONFIG_DIR", ".claude")),
        "opencode" => Some(("OPENCODE_CONFIG_DIR", ".config/opencode")),
        "pi" => Some(("PI_CODING_AGENT_DIR", ".pi/agent")),
        _ => None,
    };
    if let Some((key, folder)) = profile {
        dirs.insert(
            1,
            root.join(match session.agent.as_str() {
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
            if session.agent == "codex" {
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
