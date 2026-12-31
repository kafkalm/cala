//! Reduce Core pages into virtual-list rows. Only the unfinished boundary of a
//! backwards page needs replay, even when a tool or streamed answer spans pages.
use super::*;
use std::sync::Arc;
mod native;
pub(super) use native::NativeAgent;

/// Prepare folded command outputs on the network worker. Keep the raw
/// control events for the reducer (including page-boundary replay), but
/// avoid copying large UTF-8 strings onto the UI thread.
pub struct EventPage {
    pub meta: Value,
    pub events: Vec<Frame>,
}
#[derive(Clone)]
pub struct Frame {
    event: Value,
    output: Option<Arc<[u8]>>,
}
impl EventPage {
    pub(crate) fn includes_prompt(&self, key: &str, after: i64, message: &Message) -> bool {
        self.events.iter().any(|frame| {
            let event = &frame.event;
            if !matches!(event.s("kind"), "started" | "message.steered") {
                return false;
            }
            let payload = &event["payload"];
            let operation = payload.s("operation_id");
            if !operation.is_empty() {
                return operation == key;
            }
            // Older peers omit the operation ID. Never match prior history.
            let (text, files) = split_files(payload.s("prompt"));
            event.n("id") > after
                && text == message.text
                && files.len() == message.attachments.len()
                && payload["references"].items() == message.references
        })
    }

    pub(crate) fn changes_context(&self) -> bool {
        self.events.iter().any(|f| {
            matches!(
                f.event.s("kind"),
                "session.cleared" | "session.compact" | "session.agent_switched"
            )
        })
    }
    pub fn read(core: &Core, path: &str) -> anyhow::Result<Self> {
        Ok(Self::from(core.get(path)?))
    }
}
impl From<Value> for EventPage {
    fn from(mut meta: Value) -> Self {
        let raw = meta
            .get_mut("events")
            .and_then(Value::as_array_mut)
            .map(std::mem::take)
            .unwrap_or_default();
        let events = raw
            .into_iter()
            .map(|mut event| {
                let mut output = None;
                if event.s("kind") == "agent.frame"
                    && event["payload"].s("method") == "item/completed"
                    && let Some(Value::String(text)) =
                        event["payload"]["params"]["item"].get_mut("aggregatedOutput")
                    && let Some(bytes) = compress_log(text)
                {
                    output = Some(bytes);
                    *text = String::new();
                }
                Frame { event, output }
            })
            .collect();
        Self { meta, events }
    }
}
pub(super) fn compress_log(text: &str) -> Option<Arc<[u8]>> {
    use std::io::Read;
    if text.len() < 64 * 1024 {
        return None;
    }
    let mut bytes = Vec::new();
    let mut pack = flate2::read::DeflateEncoder::new(text.as_bytes(), flate2::Compression::fast());
    pack.read_to_end(&mut bytes).ok()?;
    (bytes.len() < text.len() * 3 / 4).then(|| bytes.into())
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Role {
    User,
    Agent,
    Tool,
    #[default]
    Notice,
    Diff,
    Image,
    File,
    Browser,
    Children,
    Subagents,
    Plan,
    Receipt,
}
#[derive(Default, Clone)]
pub struct Message {
    pub event: i64,
    pub source: i64,
    // A completed reply takes the completion ID for list identity. The first
    // provider event still identifies a receipt created while streaming.
    reply_start: i64,
    // A centered read may end its first page mid-stream. Retain just that
    // exact event, never a range that would also match interleaved items.
    seek_event: i64,
    pub references: Vec<Value>,
    // Event at which this row closes a turn. A page may stop on either
    // side of it, but we must never evict only half of a streamed turn.
    closed: i64,
    pub(super) packed: Option<Arc<[u8]>>,
    pub role: Role,
    pub time: String,
    pub text: String,
    pub heading: String,
    pub agent: String,
    pub path: String,
    pub status: String,
    pub schedule_name: String,
    pub schedule_id: String,
    pub subagents: Vec<NativeAgent>,
    pub(super) automation_titles: Option<Arc<HashMap<String, String>>>,
    pub attachments: Vec<String>,
    pub files: Vec<execution::FilePatch>,
    pub command: String,
    pub action: String,
    pub generated: bool,
    pub since: Option<i64>,
    pub interval: Option<(i64, i64)>,
    pub elapsed: Option<i64>,
    pub steps: Vec<Message>,
    pub question: Option<Value>,
    pub reply_to: Option<Box<str>>,
    pub final_answer: bool,
}
impl Message {
    pub(super) fn side(index: usize, role: Role, text: &str, time: &str) -> Self {
        // Local turns have no Core event ID. Keep their copy and rich text
        // controls separate from the main transcript in the same window.
        Self::local(i64::MIN + index as i64, role, text, time)
    }

    pub(super) fn local(event: i64, role: Role, text: &str, time: &str) -> Self {
        Self {
            event,
            source: event,
            role,
            text: text.to_owned(),
            time: time.to_owned(),
            ..Default::default()
        }
    }
    /// A working-set estimate, not RSS. A final answer also references its
    /// file patches, counted just once in the underlying diff steps.
    pub fn bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + self.subagents.iter().map(NativeAgent::bytes).sum::<usize>()
            + self
                .references
                .iter()
                .map(|r| r.s("text").len())
                .sum::<usize>()
            + self.text.capacity()
            + self.command.capacity()
            + self.path.capacity()
            + self.heading.capacity()
            + self.packed.as_ref().map_or(0, |p| p.len())
            + self.steps.iter().map(Self::bytes).sum::<usize>()
            + if self.role == Role::Diff {
                self.files
                    .iter()
                    .map(execution::FilePatch::storage)
                    .sum::<usize>()
            } else {
                0
            }
    }
    pub fn folded(&self) -> bool {
        self.packed.is_some()
    }
    pub fn unfold(&self) -> Option<String> {
        use std::io::Read;
        let mut s = String::new();
        flate2::read::DeflateDecoder::new(self.packed.as_deref()?)
            .read_to_string(&mut s)
            .expect("internally compressed UTF-8");
        Some(s)
    }
    pub fn activity(&self) -> bool {
        matches!(self.role, Role::Tool | Role::Diff)
    }
    pub(super) fn completion_event(&self) -> Option<i64> {
        (self.reply_start != 0).then_some(self.event)
    }
    pub(super) fn receipt_event(&self) -> i64 {
        if self.reply_start != 0 {
            self.reply_start
        } else {
            self.event
        }
    }
    pub(super) fn owns_event(&self, event: i64) -> bool {
        event == self.event
            || event == self.source
            || (event > 0 && (event == self.reply_start || event == self.seek_event))
    }
    pub fn contains(&self, event: i64) -> bool {
        self.owns_event(event)
            || self.subagents.iter().any(|a| a.contains(event))
            || self.steps.iter().any(|m| m.contains(event))
    }
}
#[derive(Default)]
struct Turn {
    start: usize,
    keys: HashMap<String, usize>,
    start_ms: Option<i64>,
    interactions: HashMap<String, Value>,
    waiting: HashSet<String>,
    wait_ms: i64,
    wait_since: Option<i64>,
    acp_segment: String,
    claude_segment: usize,
    last_agent: Option<usize>,
    pending_prompt: Option<usize>,
    steers: Vec<(usize, String)>,
    directives: HashMap<String, String>,
    replaced_summary: String,
    changed: usize,
}
#[derive(Default)]
pub struct Transcript {
    pub rows: Vec<Message>,
    turn: Turn,
    agent: String,
    applied: Value,
    pub first: i64,
    pub last: i64,
    pub ended: bool,
    pub cleared: bool,
    pub older: bool,
    pub prediction_turn: String,
    pub prompts: Vec<usize>,
    native_rows: Vec<usize>,
    command_updates: HashMap<String, i64>,
    head: Vec<Frame>,
    // Slice::centered reads through the requested event, then reads after it.
    // Replay the same boundary if a partial first turn needs an earlier page.
    page_anchor: i64,
    partial: bool,
    clock: String,
    now_ms: Option<i64>,
    compact: Option<(String, bool)>,
    automation_titles: Arc<HashMap<String, String>>,
}
fn text_items(v: &Value) -> String {
    if let Some(s) = v.as_str() {
        return s.into();
    }
    v.items()
        .iter()
        .map(|i| first(i.s("text"), i["content"].s("text")))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}
