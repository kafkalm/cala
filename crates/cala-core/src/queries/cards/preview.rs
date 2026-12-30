//! Compact per-task live and settled progress previews for board cards.
use rusqlite::Connection;
use serde::Serialize;
use serde_json::Value;

const MAX_SNIPPET_CHARS: usize = 180;
const MAX_STREAM_BYTES: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct Preview {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<i64>,
}

impl Preview {
    fn text(text: String) -> Self {
        Self {
            kind: "text".into(),
            action: None,
            text,
            at: None,
        }
    }

    fn tool(action: &str, text: String) -> Self {
        Self {
            kind: "tool".into(),
            action: Some(action.into()),
            text,
            at: None,
        }
    }

    fn plan(text: String) -> Self {
        Self {
            kind: "plan".into(),
            action: None,
            text,
            at: None,
        }
    }

    fn status(action: &str, text: impl Into<String>, at: Option<i64>) -> Self {
        Self {
            kind: "status".into(),
            action: Some(action.into()),
            text: text.into(),
            at,
        }
    }

    fn error(text: String) -> Self {
        Self {
            kind: "error".into(),
            action: None,
            text,
            at: None,
        }
    }

    fn prompt(text: String) -> Self {
        Self {
            kind: "prompt".into(),
            action: None,
            text,
            at: None,
        }
    }
}

#[derive(Default)]
pub(super) struct LiveState {
    event_id: i64,
    // The read cursor also advances for usage, reasoning and other invisible frames.
    pub(super) preview_id: i64,
    stream_id: Option<String>,
    stream_text: String,
    last_assistant: String,
    current: Option<Preview>,
    last_activity: Option<Preview>,
}

impl LiveState {
    // Follow the transcript on the board's WAL snapshot. On cold reads use the
    // indexed tail only. A final summary or new turn supersedes older frames.
    pub(super) fn read(&mut self, c: &Connection, task: &str) -> rusqlite::Result<Option<Preview>> {
        let mut query = c.prepare_cached(
            "SELECT id,kind,CASE WHEN kind!='agent.frame' OR coalesce(original_bytes,octet_length(payload))<=262144
             THEN payload END
             FROM expanded_events WHERE task_id=? AND id>? ORDER BY id DESC LIMIT 65",
        )?;
        let mut rows = query.query((task, self.event_id))?;
        let mut batch = Vec::new();
        while let Some(row) = rows.next()? {
            // A gap may hide a turn boundary. Never append a new response
            // to text cached before the gap.
            if batch.len() == 64 {
                *self = Self::default();
                break;
            }
            let id: i64 = row.get(0)?;
            let kind = row.get_ref(1)?.as_str()?;
            let payload: Value = row
                .get_ref(2)?
                .as_str_or_null()?
                .and_then(|raw| serde_json::from_str(raw).ok())
                .unwrap_or_default();
            let boundary = matches!(kind, "started" | "session.agent_switched")
                || (kind == "completed"
                    && payload["summary"]
                        .as_str()
                        .is_some_and(|s| !s.trim().is_empty()))
                || (matches!(kind, "failed" | "interrupted") && issue_reason(&payload).is_some());
            batch.push((id, kind.to_owned(), payload));
            if boundary {
                break;
            }
        }
        for (id, kind, payload) in batch.into_iter().rev() {
            self.observe(id, &kind, &payload);
        }
        // Format a burst of streamed tokens just once, after folding the batch.
        if self.current.is_none() && !self.stream_text.is_empty() {
            self.current = tail_snippet(&self.stream_text).map(Preview::text);
            self.last_activity.clone_from(&self.current);
        }
        Ok(self.current.clone())
    }

    fn clear_stream(&mut self) {
        self.stream_id = None;
        self.stream_text.clear();
    }

    fn append_stream(&mut self, id: &str, delta: &str) {
        if delta.is_empty() {
            return;
        }
        if self.stream_id.as_deref() != Some(id) {
            self.stream_id = Some(id.to_owned());
            self.stream_text.clear();
        }
        self.stream_text.push_str(delta);
        if self.stream_text.len() > MAX_STREAM_BYTES {
            let cut = self.stream_text.len() - MAX_STREAM_BYTES;
            let start = self.stream_text.ceil_char_boundary(cut);
            self.stream_text.drain(..start);
        }
        if !delta.trim().is_empty() {
            self.preview_id = self.event_id;
        }
        self.current = None;
    }

