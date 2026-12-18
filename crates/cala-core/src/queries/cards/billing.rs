//! Attribute each turn to its execution-time account, including after a handoff.
use super::usage::Tokens;
use crate::sqlite::Db;
use anyhow::Result;
use rusqlite::Connection;
use serde_json::{json, Value};
use std::{collections::HashMap, fs, path::Path};

#[derive(Default, Clone)]
struct Selection {
    account: Option<String>,
    model: Option<String>,
}

#[derive(Default)]
struct Turn {
    selection: Selection,
    watermark: Option<Tokens>,
    usage: Option<Tokens>,
    estimated_watermark: Option<f64>,
    messages: HashMap<String, Option<f64>>,
    ended: bool,
}

#[derive(Default)]
struct Thread {
    selected: Selection,
    indices: HashMap<String, usize>,
    turns: Vec<Turn>,
}

fn dollars(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|v| v.is_finite() && *v >= 0.)
}

impl Thread {
    fn event(&mut self, kind: &str, frame: &Value) {
        if kind == "session.ready" {
            self.selected = Selection {
                account: frame["provider"].as_str().map(str::to_owned),
                model: frame["model"].as_str().map(str::to_owned),
            };
            return;
        }
        let Some(id) = frame["turn"].as_str() else {
            return;
        };
        if kind == "turn.started" {
            if !self.indices.contains_key(id) {
                let mut selection = self.selected.clone();
                if let Some(account) = frame["provider"].as_str() {
                    selection.account = Some(account.into());
                }
                if let Some(model) = frame["model"].as_str() {
                    selection.model = Some(model.into());
                }
                self.indices.insert(id.into(), self.turns.len());
                self.turns.push(Turn {
                    selection,
                    ..Turn::default()
                });
            }
            return;
        }
        let Some(&i) = self.indices.get(id) else {
            return;
        };
        let t = &mut self.turns[i];
        match kind {
            "model/rerouted" => t.selection.model = frame["model"].as_str().map(str::to_owned),
            "thread/tokenUsage/updated" if frame["total"].is_object() => {
                let sample = Tokens::native(&frame["total"]);
                if t.watermark
                    .is_none_or(|old| sample.total_tokens >= old.total_tokens)
                {
                    t.watermark = Some(sample);
                }
            }
            "assistant.usage" => {
                if let Some(message) = frame["message"].as_str() {
                    let stored = t.messages.entry(message.into()).or_default();
                    if let Some(cost) = dollars(&frame["cost"]) {
                        *stored = Some(cost);
                    }
                }
            }
            "turn/completed" => {
                t.ended = true;
                if let Some(usage) = Tokens::completed(frame) {
                    t.usage = Some(usage);
                }
                if frame["claude"] == "result" {
                    // Claude reports a client-side cumulative estimate, including resumed spend.
                    if let Some(v) = dollars(&frame["claude_cost"]) {
                        t.estimated_watermark = Some(v);
                    }
                }
            }
            _ => {}
        }
    }

