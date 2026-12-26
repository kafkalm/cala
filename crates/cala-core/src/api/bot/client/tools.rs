//! The browser publishes a compact catalog in client context. Expand it once
//! into function schemas shared by app-server and MCP. Never bake a device ID,
//! microphone label, current value or account into a persisted Codex tool.
use super::*;

pub(crate) struct Frontend {
    pub(crate) schemas: Vec<Value>,
    token: String,
    // An Agent can request parallel calls. Apply effects in series in the
    // originating window, with a single durable pending row per flow.
    serial: tokio::sync::Mutex<()>,
}

fn schema(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({"name":name, "description":description, "inputSchema":{
        "type":"object", "properties":properties, "required":required, "additionalProperties":false
    }})
}

impl Frontend {
    pub(in crate::api::bot) fn new(client: &Value, token: &str) -> Result<Self> {
        let mut schemas = vec![];
        if !client.is_null() {
            let c: ContextData = serde_json::from_value(client.clone())?;
            if !c.settings.is_empty() {
                schemas.push(schema("client_settings",
                    "Read this window's setting choices (omit value) or change one setting. Use a key from client.settings. Theme accepts light, dark or system.",
                    json!({"key":{"type":"string"},"value":{"anyOf":[{"type":"string"},{"type":"boolean"},{"type":"number"}]}}),
                    &["key"]));
            }
            if !c.views.is_empty() {
                schemas.push(schema("client_navigate",
                    "Open a Cala view. Supply project ID for radar, project settings and blank new_topic. Opening Radar never starts a scan.",
                    json!({"view":{"type":"string","enum":c.views},"project":{"type":"string"}}), &["view"]));
            }
            if c.reveal {
                schemas.push(schema("client_reveal",
                    "Open one existing project, topic or task by ID. Optionally focus a request within the task.",
                    json!({"project":{"type":"string"},"topic":{"type":"string"},"task":{"type":"string"},"request":{"type":"string"}}), &[]));
            }
            if !c.connections.is_empty() {
                schemas.push(schema("client_connect",
                    "Connect inside this conversation. Installation, private input, authorization and verification are handled here. Use lark for Lark (international) and feishu for 飞书 (China). Reuse a matching account ID or omit for that service’s default. Use draft=new only for an additional account. Never send the user to Settings or collect credentials.",
                    json!({"service":{"type":"string","enum":c.connections},"account":{"type":"string"},"draft":{"type":"string","enum":["new"]}}), &["service"]));
            }
            if c.agent_selection {
                schemas.push(schema("client_bot_agent",
                    "Select the Agent for future Cala Bot conversations on this device. This thread keeps its Agent.",
                    json!({"agent":{"type":"string","enum":crate::agents::AgentKind::all().into_iter().map(|a|a.name()).collect::<Vec<_>>()},
                        "provider_id":{"type":"string"},"model":{"type":"string"},"reasoning_effort":{"type":"string"},"service_tier":{"type":"string"}}), &["agent"]));
            }
        }
        Ok(Self {
            schemas,
            token: token.into(),
            serial: Default::default(),
        })
    }

    pub(in crate::api::bot) fn dynamic_tools(&self) -> Vec<Value> {
        self.schemas
            .iter()
            .cloned()
            .map(|mut tool| {
                tool["type"] = json!("function");
                tool
            })
            .collect()
    }

    pub(crate) async fn call(&self, app: &App, name: &str, mut args: Value) -> Result<Value> {
        ensure!(
            self.schemas.iter().any(|t| t["name"] == name),
            "Tool unavailable on this client"
        );
        let _guard = self.serial.lock().await;
        let object = args.as_object_mut().context("Expected tool arguments")?;
        ensure!(!object.contains_key("action"), "Unexpected action");
        let action = match name {
            "client_settings" if !object.contains_key("value") => "get",
            "client_settings" => "set",
            "client_navigate" => "navigate",
            "client_reveal" => "reveal",
            "client_connect" => "connect",
            "client_bot_agent" => "bot_agent",
            _ => bail!("Unknown frontend tool"),
        };
        object.insert("action".into(), action.into());
        let effect = serde_json::from_value(args)?;
        let interactive = matches!(effect, Effect::Connect { .. });
        let id = uuid();
        let flow = {
            let db = app.db.0.lock().unwrap();
            let (flow, raw): (String,String) = db.query_row(
                "SELECT id,settings FROM bot_flows WHERE token=? AND state='running' AND json_extract(settings,'$.review') IS NULL",
                [&self.token], |r|Ok((r.get(0)?,r.get(1)?))
            ).optional()?.context("Turn is no longer available or requires confirmation")?;
            let settings: Value = serde_json::from_str(&raw)?;
            let client: ContextData = serde_json::from_value(settings["client"].clone())?;
            if let Effect::Get { key } = effect {
                let setting = client
                    .settings
                    .get(&key)
                    .context("Unknown client setting")?;
                return Ok(json!({"key":key,"current":setting.current,"options":setting.options}));
            }
            save(&db, &app.data, &flow, &id, effect, &client)?;
            flow
        };
        if interactive {
            jobs::changed(app);
        } else {
            app.bot_updates.notify_waiters();
        }
        // Navigation and settings take seconds. A closed tab should not
        // block the entire Agent turn. Interactive authorization can use the
        // remaining turn budget so the user has time to scan.
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            // Subscribe before reading, including when the browser responds
            // immediately. A receipt is committed before it wakes the caller.
            let changed = app.bot_updates.notified();
            let answer: Option<String> = app.db.0.lock().unwrap().query_row(
                "SELECT answer FROM bot_items WHERE id=?",
                [&id],
                |row| row.get(0),
            )?;
            if let Some(raw) = answer {
                let result: Value = serde_json::from_str(&raw)?;
                ensure!(result["status"] == "applied", "{result}");
                return Ok(result);
            }
            if interactive {
                changed.await;
            } else if tokio::time::timeout_at(deadline, changed).await.is_err() {
                // The receipt may have won a race with the timeout. Only
                // interrupt a pending action and read back the committed result.
                interrupt(&app.db.0.lock().unwrap(), &flow)?;
                app.bot_updates.notify_waiters();
            }
        }
    }
}
