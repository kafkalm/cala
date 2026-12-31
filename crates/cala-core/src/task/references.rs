use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_REFERENCES: usize = 8;
pub const MAX_TEXT_CHARS: usize = 48_000;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MessageReference {
    pub source_task_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_topic_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_host_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_event_id: Option<i64>,
    #[serde(default)]
    pub source_title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_topic_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_role: Option<String>,
    #[serde(default)]
    pub excerpt: bool,
    pub text: String,
}

pub fn validate(refs: &[MessageReference]) -> Result<()> {
    ensure!(
        refs.len() <= MAX_REFERENCES,
        "Up to eight quoted references per message"
    );
    for item in refs {
        ensure!(
            !item.source_task_id.trim().is_empty(),
            "Quoted reference requires source_task_id"
        );
        ensure!(
            !item.text.trim().is_empty(),
            "Quoted reference cannot be empty"
        );
        ensure!(
            item.text.chars().count() <= MAX_TEXT_CHARS,
            "Quoted reference exceeds length limit"
        );
    }
    Ok(())
}

fn escape_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace(['\r', '\n'], " ")
}

/// Prepend structured quoted messages before the user's own prompt when
/// delivering to an Agent runtime. Same-host references include a concise
/// hint so the Agent can inspect surrounding history or changes on demand.
pub fn format_for_agent(
    refs: &[MessageReference],
    prompt: &str,
    is_local: impl Fn(&str) -> bool,
) -> String {
    if refs.is_empty() {
        return prompt.to_owned();
    }
    let mut blocks = Vec::with_capacity(refs.len());
    for item in refs {
        let local = is_local(&item.source_task_id);
        let mut attrs = Vec::new();
        if !item.source_title.trim().is_empty() {
            attrs.push(format!(
                "source_title=\"{}\"",
                escape_attr(item.source_title.trim())
            ));
        }
        if let Some(role) = item.source_role.as_deref().filter(|r| !r.trim().is_empty()) {
            attrs.push(format!("role=\"{}\"", escape_attr(role.trim())));
        }
        if local {
            attrs.push(format!(
                "source_task_id=\"{}\"",
                escape_attr(item.source_task_id.trim())
            ));
            if let Some(event_id) = item.source_event_id {
                attrs.push(format!("source_event_id=\"{event_id}\""));
            }
        }
        let open = if attrs.is_empty() {
            "<quoted_message>".to_owned()
        } else {
            format!("<quoted_message {}>", attrs.join(" "))
        };
        let mut block = format!("{open}\n{}\n</quoted_message>", item.text.trim_end());
        if local {
            let read_cmd = match item.source_event_id {
                Some(ev) if ev > 0 => format!(
                    "cala task read {} --before {}",
                    item.source_task_id.trim(),
                    ev + 1
                ),
                _ => format!("cala task read {} --last", item.source_task_id.trim()),
            };
            block.push_str(&format!(
                "\n(Quoted from another session on this host. Run `{read_cmd}` or `cala task changes {}` only if you need surrounding context or workspace changes.)",
                item.source_task_id.trim()
            ));
        }
        blocks.push(block);
    }
    let joined = blocks.join("\n\n");
    if prompt.trim().is_empty() {
        joined
    } else {
        format!("{joined}\n\n{prompt}")
    }
}

/// Format stored event payload references + user prompt for handoff / CLI history reads.
pub fn format_for_history(payload: &Value, prompt: &str) -> String {
    let refs = parse_payload(payload);
    if refs.is_empty() {
        return prompt.to_owned();
    }
    let mut parts = Vec::with_capacity(refs.len());
    for item in refs {
        let heading = if item.source_title.trim().is_empty() {
            "Quoted message".to_owned()
        } else {
            format!("Quoted from \"{}\"", item.source_title.trim())
        };
        parts.push(format!("[{heading}]\n{}", item.text.trim_end()));
    }
    let joined = parts.join("\n\n");
    if prompt.trim().is_empty() {
        joined
    } else {
        format!("{joined}\n\n{prompt}")
    }
}

