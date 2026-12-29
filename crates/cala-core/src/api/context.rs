//! On-demand attribution of the last measured window. Only counts and skill names leave Core.
use super::*;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufRead, BufReader},
};

pub(super) async fn breakdown(
    State(app): State<Arc<App>>,
    super::collaboration::TaskPath(id): super::collaboration::TaskPath,
) -> ApiResult {
    let session = app.db.tasks().get_task(&id)?.session;
    let Some(thread) = session.native_session_id else {
        return Ok(Json(Value::Null));
    };
    let task = id.clone();
    let metrics = report(app.clone(), move |db| db.task_metrics(&task)).await?;
    let Some(used) = metrics["session"]["context_usage"]["used_tokens"]
        .as_u64()
        .filter(|n| *n > 0)
    else {
        return Ok(Json(Value::Null));
    };
    let parts = match session.agent.as_str() {
        "codex" => {
            let home = crate::subscriptions::chatgpt::home(&app, &session.account)
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("CODEX_HOME").map(PathBuf::from))
                .or_else(|| std::env::home_dir().map(|p| p.join(".codex")));
            let Some(home) = home else {
                return Ok(Json(Value::Null));
            };
            tokio::task::spawn_blocking(move || codex(home, &thread, used))
                .await
                .map_err(anyhow::Error::from)??
        }
        "claude" => {
            let report = crate::commands::command(&app, &id, Action::ContextUsage)
                .await
                .unwrap_or(Value::Null);
            claude(&report)
        }
        _ => Parts::default(),
    };
    let mut result = parts.finish(used);
    if !result.is_null() {
        // The session meter may have been polled several seconds before this request.
        let usage = &metrics["session"]["context_usage"];
        result["limit_tokens"] = usage["limit_tokens"].clone();
        result["remaining_percent"] = usage["remaining_percent"].clone();
    }
    Ok(Json(result))
}

#[derive(Default)]
struct Listing {
    tokens: u64,
    occurrences: u64,
}

#[derive(Default)]
struct Parts {
    counts: BTreeMap<&'static str, u64>,
    skills: BTreeMap<String, u64>,
    listings: BTreeMap<String, Listing>,
    catalogs: u64,
    catalog_tokens: u64,
}

impl Parts {
    fn add(&mut self, kind: &'static str, n: u64) {
        if n > 0 {
            *self.counts.entry(kind).or_default() += n;
        }
    }
    fn finish(mut self, used: u64) -> Value {
        let sum: u64 = self.counts.values().sum();
        if sum == 0 {
            return Value::Null;
        }
        // Never inflate visible text to account for images, hidden reasoning or missing data.
        self.add("other", used.saturating_sub(sum));
        // Round cumulative boundaries so rows always add up, including the Skills detail.
        let mut counts: Vec<_> = self.counts.into_iter().collect();
        counts.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
        let mut offset = 0u64;
        let mut scale = |n: u64| {
            let before = offset * used / sum.max(used);
            offset += n;
            offset * used / sum.max(used) - before
        };
        let mut rows = Vec::new();
        let mut skills = Vec::new();
        let mut catalog_tokens = 0;
        for (kind, n) in counts {
            let tokens = if kind == "skills" && (self.catalogs > 0 || !self.skills.is_empty()) {
                catalog_tokens = scale(self.catalog_tokens);
                let mut total = catalog_tokens;
                for (name, &n) in &self.skills {
                    let tokens = scale(n);
                    skills.push(json!({"name":name,"tokens":tokens}));
                    total += tokens;
                }
                total
            } else {
                scale(n)
            };
            if tokens > 0 {
                rows.push(json!({"kind":kind,"tokens":tokens}));
            }
        }
        // The directory also contains shared instructions, roots and markup. Keep
        // those tokens out of individual entries, even after rounding.
        let listed: u64 = self.listings.values().map(|entry| entry.tokens).sum();
        let budget = self.catalog_tokens.max(listed);
        let mut entries = Vec::new();
        let mut subtotal = 0;
        let mut assigned = 0;
        for (name, listing) in self.listings {
            subtotal += listing.tokens;
            let next = subtotal * catalog_tokens / budget;
            entries.push(
                json!({"name":name,"occurrences":listing.occurrences,"tokens":next-assigned}),
            );
            assigned = next;
        }
        json!({
            "used_tokens":used, "parts":rows, "catalogs":self.catalogs,
            "catalog_tokens":catalog_tokens, "catalog_entries":entries, "skills":skills
        })
    }
}

