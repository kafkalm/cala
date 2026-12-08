//! Applied model settings reported by a native session. Keep opaque level IDs intact.
use super::AgentKind;
use serde_json::Value;

pub(crate) fn label(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| !s.trim().is_empty())
}

pub(super) fn acp(options: &Value) -> (Option<&str>, Option<&str>) {
    let selected = |category| {
        options
            .as_array()?
            .iter()
            .find(|o| o["category"] == category && o["type"] == "select")
            .and_then(|o| label(&o["currentValue"]))
    };
    (selected("model"), selected("thought_level"))
}

// A full configuration report can explicitly clear the previous effort.
pub(crate) fn update<'a>(
    provider: AgentKind,
    method: &str,
    p: &'a Value,
    turn: Option<&str>,
) -> Option<(Option<&'a str>, Option<&'a str>)> {
    let event = &p["event"];
    match (provider, method) {
        (AgentKind::Codex, "thread/settings/updated") => {
            let settings = &p["threadSettings"];
            Some((label(&settings["model"]), label(&settings["effort"])))
        }
        (AgentKind::Codex, "model/rerouted") if turn.is_some() && p["turnId"].as_str() == turn => {
            Some((Some(label(&p["toModel"])?), None))
        }
        (AgentKind::Claude, "claude/event")
            if event["type"] == "system"
                && event["subtype"] == "init"
                && event["parent_tool_use_id"].is_null()
                && event["agent_id"].is_null() =>
        {
            Some((label(&event["model"]), label(&event["effort"])))
        }
        (AgentKind::OpenCode | AgentKind::Agy | AgentKind::Pi | AgentKind::Dsh, "acp/event")
            if event["method"] == "session/update"
                && event["params"]["update"]["sessionUpdate"] == "config_option_update" =>
        {
            Some(acp(&event["params"]["update"]["configOptions"]))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn acp_full_update_without_level_clears_it_and_ignores_budget() {
        let params = json!({"event":{"method":"session/update","params":{"update":{"sessionUpdate":"config_option_update","configOptions":[
            {"type":"select","category":"model","currentValue":"new-model"},
            {"type":"select","category":"model_config","id":"thinking_budget","currentValue":"8000"}
        ]}}}});
        assert_eq!(
            update(AgentKind::OpenCode, "acp/event", &params, None),
            Some((Some("new-model"), None))
        );
    }

    #[test]
    fn reroute_only_applies_to_current_turn() {
        let p = json!({"turnId":"now","toModel":"other"});
        assert_eq!(
            update(AgentKind::Codex, "model/rerouted", &p, Some("old")),
            None
        );
        assert_eq!(
            update(AgentKind::Codex, "model/rerouted", &p, Some("now")),
            Some((Some("other"), None))
        );
    }
}