    fn set_assistant_full(&mut self, text: &str) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        self.last_assistant = truncate_bytes(trimmed, MAX_STREAM_BYTES).to_owned();
        if let Some(snippet) = tail_snippet(trimmed) {
            self.set_activity(Preview::text(snippet));
        }
    }

    fn display(&mut self, preview: Preview) {
        if self.current.as_ref() != Some(&preview) {
            self.preview_id = self.event_id;
            self.current = Some(preview);
        }
    }

    fn set_activity(&mut self, preview: Preview) {
        self.clear_stream();
        self.display(preview.clone());
        self.last_activity = Some(preview);
    }

    fn observe(&mut self, event_id: i64, kind: &str, p: &Value) {
        self.event_id = event_id;
        match kind {
            "started" | "session.agent_switched" => {
                *self = Self {
                    event_id,
                    preview_id: event_id,
                    current: Some(Preview::status("starting", "", None)),
                    ..Self::default()
                };
            }
            "turn.started" => {
                self.clear_stream();
                if self.current.is_none() {
                    self.display(Preview::status("starting", "", None));
                }
            }
            "message.steered" => {
                self.clear_stream();
            }
            "provider.quota_wait" => {
                let retry_at = p["retry_at"].as_i64().map(|s| s * 1000);
                self.display(Preview::status("quota_wait", "", retry_at));
            }
            "provider.quota_resumed" => {
                self.display(Preview::status("starting", "", None));
            }
            "agent.frame" => self.observe_frame(p),
            "completed" => {
                let settled = self.settle_completed(p);
                *self = Self {
                    event_id,
                    preview_id: event_id,
                    current: settled,
                    ..Self::default()
                };
            }
            "failed" | "interrupted" => {
                let settled = self.settle_issue(p);
                *self = Self {
                    event_id,
                    preview_id: event_id,
                    current: settled,
                    ..Self::default()
                };
            }
            _ => {}
        }
    }

    fn observe_frame(&mut self, frame: &Value) {
        let Some(method) = frame["method"].as_str() else {
            return;
        };
        let params = &frame["params"];
        match method {
            "item/agentMessage/delta" => {
                if let Some(delta) = params["delta"].as_str() {
                    let key = params["itemId"].as_str().unwrap_or("msg");
                    self.append_stream(key, delta);
                }
            }
            "item/started" | "item/completed" => {
                let item = &params["item"];
                let Some(item_type) = item["type"].as_str() else {
                    return;
                };
                match item_type {
                    "agentMessage" => {
                        if let Some(text) = item["text"].as_str() {
                            self.set_assistant_full(text);
                        }
                    }
                    "commandExecution" => {
                        if let Some(preview) = codex_command_preview(item) {
                            self.set_activity(preview);
                        }
                    }
                    "fileChange" => {
                        if let Some(preview) = file_change_preview(&item["changes"]) {
                            self.set_activity(preview);
                        }
                    }
                    "imageGeneration" => {
                        let name = item["path"]
                            .as_str()
                            .or_else(|| item["outputPath"].as_str())
                            .map(basename)
                            .unwrap_or("image.png");
                        self.set_activity(Preview::tool("tool", name.to_owned()));
                    }
                    "userMessage" | "reasoning" | "contextCompaction" => {}
                    _ => {
                        let label = item["tool"]
                            .as_str()
                            .or_else(|| item["query"].as_str())
                            .or_else(|| item["name"].as_str())
                            .unwrap_or(item_type);
                        if let Some(clean) = clean_inline(label, 96) {
                            self.set_activity(Preview::tool("tool", clean));
                        }
                    }
                }
            }
            "turn/plan/updated" => {
                if let Some(text) = plan_preview(&params["plan"], "step") {
                    self.set_activity(Preview::plan(text));
                }
            }
            "turn/diff/updated"
                if self.stream_text.is_empty()
                    && self.current.as_ref().is_none_or(|p| p.kind != "text") =>
            {
                if let Some(preview) = params["diff"].as_str().and_then(diff_preview) {
                    self.set_activity(preview);
                }
            }
            "claude/event" => self.observe_claude(&params["event"]),
            "acp/event" => self.observe_acp(params),
            _ => {}
        }
    }

    fn observe_claude(&mut self, event: &Value) {
        match event["type"].as_str() {
            Some("stream_event") => {
                let delta = &event["event"]["delta"];
                if delta["type"] == "text_delta" {
                    if let Some(text) = delta["text"].as_str() {
                        self.append_stream("claude-stream", text);
                    }
                }
            }
            Some("assistant") => {
                let Some(blocks) = event["message"]["content"].as_array() else {
                    return;
                };
                let mut text_parts = Vec::new();
                let mut tool_preview = None;
                for block in blocks {
                    match block["type"].as_str() {
                        Some("text") => {
                            if let Some(t) = block["text"].as_str() {
                                if !t.trim().is_empty() {
                                    text_parts.push(t);
                                }
                            }
                        }
                        Some("tool_use") => {
                            if let Some(preview) = claude_tool_preview(block) {
                                tool_preview = Some(preview);
                            }
                        }
                        _ => {}
                    }
                }
                if !text_parts.is_empty() {
                    let joined = text_parts.join("\n");
                    self.set_assistant_full(&joined);
                }
                if let Some(preview) = tool_preview {
                    self.set_activity(preview);
                }
            }
            _ => {}
        }
    }

    fn observe_acp(&mut self, params: &Value) {
        let update = &params["event"]["params"]["update"];
        let pi = &update["_meta"]["pi"];
        if pi["event"] == "auto_retry" {
            if pi["phase"] == "start" {
                let attempt = pi["attempt"].as_u64().unwrap_or(1);
                let max = pi["maxAttempts"].as_u64().unwrap_or(attempt);
                self.display(Preview::status(
                    "retrying",
                    format!("{attempt}/{max}"),
                    None,
                ));
            }
            return;
        }
        match update["sessionUpdate"].as_str() {
            Some("agent_message_chunk") => {
                if pi["notice"] == "auto_retry" {
                    return;
                }
                let Some(text) = update["content"]["text"].as_str() else {
                    return;
                };
                if params["turnId"].is_null() && text.starts_with("**pi v") {
                    return;
                }
                if self.stream_id.as_deref() != Some("acp-stream") {
                    self.last_assistant.clear();
                }
                if self.last_assistant.len() < MAX_STREAM_BYTES {
                    let remain = MAX_STREAM_BYTES - self.last_assistant.len();
                    self.last_assistant.push_str(truncate_bytes(text, remain));
                }
                self.append_stream("acp-stream", text);
            }
            Some("plan") => {
                if let Some(text) = plan_preview(&update["entries"], "content") {
                    self.set_activity(Preview::plan(text));
                }
            }
            Some("tool_call") | Some("tool_call_update") => {
                let diffs: Vec<_> = update["content"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|b| b["type"] == "diff")
                    .filter_map(|b| b["path"].as_str())
                    .collect();
                if !diffs.is_empty() {
                    if let Some(preview) = paths_edit_preview(&diffs) {
                        self.set_activity(preview);
                        return;
                    }
                }
                if let Some(title) = update["title"].as_str() {
                    if let Some(clean) = clean_inline(title, 96) {
                        self.set_activity(Preview::tool("tool", clean));
                    }
                }
            }
            _ => {}
        }
    }

    fn settle_completed(&self, payload: &Value) -> Option<Preview> {
        let summary = payload["summary"].as_str().unwrap_or_default();
        if let Some(lead) = lead_snippet(summary).or_else(|| tail_snippet(summary)) {
            return Some(Preview::text(lead));
        }
        if let Some(lead) = lead_snippet(&self.last_assistant) {
            return Some(Preview::text(lead));
        }
        if let Some(lead) = lead_snippet(&self.stream_text) {
            return Some(Preview::text(lead));
        }
        self.last_activity.clone()
    }

    fn settle_issue(&self, payload: &Value) -> Option<Preview> {
        if let Some(clean) = issue_reason(payload).and_then(lead_snippet) {
            return Some(Preview::error(clean));
        }
        tail_snippet(&self.stream_text)
            .map(Preview::text)
            .or_else(|| self.last_activity.clone())
    }
}

