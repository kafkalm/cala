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
        if frame["type"] == "result" || frame["claude"] == "result" {
            Some(Self::claude(&frame["usage"]))
        } else if frame["stopReason"].is_string() {
            Some(Self::acp(&frame["usage"]))
        } else {
            None
        }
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

type Turn = (String, String);
#[derive(Default)]
pub(super) struct Usage {
    // Codex reports a watermark for the entire native thread. Claude streaming
    // input and the ACP prompt response report a single turn.
    settled: Tokens,
    threads: HashMap<String, Tokens>,
    per_turn: HashMap<Turn, Tokens>,
    observed: HashSet<Turn>,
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
        let (Some(thread), Some(turn)) = (p["thread"].as_str(), p["turn"].as_str()) else {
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
        tokens
    }
}
