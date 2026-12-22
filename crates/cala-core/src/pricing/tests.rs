use super::*;
use crate::sqlite::Db;
use anyhow::Result;
use rusqlite::params;
use serde_json::{json, Value};

#[test]
fn openai_keeps_service_tiers_and_context_prices_separate() -> Result<()> {
    let doc = "Standard
| Model | Short context input | Short context output | Short context cached input | Short context 30m write | Short context 12h write | Long context input | Long context output | Long context cached input | Long context 30m write | Long context 12h write |
| gpt-test (<272K context length) | $2 | $10 | $0.25 | - | - | $4 | $15 | $0.5 | - | - |
Fast
| Model | Input | Output | Cached input |
| gpt-test | $5 | $20 | $0.5 |
Batch
| Model | Input | Output | Cached input |
| gpt-test | $1 | $5 | $0.1 |";
    let prices = openai::parse(doc)?;
    assert_eq!(prices["gpt-test"].base.input, 2.);
    assert_eq!(prices["gpt-test@fast"].base.input, 5.);
    let cost = |input| {
        prices["gpt-test"].cost(
            0,
            Meter {
                input,
                ..Default::default()
            },
        )
    };
    assert_eq!(cost(272_000), Some(0.544));
    assert_eq!(cost(272_001), Some(1.088004));
    assert!(openai::parse(&doc.replace("$2 |", "bad |")).is_err());
    Ok(())
}

#[test]
fn claude_charges_separate_write_durations_and_cache_reads() -> Result<()> {
    let prices = anthropic::parse("## Model pricing
| Model | Base input tokens | 5m cache writes | 1h cache writes | Cache hits and refreshes | Output tokens |
| Claude Sonnet 4.6 | $3 / MTok | $3.75 / MTok | $6 / MTok | $0.30 / MTok | $15 / MTok |")?;
    let id = anthropic::model("claude-sonnet-4-6-20260101");
    let usage = Meter {
        input: 5000,
        cached: 2000,
        output: 1000,
        writes: [1000, 1000],
    };
    assert_eq!(prices[&id].cost(0, usage), Some(0.02835));
    Ok(())
}

#[test]
fn google_uses_paid_text_prices_and_known_effective_dates() -> Result<()> {
    let plans = google::parse(
        "
## Gemini Test
*[`gemini-test`](/docs/models/gemini-test)*
Standard
<table><tr><th>Feature</th><th>Free Tier</th><th>Paid Tier, per 1M tokens in USD</th></tr>
<tr><td>Input price</td><td>$0</td><td>$1 through December 31, 2026.
$2 starting January 1, 2027.</td></tr>
<tr><td>Output price (including thinking tokens)</td><td>$0</td><td>$4
$8 starting January 1, 2027.</td></tr>
<tr><td>Context caching price</td><td>$0</td><td>$0.1
$0.2 starting January 1, 2027.
$9 per hour</td></tr></table>",
    )?;
    let usage = Meter {
        input: 2000,
        cached: 1000,
        output: 1000,
        ..Default::default()
    };
    let plan = &plans["gemini-test"];
    assert_eq!(plan.cost(1798761599999, usage), Some(0.0051));
    assert_eq!(plan.cost(1798761600000, usage), Some(0.0102));
    Ok(())
}

#[test]
fn invalid_documents_never_produce_an_empty_replacement() {
    for source in SOURCES {
        assert!((source.parse)("<html>Service unavailable</html>").is_err());
    }
}

#[test]
fn upgrades_keep_old_per_token_prices_and_do_not_backfill_new_models() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = Db::open(&path, dir.path())?;
    db.0.lock().unwrap().execute_batch(
        "DROP TABLE price_history; DROP TABLE price_sources; DROP TRIGGER retain_price_source;
        INSERT INTO model_connections VALUES('old','Test','openrouter','https://example.invalid');",
    )?;
    drop(db);
    let folder = dir.path().join("model-prices");
    std::fs::create_dir(&folder)?;
    std::fs::write(
        folder.join("old"),
        r#"{"demo":{"input":"0.000001","output":"0.000003"}}"#,
    )?;
    let db = Db::open(&path, dir.path())?;
    let usage = Meter {
        input: 100_000,
        ..Default::default()
    };
    let new_rate = Rates::per_token(&json!("0.000002"), &json!("0.000003"), &Value::Null).unwrap();
    save_catalog(
        &db,
        "old",
        "https://example.invalid",
        &Catalog::from([("demo".into(), new_rate.into())]),
    )?;
    db.0.lock()
        .unwrap()
        .execute("DELETE FROM model_connections WHERE id='old'", [])?;
    let c = db.0.lock().unwrap();
    let prices = Prices::for_account(&c, "old")?;
    let agy = Prices::for_account(&c, "native-agy")?;
    assert!(prices.router());
    assert_eq!(
        prices.connection("demo", 1)?.unwrap().cost(1, usage),
        Some(0.1)
    );
    assert_eq!(
        prices
            .connection("demo", i64::MAX)?
            .unwrap()
            .cost(i64::MAX, usage),
        Some(0.2)
    );
    assert!(agy.official("gemini-4-carbon", 1, "")?.is_none());
    assert!(agy.official("gpt-5.4", 1, "")?.is_none());
    assert!(Prices::for_account(&c, "custom")?
        .official("gemini-4-carbon", i64::MAX, "")?
        .is_none());
    assert_eq!(
        agy.official("gemini-4-carbon", i64::MAX, "")?
            .unwrap()
            .cost(i64::MAX, usage),
        Some(0.4)
    );
    Ok(())
}

