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
    key: String,
}
pub(crate) fn inherited(c: &Connection, topic: &str, agent: &str) -> Result<String> {
    Ok(c.query_row("SELECT CASE WHEN p.default_provider=?1 THEN v.provider_id ELSE 'native-'||?1 END FROM topics t JOIN projects p ON p.id=t.project_id JOIN project_provider v ON v.id=p.id WHERE t.id=?2", [agent,topic],|row|row.get(0))?)
}
pub(crate) fn native(id: &str) -> bool {
    id.starts_with("native-") || id.starts_with("account-")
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
    match adapter {
        "native" => id.strip_prefix("native-") == Some(agent),
        "codex_account" => agent == "codex",
        _ => supports(adapter, agent),
    }
}
pub(crate) fn supports(adapter: &str, agent: &str) -> bool {
    matches!(
        (adapter, agent),
        ("openrouter", "codex" | "claude") | ("responses", "codex") | ("anthropic", "claude")
    )
}
pub(crate) fn validate(c: &Connection, id: &str, agent: &str) -> Result<()> {
    let adapter: String = c
        .query_row(
            "SELECT adapter FROM model_connections WHERE id=?",
            [id],
            |r| r.get(0),
        )
        .optional()?
        .context("Unknown model provider")?;
    ensure!(
        compatible(id, &adapter, agent),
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