    fn accumulate(
        &self,
        accounts: &mut HashMap<String, Summary>,
        prices: &HashMap<String, Value>,
        routers: &std::collections::HashSet<String>,
    ) {
        let mut baseline = Tokens::default();
        let mut usd_baseline = 0.;
        let mut previous: Option<&Turn> = None;
        let mut unknown_tokens = false;
        let mut unknown_price = false;
        for t in &self.turns {
            let changed = previous.is_some_and(|p| p.selection.account != t.selection.account);
            unknown_tokens |= changed && previous.is_some_and(|p| p.watermark.is_none());
            unknown_price |= previous
                .is_some_and(|p| p.watermark.is_none() && p.selection.model != t.selection.model);
            let reset = t
                .watermark
                .and_then(|v| v.total_tokens)
                .zip(baseline.total_tokens)
                .is_some_and(|(n, o)| n < o);
            let tokens = t.usage.or_else(|| {
                t.watermark
                    .filter(|_| !unknown_tokens && !reset)
                    .map(|v| Tokens {
                        input_tokens: delta(v.input_tokens, baseline.input_tokens),
                        output_tokens: delta(v.output_tokens, baseline.output_tokens),
                        cached_input_tokens: delta(
                            v.cached_input_tokens,
                            baseline.cached_input_tokens,
                        ),
                        total_tokens: delta(v.total_tokens, baseline.total_tokens),
                    })
            });
            let price_gap = unknown_price;
            if let Some(v) = t.watermark {
                baseline = v;
                unknown_tokens = false;
                unknown_price = false;
            }
            let claude = t
                .estimated_watermark
                .filter(|v| {
                    *v >= usd_baseline && previous.is_none_or(|p| p.estimated_watermark.is_some())
                })
                .map(|v| v - usd_baseline);
            if let Some(v) = t.estimated_watermark {
                usd_baseline = v;
            }
            previous = Some(t);
            let Some(account) = t.selection.account.as_ref() else {
                continue;
            };
            let s = accounts.entry(account.clone()).or_default();
            s.turns += 1;
            let tokens = tokens.unwrap_or_default();
            s.tokens.add(tokens);
            s.tokens_partial |= !t.ended || !tokens.measured();
            let catalog = if price_gap && t.usage.is_none() {
                None
            } else {
                t.selection
                    .model
                    .as_ref()
                    .filter(|m| m.as_str() != "openrouter/auto")
                    .and_then(|m| prices.get(account)?.get(m))
                    .and_then(|p| estimate(p, tokens))
            };
            let receipts = routers.contains(account) && !t.messages.is_empty();
            let known_receipts = receipts
                .then(|| t.messages.values().flatten().copied().reduce(|a, b| a + b))
                .flatten();
            let finished_receipts = receipts && t.messages.values().all(Option::is_some);
            let estimate = catalog.or(claude);
            let reported = known_receipts.is_some() && (finished_receipts || estimate.is_none());
            let cost = if reported { known_receipts } else { estimate };
            if let Some(cost) = cost {
                s.cost = Some(s.cost.unwrap_or(0.) + cost);
                s.reported |= reported;
                s.estimated |= !reported;
                s.cost_partial |= reported && !finished_receipts;
            } else {
                s.cost_partial = true;
            }
            s.cost_partial |= !t.ended;
        }
    }
}

fn delta(new: Option<u64>, old: Option<u64>) -> Option<u64> {
    new?.checked_sub(old.unwrap_or(0))
}
fn estimate(rates: &Value, tokens: Tokens) -> Option<f64> {
    let input = dollars(&rates["input"])?;
    let output = dollars(&rates["output"])?;
    let cached = tokens.cached_input_tokens.unwrap_or(0);
    let amount = tokens.input_tokens?.checked_sub(cached)? as f64 * input
        + cached as f64 * dollars(&rates["cached"]).unwrap_or(input)
        + tokens.output_tokens? as f64 * output;
    amount.is_finite().then_some(amount)
}

#[derive(Default)]
struct Summary {
    tokens: Tokens,
    turns: usize,
    tokens_partial: bool,
    cost_partial: bool,
    cost: Option<f64>,
    reported: bool,
    estimated: bool,
}
impl Summary {
    fn view(&self) -> Value {
        let mut value = json!(self.tokens);
        if self.turns == 0 {
            for (_, field) in value.as_object_mut().unwrap() {
                *field = json!(0);
            }
        }
        value["complete"] = json!(!self.tokens_partial);
        value["cost_usd"] = json!(if self.turns == 0 { Some(0.) } else { self.cost });
        value["cost_complete"] = json!(!self.cost_partial);
        value["cost_source"] = json!(match (self.reported, self.estimated) {
            (true, true) => Some("mixed"),
            (true, false) => Some("reported"),
            (false, true) => Some("estimated"),
            _ => None,
        });
        value
    }
}
pub(crate) fn empty_provider_usage() -> Value {
    Summary::default().view()
}

