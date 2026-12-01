use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Default, Clone, Copy, Serialize)]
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
        if frame["claude"] == "result" {
            Some(Self::claude(&frame["usage"]))
        } else if frame["stopReason"].is_string() {
            Some(Self::native(&frame["usage"]))
        } else {
            None
        }
    }
    pub fn add(&mut self, other: Self) {
        self.input_tokens = sum(self.input_tokens, other.input_tokens);
        self.output_tokens = sum(self.output_tokens, other.output_tokens);
        self.cached_input_tokens = sum(self.cached_input_tokens, other.cached_input_tokens);
        self.total_tokens = sum(self.total_tokens, other.total_tokens);
    }
    pub(super) fn measured(&self) -> bool {
        self.input_tokens.is_some() && self.output_tokens.is_some() && self.total_tokens.is_some()
    }
}

type Turn = (String, String);
#[derive(Default)]
pub(super) struct Usage {
    // Codex reports a watermark for the entire native thread. Claude streaming
    // input and the ACP prompt response report a single turn.
    threads: HashMap<String, Tokens>,
    latest_turn: HashMap<String, String>,
    ambiguous_reset: bool,
    per_turn: HashMap<Turn, Tokens>,
    observed: HashSet<Turn>,
    measured: HashSet<Turn>,
    ended: HashSet<Turn>,
}
impl Usage {
    pub fn event(&mut self, event: &str, p: &Value) {
        let (Some(thread), Some(turn)) = (p["thread"].as_str(), p["turn"].as_str()) else {
            return;
        };
        let key = (thread.to_string(), turn.to_string());
        if event == "turn.started" && self.observed.insert(key.clone()) {
            self.latest_turn.insert(thread.into(), turn.into());
        }
        if !self.observed.contains(&key) {
            return;
        }
        if event == "turn/completed" {
            self.ended.insert(key.clone());
        }
        let sample = match event {
            "thread/tokenUsage/updated" if p["total"].is_object() => {
                let t = Tokens::native(&p["total"]);
                // Replayed or late notifications must not replace a higher watermark.
                let current = self.threads.entry(thread.into()).or_default();
                if self.latest_turn.get(thread).is_some_and(|id| id == turn)
                    && !self.measured.contains(&key)
                    && t.total_tokens
                        .zip(current.total_tokens)
                        .is_some_and(|(new, old)| new < old)
                {
                    self.ambiguous_reset = true;
                }
                current.input_tokens = current.input_tokens.max(t.input_tokens);
                current.output_tokens = current.output_tokens.max(t.output_tokens);
                current.cached_input_tokens =
                    current.cached_input_tokens.max(t.cached_input_tokens);
                current.total_tokens = current.total_tokens.max(t.total_tokens);
                t
            }
            "turn/completed" if p["usage"].is_object() => {
                let Some(t) = Tokens::completed(p) else {
                    return;
                };
                self.per_turn.insert(key.clone(), t);
                t
            }
            _ => return,
        };
        if sample.measured() {
            self.measured.insert(key);
        }
    }
    pub fn summary(&self) -> (Tokens, bool) {
        let mut tokens = Tokens::default();
        for &v in self.threads.values().chain(self.per_turn.values()) {
            tokens.add(v);
        }
        (
            tokens,
            !self.ambiguous_reset
                && !self.observed.is_empty()
                && self.observed.is_subset(&self.measured)
                && self.observed.is_subset(&self.ended),
        )
    }
}
