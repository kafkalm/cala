//! Host-local session launch preferences. Catalog probes and login use native arguments.
use super::{install, AgentKind};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, io::ErrorKind};

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Settings {
    pub arguments: String,
    pub environment: BTreeMap<String, String>,
    permission_mode: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Update {
    arguments: String,
    // null retains a saved value without sending it back to paired clients.
    environment: BTreeMap<String, Option<String>>,
    permission_mode: String,
}

impl Settings {
    pub fn read(kind: AgentKind) -> Result<Self> {
        match fs::read(install::directory(kind).join("launch.json")) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }

    pub fn mode(&self, kind: AgentKind) -> &'static str {
        kind.permission_modes()
            .iter()
            .copied()
            .find(|m| *m == self.permission_mode)
            .unwrap_or_else(|| {
                if kind.permission_modes().contains(&"approve_for_me") {
                    "approve_for_me"
                } else {
                    kind.permission_modes()[0]
                }
            })
    }

    pub fn view(&self, kind: AgentKind) -> Value {
        json!({"arguments":self.arguments,"environment":self.environment.keys().collect::<Vec<_>>(),
            "permission_mode":self.mode(kind),"permission_modes":kind.permission_modes()})
    }

    pub fn args(&self, kind: AgentKind) -> Result<Vec<String>> {
        ensure!(!self.arguments.contains('\0'), "Invalid launch arguments");
        let args = shell_words::split(&self.arguments).context("Invalid launch arguments")?;
        for (i, arg) in args.iter().enumerate() {
            let flag = arg.split('=').next().unwrap();
            let managed = match kind {
                AgentKind::Codex => {
                    let config = if arg == "-c" || arg == "--config" {
                        args.get(i + 1).map(String::as_str)
                    } else {
                        arg.strip_prefix("--config=")
                            .or_else(|| arg.strip_prefix("-c"))
                    };
                    matches!(
                        flag,
                        "--listen"
                            | "--sandbox"
                            | "-s"
                            | "--ask-for-approval"
                            | "-a"
                            | "--dangerously-bypass-approvals-and-sandbox"
                            | "--full-auto"
                    ) || config.is_some_and(|v| {
                        matches!(
                            v.trim_start_matches('=').split('=').next().unwrap().trim(),
                            "approval_policy"
                                | "approvals_reviewer"
                                | "sandbox_mode"
                                | "model_provider"
                                | "cli_auth_credentials_store"
                        )
                    })
                }
                AgentKind::Claude => matches!(
                    flag,
                    "--print"
                        | "-p"
                        | "--input-format"
                        | "--output-format"
                        | "--permission-mode"
                        | "--permission-prompt-tool"
                        | "--dangerously-skip-permissions"
                        | "--session-id"
                        | "--resume"
                        | "-r"
                        | "--model"
                        | "--effort"
                ),
                AgentKind::Agy => matches!(
                    flag,
                    "--dangerously-skip-permissions" | "--login" | "--mode" | "--permission-mode"
                ),
                AgentKind::Copilot => {
                    matches!(flag, "--allow-all" | "--allow-all-tools" | "--yolo")
                }
                AgentKind::Cline => flag == "--auto-approve",
                AgentKind::WorkBuddy => matches!(
                    flag,
                    "--permission-mode" | "--dangerously-skip-permissions" | "-y"
                ),
                AgentKind::Grok => {
                    matches!(flag, "--always-approve" | "--yolo" | "--permission-mode")
                }
                AgentKind::TraeCli | AgentKind::Qoder => {
                    matches!(flag, "--yolo" | "-y" | "--permission-mode")
                }
                AgentKind::Qwen => matches!(flag, "--approval-mode" | "--yolo" | "-y"),
                AgentKind::Dsh => flag == "--profile",
                _ => false,
            };
            ensure!(!managed, "Launch arguments conflict with Cala");
        }
        Ok(args)
    }
}

impl Update {
    pub fn save(self, kind: AgentKind) -> Result<Value> {
        kind.validate_mode(&self.permission_mode)?;
        let mut old = Settings::read(kind)?.environment;
        let mut environment = BTreeMap::new();
        for (key, value) in self.environment {
            let value = value
                .or_else(|| old.remove(&key))
                .context("Environment variable no longer exists")?;
            environment.insert(key, value);
        }
        let settings = Settings {
            arguments: self.arguments,
            environment,
            permission_mode: self.permission_mode,
        };
        settings.args(kind)?;
        settings.validate_environment()?;
        settings.persist(&install::directory(kind))?;
        Ok(settings.view(kind))
    }
}

impl Settings {
    pub(crate) fn local(arguments: String, environment: BTreeMap<String, String>) -> Self {
        Self {
            arguments,
            environment,
            permission_mode: "ask_for_approval".into(),
        }
    }

    pub(crate) fn validate_environment(&self) -> Result<()> {
        for (key, value) in &self.environment {
            ensure!(
                !key.is_empty()
                    && !key.starts_with(|c: char| c.is_ascii_digit())
                    && key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'),
                "Invalid environment variable name"
            );
            ensure!(!value.contains('\0'), "Invalid environment variable value");
        }
        Ok(())
    }
    pub(crate) fn persist(&self, directory: &std::path::Path) -> Result<()> {
        fs::create_dir_all(directory)?;
        let file = tempfile::NamedTempFile::new_in(directory)?;
        serde_json::to_writer(file.as_file(), self)?;
        file.persist(directory.join("launch.json"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn approval_defaults_respect_capabilities_and_explicit_preferences() {
        let mut settings = Settings::default();
        assert_eq!(settings.mode(AgentKind::Codex), "approve_for_me");
        assert_eq!(settings.mode(AgentKind::Dsh), "ask_for_approval");
        settings.permission_mode = "ask_for_approval".into();
        assert_eq!(settings.mode(AgentKind::Codex), "ask_for_approval");
    }

    #[test]
    fn arguments_stay_literal_and_respect_managed_flags() {
        let args = |kind, input: &str| {
            Settings {
                arguments: input.into(),
                ..Default::default()
            }
            .args(kind)
        };
        assert_eq!(
            args(AgentKind::Codex, r#"-c 'key=two words' "$HOME" "#).unwrap(),
            ["-c", "key=two words", "$HOME"]
        );
        for input in [
            "--listen=tcp",
            "-c approval_policy=never",
            "--config=sandbox_mode=test",
            "'open",
        ] {
            assert!(args(AgentKind::Codex, input).is_err());
        }
        assert!(args(AgentKind::TraeCli, "--yolo").is_err());
        assert!(args(AgentKind::Cline, "--auto-approve=true").is_err());
        assert!(args(AgentKind::WorkBuddy, "--permission-mode auto").is_err());
        assert!(args(AgentKind::Agy, "--dangerously-skip-permissions").is_err());
        assert!(args(AgentKind::Claude, "--permission-mode=bypassPermissions").is_err());
    }
}
