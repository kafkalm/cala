//! Applied model settings reported by a native session. Keep opaque level IDs intact.
use super::AgentKind;
use crate::agents::stdio::Protocol;
use serde_json::Value;

pub(crate) fn label(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| !s.trim().is_empty())
}

pub(super) fn acp_effort(option: &Value) -> bool {
    option["category"] == "thought_level" || option["id"] == "reasoning_effort"
}

pub(super) fn acp(options: &Value) -> (Option<&str>, Option<&str>) {
    let selected = |matches: fn(&Value) -> bool| {
        options
            .as_array()?
            .iter()
            .find(|o| matches(o) && o["type"] == "select")
            .and_then(|o| label(&o["currentValue"]))
    };
    (selected(|o| o["category"] == "model"), selected(acp_effort))
}

// A full configuration report can explicitly clear the previous effort.
pub(crate) fn update<'a>(
    provider: AgentKind,
    method: &str,
    p: &'a Value,
    turn: Option<&str>,
) -> Option<(Option<&'a str>, Option<&'a str>)> {
    let event = &p["event"];
    match (provider.protocol(), method) {
        (Protocol::Codex, "thread/settings/updated") => {
            let settings = &p["threadSettings"];
            Some((label(&settings["model"]), label(&settings["effort"])))
        }
        (Protocol::Codex, "model/rerouted") if turn.is_some() && p["turnId"].as_str() == turn => {
            Some((Some(label(&p["toModel"])?), None))
        }
        (Protocol::Claude, "claude/event")
            if event["type"] == "system"
                && event["subtype"] == "init"
                && event["parent_tool_use_id"].is_null()
                && event["agent_id"].is_null() =>
        {
            Some((label(&event["model"]), label(&event["effort"])))
        }
        (Protocol::Acp, "acp/event")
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
