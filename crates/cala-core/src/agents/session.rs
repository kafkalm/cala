use super::{Agent, Protocol, RpcRejected};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

impl Agent {
    pub(crate) fn can_park(&self) -> bool {
        cfg!(unix) && (self.kind.protocol() != Protocol::Acp || self.restore_method.is_some())
    }

    pub(crate) fn pid(&self) -> u32 {
        self.rpc.pid().expect("newly spawned agent")
    }

    pub(crate) fn quiet(&self) -> bool {
        self.rpc.quiet()
    }

    pub(crate) async fn drain_exit(&mut self) -> Result<()> {
        self.rpc.drain_exit().await
    }

    pub(crate) async fn retire(&mut self) {
        self.rpc.close_idle().await;
    }

    // A sample has no turn, transcript entry or executable tool calls. Keep its
    // response off the session loop so a slow prediction cannot block a reply.
    pub(crate) async fn sample_reply(
        &mut self,
        turn: &str,
    ) -> Result<tokio::sync::oneshot::Receiver<Value>> {
        self.rpc.begin("thread/sample", json!({
            "threadId":self.thread, "expectedTurnId":turn, "disableMcp":true, "effort":"low",
            "prompt":"Predict the user's most likely next message in their language and style. Output only one short line as the user, without quotes or explanation. Do not answer, invoke tools, or suggest destructive actions. If no follow-up is likely, return NONE."
        })).await
    }

    pub(crate) async fn claude_context_usage(
        &mut self,
    ) -> Result<tokio::sync::oneshot::Receiver<Value>> {
        anyhow::ensure!(
            self.kind.protocol() == Protocol::Claude,
            "Not a Claude session"
        );
        self.rpc
            .begin("get_context_usage", json!({"detail":"summary"}))
            .await
    }

    pub(crate) fn thread_id(&self) -> &str {
        &self.thread
    }
    pub(crate) fn compaction_boundary(&self, frame: &Value) -> bool {
        let p = &frame["params"];
        frame["method"] == "claude/event"
            && p["event"]["subtype"] == "compact_boundary"
            && p["event"]["parent_tool_use_id"].is_null()
            && p["event"]["agent_id"].is_null()
    }

    pub(crate) async fn codex_effort(
        &mut self,
        model: Option<&str>,
        requested: Option<String>,
    ) -> Result<Option<String>> {
        if requested.is_some() {
            return Ok(requested);
        }
        // Codex keeps the previous effort on a null turn override.
        let mut cursor = None::<String>;
        loop {
            let catalog = self.request("model/list", json!({"cursor":cursor})).await?;
            if let Some(selected) = catalog["data"].as_array().and_then(|models| {
                models
                    .iter()
                    .find(|m| model.map_or(m["isDefault"] == true, |id| m["model"] == id))
            }) {
                return Ok(selected["defaultReasoningEffort"]
                    .as_str()
                    .map(str::to_owned));
            }
            let Some(next) = catalog["nextCursor"].as_str() else {
                return Ok(None);
            };
            cursor = Some(next.to_owned());
        }
    }

