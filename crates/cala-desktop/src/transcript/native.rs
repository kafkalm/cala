//! Provider-native workers are part of the parent event stream. They do not
//! have Cala Task IDs. Keep them out of both the tool log and the parent reply.
use super::*;

#[derive(Clone, Default)]
pub(crate) struct NativeAgent {
    id: String,
    alias: String,
    resume: String,
    pub name: String,
    pub role: String,
    pub model: String,
    pub prompt: SharedString,
    pub message: SharedString,
    pub note: String,
    pub status: &'static str,
    pub start: Option<i64>,
    pub elapsed: Option<i64>,
    pub round: usize,
    pub previous: Option<Arc<NativeAgent>>,
    pub source: i64,
    sources: Vec<i64>,
}
impl NativeAgent {
    pub(super) fn contains(&self, event: i64) -> bool {
        self.sources.binary_search(&event).is_ok()
    }
    pub(super) fn bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + self.prompt.len()
            + self.message.len()
            + self.note.len()
            + self.sources.capacity() * std::mem::size_of::<i64>()
    }
    fn follow(&mut self, old: &Self) {
        for (field, value) in [
            (&mut self.name, &old.name),
            (&mut self.role, &old.role),
            (&mut self.model, &old.model),
            (&mut self.alias, &old.alias),
        ] {
            if field.is_empty() {
                field.clone_from(value);
            }
        }
        self.round = old.round + 1;
        self.previous = Some(Arc::new(old.clone()));
    }
    fn settle(&mut self, status: &'static str, now: Option<i64>, elapsed: Option<i64>) {
        self.status = status;
        if status == "running" {
            self.elapsed = None;
        } else {
            self.note.clear();
            self.elapsed = elapsed
                .or(self.elapsed)
                .or_else(|| now.zip(self.start).map(|(b, a)| b - a).filter(|n| *n >= 0));
        }
    }
}