pub fn parse_payload(payload: &Value) -> Vec<MessageReference> {
    payload
        .get("references")
        .and_then(|v| serde_json::from_value::<Vec<MessageReference>>(v.clone()).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample(task: &str, event: Option<i64>) -> MessageReference {
        MessageReference {
            source_task_id: task.into(),
            source_topic_id: Some("topic-1".into()),
            source_host_id: None,
            source_event_id: event,
            source_title: "OAuth 排查".into(),
            source_topic_title: Some("OAuth 排查".into()),
            source_role: Some("assistant".into()),
            excerpt: true,
            text: "1. Token 刷新竞态".into(),
        }
    }

    #[test]
    fn local_reference_includes_cli_backread_hint() {
        let formatted = format_for_agent(&[sample("task-a", Some(42))], "帮我修一下", |id| {
            id == "task-a"
        });
        assert!(formatted.contains("source_task_id=\"task-a\""));
        assert!(formatted.contains("source_event_id=\"42\""));
        assert!(formatted.contains("cala task read task-a --before 43"));
        assert!(formatted.contains("cala task changes task-a"));
        assert!(formatted.ends_with("\n\n帮我修一下"));
    }

    #[test]
    fn remote_reference_omits_local_task_id_and_cli_hint() {
        let formatted = format_for_agent(&[sample("remote-task", Some(42))], "", |_| false);
        assert!(formatted.contains("source_title=\"OAuth 排查\""));
        assert!(!formatted.contains("source_task_id"));
        assert!(!formatted.contains("cala task read"));
        assert!(formatted.contains("1. Token 刷新竞态"));
    }

    #[test]
    fn validate_enforces_limits_and_required_fields() {
        assert!(validate(&[sample("t1", None)]).is_ok());
        assert!(validate(&vec![sample("t1", None); MAX_REFERENCES + 1]).is_err());
        let mut empty = sample("t1", None);
        empty.text = "   ".into();
        assert!(validate(&[empty]).is_err());
    }

    #[test]
    fn history_formatting_reads_references_from_event_payload() {
        let payload = json!({
            "prompt": "按这个修",
            "references": [sample("t1", Some(10))]
        });
        let text = format_for_history(&payload, "按这个修");
        assert!(text.contains("[Quoted from \"OAuth 排查\"]"));
        assert!(text.contains("1. Token 刷新竞态"));
        assert!(text.ends_with("按这个修"));
    }

    #[test]
    fn db_claim_records_clean_prompt_and_injects_agent_context() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = crate::sqlite::Db::open(&dir.path().join("db"), dir.path())?;
        let topic = db.topics().topic("inspiration", "OAuth 排查")?;
        let source = db
            .tasks()
            .task(&topic.id, "排查日志", "检查登录态", "ask_for_approval")?;
        let target = db
            .tasks()
            .task(&topic.id, "修复竞态", "准备修复", "ask_for_approval")?;
        let local_ref = sample(&source.id, Some(7));
        let (_, agent_prompt, _, _) = db.tasks().claim_with_references(
            &target.id,
            Some("先修第 1 项"),
            false,
            std::slice::from_ref(&local_ref),
            Some("local-reply"),
        )?;
        assert!(agent_prompt.contains(&format!("cala task read {} --before 8", source.id)));
        assert!(agent_prompt.contains("1. Token 刷新竞态"));
        assert!(agent_prompt.contains("先修第 1 项"));

        // Verify stored started event keeps clean prompt + structured references.
        let payload: String = db.0.lock().unwrap().query_row(
            "SELECT payload FROM events WHERE task_id=? AND kind='started' ORDER BY id DESC LIMIT 1",
            [&target.id],
            |r| r.get(0),
        )?;
        let parsed: Value = serde_json::from_str(&payload)?;
        assert_eq!(parsed["prompt"], "先修第 1 项");
        assert_eq!(parsed["operation_id"], "local-reply");
        assert_eq!(parse_payload(&parsed), vec![local_ref]);

        // Verify handoff / side context includes quoted text.
        let history = db.side_context(&target.id)?;
        assert!(history.iter().any(|item| item["text"]
            .as_str()
            .unwrap_or("")
            .contains("1. Token 刷新竞态")));
        Ok(())
    }
}
