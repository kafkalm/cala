use super::{Agent, TaskProject};
use anyhow::{Context, Result};
use serde_json::json;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::Path;

fn contains_root(project: &Value, root: &Path) -> bool {
    project["roots"].as_array().is_some_and(|roots| {
        roots.iter().filter_map(|r| r["path"].as_str()).any(|path| {
            // Cala resolves symlinks on import. Codex can retain the path the user opened.
            Path::new(path) == root || std::fs::canonicalize(path).is_ok_and(|p| p == root)
        })
    })
}

impl Agent {
    pub(super) async fn codex_project_id(&mut self, project: &TaskProject) -> Result<String> {
        let root = Path::new(&project.root);
        let mut cursor = None::<String>;
        loop {
            let page = self
                .request("project/list", json!({"cursor":cursor}))
                .await?;
            let projects = page["data"].as_array().context("Missing Codex projects")?;
            if let Some(found) = projects.iter().find(|p| contains_root(p, root)) {
                return Ok(found["id"]
                    .as_str()
                    .context("Missing Codex project ID")?
                    .into());
            }
            cursor = page["nextCursor"].as_str().map(str::to_owned);
            if cursor.is_none() {
                break;
            }
        }
        // Concurrent tasks can both see an empty list. Let Codex deduplicate creation.
        let key = format!("cala:{:x}", Sha256::digest(project.root.as_bytes()));
        let created = self
            .request(
                "project/create",
                json!({
                    "name":project.name, "roots":[{"path":project.root}], "idempotencyKey":key
                }),
            )
            .await?;
        Ok(created["project"]["id"]
            .as_str()
            .context("Missing Codex project ID")?
            .into())
    }

    pub(super) async fn label_codex_task(
        &mut self,
        project: &TaskProject,
        thread: &Value,
        resume: bool,
    ) {
        // A resumed thread may predate project support. Respect moves and renames in Codex.
        if resume && thread.get("projectId").is_some_and(Value::is_null) {
            if let Ok(id) = self.codex_project_id(project).await {
                let _ = self
                    .request(
                        "thread/metadata/update",
                        json!({
                            "threadId":self.thread, "projectId":id
                        }),
                    )
                    .await;
            }
        }
        if thread["name"].is_null() {
            let _ = self
                .request(
                    "thread/name/set",
                    json!({
                        "threadId":self.thread, "name":project.title
                    }),
                )
                .await;
        }
    }
}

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
    if super::interaction::is_approval(method) {
        anyhow::ensure!(
            super::interaction::actions(method, params)
                .iter()
                .any(|(_, value)| value == response),
            "Decision was not offered for this request"
        );
    } else {
        let object = response.as_object().context("Response must be an object")?;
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
    fn approvals_preserve_offered_scopes_and_reject_invented_payloads() {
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
        .is_ok());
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
