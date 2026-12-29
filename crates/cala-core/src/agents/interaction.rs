//! Client-facing request projection. IDs are scoped to an immutable request.
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Map, Value};

const MCP_ELICITATION: &str = "mcpServer/elicitation/request";

pub(super) fn is_approval(method: &str) -> bool {
    method.ends_with("requestApproval") || method == MCP_ELICITATION
}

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
fn codex_decisions(method: &str, p: &Value) -> Vec<Value> {
    if let Some(offered) = p["availableDecisions"].as_array() {
        return offered.clone();
    }
    // Older app-servers send proposals separately instead of an ordered decision list.
    let mut choices = vec![json!("accept")];
    if method == "item/fileChange/requestApproval" || p["networkApprovalContext"].is_object() {
        choices.push(json!("acceptForSession"));
    }
    if p["proposedExecpolicyAmendment"].is_array() {
        choices.push(json!({"acceptWithExecpolicyAmendment":{"execpolicy_amendment":p["proposedExecpolicyAmendment"]}}));
    }
    for rule in list(&p["proposedNetworkPolicyAmendments"]) {
        choices.push(json!({"applyNetworkPolicyAmendment":{"network_policy_amendment":rule}}));
    }
    choices.extend([json!("decline"), json!("cancel")]);
    choices
}

fn decision_label(decision: &Value) -> String {
    if let Some(name) = decision.as_str() {
        return match name {
            "accept" => "Allow once",
            "acceptForSession" => "Allow for session",
            "decline" => "Decline",
            "cancel" => "Cancel",
            other => other,
        }
        .into();
    }
    if let Some(prefix) =
        decision["acceptWithExecpolicyAmendment"]["execpolicy_amendment"].as_array()
    {
        let words = prefix
            .iter()
            .map(|word| word.as_str().unwrap_or_default())
            .collect::<Vec<_>>();
        return format!("Always allow · {}", words.join(" "));
    }
    let rule = &decision["applyNetworkPolicyAmendment"]["network_policy_amendment"];
    if let (Some(action), Some(host)) = (rule["action"].as_str(), rule["host"].as_str()) {
        return format!("Always {action} · {host}");
    }
    decision.to_string()
}

fn suggestion_label(update: &Value) -> String {
    let scope = match update["destination"].as_str() {
        Some("session") => "session",
        Some("localSettings") => "local project",
        Some("projectSettings") => "project",
        Some("userSettings") => "user settings",
        Some(other) => other,
        None => "settings",
    };
    if update["type"] == "addRules" && update["behavior"] == "allow" {
        let rules = list(&update["rules"])
            .iter()
            .map(|rule| {
                let tool = rule["toolName"].as_str().unwrap_or_default();
                match rule["ruleContent"].as_str() {
                    Some(pattern) => format!("{tool}({pattern})"),
                    None => tool.to_owned(),
                }
            })
            .collect::<Vec<_>>();
        let label = if scope == "session" {
            "Allow for session".to_owned()
        } else {
            format!("Always allow ({scope})")
        };
        return format!("{label} · {}", rules.join(", "));
    }
    if update["type"] == "addDirectories" {
        return format!("Allow directories ({scope}) · {}", update["directories"]);
    }
    if let Some(mode) = update["mode"].as_str() {
        return format!("Set mode ({scope}) · {mode}");
    }
    format!("Allow and apply · {update}")
}

