//! Client-facing request projection. IDs are scoped to an immutable request.
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Map, Value};

fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn questions<'a>(method: &str, p: &'a Value) -> &'a [Value] {
    list(if method == "claude/question" {
        &p["input"]["questions"]
    } else {
        &p["questions"]
    })
}
pub fn secret(method: &str, p: &Value) -> bool {
    questions(method, p).iter().any(|q| q["isSecret"] == true)
}
fn actions(method: &str, p: &Value) -> Vec<(Value, Value)> {
    let mut items = Vec::new();
    let mut push = |label: &str, id: &str, response: Value| {
        items.push((json!({"label":label,"id":id}), response))
    };
    match method {
        "acp/requestApproval" => {
            for o in list(&p["options"]) {
                if matches!(o["kind"].as_str(), Some("allow_once" | "reject_once")) {
                    if let (Some(id), Some(label)) = (o["optionId"].as_str(), o["name"].as_str()) {
                        push(label, &format!("option:{id}"), json!({"option_id":id}));
                    }
                }
            }
            push("Cancel", "cancel", json!({"cancelled":true}));
        }
        "item/permissions/requestApproval" => {
            push(
                "Allow for this turn",
                "accept",
                json!({"scope":"turn","permissions":p["permissions"]}),
            );
            push(
                "Decline",
                "decline",
                json!({"scope":"turn","permissions":{}}),
            );
        }
        _ => {
            for (id, label) in [
                ("accept", "Allow once"),
                ("decline", "Decline"),
                ("cancel", "Cancel"),
            ] {
                if p["availableDecisions"]
                    .as_array()
                    .is_none_or(|v| v.contains(&json!(id)))
                {
                    push(label, id, json!({"decision":id}));
                }
            }
        }
    }
    items
}
pub fn view(method: &str, p: &Value) -> Value {
    if method.ends_with("requestApproval") {
        let actions = actions(method, p)
            .into_iter()
            .map(|(a, _)| a)
            .collect::<Vec<_>>();
        return json!({"kind":"approval","detail":p,"actions":actions});
    }
    let items=questions(method,p).iter().enumerate().map(|(i,q)| {
        let options=list(&q["options"]).iter().enumerate().map(|(j,o)|{
            json!({"id":format!("o{j}"),"label":o["label"],"description":o["description"],"preview":o["preview"]})
        }).collect::<Vec<_>>();
        json!({"id":format!("q{i}"),"text":q["question"],"header":q["header"],
            "mode":if options.is_empty(){"text"}else if q["multiSelect"]==true{"multiple"}else{"single"},
            "allow_text":options.is_empty() || method=="claude/question" || q["isOther"]==true,
            "secret":q["isSecret"]==true,"options":options})
    }).collect::<Vec<_>>();
    json!({"kind":"question","questions":items,"blocking":p["isBlocking"]!=false})
}
/// Convert the public reply to the existing validated adapter input.
pub fn decode(method: &str, p: &Value, reply: &Value) -> Result<Value> {
    let kind = reply.get("kind").context("Missing response kind")?;
    let form = view(method, p);
    ensure!(kind == &form["kind"], "Incorrect response kind");
    if kind == "approval" {
        return actions(method, p)
            .into_iter()
            .find(|(a, _)| a["id"] == reply["action_id"])
            .map(|(_, v)| v)
            .context("Unknown approval action");
    }
    let answers = reply["answers"]
        .as_array()
        .context("Expected answers array")?;
    let qs = list(&form["questions"]);
    ensure!(
        !qs.is_empty() && qs.len() == answers.len(),
        "Answer every question exactly once"
    );
    let mut result = Map::new();
    for ((native, q), i) in questions(method, p).iter().zip(qs).zip(0..) {
        let a = answers
            .iter()
            .find(|a| a["question_id"] == q["id"])
            .context("Missing question")?;
        let mut values = Vec::new();
        let mut seen = std::collections::HashSet::new();
        if let Some(ids) = a.get("option_ids") {
            for choice in ids.as_array().context("Expected option IDs")? {
                ensure!(
                    seen.insert(choice.as_str().context("Invalid option ID")?),
                    "Duplicate option"
                );
                let option = list(&q["options"])
                    .iter()
                    .find(|o| o["id"] == *choice)
                    .context("Unknown option")?;
                values.push(option["label"].as_str().context("Invalid option label")?);
            }
        }
        if let Some(text) = a.get("text") {
            let text = text.as_str().context("Expected answer text")?;
            ensure!(
                q["allow_text"] == true && !text.trim().is_empty(),
                "Unexpected or empty answer text"
            );
            values.push(text);
        }
        ensure!(
            !values.is_empty() && (q["mode"] == "multiple" || values.len() == 1),
            "Invalid answer count for question {}",
            i + 1
        );
        let (key, value) = if method == "claude/question" {
            (
                &native["question"],
                if q["mode"] == "multiple" {
                    json!(values)
                } else {
                    json!(values[0])
                },
            )
        } else {
            (&native["id"], json!({"answers":values}))
        };
        if result
            .insert(key.as_str().context("Missing question key")?.into(), value)
            .is_some()
        {
            bail!("Duplicate provider question key")
        }
    }
    Ok(json!({"answers":result}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn claude_ids_roundtrip_multiple_labels_without_splitting_punctuation() {
        let p = json!({"input":{"questions":[{"question":"Channels?","multiSelect":true,"options":[{"label":"X, formerly Twitter","description":"Public"},{"label":"Mail"}]}]}});
        let answer = json!({"kind":"question","answers":[{"question_id":"q0","option_ids":["o0","o1"],"text":"Other"}]});
        let decoded = decode("claude/question", &p, &answer).unwrap();
        let wire = crate::agents::response("claude/question", &p, &decoded).unwrap();
        assert_eq!(
            wire["updatedInput"]["answers"]["Channels?"],
            json!(["X, formerly Twitter", "Mail", "Other"])
        );
    }
    #[test]
    fn codex_private_and_closed_choices_survive_projection() {
        let p = json!({"isBlocking":false,"questions":[{"id":"k","isSecret":true,"options":[{"label":"A"}]}]});
        let form = view("item/tool/requestUserInput", &p);
        assert!(secret("item/tool/requestUserInput", &p));
        assert_eq!(form["blocking"], false);
        assert_eq!(form["questions"][0]["allow_text"], false);
        for answer in [
            json!({"text":"A"}),
            json!({"option_ids":["o3"]}),
            json!({"option_ids":["o0","o0"]}),
        ] {
            let mut answer = answer;
            answer["question_id"] = json!("q0");
            assert!(decode(
                "item/tool/requestUserInput",
                &p,
                &json!({"kind":"question","answers":[answer]})
            )
            .is_err());
        }
    }
}

pub(crate) fn supported(method: &str) -> bool {
    matches!(
        method,
        "item/commandExecution/requestApproval"
            | "item/fileChange/requestApproval"
            | "item/permissions/requestApproval"
            | "item/tool/requestUserInput"
            | "claude/requestApproval"
            | "claude/question"
            | "acp/requestApproval"
    )
}
