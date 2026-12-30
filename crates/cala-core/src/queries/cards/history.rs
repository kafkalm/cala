//! Fold each task's new native reports into the daily totals at the same
//! transaction boundary that retires the turn. Readers never advance a cursor.
use super::{
    billing,
    store::Batch,
    usage::{Tokens, Usage},
    Card, Phase, Timeline,
};
use crate::agents::output_rate::Sample;
use anyhow::Result;
use jiff::{tz::TimeZone, Timestamp};
use rusqlite::{params, Connection, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Default, Serialize, Deserialize)]
struct Checkpoint {
    through: i64,
    thread: String,
    baseline: Baseline,
    settled: Tokens,
    clock: ClosedClock,
}

// At a terminal event no task timer is running. Store the elapsed totals
// with the existing session checkpoint, never a row per transition or turn.
#[derive(Default, Serialize, Deserialize)]
struct ClosedClock {
    through: i64,
    start: Option<i64>,
    end: Option<i64>,
    running: i64,
    waiting: i64,
}
impl ClosedClock {
    fn timeline(&self) -> Timeline {
        Timeline {
            start: self.start,
            end: self.end,
            running: self.running,
            waiting: self.waiting,
            ..Default::default()
        }
    }

    fn advance(&mut self, tx: &Transaction<'_>, task: &str) -> Result<()> {
        let mut card = Card {
            timeline: self.timeline(),
            cursor: self.through,
            ..Default::default()
        };
        read_clock(tx, task, &mut card, i64::MAX)?;
        if card.cursor > self.through && card.phase == Phase::Idle && card.timeline.end.is_some() {
            self.through = card.cursor;
            self.start = card.timeline.start;
            self.end = card.timeline.end;
            (self.running, self.waiting, _) = card.timeline.totals(self.end.unwrap());
        }
        Ok(())
    }
}

// Closed parallel sessions need interval boundaries to merge elapsed time.
// Skip model JSON and already-settled token frames even after cache eviction.
fn read_clock(c: &Connection, task: &str, card: &mut Card, end: i64) -> Result<()> {
    let mut stmt = c.prepare_cached(
        "SELECT id,CAST(round(unixepoch(created_at,'subsec')*1000) AS INTEGER),kind,
            CASE WHEN kind LIKE 'request.%' THEN
                json_object('id',payload->>'$.id','blocking',coalesce(payload->>'$.interaction.blocking',1))
            END
         FROM metric_events WHERE task_id=? AND id>? AND id<=?
           AND kind IN ('started','turn.started','session.agent_switched','request.pending',
                        'request.answered','request.expired','completed','failed','interrupted')
         ORDER BY id",
    )?;
    let mut rows = stmt.query(params![task, card.cursor, end])?;
    while let Some(row) = rows.next()? {
        let data = match row.get_ref(3)?.as_str_or_null()? {
            Some(raw) => serde_json::from_str(raw)?,
            None => Value::Null,
        };
        card.event(row.get(1)?, row.get_ref(2)?.as_str()?, &data);
        card.cursor = row.get(0)?;
        card.events += 1;
    }
    Ok(())
}

// A hot card may also contain events after the latest durable checkpoint.
// Only its terminal prefix is safe to reuse on the next process start.
pub(super) fn cache_settled(
    batch: &Batch<'_>,
    task: &str,
    saved: Option<&str>,
    card: &Card,
) -> Result<()> {
    if let Some(saved) = saved {
        let state: Checkpoint = serde_json::from_str(saved)?;
        if state.clock.through == card.cursor {
            batch.save_clock(task, card.cursor, &card.timeline);
        }
    }
    Ok(())
}

pub(super) fn resume(
    c: &Connection,
    task: &str,
    saved: Option<&str>,
    parallel: bool,
    batch: &Batch<'_>,
) -> Result<Card> {
    let Some(saved) = saved else {
        return Ok(Card::default());
    };
    let state: Checkpoint = serde_json::from_str(saved)?;
    if state.clock.through == 0 || state.through != state.clock.through {
        return Ok(Card::default());
    }
    let current = state.baseline.tokens.map(|tokens| (state.thread, tokens));
    let mut card = Card {
        usage: Usage::resume(state.settled, current),
        ..Default::default()
    };
    if parallel {
        card.timeline.start = state.clock.start;
        card.timeline.end = state.clock.end;
        card.cursor = batch
            .clock(task, state.through, &mut card.timeline)
            .unwrap_or_default();
        card.events = card.timeline.changes.len();
        if card.cursor < state.through {
            read_clock(c, task, &mut card, state.through)?;
            if card.cursor == state.through && card.phase == Phase::Idle {
                batch.save_clock(task, card.cursor, &card.timeline);
            }
        }
    } else {
        card.timeline = state.clock.timeline();
        card.cursor = state.through;
    }
    Ok(card)
}