#[test]
fn price_changes_only_affect_later_turns_in_both_reports_even_after_restart() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = Db::open(&path, dir.path())?;
    let topic = db.topics().topic("inspiration", "Prices")?;
    let task = db.tasks().task(&topic.id, "A", "a", "ask_for_approval")?;
    let change = |at: i64, input| -> Result<()> {
        let mut c = db.0.lock().unwrap();
        let tx = c.transaction()?;
        let plans = Catalog::from([(
            "gpt-test".into(),
            Rates {
                input,
                output: 0.,
                cached: 0.,
                writes: None,
            }
            .into(),
        )]);
        store::record(&tx, "openai", at * 86_400, &plans)?;
        tx.commit()?;
        Ok(())
    };
    let write = |ms: i64, kind: &str, payload: Value| -> Result<()> {
        db.0.lock().unwrap().execute(
            "INSERT INTO events(task_id,kind,payload,created_at)
            VALUES(?,?,?,strftime('%Y-%m-%dT%H:%M:%fZ',?/1000.0,'unixepoch'))",
            params![task.id, kind, payload.to_string(), ms * 86_400],
        )?;
        Ok(())
    };
    let turn = |ms, id| -> Result<()> {
        write(
            ms,
            "turn.started",
            json!({"thread_id":id,"turn_id":id,"provider_id":"chatgpt-pool","model":"gpt-test"}),
        )?;
        write(
            ms + 100,
            "agent.frame",
            json!({"method":"thread/tokenUsage/updated","params":{"threadId":id,"turnId":id,
            "tokenUsage":{"total":{"inputTokens":100000,"outputTokens":0,"totalTokens":100000}}}}),
        )
    };
    let cost =
        |db: &Db| -> Result<Value> { Ok(db.provider_usage()?["chatgpt-pool"]["cost_usd"].clone()) };
    change(1000, 1.)?;
    turn(1999, "before")?;
    db.import_usage(&task.id)?;
    assert_eq!(cost(&db)?, 0.1);
    change(2000, 4.)?;
    assert_eq!(cost(&db)?, 0.1);
    turn(2000, "after")?;
    db.import_usage(&task.id)?;
    change(3000, 4.)?;
    change(4000, 2.)?;
    assert_eq!(cost(&db)?, 0.5);
    assert_eq!(
        db.0.lock().unwrap().query_row(
            "SELECT count(*) FROM price_history WHERE model='gpt-test'",
            [],
            |r| r.get::<_, i64>(0)
        )?,
        3
    );
    drop(db);
    let db = Db::open(&path, dir.path())?;
    assert_eq!(cost(&db)?, 0.5);
    let days = db.token_activity(
        "personal",
        None,
        &[86_400_000, 172_800_000, 259_200_000],
        None,
    )?;
    assert_eq!(days["days"][0]["cost_usd"], 0.1);
    assert_eq!(days["days"][1]["cost_usd"], 0.4);
    Ok(())
}