impl Transcript {
    // Scan only native groups. A page may introduce a predecessor for a
    // retained round, including a Claude resume under a different tool ID.
    pub(super) fn relink_native(&mut self, split: usize) -> Vec<usize> {
        let mut updated = Vec::new();
        if split == 0 || split == self.native_rows.len() {
            return updated;
        }
        let mut latest: HashMap<String, (usize, usize)> = HashMap::new();
        for (group, &i) in self.native_rows.iter().enumerate() {
            let (before, tail) = self.rows.split_at_mut(i);
            let mut changed = false;
            for (j, row) in tail[0].subagents.iter_mut().enumerate() {
                if group >= split {
                    let Some(&(a, b)) = latest
                        .get(&row.id)
                        .or_else(|| latest.get(&row.resume))
                        .filter(|(a, _)| *a < i)
                    else {
                        continue;
                    };
                    let old = &before[a].subagents[b];
                    // A previously evicted prefix can already be retained by
                    // this chain. Do not shorten it on a partial reload.
                    if row.round <= old.round + 1
                        || row.previous.as_ref().is_none_or(|p| p.source != old.source)
                    {
                        row.follow(old);
                        changed = true;
                    }
                }
                latest.insert(row.id.clone(), (i, j));
                if !row.alias.is_empty() {
                    latest.insert(row.alias.clone(), (i, j));
                }
            }
            if changed {
                updated.push(i);
            }
        }
        updated
    }
    fn prior_agent(&self, id: &str, resume: &str) -> Option<(usize, usize)> {
        self.native_rows.iter().rev().find_map(|&i| {
            self.rows[i]
                .subagents
                .iter()
                .position(|r| {
                    r.id == id || (!resume.is_empty() && (r.alias == resume || r.id == resume))
                })
                .map(|j| (i, j))
        })
    }
    fn native(&mut self, id: &str, resume: &str, background: bool) -> &mut NativeAgent {
        let mut row = NativeAgent {
            id: id.into(),
            resume: resume.into(),
            round: 1,
            status: "unknown",
            start: self.now_ms,
            source: self.last,
            ..Default::default()
        };
        if let Some((i, j)) = self.prior_agent(id, resume) {
            let old = &self.rows[i].subagents[j];
            if i >= self.turn.start || (background && old.status == "running") {
                self.turn.changed = self.turn.changed.min(i);
                let m = &mut self.rows[i];
                m.source = self.last;
                let agent = &mut m.subagents[j];
                if agent.source != self.last {
                    agent.sources.push(self.last);
                    agent.source = self.last;
                }
                return agent;
            }
            row.follow(old);
        }
        row.sources.push(self.last);
        let group = self.put("native-agents", Role::Subagents, "", "", false);
        group.subagents.push(row);
        group.subagents.last_mut().unwrap()
    }
    pub(super) fn finish_native(&mut self, kind: &str) {
        for group in &mut self.rows[self.turn.start..] {
            if group.role != Role::Subagents {
                continue;
            }
            group.status = kind.into();
            if kind != "completed" {
                for r in group.subagents.iter_mut().filter(|r| r.status == "running") {
                    r.settle(
                        if kind == "interrupted" {
                            "interrupted"
                        } else {
                            "unknown"
                        },
                        self.now_ms,
                        None,
                    );
                }
            }
        }
    }
    pub(super) fn codex_agents(&mut self, params: &Value, key: &str) {
        let it = &params["item"];
        let now = self.now_ms;
        let model = [it.s("model"), it.s("reasoningEffort")]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        if it.s("type") == "subAgentActivity" {
            let id = it.s("agentThreadId");
            let path = it.s("agentPath");
            if path == "/root" || id.is_empty() {
                return;
            }
            let kind = it.s("kind");
            let r = self.native(id, "", matches!(kind, "completed" | "interrupted"));
            if !path.is_empty() {
                r.name = path.trim_start_matches("/root/").into();
            }
            if !it.s("model").is_empty() {
                r.model = model;
            }
            match kind {
                "started" | "interacted" => {
                    if r.status != "running" {
                        r.message = SharedString::default();
                    }
                    r.settle("running", now, None)
                }
                "completed" => r.settle("completed", now, None),
                "interrupted" => r.settle("interrupted", now, None),
                _ => (),
            }
            return;
        }
        let states = &it["agentsStates"];
        let tool = it.s("tool");
        let starts = matches!(tool, "spawnAgent" | "followupTask" | "sendInput");
        let mut seen = HashSet::new();
        for id in it["receiverThreadIds"]
            .items()
            .iter()
            .filter_map(Value::as_str)
            .chain(
                states
                    .as_object()
                    .into_iter()
                    .flat_map(|o| o.keys().map(String::as_str)),
            )
        {
            if id.is_empty() || !seen.insert(id) || id == params.s("threadId") {
                continue;
            }
            let state = &states[id];
            let r = self.native(id, "", !starts);
            if !it.s("model").is_empty() {
                r.model.clone_from(&model);
            }
            if starts {
                if !it.s("prompt").is_empty() {
                    r.prompt = it.s("prompt").to_owned().into();
                }
                r.message = SharedString::default();
                r.settle(
                    match it.s("status") {
                        "failed" => "failed",
                        "interrupted" => "interrupted",
                        _ => "running",
                    },
                    now,
                    None,
                );
            }
            if !state.s("message").is_empty() {
                r.message = state.s("message").to_owned().into();
            }
            let status = match state.s("status") {
                "running" | "pendingInit" => "running",
                "completed" => "completed",
                "errored" | "notFound" => "failed",
                "shutdown" | "interrupted" if r.status != "completed" => "interrupted",
                _ => r.status,
            };
            if status != "unknown" {
                r.settle(status, now, None);
            }
            if tool == "closeAgent" && it.s("status") == "completed" && r.status == "running" {
                r.settle("interrupted", now, None);
            }
        }
        if seen.is_empty() && tool == "spawnAgent" && it.s("status") == "failed" {
            self.put(key, Role::Tool, &tr("subagent"), it.s("prompt"), false)
                .status = "failed".into();
        }
    }
    pub(super) fn claude_spawn(&mut self, b: &Value) {
        let input = &b["input"];
        let now = self.now_ms;
        let r = self.native(b.s("id"), input.s("resume"), false);
        let role = input.s("subagent_type");
        if !input.s("description").is_empty() || r.name.is_empty() {
            r.name = first(input.s("description"), role).into();
        }
        if !role.is_empty() && role != r.name {
            r.role = role.into();
        }
        if !input.s("model").is_empty() {
            r.model = input.s("model").into();
        }
        r.prompt = input.s("prompt").to_owned().into();
        r.settle("running", now, None);
    }
    pub(super) fn claude_progress(&mut self, p: &Value) -> bool {
        let now = self.now_ms;
        let parent = p.s("parent_tool_use_id");
        if !parent.is_empty() {
            let r = self.native(parent, "", true);
            if r.status == "unknown" {
                r.settle("running", now, None);
            }
            if p.s("type") == "assistant"
                && let Some(b) = p["message"]["content"]
                    .items()
                    .iter()
                    .rev()
                    .find(|b| matches!(b.s("type"), "tool_use" | "text"))
            {
                let input = &b["input"];
                let path = input.s("file_path");
                r.note = if b.s("type") == "text" {
                    b.s("text")
                        .lines()
                        .map(str::trim)
                        .find(|s| !s.is_empty())
                        .unwrap_or("")
                        .into()
                } else if !input.s("command").is_empty() {
                    execution::tool_title(input.s("command"), &Value::Null)
                } else if !path.is_empty() {
                    format!(
                        "{} {}",
                        tr(if matches!(b.s("name"), "Edit" | "Write" | "MultiEdit") {
                            "changes"
                        } else {
                            "toolRead"
                        }),
                        file_name(path)
                    )
                } else if let q = first(input.s("query"), input.s("pattern"))
                    && !q.is_empty()
                {
                    format!("{} {q}", tr("search"))
                } else {
                    b.s("name").into()
                };
            }
            return true;
        }
        let id = p.s("tool_use_id");
        if p.s("type") != "system"
            || id.is_empty()
            || !matches!(
                p.s("subtype"),
                "task_started" | "task_progress" | "task_notification"
            )
            || (p.s("task_type") != "local_agent" && self.prior_agent(id, "").is_none())
        {
            return false;
        }
        let r = self.native(id, "", true);
        if r.name.is_empty() {
            r.name = p.s("description").into();
        }
        if p.s("subtype") == "task_notification" {
            if !p.s("summary").is_empty() {
                r.message = p.s("summary").to_owned().into();
            }
            r.settle(
                match p.s("status") {
                    "completed" => "completed",
                    "failed" => "failed",
                    _ => "interrupted",
                },
                now,
                p["usage"]["duration_ms"].as_i64(),
            );
        } else {
            let note = first(p.s("summary"), p.s("last_tool_name"));
            if !note.is_empty() {
                r.note = note.into();
            }
            r.settle("running", now, None);
        }
        true
    }
    pub(super) fn claude_result(&mut self, b: &Value, result: &Value) -> bool {
        let id = b.s("tool_use_id");
        if self.prior_agent(id, "").is_none() {
            return false;
        }
        let now = self.now_ms;
        let r = self.native(id, "", true);
        let alias = first(result.s("agentId"), result.s("agent_id"));
        if !alias.is_empty() {
            r.alias = alias.into();
        }
        if result.s("status") != "async_launched" {
            let text = text_items(&b["content"]);
            if !text.is_empty() {
                r.message = text.into();
            }
            r.settle(
                if b.yes("is_error") {
                    "failed"
                } else {
                    "completed"
                },
                now,
                result["totalDurationMs"].as_i64(),
            );
        }
        true
    }
}