#[derive(Serialize, Deserialize)]
struct Baseline {
    tokens: Option<Tokens>,
    usd: Option<f64>,
    // If a turn lacked a report, we may only attribute its next cumulative
    // reading when both belong to exactly the same daily group.
    gap: Option<(i64, String, String, String)>,
}

impl Default for Baseline {
    fn default() -> Self {
        Self {
            tokens: None,
            usd: Some(0.),
            gap: None,
        }
    }
}

impl Baseline {
    fn delta(&mut self, turn: &Turn, day: i64) -> Option<Tokens> {
        let bill = &turn.bill;
        if let Some(usage) = bill.usage {
            self.gap = None;
            return Some(usage);
        }
        let group = || {
            (
                day,
                turn.agent.clone(),
                bill.selection.model.clone().unwrap_or_default(),
                bill.selection.account.clone().unwrap_or_default(),
            )
        };
        let Some(new) = bill.watermark.filter(|w| w.total_tokens.is_some()) else {
            self.gap.get_or_insert_with(group);
            return None;
        };
        let old = self.tokens;
        if old.is_some_and(|v| v.total_tokens > new.total_tokens) {
            return None;
        }
        self.tokens = Some(new);
        if self.gap.take().is_some_and(|g| g != group()) {
            return None;
        }
        let Some(old) = old else { return Some(new) };
        let difference = |new: Option<u64>, old: Option<u64>| new?.checked_sub(old?);
        Some(Tokens {
            input_tokens: difference(new.input_tokens, old.input_tokens),
            output_tokens: difference(new.output_tokens, old.output_tokens),
            cached_input_tokens: difference(new.cached_input_tokens, old.cached_input_tokens),
            total_tokens: difference(new.total_tokens, old.total_tokens),
        })
    }
}

struct Turn {
    thread: String,
    agent: String,
    bill: billing::Turn,
    rate: Option<Sample>,
}

impl Turn {
    fn day(&self, zone: &TimeZone) -> Result<i64> {
        Ok(Timestamp::from_millisecond(self.bill.started_at)?
            .to_zoned(zone.clone())
            .start_of_day()?
            .timestamp()
            .as_millisecond())
    }

    fn basis(&self) -> Result<String> {
        Ok(self
            .rate
            .map(|s| serde_json::to_string(&s.basis))
            .transpose()?
            .unwrap_or_default())
    }
}

pub(crate) fn install_samples(tx: &Transaction<'_>) -> Result<()> {
    tx.execute_batch(&format!(
        include_str!("samples.sql"),
        predicate = include_str!("samples_where.sql"),
    ))?;
    Ok(())
}

pub(crate) fn migrate(tx: &Transaction<'_>) -> Result<()> {
    tx.execute_batch(include_str!("history.sql"))?;
    let zone = TimeZone::system();
    let name = zone.iana_name().unwrap_or("UTC");
    tx.execute("UPDATE pairing_host SET usage_zone=?", [name])?;
    let zone = TimeZone::get(name)?;
    let mut q =
        tx.prepare("SELECT DISTINCT task_id FROM metric_events WHERE kind='turn.started'")?;
    for task in q.query_map([], |r| r.get::<_, String>(0))? {
        settle(tx, &task?, &zone)?;
    }
    Ok(())
}

pub(crate) fn close(tx: &Transaction<'_>, task: &str) -> Result<()> {
    let zone: String = tx
        .prepare_cached("SELECT usage_zone FROM pairing_host WHERE singleton=1")?
        .query_row([], |r| r.get(0))?;
    settle(tx, task, &TimeZone::get(&zone)?)
}

