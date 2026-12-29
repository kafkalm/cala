//! Date attribution follows turn start. Only native usage counts enter this projection.
use crate::{
    agents::{
        output_rate::{Basis, Sample},
        ModelApiUsage,
    },
    sqlite::Db,
};
use anyhow::{ensure, Result};
use jiff::{tz::TimeZone, Timestamp};
use rusqlite::params;
use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::BTreeMap;

#[derive(Default, serde::Serialize)]
struct RateGroup {
    output_tokens: u64,
    duration_ms: u64,
    measured_turns: usize,
}
impl RateGroup {
    fn usage(&self) -> ModelApiUsage {
        ModelApiUsage {
            output_tokens: self.output_tokens,
            duration_ms: self.duration_ms,
        }
    }
}
#[derive(Default, serde::Serialize)]
struct Breakdown {
    total_tokens: Option<u64>,
    turns: usize,
}

fn add<T: std::ops::Add<Output = T> + Copy>(sum: &mut Option<T>, value: Option<T>) {
    if let Some(v) = value {
        *sum = Some(sum.map_or(v, |old| old + v));
    }
}

#[derive(Default)]
struct WindowSum {
    cost: Option<f64>,
    cache_input: u64,
    cached: u64,
    breakdown: BTreeMap<String, BTreeMap<String, Breakdown>>,
    groups: BTreeMap<Basis, RateGroup>,
    measured_turns: usize,
    known: Option<u64>,
    turns: usize,
}

// The UI compares civil dates across devices. Rebase the *boundaries* to the
// ledger's fixed zone and echo the original timestamps for the client's chart.
// API callers without a calendar zone keep absolute [from, to) semantics.
fn ledger_boundaries<'a>(
    boundaries: &'a [i64],
    calendar_zone: Option<&str>,
    ledger_zone: &str,
) -> Result<Cow<'a, [i64]>> {
    let Some(name) = calendar_zone.filter(|name| *name != ledger_zone) else {
        return Ok(Cow::Borrowed(boundaries));
    };
    let viewer = TimeZone::get(name)?;
    let ledger = TimeZone::get(ledger_zone)?;
    let mut times = Vec::with_capacity(boundaries.len());
    for &at in boundaries {
        let date = Timestamp::from_millisecond(at)?
            .to_zoned(viewer.clone())
            .date();
        times.push(date.to_zoned(ledger.clone())?.timestamp().as_millisecond());
    }
    Ok(Cow::Owned(times))
}

// Allocate names once per day rather than once per project/account.
fn bucket<'a, T: Default>(items: &'a mut BTreeMap<String, T>, key: &str) -> &'a mut T {
    if items.contains_key(key) {
        items.get_mut(key).unwrap()
    } else {
        items.entry(key.to_owned()).or_default()
    }
}

impl WindowSum {
    fn record(&mut self, agent: &str, model: &str, turns: usize, total: Option<u64>) {
        self.turns += turns;
        add(&mut self.known, total);
        let group = bucket(bucket(&mut self.breakdown, agent), model);
        group.turns += turns;
        add(&mut group.total_tokens, total);
    }

    fn breakdown(&self) -> Vec<Value> {
        let mut rows = Vec::new();
        for (agent, models) in &self.breakdown {
            for (model, group) in models {
                rows.push(json!({
                    "agent": (!agent.is_empty()).then_some(&agent),
                    "model": (!model.is_empty()).then_some(&model),
                    "turns": group.turns, "total_tokens": group.total_tokens
                }));
            }
        }
        rows
    }
}

