//! Credentials and endpoints belong to the executor. Only IDs enter Task history.
mod catalog;
pub(crate) mod codex;
use crate::agents::AgentKind;
use crate::App;
use anyhow::{bail, ensure, Context, Result};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{fs, io::Write, path::Path};

#[derive(Clone, Copy)]
pub(crate) enum Wire {
    Responses,
    Messages,
    Chat,
}

#[derive(PartialEq)]
pub(crate) struct Service {
    id: String,
    agent: AgentKind,
    pub adapter: String,
    pub base: String,
    pub(crate) key: String,
}
pub(crate) type ResolvedChoice = (String, Option<String>, Option<String>, Option<String>);
pub(crate) fn default_choice(c: &Connection, topic: &str, agent: &str) -> Result<ResolvedChoice> {
    // Single-profile terminal agents can also use local models without a login.
    let terminal = crate::subscriptions::SOURCES
        .iter()
        .any(|s| s.native.name() == agent && s.terminal());
    Ok(c.query_row("WITH choice AS (
        SELECT p.default_provider=?1 AND (p.default_connection_id IS NOT NULL OR p.default_model IS NOT NULL OR EXISTS(SELECT 1 FROM project_accounts a WHERE a.project_id=p.id AND a.account IS NOT NULL)) AS fixed,
               p.default_model,p.default_reasoning_effort,p.default_service_tier, v.provider_id AS project_connection,d.provider_id,d.model,d.reasoning_effort,d.service_tier
        FROM topics t JOIN projects p ON p.id=t.project_id JOIN project_provider v ON v.id=p.id
        LEFT JOIN agent_defaults d ON d.agent=?1 WHERE t.id=?2)
        SELECT CASE WHEN fixed THEN project_connection ELSE COALESCE(
                  CASE WHEN ?3 THEN NULLIF(provider_id,'native-'||?1) ELSE provider_id END,
                  (SELECT pool FROM subscription_types st WHERE agent=?1 AND
                  (NOT ?3 OR EXISTS(SELECT 1 FROM subscription_accounts a WHERE a.source=st.source AND a.id!=st.default_account)) LIMIT 1),'native-'||?1) END,
               CASE WHEN fixed THEN default_model ELSE model END,
               CASE WHEN fixed THEN default_reasoning_effort ELSE reasoning_effort END,
               CASE WHEN fixed THEN default_service_tier ELSE service_tier END FROM choice",
        rusqlite::params![agent,topic,terminal],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?)
}
/// Keep a shared direct API connection or use the target Agent’s defaults.
pub(crate) fn switch_choice(
    c: &Connection,
    topic: &str,
    from: &str,
    to: &str,
    connection: Option<&str>,
    model: Option<&str>,
) -> Result<ResolvedChoice> {
    if let Some(id) = connection.filter(|id| **id != format!("native-{from}")) {
        if !connection_supports(c, id, to)? {
            return default_choice(c, topic, to);
        }
        let model = model.map(str::to_owned);
        Ok((id.into(), model, None, None))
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
    if let Some((source, _)) = crate::subscriptions::pinned(id) {
        return (source.native.name() != agent
            || (!source.legacy_task_accounts && id.starts_with(source.account_prefix)))
        .then_some(id);
    }
    (!id.starts_with("native-")).then_some(id)
}
/// Subscription source selection is independent from the transport.
pub(crate) fn pool_source(id: &str) -> Option<&'static str> {
    crate::subscriptions::pool(id).map(|s| s.id)
}
pub(crate) fn account(id: &str) -> Option<&str> {
    crate::subscriptions::pinned(id).map(|(_, account)| account)
}
pub(crate) fn account_connection(source: &str, id: &str) -> String {
    crate::subscriptions::source(source)
        .expect("registered subscription source")
        .account_connection(id)
}
pub(crate) fn compatible(id: &str, adapter: &str, agent: &str) -> bool {
    if let Some(s) =
        crate::subscriptions::pool(id).or_else(|| crate::subscriptions::pinned(id).map(|p| p.0))
    {
        return s.native.name() == agent;
    }
    if adapter == "native" {
        return id.strip_prefix("native-") == Some(agent);
    }
    supports(adapter, agent)
}