// Only amend the affected counters. Re-settling would reprice historical
// turns and could advance the checkpoint past an unfinished turn.
pub(crate) fn repair_acp_cache(tx: &Transaction<'_>) -> Result<()> {
    let zone: String = tx.query_row(
        "SELECT usage_zone FROM pairing_host WHERE singleton=1",
        [],
        |r| r.get(0),
    )?;
    let zone = TimeZone::get(&zone)?;
    let mut tasks = tx.prepare(
        "SELECT s.task_id,o.project_id,s.usage_state->>'$.through'
         FROM sessions s JOIN tasks t ON t.id=s.task_id JOIN topics o ON o.id=t.topic_id
         WHERE s.usage_state->>'$.settled.input_tokens' IS NOT NULL AND EXISTS (
             SELECT 1 FROM metric_events WHERE task_id=s.task_id AND kind='agent.frame'
             AND payload->>'$.method'='turn/completed'
             AND (payload->>'$.params.turn.error.usage.cachedReadTokens'>0
                  OR payload->>'$.params.turn.error.usage.cachedWriteTokens'>0))",
    )?;
    let mut update = tx.prepare(
        "UPDATE token_usage_history SET input=input+?, cache_input=cache_input+?, cache_read=cache_read+?
         WHERE project_id=? AND day_ms=? AND agent=? AND model=? AND account=? AND basis=?")?;
    let mut rows = tasks.query([])?;
    while let Some(row) = rows.next()? {
        let task = row.get_ref(0)?.as_str()?;
        let project = row.get_ref(1)?.as_str()?;
        let mut extra = 0;
        for turn in read_turns(tx, task, &mut 0, row.get(2)?)? {
            let bill = &turn.bill;
            let (Some(tokens), Some(raw)) = (bill.usage, bill.raw_acp_input) else {
                continue;
            };
            let Some(input) = tokens.input_tokens.filter(|n| *n > raw) else {
                continue;
            };
            let (old_input, old_read) = Tokens {
                input_tokens: Some(raw),
                ..tokens
            }
            .cache_counts();
            let (new_input, new_read) = tokens.cache_counts();
            update.execute(params![
                input - raw,
                new_input - old_input,
                new_read - old_read,
                project,
                turn.day(&zone)?,
                turn.agent,
                bill.selection.model.as_deref().unwrap_or_default(),
                bill.selection.account.as_deref().unwrap_or_default(),
                turn.basis()?
            ])?;
            extra += input - raw;
        }
        if extra > 0 {
            tx.execute(
                "UPDATE sessions SET usage_state=json_set(usage_state,'$.settled.input_tokens',
                (usage_state->>'$.settled.input_tokens')+?) WHERE task_id=?",
                params![extra, task],
            )?;
        }
    }
    Ok(())
}

impl Checkpoint {
    fn advance(&mut self, turn: &Turn, day: i64) -> Option<Tokens> {
        // A session can resume only its bound native thread. Handoffs
        // replace it, so fold the old watermark into the scalar card total.
        if self.thread != turn.thread {
            if let Some(previous) = self.baseline.tokens {
                self.settled.add(previous);
            }
            self.thread.clone_from(&turn.thread);
            self.baseline = Baseline::default();
        }
        if let Some(usage) = turn.bill.usage {
            self.settled.add(usage);
        }
        self.baseline.delta(turn, day)
    }
}

pub(super) struct Reading {
    pub day: i64,
    pub agent: String,
    pub selection: billing::Selection,
    pub tokens: Tokens,
    pub cost: billing::Quote,
}

// Read active turns in the same WAL snapshot as the settled totals. Advance
// a local copy of each checkpoint so a refresh never writes or counts twice.
pub(super) fn live(
    tx: &Transaction<'_>,
    space: Option<&str>,
    project: Option<&str>,
    zone: &str,
    prices: bool,
) -> Result<Vec<Reading>> {
    let mut stmt = tx.prepare_cached(
        "SELECT s.task_id,s.usage_state FROM sessions s
         JOIN tasks t ON t.id=s.task_id JOIN topics o ON o.id=t.topic_id
         WHERE s.active_turn_id IS NOT NULL AND (?1 IS NULL OR o.project_id IN
            (SELECT project_id FROM space_projects WHERE space_id=?1))
            AND (?2 IS NULL OR o.project_id=?2)",
    )?;
    let mut rows = stmt.query(params![space, project])?;
    let zone = TimeZone::get(zone)?;
    let mut readings = Vec::new();
    while let Some(row) = rows.next()? {
        let task = row.get_ref(0)?.as_str()?;
        let mut state: Checkpoint = row
            .get_ref(1)?
            .as_str_or_null()?
            .map(serde_json::from_str)
            .transpose()?
            .unwrap_or_default();
        for turn in read_turns(tx, task, &mut state.through, i64::MAX)? {
            let day = turn.day(&zone)?;
            let Some(tokens) = state.advance(&turn, day) else {
                continue;
            };
            let cost = if prices {
                turn.bill.quote(tx, Some(tokens), None)?
            } else {
                billing::Quote::default()
            };
            readings.push(Reading {
                day,
                agent: turn.agent,
                selection: turn.bill.selection,
                tokens,
                cost,
            });
        }
    }
    Ok(readings)
}