/// Build a queued prompt preview only when prompt carries info beyond the title.
pub(super) fn queued_prompt(title: &str, prompt: &str) -> Option<Preview> {
    let clean_title = title.trim();
    let clean_prompt = prompt.trim();
    if clean_prompt.is_empty() || clean_prompt == clean_title {
        return None;
    }
    // Strip Cala attachment footer lines before previewing.
    let mut lines: Vec<&str> = clean_prompt.lines().collect();
    while lines
        .last()
        .is_some_and(|l| l.starts_with("Cala attachment: "))
    {
        lines.pop();
    }
    let body = lines.join("\n");
    let body = body.trim();
    if body.is_empty() || body == clean_title {
        return None;
    }
    lead_snippet(body).map(Preview::prompt)
}

fn issue_reason(payload: &Value) -> Option<&str> {
    payload["error"]
        .as_str()
        .or_else(|| payload["error"]["message"].as_str())
        .or_else(|| payload["reason"].as_str())
        .or_else(|| payload["turn"]["error"]["message"].as_str())
        .or_else(|| payload["turn"]["error"].as_str())
        .or_else(|| payload["turn"]["reason"].as_str())
}

fn codex_command_preview(item: &Value) -> Option<Preview> {
    if let Some(action) = item["commandActions"].get(0) {
        match action["type"].as_str() {
            Some("read") => {
                let target = action["name"]
                    .as_str()
                    .or_else(|| action["path"].as_str().map(basename))?;
                return clean_inline(target, 96).map(|t| Preview::tool("read", t));
            }
            Some("search") => {
                if let Some(q) = action["query"].as_str().and_then(|s| clean_inline(s, 96)) {
                    return Some(Preview::tool("search", q));
                }
            }
            Some("listFiles") => {
                if let Some(p) = action["path"].as_str().and_then(|s| clean_inline(s, 96)) {
                    return Some(Preview::tool("list", p));
                }
            }
            _ => {}
        }
    }
    let command = item["command"].as_str()?;
    short_command(command).map(|cmd| Preview::tool("run", cmd))
}

