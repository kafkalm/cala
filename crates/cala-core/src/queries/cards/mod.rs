//! Board projections are reconstructed from the execution host's durable events.
//! Space and device snapshots share the projection.
mod billing;
mod codex;
pub(crate) use billing::empty_provider_usage;
pub(crate) mod history;
mod monitor;
mod preview;
pub(crate) use preview::{plan_preview, unwrap_shell};
mod store;
mod usage;
use anyhow::Result;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use usage::{Tokens, Usage};

#[derive(Default)]
struct Timeline {
    changes: BTreeMap<i64, (i64, i64)>,
    running: i64,
    waiting: i64,
    start: Option<i64>,
    end: Option<i64>,
}
#[derive(Clone, Copy, PartialEq, Default)]
enum Phase {
    #[default]
    Idle,
    Running,
    Waiting,
}
impl Phase {
    fn counts(self) -> (i64, i64) {
        match self {
            Self::Running => (1, 0),
            Self::Waiting => (0, 1),
            Self::Idle => (0, 0),
        }
    }
}
impl Timeline {
    fn change(&mut self, at: i64, from: Phase, to: Phase) {
        let (a, b) = from.counts();
        let (c, d) = to.counts();
        let delta = self.changes.entry(at).or_default();
        delta.0 += c - a;
        delta.1 += d - b;
    }
    fn merge(&mut self, t: &Self) {
        if let Some(start) = t.start {
            self.start = Some(self.start.map_or(start, |n| n.min(start)));
        }
        self.end = self.end.max(t.end);
        self.running += t.running;
        self.waiting += t.waiting;
        for (&at, &(r, w)) in &t.changes {
            let delta = self.changes.entry(at).or_default();
            delta.0 += r;
            delta.1 += w;
        }
    }
    fn totals(&self, now: i64) -> (i64, i64, Option<i64>) {
        let (mut r, mut w, mut running, mut waiting) = (0, 0, self.running, self.waiting);
        let mut since = None;
        let mut previous = self.start.unwrap_or(now);
        for (&at, &(dr, dw)) in &self.changes {
            let at = at.max(previous);
            if r > 0 {
                running += at - previous;
            } else if w > 0 {
                waiting += at - previous;
            }
            r += dr;
            w += dw;
            if r == 0 && w > 0 {
                since.get_or_insert(at);
            } else {
                since = None;
            }
            previous = at;
        }
        let tail = (now - previous).max(0);
        if r > 0 {
            running += tail;
        } else if w > 0 {
            waiting += tail;
        }
        (running, waiting, since)
    }
    fn view(&self, now: i64, terminal: bool) -> Value {
        let end = self.end.filter(|_| terminal);
        let (running, waiting, since) = self.totals(now);
        json!({"started_at":self.start,"finished_at":end,"elapsed_ms":self.start.map(|s|(end.unwrap_or(now)-s).max(0)),
            "running_ms":self.start.map(|_|running),"waiting_ms":self.start.map(|_|waiting),"waiting_since":since})
    }
}
#[derive(Default)]
struct Card {
    cursor: i64,
    events: usize,
    timeline: Timeline,
    phase: Phase,
    requests: HashMap<String, i64>,
    usage: Usage,
}
impl Card {
    fn event(&mut self, at: i64, event: &str, p: &Value) {
        let next = match event {
            "started" | "session.agent_switched" | "turn.started" => {
                self.timeline.start.get_or_insert(at);
                // Keep the previous turn's end for ordering during a follow-up.
                // Timeline::view hides finished_at until the new turn settles.
                if event == "turn.started" {
                    self.usage.event(event, p);
                }
                if self.requests.is_empty() {
                    Phase::Running
                } else {
                    Phase::Waiting
                }
            }
            "completed" | "failed" | "interrupted" => {
                self.timeline.end = Some(at);
                self.requests.clear();
                Phase::Idle
            }
            "request.pending" if p["blocking"] != 0 => {
                if let Some(id) = p["id"].as_str() {
                    self.requests.insert(id.into(), at);
                }
                Phase::Waiting
            }
            "request.answered" | "request.expired" => {
                if let Some(id) = p["id"].as_str() {
                    self.requests.remove(id);
                }
                if self.phase == Phase::Waiting && self.requests.is_empty() {
                    Phase::Running
                } else {
                    self.phase
                }
            }
            _ => {
                self.usage.event(event, p);
                return;
            }
        };
        if next != self.phase {
            self.timeline.change(at, self.phase, next);
            self.phase = next;
        }
    }
}
fn terminal(status: &Value) -> bool {
    matches!(
        status.as_str(),
        Some("completed" | "interrupted" | "failed")
    )
}
fn attention(r: &Value, since: Option<&i64>) -> Value {
    let form = &r["interaction"];
    let title = if form["kind"] == "question" {
        form["questions"][0]["text"].as_str().unwrap_or("Question")
    } else {
        let detail = &form["detail"];
        detail["reason"]
            .as_str()
            .or(detail["toolCall"]["title"].as_str())
            .or(detail["tool_name"].as_str())
            .or(detail["command"].as_str())
            .unwrap_or("Approval requested")
    };
    json!({"request_id":r["id"],"kind":form["kind"],"title":title,"since":since})
}
#[derive(Default)]
struct Group {
    sessions: usize,
    time: Timeline,
    open: bool,
    tokens: Tokens,
    attention: Option<Value>,
}

