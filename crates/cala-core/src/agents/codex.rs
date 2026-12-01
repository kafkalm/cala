use anyhow::{Context, Result};
use serde_json::json;
use serde_json::Value;
pub(super) fn history_item(method: &str, p: &Value) -> Option<(&'static str, String)> {
    if method == "item/agentMessage/delta" {
        return Some(("assistant_delta", p["delta"].as_str()?.into()));
    }
    if method != "item/completed" {
        return None;
    }
    let item = &p["item"];
    match item["type"].as_str()? {
        "agentMessage"=>Some(("assistant",item["text"].as_str()?.into())),
        "commandExecution"=>Some(("tool",json!({"command":item["command"],"exit_code":item["exitCode"],"output":item["aggregatedOutput"]}).to_string())),
        "fileChange"=>Some(("tool",json!({"status":item["status"],"paths":item["changes"].as_array()?.iter().map(|c|&c["path"]).collect::<Vec<_>>()}).to_string())),
        "mcpToolCall"=>Some(("tool",json!({"tool":item["tool"],"status":item["status"],"text":item["result"]["content"].as_array().into_iter().flatten().filter_map(|c|c["text"].as_str()).collect::<Vec<_>>()}).to_string())),
        _=>None
    }
}
pub fn validate_response(method: &str, params: &Value, response: &Value) -> Result<()> {
    let object = response.as_object().context("Response must be an object")?;
    if method == "item/permissions/requestApproval" {
        anyhow::ensure!(
            object.len() == 2 && response["scope"] == "turn",
            "Permission grants must be turn-scoped"
        );
        let permissions = response["permissions"]
            .as_object()
            .context("Expected permissions object")?;
        anyhow::ensure!(
            permissions.is_empty() || response["permissions"] == params["permissions"],
            "Grant exactly the requested permissions, or an empty object to deny"
        );
    } else if method.ends_with("requestApproval") {
        anyhow::ensure!(
            object.len() == 1
                && matches!(
                    response["decision"].as_str(),
                    Some("accept" | "decline" | "cancel")
                ),
            "Use decision accept, decline, or cancel (single request only)"
        );
        if let Some(choices) = params["availableDecisions"].as_array() {
            anyhow::ensure!(
                choices.contains(&response["decision"]),
                "Decision was not offered by provider"
            );
        }
    } else {
        let answers = response["answers"]
            .as_object()
            .context("Expected answers object")?;
        let questions = params["questions"]
            .as_array()
            .context("Missing provider questions")?;
        anyhow::ensure!(
            object.len() == 1 && answers.len() == questions.len(),
            "Answer every question exactly once"
        );
        for question in questions {
            let id = question["id"].as_str().context("Question missing ID")?;
            let answer = answers.get(id).context("Missing question answer")?;
            let texts = answer["answers"]
                .as_array()
                .context("Expected answer strings")?;
            anyhow::ensure!(
                answer.as_object().is_some_and(|o| o.len() == 1)
                    && !texts.is_empty()
                    && texts
                        .iter()
                        .all(|v| v.as_str().is_some_and(|s| !s.trim().is_empty())),
                "Expected non-empty answer strings"
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn approvals_never_expand_scope_or_accept_arbitrary_payloads() {
        let params = json!({"permissions":{"network":{"enabled":true}}});
        let method = "item/permissions/requestApproval";
        assert!(
            validate_response(method, &params, &json!({"permissions":{},"scope":"turn"})).is_ok()
        );
        assert!(validate_response(
            method,
            &params,
            &json!({"permissions":params["permissions"],"scope":"turn"})
        )
        .is_ok());
        assert!(validate_response(
            method,
            &params,
            &json!({"permissions":params["permissions"],"scope":"session"})
        )
        .is_err());
        assert!(validate_response(
            method,
            &params,
            &json!({"permissions":{"fileSystem":{"write":["/"]}},"scope":"turn"})
        )
        .is_err());
        assert!(validate_response(
            "item/commandExecution/requestApproval",
            &json!({}),
            &json!({"decision":"acceptForSession"})
        )
        .is_err());
        assert!(validate_response(
            "item/commandExecution/requestApproval",
            &json!({"availableDecisions":["decline"]}),
            &json!({"decision":"accept"})
        )
        .is_err());
    }
}