fn claude_tool_preview(block: &Value) -> Option<Preview> {
    let name = block["name"].as_str()?;
    let input = &block["input"];
    match name {
        "TodoWrite" => plan_preview(&input["todos"], "content").map(Preview::plan),
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
            let target = input["file_path"]
                .as_str()
                .or_else(|| input["notebook_path"].as_str())
                .map(basename)
                .unwrap_or(name);
            clean_inline(target, 96).map(|t| Preview::tool("edit", t))
        }
        "Read" => {
            let target = input["file_path"].as_str().map(basename).unwrap_or(name);
            clean_inline(target, 96).map(|t| Preview::tool("read", t))
        }
        "Bash" => input["command"]
            .as_str()
            .and_then(short_command)
            .map(|cmd| Preview::tool("run", cmd)),
        "Grep" | "WebSearch" => {
            let q = input["pattern"]
                .as_str()
                .or_else(|| input["query"].as_str())
                .unwrap_or(name);
            clean_inline(q, 96).map(|t| Preview::tool("search", t))
        }
        "Glob" | "LS" => {
            let target = input["pattern"]
                .as_str()
                .or_else(|| input["path"].as_str())
                .unwrap_or(name);
            clean_inline(target, 96).map(|t| Preview::tool("list", t))
        }
        _ => {
            if let Some(cmd) = input["command"].as_str().and_then(short_command) {
                Some(Preview::tool("run", cmd))
            } else if let Some(path) = input["file_path"].as_str().map(basename) {
                clean_inline(path, 96).map(|t| Preview::tool("read", t))
            } else if let Some(q) = input["query"].as_str().and_then(|s| clean_inline(s, 96)) {
                Some(Preview::tool("search", q))
            } else {
                clean_inline(name, 96).map(|t| Preview::tool("tool", t))
            }
        }
    }
}

