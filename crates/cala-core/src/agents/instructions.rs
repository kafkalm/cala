//! A session's role and its contextual data never become user input.
use super::{acp_api::ApiModel, AgentKind};
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::{fs, path::PathBuf};
use tempfile::TempDir;

#[derive(Clone, Default)]
pub(crate) struct Instructions {
    pub guide: String,
    pub data: Value,
}

impl Instructions {
    pub fn new(guide: impl Into<String>, data: Value) -> Self {
        Self {
            guide: guide.into(),
            data,
        }
    }

    // Stable source IDs let Codex update window state independently of
    // memory. An empty map explicitly clears the last turn's context set.
    pub(super) fn attach(&mut self, params: &mut Value) {
        let mut entries = serde_json::Map::new();
        if let Value::Object(data) = self.data.take() {
            for (key, value) in data {
                let name = format!("cala_{key}");
                entries.insert(
                    name.clone(),
                    json!({"kind":"untrusted","name":name,"value":value.to_string()}),
                );
            }
        }
        params["additionalContext"] = entries.into();
    }

    pub(super) fn refresh_dsh(&self, profile: &TempDir) -> Result<()> {
        fs::write(
            profile.path().join("instructions.txt"),
            format!("{}\nCala data: {}", self.guide, self.data),
        )?;
        Ok(())
    }

    pub(super) fn configure(
        &mut self,
        kind: AgentKind,
        args: &mut Vec<String>,
        env: &mut Vec<(String, String)>,
        api: Option<&ApiModel>,
    ) -> Result<Option<TempDir>> {
        if kind == AgentKind::Codex {
            return Ok(None);
        }
        let has_history =
            self.data.get("history").is_some() || self.data["recovery"]["messages"].is_array();
        if !self.data.is_null() {
            self.guide
                .push_str(&format!("\nCala data: {}", self.data.take()));
        }
        if self.guide.is_empty() && api.is_none() {
            return Ok(None);
        }
        let guide = &self.guide;
        match kind {
            // A full transcript can exceed the OS argument size limit.
            AgentKind::Claude if has_history => {
                let dir = tempfile::tempdir()?;
                let file = dir.path().join("instructions.txt");
                fs::write(&file, guide)?;
                args.extend([
                    "--append-system-prompt-file".into(),
                    file.to_string_lossy().into_owned(),
                ]);
                return Ok(Some(dir));
            }
            AgentKind::Claude => args.extend(["--append-system-prompt".into(), guide.clone()]),
            AgentKind::Dsh => {
                let dir = tempfile::tempdir()?;
                let file = dir.path().join("instructions.yml");
                // DSH exposes AGENTS.md as a user message. A section provider
                // reads the active lease's data at assembly time instead.
                let plugin = dir.path().join("instructions.mjs");
                fs::write(
                    &plugin,
                    r#"import { readFileSync } from 'node:fs'
export const inject = ['systemPrompt']
export function apply(ctx) {
  ctx.systemPrompt.section({
    name: 'cala', order: 900, interpolate: false,
    text: () => readFileSync(new URL('./instructions.txt', import.meta.url), 'utf8')
  })
}
"#,
                )?;
                fs::write(dir.path().join("instructions.txt"), guide)?;
                let mut patch = vec![json!({"insert":[{"id":"cala","name":plugin}]})];
                if let Some(api) = api {
                    patch.extend(api.dsh_patch());
                }
                fs::write(&file, serde_json::to_vec(&patch)?)?;
                args.extend(["--patch".into(), file.to_string_lossy().into_owned()]);
                return Ok(Some(dir));
            }
            AgentKind::OpenCode | AgentKind::Pi => {
                if let Some(api) = api {
                    env.push(("PI_ACP_MODEL".into(), api.selector.clone()));
                }
                return profile(kind, env, guide, api).map(Some);
            }
            AgentKind::Agy | AgentKind::Codex => {} // Native session-open fields.
            _ => {} // Standard ACP clients receive MCP server instructions.
        }
        Ok(None)
    }
}

// Both ACP adapters load global context from a profile. Keep the project's
// AGENTS.md untouched and link the account, extensions and persistent sessions.
fn profile(
    kind: AgentKind,
    env: &mut Vec<(String, String)>,
    guide: &str,
    api: Option<&ApiModel>,
) -> Result<TempDir> {
    let setting = |key: &str| {
        env.iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| PathBuf::from(v))
            .or_else(|| std::env::var_os(key).map(PathBuf::from))
    };
    let home = || std::env::home_dir().context("Missing home directory");
    let (key, source, names): (_, _, &[&str]) = if kind == AgentKind::Pi {
        let key = "PI_CODING_AGENT_DIR";
        let source = setting(key).unwrap_or(home()?.join(".pi/agent"));
        fs::create_dir_all(source.join("sessions"))?;
        (
            key,
            source,
            &[
                "AGENTS.override.md",
                "AGENTS.md",
                "AGENTS.MD",
                "CLAUDE.md",
                "CLAUDE.MD",
            ],
        )
    } else {
        let key = "OPENCODE_CONFIG_DIR";
        let config = setting("XDG_CONFIG_HOME").unwrap_or(home()?.join(".config"));
        (
            key,
            setting(key).unwrap_or(config.join("opencode")),
            &["AGENTS.md"],
        )
    };
    let dir = tempfile::tempdir()?;
    let context = names[0];
    let mut text = String::new();
    if let Some(path) = names
        .iter()
        .map(|name| source.join(name))
        .find(|p| p.is_file())
    {
        text = fs::read_to_string(path)?;
        text.push_str("\n\n");
    }
    text.push_str(guide);
    fs::write(dir.path().join(context), text)?;
    if let Some(api) = api {
        fs::write(
            dir.path().join("models.json"),
            serde_json::to_vec(&api.config)?,
        )?;
    }
    if source.is_dir() {
        for entry in fs::read_dir(source.canonicalize()?)? {
            let entry = entry?;
            let name = entry.file_name();
            if name.to_string_lossy().eq_ignore_ascii_case(context) {
                continue;
            }
            let dest = dir.path().join(&name);
            // Pi persists ACP model and thinking changes to settings.json.
            // Keep the personal login and defaults out of an API session.
            if api.is_some() {
                match name.to_string_lossy().to_ascii_lowercase().as_str() {
                    "models.json" | "auth.json" => continue,
                    "settings.json" => {
                        fs::copy(entry.path(), dest)?;
                        continue;
                    }
                    _ => {}
                }
            }
            #[cfg(unix)]
            std::os::unix::fs::symlink(entry.path(), dest)?;
            #[cfg(windows)]
            if entry.path().is_dir() {
                std::os::windows::fs::symlink_dir(entry.path(), dest)?;
            } else {
                std::os::windows::fs::symlink_file(entry.path(), dest)?;
            }
        }
    }
    env.push((key.into(), dir.path().to_string_lossy().into_owned()));
    Ok(dir)
}