#[derive(Default)]
pub(super) struct Billing {
    last_event: i64,
    threads: HashMap<(String, String), Thread>,
}
impl Billing {
    fn refresh(&mut self, c: &Connection) -> Result<()> {
        let latest: i64 =
            c.query_row("SELECT coalesce(max(id),0) FROM events", [], |r| r.get(0))?;
        if self.last_event == latest {
            return Ok(());
        }
        let mut q=c.prepare("SELECT e.id,e.task_id,e.event,json_patch(e.data,json_object(
                'provider',json_extract(r.payload,'$.provider_id'),'model',json_extract(r.payload,'$.model'),
                'claude_cost',json_extract(r.payload,'$.params.turn.error.total_cost_usd')))
            FROM card_events e JOIN events r ON r.id=e.id WHERE e.id>?1 AND e.id<=?2
                AND e.event IN ('turn.started','turn/completed','thread/tokenUsage/updated')
            UNION ALL SELECT id,task_id,'session.ready',json_object('thread',json_extract(payload,'$.thread_id'),
                'provider',json_extract(payload,'$.configuration.provider_id'),'model',json_extract(payload,'$.configuration.model'))
                FROM events WHERE id>?1 AND id<=?2 AND kind='session.ready'
            UNION ALL SELECT id,task_id,'model/rerouted',json_object('thread',json_extract(payload,'$.params.threadId'),
                'turn',json_extract(payload,'$.params.turnId'),'model',json_extract(payload,'$.params.toModel'))
                FROM events WHERE id>?1 AND id<=?2 AND kind='agent.frame' AND json_extract(payload,'$.method')='model/rerouted'
            UNION ALL SELECT id,task_id,'assistant.usage',json_object('thread',json_extract(payload,'$.params.threadId'),
                'turn',json_extract(payload,'$.params.turnId'),'message',json_extract(payload,'$.params.event.message.id'),
                'cost',json_extract(payload,'$.params.event.message.usage.cost'))
                FROM events WHERE id>?1 AND id<=?2 AND kind='agent.frame' AND json_extract(payload,'$.method')='claude/event'
                AND json_extract(payload,'$.params.event.type')='assistant' AND json_extract(payload,'$.params.event.parent_tool_use_id') IS NULL
            ORDER BY 1")?;
        let mut rows = q.query([self.last_event, latest])?;
        while let Some(r) = rows.next()? {
            let frame: Value = serde_json::from_str(r.get_ref(3)?.as_str()?)?;
            if let Some(thread) = frame["thread"].as_str() {
                self.threads
                    .entry((r.get(1)?, thread.into()))
                    .or_default()
                    .event(r.get_ref(2)?.as_str()?, &frame);
            }
            self.last_event = r.get(0)?;
        }
        self.last_event = latest;
        Ok(())
    }
}

