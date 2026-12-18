//! Board projections are reconstructed from the execution host's durable events.
//! Space and device snapshots share the projection.
mod billing;
pub(crate) use billing::empty_provider_usage;
mod monitor;
mod usage;
use anyhow::Result;
use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use usage::{Tokens, Usage};

#[derive(Default)]
struct Timeline {
    changes: BTreeMap<i64, (i64, i64)>,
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
        for (&at, &(r, w)) in &t.changes {
            let delta = self.changes.entry(at).or_default();
            delta.0 += r;
            delta.1 += w;
        }
    }
    fn view(&self, now: i64, terminal: bool) -> Value {
        let end = self.end.filter(|_| terminal);
        let (mut r, mut w, mut running, mut waiting) = (0, 0, 0, 0);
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
        json!({"started_at":self.start,"finished_at":end,"elapsed_ms":self.start.map(|s|(end.unwrap_or(now)-s).max(0)),
            "running_ms":self.start.map(|_|running),"waiting_ms":self.start.map(|_|waiting),"waiting_since":since})
    }
}
#[derive(Default)]
struct Card {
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
                self.timeline.end = None;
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
fn usage_view(tokens: Tokens, complete: bool) -> Value {
    let mut v = json!(tokens);
    v["complete"] = json!(complete);
    v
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
    time: Timeline,
    open: bool,
    tokens: Tokens,
    started: usize,
    covered: usize,
    attention: Option<Value>,
}

#[derive(Default)]
pub(crate) struct CardCache {
    billing: billing::Billing,
    last_event: i64,
    cards: HashMap<String, Card>,
}

pub(super) fn project(c: &Connection, cache: &mut CardCache, board: &mut Value) -> Result<()> {
    let (now,host):(i64,String)=c.query_row("SELECT CAST(round(unixepoch('subsec')*1000) AS INTEGER),host_id FROM pairing_host WHERE singleton=1",[],|r|Ok((r.get(0)?,r.get(1)?)))?;
    let device = device(host);
    board["device"] = device.clone();
    board["snapshot_at"] = json!(now);
    // Both snapshot endpoints apply only new rows from the append-only event log.
    let latest: i64 = c.query_row("SELECT coalesce(max(id),0) FROM events", [], |r| r.get(0))?;
    if latest > cache.last_event {
        let mut q = c.prepare(
            "SELECT task_id,at,event,data,id FROM card_events WHERE id>? AND id<=? ORDER BY id",
        )?;
        let mut rows = q.query([cache.last_event, latest])?;
        while let Some(r) = rows.next()? {
            let data = serde_json::from_str(r.get_ref(3)?.as_str()?)?;
            cache.cards.entry(r.get(0)?).or_default().event(
                r.get(1)?,
                r.get_ref(2)?.as_str()?,
                &data,
            );
            cache.last_event = r.get(4)?;
        }
        cache.last_event = latest;
    }
    let cards = &cache.cards;
    let mut attention_by_task = HashMap::new();
    for r in board["requests"].as_array().unwrap() {
        if r["status"] != "pending" || r["interaction"]["blocking"] == false {
            continue;
        }
        let task = r["task_id"].as_str().unwrap();
        let since = cards
            .get(task)
            .and_then(|c| c.requests.get(r["id"].as_str()?));
        attention_by_task
            .entry(task.to_owned())
            .or_insert_with(|| attention(r, since));
    }
    let mut groups: HashMap<String, Group> = HashMap::new();
    let empty = Card::default();
    for t in board["tasks"].as_array_mut().unwrap() {
        let id = t["id"].as_str().unwrap();
        let card = cards.get(id).unwrap_or(&empty);
        let a = attention_by_task.remove(id);
        let done = terminal(&t["status"]);
        let group = groups
            .entry(t["topic_id"].as_str().unwrap().into())
            .or_default();
        if let Some(a) = &a {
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
        let (tokens, complete) = card.usage.summary();
        if card.timeline.start.is_some() {
            group.started += 1;
            group.covered += usize::from(done && complete);
        }
        group.tokens.add(tokens);
        t["timing"] = card.timeline.view(now, done);
        t["usage"] = usage_view(tokens, done && complete);
        t["attention"] = json!(a);
    }
    for topic in board["topics"].as_array_mut().unwrap() {
        let g = groups
            .remove(topic["id"].as_str().unwrap())
            .unwrap_or_default();
        topic["timing"] = g.time.view(now, !g.open);
        topic["usage"] = usage_view(g.tokens, !g.open && g.started > 0 && g.started == g.covered);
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

fn device_name() -> &'static str {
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
