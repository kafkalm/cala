//! Credentials and endpoints belong to the executor. Only IDs enter Task history.
use crate::agents::AgentKind;
use crate::App;
use anyhow::{bail, ensure, Context, Result};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{fs, io::Write, path::Path};

#[derive(PartialEq)]
pub(crate) struct Service {
    pub adapter: String,
    pub base: String,
    pub(crate) key: String,
}
pub(crate) fn default_choice(
    c: &Connection,
    topic: &str,
    agent: &str,
) -> Result<(String, Option<String>, Option<String>)> {
    Ok(c.query_row("WITH choice AS (
        SELECT p.default_provider=?1 AND (p.default_connection_id IS NOT NULL OR p.default_model IS NOT NULL OR EXISTS(SELECT 1 FROM project_accounts a WHERE a.project_id=p.id AND a.account IS NOT NULL)) AS fixed,
               p.default_model, v.provider_id AS project_connection,d.provider_id,d.model,d.reasoning_effort
        FROM topics t JOIN projects p ON p.id=t.project_id JOIN project_provider v ON v.id=p.id
        LEFT JOIN agent_defaults d ON d.agent=?1 WHERE t.id=?2)
        SELECT CASE WHEN fixed THEN project_connection ELSE COALESCE(provider_id,(SELECT pool FROM subscription_types WHERE agent=?1 LIMIT 1),'native-'||?1) END,
               CASE WHEN fixed THEN default_model ELSE model END,
               CASE WHEN fixed THEN NULL ELSE reasoning_effort END FROM choice",
        [agent,topic],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?)
}
/// Carry an explicitly paired connection across harnesses. A native Agent
/// login belongs to that Agent, so switching away uses the target's defaults.
pub(crate) fn switch_choice(
    c: &Connection,
    topic: &str,
    from: &str,
    to: &str,
    connection: Option<&str>,
    model: Option<&str>,
) -> Result<(String, Option<String>, Option<String>)> {
    if let Some(id) = connection.filter(|id| **id != format!("native-{from}")) {
        if !connection_supports(c, id, to)? {
            return default_choice(c, topic, to);
        }
        let model = model.map(|m| {
            if pool_source(id).is_some() {
                return if from == "dsh" {
                    serde_json::from_str::<[String; 2]>(m)
                        .ok()
                        .filter(|a| a[0] == "cala")
                        .map(|a| a[1].clone())
                        .unwrap_or_else(|| m.into())
                } else if matches!(from, "pi" | "opencode") {
                    m.strip_prefix("cala/").unwrap_or(m).into()
                } else {
                    m.into()
                };
            }
            if codex_account(id).is_none() {
                return m.to_owned();
            }
            let raw = match from {
                "dsh" => serde_json::from_str::<[String; 2]>(m)
                    .ok()
                    .filter(|a| a[0] == "cala")
                    .map(|a| a[1].clone())
                    .unwrap_or_else(|| m.into()),
                "pi" | "opencode" => m.strip_prefix("cala/").unwrap_or(m).to_owned(),
                _ => m.to_owned(),
            };
            match to {
                "dsh" => json!(["cala", raw]).to_string(),
                "pi" | "opencode" => format!("cala/{raw}"),
                _ => raw,
            }
        });
        Ok((id.into(), model, None))
    } else {
        default_choice(c, topic, to)
    }
}
pub(crate) fn native(id: &str) -> bool {
    pool_source(id).is_some() || id.starts_with("native-") || account(id).is_some()
}
// Native Codex selections are historically represented by task_accounts.
// A different harness must retain the explicit connection ID.
pub(crate) fn stored_connection<'a>(id: &'a str, agent: &str) -> Option<&'a str> {
    (pool_source(id).is_some()
        || crate::subscriptions::pinned(id).is_some_and(|(s, _)| {
            id.starts_with(s.account_prefix) && (agent != "codex" || codex_account(id).is_none())
        })
        || !native(id)
        || (agent != "codex" && codex_account(id).is_some()))
    .then_some(id)
}
/// Subscription source selection is independent from the transport.
pub(crate) fn pool_source(id: &str) -> Option<&'static str> {
    crate::subscriptions::pool(id).map(|s| s.id)
}
pub(crate) fn native_pool(id: &str, agent: AgentKind) -> bool {
    crate::subscriptions::pool(id)
        .is_some_and(|s| matches!(s.route(agent), Some(crate::subscriptions::Route::Native)))
}
pub(crate) fn account(id: &str) -> Option<&str> {
    crate::subscriptions::pinned(id).map(|(_, account)| account)
}
pub(crate) fn account_connection(source: &str, id: &str) -> String {
    crate::subscriptions::source(source)
        .expect("registered subscription source")
        .account_connection(id)
}
pub(crate) fn codex_account(id: &str) -> Option<&str> {
    if id == "native-codex" {
        Some("default")
    } else {
        id.strip_prefix("account-")
    }
}
pub(crate) fn for_account(account: &str) -> String {
    if account == "default" {
        "native-codex".into()
    } else {
        format!("account-{account}")
    }
}
pub(crate) fn compatible(id: &str, adapter: &str, agent: &str) -> bool {
    if let Some(s) = crate::subscriptions::pool(id) {
        return AgentKind::parse(agent)
            .ok()
            .and_then(|kind| s.route(kind))
            .is_some();
    }
    if adapter == "subscription_account" {
        return crate::subscriptions::SOURCES.iter().any(|s| {
            id.starts_with(s.account_prefix)
                && AgentKind::parse(agent)
                    .ok()
                    .and_then(|a| s.route(a))
                    .is_some()
        });
    }
    match adapter {
        "claude_account" => agent == "claude",
        "native" => {
            id.strip_prefix("native-") == Some(agent)
                || (id == "native-codex" && matches!(agent, "pi" | "dsh" | "claude" | "opencode"))
        }
        "codex_account" => matches!(agent, "codex" | "pi" | "dsh" | "claude" | "opencode"),
        _ => supports(adapter, agent),
    }
}
pub(crate) fn supports(adapter: &str, agent: &str) -> bool {
    if matches!(agent, "pi" | "dsh" | "opencode") {
        return crate::model_gateway::preset(adapter).is_some();
    }
    if matches!(agent, "claude" | "codex")
        && crate::model_gateway::preset(adapter).is_some_and(|p| p.api == "openai-responses")
    {
        return true;
    }
    matches!(
        (adapter, agent),
        ("openrouter", "codex" | "claude")
            | ("responses", "codex" | "claude")
            | ("anthropic", "claude")
    )
}
fn connection_supports(c: &Connection, id: &str, agent: &str) -> Result<bool> {
    let adapter: String = c
        .query_row(
            "SELECT adapter FROM model_connections WHERE id=?",
            [id],
            |r| r.get(0),
        )
        .optional()?
        .context("Unknown model provider")?;
    Ok(compatible(id, &adapter, agent))
}
pub(crate) fn validate(c: &Connection, id: &str, agent: &str) -> Result<()> {
    ensure!(
        connection_supports(c, id, agent)?,
        "Model provider does not support this Agent"
    );
    Ok(())
}
pub(crate) fn key_path(dir: &Path, id: &str) -> std::path::PathBuf {
    dir.join("model-keys").join(id)
}
pub(crate) fn save_key(dir: &Path, id: &str, key: &str) -> Result<()> {
    ensure!(
        !key.trim().is_empty() && key.trim() == key && key.bytes().all(|b| b.is_ascii_graphic()),
        "Invalid API key"
    );
    let path = key_path(dir, id);
    fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension(uuid::Uuid::new_v4().to_string());
    let mut opts = fs::OpenOptions::new();
    opts.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(&tmp)?;
    let result = (|| {
        file.write_all(key.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    Ok(result?)
}
impl Service {
    pub fn load(app: &App, id: &str, agent: AgentKind) -> Result<Self> {
        let c = app.db.0.lock().unwrap();
        let (adapter, base): (String, String) = c
            .query_row(
                "SELECT adapter,base_url FROM model_connections WHERE id=?",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .context("Unknown model provider")?;
        ensure!(
            supports(&adapter, agent.name()),
            "Model provider does not support this Agent"
        );
        Ok(Self {
            adapter,
            base,
            key: fs::read_to_string(key_path(&app.data, id))
                .context("Cannot read model provider key")?,
        })
    }
    pub fn configure(
        &self,
        agent: AgentKind,
        args: &mut Vec<String>,
        env: &mut Vec<(String, String)>,
    ) -> Result<()> {
        match agent {
            AgentKind::Codex => {
                let base = serde_json::to_string(&self.base)?;
                for option in [
                    "model_provider=\"cala_api\"".into(),
                    "model_providers.cala_api.name=\"Cala\"".into(),
                    format!("model_providers.cala_api.base_url={base}"),
                    "model_providers.cala_api.wire_api=\"responses\"".into(),
                    "model_providers.cala_api.env_key=\"CALA_MODEL_API_KEY\"".into(),
                    "model_providers.cala_api.requires_openai_auth=false".into(),
                ] {
                    args.extend(["-c".into(), option]);
                }
                env.push(("CALA_MODEL_API_KEY".into(), self.key.clone()));
            }
            AgentKind::Claude => {
                let router = self.adapter == "openrouter";
                env.extend([
                    (
                        "ANTHROPIC_BASE_URL".into(),
                        if router {
                            "https://openrouter.ai/api".into()
                        } else {
                            self.base.clone()
                        },
                    ),
                    (
                        "ANTHROPIC_AUTH_TOKEN".into(),
                        if router {
                            self.key.clone()
                        } else {
                            String::new()
                        },
                    ),
                    (
                        "ANTHROPIC_API_KEY".into(),
                        if router {
                            String::new()
                        } else {
                            self.key.clone()
                        },
                    ),
                    ("CLAUDE_CODE_OAUTH_TOKEN".into(), String::new()),
                ]);
                for k in [
                    "CLAUDE_CODE_USE_BEDROCK",
                    "CLAUDE_CODE_USE_VERTEX",
                    "CLAUDE_CODE_USE_FOUNDRY",
                ] {
                    env.push((k.into(), "0".into()));
                }
            }
            _ => bail!("Unsupported Agent for this connection"),
        }
        Ok(())
    }
    pub async fn models(&self, agent: AgentKind, dir: &Path, id: &str) -> Result<Value> {
        if let Some(preset) = crate::model_gateway::preset(&self.adapter) {
            return (preset.catalog)(self, agent, dir, id).await;
        }
        self.http_models(agent, dir, id).await
    }
    pub(crate) async fn http_models(
        &self,
        agent: AgentKind,
        dir: &Path,
        id: &str,
    ) -> Result<Value> {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        let anthropic = self.adapter == "anthropic";
        let path = if anthropic { "v1/models" } else { "models" };
        let mut models = Vec::new();
        let mut prices = serde_json::Map::new();
        let mut after = None::<String>;
        let mut seen = std::collections::HashSet::new();
        loop {
            let mut url = url::Url::parse(&format!("{}/{path}", self.base))?;
            if let Some(cursor) = &after {
                url.query_pairs_mut().append_pair("after_id", cursor);
            }
            let mut request = client.get(url);
            if anthropic {
                request = request
                    .header("x-api-key", &self.key)
                    .header("anthropic-version", "2023-06-01");
            } else {
                request = request.bearer_auth(&self.key);
            }
            let page: Value = request.send().await?.error_for_status()?.json().await?;
            for row in page["data"].as_array().context("Invalid model catalog")? {
                let id = row["id"].as_str().context("Missing model ID")?;
                if let Some(pricing) = row["pricing"].as_object() {
                    // OpenRouter and compatible catalogs quote USD per token.
                    if pricing.contains_key("prompt") && pricing.contains_key("completion") {
                        prices.insert(id.to_owned(), json!({"input":pricing.get("prompt"),"output":pricing.get("completion"),"cached":pricing.get("input_cache_read")}));
                    }
                }
                models.push(json!({"id":id,"name":row["name"].as_str().or(row["display_name"].as_str()).unwrap_or(id),"reasoning_efforts":crate::agents::models::efforts(row)}));
            }
            if !anthropic || page["has_more"] != true {
                break;
            }
            let cursor = page["last_id"].as_str().context("Missing model cursor")?;
            ensure!(seen.insert(cursor.to_owned()), "Repeated model cursor");
            after = Some(cursor.to_owned());
        }
        if let Err(e) = save_prices(dir, id, &prices) {
            eprintln!("Could not cache model pricing for {id}: {e}");
        }
        Ok(json!({"agent":agent.name(),"status":"available","models":models}))
    }
}

fn save_prices(dir: &Path, id: &str, prices: &serde_json::Map<String, Value>) -> Result<()> {
    let folder = dir.join("model-prices");
    if !prices.is_empty() || folder.join(id).exists() {
        fs::create_dir_all(&folder)?;
        let tmp = folder.join(uuid::Uuid::new_v4().to_string());
        fs::write(&tmp, serde_json::to_vec(prices)?)?;
        if let Err(e) = fs::rename(&tmp, folder.join(id)) {
            let _ = fs::remove_file(tmp);
            return Err(e.into());
        }
    }
    Ok(())
}