pub(super) fn actions(method: &str, p: &Value) -> Vec<(Value, Value)> {
    let mut items = Vec::new();
    let mut push = |label: &str, id: &str, response: Value| {
        let mut action = json!({"label":label,"id":id});
        let decision = &response["decision"];
        if response.get("updatedPermissions").is_some()
            || decision.get("acceptWithExecpolicyAmendment").is_some()
        {
            action["effect"] = json!("allow");
        } else if let Some(rule) = decision.get("applyNetworkPolicyAmendment") {
            action["effect"] = rule["network_policy_amendment"]["action"].clone();
        }
        items.push((action, response))
    };
    match method {
        MCP_ELICITATION => {
            let persist = list(&p["_meta"]["persist"]);
            push(
                "Allow once",
                "accept",
                json!({"action":"accept","content":null}),
            );
            if persist.iter().any(|mode| mode == "session") {
                push(
                    "Allow for session",
                    "acceptForSession",
                    json!({"action":"accept","content":null,"_meta":{"persist":"session"}}),
                );
            }
            if persist.iter().any(|mode| mode == "always") {
                push(
                    "Always allow",
                    "allow_always",
                    json!({"action":"accept","content":null,"_meta":{"persist":"always"}}),
                );
            }
            push(
                "Decline",
                "decline",
                json!({"action":"decline","content":null}),
            );
            push(
                "Cancel",
                "cancel",
                json!({"action":"cancel","content":null,"_meta":{"codex_approval_cancellation_reason":"user"}}),
            );
        }
        "acp/requestApproval" => {
            for option in list(&p["options"]) {
                if let Some(id) = option["optionId"].as_str() {
                    push(
                        option["name"].as_str().unwrap_or(id),
                        &format!("option:{id}"),
                        json!({"option_id":id}),
                    );
                }
            }
            push("Cancel", "cancel", json!({"cancelled":true}));
        }
        "claude/requestApproval" => {
            push("Allow once", "accept", json!({"decision":"accept"}));
            for (index, update) in list(&p["permission_suggestions"]).iter().enumerate() {
                push(
                    &suggestion_label(update),
                    &format!("suggestion:{index}"),
                    json!({"decision":"accept","updatedPermissions":[update]}),
                );
            }
            push("Decline", "decline", json!({"decision":"decline"}));
            push("Cancel", "cancel", json!({"decision":"cancel"}));
        }
        "item/permissions/requestApproval" => {
            push(
                "Allow for this turn",
                "accept",
                json!({"scope":"turn","permissions":p["permissions"]}),
            );
            push(
                "Allow for session",
                "acceptForSession",
                json!({"scope":"session","permissions":p["permissions"]}),
            );
            push(
                "Decline",
                "decline",
                json!({"scope":"turn","permissions":{}}),
            );
        }
        _ => {
            for (index, decision) in codex_decisions(method, p).iter().enumerate() {
                let id = decision
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("decision:{index}"));
                push(&decision_label(decision), &id, json!({"decision":decision}));
            }
        }
    }
    items
}
pub fn view(method: &str, p: &Value) -> Value {
    if is_approval(method) {
        let actions = actions(method, p)
            .into_iter()
            .map(|(a, _)| a)
            .collect::<Vec<_>>();
        // Keep the app-server's turn metadata out of the user-facing approval.
        let detail;
        let p = if method == MCP_ELICITATION {
            let meta = &p["_meta"];
            detail = json!({"reason":p["message"],"serverName":p["serverName"],
                "tool_name":meta["tool_name"],"tool_params_display":meta["tool_params_display"]});
            &detail
        } else {
            p
        };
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
    if is_approval(method) {
        ensure!(kind == "approval", "Incorrect response kind");
        return actions(method, p)
            .into_iter()
            .find(|(a, _)| a["id"] == reply["action_id"])
            .map(|(_, v)| v)
            .context("Unknown approval action");
    }
    let form = view(method, p);
    let answers = validate_answers(&form, reply)?;
    let mut result = Map::new();
    for ((native, q), values) in questions(method, p)
        .iter()
        .zip(list(&form["questions"]))
        .zip(answers)
    {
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

pub(crate) fn validate_answers<'a>(form: &'a Value, reply: &'a Value) -> Result<Vec<Vec<&'a str>>> {
    let kind = reply.get("kind").context("Missing response kind")?;
    ensure!(kind == &form["kind"], "Incorrect response kind");
    let answers = reply["answers"]
        .as_array()
        .context("Expected answers array")?;
    let qs = list(&form["questions"]);
    ensure!(
        !qs.is_empty() && qs.len() == answers.len(),
        "Answer every question exactly once"
    );
    let mut result = Vec::new();
    for (i, q) in qs.iter().enumerate() {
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
        result.push(values);
    }
    Ok(result)
}

pub(crate) fn supported(method: &str, params: &Value) -> bool {
    if method == MCP_ELICITATION {
        // Only Codex tool confirmations, never URL flows or forms requiring input.
        return params["mode"] == "form"
            && params["_meta"]["codex_approval_kind"] == "mcp_tool_call"
            && params["requestedSchema"]["properties"]
                .as_object()
                .is_some_and(Map::is_empty);
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    fn approval(method: &str, params: &Value, id: &str) -> Value {
        let decoded = decode(method, params, &json!({"kind":"approval","action_id":id})).unwrap();
        crate::agents::response(method, params, &decoded).unwrap()
    }

    #[test]
    fn mcp_tool_approval_only_remembers_offered_scopes() {
        let method = MCP_ELICITATION;
        let mut p = json!({"serverName":"cua_repl","mode":"form","message":"Allow Electron?",
            "requestedSchema":{"type":"object","properties":{}},
            "_meta":{"codex_approval_kind":"mcp_tool_call","tool_name":"get_app_state"}});
        assert!(supported(method, &p));
        assert_eq!(view(method, &p)["detail"]["reason"], "Allow Electron?");
        assert_eq!(
            approval(method, &p, "accept"),
            json!({"action":"accept","content":null})
        );
        assert_eq!(
            approval(method, &p, "decline"),
            json!({"action":"decline","content":null})
        );
        assert_eq!(
            approval(method, &p, "cancel"),
            json!({"action":"cancel","content":null,
            "_meta":{"codex_approval_cancellation_reason":"user"}})
        );
        for (scope, action) in [("session", "acceptForSession"), ("always", "allow_always")] {
            let wire = json!({"action":"accept","content":null,"_meta":{"persist":scope}});
            assert!(decode(method, &p, &json!({"kind":"approval","action_id":action})).is_err());
            assert!(crate::agents::response(method, &p, &wire).is_err());
            p["_meta"]["persist"] = json!([scope]);
            assert_eq!(approval(method, &p, action), wire);
        }
        p["mode"] = json!("url");
        assert!(!supported(method, &p));
        p["mode"] = json!("form");
        p["requestedSchema"]["properties"]["name"] = json!({"type":"string"});
        assert!(!supported(method, &p));
        p["requestedSchema"]["properties"] = json!({});
        p["_meta"] = Value::Null;
        assert!(!supported(method, &p));
    }

    #[test]
    fn codex_choices_keep_order_and_exact_payloads() {
        let method = "item/commandExecution/requestApproval";
        let rule =
            json!({"acceptWithExecpolicyAmendment":{"execpolicy_amendment":["git","status"]}});
        let deny = json!({"applyNetworkPolicyAmendment":{"network_policy_amendment":{"action":"deny","host":"example.org"}}});
        let params =
            json!({"availableDecisions":["decline",rule,"acceptForSession",deny,"cancel","other"]});
        let form = view(method, &params);
        let ids: Vec<_> = list(&form["actions"])
            .iter()
            .map(|a| a["id"].as_str().unwrap())
            .collect();
        assert_eq!(
            ids,
            [
                "decline",
                "decision:1",
                "acceptForSession",
                "decision:3",
                "cancel",
                "other"
            ]
        );
        for (id, expected) in ids.iter().zip(list(&params["availableDecisions"])) {
            assert_eq!(approval(method, &params, id)["decision"], *expected);
        }
        assert!(decode(
            method,
            &params,
            &json!({"kind":"approval","action_id":"accept"})
        )
        .is_err());
        assert_eq!(
            view(method, &json!({"availableDecisions":[]}))["actions"],
            json!([])
        );
    }

    #[test]
    fn codex_rule_proposals_and_session_grants_roundtrip() {
        let method = "item/commandExecution/requestApproval";
        let params = json!({"proposedExecpolicyAmendment":["git","status"]});
        assert_eq!(
            approval(method, &params, "decision:1")["decision"]["acceptWithExecpolicyAmendment"]
                ["execpolicy_amendment"],
            params["proposedExecpolicyAmendment"]
        );
        let network = json!({"host":"example.org","action":"allow"});
        let params = json!({"networkApprovalContext":{"host":"example.org"},"proposedNetworkPolicyAmendments":[network]});
        assert_eq!(
            approval(method, &params, "decision:2")["decision"]["applyNetworkPolicyAmendment"]
                ["network_policy_amendment"],
            network
        );
        assert_eq!(
            approval(
                "item/fileChange/requestApproval",
                &json!({}),
                "acceptForSession"
            )["decision"],
            "acceptForSession"
        );
        let params = json!({"permissions":{"network":{"enabled":true}}});
        assert_eq!(
            approval(
                "item/permissions/requestApproval",
                &params,
                "acceptForSession"
            ),
            json!({"scope":"session","permissions":params["permissions"]})
        );
    }

    #[test]
    fn acp_preserves_remembered_and_custom_options() {
        let method = "acp/requestApproval";
        let options = json!([
            {"kind":"allow_always","optionId":"a","name":"Always allow builds"},
            {"kind":"reject_always","optionId":"b","name":"Never allow builds"},
            {"kind":"custom","optionId":"other","name":"Other"}
        ]);
        let params = json!({"options":options});
        let form = view(method, &params);
        for (index, option) in list(&options).iter().enumerate() {
            let a = &form["actions"][index];
            assert_eq!(a["label"], option["name"]);
            let wire = approval(method, &params, a["id"].as_str().unwrap());
            assert_eq!(wire["outcome"]["optionId"], option["optionId"]);
        }
    }

    #[test]
    fn claude_only_applies_the_selected_permission_suggestion() {
        let method = "claude/requestApproval";
        let rule = json!({"type":"addRules","destination":"localSettings","behavior":"allow","rules":[{"toolName":"Bash","ruleContent":"git status:*"}]});
        let params = json!({"input":{"command":"git status"},"permission_suggestions":[{"type":"setMode","mode":"acceptEdits","destination":"session"},rule]});
        assert!(approval(method, &params, "accept")
            .get("updatedPermissions")
            .is_none());
        assert_eq!(
            approval(method, &params, "suggestion:1"),
            json!({"behavior":"allow","updatedInput":params["input"],"updatedPermissions":[rule]})
        );
        assert!(crate::agents::response(
            method,
            &params,
            &json!({"decision":"accept","updatedPermissions":[{"type":"setMode","mode":"other"}]})
        )
        .is_err());
    }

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
