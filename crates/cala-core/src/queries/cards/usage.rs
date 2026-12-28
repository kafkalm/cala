use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Default, Clone, Copy, Serialize, serde::Deserialize)]
pub(super) struct Tokens {
    pub(super) input_tokens: Option<u64>,
    pub(super) output_tokens: Option<u64>,
    pub(super) cached_input_tokens: Option<u64>,
    pub(super) total_tokens: Option<u64>,
}
fn sum(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.saturating_add(y)),
        _ => a.or(b),
    }
}
impl Tokens {
    pub(super) fn native(v: &Value) -> Self {
        Self {
            input_tokens: v["inputTokens"].as_u64(),
            output_tokens: v["outputTokens"].as_u64(),
            cached_input_tokens: v["cachedInputTokens"]
                .as_u64()
                .or(v["cachedReadTokens"].as_u64()),
            total_tokens: v["totalTokens"].as_u64(),
        }
    }
    fn acp(v: &Value) -> Self {
        let mut tokens = Self::native(v);
        // Agy and Pi can report cache reads/writes separately. Other ACP
        // clients already include them in input. Reconcile each turn, even
        // when the cache hit rate is low enough that reads fit inside input.
        if let (Some(input), Some(output), Some(total)) = (
            tokens.input_tokens,
            tokens.output_tokens,
            tokens.total_tokens,
        ) {
            let read = v["cachedReadTokens"].as_u64().unwrap_or(0);
            let write = v["cachedWriteTokens"].as_u64().unwrap_or(0);
            let full = input.checked_add(read).and_then(|n| n.checked_add(write));
            if full.and_then(|n| n.checked_add(output)) == Some(total) {
                tokens.input_tokens = full;
            }
        }
        tokens
    }
    fn claude(v: &Value) -> Self {
        let cached = v["cache_read_input_tokens"].as_u64();
        let input = v["input_tokens"].as_u64().map(|x| {
            x.saturating_add(cached.unwrap_or(0))
                .saturating_add(v["cache_creation_input_tokens"].as_u64().unwrap_or(0))
        });
        let output = v["output_tokens"].as_u64();
        Self {
            input_tokens: input,
            output_tokens: output,
            cached_input_tokens: cached,
            total_tokens: input.zip(output).map(|(i, o)| i.saturating_add(o)),
        }
    }
    pub(super) fn completed(frame: &Value) -> Option<Self> {
        if !frame["usage"].is_object() {
            return None;
        }
        let tokens = if frame["type"] == "result" || frame["claude"] == "result" {
            Self::claude(&frame["usage"])
        } else if frame["stopReason"].is_string() {
            Self::acp(&frame["usage"])
        } else {
            return None;
        };
        // An empty result on cancellation must not erase streamed readings.
        (tokens.total_tokens.is_some()
            || tokens.input_tokens.is_some()
            || tokens.output_tokens.is_some())
        .then_some(tokens)
    }
    pub(super) fn cache_counts(self) -> (u64, u64) {
        self.input_tokens
            .zip(self.cached_input_tokens)
            .filter(|(i, c)| c <= i)
            .unwrap_or_default()
    }
    pub fn add(&mut self, other: Self) {
        self.input_tokens = sum(self.input_tokens, other.input_tokens);
        self.output_tokens = sum(self.output_tokens, other.output_tokens);
        self.cached_input_tokens = sum(self.cached_input_tokens, other.cached_input_tokens);
        self.total_tokens = sum(self.total_tokens, other.total_tokens);
    }
}

// Claude repeats the same message for each content block. A stream delta
// carries cumulative output for the current message, sometimes without input.
#[derive(Default)]
pub(super) struct Samples {
    messages: HashMap<String, Tokens>,
    streams: HashMap<String, String>,
    acp: Option<Tokens>,
}

impl Samples {
    pub(super) fn observe(&mut self, p: &Value) {
        let usage = &p["usage"];
        if usage["totalTokens"].is_u64() {
            // Antigravity reports the whole turn so far, not a request delta.
            let sample = Tokens::acp(usage);
            if self
                .acp
                .is_none_or(|old| sample.total_tokens >= old.total_tokens)
            {
                self.acp = Some(sample);
            }
            return;
        }
        let parent = p["parent"].as_str().unwrap_or_default();
        let id = match p["type"].as_str() {
            Some("message_delta") => self.streams.get(parent).map(String::as_str),
            Some("message_start") => {
                if let Some(id) = p["message"].as_str() {
                    self.streams.insert(parent.into(), id.into());
                }
                p["message"].as_str()
            }
            _ => p["message"].as_str(),
        };
        let Some(id) = id else { return };
        let sample = Tokens::claude(usage);
        if sample.input_tokens.is_none() && sample.output_tokens.is_none() {
            return;
        }
        let msg = self.messages.entry(id.into()).or_default();
        msg.input_tokens = msg.input_tokens.max(sample.input_tokens);
        msg.cached_input_tokens = msg.cached_input_tokens.max(sample.cached_input_tokens);
        msg.output_tokens = msg.output_tokens.max(sample.output_tokens);
        msg.total_tokens = sum(msg.input_tokens, msg.output_tokens);
    }

    pub(super) fn total(&self) -> Option<Tokens> {
        self.acp.or_else(|| {
            self.messages.values().copied().reduce(|mut a, b| {
                a.add(b);
                a
            })
        })
    }
}

type Turn = (String, String);
#[derive(Default)]
pub(super) struct Usage {
    // Codex reports a watermark for the entire native thread. Claude streaming
    // input and the ACP prompt response report a single turn.
    settled: Tokens,
    threads: HashMap<String, Tokens>,
    per_turn: HashMap<Turn, Tokens>,
    observed: HashSet<Turn>,
    samples: HashMap<Turn, Samples>,
}
impl Usage {
    pub(super) fn resume(settled: Tokens, current: Option<(String, Tokens)>) -> Self {
        Self {
            settled,
            threads: current.into_iter().collect(),
            ..Self::default()
        }
    }

    pub fn event(&mut self, event: &str, p: &Value) {
        let (Some(thread), Some(turn)) = (
            p["thread"].as_str().or_else(|| p["threadId"].as_str()),
            p["turn"].as_str().or_else(|| p["turnId"].as_str()),
        ) else {
            return;
        };
        let key = (thread.to_string(), turn.to_string());
        if event == "turn.started" {
            self.observed.insert(key);
            return;
        }
        if !self.observed.contains(&key) {
            return;
        }
        match event {
            "usage/sample" if !self.per_turn.contains_key(&key) => {
                self.samples.entry(key).or_default().observe(p);
            }
            "thread/tokenUsage/updated" if p["total"].is_object() => {
                let t = Tokens::native(&p["total"]);
                // Replayed or late notifications must not replace a higher watermark.
                let current = self.threads.entry(thread.into()).or_default();
                current.input_tokens = current.input_tokens.max(t.input_tokens);
                current.output_tokens = current.output_tokens.max(t.output_tokens);
                current.cached_input_tokens =
                    current.cached_input_tokens.max(t.cached_input_tokens);
                current.total_tokens = current.total_tokens.max(t.total_tokens);
            }
            "turn/completed" => {
                if let Some(t) = Tokens::completed(p) {
                    self.samples.remove(&key);
                    self.per_turn.insert(key, t);
                }
            }
            _ => {}
        }
    }
    pub fn summary(&self) -> Tokens {
        let mut tokens = self.settled;
        for &v in self.threads.values().chain(self.per_turn.values()) {
            tokens.add(v);
        }
        for sample in self.samples.values().filter_map(Samples::total) {
            tokens.add(sample);
        }
        tokens
    }
}