#[test]
fn native_turns_use_request_lengths_and_agent_cache_counters() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Db::open(&dir.path().join("db"), dir.path())?;
    let topic = db.topics().topic("inspiration", "Metering")?;
    let task = db.tasks().task(&topic.id, "A", "a", "ask_for_approval")?;
    let log = |kind: &str, p: Value| db.tasks().event(&task.id, kind, p);
    for (provider, model) in [
        ("native-codex", "gpt-5.4"),
        ("native-claude", "sonnet"),
        ("native-agy", "gemini-4-carbon"),
    ] {
        log(
            "turn.started",
            json!({"thread_id":provider,"turn_id":"turn","provider_id":provider,"model":model}),
        )?;
    }
    // Two short requests cross the long threshold only when added together.
    for count in [150000, 150000, 300000] {
        log(
            "agent.frame",
            json!({"method":"thread/tokenUsage/updated","params":{"threadId":"native-codex","turnId":"turn","tokenUsage":{
                "total":{"inputTokens":count,"outputTokens":0,"totalTokens":count},
                "last":{"inputTokens":150000,"outputTokens":0,"totalTokens":150000}
            }}}),
        )?;
    }
    let claude = json!({"type":"result","modelUsage":{"claude-sonnet-4-6":{}},
        "usage":{"input_tokens":1000,"output_tokens":1000,"cache_read_input_tokens":2000,
            "cache_creation_input_tokens":2000,"cache_creation":{"ephemeral_5m_input_tokens":1000,"ephemeral_1h_input_tokens":1000}}});
    let gemini = json!({"stopReason":"end_turn","usage":{"inputTokens":3000,"cachedReadTokens":1000,"outputTokens":1000,"totalTokens":4000}});
    for (thread, result) in [("native-claude", claude), ("native-agy", gemini)] {
        log(
            "agent.frame",
            json!({"method":"turn/completed","params":{"threadId":thread,"turn":{"id":"turn","error":result}}}),
        )?;
    }
    db.import_usage(&task.id)?;
    let accounts = db.provider_usage()?;
    assert_eq!(accounts["native-codex"]["cost_usd"], 0.75);
    assert_eq!(accounts["native-claude"]["cost_usd"], 0.02835);
    assert_eq!(accounts["native-agy"]["cost_usd"], 0.0282);
    let activity = db.token_activity("personal", None, &[0, 4_102_444_800_000], None)?;
    let cost = activity["days"][0]["cost_usd"].as_f64().unwrap();
    assert!((cost - 0.80655).abs() < 1e-9);
    Ok(())
}

#[test]
fn replacing_a_gateway_retires_its_prices_without_rewriting_prior_turns() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Db::open(&dir.path().join("db"), dir.path())?;
    let rates = Rates::per_token(&json!("0.01"), &json!("0.02"), &Value::Null).unwrap();
    let plans = Catalog::from([("same-model".into(), rates.into())]);
    {
        let mut c = db.0.lock().unwrap();
        let tx = c.transaction()?;
        tx.execute("INSERT INTO model_connections VALUES ('gateway','Gateway','custom-openai','https://first.invalid')",[])?;
        store::record(&tx, "gateway", 1, &plans)?;
        tx.execute(
            "UPDATE model_connections SET base_url='https://second.invalid' WHERE id='gateway'",
            [],
        )?;
        tx.commit()?;
    }
    save_catalog(&db, "gateway", "https://first.invalid", &plans)?;
    let c = db.0.lock().unwrap();
    let prices = Prices::for_account(&c, "gateway")?;
    assert!(prices.connection("same-model", 1)?.is_some());
    assert!(prices.connection("same-model", i64::MAX)?.is_none());
    Ok(())
}

#[test]
fn native_service_tier_is_frozen_when_only_the_start_reports_it() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Db::open(&dir.path().join("db"), dir.path())?;
    {
        let mut c = db.0.lock().unwrap();
        let tx = c.transaction()?;
        let plans = [("gpt-test", 2.), ("gpt-test@fast", 5.)]
            .into_iter()
            .map(|(id, input)| {
                (
                    id.to_owned(),
                    Rates {
                        input,
                        cached: 0.,
                        output: 0.,
                        writes: None,
                    }
                    .into(),
                )
            })
            .collect();
        store::record(&tx, "openai", 0, &plans)?;
        tx.commit()?;
    }
    let topic = db.topics().topic("inspiration", "Fast")?;
    let tasks = db.tasks();
    let task = tasks
        .task(&topic.id, "Read", "Read", "ask_for_approval")?
        .id;
    tasks.claim(&task, None, false)?;
    let turn = tasks.start_turn(
        &task,
        "thread",
        &json!({"id":"one","serviceTier":"priority"}),
        &json!({"agent":"codex", "model":"gpt-test","provider_id":"native-codex"}),
    )?;
    tasks.event(
        &task,
        "agent.frame",
        json!({"method":"thread/tokenUsage/updated",
        "params":{"threadId":"thread","turnId":turn,"tokenUsage":{"total":{
            "totalTokens":100000,"inputTokens":100000,"outputTokens":0,"cachedInputTokens":0
        }}}}),
    )?;
    tasks.finish(&task, "completed", json!({}))?;
    assert_eq!(db.provider_usage()?["native-codex"]["cost_usd"], 0.5);
    Ok(())
}