// Cache the hot tail, not the entire event log. A task limit alone would
// still let one long-running session retain an arbitrary number of turns.
const MAX_CARDS: usize = 512;
const MAX_EVENTS: usize = 16_384;

#[derive(Default)]
pub(crate) struct CardCache {
    store: store::Store,
    hot: HotCards,
}
impl CardCache {
    pub(super) fn new(path: &std::path::Path) -> Self {
        Self {
            store: store::Store::new(path),
            hot: HotCards::default(),
        }
    }
}

#[derive(Default)]
struct HotCards {
    codex: codex::Children,
    cards: hashlink::LinkedHashMap<String, Card>,
    previews: hashlink::LinkedHashMap<String, preview::LiveState>,
    events: usize,
}
impl HotCards {
    fn take(&mut self, task: &str) -> Option<Card> {
        let card = self.cards.remove(task)?;
        self.events -= card.events;
        Some(card)
    }

    fn keep(&mut self, task: &str, card: Card) {
        if card.events == 0 || card.events > MAX_EVENTS {
            return;
        }
        while self.cards.len() >= MAX_CARDS || self.events + card.events > MAX_EVENTS {
            let (_, removed) = self.cards.pop_front().unwrap();
            self.events -= removed.events;
        }
        self.events += card.events;
        self.cards.insert(task.into(), card);
    }
}