fn file_name(s: &str) -> &str {
    s.rsplit(['/', '\\']).next().unwrap_or(s)
}
pub(super) fn attachment_parts(path: &str) -> Option<(&str, &str)> {
    let mut parts = path.rsplit(['/', '\\']);
    let name = parts.next()?;
    let hash = parts.next()?;
    (parts.next()?.eq_ignore_ascii_case("attachments")
        && parts.next().is_some()
        && !path.contains('\n')
        && !name.is_empty()
        && hash.len() == 64
        && hash.bytes().all(|c| c.is_ascii_hexdigit()))
    .then_some((hash, name))
}
pub(super) fn split_files(prompt: &str) -> (&str, Vec<String>) {
    let mut text = prompt;
    let mut files = vec![];
    while let Some((before, path)) = text.rsplit_once("\nCala attachment: ") {
        if attachment_parts(path).is_none() {
            break;
        }
        files.push(path.to_string());
        text = before;
    }
    files.reverse();
    (
        if !files.is_empty() && text.trim().is_empty() {
            ""
        } else {
            text
        },
        files,
    )
}
impl Transcript {
    pub(crate) fn compact_id<'a>(&'a self, panel: Option<&'a str>) -> Option<&'a str> {
        let Some((id, active)) = &self.compact else {
            return panel;
        };
        panel
            .filter(|value| *value != id.as_str())
            .or_else(|| (*active && !id.is_empty()).then_some(id.as_str()))
    }
    pub(super) fn pending_reply(&self, index: usize) -> bool {
        !self.ended && index >= self.turn.start
    }
    pub(super) fn live_reply(&self, m: &Message) -> bool {
        !self.ended
            && self
                .turn
                .last_agent
                .and_then(|i| self.rows.get(i))
                .is_some_and(|row| row.event == m.event && row.source == m.source)
    }
    fn put(
        &mut self,
        key: &str,
        role: Role,
        heading: &str,
        value: &str,
        append: bool,
    ) -> &mut Message {
        let i = if let Some(&i) = self.turn.keys.get(key) {
            i
        } else {
            let i = self.rows.len();
            if !key.is_empty() {
                self.turn.keys.insert(key.to_string(), i);
            }
            if role == Role::Subagents {
                self.native_rows.push(i);
            }
            self.rows.push(Message {
                event: self.last,
                role,
                since: self.now_ms,
                agent: self.agent.clone(),
                ..Default::default()
            });
            i
        };
        self.turn.changed = self.turn.changed.min(i);
        let row = &mut self.rows[i];
        row.source = self.last;
        if role == Role::Agent && self.last == self.page_anchor {
            row.seek_event = self.last;
        }
        row.time.clone_from(&self.clock);
        if !heading.is_empty() {
            row.heading = heading.into()
        }
        if append {
            row.text.push_str(value)
        } else if !value.is_empty() {
            row.text = value.into()
        }
        if role == Role::Agent && !row.text.is_empty() {
            if value.contains('\u{e200}') || row.automation_titles.is_some() {
                row.automation_titles = Some(self.automation_titles.clone());
            }
            self.turn.last_agent = Some(i)
        }
        row
    }
    fn prompt(&mut self, kind: &str, payload: &Value) {
        let text = payload.s("prompt");
        let references: Vec<_> = payload["references"]
            .items()
            .iter()
            .filter(|r| !r.s("source_task_id").trim().is_empty() && !r.s("text").trim().is_empty())
            .cloned()
            .collect();
        if text.is_empty() && references.is_empty() {
            return;
        }
        if kind == "started" {
            self.turn.pending_prompt = Some(self.rows.len())
        } else if kind == "message.steered" && !payload.s("turn_id").is_empty() {
            self.turn
                .steers
                .push((self.rows.len(), payload.s("turn_id").into()))
        }
        if let Some(i) = self.turn.last_agent {
            self.rows[i].question = None;
        }
        let (text, files) = split_files(text);
        let row = self.put("", Role::User, "", text, false);
        row.attachments = files;
        row.references = references;
        row.schedule_name = payload.s("schedule_name").into();
        row.schedule_id = payload.s("schedule").into();
    }
    fn finish(&mut self, p: &Value, kind: &str) {
        self.finish_native(kind);
        self.ended = true;
        let start = self.turn.start;
        let elapsed = self
            .turn
            .start_ms
            .zip(self.turn.wait_since.or(self.now_ms))
            .map(|(a, b)| b - a - self.turn.wait_ms)
            .filter(|&x| x >= 0);
        if kind == "completed" {
            self.prediction_turn = p["turn"].s("id").into();
            let summary = p.s("summary").trim();
            let last = self
                .turn
                .last_agent
                .map(|i| self.rows[i].text.trim())
                .unwrap_or("");
            if !summary.is_empty()
                && summary != last
                && summary != self.turn.replaced_summary
                && !(self.agent == "pi" && !last.is_empty() && summary.ends_with(last))
            {
                if let Some((title, body)) = browser_notice(summary) {
                    if body.is_empty() {
                        self.put("", Role::Tool, &title, "", false).status = "completed".into()
                    } else {
                        self.put("", Role::Agent, "", body, false);
                    }
                } else {
                    self.put("", Role::Agent, "", summary, false);
                }
            }
            if let Some(answer) = self.turn.last_agent {
                let mut final_message = std::mem::take(&mut self.rows[answer]);
                final_message.reply_start = final_message.event;
                final_message.event = self.last;
                final_message.elapsed = elapsed;
                final_message.interval = self.turn.start_ms.zip(self.now_ms);
                final_message.question = None;
                // Updating a streamed message leaves it in place. A steer
                // or receipt can already be visible after this reply.
                let mut reply_at = 0;
                let mut keep = Vec::new();
                for (i, mut item) in self.rows.drain(start..).enumerate() {
                    if i + start == answer {
                        reply_at = keep.len();
                        continue;
                    }
                    item.question = None;
                    if item.status == "replaced" {
                        continue;
                    }
                    if item.status == "running" {
                        item.status = "completed".into()
                    }
                    if item.role == Role::Diff {
                        final_message.files.extend_from_slice(&item.files);
                    }
                    if matches!(item.role, Role::Tool | Role::Agent | Role::Diff)
                        && !item.final_answer
                    {
                        final_message.steps.push(item);
                    } else {
                        if !item.final_answer
                            && matches!(
                                item.role,
                                Role::Receipt
                                    | Role::Plan
                                    | Role::File
                                    | Role::Browser
                                    | Role::Image
                            )
                        {
                            final_message.steps.push(Message {
                                event: item.event,
                                source: item.source,
                                role: item.role,
                                heading: item.heading.clone(),
                                status: item.status.clone(),
                                text: if matches!(item.role, Role::Plan | Role::Receipt) {
                                    item.text.clone()
                                } else {
                                    String::new()
                                },
                                ..Default::default()
                            });
                        }
                        keep.push(item)
                    }
                }
                keep.insert(reply_at, final_message);
                if let Some(index) = self.native_rows.last_mut().filter(|i| **i >= start) {
                    // The current turn has at most one group, never folded into steps.
                    *index = start + keep.iter().position(|m| m.role == Role::Subagents).unwrap();
                }
                self.rows.extend(keep);
            }
        } else {
            let title = if kind == "interrupted" {
                tr("interrupted")
            } else {
                kind.to_owned()
            };
            let row = self.put(
                "",
                Role::Tool,
                &title,
                first(p.s("error"), p.s("reason")),
                false,
            );
            row.elapsed = elapsed;
            row.status = kind.into();
        }
        for item in &mut self.rows[start..] {
            if item.status == "running" {
                item.status = kind.into()
            }
            item.question = None;
        }
        if let Some(row) = self.rows[start..].last_mut() {
            row.closed = self.last
        }
        let changed = self.turn.changed.min(start);
        self.turn = Turn {
            start: self.rows.len(),
            changed,
            ..Default::default()
        };
    }
    fn plan(&mut self, rows: &Value, desc: &str) {
        let steps = rows
            .items()
            .iter()
            .map(|r| {
                format!(
                    "{} {}",
                    match r.s("status") {
                        "completed" => "✓",
                        "in_progress" | "inProgress" => "◉",
                        _ => "○",
                    },
                    first(r.s("step"), r.s("content"))
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        self.put("plan", Role::Plan, desc, &steps, false);
    }
    fn content(&mut self, key: &str, blocks: &[Value]) {
        for (i, block) in blocks.iter().enumerate() {
            let b = if block.s("type") == "content" {
                &block["content"]
            } else {
                block
            };
            let key = format!("{key}-asset-{i}");
            match b.s("type") {
                "image" | "image_url" => {
                    let data = first(
                        b["source"].s("data"),
                        first(
                            b.s("data"),
                            first(
                                b.s("url"),
                                first(b["source"].s("url"), b["image_url"].s("url")),
                            ),
                        ),
                    );
                    self.put(&key, Role::Image, first(b.s("name"), "image"), data, false)
                        .path = b.s("path").into();
                }
                "resource" => {
                    let r = &b["resource"];
                    let path = r.s("uri").trim_start_matches("file://");
                    let img = r.s("mimeType").starts_with("image/");
                    self.put(
                        &key,
                        if img { Role::Image } else { Role::File },
                        file_name(path),
                        r.s(if img { "blob" } else { "text" }),
                        false,
                    )
                    .path = path.into();
                }
                _ => (),
            }
        }
    }
    pub(super) fn command_revision(&self, thread: &str) -> i64 {
        self.command_updates
            .get(thread)
            .copied()
            .unwrap_or_default()
    }
    fn frame(&mut self, p: &Value, output: &Option<Arc<[u8]>>) {
        let params = &p["params"];
        // Match session_commands in Core, including a withdrawal (empty list).
        let thread = params.s("threadId");
        let event = &params["event"];
        let announcement = match p.s("method") {
            "acp/event" => {
                event.s("method") == "session/update"
                    && event["params"]["update"].s("sessionUpdate") == "available_commands_update"
            }
            "claude/event" => {
                event.s("subtype") == "init"
                    && event["parent_tool_use_id"].is_null()
                    && event["slash_commands"].is_array()
            }
            _ => false,
        };
        if announcement && !thread.is_empty() {
            let latest = self.command_updates.entry(thread.into()).or_default();
            *latest = (*latest).max(self.last);
        }
        let it = &params["item"];
        let turn = params.s("turnId");
        let id = first(params.s("itemId"), it.s("id"));
        let key = if id.is_empty() {
            format!("event-{}", self.last)
        } else {
            format!("{turn}-{id}")
        };
        match p.s("method") {
            "item/agentMessage/delta" => {
                // A live tail may consist entirely of one reply's deltas.
                // Render its suffix now. Prepending replays this partial turn,
                // and item/completed replaces the same row with the full text.
                let delta = params.s("delta");
                if self.turn.directives.contains_key(&key)
                    || delta.starts_with(':')
                        && self
                            .turn
                            .keys
                            .get(&key)
                            .is_none_or(|i| self.rows[*i].text.is_empty())
                {
                    let mut pending = self.turn.directives.remove(&key).unwrap_or_default();
                    pending.push_str(delta);
                    if (DIRECTIVE.starts_with(&pending) || pending.starts_with(DIRECTIVE))
                        && !pending.contains('\n')
                    {
                        self.turn.directives.insert(key, pending);
                    } else {
                        let shown =
                            browser_notice(&pending).map_or(pending.as_str(), |(_, body)| body);
                        if !shown.is_empty() {
                            self.put(&key, Role::Agent, "", shown, true);
                        }
                    }
                } else {
                    self.put(&key, Role::Agent, "", delta, true);
                }
            }
            "item/commandExecution/outputDelta" => {
                self.put(&key, Role::Tool, "", params.s("delta"), true);
            }
            "turn/plan/updated" => self.plan(&params["plan"], params.s("explanation")),
            "turn/diff/updated" => {
                let files = execution::split_patch(params.s("diff"));
                self.put("diff", Role::Diff, "", "", false).files = files;
                for row in &mut self.rows[self.turn.start..] {
                    if row.role == Role::Diff && row.source != self.last {
                        row.status = "replaced".into()
                    }
                }
            }
            "item/started" | "item/completed" => {
                let done = p.s("method") == "item/completed";
                let status = if it.s("status") == "failed" || it.n("exitCode") > 0 {
                    "failed"
                } else if done {
                    "completed"
                } else {
                    "running"
                };
                match it.s("type") {
                    "subAgentActivity" | "collabAgentToolCall" => self.codex_agents(params, &key),
                    "agentMessage" => {
                        let acp = format!("acp-{turn}-{}", self.turn.acp_segment);
                        let key = if self.turn.keys.contains_key(&acp) {
                            &acp
                        } else {
                            &key
                        };
                        self.turn.directives.remove(key);
                        let mut value = it.s("text");
                        if let Some((title, body)) = browser_notice(value) {
                            self.turn.replaced_summary = value.into();
                            if body.is_empty() {
                                let msg = self.put(key, Role::Tool, &title, "", false);
                                msg.role = Role::Tool;
                                msg.text.clear();
                                msg.status = "completed".into();
                                return;
                            }
                            value = body;
                        }
                        if !self.turn.acp_segment.is_empty()
                            && let Some(&i) = self.turn.keys.get(&acp)
                        {
                            let old = &self.rows[i].text;
                            if !old.is_empty() && value != old && value.ends_with(old) {
                                self.turn.replaced_summary = value.into();
                                value = "";
                            }
                        }
                        let msg = self.put(key, Role::Agent, "", value, false);
                        msg.final_answer = it.s("phase") == "final_answer";
                        if it.s("delivery") == "async" && !it["questions"].items().is_empty() {
                            msg.question = Some(json!({"turn":turn,"questions":it["questions"]}));
                        }
                    }
                    "userMessage" if !done => self.echo_steer(turn, it["content"][0].s("text")),
                    "userMessage" => (),
                    "fileChange" => {
                        if !self.turn.keys.contains_key("diff") {
                            let msg = self.put(&key, Role::Diff, "", "", false);
                            msg.files = it["changes"]
                                .items()
                                .iter()
                                .map(|f| {
                                    execution::FilePatch::new(f.s("path"), f.s("diff").to_owned())
                                })
                                .collect();
                            msg.status = status.into();
                        }
                    }
                    "imageGeneration" => {
                        let path = first(it.s("path"), it.s("outputPath"));
                        let msg = self.put(
                            &key,
                            Role::Image,
                            first(file_name(path), "image.png"),
                            it.s("result"),
                            false,
                        );
                        msg.generated = true;
                        msg.path = path.into();
                        msg.status = if done && path.is_empty() && msg.text.is_empty() {
                            "failed"
                        } else {
                            status
                        }
                        .into();
                    }
                    "reasoning" if it["summary"].is_null() => (),
                    "" => (),
                    what => {
                        if what == "mcpToolCall" && it.s("tool").starts_with("automations.") {
                            let result = &it["result"]["structuredContent"];
                            let data = result.get("structuredContent").unwrap_or(result);
                            for card in data["automations"]
                                .as_array()
                                .map(Vec::as_slice)
                                .unwrap_or_else(|| std::slice::from_ref(&data["automation"]))
                            {
                                if !card.s("id").is_empty() && card["title"].is_string() {
                                    Arc::make_mut(&mut self.automation_titles)
                                        .insert(card.s("id").into(), card.s("title").into());
                                }
                            }
                        }
                        let blocks = &it["result"]["content"];
                        let msg = self.put(&key, Role::Tool, "", "", false);
                        let command = it.s("command");
                        let action = &it["commandActions"][0];
                        if !command.is_empty() {
                            msg.heading = execution::tool_title(command, action);
                            msg.command = command.into();
                        } else if msg.heading.is_empty()
                            || !it.s("tool").is_empty()
                            || !it.s("query").is_empty()
                        {
                            msg.heading = first(it.s("tool"), first(it.s("query"), what)).into();
                        }
                        if !action.is_null() {
                            msg.action = action.s("type").into()
                        }
                        if let Some(value) = it["aggregatedOutput"].as_str() {
                            msg.text = value.into();
                            msg.packed = output.clone()
                        } else if blocks.is_array() {
                            msg.text = text_items(blocks)
                        }
                        msg.status = status.into();
                        self.content(&key, blocks.items());
                    }
                }
            }
            "claude/event" => self.claude(&params["event"]),
            "acp/event" => self.acp(&params["event"]["params"]["update"], turn),
            "session/update" => self.acp(&params["update"], turn),
            _ if !p.s("type").is_empty() => self.claude(p),
            _ => (),
        }
    }
    fn claude(&mut self, p: &Value) {
        let blocks = &p["message"]["content"];
        if self.claude_progress(p) {
            return;
        }
        let key = format!("claude-{}", self.turn.claude_segment);
        match p.s("type") {
            "stream_event" => {
                let delta = p["event"]["delta"].s("text");
                if !delta.is_empty() {
                    self.put(&key, Role::Agent, "", delta, true);
                }
            }
            "assistant" => {
                let value = text_items(blocks);
                if !value.is_empty() {
                    self.put(&key, Role::Agent, "", &value, false);
                }
                self.turn.claude_segment += 1;
                self.content(&key, blocks.items());
                for b in blocks.items().iter().filter(|b| b.s("type") == "tool_use") {
                    let input = &b["input"];
                    let path = input.s("file_path");
                    match b.s("name") {
                        "Agent" | "Task" => self.claude_spawn(b),
                        "TodoWrite" => self.plan(&input["todos"], ""),
                        "Edit" | "Write" | "MultiEdit" => {
                            let edits = if input["edits"].is_array() {
                                input["edits"].items()
                            } else {
                                std::slice::from_ref(input)
                            };
                            let mut patch = String::new();
                            for edit in edits {
                                for (prefix, text) in [
                                    ('-', edit.s("old_string")),
                                    ('+', first(edit.s("new_string"), edit.s("content"))),
                                ] {
                                    for line in text.lines() {
                                        patch.push(prefix);
                                        patch.push_str(line);
                                        patch.push('\n')
                                    }
                                }
                            }
                            self.put(b.s("id"), Role::Diff, path, "", false).files =
                                vec![execution::FilePatch::new(path, patch)];
                        }
                        name => {
                            let command = input.s("command");
                            let title = if !command.is_empty() {
                                execution::tool_title(command, &Value::Null)
                            } else if !path.is_empty() {
                                format!("{} {}", tr("toolRead"), file_name(path))
                            } else {
                                first(input.s("query"), name).to_string()
                            };
                            let msg = self.put(b.s("id"), Role::Tool, &title, "", false);
                            msg.command = command.into();
                            msg.status = "running".into();
                            if name == "Read" {
                                msg.action = "read".into()
                            }
                        }
                    }
                }
            }
            "user" => {
                for b in blocks
                    .items()
                    .iter()
                    .filter(|b| b.s("type") == "tool_result")
                {
                    let id = b.s("tool_use_id");
                    if self.claude_result(b, &p["tool_use_result"]) {
                        continue;
                    }
                    if !self
                        .turn
                        .keys
                        .get(id)
                        .is_some_and(|i| self.rows[*i].role == Role::Diff)
                    {
                        self.put(id, Role::Tool, "", &text_items(&b["content"]), false)
                            .status = if b.yes("is_error") {
                            "failed"
                        } else {
                            "completed"
                        }
                        .into();
                    }
                    self.content(id, b["content"].items())
                }
            }
            _ => (),
        }
    }
    fn acp(&mut self, u: &Value, turn: &str) {
        let pi = &u["_meta"]["pi"];
        if pi.s("event") == "auto_retry" {
            let msg = self.put("retry", Role::Tool, &tr("retry"), pi.s("error"), false);
            msg.status = if pi.s("phase") == "start" {
                "running"
            } else if pi.yes("success") {
                "replaced"
            } else {
                "failed"
            }
            .into();
            return;
        }
        match u.s("sessionUpdate") {
            "agent_message_chunk" => {
                let key = format!("acp-{turn}-{}", self.turn.acp_segment);
                let text = u["content"].s("text");
                if pi.s("notice") == "auto_retry"
                    || turn.is_empty() && self.agent == "pi" && text.starts_with("**pi v")
                {
                    return;
                }
                if !text.is_empty() {
                    self.put(&key, Role::Agent, "", text, true);
                }
                self.content(
                    &format!("acp-{}", self.last),
                    std::slice::from_ref(&u["content"]),
                );
            }
            "plan" => self.plan(&u["entries"], ""),
            "tool_call" | "tool_call_update" => {
                let key = u.s("toolCallId");
                if self.agent == "pi" && u.s("sessionUpdate") == "tool_call" {
                    self.turn.acp_segment = key.into()
                }
                let output = text_items(&u["content"]);
                let msg = self.put(key, Role::Tool, u.s("title"), &output, false);
                msg.status = match u.s("status") {
                    "" if !msg.status.is_empty() => msg.status.clone(),
                    "" | "pending" | "in_progress" => "running".into(),
                    x => x.into(),
                };
                for (i, d) in u["content"]
                    .items()
                    .iter()
                    .enumerate()
                    .filter(|(_, d)| d.s("type") == "diff")
                {
                    let mut patch = String::new();
                    for (prefix, text) in [('-', d.s("oldText")), ('+', d.s("newText"))] {
                        for line in text.lines() {
                            patch.push(prefix);
                            patch.push_str(line);
                            patch.push('\n')
                        }
                    }
                    self.put(
                        &format!("{key}-diff-{i}"),
                        Role::Diff,
                        d.s("path"),
                        "",
                        false,
                    )
                    .files = vec![execution::FilePatch::new(d.s("path"), patch)];
                }
                self.content(key, u["content"].items())
            }
            _ => (),
        }
    }
    fn reduce(&mut self, events: &[Frame]) -> usize {
        self.turn.changed = self.rows.len();
        for frame in events {
            let e = &frame.event;
            let id = e.n("id");
            if id <= self.last {
                continue;
            }
            if self.first == 0 {
                self.first = id;
                self.partial = self.older
            }
            self.last = id;
            let kind = e.s("kind");
            let p = &e["payload"];
            if matches!(
                kind,
                "session.compact" | "session.compact.turn" | "turn.started"
            ) {
                self.compact = Some((
                    p.s("id").into(),
                    kind == "session.compact.turn"
                        || (kind == "session.compact" && p.s("status") == "running"),
                ));
            }
            if kind == "started" {
                self.partial = false;
                if self.turn.start != self.rows.len() {
                    self.turn = Turn {
                        start: self.rows.len(),
                        changed: self.turn.changed,
                        ..Default::default()
                    };
                }
            }
            if self.partial {
                self.head.push(frame.clone())
            }
            let time = chrono::DateTime::parse_from_rfc3339(e.s("created_at")).ok();
            self.now_ms = time.map(|v| v.timestamp_millis());
            self.clock = time
                .map(|v| v.with_timezone(&chrono::Local).format("%-H:%M").to_string())
                .unwrap_or_default();
            if matches!(kind, "started" | "turn.started" | "session.agent_switched") {
                self.ended = false;
                self.turn.start_ms = self.turn.start_ms.or(self.now_ms);
            }
            if matches!(
                kind,
                "started"
                    | "turn.started"
                    | "session.ready"
                    | "session.agent_switched"
                    | "session.cleared"
                    | "session.compact"
            ) {
                self.prediction_turn.clear()
            }
            match kind {
                "session.ready" | "turn.started" => {
                    let cfg = &p["configuration"];
                    let agent = first(cfg.s("agent"), p.s("agent"));
                    if !agent.is_empty() {
                        self.agent = agent.into()
                    }
                    if kind == "session.ready" && !cfg.is_null() {
                        let old = if p["previous_configuration"].is_null() {
                            &self.applied
                        } else {
                            &p["previous_configuration"]
                        };
                        if !old.is_null()
                            && let Some(label) = configuration_change(old, cfg)
                        {
                            self.put("", Role::Notice, "", &label, false);
                        }
                        self.applied = cfg.clone()
                    }
                }
                "started" | "message.steered" | "session.agent_switched" => {
                    if kind == "session.agent_switched" {
                        self.agent = p.s("to").into()
                    }
                    self.prompt(kind, p);
                }
                "session.external" => {
                    let role = if p.s("role") == "user" {
                        Role::User
                    } else {
                        Role::Agent
                    };
                    self.put("", role, "", p.s("text"), false);
                    if let Some(i) = self.turn.pending_prompt.as_mut() {
                        let last = self.rows.len() - 1;
                        if *i < last {
                            self.rows.swap(*i, last);
                            if self.turn.last_agent == Some(last) {
                                self.turn.last_agent = None
                            }
                            self.turn.changed = self.turn.changed.min(*i);
                            *i = last;
                        }
                    }
                }
                "session.child" => {
                    let child = first(p.s("task_id"), p.s("child_task_id"));
                    if !child.is_empty() {
                        let msg = self.put("children", Role::Children, "", "", false);
                        if !msg.attachments.iter().any(|x| x == child) {
                            msg.attachments.push(child.into())
                        }
                    }
                }
                "request.pending" => {
                    self.turn
                        .interactions
                        .insert(p.s("id").into(), p["interaction"].clone());
                    if p["blocking"] != 0 && p["interaction"]["blocking"] != false {
                        self.turn.waiting.insert(p.s("id").into());
                        self.turn.wait_since = self.turn.wait_since.or(self.now_ms)
                    }
                }
                "request.answered" | "request.expired" => {
                    if self.turn.waiting.remove(p.s("id"))
                        && self.turn.waiting.is_empty()
                        && let Some((a, b)) = self.turn.wait_since.take().zip(self.now_ms)
                    {
                        self.turn.wait_ms += b - a
                    }
                    let q = self.turn.interactions.remove(p.s("id")).unwrap_or_default();
                    if kind == "request.answered" {
                        let (status, text) = super::requests::receipt(&q, &p["reply"]);
                        let row = self.put("", Role::Receipt, &tr(status), &text, false);
                        row.status = status.into();
                        row.reply_to = Some(p.s("id").into());
                    }
                }
                "agent.frame" => self.frame(p, &frame.output),
                "completed" | "failed" | "interrupted" => {
                    self.finish(p, kind);
                    self.partial = false;
                }
                "session.cleared" => {
                    self.cleared = true;
                    self.put("", Role::Notice, "", &tr("contextCleared"), false);
                }
                "session.compact" => {
                    let text = match p.s("status") {
                        "running" => tr("compacting"),
                        "succeeded" => tr("compacted"),
                        "cancelled" => tr("cancelled"),
                        _ => first(p.s("error"), &tr("compactionFailed")).to_owned(),
                    };
                    self.put(
                        &format!("compact-{}", p.s("id")),
                        Role::Notice,
                        "",
                        &text,
                        false,
                    );
                }
                "file.opened" => {
                    let path = p.s("path");
                    let role = if p.s("mime_type").starts_with("image/") {
                        Role::Image
                    } else {
                        Role::File
                    };
                    self.put("", role, file_name(path), "", false).path = path.into();
                }
                "browser.opened" => {
                    self.put(
                        "",
                        Role::Browser,
                        first(p.s("title"), p.s("url")),
                        p.s("url"),
                        false,
                    );
                }
                "provider.account_switched" => {
                    let text = tr("accountSwitched")
                        .replace("{name}", first(p.s("account_name"), p.s("account")));
                    self.put("", Role::Tool, "ChatGPT", &text, false).status = "completed".into();
                }
                "provider.quota_wait" | "provider.quota_resumed" => {
                    if kind == "provider.quota_wait" {
                        let stamp = chrono::DateTime::from_timestamp(p.n("retry_at"), 0)
                            .map(|t| {
                                t.with_timezone(&chrono::Local)
                                    .format("%Y/%m/%d %H:%M:%S")
                                    .to_string()
                            })
                            .unwrap_or_default();
                        self.put(
                            "quota",
                            Role::Tool,
                            "ChatGPT",
                            &tr("quotaWait").replace("{time}", &stamp),
                            false,
                        )
                        .status = "running".into();
                    } else if self.turn.keys.contains_key("quota") {
                        self.put("quota", Role::Tool, "", "", false).status = "completed".into()
                    }
                }
                _ => (),
            }
        }
        let mut changed = self.turn.changed;
        if changed < self.rows.len() && self.rows[changed].activity() {
            while changed > 0 && self.rows[changed - 1].activity() {
                changed -= 1
            }
        }
        self.prompts
            .truncate(self.prompts.partition_point(|i| *i < changed));
        self.prompts.extend(
            self.rows
                .iter()
                .enumerate()
                .skip(changed)
                .filter(|(_, r)| r.role == Role::User)
                .map(|(i, _)| i),
        );
        changed
    }
    pub fn turn_at(&self, index: usize) -> usize {
        self.prompts
            .partition_point(|row| *row <= index)
            .saturating_sub(1)
    }
    pub(super) fn last_closed(&self) -> Option<i64> {
        self.rows
            .iter()
            .rev()
            .find(|m| m.closed != 0)
            .map(|m| m.closed)
    }
    pub(super) fn needs_earlier_for(&self, event: i64) -> bool {
        self.older
            && event >= self.first
            && self
                .head
                .last()
                .is_some_and(|frame| event <= frame.event.n("id"))
    }
    pub fn apply(&mut self, page: &EventPage) -> usize {
        let events = &page.events;
        if self.first == 0 {
            if self.page_anchor == 0
                && let Some(last) = events.last()
            {
                self.page_anchor = last.event.n("id");
            }
            self.older = events.len() == 100 && events[0].event.n("id") > 1;
        }
        self.reduce(events)
    }
    fn translate_rows(&mut self, shift: impl Fn(usize) -> usize + Copy) {
        self.turn.start = shift(self.turn.start);
        self.turn.last_agent = self.turn.last_agent.map(shift);
        self.turn.pending_prompt = self.turn.pending_prompt.map(shift);
        for (i, _) in &mut self.turn.steers {
            *i = shift(*i)
        }
        for i in self.turn.keys.values_mut() {
            *i = shift(*i)
        }
    }

    // Keep some slack between the eviction and refill thresholds. Counts
    // cover small messages, bytes cover folded logs and file patches.
    fn surplus(&self) -> Option<(usize, usize)> {
        let n = self.rows.len();
        let bytes = self.rows.iter().map(Message::bytes).sum::<usize>();
        (bytes > 16 * 1024 * 1024 || n > 1024).then(|| {
            (
                n.saturating_sub(640),
                bytes.saturating_sub(10 * 1024 * 1024),
            )
        })
    }
    /// Drop old complete turns before the viewport. Re-read them later
    /// with before=closed+1, which also works for sparse event ids.
    pub fn shed_first(&mut self, limit: usize) -> usize {
        let Some((rows, bytes)) = self.surplus() else {
            return 0;
        };
        let mut freed = 0;
        let mut drop = 0;
        for (i, m) in self
            .rows
            .iter()
            .take(limit.min(self.turn.start))
            .enumerate()
        {
            freed += m.bytes();
            if m.closed != 0 {
                drop = i + 1;
                if drop >= rows && freed >= bytes {
                    break;
                }
            }
        }
        if drop == 0 {
            return 0;
        }
        self.first = self.rows[drop - 1].closed + 1;
        self.older = true;
        self.head.clear();
        self.partial = false;
        self.rows.drain(..drop);
        for indices in [&mut self.native_rows, &mut self.prompts] {
            indices.drain(..indices.partition_point(|i| *i < drop));
            for i in indices {
                *i -= drop;
            }
        }
        self.translate_rows(|n| n - drop);
        drop
    }
    /// Truncating at a completed turn gives the forward reducer the
    /// same empty state it would have after processing that event.
    pub fn shed_last(&mut self, keep: usize) -> usize {
        let Some((rows, bytes)) = self.surplus() else {
            return 0;
        };
        let n = self.rows.len();
        let mut freed = 0;
        let mut end = n;
        for (i, m) in self
            .rows
            .iter()
            .enumerate()
            .skip(keep.saturating_sub(1))
            .rev()
        {
            if m.closed != 0 {
                end = i + 1;
                if n - end >= rows && freed >= bytes {
                    break;
                }
            }
            freed += m.bytes();
        }
        if end == n {
            return 0;
        }
        self.last = self.rows[end - 1].closed;
        self.agent.clone_from(&self.rows[end - 1].agent);
        self.compact = None;
        self.applied = Value::Null;
        self.prediction_turn.clear();
        self.rows.truncate(end);
        for indices in [&mut self.native_rows, &mut self.prompts] {
            indices.truncate(indices.partition_point(|i| *i < end));
        }
        self.turn = Turn {
            start: end,
            ..Default::default()
        };
        self.ended = true;
        self.partial = false;
        self.head.retain(|e| e.event.n("id") <= self.last);
        n - end
    }
    /// Return the replaced prefix and its new size so the visual anchor survives.
    pub fn prepend(&mut self, page: &EventPage) -> (usize, usize) {
        let (removed, added, _) = self.prepend_with_updates(page);
        (removed, added)
    }
    /// The third result contains retained rows whose expanded history changed.
    pub(super) fn prepend_with_updates(&mut self, page: &EventPage) -> (usize, usize, Vec<usize>) {
        let events = &page.events;
        if events.is_empty() {
            self.older = false;
            return (0, 0, vec![]);
        }
        let mut prev = Self {
            page_anchor: self.page_anchor,
            ..Default::default()
        };
        prev.apply(page);
        let cut = self.head.last().map_or(0, |e| e.event.n("id"));
        let removed = self.rows.iter().take_while(|m| m.event <= cut).count();
        let had_tail = cut < self.last;
        prev.reduce(&self.head);
        if !had_tail {
            let added = prev.rows.len();
            *self = prev;
            return (removed, added, vec![]);
        }
        for (thread, id) in prev.command_updates {
            self.command_updates.entry(thread).or_insert(id);
        }
        self.compact = self.compact.take().or(prev.compact);
        self.cleared |= prev.cleared;
        self.head = prev.head;
        self.first = prev.first;
        self.older = prev.older;
        let added = prev.rows.len();
        self.rows.splice(..removed, prev.rows);
        let shift = |i: usize| i.saturating_sub(removed) + added;
        self.translate_rows(shift);
        let split = prev.native_rows.len();
        for (prefix, tail) in [
            (prev.native_rows, &mut self.native_rows),
            (prev.prompts, &mut self.prompts),
        ] {
            let mut merged = prefix;
            merged.extend(tail.iter().copied().filter(|i| *i >= removed).map(shift));
            *tail = merged;
        }
        let updated = self.relink_native(split);
        (removed, added, updated)
    }
}

const DIRECTIVE: &str = "::browser-complete{title=";
fn browser_notice(text: &str) -> Option<(String, &str)> {
    let (line, body) = text.split_once('\n').unwrap_or((text, ""));
    let quote = line.trim_end().strip_prefix(DIRECTIVE)?.strip_suffix('}')?;
    let title = serde_json::from_str::<String>(quote).ok()?;
    (!title.is_empty()).then(|| (title, body.trim_start()))
}
fn configuration_change(from: &Value, to: &Value) -> Option<String> {
    let speed = from["service_tier"] != to["service_tier"];
    let permission = from["permission_mode"] != to["permission_mode"];
    let describe = |v: &Value| {
        let model = v.s("model");
        let reasoning = v.s("reasoning_effort");
        let mut parts = vec![
            agent_name(v.s("agent")).to_string(),
            if model.is_empty() || model == "default" {
                tr("defaultModel")
            } else {
                model.into()
            },
            if reasoning.is_empty() {
                tr("automaticEffort")
            } else {
                forms::effort(reasoning)
            },
        ];
        if speed {
            parts.push(speed_label(v.s("service_tier")))
        }
        if from["context_window"] != to["context_window"] {
            let tokens = v.n("context_window");
            parts.push(if tokens == 0 {
                "Auto".to_owned()
            } else if tokens >= 1_000_000 {
                format!("{}M", tokens as f64 / 1e6)
            } else {
                format!("{}k", tokens as f64 / 1e3)
            });
        }
        if permission {
            parts.push(forms::permission_text(v.s("permission_mode")))
        }
        parts
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    };
    let before = describe(from);
    let after = describe(to);
    (before != after).then(|| format!("{before} → {after}"))
}
impl Transcript {
    // The steer acknowledgement is allowed to race the provider's queued
    // output. Move the original user bubble to the echo without changing its ID.
    fn echo_steer(&mut self, turn: &str, prompt: &str) {
        let (text, files) = split_files(prompt);
        let Some(at) = self.turn.steers.iter().position(|(i, t)| {
            t == turn && self.rows[*i].text == text && self.rows[*i].attachments == files
        }) else {
            return;
        };
        let (i, _) = self.turn.steers.remove(at);
        if i + 1 == self.rows.len() {
            return;
        }
        let question = self.rows.remove(i);
        self.rows.push(question);
        let shift = |slot: &mut usize| {
            if *slot > i {
                *slot -= 1
            }
        };
        if let Some(index) = self.native_rows.last_mut() {
            shift(index);
        }
        for (j, _) in &mut self.turn.steers {
            shift(j)
        }
        for slot in self.turn.keys.values_mut() {
            shift(slot)
        }
        if let Some(slot) = &mut self.turn.last_agent {
            shift(slot)
        }
        self.turn.changed = self.turn.changed.min(i)
    }
    pub fn working(&self) -> Option<(usize, i64)> {
        if self.ended || self.turn.wait_since.is_some() {
            return None;
        }
        let start = self.turn.start_ms? + self.turn.wait_ms;
        let i = self.rows[self.turn.start..]
            .iter()
            .rposition(|row| row.activity() && row.status != "replaced")?;
        Some((self.turn.start + i, start))
    }
    pub fn group_start(&self, i: usize) -> usize {
        let mut start = i;
        while start > 0 && self.rows[start - 1].activity() {
            start -= 1
        }
        start
    }
}

#[cfg(test)]
mod tests {
    use super::{Transcript, Value, json, tr};
    macro_rules! page {($($tt:tt)*)=>{super::EventPage::from(json!($($tt)*))}}
    fn event(id: i64, kind: &str, p: Value) -> Value {
        json!({"id":id,"kind":kind,"payload":p})
    }
    fn frame(id: i64, method: &str, params: Value) -> Value {
        event(id, "agent.frame", json!({"method":method,"params":params}))
    }
    #[test]
    fn compact_panel_retry_and_terminal_status() {
        let mut t = Transcript::default();
        assert_eq!(t.compact_id(Some("first")), Some("first"));
        t.apply(&page!({"events":[event(1,"session.compact",json!({"id":"first","status":"running"}))]}));
        assert_eq!(t.compact_id(None), Some("first"));
        t.apply(&page!({"events":[event(2,"session.compact.turn",json!({"id":"first"})),event(3,"session.compact",json!({"id":"first","status":"cancelled","error":"stopped"}))]}));
        assert_eq!(t.rows.len(), 1);
        assert_eq!(t.rows[0].text, tr("cancelled"));
        assert_eq!(t.compact_id(Some("first")), None);
        assert_eq!(t.compact_id(Some("retry")), Some("retry"));
        t.apply(&page!({"events":[event(4,"session.compact.turn",json!({"id":"retry"}))]}));
        assert_eq!(t.compact_id(None), Some("retry"));
        t.apply(&page!({"events":[event(5,"turn.started",json!({}))]}));
        assert_eq!(t.compact_id(None), None);
    }

    #[test]
    fn attachment_only_and_capacity_changes() {
        let path = format!("/tmp/attachments/{}/photo.png", "f".repeat(64));
        let mut t = Transcript::default();
        t.apply(&page!({"events":[event(1,"started",json!({"prompt":format!("  \nCala attachment: {path}"),"schedule_name":"daily"}))]}));
        assert!(t.rows[0].text.is_empty());
        assert_eq!(t.rows[0].attachments, [path]);
        assert_eq!(t.rows[0].schedule_name, "daily");
        let a = json!({"agent":"codex"});
        let b = json!({"agent":"codex","context_window":128000});
        let c = json!({"agent":"codex","context_window":1500000});
        let change = super::configuration_change(&a, &b).unwrap();
        assert!(change.contains("Auto") && change.ends_with("128k"));
        assert!(
            super::configuration_change(&b, &c)
                .unwrap()
                .ends_with("1.5M")
        );
        assert_eq!(
            super::configuration_change(&a, &json!({"agent":"codex","context_window":null})),
            None
        );
    }

    #[test]
    fn native_codex_wait_and_followup_preserve_history() {
        let mut t = Transcript::default();
        let item = |id, it| frame(id, "item/completed", json!({"item":it}));
        let activity = |id, kind| {
            item(
                id,
                json!({"type":"subAgentActivity","agentThreadId":"a","kind":kind,"agentPath":"/root/review","model":"gpt"}),
            )
        };
        t.apply(&page!({"events":[event(1,"started",json!({"prompt":"Review"})),event(2,"session.child",json!({"task_id":"peer"})),activity(3,"started"),
        item(4,json!({"type":"collabAgentToolCall","receiverThreadIds":["a"],"status":"completed","tool":"spawnAgent","prompt":"Check"})),
        item(5,json!({"type":"collabAgentToolCall","receiverThreadIds":["a"],"status":"completed","tool":"wait"}))]}));
        assert_eq!(t.rows[2].subagents[0].status, "running");
        t.apply(&page!({"events":[item(6,json!({"type":"collabAgentToolCall","tool":"wait","agentsStates":{"a":{"status":"completed","message":"Approved"}}})),
        event(7,"completed",json!({"summary":"Done"})),event(8,"started",json!({})),activity(9,"interacted"),event(10,"interrupted",json!({}))]}));
        assert_eq!(t.rows[1].role, super::Role::Children);
        assert_eq!(t.rows[2].subagents[0].prompt.as_str(), "Check");
        let next = &t.rows[4].subagents[0];
        assert_eq!(next.name, "review");
        assert_eq!(next.status, "interrupted");
        assert!(next.prompt.is_empty() && next.message.is_empty());
        assert_eq!(next.previous.as_ref().unwrap().message.as_str(), "Approved");
    }

    #[test]
    fn prepend_relinks_retained_native_rounds_after_tool_folding() {
        let call = |id, tool, status, prompt, message| {
            frame(
                id,
                "item/completed",
                json!({"item":{
                    "type":"collabAgentToolCall","tool":tool,"prompt":prompt,"status":"completed",
                    "agentsStates":{"a":{"status":status,"message":message}}
                }}),
            )
        };
        let events = vec![
            event(1, "started", json!({"prompt":"Review"})),
            call(2, "spawnAgent", "running", "Check", ""),
            call(3, "wait", "completed", "", "Approved"),
            event(4, "completed", json!({"summary":"One"})),
            event(5, "started", json!({"prompt":"Follow"})),
            frame(
                6,
                "item/completed",
                json!({"item":{"type":"commandExecution","command":"date"}}),
            ),
            call(7, "followupTask", "completed", "Again", "Second"),
            event(8, "completed", json!({"summary":"Two"})),
            event(9, "started", json!({"prompt":"Finish"})),
            call(10, "followupTask", "running", "Last", ""),
        ];
        let mut sequential = Transcript::default();
        sequential.apply(&page!({"events":events}));
        let mut paged = Transcript::default();
        paged.apply(&page!({"events":&events[4..]}));
        let (removed, added, updated) = paged.prepend_with_updates(&page!({"events":&events[..4]}));
        assert_eq!((removed, added), (0, 3));
        assert_eq!(updated, [4, 7]);
        assert_eq!(paged.native_rows, sequential.native_rows);
        let history = |t: &Transcript| {
            let last = &t.rows[7].subagents[0];
            std::iter::successors(Some(last), |r| r.previous.as_deref())
                .map(|r| (r.round, r.prompt.to_string(), r.message.to_string()))
                .collect::<Vec<_>>()
        };
        assert_eq!(history(&paged), history(&sequential));
        assert_eq!(history(&paged)[2], (1, "Check".into(), "Approved".into()));
        paged.apply(&page!({"events":[call(11,"wait","completed","","Final")]}));
        assert_eq!(paged.rows[7].subagents[0].message.as_str(), "Final");
    }

    #[test]
    fn prepend_recovers_claude_resume_alias_without_replacing_new_prompt() {
        let claude = |id, e| frame(id, "claude/event", json!({"event":e}));
        let spawn = |id, key, input| {
            claude(
                id,
                json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":key,"name":"Agent","input":input}]}}),
            )
        };
        let mut t = Transcript::default();
        t.apply(&page!({"events":[event(4,"started",json!({})),spawn(5,"b",json!({"resume":"ext","prompt":"Again"}))]}));
        t.prepend(&page!({"events":[spawn(1,"a",json!({"description":"Review","model":"sonnet","prompt":"First"})),
            claude(2,json!({"type":"user","tool_use_result":{"agentId":"ext"},"message":{"content":[{"type":"tool_result","tool_use_id":"a","content":"OK"}]}})),
            event(3,"completed",json!({"summary":"Done"}))]}));
        let next = &t.rows[2].subagents[0];
        assert_eq!(next.round, 2);
        assert_eq!(next.name, "Review");
        assert_eq!(next.model, "sonnet");
        assert_eq!(next.prompt.as_str(), "Again");
        assert_eq!(next.previous.as_ref().unwrap().message.as_str(), "OK");
    }

    #[test]
    fn claude_background_resume_is_not_a_parent_message() {
        let mut t = Transcript::default();
        let claude = |id, e| frame(id, "claude/event", json!({"event":e}));
        let spawn = |id, key, input| {
            claude(
                id,
                json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":key,"name":"Agent","input":input}]}}),
            )
        };
        t.apply(&page!({"events":[spawn(1,"a",json!({"description":"Audit","prompt":"Test","model":"sonnet"})),
            claude(2,json!({"type":"stream_event","parent_tool_use_id":"a","event":{"delta":{"text":"nested"}}})),
            claude(3,json!({"type":"user","tool_use_result":{"status":"async_launched","agentId":"external"},"message":{"content":[{"type":"tool_result","tool_use_id":"a","content":"started"}]}})),
            event(4,"completed",json!({"summary":"parent"}))]}));
        assert_eq!(t.rows.len(), 2);
        assert_eq!(t.rows[1].text, "parent");
        let changed=t.apply(&page!({"events":[claude(5,json!({"type":"system","subtype":"task_notification","tool_use_id":"a","status":"completed","summary":"OK","usage":{"duration_ms":12000}})),
            event(6,"started",json!({})),spawn(7,"b",json!({"resume":"external","prompt":"Again"}))]}));
        assert_eq!(changed, 0);
        assert_eq!(t.rows[0].subagents[0].elapsed, Some(12000));
        let resumed = &t.rows[2].subagents[0];
        assert_eq!(resumed.round, 2);
        assert_eq!(resumed.name, "Audit");
        assert_eq!(resumed.previous.as_ref().unwrap().message.as_str(), "OK");
    }

    #[test]
    fn structured_automation_title_survives_completion() {
        let text = "\u{e200}genui\u{e202}{\"display_automation\":{\"id\":\"a\"}}\u{e201}";
        let mut t = Transcript::default();
        t.apply(&page!({"events":[frame(1,"item/completed",json!({"item":{"type":"mcpToolCall","tool":"automations.create","result":{"structuredContent":{"structuredContent":{"automation":{"id":"a","title":"Daily"}}}}}})),
        frame(2,"item/completed",json!({"item":{"type":"agentMessage","text":text}})),event(3,"completed",json!({"summary":text}))]}));
        assert_eq!(t.rows[0].text, text);
        assert_eq!(t.rows[0].answer_preview(), "Daily");
    }

    #[test]
    fn directives_split_across_frames_only_render_after_complete() {
        let mut t = Transcript::default();
        let completion = r#"::browser-complete{title="已查验 \"中文\""}"#;
        t.apply(
            &page!({"events":[event(1,"started",json!({"prompt":"检查链接"})),
            frame(2,"item/agentMessage/delta",json!({"itemId":"a","delta":"::brow"})),
            frame(3,"item/agentMessage/delta",json!({"itemId":"a","delta":&completion[6..]}))]}),
        );
        assert_eq!(t.rows.len(), 1);
        let text = format!("{}\n\n已完成", completion);
        t.apply(&page!({"events":[
            frame(4,"item/completed",json!({"item":{"id":"a","type":"agentMessage","text":completion}})),
            frame(5,"item/completed",json!({"item":{"id":"b","type":"agentMessage","text":text}})),
            event(6,"completed",json!({"summary":text}))]}));
        assert_eq!(t.rows.len(), 2);
        assert_eq!(t.rows[1].text, "已完成");
        assert_eq!(t.rows[1].steps[0].heading, "已查验 \"中文\"");
    }
    #[test]
    fn completion_keeps_the_position_of_the_streamed_reply() {
        let mut t = Transcript::default();
        t.apply(&page!({"events":[event(1,"started",json!({"prompt":"核对"})),
            frame(2,"item/agentMessage/delta",json!({"itemId":"msg","turnId":"A","delta":"检查中"})),
            event(3,"message.steered",json!({"turn_id":"A","prompt":"补充"}))]}));
        assert_eq!(t.prompts, [0, 2]);
        t.apply(&page!({"events":[
            frame(4,"item/completed",json!({"turnId":"A","item":{"id":"msg","type":"agentMessage","text":"已核对"}})),
            event(5,"completed",json!({"summary":"已核对"}))]}));
        assert_eq!(t.prompts, [0, 2]);
        assert_eq!([0, 1, 2].map(|i| t.turn_at(i)), [0, 0, 1]);
        assert_eq!(t.rows[1].text, "已核对");
        assert_eq!(t.last_closed(), Some(5));
        assert_eq!(t.rows[2].closed, 5);
    }
    #[test]
    fn steered_message_waits_for_its_echo_without_losing_pending_tools() {
        let mut t = Transcript::default();
        t.apply(&page!({"events":[event(1,"started",json!({"prompt":"计算"})),
            event(2,"message.steered",json!({"turn_id":"A","prompt":"补充"})),
            frame(3,"item/started",json!({"turnId":"A","item":{"id":"pending","type":"commandExecution","command":"date"}})),
            frame(4,"item/started",json!({"turnId":"A","item":{"type":"userMessage","content":[{"text":"补充"}]}})),
            frame(5,"item/commandExecution/outputDelta",json!({"turnId":"A","itemId":"pending","delta":"今天"})),
            frame(6,"item/completed",json!({"turnId":"A","item":{"id":"pending","type":"commandExecution","exitCode":0}}))
        ]}));
        assert_eq!(t.prompts, [0, 2]);
        assert_eq!(t.rows[2].event, 2);
        assert_eq!(t.rows[1].text, "今天");
        assert_eq!(t.rows[1].heading, format!("{} date", tr("toolRun")));
    }
    #[test]
    fn completed_diff_supersedes_duplicate_patches() {
        let mut t = Transcript::default();
        t.apply(&page!({"events":[event(1,"started",json!({"prompt":"修复"})),
            frame(2,"item/completed",json!({"item":{"id":"f","type":"fileChange","changes":[{"path":"x","diff":"+1"}]}})),
            frame(3,"turn/diff/updated",json!({"diff":"diff --git a/x b/x\n@@ -0,0 +1 @@\n+1\n"})),
            event(4,"completed",json!({"summary":"OK"}))]}));
        assert_eq!(t.rows[1].files.len(), 1);
        assert_eq!(t.rows[1].steps.len(), 1);
        assert_eq!(t.rows[1].steps[0].event, 3);
    }
    #[test]
    fn quote_only_prompts_survive_resume_and_steering() {
        let mut t = Transcript::default();
        let quote = json!({"source_task_id":"from","source_event_id":23,"text":"  snapshot  "});
        t.apply(&page!({"events":[
            event(1,"started",json!({"references":[null,{"text":"bad"},quote],"schedule_name":"daily"})),
            event(2,"session.external",json!({"role":"user","text":"history"})),
            event(3,"message.steered",json!({"turn_id":"a","references":[quote]})),
            event(4,"message.steered",json!({"references":[{"source_task_id":"a","text":" "}]}))
        ]}));
        assert_eq!(t.prompts, [0, 1, 2]);
        assert_eq!(t.rows[1].schedule_name, "daily");
        for m in &t.rows[1..] {
            assert!(m.text.is_empty());
            assert_eq!(m.references, std::slice::from_ref(&quote));
        }
    }
    #[test]
    fn only_completed_answers_are_fork_points() {
        let mut t = Transcript::default();
        t.apply(&page!({"events":[
            event(1,"started",json!({"prompt":"first"})),
            event(2,"completed",json!({"summary":"answer"})),
            event(3,"started",json!({"prompt":"next"})),
            frame(4,"item/completed",json!({"item":{"id":"m","type":"agentMessage","text":"partial"}})),
            event(5,"request.pending",json!({"id":"q","interaction":{"blocking":true}}))
        ]}));
        assert!(!t.pending_reply(1));
        assert!(t.pending_reply(3));
        t.apply(&page!({"events":[event(6,"interrupted",json!({}))]}));
        assert!(!t.pending_reply(3));
        assert_eq!(
            t.rows
                .iter()
                .filter_map(|m| m.completion_event())
                .collect::<Vec<_>>(),
            [2]
        );
    }
    #[test]
    fn centered_stream_jump_and_receipt_survive_an_interleaved_completion() {
        let mut t = Transcript::default();
        t.apply(&page!({"events":[
            event(10,"started",json!({"prompt":"review"})),
            frame(11,"item/agentMessage/delta",json!({"itemId":"a","delta":"one"})),
            event(13,"message.steered",json!({"prompt":"more"})),
            frame(17,"item/agentMessage/delta",json!({"itemId":"a","delta":" two"}))
        ]}));
        let receipt = t.rows[1].event;
        let source = t.rows[1].source;
        assert_eq!((receipt, source), (11, 17));
        t.apply(&page!({"events":[
            frame(20,"item/completed",json!({"item":{"id":"a","type":"agentMessage","text":"one two three"}})),
            event(22,"completed",json!({"summary":"one two three"}))
        ]}));
        let answer = &t.rows[1];
        assert_eq!((answer.event, answer.source), (22, 20));
        assert_eq!(answer.receipt_event(), receipt);
        assert!(answer.owns_event(source));
        assert!(!answer.contains(13));
        assert!(t.rows[2].contains(13));
    }
    #[test]
    fn reopening_mid_reply_streams_before_completion_and_backfills_once() {
        let delta = |i, text: &str| {
            frame(
                i,
                "item/agentMessage/delta",
                json!({"turnId":"t","itemId":"m","delta":text}),
            )
        };
        let tail: Vec<_> = (101..=200).map(|i| delta(i, "文")).collect();
        let mut t = Transcript::default();
        t.apply(&page!({"events":tail}));
        assert!(t.older);
        assert_eq!(t.rows.len(), 1);
        assert!(t.live_reply(&t.rows[0]));
        assert_eq!(t.rows[0].text, "文".repeat(100));
        t.apply(&page!({"events":[delta(201, "末")]}));
        assert_eq!(t.rows[0].text, format!("{}末", "文".repeat(100)));
        t.prepend(&page!({"events":[
            event(98,"started",json!({"prompt":"开始"})),
            frame(99,"item/started",json!({"turnId":"t","item":{"id":"m","type":"agentMessage"}})),
            delta(100, "首")
        ]}));
        let full = format!("首{}末", "文".repeat(100));
        assert_eq!(t.rows.len(), 2);
        assert_eq!(t.rows[1].text, full);
        assert!(t.rows[1].owns_event(200));
        t.apply(&page!({"events":[
            frame(202,"item/completed",json!({"turnId":"t","item":{"id":"m","type":"agentMessage","text":full}})),
            event(203,"completed",json!({"summary":full}))
        ]}));
        assert_eq!(t.rows.len(), 2);
        assert_eq!(t.rows[1].text, full);
        assert!(t.rows[1].steps.is_empty());
        assert!(t.rows[1].owns_event(200));
    }
    #[test]
    fn centered_delta_replays_only_the_incomplete_leading_turn() {
        let mut t = Transcript::default();
        let events: Vec<_> = (101..=200)
            .map(|id| {
                frame(
                    id,
                    "item/agentMessage/delta",
                    json!({"itemId":"m","delta":"x"}),
                )
            })
            .collect();
        t.apply(&page!({"events":events}));
        t.apply(&page!({"events":[
            frame(201,"item/completed",json!({"item":{"id":"m","type":"agentMessage","text":"done"}})),
            event(202,"completed",json!({"summary":"done"}))
        ]}));
        // The matching item snapshot is enough without the start of the turn.
        assert_eq!(t.rows.len(), 1);
        assert_eq!(t.rows[0].text, "done");
        assert!(t.rows[0].steps.is_empty());
        assert!(t.rows[0].owns_event(200));
        t.prepend(&page!({"events":[event(100,"started",json!({"prompt":"start"}))]}));
        assert!(t.rows.last().unwrap().owns_event(200));
        assert!(!t.needs_earlier_for(200));
    }
    #[test]
    fn missing_reference_in_a_complete_turn_does_not_backfill_the_session() {
        let mut t = Transcript::default();
        let events: Vec<_> = (501..=600)
            .map(|id| event(id, "started", json!({"prompt":"turn"})))
            .collect();
        t.apply(&page!({"events":events}));
        assert!(t.older);
        assert!(!t.needs_earlier_for(499));
        assert!(!t.needs_earlier_for(550));
    }
    #[test]
    fn stream_collapses_without_repeating_final() {
        let mut t = Transcript::default();
        let page = page!({"events":[event(1,"started",json!({"prompt":"你好"})),frame(4,"item/agentMessage/delta",json!({"itemId":"m","delta":"行"})),frame(6,"item/completed",json!({"item":{"id":"m","type":"agentMessage","text":"行了"}})),event(9,"completed",json!({"summary":"行了"}))]});
        t.apply(&page);
        t.apply(&page);
        assert_eq!(t.rows.len(), 2);
        assert_eq!(t.rows[1].text, "行了");
        assert!(t.rows[1].contains(6));
        assert_eq!(t.rows[1].source, 6);
        assert_eq!(t.rows[1].completion_event(), Some(9));
        assert!(t.ended);
    }
    #[test]
    fn a_partial_turn_at_the_top_stays_in_place_when_older_events_arrive() {
        use gpui::{ListAlignment, ListOffset, ListState, px};
        let turns: Vec<_> = (1..=104)
            .map(|id| {
                if id % 2 == 1 {
                    event(id, "started", json!({"prompt":format!("用户{id}")}))
                } else {
                    event(id, "completed", json!({"summary":format!("回答{id}")}))
                }
            })
            .collect();
        for prefix in [0, 1] {
            let mut history = Transcript::default();
            history.apply(&page!({"events": &turns[3..103]}));
            assert_eq!(history.rows[0].event, 4);
            let list = ListState::new(history.rows.len() + prefix, ListAlignment::Top, px(440.));
            list.scroll_to(ListOffset {
                item_ix: prefix,
                offset_in_item: px(17.5),
            });
            super::super::session::prepend_history(
                &list,
                &mut history,
                prefix,
                &page!({"events": &turns[..3]}),
            );
            let pos = list.logical_scroll_top();
            assert_eq!(history.rows[pos.item_ix - prefix].event, 4);
            assert_eq!(pos.offset_in_item, px(17.5));
            assert_eq!(history.rows.len() + prefix, list.item_count());
        }
    }

    #[test]
    fn split_pages_replay_only_partial_turn() {
        let mut events = Vec::new();
        for turn in 0..85 {
            let id = turn * 6 + 1;
            events.push(event(
                id,
                "started",
                json!({"prompt":format!("用户{turn}")}),
            ));
            events.push(frame(
                id + 1,
                "item/completed",
                json!({"item":{"id":"t","type":"commandExecution","command":"ls"}}),
            ));
            events.push(frame(
                id + 2,
                "item/agentMessage/delta",
                json!({"itemId":"m","delta":"完"}),
            ));
            events.push(frame(
                id + 3,
                "item/agentMessage/delta",
                json!({"itemId":"m","delta":"成"}),
            ));
            events.push(frame(
                id + 4,
                "item/completed",
                json!({"item":{"id":"m","type":"agentMessage","text":"完成"}}),
            ));
            events.push(event(id + 5, "completed", json!({"summary":"完成"})));
        }
        let mut pages = events.rchunks(100);
        let mut t = Transcript::default();
        t.apply(&page!({"events":pages.next().unwrap()}));
        for page in pages {
            let prev_len = t.rows.len();
            let (n, m) = t.prepend(&page!({"events":page}));
            assert_eq!(t.rows.len(), prev_len - n + m);
        }
        assert_eq!(t.rows.len(), 170);
        assert_eq!(t.prompts.len(), 85);
        for (i, rows) in t.rows.as_chunks::<2>().0.iter().enumerate() {
            assert_eq!(rows[0].text, format!("用户{i}"));
            assert_eq!(rows[1].text, "完成");
            assert_eq!(rows[1].steps.len(), 1);
        }
        assert!(!t.older);
        assert!(t.head.is_empty());
    }
    #[test]
    fn replays_folded_output_over_a_page_boundary() {
        let text = "订单校验 🦀\n".repeat(10_000);
        let first = page!({"events":[
            event(5,"started",json!({"prompt":"检查日志"})),
            frame(7,"item/started",json!({"turnId":"turn","item":{"type":"commandExecution","id":"logs","command":"make check"}})),
            frame(8,"item/commandExecution/outputDelta",json!({"turnId":"turn","itemId":"logs","delta":"未完成"}))]});
        let mut events = vec![
            frame(
                11,
                "item/completed",
                json!({"turnId":"turn","item":{"id":"logs","type":"commandExecution","aggregatedOutput":text}}),
            ),
            event(12, "completed", json!({"summary":"完成"})),
        ];
        for n in 13..111 {
            events.push(event(n, "ignored", Value::Null));
        }
        let mut transcript = Transcript::default();
        transcript.apply(&page!({"events":events}));
        assert!(transcript.older);
        transcript.prepend(&first);
        assert!(!transcript.older);
        assert_eq!(transcript.rows.len(), 2);
        let step = &transcript.rows[1].steps[0];
        assert_eq!(step.command, "make check");
        assert!(step.folded());
        assert_eq!(step.unfold().unwrap(), text);
    }
    #[test]
    fn bounded_pages_restore_sparse_events_in_both_directions() {
        let mut events = Vec::new();
        for turn in 0..1351 {
            let id = turn * 13 + 4;
            events.push(event(id, "started", json!({"prompt":turn.to_string()})));
            events.push(frame(id+1,"item/completed",json!({"item":{"id":"r","type":"commandExecution","command":"pwd","aggregatedOutput":turn.to_string()}})));
            events.push(frame(
                id + 2,
                "item/agentMessage/delta",
                json!({"itemId":"m","delta":"A"}),
            ));
            events.push(frame(
                id + 5,
                "item/agentMessage/delta",
                json!({"itemId":"m","delta":"B"}),
            ));
            events.push(frame(
                id + 7,
                "item/agentMessage/delta",
                json!({"itemId":"m","delta":turn.to_string()}),
            ));
            events.push(event(id + 10, "completed", json!({})));
        }
        let mut t = Transcript::default();
        let mut pages = events.rchunks(100);
        t.apply(&page!({"events":pages.next().unwrap()}));
        let mut backwards = 0;
        for page in pages {
            t.prepend(&page!({"events":page}));
            backwards += t.shed_last(80);
            assert!(t.rows.len() <= 1024);
        }
        assert!(!t.older && backwards >= 1600);
        assert_eq!(t.rows[0].text, "0");
        let start = events.partition_point(|e| e["id"].as_i64().unwrap() <= t.last);
        let mut forward = 0;
        for page in events[start..].chunks(100) {
            t.apply(&page!({"events":page}));
            forward += t.shed_first(t.rows.len() - 80);
            assert!(t.rows.len() <= 1024);
            for (i, &p) in t.prompts.iter().enumerate() {
                let number = forward / 2 + i;
                assert_eq!(p, i * 2);
                assert_eq!(t.rows[p].text, number.to_string());
                if let Some(answer) = t.rows.get(p + 1).filter(|a| a.final_answer) {
                    assert_eq!(answer.text, format!("AB{number}"));
                    assert_eq!(answer.steps[0].text, number.to_string());
                }
            }
        }
        assert_eq!(t.prompts.len() + forward / 2, 1351);
        assert_eq!(t.rows.last().unwrap().text, "AB1350");
        assert!(t.older && t.ended);
        let prefix = events.partition_point(|e| e["id"].as_i64().unwrap() < t.first);
        for page in events[..prefix].rchunks(100) {
            t.prepend(&page!({"events":page}));
        }
        assert_eq!(t.prompts.len(), 1351);
        for (i, rows) in t.rows.as_chunks::<2>().0.iter().enumerate() {
            assert_eq!(rows[0].text, i.to_string());
            assert_eq!(rows[1].text, format!("AB{i}"));
        }
    }
    #[test]
    fn acp_and_claude_use_real_wire_envelopes() {
        let mut t = Transcript::default();
        t.apply(&page!({"events":[frame(1,"acp/event",json!({"turnId":"a","event":{"params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"text":"一"}}}}})),frame(2,"item/completed",json!({"turnId":"a","item":{"id":"m","type":"agentMessage","text":"一二"}})),event(3,"completed",json!({"summary":"一二"})),frame(4,"claude/event",json!({"event":{"type":"stream_event","event":{"delta":{"text":"三"}}}})),frame(5,"claude/event",json!({"event":{"type":"assistant","message":{"content":[{"type":"text","text":"三四"}]}}})),event(6,"completed",json!({"summary":"三四"}))]}));
        assert_eq!(
            t.rows.iter().map(|r| &*r.text).collect::<Vec<_>>(),
            vec!["一二", "三四"]
        );
        assert!(t.rows.iter().all(|r| r.steps.is_empty()));
    }
}
