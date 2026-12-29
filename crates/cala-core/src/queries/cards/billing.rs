//! Attribute each turn to its execution-time account, including after a handoff.
use super::usage::{Samples, Tokens};
use crate::pricing::{dollars, Meter, Prices};
use crate::sqlite::Db;
use anyhow::Result;
use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Default, Clone)]
pub(super) struct Selection {
    pub(super) account: Option<String>,
    pub(super) model: Option<String>,
}

#[derive(Default)]
pub(super) struct Turn {
    pub(super) selection: Selection,
    pub(super) started_at: i64,
    tier: &'static str,
    writes: [u64; 2],
    requests: Vec<(u64, Meter)>,
    pub(super) watermark: Option<Tokens>,
    pub(super) usage: Option<Tokens>,
    pub(super) raw_acp_input: Option<u64>,
    pub(super) estimated_watermark: Option<f64>,
    receipts: HashMap<String, f64>,
    samples: Samples,
}

#[derive(Default)]
pub(super) struct Quote {
    pub(super) usd: Option<f64>,
    pub(super) reported: bool,
}

impl Tokens {
    fn meter(self) -> Option<Meter> {
        Some(Meter {
            input: self.input_tokens?,
            output: self.output_tokens?,
            cached: self.cached_input_tokens.unwrap_or(0),
            ..Meter::default()
        })
    }
}

fn tier(frame: &Value) -> Option<&'static str> {
    let p = &frame["params"];
    match frame["service_tier"]
        .as_str()
        .or_else(|| p["turn"]["serviceTier"].as_str())
        .or_else(|| p["tokenUsage"]["serviceTier"].as_str())
        .or_else(|| p["turn"]["error"]["usage"]["speed"].as_str())?
    {
        "fast" | "priority" => Some("fast"),
        "ultrafast" => Some("ultrafast"),
        "standard" | "default" => Some(""),
        _ => None,
    }
}

impl Turn {
    pub(super) fn new(
        account: Option<String>,
        model: Option<String>,
        started_at: i64,
        frame: &Value,
    ) -> Self {
        Self {
            selection: Selection { account, model },
            started_at,
            tier: tier(frame).unwrap_or_default(),
            ..Self::default()
        }
    }

