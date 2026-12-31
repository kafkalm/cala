//! A connector reports the handlers on one address. Only the Core decides
//! what the current request can do. Capabilities are never a session key.
use super::*;

pub(super) enum Channel {
    Window,
    Delivery,
    External(Value),
}

impl Channel {
    pub(super) fn of(input: &Value) -> Self {
        if !input["schedule"].is_null() || !input["source_task"].is_null() {
            return Self::Delivery;
        }
        if !input["channel"].is_null() {
            return Self::External(input["channel"].clone());
        }
        // Installed workers and requests saved before the channel protocol.
        let chat = &input["feishu"];
        if chat.is_null() {
            return Self::Window;
        }
        let mut descriptor = json!({
            "address":{"platform":"feishu","account":"default","conversation":chat["conversation"]},
            "methods":["send","receive","stop","context"]
        });
        if chat["interactive"] == true {
            descriptor["methods"] =
                json!(["send", "receive", "stop", "context", "update", "append"]);
            descriptor["questions"] = json!(["text", "single", "multiple", "form"]);
            descriptor["approval"] = true.into();
        }
        Self::External(descriptor)
    }

    pub(super) fn has(&self, method: &str) -> bool {
        match self {
            Self::Window => matches!(method, "send" | "receive" | "append" | "stop"),
            Self::Delivery => method == "send",
            Self::External(d) => contains(&d["methods"], method),
        }
    }

    pub(super) fn duplex(&self) -> bool {
        self.has("send") && self.has("receive")
    }

    // The connector knows whether the address already identifies a task.
    pub(super) fn binds_session(&self) -> bool {
        self.duplex() && self.descriptor()["routing"] == "session"
    }

    pub(super) fn can_append_to(&self, target: &Self) -> bool {
        self.duplex()
            && self.has("append")
            && target.duplex()
            && target.has("append")
            && self.key() == target.key()
    }

    pub(super) fn validate(&self) -> Result<()> {
        if let Self::External(d) = self {
            for field in ["platform", "account", "conversation"] {
                super::super::required(d["address"][field].as_str().unwrap_or_default())?;
            }
            ensure!(
                self.has("send") || self.has("receive"),
                "Channel has no transport"
            );
        }
        Ok(())
    }

    pub(super) fn key(&self) -> Value {
        match self {
            Self::Window => json!(["cala"]),
            Self::Delivery => Value::Null,
            Self::External(d) => {
                let a = &d["address"];
                json!([a["platform"], a["account"], a["conversation"]])
            }
        }
    }

    // Legacy Feishu homes used the interactive flag in the key. The conversation
    // was already scoped to the app, chat and thread. Claim only one old home.
    pub(super) fn upgrade_home(
        &self,
        db: &Connection,
        key: &str,
    ) -> Result<Option<(String, String)>> {
        let a = &self.descriptor()["address"];
        if a["platform"] != "feishu" {
            return Ok(None);
        }
        let mut old: Value = serde_json::from_str(key)?;
        for live in [true, false] {
            old[2] = json!(["feishu", a["conversation"], live]);
            if let Some(flow) = db
                .query_row(
                    "UPDATE bot_homes SET scope=? WHERE scope=? RETURNING flow",
                    params![key, old.to_string()],
                    |r| r.get::<_, String>(0),
                )
                .optional()?
            {
                let state=db.query_row("UPDATE bot_flows SET settings=json_set(settings,'$.origin',json(?)) WHERE id=? RETURNING state",
                    params![self.key().to_string(),flow],|r|r.get(0))?;
                return Ok(Some((flow, state)));
            }
        }
        Ok(None)
    }

    pub(super) fn descriptor(&self) -> &Value {
        match self {
            Self::External(d) => d,
            _ => &Value::Null,
        }
    }

    pub(super) fn has_window(&self) -> bool {
        matches!(self, Self::Window)
    }

    pub(super) fn require(&self, interaction: &Value) -> Result<()> {
        if self.has_window() {
            return Ok(());
        }
        let d = self.descriptor();
        let supported = match interaction["kind"].as_str() {
            Some("approval") => d["approval"] == true,
            Some("question") => {
                let mode = match interaction["questions"].as_array().map(Vec::as_slice) {
                    Some([q]) => q["mode"].as_str().unwrap_or("text"),
                    _ => "form",
                };
                contains(&d["questions"], mode)
            }
            _ => false,
        };
        ensure!(self.duplex() && supported, "{}", self.guide());
        Ok(())
    }

    pub(super) fn guide(&self) -> &'static str {
        if self.has_window() {
            "Use the available client_ tools for this window. Reply in Markdown."
        } else if !self.duplex() {
            "Deliver a self-contained result. No return channel is available. Report missing input or approval without waiting."
        } else if self.descriptor()["questions"]
            .as_array()
            .is_some_and(|q| !q.is_empty())
        {
            "Use native questions for the listed channel question types. For unsupported questions ask in plain text and end the turn. Only explicit approval actions authorize execution. Keep credentials and configuration in Cala."
        } else {
            "Reply in the current chat. Ask for missing details in plain text and end the turn. Never accept approval in chat text."
        }
    }
}

fn contains(list: &Value, key: &str) -> bool {
    list.as_array()
        .is_some_and(|items| items.iter().any(|v| v == key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_home_is_claimed_once() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = crate::sqlite::Db::open(std::path::Path::new(":memory:"), dir.path())?;
        let db = db.0.lock().unwrap();
        db.execute(
            "INSERT INTO bot_flows(id,settings,state) VALUES('old','{}','idle')",
            [],
        )?;
        let scope =
            |key: Value| json!([null, "personal", key, "codex", null, null, null]).to_string();
        db.execute(
            "INSERT INTO bot_homes(scope,flow) VALUES(?,'old')",
            [scope(json!(["feishu", "chat", true]))],
        )?;
        let channel = Channel::of(
            &json!({"channel":{"address":{"platform":"feishu","account":"work","conversation":"chat"},"methods":["send","receive"]}}),
        );
        let key = scope(channel.key());
        assert_eq!(
            channel.upgrade_home(&db, &key)?,
            Some(("old".into(), "idle".into()))
        );
        assert!(channel.upgrade_home(&db, &key)?.is_none());
        Ok(())
    }

    #[test]
    fn direction_and_interaction_are_independent() {
        let mut input = json!({"channel":{"address":{"platform":"sample","account":"work","conversation":"room"},
            "methods":["update"],"questions":["single"],"approval":true}});
        let question = |mode| json!({"kind":"question","questions":[{"mode":mode}]});
        let approval = json!({"kind":"approval"});
        let key = Channel::of(&input).key();
        assert!(Channel::of(&input).validate().is_err());
        for method in ["send", "receive"] {
            input["channel"]["methods"] = json!([method, "update"]);
            let c = Channel::of(&input);
            assert!(c.validate().is_ok() && !c.duplex());
            assert!(c.require(&approval).is_err());
            assert!(c.require(&question("single")).is_err());
        }
        input["channel"]["methods"] = json!(["send", "receive"]);
        let c = Channel::of(&input);
        assert!(c.duplex() && c.require(&approval).is_ok());
        assert!(c.require(&question("single")).is_ok());
        assert!(c.require(&question("multiple")).is_err());
        assert!(c
            .require(&json!({"kind":"question","questions":[{"mode":"single"},{"mode":"single"}]}))
            .is_err());
        assert_eq!(c.key(), key);
        input["channel"]["address"]["account"] = "personal".into();
        assert_ne!(Channel::of(&input).key(), key);
        input["schedule"] = "daily".into();
        assert!(!Channel::of(&input).duplex());
    }
}