pub(crate) fn endpoint(adapter: &str) -> Option<&'static str> {
    match adapter {
        "openrouter" => Some("https://openrouter.ai/api/v1"),
        "openai" => Some("https://api.openai.com/v1"),
        "anthropic" => Some("https://api.anthropic.com"),
        "deepseek" => Some("https://api.deepseek.com"),
        _ => None,
    }
}
pub(crate) fn custom_protocol(adapter: &str) -> Option<&'static str> {
    match adapter {
        "custom-openai" => Some("openai-responses"),
        "custom-anthropic" => Some("messages"),
        "custom-chat" => Some("openai-completions"),
        _ => None,
    }
}
pub(crate) fn custom_base(raw: &str, adapter: &str) -> Result<(String, String)> {
    let raw = raw.trim();
    let url = url::Url::parse(raw).context("Invalid Base URL")?;
    ensure!(
        matches!(url.scheme(), "http" | "https")
            && url.has_host()
            && raw.contains("://")
            && !raw.contains(char::is_whitespace)
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "Expected an HTTP(S) Base URL without credentials, query or fragment"
    );
    let base = url.as_str().trim_end_matches('/');
    // Claude Code appends /v1/messages itself.
    let base = if adapter == "custom-anthropic" {
        base.strip_suffix("/v1").unwrap_or(base)
    } else {
        base
    };
    Ok((
        base.to_owned(),
        url.host_str().context("Missing API host")?.to_owned(),
    ))
}
pub(crate) fn valid_endpoint(adapter: &str, base: &str) -> bool {
    endpoint(adapter) == Some(base)
        || (custom_protocol(adapter).is_some() && custom_base(base, adapter).is_ok())
}
pub(crate) fn supports(adapter: &str, agent: &str) -> bool {
    let source = match adapter {
        "custom-chat" => "deepseek",
        "custom-openai" => "openai",
        "custom-anthropic" => "anthropic",
        source => source,
    };
    AgentKind::parse(agent).is_ok_and(|kind| kind.adapter().api_sources.contains(&source))
}
fn connection_supports(c: &Connection, id: &str, agent: &str) -> Result<bool> {
    let (adapter, base): (String, String) = c
        .query_row(
            "SELECT adapter,base_url FROM model_connections WHERE id=?",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .context("Unknown model provider")?;
    Ok(compatible(id, &adapter, agent) && (native(id) || valid_endpoint(&adapter, &base)))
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
    pub(crate) fn wire(&self) -> Wire {
        match self.adapter.as_str() {
            "anthropic" | "custom-anthropic" => Wire::Messages,
            "deepseek" | "custom-chat" => Wire::Chat,
            "openrouter" => match self.agent {
                AgentKind::Codex => Wire::Responses,
                AgentKind::Claude => Wire::Messages,
                _ => Wire::Chat,
            },
            _ => Wire::Responses,
        }
    }

    // ACP needs a concrete model when creating its launch profile. An explicit
    // ID also works on gateways with no discovery endpoint.
    pub(crate) async fn selection(
        app: &App,
        agent: AgentKind,
        id: Option<&str>,
        model: Option<&str>,
    ) -> Result<(Option<Self>, Option<String>)> {
        let Some(id) = id.filter(|id| !native(id)) else {
            return Ok((None, model.map(str::to_owned)));
        };
        let service = Self::load(app, id, agent)?;
        let model = match model {
            Some(model) => Some(model.to_owned()),
            None if service.adapter == "openrouter" => Some("openrouter/auto".into()),
            None if agent.protocol() == crate::agents::stdio::Protocol::Acp => {
                let catalog = service
                    .models(&app.db)
                    .await
                    .context("Cannot discover API models. Select a model ID")?;
                Some(
                    catalog["models"][0]["id"]
                        .as_str()
                        .context("Select an API model ID")?
                        .to_owned(),
                )
            }
            None => None,
        };
        Ok((Some(service), model))
    }

    pub fn load(app: &App, id: &str, agent: AgentKind) -> Result<Self> {
        let c = app.db.0.lock().unwrap();
        Self::load_at(&c, &app.data, id, agent)
    }
    pub(crate) fn load_at(c: &Connection, dir: &Path, id: &str, agent: AgentKind) -> Result<Self> {
        let (adapter, base): (String, String) = c
            .query_row(
                "SELECT adapter,base_url FROM model_connections WHERE id=?",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .context("Unknown model provider")?;
        ensure!(
            supports(&adapter, agent.name()) && valid_endpoint(&adapter, &base),
            "Model provider does not support this Agent"
        );
        Ok(Self {
            id: id.to_owned(),
            agent,
            adapter,
            base,
            key: fs::read_to_string(key_path(dir, id)).context("Cannot read model provider key")?,
        })
    }
    pub(crate) fn record_success(&self, app: &App, model: Option<&str>) {
        let Some(model) = model.filter(|m| !m.is_empty()) else {
            return;
        };
        let c = app.db.0.lock().unwrap();
        // A completed turn may belong to a gateway or key replaced while it ran.
        if Self::load_at(&c, &app.data, &self.id, self.agent)
            .as_ref()
            .ok()
            != Some(self)
        {
            return;
        }
        if let Err(e) = c.execute(
            "INSERT OR IGNORE INTO model_successes(connection_id,agent,model) VALUES (?,?,?)",
            [self.id.as_str(), self.agent.name(), model],
        ) {
            eprintln!("Could not record model compatibility: {e}");
        }
    }
    pub fn configure(&self, args: &mut Vec<String>, env: &mut Vec<(String, String)>) -> Result<()> {
        match self.agent.protocol() {
            crate::agents::stdio::Protocol::Codex => {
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
            crate::agents::stdio::Protocol::Claude => {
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
            crate::agents::stdio::Protocol::Acp => {
                env.push(("CALA_MODEL_API_KEY".into(), self.key.clone()));
            }
        }
        Ok(())
    }
    pub async fn models(&self, db: &crate::sqlite::Db) -> Result<Value> {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        let wire = self.wire();
        let anthropic = matches!(wire, Wire::Messages) && self.adapter != "openrouter";
        let path = match self.adapter.as_str() {
            "openrouter" => match self.agent {
                AgentKind::Codex => "models/user?client=codex",
                AgentKind::Claude => "models/user?client=claude_code",
                AgentKind::Pi | AgentKind::Dsh => "models/user",
                _ => bail!("Unsupported OpenRouter agent"),
            },
            _ if anthropic => "v1/models",
            _ => "models",
        };
        let mut models = Vec::new();
        let mut prices = crate::pricing::Catalog::new();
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
                let pricing = &row["pricing"];
                if let Some(rates) = crate::pricing::Rates::per_token(
                    &pricing["prompt"],
                    &pricing["completion"],
                    &pricing["input_cache_read"],
                ) {
                    prices.insert(id.to_owned(), rates.into());
                }
                if let Some(model) = catalog::entry(row, id, self.agent, wire) {
                    models.push(model);
                }
            }
            if !anthropic || page["has_more"] != true {
                break;
            }
            let cursor = page["last_id"].as_str().context("Missing model cursor")?;
            ensure!(seen.insert(cursor.to_owned()), "Repeated model cursor");
            after = Some(cursor.to_owned());
        }
        if let Err(e) = crate::pricing::save_catalog(db, &self.id, &self.base, &prices) {
            eprintln!("Could not cache model pricing for {}: {e}", self.id);
        }
        Ok(json!({"agent":self.agent.name(),"status":"available","models":models}))
    }
}
