// Native launch options for the additional ACP presets. Catalog probes use plain ARGS.
use super::{AgentKind, Launch};
use AgentKind::*;

pub(super) const fn modes(kind: AgentKind) -> &'static [&'static str] {
    match kind {
        Kimi | Qwen | TraeCli | WorkBuddy | Grok | MiniMax => {
            &["ask_for_approval", "approve_for_me", "full_access"]
        }
        _ => &["ask_for_approval", "full_access"],
    }
}

pub(super) fn launch(kind: AgentKind, base: &[&str], ctx: Launch) -> Vec<String> {
    let full = ctx.mode == "full_access";
    let mut args = base.to_vec();
    match kind {
        Copilot if full => args.push("--allow-all"),
        Cline => args.extend(["--auto-approve", if full { "true" } else { "false" }]),
        WorkBuddy => args.extend([
            "--permission-mode",
            match ctx.mode {
                "full_access" => "bypassPermissions",
                "approve_for_me" => "auto",
                _ => "default",
            },
        ]),
        Grok if full => args.insert(1, "--always-approve"),
        Kilo | Mimo => {
            let name = if kind == Kilo {
                "KILO_PERMISSION"
            } else {
                "MIMOCODE_PERMISSION"
            };
            let rule = if full { "allow" } else { "ask" };
            ctx.env
                .push((name.into(), serde_json::json!({"*":rule}).to_string()));
        }
        _ => {}
    }
    args.into_iter().map(str::to_owned).collect()
}
