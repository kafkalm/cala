//! Turn a selected Responses API model into a Codex launch profile.
//! Native login stays on Codex's own discovery path.
use super::*;
use std::{process::Stdio, sync::Arc, time::Duration};

const DEFAULT_EFFECTIVE_PERCENT: u64 = 95;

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
        (needs_catalog(row) || row.get("auto_compact_token_limit").is_some()).then(|| row.clone())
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
        "effective_context_window_percent": DEFAULT_EFFECTIVE_PERCENT,
        "truncation_policy": {"mode":"bytes","limit":10000},
        "experimental_supported_tools": [],
        "input_modalities": ["text","image"]
    })
}

fn needs_catalog(row: &Value) -> bool {
    row.get("context_window").is_some()
        || row.get("max_input_tokens").is_some()
        || row.get("supports_search_tool").is_some()
}

pub(crate) async fn configure(
    binary: &str,
    row: &Value,
    args: &mut Vec<String>,
) -> Result<Option<tempfile::TempDir>> {
    let template = if needs_catalog(row) {
        bundled(binary, row["id"].as_str().unwrap()).await
    } else {
        None
    };
    launch(row, template, args)
}

fn portion(n: u64, percent: u64) -> u64 {
    (u128::from(n) * u128::from(percent) / 100) as u64
}

// Codex applies the model's percentage to the configured window. When a
// provider's usable input budget binds, it must not be discounted a second time.
fn window(row: &Value, template: Option<&Value>) -> Option<(u64, u64)> {
    let input = row["max_input_tokens"].as_u64();
    let Some(total) = row["context_window"].as_u64() else {
        return input.map(|n| (n, 100));
    };
    let percent = row["effective_context_window_percent"]
        .as_u64()
        .or_else(|| template?["effective_context_window_percent"].as_u64())
        .unwrap_or(DEFAULT_EFFECTIVE_PERCENT);
    match input {
        Some(n) if n < portion(total, percent) => Some((n, 100)),
        _ => Some((total, percent)),
    }
}

fn launch(
    row: &Value,
    template: Option<Value>,
    args: &mut Vec<String>,
) -> Result<Option<tempfile::TempDir>> {
    let capacity = window(row, template.as_ref());
    let mut compact = row["auto_compact_token_limit"].as_u64();
    if let Some((n, percent)) = capacity {
        args.extend(["-c".into(), format!("model_context_window={n}")]);
        // Codex caps compaction at 90% of the raw window. Only supply a
        // fallback if that would leave no room inside the effective window.
        let native = portion(n, 90);
        let effective = portion(n, percent);
        compact = if native >= effective {
            let declared =
                compact.or_else(|| template.as_ref()?["auto_compact_token_limit"].as_u64());
            Some(
                declared
                    .filter(|&limit| limit > 0 && limit < effective)
                    .unwrap_or_else(|| portion(effective, 90)),
            )
        } else {
            compact.map(|limit| limit.min(native))
        };
    }
    if let Some(n) = compact.filter(|n| *n > 0) {
        args.extend(["-c".into(), format!("model_auto_compact_token_limit={n}")]);
    }
    if !needs_catalog(row) {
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
    // Codex clamps the launch override to this maximum, including for aliases.
    if let Some((n, percent)) = capacity {
        entry["context_window"] = n.into();
        entry["max_context_window"] = n.into();
        entry["effective_context_window_percent"] = percent.into();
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
    fn input_limit_bounds_effective_context_exactly_once() -> Result<()> {
        // The first row reproduces Gravity's Sol catalog. The same rules apply to aliases.
        for (total, input, raw, percent) in [
            (1_050_000, 922_000, 922_000, 100),
            (512_000, 480_000, 480_000, 100),
            (32_000, 30_399, 30_399, 100),
            (32_000, 30_400, 32_000, 95),
            (32_000, 31_500, 32_000, 95),
            (32_000, 64_000, 32_000, 95),
            (2_000_000, 0, 2_000_000, 95),
            (0, 128_000, 128_000, 100),
        ] {
            let (args, entry) = profile(
                json!({"context_window":total,"max_input_tokens":input}),
                Some(json!({"max_context_window":272000,"effective_context_window_percent":95})),
            )?;
            assert_eq!(entry["context_window"], raw);
            assert_eq!(entry["max_context_window"], raw);
            assert_eq!(entry["effective_context_window_percent"], percent);
            assert_eq!(&args[..2], ["-c", &format!("model_context_window={raw}")]);
            assert!(!args
                .iter()
                .any(|a| a.starts_with("model_auto_compact_token_limit=")));
        }
        Ok(())
    }

    #[test]
    fn compact_threshold_respects_the_selected_budget() -> Result<()> {
        for (advertised, expected) in [(700_000, 700_000), (922_000, 829_800), (1_100_000, 829_800)]
        {
            let (args, _) = profile(
                json!({"context_length":1050000,"max_input_tokens":922000,"auto_compact_token_limit":advertised}),
                None,
            )?;
            assert!(args.contains(&format!("model_auto_compact_token_limit={expected}")));
        }
        // An earlier model-specific effective boundary needs headroom too.
        let template = json!({"effective_context_window_percent":80});
        let (args, entry) = profile(
            json!({"context_length":100000,"max_input_tokens":90000}),
            Some(template.clone()),
        )?;
        assert_eq!(entry["effective_context_window_percent"], 80);
        assert!(args.contains(&"model_auto_compact_token_limit=72000".into()));
        let (args, entry) = profile(
            json!({"context_window":100000,"effective_context_window_percent":90,"auto_compact_token_limit":75000}),
            Some(template),
        )?;
        assert_eq!(entry["effective_context_window_percent"], 90);
        assert!(args.contains(&"model_auto_compact_token_limit=75000".into()));
        Ok(())
    }

    #[test]
    fn incomplete_metadata_leaves_native_settings_alone() -> Result<()> {
        let (args, entry) = profile(
            json!({"context_window":0,"max_input_tokens":-1,
            "auto_compact_token_limit":0,"effective_context_window_percent":101}),
            None,
        )?;
        assert!(args.is_empty() && entry.is_null());
        let (args, entry) = profile(json!({"auto_compact_token_limit":50000}), None)?;
        assert!(entry.is_null());
        assert_eq!(args, ["-c", "model_auto_compact_token_limit=50000"]);
        let (args, entry) = profile(
            json!({"supports_search_tool":false}),
            Some(json!({"context_window":64000,"effective_context_window_percent":92})),
        )?;
        assert_eq!(entry["context_window"], 64000);
        assert_eq!(entry["effective_context_window_percent"], 92);
        assert!(!args.iter().any(|a| a.starts_with("model_context_window=")));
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