fn file_change_preview(changes: &Value) -> Option<Preview> {
    let paths: Vec<&str> = changes
        .as_array()?
        .iter()
        .filter_map(|c| c["path"].as_str())
        .collect();
    paths_edit_preview(&paths)
}

fn diff_preview(diff: &str) -> Option<Preview> {
    let mut paths = Vec::new();
    for line in diff.lines() {
        if let Some(rest) = line.strip_prefix("+++ b/") {
            if !rest.is_empty() {
                paths.push(rest);
            }
        }
    }
    paths_edit_preview(&paths)
}

fn paths_edit_preview(paths: &[&str]) -> Option<Preview> {
    let first = basename(paths.first()?);
    let label = if paths.len() > 1 {
        format!("{first} +{}", paths.len() - 1)
    } else {
        first.to_owned()
    };
    clean_inline(&label, 96).map(|t| Preview::tool("edit", t))
}

pub(crate) fn plan_preview(entries: &Value, text_field: &str) -> Option<String> {
    let list = entries.as_array()?;
    if list.is_empty() {
        return None;
    }
    let done = list
        .iter()
        .filter(|e| e["status"].as_str() == Some("completed"))
        .count();
    let active = list
        .iter()
        .find(|e| matches!(e["status"].as_str(), Some("in_progress" | "inProgress")))
        .or_else(|| {
            list.iter()
                .find(|e| e["status"].as_str() != Some("completed"))
        })
        .or_else(|| list.last())?;
    let step = active[text_field]
        .as_str()
        .or_else(|| active["content"].as_str())
        .or_else(|| active["step"].as_str())?;
    let clean = clean_inline(step, 120)?;
    if list.len() > 1 {
        Some(format!("{done}/{} · {clean}", list.len()))
    } else {
        Some(clean)
    }
}

fn short_command(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let unwrapped = unwrap_shell(trimmed);
    let first = unwrapped
        .split(['\n', ';'])
        .next()
        .unwrap_or(unwrapped)
        .split("&&")
        .next()
        .unwrap_or(unwrapped)
        .split("||")
        .next()
        .unwrap_or(unwrapped)
        .trim();
    clean_inline(first, 80)
}

pub(crate) fn unwrap_shell(cmd: &str) -> &str {
    // Strip leading `/bin/zsh -lc '...'` or `bash -c "..."` wrapper if present.
    let mut parts = cmd.splitn(3, char::is_whitespace);
    let (Some(bin), Some(flag), Some(rest)) = (parts.next(), parts.next(), parts.next()) else {
        return cmd;
    };
    let name = basename(bin);
    if !matches!(name, "sh" | "bash" | "zsh" | "fish")
        || !flag.starts_with('-')
        || !flag.ends_with('c')
    {
        return cmd;
    }
    let rest = rest.trim();
    if rest.len() >= 2
        && ((rest.starts_with('\'') && rest.ends_with('\''))
            || (rest.starts_with('"') && rest.ends_with('"')))
    {
        &rest[1..rest.len() - 1]
    } else {
        rest
    }
}

fn basename(path: &str) -> &str {
    path.rsplit(['/', '\\'])
        .find(|s| !s.is_empty())
        .unwrap_or(path)
}

fn truncate_bytes(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let end = s.floor_char_boundary(max_bytes);
    &s[..end]
}

fn clean_inline(s: &str, max_chars: usize) -> Option<String> {
    let mut out = String::new();
    let mut space = false;
    let mut count = 0;
    for ch in s.trim().chars() {
        if ch.is_control() || ch.is_whitespace() {
            space = true;
            continue;
        }
        if space && !out.is_empty() {
            out.push(' ');
            count += 1;
        }
        space = false;
        out.push(ch);
        count += 1;
        if count >= max_chars {
            break;
        }
    }
    (!out.is_empty()).then_some(out)
}

