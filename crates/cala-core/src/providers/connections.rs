//! Credentials and endpoints belong to the executor. Only IDs enter Task history.
use super::Provider;
use crate::App;
use anyhow::{bail, ensure, Context, Result};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{fs, io::Write, path::Path};

#[derive(PartialEq)]
pub(crate) struct Service {
    pub kind: String,
    pub base: String,
    key: String,
}
pub(crate) fn supports(kind: &str, provider: &str) -> bool {
    matches!(
        (kind, provider),
        ("openrouter", "codex" | "claude") | ("responses", "codex") | ("anthropic", "claude")
    )
}
pub(crate) fn validate(c: &Connection, id: &str, provider: &str) -> Result<()> {
    let kind: String = c
        .query_row("SELECT kind FROM model_connections WHERE id=?", [id], |r| {
            r.get(0)
        })
        .optional()?
        .context("Unknown model connection")?;
    ensure!(
        supports(&kind, provider),
        "Model connection does not support this Agent"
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
    pub fn load(app: &App, id: &str, provider: Provider) -> Result<Self> {
        let c = app.db.0.lock().unwrap();
        let (kind, base): (String, String) = c
            .query_row(
                "SELECT kind,base_url FROM model_connections WHERE id=?",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .context("Unknown model connection")?;
        ensure!(
            supports(&kind, provider.name()),
            "Model connection does not support this Agent"
        );
        Ok(Self {
            kind,
            base,
            key: fs::read_to_string(key_path(&app.data, id))
                .context("Cannot read model connection key")?,
        })
    }
    pub fn configure(
        &self,
        provider: Provider,
        args: &mut Vec<String>,
        env: &mut Vec<(String, String)>,
    ) -> Result<()> {
        match provider {
            Provider::Codex => {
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
            Provider::Claude => {
                let router = self.kind == "openrouter";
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
    pub async fn models(&self, provider: Provider) -> Result<Value> {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        let anthropic = self.kind == "anthropic";
        let path = if anthropic { "v1/models" } else { "models" };
        let mut models = Vec::new();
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
                models.push(json!({"id":id,"name":row["name"].as_str().or(row["display_name"].as_str()).unwrap_or(id)}));
            }
            if !anthropic || page["has_more"] != true {
                break;
            }
            let cursor = page["last_id"].as_str().context("Missing model cursor")?;
            ensure!(seen.insert(cursor.to_owned()), "Repeated model cursor");
            after = Some(cursor.to_owned());
        }
        Ok(json!({"provider":provider.name(),"status":"available","models":models}))
    }
}