fn claude(report: &Value) -> Parts {
    let mut parts = Parts::default();
    for row in report["categories"].as_array().into_iter().flatten() {
        let key = row["name"]
            .as_str()
            .or_else(|| row["id"].as_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .replace(' ', "_");
        let kind = match key.as_str() {
            "system_prompt" => "system",
            "system_tools" | "mcp_tools" | "mcp_instructions" => "tools",
            "memory_files" => "memory",
            "custom_agents" => "instructions",
            "skills" => "skills",
            "messages" => "messages",
            _ => continue,
        };
        parts.add(kind, row["tokens"].as_u64().unwrap_or(0));
    }
    parts
}

fn codex(home: PathBuf, thread: &str, used: u64) -> Result<Parts> {
    let db = home.join("state_5.sqlite");
    if !db.is_file() {
        return Ok(Parts::default());
    }
    let path: Option<String> = {
        let connection =
            rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        connection.query_row(
            "SELECT (SELECT rollout_path FROM threads WHERE id=?)",
            [thread],
            |row| row.get(0),
        )?
    };
    let Some(path) = path else {
        return Ok(Parts::default());
    };
    let Ok(file) = File::open(path) else {
        return Ok(Parts::default());
    };
    rollout(BufReader::new(file), thread, used)
}

fn rollout(reader: impl BufRead, thread: &str, used: u64) -> Result<Parts> {
    let mut items = Vec::new();
    let mut base = String::new();
    let mut end = None;
    let mut recorded = false;
    for line in reader.lines() {
        let line = line?;
        if !line.contains("\"response_item\"")
            && !line.contains("\"token_usage_record\"")
            && !line.contains("\"session_meta\"")
            && !line.contains("\"compacted\"")
            && !line.contains("\"token_count\"")
        {
            continue;
        }
        let Ok(mut row) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let mut p = row["payload"].take();
        match row["type"].as_str() {
            Some("session_meta") => {
                if p["id"] != thread {
                    return Ok(Parts::default());
                }
                base = p["base_instructions"]["text"]
                    .as_str()
                    .unwrap_or("")
                    .to_owned();
            }
            Some("compacted") => {
                // A compacted conversation replaces everything before the boundary.
                items.clear();
                end = None;
                if let Value::Array(history) = p["replacement_history"].take() {
                    items = history
                }
            }
            Some("response_item") => items.push(p),
            Some("token_usage_record") => {
                recorded = true;
                if p["usage"]["total_tokens"] == used {
                    end = Some(items.len())
                }
            }
            Some("event_msg")
                if !recorded
                    && p["type"] == "token_count"
                    && p["info"]["last_token_usage"]["total_tokens"] == used =>
            {
                end = Some(items.len())
            }
            _ => {}
        }
    }
    let Some(end) = end else {
        return Ok(Parts::default());
    };
    let mut parts = Parts::default();
    let mut base_seen = false;
    for item in &items[..end] {
        match item["type"].as_str() {
            Some("additional_tools" | "tool_search_output") => {
                if let Some(tools) = item["tools"].as_array().filter(|tools| !tools.is_empty()) {
                    parts.add("tools", tokens(&serde_json::to_string(tools)?));
                }
            }
            Some("tool_search_call") => parts.add("calls", tokens(&item["arguments"].to_string())),
            Some("message") => {
                let role = item["role"].as_str().unwrap_or("");
                for text in item["content"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v["text"].as_str())
                {
                    if matches!(role, "system" | "developer") && text == base {
                        base_seen = true;
                        parts.add("system", tokens(text));
                    } else {
                        parts.message(role, text);
                    }
                }
            }
            Some("function_call" | "custom_tool_call") => {
                if let Some(s) = item["arguments"]
                    .as_str()
                    .or_else(|| item["input"].as_str())
                {
                    parts.add("calls", tokens(s))
                }
            }
            Some("function_call_output" | "custom_tool_call_output") => {
                let output = &item["output"];
                if let Some(text) = output.as_str() {
                    parts.add("results", tokens(text))
                }
                for text in output
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v["text"].as_str())
                {
                    parts.add("results", tokens(text));
                }
            }
            _ => {}
        }
    }
    if !base_seen && !base.is_empty() {
        parts.add("system", tokens(&base))
    }
    Ok(parts)
}