    pub(crate) async fn open_thread(
        &mut self,
        mode: &str,
        provider: Option<&str>,
        model: Option<&str>,
    ) -> Result<Value> {
        self.open_from(mode, provider, model, None).await
    }
    pub(crate) async fn open_from(
        &mut self,
        mode: &str,
        provider: Option<&str>,
        model: Option<&str>,
        fork: Option<&(String, String)>,
    ) -> Result<Value> {
        let cwd = self.cwd.clone();
        if !self.initialized {
            self.request("initialize",json!({"clientInfo":{"name":"cala","version":env!("CARGO_PKG_VERSION")},"capabilities":{"experimentalApi":true}})).await?;
            self.send(json!({"method":"initialized"})).await?;
            self.initialized = true;
        }
        if self.kind == super::AgentKind::Claude && self.sessions_opened > 0 {
            return Ok(json!({"thread":{"id":self.thread}}));
        }
        self.sessions_opened += 1;
        let (sandbox, policy, reviewer) = match mode {
            "full_access" => ("danger-full-access", "never", "user"),
            "approve_for_me" => ("workspace-write", "on-request", "auto_review"),
            "ask_for_approval" => ("workspace-write", "on-request", "user"),
            mode => bail!("Unknown permission mode: {mode}"),
        };
        let mut params = json!({"cwd":cwd,"sandbox":sandbox,"approvalPolicy":policy,"approvalsReviewer":reviewer});
        if let Some(model) = model {
            params["model"] = json!(model);
        }
        if self.kind.protocol() == Protocol::Codex {
            if let Some(effort) = self
                .codex_effort(model, self.reasoning_effort.clone())
                .await?
            {
                params["config"]["model_reasoning_effort"] = json!(effort);
            }
            if self.project.is_some() {
                // Remote plugins can finish loading after the first skill listing.
                params["config"]["features.skill_catalog_deltas"] = json!(true);
            }
        }
        let project = self
            .project
            .take()
            .filter(|_| self.kind.protocol() == Protocol::Codex);
        let method = if let Some((thread, turn)) = fork {
            params["threadId"] = json!(thread);
            params["lastTurnId"] = json!(turn);
            params["excludeTurns"] = true.into();
            "thread/fork"
        } else if let Some(id) = provider {
            params["threadId"] = json!(id);
            if self.kind.protocol() == Protocol::Codex {
                // Import only missing turns through thread/turns/list after resume.
                params["excludeTurns"] = json!(true);
            }
            "thread/resume"
        } else {
            // Project metadata is optional on older app-servers. Keep cwd on the task checkout.
            if let Some(project) = &project {
                if let Ok(id) = self.codex_project_id(project).await {
                    params["projectId"] = id.into();
                }
            }
            "thread/start"
        };
        let result = self.request(method, params).await?;
        let id = result["thread"]["id"]
            .as_str()
            .context("Missing provider thread ID")?;
        anyhow::ensure!(
            provider.is_none_or(|saved| saved == id),
            "Provider resumed a different thread"
        );
        anyhow::ensure!(
            fork.is_none_or(|(parent, _)| parent != id),
            "Provider reused the parent thread"
        );
        self.thread = id.to_owned();
        if self.kind.protocol() == Protocol::Codex {
            let actual = result["approvalsReviewer"].as_str();
            anyhow::ensure!(
                actual
                    .is_none_or(|v| v == reviewer
                        || (v == "guardian_subagent" && reviewer == "auto_review"))
                    && (reviewer == "user" || actual.is_some()),
                "Codex did not confirm the requested reviewer"
            );
            let expected = if sandbox == "danger-full-access" {
                "dangerFullAccess"
            } else {
                "workspaceWrite"
            };
            let actual = result["sandbox"]["type"].as_str();
            anyhow::ensure!(
                actual.is_none_or(|v| v == expected)
                    && (sandbox != "danger-full-access" || actual.is_some()),
                "Codex did not confirm the requested sandbox"
            );
            anyhow::ensure!(
                result.get("approvalPolicy").is_none_or(|v| v == policy),
                "Codex changed approval policy"
            );
            if let Some(project) = &project {
                self.label_codex_task(project, &result["thread"], provider.is_some())
                    .await;
            }
        }
        Ok(result)
    }
    pub(crate) async fn inject_history(&mut self, records: &[Value]) -> Result<bool> {
        let mut items = Vec::new();
        let mut context = Vec::new();
        for record in records {
            let assistant = matches!(
                record["role"].as_str(),
                Some("assistant" | "assistant_delta")
            );
            if assistant || record["role"] == "user" {
                items.push(json!({"type":"message","role":if assistant{"assistant"}else{"user"},"content":[{"type":if assistant{"output_text"}else{"input_text"},"text":record["text"]}]}));
            } else {
                context.push(record);
            }
        }
        if !items.is_empty() {
            match self
                .request(
                    "thread/inject_items",
                    json!({"threadId":self.thread,"items":items}),
                )
                .await
            {
                Ok(_) => {
                    if !context.is_empty() {
                        self.instructions.data["history"] = json!(context);
                    }
                    return Ok(true);
                }
                Err(error) if error.downcast_ref::<RpcRejected>().is_some() => {}
                Err(error) => return Err(error),
            }
        }
        self.instructions.data["history"] = json!(records);
        Ok(false)
    }
}

impl Agent {
    // Standalone calls (Radar, side chat and reply review) have no worker bridge or Task lifecycle.
    pub(crate) async fn ask(&mut self, model: Option<&str>, prompt: &str) -> Result<String> {
        self.ask_observed(model, prompt, |_| {}).await
    }

    pub(crate) async fn ask_observed(
        &mut self,
        model: Option<&str>,
        prompt: &str,
        mut observe: impl FnMut(&Value),
    ) -> Result<String> {
        self.request("initialize",json!({"clientInfo":{"name":"cala","version":env!("CARGO_PKG_VERSION")},"capabilities":{"experimentalApi":true}})).await?;
        self.send(json!({"method":"initialized"})).await?;
        let mut options = json!({"cwd":self.cwd,"sandbox":"read-only","approvalPolicy":"on-request","approvalsReviewer":"user","ephemeral":true});
        if let Some(model) = model {
            options["model"] = model.into();
        }
        let thread = self.request("thread/start", options).await?["thread"]["id"]
            .as_str()
            .context("Missing thread")?
            .to_owned();
        let turn = self.request("turn/start",json!({"threadId":thread,"input":[{"type":"text","text":prompt,"text_elements":[]}],"effort":self.reasoning_effort})).await?["turn"]["id"].as_str().context("Missing turn")?.to_owned();
        let mut answer = String::new();
        loop {
            let frame = self.next().await?;
            anyhow::ensure!(
                frame.get("id").is_none(),
                "Agent requested interactive input"
            );
            let p = &frame["params"];
            if p["threadId"] != thread {
                continue;
            }
            if p["turnId"].as_str().is_none_or(|id| id == turn) {
                observe(&frame);
            }
            match frame["method"].as_str() {
                Some("item/completed")
                    if p["turnId"] == turn && p["item"]["type"] == "agentMessage" =>
                {
                    answer = p["item"]["text"].as_str().unwrap_or_default().to_owned();
                }
                Some("turn/completed") if p["turn"]["id"] == turn => {
                    anyhow::ensure!(
                        p["turn"]["status"] == "completed",
                        "Agent turn failed: {}",
                        p["turn"]["error"]
                    );
                    anyhow::ensure!(!answer.trim().is_empty(), "Agent returned no text");
                    return Ok(answer);
                }
                _ => {}
            }
        }
    }
}
