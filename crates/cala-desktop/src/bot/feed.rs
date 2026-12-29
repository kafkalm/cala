//! A Core owns its message IDs, revisions and live cursor. Keep each connection
//! independent so a sleeping laptop cannot delay a reply from this machine.
use super::*;
use forms::{native_id, qualified};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Source {
    pub name: String,
    rev: i64,
    cursor: i64,
    watermark: i64,
    last: i64,
    before: i64,
    waiting: bool,
    pending: bool,
    again: bool,
    loaded: bool,
    pub active: Vec<String>,
    unread: HashSet<String>,
    pub error: String,
}
#[derive(Default)]
struct Range {
    host: String,
    before: i64,
    after: i64,
    ids: HashSet<String>,
}
#[derive(Default)]
pub(super) struct Feed {
    pub sources: BTreeMap<String, Source>,
    pub entries: HashMap<String, Value>,
    pub jobs: HashMap<String, Value>,
    pub drafts: BTreeMap<String, String>,
    pub reads: HashMap<String, Value>,
    tail: HashSet<String>,
    past: Option<Range>,
    pub reading: HashSet<String>,
    pub epoch: u64,
    shift: u64,
    pub paging: bool,
    pub clipped_scroll: Pixels,
    pub home: String,
    directory_pending: bool,
    pub focused: bool,
}
pub(super) fn qualify(row: &mut Value, host: &str, home: &str) {
    fn keys(row: &mut Value, host: &str, names: &[&str]) {
        if host.is_empty() {
            return;
        }
        for &key in names {
            if let Some(Value::String(s)) = row.get_mut(key)
                && !s.is_empty()
            {
                *s = qualified(host, s)
            }
        }
    }
    keys(
        row,
        host,
        &[
            "id", "flow", "parent", "forward", "result", "anchor", "schedule", "series", "task",
            "topic", "project",
        ],
    );
    if let Some(tasks) = row.get_mut("tasks").and_then(Value::as_array_mut) {
        for task in tasks {
            let via = first(task.s("host"), host).to_string();
            if via != home {
                keys(task, &via, &["id"])
            }
        }
    }
    let file = row.s("kind") == "file";
    if let Some(data) = row.get_mut("data") {
        keys(data, host, &["reference", "forward", "schedule"]);
        if file {
            keys(data, host, &["id", "series", "flow"])
        }
        if let Some(surface) = data.get_mut("createSurface") {
            keys(surface, host, &["surfaceId"]);
            if let Some(nodes) = surface.get_mut("components").and_then(Value::as_array_mut) {
                for node in nodes {
                    if node["action"]["event"].s("name") == "reveal" {
                        keys(
                            &mut node["action"]["event"]["context"],
                            host,
                            &["projectId", "topicId", "taskId"],
                        )
                    }
                }
            }
        }
    }
}
fn take_rows(page: &mut Value, key: &str) -> Vec<Value> {
    match page.get_mut(key).map(Value::take) {
        Some(Value::Array(rows)) => rows,
        _ => vec![],
    }
}
fn page(core: &Core, host: &str, params: &str) -> anyhow::Result<Value> {
    core.get(&routed(
        host,
        &format!("workspace/activity?tab=chat&limit=60{params}"),
    ))
}
struct Query {
    opened: bool,
    last: i64,
    watermark: i64,
    track: Vec<String>,
    known: HashSet<String>,
    pending: HashMap<String, (String, String)>,
}
impl Query {
    fn get(self, core: &Core, host: &str) -> anyhow::Result<Value> {
        if !self.opened {
            return core.get(&routed(host, "workspace/activity?tab=unread"));
        }
        let mut filter = String::new();
        if self.watermark > 0 {
            filter.push_str(&format!("&changes={}", self.watermark))
        }
        if !self.track.is_empty() {
            filter.push_str(&format!("&track={}", enc(&self.track.join(","))))
        }
        let mut result = page(core, host, &filter)?;
        let mut cursor = result.n("next");
        let mut rows = take_rows(&mut result, "items");
        let mut jobs = take_rows(&mut result, "jobs");
        while self.last > 0 && cursor > self.last {
            let mut gap = page(core, host, &format!("&before={cursor}"))?;
            rows.extend(take_rows(&mut gap, "items"));
            jobs.extend(take_rows(&mut gap, "jobs"));
            let next = gap.n("next");
            if next >= cursor {
                break;
            }
            cursor = next
        }
        // Updates to questions and queued requests may lie outside the tail.
        let present = rows.iter().map(|v| v.s("id")).collect::<HashSet<_>>();
        let mut patch = vec![];
        for change in result["changes"].items() {
            let id = change.s("id");
            if change.n("seq") > 0 && !present.contains(id) && self.known.contains(id) {
                let mut p = core.get(&routed(
                    host,
                    &format!("workspace/activity?tab=chat&limit=1&anchor={}", enc(id)),
                ))?;
                patch.extend(take_rows(&mut p, "items"));
                jobs.extend(take_rows(&mut p, "jobs"));
            }
        }
        let mut stale = HashSet::new();
        for (id, (flow, state)) in self.pending {
            if !present.contains(id.as_str())
                && !result["active"]
                    .items()
                    .iter()
                    .any(|j| j.s("id") == flow && j.s("state") == state)
                && stale.insert(flow.clone())
            {
                let mut p = page(core, host, &format!("&flow={}", enc(&flow)))?;
                patch.extend(take_rows(&mut p, "items"));
                jobs.extend(take_rows(&mut p, "jobs"));
            }
        }
        result["next"] = cursor.into();
        result["items"] = Value::Array(rows);
        result["jobs"] = Value::Array(jobs);
        result["patch"] = Value::Array(patch);
        Ok(result)
    }
}
impl Feed {
    #[cfg(test)]
    pub fn add_test(&mut self, e: Value) {
        self.insert("", &mut json!({"items":[e]}), false)
    }
    pub fn loaded(&self) -> bool {
        self.sources.values().any(|s| s.loaded)
    }
    pub fn unread(&self) -> usize {
        self.sources.values().map(|s| s.unread.len()).sum()
    }
    pub fn is_unread(&self, id: &str) -> bool {
        self.sources
            .get(&owner(id))
            .is_some_and(|s| s.unread.contains(id))
    }
    pub fn has_more(&self, older: bool) -> bool {
        self.past.as_ref().map_or_else(
            || older && self.sources.values().any(|s| s.before > 0),
            |r| if older { r.before > 0 } else { r.after > 0 },
        )
    }
    pub fn reading_past(&self) -> bool {
        self.past.is_some()
    }
    pub fn latest(&mut self) {
        self.shift += 1;
        self.paging = false;
        self.clipped_scroll = px(0.);
        if self.past.take().is_some() {
            self.entries.retain(|id, _| self.tail.contains(id))
        }
    }
    pub fn ordered(&self) -> Vec<&Value> {
        let ids = self.past.as_ref().map(|v| &v.ids).unwrap_or(&self.tail);
        let mut rows: Vec<_> = ids.iter().filter_map(|id| self.entries.get(id)).collect();
        if self.sources.len() <= 1 {
            rows.sort_unstable_by_key(|e| e.n("seq"))
        } else {
            rows.sort_by_cached_key(|e| (e.n("at"), owner(e.s("id")), e.n("seq")))
        }
        rows
    }
    pub fn active(&self) -> impl Iterator<Item = &Value> {
        self.sources
            .values()
            .flat_map(|s| s.active.iter())
            .filter_map(|id| self.jobs.get(id))
            .filter(|j| j.s("forward").is_empty() && (!j.yes("split") || j.s("state") == "waiting"))
    }
    fn insert(&mut self, host: &str, page: &mut Value, past: bool) {
        for mut job in take_rows(page, "jobs") {
            qualify(&mut job, host, &self.home);
            self.jobs.insert(job.s("id").into(), job);
        }
        for mut entry in take_rows(page, "items") {
            qualify(&mut entry, host, &self.home);
            let id = entry.s("id").to_string();
            if let Some(range) = self.past.as_mut().filter(|_| past) {
                range.ids.insert(id.clone());
            } else {
                self.tail.insert(id.clone());
            }
            self.entries.insert(id, entry);
        }
    }
    fn accept(&mut self, host: &str, mut page: Value, open: bool) -> bool {
        let Some(source) = self.sources.get_mut(host) else {
            return false;
        };
        let changed = !source.loaded || page.n("version") != source.rev || !source.error.is_empty();
        source.error.clear();
        source.rev = page.n("version");
        source.loaded = true;
        source.unread = page["unread"]
            .items()
            .iter()
            .filter_map(Value::as_str)
            .map(|s| qualified(host, s))
            .collect();
        if !open || !changed {
            return changed;
        }
        if source.last == 0 || page.n("next") == 0 {
            source.before = page.n("next")
        }
        source.last = page["items"]
            .items()
            .first()
            .map_or(source.last, |e| e.n("seq"));
        source.watermark = page.n("watermark");
        source.active.clear();
        let mut jobs = take_rows(&mut page, "jobs");
        for job in take_rows(&mut page, "active") {
            source.active.push(qualified(host, job.s("id")));
            jobs.push(job);
        }
        // The last stream notification can coincide with a workspace update.
        // The authoritative list of active flows ends those drafts even if a
        // now-hidden window no longer requests the next stream cursor.
        if !self.drafts.is_empty() || !self.reads.is_empty() {
            let keep = |id: &String| owner(id) != host || source.active.contains(id);
            self.drafts.retain(|id, _| keep(id));
            self.reads.retain(|id, _| keep(id));
        }
        page["jobs"] = Value::Array(jobs);
        for mut entry in take_rows(&mut page, "patch") {
            qualify(&mut entry, host, &self.home);
            if let Some(row) = self.entries.get_mut(entry.s("id")) {
                *row = entry
            }
        }
        self.insert(host, &mut page, false);
        for removed in page["changes"].items().iter().filter(|r| r.n("seq") == 0) {
            let id = qualified(host, removed.s("id"));
            self.entries.remove(&id);
            self.tail.remove(&id);
            if let Some(range) = &mut self.past {
                range.ids.remove(&id);
            }
        }
        true
    }
    fn signal(&mut self, host: &str, mut data: Value) {
        if let Some(source) = self.sources.get_mut(host) {
            source.cursor = data.n("stream")
        }
        if let Some(part) = data.get("append") {
            self.drafts
                .entry(qualified(host, part.s("flow")))
                .or_default()
                .push_str(part.s("text"));
        } else {
            self.drafts.retain(|id, _| owner(id) != host);
            self.reads.retain(|id, _| owner(id) != host);
            if let Some(Value::Object(replies)) = data.get_mut("replies").map(Value::take) {
                for (id, v) in replies {
                    if let Value::String(text) = v {
                        self.drafts.insert(qualified(host, &id), text);
                    }
                }
            }
            if let Some(Value::Object(reads)) = data.get_mut("reads").map(Value::take) {
                for (id, v) in reads {
                    self.reads.insert(qualified(host, &id), v);
                }
            }
        }
    }
    pub fn reset(&mut self) {
        let sources = self
            .sources
            .iter()
            .map(|(id, s)| {
                (
                    id.clone(),
                    Source {
                        name: s.name.clone(),
                        unread: s.unread.clone(),
                        ..Default::default()
                    },
                )
            })
            .collect();
        *self = Self {
            sources,
            epoch: self.epoch + 1,
            home: self.home.clone(),
            ..Default::default()
        };
    }
}
impl Cala {
    pub(crate) fn poll_bot(&mut self, tick: u32, w: &mut Window, cx: &mut Cx) {
        if !w.is_visible() || matches!(self.page, Page::Setup(_)) {
            return;
        }
        if tick % 10 == 1 {
            self.refresh_mesh(w, cx)
        }
        let feed = &mut self.assistant.feed;
        if feed.sources.is_empty() && feed.home.is_empty() {
            feed.sources.insert(String::new(), Source::default());
        }
        let restart = feed
            .sources
            .iter()
            .filter(|(_, s)| {
                !s.pending && !s.waiting && (s.error.is_empty() || tick.is_multiple_of(4))
            })
            .map(|(h, _)| h.clone())
            .collect::<Vec<_>>();
        for host in restart {
            self.pull_bot(host, w, cx)
        }
        self.assistant.feed.focused = w.is_window_active();
        if self.bot && self.assistant.chat_visible() && w.is_window_active() && self.panel.is_none()
        {
            self.bot_visible(w, cx)
        }
    }
    pub(crate) fn refresh_mesh(&mut self, w: &mut Window, cx: &mut Cx) {
        let feed = &mut self.assistant.feed;
        if !feed.directory_pending {
            feed.directory_pending = true;
            let epoch = feed.epoch;
            self.job(
                w,
                cx,
                |api| api.directory(),
                move |a, res, w, cx| {
                    let feed = &mut a.assistant.feed;
                    if feed.epoch != epoch {
                        return;
                    }
                    feed.directory_pending = false;
                    let Ok(data) = res else { return };
                    feed.home = data.s("host_id").into();
                    let mut names = BTreeMap::new();
                    if data["available"] != false {
                        names.insert(String::new(), data.s("name").into());
                    }
                    for item in data["targets"]
                        .items()
                        .iter()
                        .filter(|t| t.yes("available"))
                    {
                        names.insert(item.s("host_id").to_string(), item.s("name").to_string());
                    }
                    let gone = feed.sources.keys().any(|h| !names.contains_key(h));
                    if gone {
                        feed.sources.retain(|host, _| names.contains_key(host));
                        feed.tail.retain(|id| names.contains_key(&owner(id)));
                        feed.entries.retain(|id, _| names.contains_key(&owner(id)));
                        feed.jobs.retain(|id, _| names.contains_key(&owner(id)));
                        feed.drafts.retain(|id, _| names.contains_key(&owner(id)));
                        feed.reads.retain(|id, _| names.contains_key(&owner(id)));
                    }
                    let mut add = vec![];
                    for (host, name) in names {
                        if !feed.sources.contains_key(&host) {
                            add.push(host.clone())
                        }
                        feed.sources.entry(host).or_default().name = name;
                    }
                    if gone {
                        a.rebuild_bot(cx);
                        cx.notify()
                    }
                    for host in add {
                        a.pull_bot(host, w, cx)
                    }
                },
            )
        }
    }
    pub(crate) fn refresh_bot(&mut self, w: &mut Window, cx: &mut Cx) {
        // The global shortcut can open an occluded window before the
        // periodic directory refresh. Start discovery on first use.
        if self.assistant.feed.home.is_empty() {
            self.refresh_mesh(w, cx)
        }
        let feed = &mut self.assistant.feed;
        if feed.sources.is_empty() && feed.home.is_empty() {
            feed.sources.insert(String::new(), Source::default());
        }
        for host in feed.sources.keys().cloned().collect::<Vec<_>>() {
            self.pull_bot(host, w, cx)
        }
    }
    fn pull_bot(&mut self, host: String, w: &mut Window, cx: &mut Cx) {
        let feed = &mut self.assistant.feed;
        let Some(s) = feed.sources.get_mut(&host) else {
            return;
        };
        if s.pending {
            s.again = true;
            return;
        }
        s.pending = true;
        let track = s
            .active
            .iter()
            .rev()
            .take(120)
            .map(|id| native_id(id))
            .collect();
        let mut known = HashSet::new();
        let mut pending = HashMap::new();
        for (id, item) in &feed.entries {
            if owner(id) != host {
                continue;
            }
            let key = native_id(id);
            if item.yes("pending") || matches!(item["data"].s("dispatch"), "queued" | "next") {
                pending.insert(
                    key.clone(),
                    (
                        native_id(item.s("flow")),
                        if item.yes("pending") {
                            item.s("state").into()
                        } else {
                            String::new()
                        },
                    ),
                );
            }
            known.insert(key);
        }
        let epoch = feed.epoch;
        let query = Query {
            opened: self.bot,
            track,
            known,
            pending,
            last: s.last,
            watermark: s.watermark,
        };
        let target = host.clone();
        self.job(
            w,
            cx,
            move |api| query.get(&api, &target),
            move |a, res, w, cx| {
                let feed = &mut a.assistant.feed;
                if feed.epoch != epoch {
                    return;
                }
                let Some(source) = feed.sources.get_mut(&host) else {
                    return;
                };
                source.pending = false;
                let again = std::mem::take(&mut source.again);
                let Ok(page) = res else {
                    source.error = res.unwrap_err().to_string();
                    if a.bot {
                        cx.notify()
                    }
                    return;
                };
                let old = feed.unread();
                let changed = feed.accept(&host, page, a.bot);
                if changed && a.bot {
                    a.rebuild_bot(cx);
                    a.refresh_bot_panel(false, w, cx);
                    cx.notify()
                } else if old != a.assistant.feed.unread() {
                    cx.notify()
                }
                if again {
                    a.pull_bot(host, w, cx)
                } else {
                    a.watch_bot(host, w, cx)
                }
            },
        )
    }
    // Keep the in-flight turn in sync across an occlusion. Once the last
    // active turn ends an invisible window no longer needs a stream.
    fn watching_turn(&self, host: &str, w: &Window) -> bool {
        w.is_visible()
            || self.bot
                && self
                    .assistant
                    .feed
                    .sources
                    .get(host)
                    .is_some_and(|s| !s.active.is_empty())
    }
    fn watch_bot(&mut self, host: String, w: &mut Window, cx: &mut Cx) {
        if !self.watching_turn(&host, w) {
            return;
        }
        let Some(core) = self.core.clone() else {
            return;
        };
        let feed = &mut self.assistant.feed;
        let epoch = feed.epoch;
        let Some(source) = feed.sources.get_mut(&host) else {
            return;
        };
        if source.waiting || source.pending {
            return;
        }
        source.waiting = true;
        let mut path = format!("bot/updates?after={}", source.rev);
        if self.bot {
            path.push_str(&format!("&stream={}", source.cursor))
        }
        let route = routed(&host, &path);
        // Long polls must not hold a GPUI worker used to paint or shape text.
        let task = pty::io().spawn_blocking(move || core.get(&route));
        cx.spawn_in(w, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |a, w, cx| {
                let watch = a.watching_turn(&host, w);
                let feed = &mut a.assistant.feed;
                if feed.epoch != epoch {
                    return;
                }
                let Some(s) = feed.sources.get_mut(&host) else {
                    return;
                };
                s.waiting = false;
                if !watch {
                    return;
                }
                let Ok(Ok(data)) = result else { return };
                if data.n("version") != s.rev {
                    a.pull_bot(host, w, cx)
                } else if a.bot && data.n("stream") != s.cursor {
                    feed.signal(&host, data);
                    a.rebuild_live();
                    cx.notify();
                    a.watch_bot(host, w, cx)
                } else if s.error.is_empty() {
                    a.watch_bot(host, w, cx)
                }
            });
        })
        .detach();
    }
    pub(super) fn mark_bot_seen(&mut self, ids: Vec<String>, w: &mut Window, cx: &mut Cx) {
        let mut batches: BTreeMap<String, Vec<String>> = Default::default();
        let feed = &mut self.assistant.feed;
        let epoch = feed.epoch;
        for id in ids {
            if feed.is_unread(&id) && feed.reading.insert(id.clone()) {
                batches.entry(owner(&id)).or_default().push(id)
            }
        }
        for (host, ids) in batches {
            let native: Vec<_> = ids.iter().map(|id| native_id(id)).collect();
            let route = routed(&host, "bot/read");
            self.job(
                w,
                cx,
                move |c| c.request("POST", &route, json!(native)),
                move |a, res, _, cx| {
                    let feed = &mut a.assistant.feed;
                    if feed.epoch != epoch {
                        return;
                    }
                    for id in ids {
                        feed.reading.remove(&id);
                        if res.is_ok()
                            && let Some(s) = feed.sources.get_mut(&host)
                        {
                            s.unread.remove(&id);
                        }
                    }
                    cx.notify();
                },
            )
        }
    }
    pub(super) fn bot_latest(&mut self, _: &mut Window, cx: &mut Cx) {
        self.assistant.history = Default::default();
        self.assistant.feed.latest();
        self.assistant.nav.show_chat();
        self.rebuild_bot(cx);
        if let Some(list) = &self.assistant.list {
            list.scroll_to_end()
        }
    }
    pub(super) fn bot_locate(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let bot = &mut self.assistant;
        bot.nav.show_chat();
        let restoring = bot
            .history
            .previous
            .as_ref()
            .is_some_and(|(key, _)| key == id);
        if bot.history.previous.is_none()
            && let Some(list) = &bot.list
        {
            let at = list.logical_scroll_top();
            if let Some(row) = at
                .item_ix
                .checked_sub(bot.previous_prefix)
                .and_then(|i| bot.rows.get(i))
            {
                bot.history.previous = Some((row.id.clone(), at.offset_in_item));
            }
        }
        if bot.feed.tail.contains(id) && bot.feed.reading_past() {
            bot.feed.latest();
            self.rebuild_bot(cx)
        }
        if self.scroll_to_entry(id) {
            return;
        }
        if restoring {
            self.assistant.history.target.clear()
        }
        let feed = &mut self.assistant.feed;
        feed.shift += 1;
        feed.clipped_scroll = px(0.);
        let stamp = (feed.epoch, feed.shift);
        feed.paging = true;
        let host = owner(id);
        let key = native_id(id);
        let id = id.to_owned();
        let missing = tr("botMissing");
        self.job(
            w,
            cx,
            move |api| {
                let older = page(&api, &host, &format!("&anchor={}", enc(&key)))?;
                let seq = older["items"][0].n("seq");
                anyhow::ensure!(seq > 0 && older["items"][0].s("id") == key, "{}", missing);
                let newer = page(&api, &host, &format!("&after={seq}"))?;
                Ok((host, older, newer))
            },
            move |a, res, _, cx| {
                let feed = &mut a.assistant.feed;
                if (feed.epoch, feed.shift) != stamp {
                    return;
                }
                feed.paging = false;
                match res {
                    Ok((host, mut older, mut newer)) => {
                        feed.latest();
                        feed.past = Some(Range {
                            host: host.clone(),
                            before: older.n("next"),
                            after: newer.n("next"),
                            ..Default::default()
                        });
                        feed.insert(&host, &mut older, true);
                        feed.insert(&host, &mut newer, true);
                        a.rebuild_bot(cx);
                        a.scroll_to_entry(&id);
                    }
                    Err(e) => a.assistant.error = e.to_string(),
                }
                cx.notify();
            },
        )
    }
    pub(super) fn bot_more(&mut self, older: bool, w: &mut Window, cx: &mut Cx) {
        let feed = &mut self.assistant.feed;
        if feed.paging || !feed.has_more(older) {
            return;
        }
        let cursors: Vec<_> = if let Some(r) = &feed.past {
            vec![(r.host.clone(), if older { r.before } else { r.after })]
        } else {
            feed.sources
                .iter()
                .filter(|(_, s)| s.before > 0)
                .map(|(host, s)| (host.clone(), s.before))
                .collect()
        };
        feed.paging = true;
        let stamp = (feed.epoch, feed.shift);
        self.job(
            w,
            cx,
            move |api| {
                let mut pages = vec![];
                for (host, cursor) in cursors {
                    let data = page(
                        &api,
                        &host,
                        &format!("&{}={cursor}", if older { "before" } else { "after" }),
                    )?;
                    pages.push((host, data))
                }
                Ok(pages)
            },
            move |a, res, _, cx| {
                let feed = &mut a.assistant.feed;
                if (feed.epoch, feed.shift) != stamp {
                    return;
                }
                feed.paging = false;
                match res {
                    Ok(pages) => {
                        for (host, mut data) in pages {
                            let next = data.n("next");
                            if let Some(range) = &mut feed.past {
                                if older {
                                    range.before = next
                                } else {
                                    range.after = next
                                }
                            } else if let Some(source) = feed.sources.get_mut(&host) {
                                source.before = next
                            }
                            feed.insert(&host, &mut data, feed.past.is_some())
                        }
                        // Keep the old measured list until layout. A wheel event
                        // on a newly spliced list can skip all unmeasured rows.
                        a.assistant.page_changed = true;
                    }
                    Err(e) => {
                        feed.clipped_scroll = px(0.);
                        a.assistant.error = e.to_string()
                    }
                }
                cx.notify();
            },
        );
    }
}