fn tokens(text: &str) -> u64 {
    bpe_openai::o200k_base().count(text) as u64
}

impl Parts {
    fn message(&mut self, role: &str, text: &str) {
        let n = tokens(text);
        let body = text.trim_start();
        let kind = match role {
            "developer" | "system" if body.starts_with("<skills_instructions>") => {
                self.catalogs += 1;
                self.catalog_tokens += n;
                for line in body.split_inclusive('\n') {
                    // Split on ": " so plugin-qualified names retain their namespace.
                    let Some((name, description)) =
                        line.strip_prefix("- ").and_then(|s| s.split_once(": "))
                    else {
                        continue;
                    };
                    if description.contains("(file: ")
                        && description.trim_end().ends_with("SKILL.md)")
                    {
                        let listing = self.listings.entry(name.to_owned()).or_default();
                        listing.tokens += tokens(line);
                        listing.occurrences += 1;
                    }
                }
                "skills"
            }
            "user" | "developer" if body.starts_with("<skill>") => {
                if let Some((name, _)) = body
                    .split_once("<name>")
                    .and_then(|(_, s)| s.split_once("</name>"))
                {
                    *self.skills.entry(name.to_owned()).or_default() += n;
                } else {
                    self.add("messages", n);
                    return;
                }
                "skills"
            }
            "user" if body.starts_with("# AGENTS.md") => "instructions",
            "developer"
                if body.starts_with("## Memory") || body.contains("MEMORY_SUMMARY ENDS") =>
            {
                "memory"
            }
            "user" if body.starts_with("<environment_context>") => "developer",
            "developer" => "developer",
            "system" => "system",
            _ => "messages",
        };
        self.add(kind, n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(rows: Vec<Value>, used: u64) -> Parts {
        let data = rows
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        rollout(data.as_bytes(), "thread", used).unwrap()
    }

    #[test]
    fn discovered_tools_enter_the_next_request_and_leave_on_compaction() {
        let tools = json!([{"type":"namespace","name":"issues","tools":[{"name":"list"}]}]);
        let rows = vec![
            json!({"type":"response_item","payload":{"type":"tool_search_call","arguments":{"query":"issues"}}}),
            json!({"type":"token_usage_record","payload":{"usage":{"total_tokens":100}}}),
            json!({"type":"response_item","payload":{"type":"tool_search_output","tools":tools}}),
            json!({"type":"token_usage_record","payload":{"usage":{"total_tokens":200}}}),
            json!({"type":"compacted","payload":{"replacement_history":[]}}),
            json!({"type":"token_usage_record","payload":{"usage":{"total_tokens":50}}}),
        ];
        let first = sample(rows[..4].to_vec(), 100);
        assert!(first.counts["calls"] > 0);
        assert!(!first.counts.contains_key("tools"));
        assert_eq!(
            sample(rows[..4].to_vec(), 200).counts["tools"],
            tokens(&tools.to_string())
        );
        assert!(!sample(rows, 50).counts.contains_key("tools"));
    }

    #[test]
    fn compacted_window_uses_retained_items_up_to_the_measurement() {
        let catalog = "<skills_instructions>one</skills_instructions>";
        let skill = "<skill><name>one</name>body</skill>";
        let rows = vec![
            json!({"type":"session_meta","payload":{"id":"thread","base_instructions":{"text":"base"}}}),
            json!({"type":"response_item","payload":{"type":"message","role":"developer","content":[{"text":catalog}]}}),
            json!({"type":"token_usage_record","payload":{"usage":{"total_tokens":400}}}),
            json!({"type":"compacted","payload":{"replacement_history":[
              {"type":"message","role":"developer","content":[{"text":"base"},{"text":catalog},{"text":"## Memory\nnotes"}]},
              {"type":"message","role":"user","content":[{"text":skill},{"text":"# AGENTS.md instructions"}]}
            ]}}),
            json!({"type":"response_item","payload":{"type":"function_call_output","output":[{"text":"result"}]}}),
            json!({"type":"token_usage_record","payload":{"usage":{"total_tokens":200}}}),
            json!({"type":"response_item","payload":{"type":"custom_tool_call","input":"after"}}),
        ];
        assert!(sample(rows.clone(), 400).finish(400).is_null());
        let p = sample(rows, 200);
        assert_eq!(p.counts["system"], tokens("base"));
        assert_eq!(p.counts["results"], tokens("result"));
        assert_eq!(p.counts["skills"], tokens(catalog) + tokens(skill));
        assert_eq!(p.counts["memory"], tokens("## Memory\nnotes"));
        assert!(!p.counts.contains_key("calls"));
        let output = p.finish(200);
        assert_eq!(output["catalogs"], 1);
        assert_eq!(output["skills"][0]["name"], "one");
        assert_eq!(
            output["parts"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v["tokens"].as_u64().unwrap())
                .sum::<u64>(),
            200
        );
    }

    #[test]
    fn skill_listings_track_shared_cost_duplicates_and_updates_separately_from_bodies() {
        let entry = "- plugin:search: Search docs (file: r0/search/SKILL.md)\n";
        let alias = "- plugin:search: (file: r1/search/SKILL.md)\n";
        let added = "- new: (file: r0/new/SKILL.md)\n";
        let mut p = Parts::default();
        for lines in [format!("{entry}{alias}"), format!("{entry}{added}")] {
            p.message(
                "developer",
                &format!("<skills_instructions>\n- r0: /skills\n{lines}</skills_instructions>"),
            );
        }
        let body = "<skill><name>plugin:search</name>content</skill>";
        p.message("user", body);
        let output = p.finish(10_000);
        let catalog = output["catalog_tokens"].as_u64().unwrap();
        let search = 2 * tokens(entry) + tokens(alias);
        assert_eq!(output["catalogs"], 2);
        assert_eq!(
            output["catalog_entries"],
            json!([
                {"name":"new","occurrences":1,"tokens":tokens(added)},
                {"name":"plugin:search","occurrences":3,"tokens":search}
            ])
        );
        assert!(catalog > search + tokens(added));
        assert_eq!(
            output["skills"],
            json!([{"name":"plugin:search","tokens":tokens(body)}])
        );
        assert!(!output.to_string().contains("SKILL.md"));
    }

    #[test]
    fn skill_updates_and_loaded_bodies_reconcile_even_when_estimates_run_high() {
        let mut p = Parts::default();
        p.message(
            "developer",
            "<skills_instructions>\n- a: (file: r0/a/SKILL.md)\n</skills_instructions>",
        );
        p.message(
            "developer",
            "<skills_instructions>\n- b: (file: r0/b/SKILL.md)\n</skills_instructions>",
        );
        p.message("user", "<skill><name>a</name>body</skill>");
        let output = p.finish(12);
        assert_eq!(output["parts"], json!([{"kind":"skills","tokens":12}]));
        let entries = output["catalog_entries"].as_array().unwrap();
        assert_eq!(entries.len(), 2);
        let listed: u64 = entries
            .iter()
            .map(|row| row["tokens"].as_u64().unwrap())
            .sum();
        assert!(listed > 0 && listed <= output["catalog_tokens"].as_u64().unwrap());
        assert_eq!(output["catalogs"], 2);
        assert_eq!(
            output["catalog_tokens"].as_u64().unwrap()
                + output["skills"][0]["tokens"].as_u64().unwrap(),
            12
        );
    }

    #[test]
    fn claude_excludes_unused_capacity_and_preserves_unknown_costs() {
        let p = claude(&json!({"categories":[
            {"name":"System prompt","tokens":80},{"name":"Skills","tokens":15},
            {"name":"Autocompact buffer","tokens":4000},{"name":"Free space","tokens":100000}
        ]}));
        assert_eq!(
            p.finish(100)["parts"],
            json!([
                {"kind":"system","tokens":80},{"kind":"skills","tokens":15},{"kind":"other","tokens":5}
            ])
        );
        assert!(claude(&Value::Null).finish(100).is_null());
    }
}
