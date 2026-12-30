//! A duplex text chat can continue on the next message without supporting a live form.
use super::*;

#[derive(Clone, Copy)]
pub(super) enum Channel {
    Duplex { window: bool, forms: bool },
    Simplex,
}

impl Channel {
    pub(super) fn of(settings: &Value) -> Self {
        if !settings["schedule"].is_null() || !settings["source_task"].is_null() {
            Self::Simplex
        } else {
            let window = settings["feishu"].is_null();
            Self::Duplex {
                window,
                forms: window || settings["feishu"]["interactive"] == true,
            }
        }
    }

    // Scope by channel as well as conversation. This also keeps old homes
    // with persisted CLI-only developer instructions out of new sessions.
    pub(super) fn home(input: &Value) -> Option<Value> {
        if input["home"] != true || matches!(Self::of(input), Self::Simplex) {
            return None;
        }
        if input["feishu"].is_null() {
            Some(json!(["cala"]))
        } else {
            Some(json!([
                "feishu",
                input["feishu"]["conversation"].as_str()?,
                input["feishu"]["interactive"] == true
            ]))
        }
    }

    pub(super) fn guide(self) -> &'static str {
        match self {
            Self::Duplex { window: true, .. } => "Use the available client_ tools for this window. Reply in Markdown.",
            Self::Duplex { forms: true, .. } => "The owner can answer native questions and approvals on a private Feishu card during this turn. Prefer native questions. Keep credentials and configuration changes in Cala.",
            Self::Duplex { forms: false, .. } => "Reply in the current chat. Ask for missing details in plain text and end the turn. Approval requires Cala.",
            Self::Simplex => "Deliver a self-contained result. No return channel is available. Report missing input or approval without waiting.",
        }
    }

    pub(super) fn has_window(self) -> bool {
        matches!(self, Self::Duplex { window: true, .. })
    }

    pub(super) fn require_forms(self) -> Result<()> {
        ensure!(
            matches!(self, Self::Duplex { forms: true, .. }),
            "{}",
            self.guide()
        );
        Ok(())
    }
}
