//! Turn a selected Responses API model into a Codex launch profile.
//! Native login stays on Codex's own discovery path.
use super::*;
use std::{process::Stdio, sync::Arc, time::Duration};

impl Service {
    pub(crate) async fn codex_model(&self, app: &Arc<App>, model: &str) -> Option<Value> {
        // An explicit ID works even if discovery is unavailable.
        let page = app
            .model_catalogs
            .get(app, self.agent, self.id.clone())
            .await
            .ok()?;
        let row = page.0["models"]
            .as_array()?
            .iter()
            .find(|r| r["id"] == model)?;
        (row.get("context_window").is_some()
            || row.get("auto_compact_token_limit").is_some()
            || row.get("supports_search_tool").is_some())
        .then(|| row.clone())
    }
}

// Keep Codex's own instructions and tool defaults for recognized models,
// including namespaced IDs. The wire ID must stay exactly as selected.
async fn bundled(binary: &str, id: &str) -> Option<Value> {
    let mut cmd = tokio::process::Command::new(binary);
    cmd.args(["debug", "models", "--bundled"])
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let output = tokio::time::timeout(Duration::from_secs(3), cmd.output())
        .await
        .ok()?
        .ok()?;
    let catalog: Value = serde_json::from_slice(&output.stdout).ok()?;
    let models = catalog["models"].as_array()?;
    let name = id.split_once('/').map_or(id, |(_, name)| name);
    models
        .iter()
        .filter_map(|model| {
            let slug = model["slug"].as_str()?;
            (id.starts_with(slug) || name.starts_with(slug)).then_some((slug.len(), model))
        })
        .max_by_key(|(len, _)| *len)
        .map(|(_, model)| model.clone())
}

// Codex requires instructions on custom catalog entries. Use the upstream
// unknown-model prompt verbatim (openai/codex rust-v0.179.0, models-manager/prompt.md).
fn fallback(row: &Value) -> Value {
    let levels: Vec<_> = row["reasoning_efforts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|level| {
            matches!(
                *level,
                "none" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max"
            )
        })
        .map(|level| json!({"effort":level,"description":level}))
        .collect();
    json!({
        "display_name": row["name"], "priority": 1,
        "supported_reasoning_levels": levels, "shell_type": "unified_exec",
        "visibility": "list", "supported_in_api": true,
        "base_instructions": include_str!("../../vendor/codex/prompt.md"),
        "supports_reasoning_summaries": false, "support_verbosity": false,
        "supports_parallel_tool_calls": true, "supports_search_tool": false,
        "effective_context_window_percent": 95,
        "truncation_policy": {"mode":"bytes","limit":10000},
        "experimental_supported_tools": [],
        "input_modalities": ["text","image"]
    })
}

pub(crate) async fn configure(
    binary: &str,
    row: &Value,
    args: &mut Vec<String>,
) -> Result<Option<tempfile::TempDir>> {
    let template =
        if row.get("context_window").is_some() || row.get("supports_search_tool").is_some() {
            bundled(binary, row["id"].as_str().unwrap()).await
        } else {
            None
        };
    launch(row, template, args)
}

fn launch(
    row: &Value,
    template: Option<Value>,
    args: &mut Vec<String>,
) -> Result<Option<tempfile::TempDir>> {
    let window = row["context_window"].as_u64();
    if let Some(n) = window {
        args.extend(["-c".into(), format!("model_context_window={n}")]);
    }
    if let Some(n) = row["auto_compact_token_limit"]
        .as_u64()
        .filter(|n| window.is_none_or(|w| *n <= w))
    {
        args.extend(["-c".into(), format!("model_auto_compact_token_limit={n}")]);
    }
    if window.is_none() && row.get("supports_search_tool").is_none() {
        return Ok(None);
    }
    let dir = tempfile::tempdir()?;
    let mut entry = match template {
        Some(entry) => entry,
        None => {
            // Keep the upstream notices with the bundled prompt in standalone Core builds.
            fs::write(
                dir.path().join("NOTICE"),
                concat!(
                    include_str!("../../vendor/codex/NOTICE"),
                    "\n",
                    include_str!("../../vendor/codex/LICENSE")
                ),
            )?;
            fallback(row)
        }
    };
    entry["slug"] = row["id"].clone();
    // Codex clamps model_context_window to the model's max_context_window.
    // Its unknown-model maximum is 272k, even when a gateway reports 1M.
    if let Some(n) = window {
        entry["context_window"] = n.into();
        entry["max_context_window"] = n.into();
    }
    for field in ["supports_search_tool", "input_modalities"] {
        if let Some(v) = row.get(field) {
            entry[field] = v.clone();
        }
    }
    let path = dir.path().join("models.json");
    fs::write(&path, serde_json::to_vec(&json!({"models":[entry]}))?)?;
    args.extend([
        "-c".into(),
        format!("model_catalog_json={}", serde_json::to_string(&path)?),
    ]);
    Ok(Some(dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(metadata: Value, template: Option<Value>) -> Result<(Vec<String>, Value)> {
        let row =
            catalog::entry(&metadata, "vendor/model", AgentKind::Codex, Wire::Responses).unwrap();
        let mut args = vec![];
        let Some(dir) = launch(&row, template, &mut args)? else {
            return Ok((args, Value::Null));
        };
        let mut page: Value = serde_json::from_slice(&fs::read(dir.path().join("models.json"))?)?;
        Ok((args, page["models"][0].take()))
    }

    #[test]
    fn context_length_alone_lifts_the_fallback_cap_without_enabling_search() -> Result<()> {
        let (args, entry) = profile(
            json!({"context_length":1048576,"supports_tools":true}),
            None,
        )?;
        assert!(args.contains(&"model_context_window=1048576".to_string()));
        assert_eq!(entry["slug"], "vendor/model");
        assert_eq!(entry["context_window"], 1048576);
        assert_eq!(entry["max_context_window"], 1048576);
        assert_eq!(entry["supports_search_tool"], false);
        assert_eq!(entry["effective_context_window_percent"], 95);
        Ok(())
    }

    #[test]
    fn prefer_advertised_context_over_input_capacity() -> Result<()> {
        let (_, entry) = profile(
            json!({"context_length": 512000, "max_input_tokens":480000}),
            None,
        )?;
        assert_eq!(entry["context_window"], 512000);
        let (_, entry) = profile(json!({"max_input_tokens":128000}), None)?;
        assert_eq!(entry["context_window"], 128000);
        Ok(())
    }

    #[test]
    fn search_and_compaction_are_independent_of_capacity() -> Result<()> {
        let (args, entry) = profile(
            json!({"context_window":1048576,"auto_compact_token_limit":800000,"supports_search_tool":true}),
            Some(json!({"base_instructions":"original","max_context_window":272000})),
        )?;
        assert_eq!(entry["base_instructions"], "original");
        assert!(args.contains(&"model_auto_compact_token_limit=800000".to_string()));
        assert_eq!(entry["max_context_window"], 1048576);
        assert_eq!(entry["supports_search_tool"], true);
        let (args, entry) = profile(json!({"id":"bare","context_length":0}), None)?;
        assert!(args.is_empty() && entry.is_null());
        Ok(())
    }
}