    pub(super) fn event(&mut self, kind: &str, frame: &Value) {
        if let Some(tier) = tier(frame) {
            self.tier = tier;
        }
        let p = &frame["params"];
        let usage = &p["tokenUsage"];
        match kind {
            "model/rerouted" => self.selection.model = p["toModel"].as_str().map(str::to_owned),
            "thread/tokenUsage/updated" if usage["total"].is_object() => {
                let sample = Tokens::native(&usage["total"]);
                if let Some(n) = sample.total_tokens.filter(|n| {
                    self.watermark
                        .and_then(|old| old.total_tokens)
                        .is_none_or(|old| *n > old)
                }) {
                    if let Some(request) = Tokens::native(&usage["last"]).meter() {
                        self.requests.push((n, request));
                    }
                }
                if self
                    .watermark
                    .is_none_or(|old| sample.total_tokens >= old.total_tokens)
                {
                    self.watermark = Some(sample);
                }
            }
            "usage/sample" => {
                self.samples.observe(p);
                if let (Some(message), Some(cost)) =
                    (p["message"].as_str(), dollars(&p["usage"]["cost"]))
                {
                    self.receipts.insert(message.into(), cost);
                }
            }
            "turn/completed" => {
                let result = &p["turn"]["error"];
                if let Some(usage) = Tokens::completed(result) {
                    self.usage = Some(usage);
                    let u = &result["usage"];
                    self.raw_acp_input = u["inputTokens"].as_u64();
                    let long = u["cache_creation"]["ephemeral_1h_input_tokens"]
                        .as_u64()
                        .unwrap_or(0);
                    let short = u["cache_creation"]["ephemeral_5m_input_tokens"]
                        .as_u64()
                        .unwrap_or_else(|| {
                            u["cache_creation_input_tokens"]
                                .as_u64()
                                .unwrap_or(0)
                                .saturating_sub(long)
                        });
                    self.writes = [short, long];
                    if let Some(model) = result["modelUsage"]
                        .as_object()
                        .filter(|models| models.len() == 1)
                        .and_then(|models| models.keys().next())
                    {
                        self.selection.model = Some(model.clone());
                    }
                }
                if result["type"] == "result" {
                    // Claude reports a client-side cumulative estimate, including resumed spend.
                    if let Some(v) = dollars(&result["total_cost_usd"]) {
                        self.estimated_watermark = Some(v);
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn finish_samples(&mut self) {
        if self.usage.is_none() {
            self.usage = self.samples.total();
        }
    }

    pub(super) fn claude_delta(&self, baseline: &mut Option<f64>) -> Option<f64> {
        let previous = std::mem::replace(baseline, self.estimated_watermark)?;
        self.estimated_watermark
            .filter(|v| *v >= previous)
            .map(|v| v - previous)
    }

    pub(super) fn quote(
        &self,
        connection: &Connection,
        tokens: Option<Tokens>,
        claude: Option<f64>,
    ) -> Result<Quote> {
        let account = self.selection.account.as_deref().unwrap_or_default();
        let prices = Prices::for_account(connection, account)?;
        if prices.router() && !self.receipts.is_empty() {
            return Ok(Quote {
                usd: Some(self.receipts.values().sum()),
                reported: true,
            });
        }
        let Some((model, mut total)) = self
            .selection
            .model
            .as_deref()
            .zip(tokens.and_then(Tokens::meter))
        else {
            return Ok(Quote {
                usd: claude,
                reported: false,
            });
        };
        total.writes = self.writes;
        // A resumed Codex turn can first replay the preceding cumulative sample.
        let base = self
            .watermark
            .and_then(|w| w.total_tokens)
            .unwrap_or(0)
            .saturating_sub(tokens.and_then(|t| t.total_tokens).unwrap_or(0));
        let requests: Vec<_> = self
            .requests
            .iter()
            .filter(|(n, _)| *n > base)
            .map(|(_, v)| *v)
            .collect();
        let price = |plan: crate::pricing::Plan| plan.estimate(self.started_at, total, &requests);
        let mut usd = prices
            .connection(model, self.started_at)?
            .and_then(price)
            .or(claude);
        if usd.is_none() {
            usd = prices
                .official(model, self.started_at, self.tier)?
                .and_then(price);
        }
        Ok(Quote {
            usd,
            reported: false,
        })
    }
}

#[derive(Default)]
struct Summary {
    tokens: Tokens,
    turns: usize,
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
        value["cost_usd"] = json!(if self.turns == 0 { Some(0.) } else { self.cost });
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

impl Db {
    pub(crate) fn provider_usage(&self) -> Result<HashMap<String, Value>> {
        self.read_report(|c| {
            let tx = c.unchecked_transaction()?;
            let mut statement = tx.prepare_cached(
                "SELECT account,sum(input),sum(output),sum(cached),sum(total),
            sum(turns),sum(cost_usd),max(reported),max(estimated)
            FROM token_usage_history WHERE account<>'' GROUP BY account",
            )?;
            let rows = statement.query_map([], |r| {
                let summary = Summary {
                    tokens: Tokens {
                        input_tokens: r.get(1)?,
                        output_tokens: r.get(2)?,
                        cached_input_tokens: r.get(3)?,
                        total_tokens: r.get(4)?,
                    },
                    turns: r.get(5)?,
                    cost: r.get(6)?,
                    reported: r.get(7)?,
                    estimated: r.get(8)?,
                };
                Ok((r.get::<_, String>(0)?, summary))
            })?;
            let mut accounts = rows.collect::<rusqlite::Result<HashMap<_, _>>>()?;
            let zone: String = tx.query_row(
                "SELECT usage_zone FROM pairing_host WHERE singleton=1",
                [],
                |r| r.get(0),
            )?;
            for live in super::history::live(&tx, None, None, &zone, true)? {
                let Some(account) = live.selection.account.filter(|v| !v.is_empty()) else {
                    continue;
                };
                let summary = accounts.entry(account).or_default();
                summary.turns += 1;
                summary.tokens.add(live.tokens);
                if let Some(usd) = live.cost.usd {
                    *summary.cost.get_or_insert(0.) += usd;
                    summary.reported |= live.cost.reported;
                    summary.estimated |= !live.cost.reported;
                }
            }
            Ok(accounts.into_iter().map(|(k, v)| (k, v.view())).collect())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subscription_estimates_require_a_recognized_provider_and_model() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("db"), dir.path()).unwrap();
        let c = db.0.lock().unwrap();
        let quote = |account: &str, model: &str| {
            let turn = Turn::new(Some(account.into()), Some(model.into()), 0, &Value::Null);
            let tokens = Tokens {
                input_tokens: Some(1_000_000),
                cached_input_tokens: Some(800_000),
                output_tokens: Some(100_000),
                total_tokens: Some(1_100_000),
            };
            turn.quote(&c, Some(tokens), None).unwrap().usd
        };
        assert_eq!(quote("chatgpt-pool", "gpt-5.4"), Some(2.2));
        assert_eq!(quote("native-codex", "unpriced"), None);
        assert_eq!(quote("custom", "gpt-5.4"), None);
    }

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
        crate::pricing::save_catalog(
            &db,
            "a",
            "https://example.invalid",
            &[
                (
                    "other",
                    crate::pricing::Rates::per_token(
                        &json!("0.001"),
                        &json!("0.002"),
                        &json!("0.0005"),
                    )
                    .unwrap(),
                ),
                (
                    "free",
                    crate::pricing::Rates::per_token(&json!("0"), &json!("0"), &Value::Null)
                        .unwrap(),
                ),
            ]
            .into_iter()
            .map(|(id, rates)| (id.to_owned(), rates.into()))
            .collect(),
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
        db.import_usage(&task)?;
        let activity = db.token_activity("personal", None, &[0, 4_102_444_800_000], None)?;
        let day = &activity["days"][0];
        assert_eq!(day["cache_input_tokens"], 15);
        assert_eq!(day["cached_input_tokens"], 4);
        assert_eq!(day["cost_usd"], 0.012);
        let current = db.provider_usage()?;
        assert!(current["a"].get("complete").is_none());
        assert!(current["a"].get("cost_complete").is_none());
        assert_eq!(current["a"]["total_tokens"], 17);
        assert_eq!(current["a"]["cost_usd"], 0.012);
        assert_eq!(current["a"]["cost_source"], "estimated");
        assert_eq!(current["b"]["total_tokens"], 3);
        assert!(current["b"]["cost_usd"].is_null());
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
        assert!(!db.provider_usage()?.contains_key("c"));
        end(
            "3",
            json!({"type":"result","usage":{"input_tokens":0,"output_tokens":0},"total_cost_usd":0.25}),
        )?;
        start("4")?;
        end(
            "4",
            json!({"type":"result","usage":{"input_tokens":8,"output_tokens":2},"total_cost_usd":0.40}),
        )?;
        db.import_usage(&task)?;
        let first = db.provider_usage()?;
        assert_eq!(first["c"]["cost_usd"], 0.40);
        assert_eq!(first["c"]["total_tokens"], 10);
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
        db.import_usage(&task)?;
        assert_eq!(db.provider_usage()?["c"]["cost_usd"], 0.525);

        log(
            "turn.started",
            json!({"thread_id":"messages","turn_id":"paid","provider_id":"a","model":"other"}),
        )?;
        let receipt = json!({"threadId":"messages","turnId":"paid","event":{"type":"assistant","message":{"id":"response-id","usage":{"cost":0.125}}}});
        frame("claude/event", receipt.clone())?;
        frame("claude/event", receipt)?;
        // A message without a price must not replace recorded charges with a whole-turn estimate.
        frame(
            "claude/event",
            json!({"threadId":"messages","turnId":"paid","event":{"type":"assistant","message":{"id":"no-charge-data","usage":{}}}}),
        )?;
        frame(
            "turn/completed",
            json!({"threadId":"messages","turn":{"id":"paid","error":{"type":"result","usage":{"input_tokens":1,"output_tokens":2},"total_cost_usd":1.0}}}),
        )?;
        db.import_usage(&task)?;
        assert_eq!(db.provider_usage()?["a"]["cost_source"], "mixed");
        assert_eq!(db.provider_usage()?["a"]["cost_usd"], 0.137);

        let activity = db.token_activity("personal", None, &[0, 4_102_444_800_000], None)?;
        let day = &activity["days"][0];
        assert_eq!(day["cache_input_tokens"], 15);
        assert!((day["cost_usd"].as_f64().unwrap() - (0.137 + 0.525)).abs() < 1e-9);
        crate::pricing::save_catalog(&db, "a", "https://example.invalid", &Default::default())?;
        let expected = db.provider_usage()?;
        assert_eq!(expected["a"]["cost_usd"], 0.137);
        assert_eq!(expected["b"]["total_tokens"], 3);
        drop(db);
        assert_eq!(Db::open(&path, dir.path())?.provider_usage()?, expected);
        let empty = empty_provider_usage();
        assert_eq!(empty["total_tokens"], 0);
        assert_eq!(empty["cost_usd"], 0.0);
        Ok(())
    }
}
