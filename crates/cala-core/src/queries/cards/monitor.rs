//! Date attribution follows turn start. Only native usage counts enter this projection.
use super::usage::Tokens;
use crate::{
    agents::{
        output_rate::{Basis, Sample},
        ModelApiUsage,
    },
    sqlite::Db,
};
use anyhow::{ensure, Result};
use rusqlite::params;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

#[derive(Default)]
struct Turn {
    started_at: i64,
    agent: Option<String>,
    model: Option<String>,
    rate_sample: Option<Sample>,
    ended: bool,
    watermark: Option<u64>,
    total: Option<u64>,
}

#[derive(Default)]
struct Thread {
    agent: Option<String>,
    model: Option<String>,
    indices: HashMap<String, usize>,
    turns: Vec<Turn>,
}

impl Thread {
    fn event(
        &mut self,
        turn: &str,
        event: &str,
        frame: &Value,
        started_at: i64,
        rate_sample: Option<Sample>,
    ) {
        if event == "session.ready" {
            self.agent = frame["agent"].as_str().map(str::to_owned);
            self.model = frame["model"].as_str().map(str::to_owned);
            return;
        }
        if event == "turn.started" && !self.indices.contains_key(turn) {
            self.indices.insert(turn.into(), self.turns.len());
            self.turns.push(Turn {
                started_at,
                agent: frame["agent"]
                    .as_str()
                    .map(str::to_owned)
                    .or_else(|| self.agent.clone()),
                model: frame["model"]
                    .as_str()
                    .map(str::to_owned)
                    .or_else(|| self.model.clone()),
                ..Turn::default()
            });
        }
        let Some(&i) = self.indices.get(turn) else {
            return;
        };
        let t = &mut self.turns[i];
        match event {
            "model/rerouted" => t.model = frame["model"].as_str().map(str::to_owned),
            "thread/tokenUsage/updated" => {
                t.watermark = t.watermark.max(frame["total"]["totalTokens"].as_u64());
            }
            "turn/completed" => {
                t.ended = true;
                t.rate_sample = t.rate_sample.or(rate_sample);
                if let Some(total) = Tokens::completed(frame).and_then(|v| v.total_tokens) {
                    t.total = Some(total);
                }
            }
            _ => {}
        }
    }

    fn accumulate(self, sums: &mut [WindowSum], boundaries: &[i64]) {
        let mut baseline = Some(0u64);
        let mut prior_window = None;
        let mut previous_measured = true;
        let mut previous_selection = None;
        for t in self.turns {
            // A missing preceding report across the date boundary leaves no
            // way to apportion the next cumulative sample between the two days.
            let bucket = boundaries.partition_point(|at| *at <= t.started_at);
            let window = (bucket > 0 && bucket < boundaries.len()).then(|| bucket - 1);
            let selection = (t.agent.clone(), t.model.clone());
            if !previous_measured
                && (window.is_some() && window != prior_window
                    || previous_selection.as_ref().is_some_and(|p| p != &selection))
            {
                baseline = None;
            }
            let count = t.total.or_else(|| t.watermark?.checked_sub(baseline?));
            if let Some(window) = window {
                let sum = &mut sums[window];
                sum.turns += 1;
                let group = sum.breakdown.entry(selection.clone()).or_insert_with(|| json!({"agent":t.agent,"model":t.model,"total_tokens":null,"turns":0,"complete":true}));
                group["turns"] = json!(group["turns"].as_u64().unwrap() + 1);
                group["complete"] = json!(group["complete"] == true && count.is_some() && t.ended);
                if let Some(n) = count {
                    group["total_tokens"] = json!(group["total_tokens"]
                        .as_u64()
                        .unwrap_or(0)
                        .saturating_add(n));
                }
                if let Some(s) = t.rate_sample {
                    let group = sum.groups.entry(s.basis).or_default();
                    group.output_tokens += s.usage.output_tokens;
                    group.duration_ms += s.usage.duration_ms;
                    group.measured_turns += 1;
                    sum.measured_turns += 1;
                }
                sum.complete &= count.is_some() && t.ended;
                if let Some(n) = count {
                    sum.known = Some(sum.known.unwrap_or(0).saturating_add(n));
                }
            }
            if let Some(w) = t.watermark {
                baseline = Some(baseline.unwrap_or(0).max(w));
            }
            previous_selection = Some(selection);
            prior_window = window;
            previous_measured = t.ended && (t.watermark.is_some() || t.total.is_some());
        }
    }
}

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
struct WindowSum {
    breakdown: BTreeMap<(Option<String>, Option<String>), Value>,
    groups: BTreeMap<Basis, RateGroup>,
    measured_turns: usize,
    known: Option<u64>,
    turns: usize,
    complete: bool,
}

impl Db {
    pub fn monitor(&self, space: &str, project: Option<&str>, from: i64, to: i64) -> Result<Value> {
        ensure!(from < to, "from_ms must precede to_ms");
        Ok(self.monitor_windows(space, project, &[from, to])?.remove(0))
    }

    pub fn token_activity(
        &self,
        space: &str,
        project: Option<&str>,
        boundaries: &[i64],
    ) -> Result<Value> {
        ensure!(
            (2..=367).contains(&boundaries.len()) && boundaries.windows(2).all(|w| w[0] < w[1]),
            "Provide 2–367 increasing day boundaries"
        );
        let windows = self.monitor_windows(space, project, boundaries)?;
        Ok(
            json!({"host_id": windows[0]["host_id"], "days": windows.iter().map(|w| json!({"from_ms":w["from_ms"],"to_ms":w["to_ms"],"total_tokens":w["total_tokens"],"complete":w["complete"],"turns":w["turns"],"breakdown":w["breakdown"]})).collect::<Vec<_>>()}),
        )
    }