impl Db {
    pub(crate) fn provider_usage(&self) -> Result<HashMap<String, Value>> {
        let c = self.0.lock().unwrap();
        let mut cache = self.2.lock().unwrap();
        cache.billing.refresh(&c)?;
        let mut prices = HashMap::new();
        let mut routers = std::collections::HashSet::new();
        let dir = c
            .path()
            .and_then(|p| Path::new(p).parent())
            .map(Path::to_owned);
        let providers = {
            let mut q=c.prepare("SELECT id,adapter FROM model_connections WHERE adapter IN ('responses','openai','anthropic','openrouter','custom-openai','custom-anthropic')")?;
            let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        drop(c);
        for (id, adapter) in providers {
            if adapter == "openrouter" {
                routers.insert(id.clone());
            }
            if let Some(rates) = dir
                .as_ref()
                .and_then(|d| fs::read(d.join("model-prices").join(&id)).ok())
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            {
                prices.insert(id, rates);
            }
        }
        let mut accounts = HashMap::new();
        for thread in cache.billing.threads.values() {
            thread.accumulate(&mut accounts, &prices, &routers);
        }
        Ok(accounts.into_iter().map(|(id, s)| (id, s.view())).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cost_and_usage_follow_historical_accounts_and_deduplicate_on_reopen() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("db");
        let db = Db::open(&path, dir.path())?;
        let topic = db.topics().topic("inspiration", "Billing")?;
        let task = db
            .tasks()
            .task(&topic.id, "Test", "Run", "ask_for_approval")?
            .id;
        db.0.lock().unwrap().execute(
            "INSERT INTO model_connections VALUES ('a','A','openrouter','https://example.invalid')",
            [],
        )?;
        fs::create_dir(dir.path().join("model-prices"))?;
        fs::write(
            dir.path().join("model-prices/a"),
            br#"{"other":{"input":"0.001","output":"0.002","cached":"0.0005"},"free":{"input":"0","output":"0"}}"#,
        )?;
        let log = |kind: &str, p: Value| db.tasks().event(&task, kind, p);
        let ready = |provider, model| {
            log(
                "session.ready",
                json!({"thread_id":"t","configuration":{"provider_id":provider,"model":model}}),
            )
        };
        let start = |turn| log("turn.started", json!({"thread_id":"t","turn_id":turn}));
        let frame =
            |method: &str, p: Value| log("agent.frame", json!({"method":method,"params":p}));
        let sample = |turn, total, input, out, cached| {
            frame(
                "thread/tokenUsage/updated",
                json!({"threadId":"t","turnId":turn,"tokenUsage":{"total":{"totalTokens":total,"inputTokens":input,"outputTokens":out,"cachedInputTokens":cached}}}),
            )
        };
        let end = |turn, error: Value| {
            frame(
                "turn/completed",
                json!({"threadId":"t","turn":{"id":turn,"error":error}}),
            )
        };
        ready("a", "original")?;
        start("one")?;
        sample("one", 12, 10, 2, 4)?;
        frame(
            "model/rerouted",
            json!({"threadId":"t","turnId":"one","toModel":"other"}),
        )?;
        end("one", Value::Null)?;
        ready("b", "custom")?;
        start("two")?;
        sample("two", 15, 12, 3, 4)?;
        sample("one", 12, 10, 2, 4)?;
        end("two", Value::Null)?;
        // A second model on the original account must use only its delta and own price.
        ready("a", "free")?;
        start("free-turn")?;
        sample("free-turn", 20, 15, 5, 4)?;
        end("free-turn", Value::Null)?;
        let current = db.provider_usage()?;
        assert_eq!(current["a"]["total_tokens"], 17);
        assert_eq!(current["a"]["cost_usd"], 0.012);
        assert_eq!(current["a"]["cost_source"], "estimated");
        assert_eq!(current["b"]["total_tokens"], 3);
        assert!(current["b"]["cost_usd"].is_null());
        assert_eq!(current["b"]["cost_complete"], false);
        assert_eq!(current["b"]["complete"], true);
        let start = |turn| {
            log(
                "turn.started",
                json!({"thread_id":"claude","turn_id":turn,"provider_id":"c","model":"custom"}),
            )
        };
        let end = |turn, error: Value| {
            frame(
                "turn/completed",
                json!({"threadId":"claude","turn":{"id":turn,"error":error}}),
            )
        };
        start("3")?;
        assert!(db.provider_usage()?["c"]["total_tokens"].is_null());
        end(
            "3",
            json!({"type":"result","usage":{"input_tokens":0,"output_tokens":0},"total_cost_usd":0.25}),
        )?;
        start("4")?;
        end(
            "4",
            json!({"type":"result","usage":{"input_tokens":8,"output_tokens":2},"total_cost_usd":0.40}),
        )?;
        let first = db.provider_usage()?;
        assert_eq!(first["c"]["cost_usd"], 0.40);
        assert_eq!(first["c"]["total_tokens"], 10);
        assert_eq!(first["c"]["cost_complete"], true);
        start("reset")?;
        end(
            "reset",
            json!({"type":"result","usage":{"input_tokens":1,"output_tokens":0},"total_cost_usd":0.125}),
        )?;
        start("after-reset")?;
        end(
            "after-reset",
            json!({"type":"result","usage":{"input_tokens":1,"output_tokens":0},"total_cost_usd":0.25}),
        )?;
        let partial = db.provider_usage()?;
        assert_eq!(partial["c"]["cost_complete"], false);
        assert_eq!(partial["c"]["cost_usd"], 0.525);

        log(
            "turn.started",
            json!({"thread_id":"messages","turn_id":"paid","provider_id":"a","model":"other"}),
        )?;
        let receipt = json!({"threadId":"messages","turnId":"paid","event":{"type":"assistant","message":{"id":"response-id","usage":{"cost":0.125}}}});
        frame("claude/event", receipt.clone())?;
        frame("claude/event", receipt)?;
        frame(
            "turn/completed",
            json!({"threadId":"messages","turn":{"id":"paid","error":{"type":"result","usage":{"input_tokens":1,"output_tokens":2},"total_cost_usd":1.0}}}),
        )?;
        assert_eq!(db.provider_usage()?["a"]["cost_source"], "mixed");
        assert_eq!(db.provider_usage()?["a"]["cost_usd"], 0.137);

        fs::write(dir.path().join("model-prices/a"), b"broken cache")?;
        let expected = db.provider_usage()?;
        assert_eq!(expected["a"]["cost_usd"], 0.125);
        assert_eq!(expected["a"]["cost_complete"], false);
        assert_eq!(expected["b"]["total_tokens"], 3);
        drop(db);
        assert_eq!(Db::open(&path, dir.path())?.provider_usage()?, expected);
        let empty = empty_provider_usage();
        assert_eq!(empty["total_tokens"], 0);
        assert_eq!(empty["cost_usd"], 0.0);
        Ok(())
    }
}
