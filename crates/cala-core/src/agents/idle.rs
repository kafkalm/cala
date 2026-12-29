//! Only Cala Bot lends idle processes to other flows. Ordinary sessions
//! keep their own process and never enter this pool.
use super::{stdio, Agent, AgentKind, Protocol};
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(PartialEq)]
pub(super) struct Launch {
    pub permission: String,
    pub kind: AgentKind,
    pub binary: String,
    pub cwd: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub guide: String,
    pub schemas: Vec<Value>,
    pub data: Value,
}

impl Launch {
    // Keep only immutable process settings in the lookup key.
    pub fn split(&mut self, data: &Value) -> Value {
        // MCP instructions are read once at initialization. Only reuse a
        // standard ACP process when its contextual data is unchanged.
        if self.kind.uses_mcp_instructions() {
            self.data = data.clone();
        }
        if self.kind == AgentKind::Claude {
            // One stream owns one transcript (matched separately in take).
            // Recent messages only bootstrap the first turn of a new flow.
            self.data = data.clone();
            if let Some(obj) = self.data.as_object_mut() {
                obj.remove("recent");
            }
            self.args
                .retain(|a| !a.starts_with("--session-id=") && !a.starts_with("--resume="));
            if let Some(i) = self.args.iter().position(|s| s == "--mcp-config") {
                self.args.remove(i + 1);
            }
        }
        if matches!(
            self.kind,
            AgentKind::Agy | AgentKind::OpenCode | AgentKind::Pi
        ) {
            // The actual flow directory is supplied to session/new or resume.
            self.cwd = std::path::Path::new(&self.cwd)
                .parent()
                .unwrap()
                .to_string_lossy()
                .into_owned();
        }
        let mut config = json!({});
        self.env.retain(|(k, v)| {
            if stdio::SESSION_ENV.contains(&k.as_str())
                && (self.kind == AgentKind::Codex || k != "CALA_ROLE")
            {
                config[k] = json!(v);
                false
            } else {
                true
            }
        });
        config
    }

    pub fn codex_path(&self, config: &mut Value) -> Result<()> {
        #[cfg(unix)]
        let dir = PathBuf::from(
            config["CALA_CLI_DIR"]
                .as_str()
                .context("Missing Cala CLI")?,
        );
        #[cfg(not(unix))]
        let dir = std::env::current_exe()?.parent().unwrap().to_path_buf();
        let path = self
            .env
            .iter()
            .rev()
            .find(|(k, _)| k == "PATH")
            .map(|(_, v)| std::ffi::OsString::from(v))
            .or_else(|| std::env::var_os("PATH"))
            .unwrap_or_default();
        config["PATH"] = json!(std::env::join_paths(
            std::iter::once(dir).chain(std::env::split_paths(&path))
        )?
        .into_string()
        .map_err(|_| anyhow::anyhow!("Invalid PATH"))?);
        Ok(())
    }
}

// The executable on PATH and its pipe resolve through the same link. It
// exists only during a lease. Individual CLI invocations pin the target.
#[cfg(unix)]
pub(super) fn bind(dir: &tempfile::TempDir, scope: &Value) -> Result<String> {
    let root = PathBuf::from(
        scope["CALA_CLI_DIR"]
            .as_str()
            .context("Missing session pipe")?,
    );
    std::fs::write(root.join("context.json"), scope.to_string())?;
    let link = dir.path().join("cli");
    std::os::unix::fs::symlink(root, &link)?;
    Ok(link.to_string_lossy().into_owned())
}

struct Entry {
    agent: Agent,
    since: Instant,
}

#[derive(Default)]
pub(crate) struct BotProcessPool {
    bots: Arc<Mutex<Vec<Entry>>>,
    pub(super) resident: bool,
    pub(crate) warmup: tokio::sync::Mutex<()>,
}

impl BotProcessPool {
    pub(crate) fn home() -> Self {
        Self {
            resident: true,
            ..Default::default()
        }
    }

    pub(super) async fn take(
        &self,
        key: &Launch,
        thread: &str,
        api: Option<&super::acp_api::ApiModel>,
    ) -> Result<Option<Agent>> {
        let entry = {
            let mut entries = self.bots.lock().unwrap();
            entries
                .iter()
                .position(|e| {
                    e.agent.kind == key.kind
                        && ((!self.resident && key.kind != AgentKind::Claude)
                            || e.agent.thread == thread)
                })
                .map(|i| entries.swap_remove(i))
        };
        let Some(Entry { mut agent, .. }) = entry else {
            return Ok(None);
        };
        if agent.launch.as_ref() != Some(key)
            || agent.api_model.as_ref() != api
            || agent.rpc.disconnected()
        {
            if key.kind == AgentKind::Claude {
                agent.rpc.finish().await?;
            }
            return Ok(None);
        }
        Ok(Some(agent))
    }
    async fn detach(mut agent: Agent) -> Result<Option<Agent>> {
        if let Some(dir) = &agent.binding {
            std::fs::remove_file(dir.path().join("cli"))?;
        }
        let close = match agent.kind.protocol() {
            // A resident Codex thread has a stable CLI link, rebound on each turn.
            Protocol::Codex if agent.binding.is_some() => None,
            Protocol::Codex => Some(("thread/unsubscribe", json!({"threadId":agent.thread}))),
            Protocol::Acp if agent.can_close => {
                Some(("session/close", json!({"sessionId":agent.thread})))
            }
            Protocol::Acp => {
                // Older servers have no close method. Bound their retained sessions.
                if agent.sessions_opened >= 16 {
                    return Ok(None);
                }
                None
            }
            Protocol::Claude => None,
        };
        if let Some((method, params)) = close {
            let reply =
                tokio::time::timeout(Duration::from_secs(2), agent.rpc.request(method, params))
                    .await;
            let Ok(Ok(value)) = reply else {
                return Ok(None);
            };
            if agent.kind == AgentKind::Codex && value["status"] != "unsubscribed" {
                return Ok(None);
            }
        }
        // No new owner has issued a request yet. Discard notifications from
        // the retired session, including the unsubscribe acknowledgement.
        if agent.rpc.discard_events().is_err() {
            return Ok(None);
        }
        Ok((!agent.rpc.disconnected()).then_some(agent))
    }
    pub(super) async fn put(&self, agent: Agent) -> Result<()> {
        let Some(agent) = Self::detach(agent).await? else {
            return Ok(());
        };
        let since = Instant::now();
        let kind = agent.kind;
        let old = {
            let mut entries = self.bots.lock().unwrap();
            let old = entries
                .iter()
                .position(|e| self.resident || e.agent.kind == kind)
                .map(|i| entries.swap_remove(i));
            entries.push(Entry { agent, since });
            old
        };
        if let Some(mut entry) = old {
            let _ = entry.agent.rpc.finish().await;
        }
        if self.resident {
            return Ok(());
        }
        let slot = Arc::downgrade(&self.bots);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(120)).await;
            let expired = slot.upgrade().and_then(|slot| {
                let mut entries = slot.lock().unwrap();
                entries
                    .iter()
                    .position(|e| e.since == since && e.agent.kind == kind)
                    .map(|i| entries.swap_remove(i))
            });
            if let Some(mut entry) = expired {
                let _ = entry.agent.rpc.finish().await;
            }
        });
        Ok(())
    }
}