    fn monitor_windows(
        &self,
        space: &str,
        project: Option<&str>,
        boundaries: &[i64],
    ) -> Result<Vec<Value>> {
        let from = boundaries[0];
        let to = *boundaries.last().unwrap();
        let c = self.0.lock().unwrap();
        let host: String = c.query_row(
            "SELECT host_id FROM pairing_host WHERE singleton=1",
            [],
            |r| r.get(0),
        )?;
        // Limit replay to Tasks with a turn in the window. Earlier turns of
        // those Tasks establish Codex's cumulative baseline.
        let mut stmt = c.prepare(
            "WITH selected AS (
          SELECT DISTINCT e.task_id FROM events e JOIN tasks t ON t.id=e.task_id
          JOIN topics o ON o.id=t.topic_id JOIN space_projects sp ON sp.project_id=o.project_id
          WHERE sp.space_id=?1 AND (?2 IS NULL OR o.project_id=?2)
          AND e.kind='turn.started'
          AND e.created_at>=strftime('%Y-%m-%dT%H:%M:%fZ',?3/1000.0,'unixepoch')
          AND e.created_at<strftime('%Y-%m-%dT%H:%M:%fZ',?4/1000.0,'unixepoch'))
          SELECT e.task_id,e.id,e.at,e.event,json_patch(e.data,json_object('agent',raw.payload->'$.agent','model',raw.payload->'$.model')),
            CASE WHEN e.event='turn/completed'
                 AND raw.payload->>'$.params.turn.status'='completed'
                 THEN coalesce(raw.payload->'$.calaOutputRate',CASE WHEN e.data->>'$.claude'='result' THEN raw.payload->'$.params.turn.error' END) END
          FROM selected JOIN card_events e USING(task_id) JOIN events raw ON raw.id=e.id
          WHERE e.event IN ('turn.started','thread/tokenUsage/updated','turn/completed')
          UNION ALL SELECT r.task_id,r.id,CAST(round(unixepoch(r.created_at,'subsec')*1000) AS INTEGER),'session.ready',
            json_object('thread',r.payload->>'$.thread_id','agent',r.payload->>'$.agent','model',coalesce(r.payload->>'$.configuration.model',r.payload->>'$.model')),NULL
          FROM selected JOIN events r USING(task_id) WHERE r.kind='session.ready'
          UNION ALL SELECT r.task_id,r.id,CAST(round(unixepoch(r.created_at,'subsec')*1000) AS INTEGER),'model/rerouted',
            json_object('thread',r.payload->>'$.params.threadId','turn',r.payload->>'$.params.turnId','model',r.payload->>'$.params.toModel'),NULL
          FROM selected JOIN events r USING(task_id) WHERE r.kind='agent.frame' AND r.payload->>'$.method'='model/rerouted'
          ORDER BY 1,2",
        )?;
        let mut rows = stmt.query(params![space, project, from, to])?;
        let mut sums: Vec<_> = boundaries
            .windows(2)
            .map(|_| WindowSum {
                breakdown: Default::default(),
                groups: Default::default(),
                measured_turns: 0,
                known: None,
                turns: 0,
                complete: true,
            })
            .collect();
        let mut threads: HashMap<String, Thread> = HashMap::new();
        let mut task = String::new();
        while let Some(r) = rows.next()? {
            let id = r.get_ref(0)?.as_str()?;
            if task != id {
                for (_, thread) in threads.drain() {
                    thread.accumulate(&mut sums, boundaries);
                }
                task = id.to_owned();
            }
            let frame: Value = serde_json::from_str(r.get_ref(4)?.as_str()?)?;
            if let Some(thread) = frame["thread"].as_str() {
                let turn = frame["turn"].as_str().unwrap_or("");
                threads.entry(thread.into()).or_default().event(
                    turn,
                    r.get_ref(3)?.as_str()?,
                    &frame,
                    r.get(2)?,
                    r.get_ref(5)?
                        .as_str_or_null()?
                        .map(serde_json::from_str::<Value>)
                        .transpose()?
                        .as_ref()
                        .and_then(Sample::stored),
                );
            }
        }
        for thread in threads.into_values() {
            thread.accumulate(&mut sums, boundaries);
        }
        Ok(sums.into_iter().zip(boundaries.windows(2)).map(|(sum, window)| {
        let [from, to] = [window[0], window[1]];
        let chosen = sum.groups.iter().max_by_key(|(_, g)| g.measured_turns);
        let sample = chosen.map(|(basis, g)| Sample {
            basis: *basis,
            usage: g.usage(),
        });
        let api = sum
            .groups
            .get(&Basis::ModelApi)
            .map(RateGroup::usage)
            .unwrap_or_default();
            json!({"host_id":host,"from_ms":from,"to_ms":to,"total_tokens":if sum.turns==0{Some(0)}else{sum.known},"complete":sum.complete,"output_tokens_per_second":sample.and_then(Sample::rate),"output_rate":sample,"output_rate_groups":sum.groups,"model_api_usage":api,"rate_measured_turns":sum.measured_turns,"turns":sum.turns,"breakdown":sum.breakdown.into_values().collect::<Vec<_>>()})
        }).collect())
    }
}