fn settle(tx: &Transaction<'_>, task: &str, zone: &TimeZone) -> Result<()> {
    let (project, saved, terminal): (String, Option<String>, bool) = tx
        .prepare_cached(
            "SELECT o.project_id,s.usage_state,t.status IN ('completed','failed','interrupted')
             FROM sessions s JOIN tasks t ON t.id=s.task_id
             JOIN topics o ON o.id=t.topic_id WHERE s.task_id=?",
        )?
        .query_row([task], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let mut state: Checkpoint = saved
        .as_deref()
        .map(serde_json::from_str)
        .transpose()?
        .unwrap_or_default();
    let turns = read_turns(tx, task, &mut state.through, i64::MAX)?;
    let mut add = tx.prepare_cached(include_str!("add_usage.sql"))?;
    for turn in turns {
        let bill = &turn.bill;
        let day = turn.day(zone)?;
        let tokens = state.advance(&turn, day);
        let cost = bill.quote(tx, tokens, bill.claude_delta(&mut state.baseline.usd))?;
        let t = tokens.unwrap_or_default();
        let (input, cached) = t.cache_counts();
        let (output, ms) = turn
            .rate
            .map(|s| (s.usage.output_tokens, s.usage.duration_ms))
            .unwrap_or_default();
        add.execute(params![
            day,
            project,
            turn.agent,
            bill.selection.model.as_deref().unwrap_or_default(),
            bill.selection.account.as_deref().unwrap_or_default(),
            turn.basis()?,
            t.input_tokens,
            t.output_tokens,
            t.cached_input_tokens,
            t.total_tokens,
            input,
            cached,
            cost.usd,
            cost.reported,
            cost.usd.is_some() && !cost.reported,
            output,
            ms
        ])?;
    }
    if terminal {
        state.clock.advance(tx, task)?;
        state.through = state.through.max(state.clock.through);
    }
    tx.prepare_cached("UPDATE sessions SET active_turn_id=NULL,usage_state=? WHERE task_id=?")?
        .execute(params![serde_json::to_string(&state)?, task])?;
    Ok(())
}

// Normally one turn. During the v15 migration the same reducer consumes the
// older task once in start order, including late and duplicated native frames.
fn read_turns(tx: &Transaction<'_>, task: &str, through: &mut i64, end: i64) -> Result<Vec<Turn>> {
    let mut query = tx.prepare_cached(
        "SELECT id,kind,payload,CAST(round(unixepoch(created_at,'subsec')*1000) AS INTEGER)
         FROM usage_samples WHERE task_id=?1 AND id>?2 AND id<=?3
         ORDER BY id",
    )?;
    let mut rows = query.query(params![task, *through, end])?;
    let mut turns: Vec<Turn> = Vec::new();
    let mut by_id = HashMap::new();
    while let Some(row) = rows.next()? {
        *through = row.get(0)?;
        let start = row.get_ref(1)?.as_str()? == "turn.started";
        let data: Value = serde_json::from_str(row.get_ref(2)?.as_str()?)?;
        let p = &data["params"];
        let (thread, id) = if start {
            (data["thread_id"].as_str(), data["turn_id"].as_str())
        } else {
            (
                p["threadId"].as_str(),
                p["turn"]["id"].as_str().or_else(|| p["turnId"].as_str()),
            )
        };
        let (Some(thread), Some(id)) = (thread, id) else {
            continue;
        };
        let key = (thread.to_owned(), id.to_owned());
        if start {
            if by_id.contains_key(&key) {
                continue;
            }
            by_id.insert(key, turns.len());
            // Older starts only carried the native IDs.
            let ready = if data["agent"].is_null()
                || data["provider_id"].is_null()
                || data["model"].is_null()
            {
                let raw: Option<String> = tx
                    .prepare_cached(
                        "SELECT (SELECT payload FROM events WHERE task_id=? AND kind='session.ready'
                         AND id<? AND payload->>'$.thread_id'=? ORDER BY id DESC LIMIT 1)",
                    )?
                    .query_row(params![task, *through, thread], |r| r.get(0))?;
                raw.as_deref()
                    .map(serde_json::from_str)
                    .transpose()?
                    .unwrap_or(Value::Null)
            } else {
                Value::Null
            };
            let field = |name: &str| {
                data[name]
                    .as_str()
                    .or_else(|| ready["configuration"][name].as_str())
                    .or_else(|| ready[name].as_str())
                    .map(str::to_owned)
            };
            turns.push(Turn {
                thread: thread.into(),
                agent: field("agent").unwrap_or_default(),
                bill: billing::Turn::new(field("provider_id"), field("model"), row.get(3)?, &data),
                rate: None,
            });
            continue;
        }
        let Some(&i) = by_id.get(&key) else { continue };
        let turn = &mut turns[i];
        let method = data["method"].as_str().unwrap_or_default();
        turn.bill.event(method, &data);
        if method == "turn/completed" && p["turn"]["status"] == "completed" && turn.rate.is_none() {
            turn.rate = Sample::stored(&data["calaOutputRate"])
                .or_else(|| Sample::claude(&p["turn"]["error"]));
        }
    }
    for turn in &mut turns {
        turn.bill.finish_samples();
    }
    Ok(turns)
}

#[cfg(test)]
impl crate::sqlite::Db {
    // Raw protocol fixtures bypass Repository::finish. Import them at a known
    // time-zone boundary just like the v14 upgrade.
    pub(crate) fn import_usage(&self, task: &str) -> Result<()> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        settle(&tx, task, &TimeZone::UTC)?;
        tx.commit()?;
        Ok(())
    }
}