pub(super) fn project(
    c: &Connection,
    cache: Option<&mut CardCache>,
    board: &mut Value,
    checkpoints: Vec<Option<String>>,
) -> Result<()> {
    let (now, host): (i64, String) = c.query_row(
        "SELECT CAST(round(unixepoch('subsec')*1000) AS INTEGER),host_id
         FROM pairing_host WHERE singleton=1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let device = device(host);
    board["device"] = device.clone();
    board["snapshot_at"] = json!(now);
    let mut query = c.prepare_cached(
        "SELECT at,event,data,id FROM card_events WHERE task_id=?1 AND id>?2
         UNION ALL
         SELECT 0,'usage/sample',payload->'$.params',id FROM usage_samples
         WHERE task_id=?1 AND id>?2 AND interim
         ORDER BY id",
    )?;
    let mut pending = HashMap::new();
    for r in board["requests"].as_array().unwrap() {
        if r["status"] == "pending" && r["interaction"]["blocking"] != false {
            pending
                .entry(r["task_id"].as_str().unwrap().to_owned())
                .or_insert_with(|| r.clone());
        }
    }
    let mut groups: HashMap<String, Group> = HashMap::new();
    let tasks = board["tasks"].as_array_mut().unwrap();
    // The interactive first read needs previews and saved completion times
    // for stable row heights and ordering. Replay exact parallel intervals
    // and read subagent usage only on the subsequent metrics pass.
    let initial = cache.is_none();
    let mut scratch = CardCache::default();
    let CardCache { store, hot: cache } = cache.unwrap_or(&mut scratch);
    let batch = store.batch();
    let children = if initial {
        HashMap::new()
    } else {
        cache.codex.totals(c, tasks, &batch)?
    };
    let cold = tasks.len().saturating_sub(MAX_CARDS);
    for t in tasks.iter() {
        let topic = t["topic_id"].as_str().unwrap();
        groups.entry(topic.into()).or_default().sessions += 1;
    }
    for (i, (t, saved)) in tasks.iter_mut().zip(checkpoints).enumerate() {
        let id = t["id"].as_str().unwrap();
        let group = groups.get_mut(t["topic_id"].as_str().unwrap()).unwrap();
        let done = terminal(&t["status"]);
        let parallel = !initial && group.sessions > 1;
        // Retain live cards too so long single-agent turns only read new samples.
        // A new parallel task needs the previous intervals, not scalar durations.
        let cached = cache
            .take(id)
            .filter(|card| !parallel || (card.timeline.running == 0 && card.timeline.waiting == 0));
        let from_cache = cached.is_some();
        let mut card = match cached {
            Some(card) => card,
            None => history::resume(c, id, saved.as_deref(), parallel, &batch)?,
        };
        // Only a terminal checkpoint is guaranteed current. A cached session
        // may have run again since the last board read.
        if !initial && (from_cache || !done || card.cursor == 0) {
            let before = card.cursor;
            let mut rows = query.query(params![id, card.cursor])?;
            while let Some(r) = rows.next()? {
                let data = serde_json::from_str(r.get_ref(2)?.as_str()?)?;
                card.event(r.get(0)?, r.get_ref(1)?.as_str()?, &data);
                card.cursor = r.get(3)?;
                card.events += 1;
            }
            // A hot card can reach a new terminal checkpoint without resume.
            if parallel && done && card.cursor > before && card.phase == Phase::Idle {
                history::cache_settled(&batch, id, saved.as_deref(), &card)?;
            }
        }
        let preview = if t["status"] == "queued" {
            preview::queued_prompt(
                t["title"].as_str().unwrap_or_default(),
                t["prompt"].as_str().unwrap_or_default(),
            )
            .map(|prompt| json!(prompt))
        } else {
            let mut state = cache.previews.remove(id).unwrap_or_default();
            let value = state.read(c, id)?.map(|preview| {
                let mut value = json!(preview);
                value["event_id"] = json!(state.preview_id);
                value
            });
            if !initial && (!done || i >= cold) {
                if cache.previews.len() >= MAX_CARDS {
                    cache.previews.pop_front();
                }
                cache.previews.insert(id.to_owned(), state);
            }
            value
        };
        let a = pending
            .remove(id)
            .map(|r| attention(&r, r["id"].as_str().and_then(|id| card.requests.get(id))))
            .or_else(|| t.get("attention").cloned());
        let actionable = a.as_ref().filter(|a| {
            a["kind"] != "checking" && a["dismissed"] != true && t["race_state"] != "inactive"
        });
        if let Some(a) = actionable {
            if group
                .attention
                .as_ref()
                .is_none_or(|old| a["since"].as_i64() < old["since"].as_i64())
            {
                group.attention = Some(a.clone())
            }
        }
        group.open |= !done;
        group.time.merge(&card.timeline);
        if initial {
            if done {
                t["timing"] = json!({"finished_at":card.timeline.end});
            }
        } else {
            let mut tokens = card.usage.summary();
            if let Some(extra) = children.get(id) {
                tokens.add(*extra);
            }
            group.tokens.add(tokens);
            let mut timing = card.timeline.view(now, done);
            if !done {
                if let Some(at) = card.timeline.end {
                    timing["last_response_at"] = json!(at);
                }
            }
            // Streaming a large Done column through the LRU would displace the
            // very same entries the next snapshot is about to read.
            if !done || (parallel && i >= cold) {
                cache.keep(id, card);
            }
            t["timing"] = timing;
            t["usage"] = json!(tokens);
        }
        t["attention"] = json!(a);
        if let Some(preview) = preview {
            t["preview"] = preview;
        }
    }
    batch.finish();
    for topic in board["topics"].as_array_mut().unwrap() {
        let g = groups
            .remove(topic["id"].as_str().unwrap())
            .unwrap_or_default();
        if initial {
            if !g.open {
                topic["timing"] = json!({"finished_at":g.time.end});
            }
        } else {
            topic["timing"] = g.time.view(now, !g.open);
            topic["usage"] = json!(g.tokens);
        }
        topic["attention"] = json!(g.attention);
        topic["device"] = device.clone();
    }
    Ok(())
}

pub(crate) fn device(host: String) -> Value {
    json!({
        "host_id": host, "name": device_name(), "state": "online",
        "device_type": std::env::consts::OS, "kind": crate::api::device_info::kind()
    })
}

pub(crate) fn device_name() -> &'static str {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| {
        std::env::var("COMPUTERNAME")
            .ok()
            .filter(|v| !v.is_empty())
            .or_else(|| {
                let out = std::process::Command::new("hostname").output().ok()?;
                let name = std::str::from_utf8(&out.stdout).ok()?.trim();
                (out.status.success() && !name.is_empty()).then(|| name.to_owned())
            })
            .unwrap_or_else(|| format!("Cala ({})", std::env::consts::OS))
    })
}

#[cfg(test)]
mod tests;