fn window_sums(
    c: &rusqlite::Transaction<'_>,
    space: &str,
    project: Option<&str>,
    boundaries: &[i64],
    calendar_zone: Option<&str>,
    activity: bool,
) -> Result<(String, Vec<WindowSum>)> {
    let (host, zone): (String, String) = c.query_row(
        "SELECT host_id,usage_zone FROM pairing_host WHERE singleton=1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let times = ledger_boundaries(boundaries, calendar_zone, &zone)?;
    let from = times[0];
    let to = *times.last().unwrap();
    let columns = if activity {
        "cost_usd, cache_input, cache_read"
    } else {
        "basis, rate_tokens, rate_ms"
    };
    let mut stmt = c.prepare_cached(&format!(
        "SELECT day_ms, agent, model, turns, total, {columns}
         FROM token_usage_history h
         WHERE h.day_ms>=?1 AND h.day_ms<?2 AND h.project_id IN (
             SELECT project_id FROM space_projects WHERE space_id=?3 AND (?4 IS NULL OR project_id=?4)
         )"))?;
    let mut rows = stmt.query(params![from, to, space, project])?;
    let mut sums: Vec<_> = boundaries
        .windows(2)
        .map(|_| WindowSum::default())
        .collect();
    let mut last_day = None;
    let mut index = 0;
    while let Some(r) = rows.next()? {
        let at: i64 = r.get(0)?;
        if Some(at) != last_day {
            index = times.partition_point(|t| *t <= at) - 1;
            last_day = Some(at);
        }
        let sum = &mut sums[index];
        let turns: usize = r.get(3)?;
        let total: Option<u64> = r.get(4)?;
        sum.record(
            r.get_ref(1)?.as_str()?,
            r.get_ref(2)?.as_str()?,
            turns,
            total,
        );
        if activity {
            add(&mut sum.cost, r.get(5)?);
            sum.cache_input += r.get::<_, u64>(6)?;
            sum.cached += r.get::<_, u64>(7)?;
        } else {
            let basis = r.get_ref(5)?.as_str()?;
            if basis.is_empty() {
                continue;
            }
            let group = sum.groups.entry(serde_json::from_str(basis)?).or_default();
            group.output_tokens += r.get::<_, u64>(6)?;
            group.duration_ms += r.get::<_, u64>(7)?;
            group.measured_turns += turns;
            sum.measured_turns += turns;
        }
    }
    for live in super::history::live(c, Some(space), project, &zone, activity)? {
        if !(from..to).contains(&live.day) {
            continue;
        }
        let sum = &mut sums[times.partition_point(|t| *t <= live.day) - 1];
        sum.record(
            &live.agent,
            live.selection.model.as_deref().unwrap_or_default(),
            1,
            live.tokens.total_tokens,
        );
        let (input, cached) = live.tokens.cache_counts();
        sum.cache_input += input;
        sum.cached += cached;
        add(&mut sum.cost, live.cost.usd);
    }
    Ok((host, sums))
}

impl Db {
    pub fn monitor(
        &self,
        space: &str,
        project: Option<&str>,
        from: i64,
        to: i64,
        calendar_zone: Option<&str>,
    ) -> Result<Value> {
        ensure!(from < to, "from_ms must precede to_ms");
        let (_, mut windows) =
            self.monitor_windows(space, project, &[from, to], calendar_zone, false)?;
        Ok(windows.remove(0))
    }

    pub fn token_activity(
        &self,
        space: &str,
        project: Option<&str>,
        boundaries: &[i64],
        calendar_zone: Option<&str>,
    ) -> Result<Value> {
        ensure!(
            (2..=367).contains(&boundaries.len()) && boundaries.windows(2).all(|w| w[0] < w[1]),
            "Provide 2–367 increasing day boundaries"
        );
        let (host, days) = self.monitor_windows(space, project, boundaries, calendar_zone, true)?;
        let mut result = json!({"host_id":host});
        result["days"] = Value::Array(days);
        Ok(result)
    }

    fn monitor_windows(
        &self,
        space: &str,
        project: Option<&str>,
        boundaries: &[i64],
        calendar_zone: Option<&str>,
        activity: bool,
    ) -> Result<(String, Vec<Value>)> {
        let (host, sums) = self.read_report(|c| {
            window_sums(
                &c.unchecked_transaction()?,
                space,
                project,
                boundaries,
                calendar_zone,
                activity,
            )
        })?;
        let windows = sums
            .into_iter()
            .zip(boundaries.windows(2))
            .map(|(sum, window)| {
                let mut value = json!({
                    "from_ms": window[0], "to_ms": window[1], "turns": sum.turns,
                    "total_tokens": if sum.turns == 0 {Some(0)} else {sum.known}
                });
                value["breakdown"] = Value::Array(sum.breakdown());
                if activity {
                    value["cache_input_tokens"] = json!(sum.cache_input);
                    value["cached_input_tokens"] = json!(sum.cached);
                    value["cost_usd"] = json!(if sum.turns == 0 { Some(0.) } else { sum.cost });
                } else {
                    let sample = sum.groups.iter().max_by_key(|(_, g)| g.measured_turns).map(
                        |(basis, g)| Sample {
                            basis: *basis,
                            usage: g.usage(),
                        },
                    );
                    value["host_id"] = json!(host);
                    value["output_tokens_per_second"] = json!(sample.and_then(Sample::rate));
                    value["output_rate"] = json!(sample);
                    value["output_rate_groups"] = json!(sum.groups);
                    value["model_api_usage"] = json!(sum
                        .groups
                        .get(&Basis::ModelApi)
                        .map(RateGroup::usage)
                        .unwrap_or_default());
                    value["rate_measured_turns"] = json!(sum.measured_turns);
                }
                value
            })
            .collect();
        Ok((host, windows))
    }
}

#[test]
fn ledger_calendar_handles_dst_on_either_side() -> Result<()> {
    let millis = |s: &str| s.parse::<Timestamp>().unwrap().as_millisecond();
    let utc = [millis("2026-03-08T00:00Z"), millis("2026-03-09T00:00Z")];
    let ny = [millis("2026-03-08T05:00Z"), millis("2026-03-09T04:00Z")];
    assert_eq!(
        ledger_boundaries(&utc, Some("UTC"), "America/New_York")?.as_ref(),
        ny
    );
    assert_eq!(
        ledger_boundaries(&ny, Some("America/New_York"), "UTC")?.as_ref(),
        utc
    );
    assert_eq!(ledger_boundaries(&ny, None, "UTC")?.as_ref(), ny);
    Ok(())
}