fn strip_markdown_line(raw: &str) -> Option<String> {
    let mut s = raw.trim();
    if s.is_empty() || s.starts_with("```") || s.starts_with("~~~") {
        return None;
    }
    // Skip horizontal rules and markdown table separators.
    if s.chars()
        .all(|c| matches!(c, '-' | '_' | '*' | '=' | '|' | ':' | ' '))
    {
        return None;
    }
    // Strip blockquote / heading / bullet prefixes.
    while let Some(rest) = s.strip_prefix('>').or_else(|| s.strip_prefix('#')) {
        s = rest.trim_start();
    }
    if let Some(rest) = s
        .strip_prefix("- ")
        .or_else(|| s.strip_prefix("* "))
        .or_else(|| s.strip_prefix("• "))
    {
        s = rest.trim_start();
    }
    // Strip markdown links `[label](url)` -> `label`, inline code backticks, and bold markers.
    // Preserve single underscores inside identifiers (e.g. `board_progress`).
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'[' {
            if let Some(close) = s[i + 1..].find("](") {
                let label_end = i + 1 + close;
                if let Some(paren) = s[label_end + 2..].find(')') {
                    out.push_str(&s[i + 1..label_end]);
                    i = label_end + 2 + paren + 1;
                    continue;
                }
            }
        }
        if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            continue;
        }
        if bytes[i] == b'_' && bytes.get(i + 1) == Some(&b'_') {
            i += 2;
            continue;
        }
        let ch = s[i..].chars().next().unwrap();
        i += ch.len_utf8();
        if matches!(ch, '`' | '*') {
            continue;
        }
        out.push(ch);
    }
    // Collapse whitespace.
    let collapsed: String = out.split_whitespace().collect::<Vec<_>>().join(" ");
    // Skip pure punctuation fragments like `}` or `);`.
    if collapsed.is_empty() || collapsed.chars().all(|c| !c.is_alphanumeric()) {
        return None;
    }
    Some(collapsed)
}

fn lead_snippet(raw: &str) -> Option<String> {
    let mut in_fence = false;
    let mut out = String::new();
    for line in truncate_bytes(raw, MAX_STREAM_BYTES).lines() {
        let line = line.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            in_fence = !in_fence;
        } else if !in_fence {
            if let Some(clean) = strip_markdown_line(line) {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(&clean);
                if out.chars().count() >= MAX_SNIPPET_CHARS {
                    break;
                }
            }
        }
    }
    (!out.is_empty()).then(|| out.chars().take(MAX_SNIPPET_CHARS).collect())
}

// Show the newest output, including code while it is still streaming.
fn tail_snippet(raw: &str) -> Option<String> {
    let start = raw.ceil_char_boundary(raw.len().saturating_sub(MAX_STREAM_BYTES));
    let mut lines = Vec::new();
    let mut count = 0;
    for line in raw[start..].lines().rev().filter_map(strip_markdown_line) {
        count += line.chars().count() + usize::from(!lines.is_empty());
        if !lines.is_empty() && count > MAX_SNIPPET_CHARS {
            break;
        }
        lines.push(line);
    }
    lines.reverse();
    let joined = lines.join(" ");
    if joined.chars().count() > MAX_SNIPPET_CHARS {
        let tail: String = joined.chars().rev().take(MAX_SNIPPET_CHARS - 1).collect();
        return Some(format!("…{}", tail.chars().rev().collect::<String>()));
    }
    (!joined.is_empty()).then_some(joined)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queries::board::BoardView;
    use crate::sqlite::Db;
    use serde_json::json;

    #[test]
    fn queued_prompt_omits_duplicate_title_and_strips_attachments() {
        assert_eq!(queued_prompt("Fix bug", "Fix bug"), None);
        assert_eq!(
            queued_prompt("a.png", "\nCala attachment: /tmp/attachments/000/a.png"),
            None
        );
        assert_eq!(
            queued_prompt(
                "Fix bug",
                "Fix bug\nCala attachment: /tmp/attachments/000/a.png"
            ),
            None
        );
        let p = queued_prompt(
            "Fix bug",
            "Check dark mode spacing and contrast.\nCala attachment: /tmp/attachments/000/a.png",
        )
        .unwrap();
        assert_eq!(p.kind, "prompt");
        assert_eq!(p.text, "Check dark mode spacing and contrast.");
    }

    #[test]
    fn live_preview_updates_across_providers_and_settles_to_leading_summary() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db");
        let db = Db::open(&path, dir.path()).unwrap();
        let topic = db.topics().topic("inspiration", "Card progress").unwrap();
        let tasks = db.tasks();
        let task = tasks
            .task(
                &topic.id,
                "Card progress",
                "Show live progress on working and done cards",
                "ask_for_approval",
            )
            .unwrap()
            .id;

        // Queued task shows distinct prompt preview.
        let snap = db.board(Some("personal"), BoardView::Active).unwrap();
        assert_eq!(snap["tasks"][0]["preview"]["kind"], "prompt");
        assert_eq!(
            snap["tasks"][0]["preview"]["text"],
            "Show live progress on working and done cards"
        );

        // Claiming immediately surfaces starting status.
        tasks.claim(&task, None, false).unwrap();
        tasks
            .start_turn(
                &task,
                "thread",
                &json!({"id":"1"}),
                &json!({"agent":"codex","model":"gpt-5","provider_id":"native-codex"}),
            )
            .unwrap();
        let running = db.board(Some("personal"), BoardView::Active).unwrap();
        let key = running["progress_key"].as_str().unwrap().to_owned();
        assert_eq!(running["tasks"][0]["preview"]["kind"], "status");
        assert_eq!(running["tasks"][0]["preview"]["action"], "starting");

        // Codex command execution updates via board_progress without invalidating progress_key.
        tasks
            .event(
                &task,
                "agent.frame",
                json!({
                    "method": "item/started",
                    "params": {
                        "item": {
                            "type": "commandExecution",
                            "command": "/bin/zsh -lc 'cargo test -p cala-core && echo ok'"
                        }
                    }
                }),
            )
            .unwrap();
        let patch = db.board_progress("personal", &key).unwrap().unwrap();
        let tool_id = patch["progress"]["tasks"][&task]["preview"]["event_id"]
            .as_i64()
            .unwrap();
        assert_eq!(patch["progress"]["tasks"][&task]["preview"]["kind"], "tool");
        assert_eq!(
            patch["progress"]["tasks"][&task]["preview"]["action"],
            "run"
        );
        assert_eq!(
            patch["progress"]["tasks"][&task]["preview"]["text"],
            "cargo test -p cala-core"
        );

        // Streaming text advances to the latest tail.
        tasks
            .event(
                &task,
                "agent.frame",
                json!({
                    "method": "item/agentMessage/delta",
                    "params": {"itemId": "m1", "delta": "### Step 1\nChecking **board.rs** first.\n"}
                }),
            )
            .unwrap();
        tasks
            .event(
                &task,
                "agent.frame",
                json!({
                    "method": "item/agentMessage/delta",
                    "params": {"itemId": "m1", "delta": "Now wiring `TopicExecutionCard.tsx` for board_progress live streaming."}
                }),
            )
            .unwrap();
        let patch = db.board_progress("personal", &key).unwrap().unwrap();
        assert!(
            patch["progress"]["tasks"][&task]["preview"]["event_id"]
                .as_i64()
                .unwrap()
                > tool_id
        );
        let live_text = patch["progress"]["tasks"][&task]["preview"]["text"]
            .as_str()
            .unwrap();
        assert!(live_text.contains("TopicExecutionCard.tsx"), "{live_text}");
        assert!(live_text.contains("board_progress"), "{live_text}");
        assert!(!live_text.contains("**"));
        assert!(!live_text.contains('`'));

        // Settling on completion persists leading summary across restarts.
        tasks
            .finish(
                &task,
                "completed",
                json!({
                    "summary": "## Summary\nWired real-time `preview` updates for working and done cards.\n\nDetails follow below."
                }),
            )
            .unwrap();
        drop(db);
        let reopened = Db::open(&path, dir.path()).unwrap();
        let done = reopened.board(Some("personal"), BoardView::Active).unwrap();
        assert_eq!(done["tasks"][0]["preview"]["kind"], "text");
        assert!(
            done["tasks"][0]["preview"]["text"]
                .as_str()
                .unwrap()
                .starts_with("Summary Wired real-time preview updates"),
            "{:?}",
            done["tasks"][0]["preview"]
        );
    }

    #[test]
    fn reads_only_new_deltas_and_never_joins_separate_turns() {
        let db = crate::sqlite::Db::open(":memory:".as_ref(), ".".as_ref()).unwrap();
        let topic = db.topics().topic("inspiration", "topic").unwrap();
        let task = db
            .tasks()
            .task(&topic.id, "task", "goal", "ask_for_approval")
            .unwrap()
            .id;
        let c = db.0.lock().unwrap();
        let write = |kind: &str, payload: Value| {
            c.execute(
                "INSERT INTO events(task_id,kind,payload) VALUES (?,?,?)",
                (&task, kind, payload.to_string()),
            )
            .unwrap();
        };
        let delta = |text: &str| {
            write(
                "agent.frame",
                json!({"method":"item/agentMessage/delta","params":{"delta":text}}),
            )
        };
        let mut state = LiveState::default();
        delta("第一段");
        assert_eq!(state.read(&c, &task).unwrap().unwrap().text, "第一段");
        delta("继续");
        write(
            "agent.frame",
            json!({"method":"turn/diff/updated","params":{"diff":"+++ b/main.rs"}}),
        );
        write("agent.frame", json!({"method":"thread/tokenUsage/updated"}));
        assert_eq!(state.read(&c, &task).unwrap().unwrap().text, "第一段继续");
        assert_eq!((state.preview_id, state.event_id), (2, 4));
        let mut cold = LiveState::default();
        assert_eq!(cold.read(&c, &task).unwrap(), state.current);
        assert_eq!(cold.preview_id, state.preview_id);
        let mut read = || state.read(&c, &task).unwrap().unwrap().text;
        write("started", json!({}));
        for _ in 0..65 {
            delta("新");
        }
        assert_eq!(read(), "新".repeat(64));
        delta(&"正在检查".repeat(1200));
        delta("最新结果");
        let text = read();
        assert!(text.ends_with("最新结果"));
        assert!(text.chars().count() <= MAX_SNIPPET_CHARS);
        write("started", json!({}));
        assert_eq!(read(), "");
        // An invalid blob would fail if the preview tried to inflate a skipped log.
        c.execute(
            "INSERT INTO events(task_id,kind,payload,frame_gzip)
            VALUES (?,'agent.frame',json_object('size',262145),x'00')",
            [&task],
        )
        .unwrap();
        delta("继续");
        assert_eq!(read(), "继续");
    }

    #[test]
    fn claude_acp_and_error_previews_extract_cleanly() {
        let mut state = LiveState::default();
        // Claude Edit tool
        state.observe(
            1,
            "agent.frame",
            &json!({
                "method": "claude/event",
                "params": {
                    "event": {
                        "type": "assistant",
                        "message": {
                            "content": [
                                {"type": "text", "text": "Updating card layout."},
                                {"type": "tool_use", "id": "t1", "name": "Edit", "input": {"file_path": "/repo/desktop/src/shared/topics/TopicExecutionCard.tsx"}}
                            ]
                        }
                    }
                }
            }),
        );
        assert_eq!(
            state.current,
            Some(Preview::tool("edit", "TopicExecutionCard.tsx".into()))
        );

        // ACP plan & message chunk
        state.observe(
            2,
            "agent.frame",
            &json!({
                "method": "acp/event",
                "params": {
                    "turnId": "t1",
                    "event": {
                        "params": {
                            "update": {
                                "sessionUpdate": "plan",
                                "entries": [
                                    {"content": "Inspect board", "status": "completed"},
                                    {"content": "Build preview", "status": "in_progress"}
                                ]
                            }
                        }
                    }
                }
            }),
        );
        assert_eq!(
            state.current,
            Some(Preview::plan("1/2 · Build preview".into()))
        );

        state.observe(
            3,
            "failed",
            &json!({"turn": {"status": "failed", "error": {"message": "Subscription usage limit reached"}}}),
        );
        assert_eq!(
            state.current,
            Some(Preview::error("Subscription usage limit reached".into()))
        );
    }
}
