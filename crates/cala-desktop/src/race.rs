//! Compare live sessions using the same transcript, text editor and delivery
//! path as a standalone chat. Only the visible pair (or trio) owns live lists.
use super::*;
use forms::{native_id, qualified};
use gpui_component::scroll::ScrollableElement;
use session::{Chat, active};
mod checks;
mod discussion;
pub(crate) use checks::{check_state, check_text};
pub(crate) use discussion::DiscussionView;

pub(crate) fn letter(mut i: usize) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, (b'A' + (i % 26) as u8) as char);
        if i < 26 {
            return s;
        }
        i = i / 26 - 1;
    }
}
fn member(host: &str, key: &str) -> String {
    if key.starts_with('[') {
        key.to_owned()
    } else {
        qualified(host, key)
    }
}
pub(crate) struct Group<'a> {
    pub root: &'a Value,
    pub others: Vec<&'a Value>,
}
impl<'a> Group<'a> {
    pub fn members(&self) -> impl Iterator<Item = &'a Value> + '_ {
        std::iter::once(self.root).chain(self.others.iter().copied())
    }
    fn running(&self) -> bool {
        self.members()
            .any(|t| active(t) || t.s("status") == "queued")
    }
    pub fn complete(&self) -> bool {
        self.members().all(|t| t.s("status") == "completed")
    }
    pub fn attention(&self) -> Option<&'a Value> {
        self.members()
            .filter(|t| directory::rank(t) < 2)
            .min_by_key(|t| directory::attention_order(t))
    }
    pub fn style(&self, c: Colors) -> (&'static str, String, Hsla) {
        let task = self
            .attention()
            .or_else(|| self.members().find(|t| status(t) == "running"))
            .unwrap_or(self.root);
        mark(task, c)
    }
}

pub(super) fn mark(task: &Value, c: Colors) -> (&'static str, String, Hsla) {
    let (glyph, status, tone) = cards::task_style(task, c);
    match glyph {
        "circle-dashed" => ("race-running", status, c.info),
        "circle-pause" => ("circle-alert", status, c.red),
        _ => (glyph, status, tone),
    }
}
// The same action can be visible on the card and in a comparison.
pub(super) struct RaceAction {
    race: String,
    target: String,
    state: Feedback,
}
enum Feedback {
    Pending,
    Confirm(String),
    Failed(String),
}
enum Change {
    Stop(Vec<String>),
    Choose { commander: bool, confirm: bool },
    End,
}

pub(crate) struct Round<'a> {
    pub groups: Vec<Group<'a>>,
    pub key: String,
    pub pending: bool,
    pub needs_decision: bool,
    pub acceptance: Option<Value>,
    pub commander: bool,
    pub decided: bool,
    pub continuation: Option<usize>,
}
impl<'a> Round<'a> {
    pub(super) fn alert(&self) -> Option<(usize, &'a Value)> {
        self.groups
            .iter()
            .enumerate()
            .filter_map(|(i, group)| Some((i, group.attention()?)))
            .min_by_key(|(_, t)| directory::attention_order(t))
    }

    // Hover and keyboard focus can inspect any member. The live preview
    // leaves requests and failures to the separate attention row.
    pub(super) fn preview(&self, highlight: Option<usize>) -> Option<(usize, &'a Value)> {
        self.groups
            .iter()
            .enumerate()
            .filter(|(i, _)| highlight.is_none_or(|x| x == *i))
            .flat_map(|(i, g)| g.members().map(move |t| (i, t)))
            .filter(|(_, t)| highlight.is_some() || directory::rank(t) >= 2)
            .min_by_key(|(_, t)| {
                let event = t["preview"].n("event_id");
                (
                    std::cmp::Reverse(event),
                    if event == 0 { directory::rank(t) } else { 0 },
                )
            })
    }
}

impl Board {
    // Card totals, unread indicators and extension tags refer to sessions
    // reachable without opening a past contest. History stays in the tree.
    pub(super) fn card_tasks<'a>(&'a self, topic: &Value) -> (Vec<&'a Value>, bool) {
        let mut visible = self.tasks(topic.s("id")).collect::<Vec<_>>();
        let mut hidden = HashSet::new();
        let mut open_rounds = 0;
        let mut current = 0;
        for record in topic["races"].items() {
            let round = self.round(topic, record);
            if !round.decided {
                open_rounds += 1;
                current += round
                    .groups
                    .iter()
                    .map(|g| g.members().count())
                    .sum::<usize>();
            } else {
                for (index, group) in round.groups.iter().enumerate() {
                    if Some(index) != round.continuation {
                        hidden.extend(group.members().map(|task| task.s("id")));
                    }
                }
            }
        }
        if !hidden.is_empty() {
            visible.retain(|task| !hidden.contains(task.s("id")));
        }
        let progress = visible.len() > 1 && !(open_rounds == 1 && current == visible.len());
        (visible, progress)
    }
    pub(crate) fn round<'a>(&'a self, topic: &Value, race: &Value) -> Round<'a> {
        let host = owner(topic.s("id"));
        let tasks = self.tasks(topic.s("id"));
        let mut groups = vec![];
        let mut pending = false;
        let mut continuation = None;
        let rounds = topic["races"].items();
        // Worker-race roots belong to their own round even if they share
        // an orchestration id with an entry in a team round.
        let roots: HashSet<_> = rounds
            .iter()
            .flat_map(|r| r["roots"].items())
            .filter_map(Value::as_str)
            .map(native_id)
            .collect();
        let mut children: HashMap<String, Vec<&Value>> = HashMap::new();
        for task in tasks {
            let parent = task.s("orchestration_id");
            if !parent.is_empty() && !roots.contains(&native_id(task.s("id"))) {
                children.entry(native_id(parent)).or_default().push(task);
            }
        }
        for id in race["roots"].items().iter().filter_map(Value::as_str) {
            let key = member(&host, id);
            let root = self.task(&key);
            let others = children.remove(&native_id(id)).unwrap_or_default();
            let group = Group { root, others };
            let workers = rounds
                .iter()
                .any(|r| r["decision"].is_null() && native_id(r.s("commander")) == native_id(id));
            pending |= group.running() || workers;
            // A completed older adoption is only a history item. Keep the
            // latest choice and still-active commanders directly reachable.
            if race.s("kind") != "worker" && native_id(race.s("decision")) == native_id(id) {
                let latest = rounds.iter().rev().find(|r| {
                    r.s("commander").is_empty() && !matches!(r.s("decision"), "" | "original")
                });
                if workers || !group.complete() || latest.is_some_and(|r| r.s("id") == race.s("id"))
                {
                    continuation = Some(groups.len());
                }
            }
            groups.push(group);
        }
        Round {
            groups,
            pending,
            needs_decision: race["decision"].is_null()
                && race["needs_decision"]
                    .as_bool()
                    .unwrap_or(!pending && !race.yes("automatic")),
            acceptance: race.get("acceptance").filter(|v| v.is_object()).cloned(),
            key: member(&host, race.s("id")),
            commander: !race.s("commander").is_empty(),
            decided: !race["decision"].is_null(),
            continuation,
        }
    }
}

pub(crate) struct Comparison {
    id: String,
    topic: String,
    entries: Vec<String>,
    pub index: usize,
    previous: usize,
    pub pinned: Option<usize>,
    pub comparing: bool,
    history: bool,
    review_error: String,
    reviewing: bool,
    condition: usize,
    tabs: Vec<FocusHandle>,
    strip: ScrollHandle,
    pub held: HashMap<String, Chat>,
    pub(super) filter: usize,
    filters: [FocusHandle; 3],
    modes: [FocusHandle; 2],
    pub search: Entity<InputState>,
    directory: ScrollHandle,
}
fn visible(count: usize, index: usize, previous: usize, pinned: Option<usize>) -> Vec<usize> {
    if count <= 2 || count == 3 && pinned.is_none() {
        return (0..count).collect();
    }
    let other = if previous != index {
        previous
    } else {
        usize::from(index == 0)
    };
    if let Some(first) = pinned {
        return vec![first, if index == first { other } else { index }];
    }
    vec![other.min(index), other.max(index)]
}
impl Comparison {
    pub(super) fn entry_in_view(&self) -> bool {
        let scroll = &self.directory;
        scroll.bounds_for_item(self.index).is_some_and(|row| {
            let y = scroll.offset().y;
            row.top() + y >= scroll.bounds().top() && row.bottom() + y <= scroll.bounds().bottom()
        })
    }

    fn visible(&self) -> Vec<usize> {
        visible(self.entries.len(), self.index, self.previous, self.pinned)
    }
    fn round<'a>(&self, board: &'a Board) -> Option<Round<'a>> {
        let topic = board.topic(&self.topic);
        let race = topic["races"]
            .items()
            .iter()
            .find(|r| native_id(r.s("id")) == native_id(&self.id))?;
        Some(board.round(topic, race))
    }
}
// Base UI tabs move keyboard focus independently of selection. Enter or
// Space activates the focused tab through the usual button click handler.
fn focus_tab(
    i: usize,
    tabs: &[FocusHandle],
    e: &KeyDownEvent,
    w: &mut Window,
    cx: &mut Cx,
) -> Option<usize> {
    if e.keystroke.modifiers.modified() {
        return None;
    }
    let n = tabs.len();
    let next = match e.keystroke.key.as_str() {
        "left" => (i + n - 1) % n,
        "right" => (i + 1) % n,
        "home" => 0,
        "end" => n - 1,
        _ => return None,
    };
    tabs[next].focus(w, cx);
    w.prevent_default();
    cx.stop_propagation();
    Some(next)
}

impl Cala {
    pub(crate) fn comparing(&self) -> bool {
        self.race.as_ref().is_some_and(|r| r.comparing)
    }
    pub(crate) fn enter_race(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        self.enter_round(id, false, w, cx);
    }
    pub(crate) fn open_race_chat(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        self.open_race_target(id, false, w, cx)
    }
    pub(crate) fn open_race_compare(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        self.open_race_target(id, true, w, cx)
    }
    fn open_race_target(&mut self, id: &str, compare: bool, w: &mut Window, cx: &mut Cx) {
        if let Some(index) = self
            .race
            .as_ref()
            .and_then(|r| r.entries.iter().position(|entry| entry == id))
        {
            self.activate_entry(index, w, cx);
        } else {
            self.open_session(id, true, w, cx);
            if compare && self.race.is_none() {
                self.enter_round(id, true, w, cx)
            }
        }
        self.race_mode(compare, w, cx);
    }
    pub(crate) fn open_race_checks(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        self.open_race_chat(id, w, cx);
        let Some(r) = self.race.as_mut() else { return };
        let Some(plan) = r.round(&self.board).and_then(|round| round.acceptance) else {
            return;
        };
        r.condition = usize::from(
            r.entries
                .iter()
                .any(|entry| check_state(&plan, entry) != "passed"),
        );
        r.filter = 0;
        r.directory.set_offset(Default::default());
        let search = r.search.clone();
        self.show(Panel::RaceEntries, w, cx);
        search.update(cx, |s, cx| {
            s.set_value("", w, cx);
            s.focus(w, cx)
        });
    }
    fn enter_round(&mut self, id: &str, history: bool, w: &mut Window, cx: &mut Cx) {
        let t = self.board.task(id);
        if !history && t.s("race_state") == "inactive" {
            return;
        }
        let topic = self.board.topic(t.s("topic_id"));
        let Some(record) = topic["races"].items().iter().find(|r| {
            (history || r["decision"].is_null())
                && r["roots"]
                    .items()
                    .iter()
                    .filter_map(Value::as_str)
                    .any(|s| native_id(s) == native_id(id))
        }) else {
            return;
        };
        let round = self.board.round(topic, record);
        let entries = round
            .groups
            .iter()
            .map(|g| g.root.s("id").to_string())
            .collect::<Vec<_>>();
        if entries.len() < 2 || entries.iter().any(String::is_empty) {
            return;
        }
        let Some(index) = entries.iter().position(|i| i == id) else {
            return;
        };
        let comparing = round.groups[index].attention().is_none();
        let search = cx.new(|cx| InputState::new(w, cx).placeholder(tr("searchModels")));
        cx.subscribe(&search, |_, _, e, cx| {
            if matches!(e, InputEvent::Change) {
                cx.notify()
            }
        })
        .detach();
        let pinned = (entries.len() > 3 || !comparing).then_some(0);
        self.race = Some(Comparison {
            history: round.decided,
            review_error: String::new(),
            reviewing: false,
            condition: 0,
            id: round.key,
            topic: topic.s("id").into(),
            tabs: entries.iter().map(|_| cx.focus_handle()).collect(),
            strip: ScrollHandle::new(),
            entries,
            index,
            pinned,
            comparing,
            previous: usize::from(index == 0),
            held: HashMap::new(),
            search,
            filter: 0,
            filters: std::array::from_fn(|_| cx.focus_handle()),
            modes: std::array::from_fn(|_| cx.focus_handle()),
            directory: ScrollHandle::new(),
        });
        if let Some(r) = &self.race {
            r.strip.scroll_to_item(index);
            r.directory.scroll_to_item(index)
        }
        if let Some(ch) = self.chat.as_mut() {
            ch.full = true
        }
        if comparing {
            self.focus.focus(w, cx)
        }
        cx.notify()
    }
    pub(crate) fn drop_peers(&mut self, cx: &App) {
        self.queries.remove_where(|key| key.starts_with("check:"));
        if let Some(r) = self.race.take() {
            for chat in r.held.into_values() {
                self.retain_session_tools(chat, cx)
            }
        }
    }
    fn race_mode(&mut self, compare: bool, w: &mut Window, cx: &mut Cx) {
        let Some(r) = self.race.as_mut() else { return };
        r.comparing = compare;
        if !compare {
            r.strip.scroll_to_item(r.index);
        }
        if let Some(ch) = self.chat.as_mut() {
            ch.full = true;
            ch.show_tools = false;
            ch.list.remeasure();
            if !compare {
                ch.input.update(cx, |s, cx| s.focus(w, cx))
            } else {
                self.focus.focus(w, cx)
            }
        }
        cx.notify()
    }
    fn race_choose(&mut self, i: usize, open: bool, w: &mut Window, cx: &mut Cx) {
        if self.panel == Some(Panel::RaceEntries) {
            self.dismiss(w, cx);
        }
        let Some(r) = &self.race else { return };
        let Some(id) = r.entries.get(i).cloned() else {
            return;
        };
        let attention = r
            .round(&self.board)
            .and_then(|round| round.groups[i].attention());
        if let Some(target) = attention.filter(|t| t.s("id") != id) {
            let child = target.s("id").to_owned();
            self.open_relative(&child, w, cx);
            if let Some(ch) = &mut self.chat {
                ch.full = true;
            }
            return;
        }
        let chat = open || attention.is_some();
        self.activate_entry(i, w, cx);
        if chat {
            self.race_mode(false, w, cx)
        }
    }
    fn activate_entry(&mut self, i: usize, w: &mut Window, cx: &mut Cx) {
        let Some(r) = self.race.as_mut() else { return };
        let Some(id) = r.entries.get(i).cloned().filter(|_| i != r.index) else {
            return;
        };
        let peer = r.held.remove(&id);
        if r.filter == 0 && r.condition == 0 && r.search.read(cx).value().is_empty() {
            r.directory.scroll_to_item(i)
        }
        r.previous = r.index;
        r.index = i;
        self.save_session_state(cx);
        self.voice.clear();
        self.completions.clear();
        let next = peer.unwrap_or_else(|| self.make_chat(&id, true, w, cx));
        if let Some(mut old) = self.chat.replace(next) {
            old.tools.hide(cx);
            old.sync_parent(&self.board, true);
            if let Some(r) = &mut self.race {
                r.held.insert(old.id.clone(), old);
            }
        }
        // Compared entries only fetch the transcript until activated.
        // Refresh the composer immediately, even in an inactive window.
        self.poll_configuration(w, cx);
        self.read_meter(true, w, cx);
        self.poll_session(w, cx);
        cx.notify()
    }
    pub(crate) fn present_race(&mut self, w: &mut Window, cx: &mut Cx) {
        self.refresh_checks(w, cx);
        let Some(r) = self.race.as_ref() else { return };
        if r.round(&self.board)
            .is_none_or(|round| round.decided && !r.history)
        {
            if self.panel == Some(Panel::RaceEntries) {
                self.dismiss(w, cx);
            }
            self.drop_peers(cx);
            return;
        }
        let wanted: Vec<_> = r
            .visible()
            .into_iter()
            .filter(|i| r.comparing && *i != r.index)
            .map(|i| r.entries[i].clone())
            .collect();
        let old = r
            .held
            .keys()
            .filter(|id| !wanted.contains(id))
            .cloned()
            .collect::<Vec<_>>();
        for id in old {
            if let Some(removed) = self.race.as_mut().and_then(|r| r.held.remove(&id)) {
                self.retain_session_tools(removed, cx)
            }
        }
        for id in wanted {
            if !self.race.as_ref().unwrap().held.contains_key(&id) {
                let ch = self.make_chat(&id, true, w, cx);
                self.race.as_mut().unwrap().held.insert(id.clone(), ch);
                self.fetch_for(id, false, w, cx);
            } else if let Some(ch) = self.race.as_mut().unwrap().held.get_mut(&id) {
                ch.apply_slice(&mut self.prefs, false, w, cx);
            }
        }
    }
    pub(crate) fn poll_peers(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(r) = &self.race else { return };
        let ids = r
            .held
            .values()
            .filter(|ch| ch.needs_events(self.board.task(&ch.id)))
            .map(|ch| ch.id.clone())
            .collect::<Vec<_>>();
        for id in ids {
            self.fetch_for(id, false, w, cx)
        }
    }
    pub(crate) fn entry(&self, id: &str) -> Option<&Chat> {
        self.chat
            .as_ref()
            .filter(|ch| ch.id == id)
            .or_else(|| self.peer(id))
    }

    fn feedback(&self, race: &str, target: &str) -> Option<&Feedback> {
        self.race_action
            .as_ref()
            .filter(|a| a.race == race && a.target == target)
            .map(|a| &a.state)
    }
    fn change_race(
        &mut self,
        race: &str,
        target: &str,
        change: Change,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error.clear();
        self.race_action = Some(RaceAction {
            race: race.into(),
            target: target.into(),
            state: Feedback::Pending,
        });
        cx.notify();
        let route = resource("races", race, "adopt");
        let continue_chat = matches!(
            change,
            Change::Choose {
                commander: false,
                ..
            }
        );
        let origin = self.chat.as_ref().map(|ch| ch.id.clone());
        let from_session = origin.as_ref().is_some_and(|id| {
            let topic = self.board.topic(self.board.task(id).s("topic_id"));
            topic["races"].items().iter().any(|record| {
                member(&owner(topic.s("id")), record.s("id")) == race
                    && self
                        .board
                        .round(topic, record)
                        .groups
                        .iter()
                        .any(|g| g.members().any(|t| t.s("id") == id))
            })
        });
        let task_id = native_id(target);
        let prompt = continue_chat.then(|| tr("continueAdopted"));
        self.job(
            w,
            cx,
            move |core| {
                if let Change::Stop(ids) = change {
                    for id in ids {
                        core.request("POST", &resource("tasks", &id, "interrupt"), json!({}))?;
                    }
                    return Ok(Value::Null);
                }
                let confirm = matches!(change, Change::Choose { confirm: true, .. });
                let mut body = json!({"task_id":task_id,"confirm":confirm});
                if let Some(text) = prompt {
                    body["continue_prompt"] = json!(text)
                }
                core.request("POST", &route, body)
            },
            move |a, reply, w, cx| {
                a.busy = false;
                if let Some(mut action) = a.race_action.take() {
                    match reply {
                        Ok(v) if !v.yes("changed") => {
                            if from_session && a.chat.as_ref().map(|ch| &ch.id) == origin.as_ref() {
                                if action.target == "original" {
                                    a.close_chat(cx)
                                } else if v["decision"].is_string() {
                                    a.open_session(&action.target, true, w, cx);
                                    a.drop_peers(cx);
                                }
                            }
                        }
                        result => {
                            action.state = match result {
                                Ok(v) => Feedback::Confirm(checks::warning(&v)),
                                Err(e) => Feedback::Failed(e.to_string()),
                            };
                            a.race_action = Some(action);
                        }
                    }
                }
                a.poll_board(true, w, cx);
                cx.notify()
            },
        );
    }
    pub(crate) fn race_choice(
        &self,
        round: &Round,
        i: usize,
        session: bool,
        cx: &Cx,
    ) -> Option<Stateful<Div>> {
        if round.decided {
            return None;
        }
        let group = &round.groups[i];
        let id = group.root.s("id").to_string();
        let stop = group.running();
        if stop && session || !stop && !group.complete() {
            return None;
        }
        let running = group
            .members()
            .filter(|t| active(t) || t.s("status") == "queued")
            .map(|t| t.s("id").to_owned())
            .collect::<Vec<_>>();
        let c = self.colors;
        // Desktop workspace action buttons use the neutral button palette.
        let Colors {
            accent: fill, ink, ..
        } = c.neutral_action();
        let inactive = self.busy || !stop && round.pending;
        let key = round.key.clone();
        let commander = round.commander;
        let pending = matches!(self.feedback(&key, &id), Some(Feedback::Pending));
        let txt = tr(if pending && !stop {
            "adoptingEntry"
        } else if stop {
            "stopEntry"
        } else if session && !commander {
            "chooseAndContinue"
        } else {
            "chooseResult"
        })
        .replace("{value}", &letter(i));
        Some(
            action(("adopt", i), cx, move |a, w, cx| {
                if inactive {
                    return;
                }
                let change = if stop {
                    Change::Stop(running.clone())
                } else {
                    Change::Choose {
                        commander,
                        confirm: false,
                    }
                };
                a.change_race(&key, &id, change, w, cx);
            })
            .role(gpui::Role::Button)
            .aria_label(txt.clone())
            .rounded(px(8.))
            .when(!session, |v| v.border_1().border_color(transparent_black()))
            .h(px(if session { 36. } else { 26. }))
            .px(px(8.))
            .justify_center()
            .flex_none()
            .when(session, |v| v.w_full())
            .when(!stop, |v| v.bg(fill))
            .when(inactive, |v| {
                v.cursor_default().opacity(if pending { 1. } else { 0.45 })
            })
            .when(pending, |v| {
                v.gap(px(5.)).child(icon("loader-circle", 14., ink))
            })
            .when(!inactive, |v| {
                v.hover(move |s| {
                    s.bg(if stop {
                        c.selected
                    } else {
                        fill.blend(ink.opacity(0.08))
                    })
                })
            })
            .child(label(
                txt,
                if stop {
                    ty::CONTROL_VALUE
                } else {
                    ty::CONTROL_TITLE
                },
                if stop { c.sub } else { ink },
            )),
        )
    }
    pub(crate) fn switch_notice(&self, round: &Round, i: usize, cx: &Cx) -> Option<Stateful<Div>> {
        if round.decided {
            return None;
        }
        let id = round.groups[i].root.s("id").to_owned();
        let c = self.colors;
        let warning = match self.feedback(&round.key, &id)? {
            Feedback::Pending => return None,
            Feedback::Failed(text) => {
                return Some(
                    div()
                        .id(("race-feedback", i))
                        .role(gpui::Role::Alert)
                        .text_color(c.red)
                        .text_size(ty::CONTROL.size())
                        .child(text.clone()),
                );
            }
            Feedback::Confirm(reason) => reason.clone(),
        };
        let key = round.key.clone();
        let commander = round.commander;
        let disabled = self.busy || round.pending;
        Some(
            col()
                .id(("race-feedback", i))
                .role(gpui::Role::Alert)
                .w_full()
                .p(px(10.))
                .gap(px(6.))
                .rounded(px(8.))
                .bg(c.attention.opacity(0.09))
                .text_size(ty::BODY.size())
                .child(warning)
                .child(
                    row()
                        .gap(px(6.))
                        .justify_end()
                        .child(button(
                            "cancel",
                            tr("cancelEdit"),
                            false,
                            c,
                            cx,
                            |a, _, _| {
                                a.race_action = None;
                            },
                        ))
                        .child(
                            button(
                                "accept",
                                format!("{} · {}", tr("confirmSwitch"), letter(i)),
                                true,
                                c,
                                cx,
                                move |a, w, cx| {
                                    if disabled {
                                        return;
                                    }
                                    a.change_race(
                                        &key,
                                        &id,
                                        Change::Choose {
                                            commander,
                                            confirm: true,
                                        },
                                        w,
                                        cx,
                                    )
                                },
                            )
                            .when(disabled, |v| {
                                v.opacity(0.45).cursor_default().tab_stop(false)
                            }),
                        ),
                ),
        )
    }
    pub(crate) fn end_race(&self, round: &Round, cx: &Cx) -> Option<Stateful<Div>> {
        let key = round.key.clone();
        let c = self.colors;
        let state = self.feedback(&key, "original");
        (!round.decided && !round.pending).then(|| {
            action("end-race", cx, move |a, w, cx| {
                a.change_race(&key, "original", Change::End, w, cx)
            })
            .aria_label(tr("endWithoutChoosing"))
            .when(matches!(state, Some(Feedback::Pending)), |v| {
                v.gap(px(5.)).child(icon("loader-circle", 14., c.sub))
            })
            .when(self.busy, |v| {
                v.tab_stop(false).cursor_default().opacity(0.45)
            })
            .justify_center()
            .h(px(30.))
            .mt(px(-4.))
            .mx_auto()
            .px(px(10.))
            .pb(px(1.))
            .mb(px(6.))
            .rounded(px(8.))
            .hover(move |s| s.bg(c.selected))
            .child(label(tr("endWithoutChoosing"), ty::BADGE, c.sub))
            .when_some(state, |v, f| match f {
                Feedback::Failed(s) => v.child(label(s.clone(), ty::CONTROL, c.red).ml(px(5.))),
                _ => v,
            })
        })
    }
    // Only the selected tab is in the Tab order. Arrows move focus; GPUI
    // delivers an ordinary click on Enter or Space, just like Base UI.
    fn race_tabs<const N: usize>(
        &self,
        id: &'static str,
        labels: [String; N],
        handles: &[FocusHandle; N],
        selected: usize,
        cx: &Cx,
        choose: fn(&mut Self, usize, &mut Window, &mut Cx),
    ) -> Stateful<Div> {
        let c = self.colors;
        let filter = id == "raceEntries";
        let mut tabs = row()
            .id(id)
            .role(gpui::Role::TabList)
            .aria_label(tr(id))
            .flex_none()
            .h(px(36.))
            .p(px(4.))
            .gap(px(2.))
            .rounded(px(10.))
            .bg(c.text.opacity(0.06))
            .when(filter, |v| v.w_full());
        for (i, text) in labels.into_iter().enumerate() {
            let active = i == selected;
            let focus = handles[i].clone().tab_stop(active);
            tabs = tabs.child(
                action((id, i), cx, move |a, w, cx| choose(a, i, w, cx))
                    .track_focus(&focus)
                    .role(gpui::Role::Tab)
                    .aria_selected(active)
                    .aria_label(text.clone())
                    .h_full()
                    .rounded(px(7.))
                    .justify_center()
                    .when(filter, |v| v.flex_auto().px(px(6.)))
                    .when(!filter, |v| v.flex_none().px(px(16.)))
                    .when(active, |v| {
                        v.bg(c.card).shadow(vec![BoxShadow {
                            inset: false,
                            color: black().opacity(0.08),
                            offset: point(px(0.), px(1.)),
                            blur_radius: px(3.),
                            spread_radius: px(0.),
                        }])
                    })
                    .when(!active, |v| v.hover(move |s| s.bg(c.selected)))
                    .on_key_down(cx.listener(move |a, e: &KeyDownEvent, w, cx| {
                        let Some(r) = a.race.as_ref() else { return };
                        let targets: &[FocusHandle] = if filter { &r.filters } else { &r.modes };
                        focus_tab(i, targets, e, w, cx);
                    }))
                    .child(
                        label(
                            text,
                            if filter {
                                ty::META_ACTION
                            } else {
                                ty::CONTROL_ACTION
                            },
                            if active { c.text } else { c.sub },
                        )
                        .when(cfg!(target_os = "linux"), |v| {
                            v.relative().bottom(px(if self.comparing() {
                                1.
                            } else if filter {
                                2.
                            } else {
                                0.
                            }))
                        }),
                    ),
            )
        }
        tabs
    }
    fn modes(&self, r: &Comparison, cx: &Cx) -> Stateful<Div> {
        self.race_tabs(
            "race",
            [tr("compareRace"), tr("chatSession")],
            &r.modes,
            usize::from(!r.comparing),
            cx,
            |a, i, w, cx| a.race_mode(i == 0, w, cx),
        )
    }
    pub(crate) fn race_nav(&self, cx: &Cx) -> Option<Div> {
        let r = self.race.as_ref()?;
        let round = r.round(&self.board)?;
        let c = self.colors;
        let mut tabs = row()
            .id("race-tabs")
            .role(gpui::Role::TabList)
            .aria_label(tr("raceEntries"))
            .overflow_x_scroll()
            .track_scroll(&r.strip)
            .min_w_0()
            .h(px(36.))
            .gap(px(2.))
            .p(px(4.))
            .rounded(px(10.))
            .bg(c.text.opacity(0.06));
        for (i, group) in round.groups.iter().enumerate() {
            let session = &group.root["session"];
            let agent = first(session["effective_config"].s("agent"), session.s("agent"));
            let active = r.index == i;
            let focus = r.tabs[i].clone().tab_stop(active);
            let full = describe(group.root);
            let tone = if active { c.text } else { c.sub };
            tabs = tabs.child(
                action(("entry-tab", i), cx, move |a, w, cx| {
                    let keyboard = w.last_input_was_keyboard();
                    a.race_choose(i, true, w, cx);
                    if keyboard
                        && let Some(r) = &a.race
                        && r.index == i
                    {
                        r.tabs[i].focus(w, cx)
                    }
                })
                .track_focus(&focus)
                .role(gpui::Role::Tab)
                .aria_selected(active)
                .aria_label(format!("{} · {full}", letter(i)))
                .tooltip(move |w, cx| {
                    gpui_component::tooltip::Tooltip::new(full.clone()).build(w, cx)
                })
                .on_key_down(cx.listener(move |a, e: &KeyDownEvent, w, cx| {
                    if let Some(r) = &a.race
                        && let Some(next) = focus_tab(i, &r.tabs, e, w, cx)
                    {
                        r.strip.scroll_to_item(next);
                        cx.notify()
                    }
                }))
                .h_full()
                .flex_none()
                .px(px(12.))
                .gap(px(4.))
                .rounded(px(7.))
                .when(active, |v| v.bg(c.card).shadow_sm())
                .when(!active, |v| v.hover(move |s| s.bg(c.selected)))
                .child(label(
                    letter(i),
                    ty::CONTROL_BOLD,
                    if active { c.info } else { c.sub },
                ))
                .child(icon(agent_icon(agent), 15., tone))
                .child(label(
                    agent_name(agent).to_owned(),
                    ty::CONTROL_ACTION,
                    tone,
                ))
                .when(group.attention().is_some(), |v| {
                    v.child(div().size(px(6.)).rounded_full().bg(c.attention))
                }),
            )
        }
        Some(
            row()
                .w_full()
                .px(px(16.))
                .pb(px(12.))
                .gap(px(8.))
                .flex_none()
                .border_b_1()
                .border_color(c.line)
                .justify_between()
                .child(
                    row().min_w_0().gap(px(8.)).child(tabs).child(
                        tool_sized("entries", "layout-grid", 18., c, cx, |a, w, cx| {
                            a.show(Panel::RaceEntries, w, cx);
                            if let Some(r) = &a.race {
                                if r.filter == 0
                                    && r.condition == 0
                                    && r.search.read(cx).value().is_empty()
                                {
                                    r.directory.scroll_to_item(r.index)
                                }
                                r.search.update(cx, |s, cx| s.focus(w, cx))
                            }
                        })
                        .size(px(32.))
                        .rounded(px(9.))
                        .tool_label(tr("raceEntries")),
                    ),
                )
                .child(self.modes(r, cx)),
        )
    }
    pub(crate) fn race_sheet(&self, w: &Window, cx: &Cx) -> Option<Stateful<Div>> {
        let r = self.race.as_ref()?;
        let round = r.round(&self.board)?;
        let c = self.colors;
        Some(
            dialog("entry-sheet", 440., c)
                .role(gpui::Role::Dialog)
                .aria_label(tr("raceEntries"))
                .max_w(relative(0.95))
                .h(px(560.))
                .max_h(relative(0.84))
                .p(px(16.))
                .border_0()
                .bg(c.card)
                .shadow(vec![BoxShadow {
                    color: Hsla::from(rgb(0x08182c)).opacity(0.19),
                    offset: point(px(0.), px(16.)),
                    blur_radius: px(52.),
                    spread_radius: px(0.),
                    inset: false,
                }])
                .child(
                    row()
                        .flex_none()
                        .mb(px(10.))
                        .justify_between()
                        .child(
                            label(
                                format!("{} · {}", tr("raceEntries"), round.groups.len()),
                                ty::TITLE,
                                c.text,
                            )
                            .when(cfg!(target_os = "linux"), |label| {
                                label.relative().bottom(px(2.))
                            }),
                        )
                        .child(
                            tool_sized("close", "x", 19., c, cx, Self::back)
                                .size(px(32.))
                                .rounded(px(9.))
                                .tool_label(tr("back")),
                        ),
                )
                .child(self.directory(r, &round, w, cx)),
        )
    }
    fn directory(&self, r: &Comparison, round: &Round, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let query = r.search.read(cx).value().trim().to_lowercase();
        let count = round
            .groups
            .iter()
            .filter(|g| g.attention().is_some())
            .count();
        let mut waiting = tr("needsYou");
        if count > 0 {
            waiting.push_str(&format!(" {count}"))
        }
        let filter = self.race_tabs(
            "raceEntries",
            [tr("all"), waiting, tr("boardDone")],
            &r.filters,
            r.filter,
            cx,
            |a, i, _, _| {
                if let Some(r) = a.race.as_mut() {
                    r.filter = i;
                    r.directory.set_offset(point(px(0.), px(0.)))
                }
            },
        );
        let scroll = r.directory.clone();
        let gutter = px(scrollbar_gutter(cx));
        let overflow = scroll.max_offset().y > px(0.);
        let selected = (r.filter == 0 && r.condition == 0 && query.is_empty()).then_some(r.index);
        let mut list = col()
            .id("entry-list")
            .w_full()
            .when(overflow, |v| v.pr(gutter))
            .flex_1()
            .overflow_y_scroll()
            .track_scroll(&r.directory);
        let entries: Vec<_> = round
            .groups
            .iter()
            .enumerate()
            .filter_map(|(i, group)| {
                let issue = group.attention();
                if r.filter == 1 && issue.is_none() || r.filter == 2 && !group.complete() {
                    return None;
                }
                if let Some(plan) = &round.acceptance
                    && !checks::matches_condition(
                        r.condition,
                        check_state(plan, group.root.s("id")),
                    )
                {
                    return None;
                }
                let name = describe(group.root);
                if !query.is_empty()
                    && !format!("{} {name}", letter(i))
                        .to_lowercase()
                        .contains(&query)
                {
                    return None;
                }
                Some((i, group, name, issue))
            })
            .collect();
        let count = entries.len();
        for (pos, (i, group, name, issue)) in entries.into_iter().enumerate() {
            let (lead, worker) = name.split_once(" → ").unwrap_or((&name, ""));
            let (title_height, subtitle_height, correction) =
                directory_leading(w, pos, count, r.comparing, !worker.is_empty());
            let lead_offset = if contains_han(lead) { 2. } else { 0. };
            let tooltip = name.clone();
            let active = i == r.index;
            let tone = if active { c.info } else { c.text };
            let agent = agent_icon(group.root["session"].s("agent"));
            let (glyph, label_status, color) = group.style(c);
            list = list.child(
                action(("entry", i), cx, move |a, w, cx| {
                    a.race_choose(i, !a.comparing(), w, cx)
                })
                .aria_label(format!("{} · {name}", letter(i)))
                .aria_selected(active)
                .tooltip(move |w, cx| {
                    gpui_component::tooltip::Tooltip::new(tooltip.clone()).build(w, cx)
                })
                .px(px(8.))
                .pt(px(8.))
                .pb(px(8.) - correction)
                .gap(px(8.))
                .rounded(px(9.))
                .min_h(px(46.))
                .flex_none()
                .w_full()
                .when(active, |v| v.bg(c.info.opacity(0.10)))
                .hover(move |s| s.bg(c.selected))
                .child(if r.comparing {
                    badge(group, i, false, c).gap(px(4.))
                } else {
                    row()
                        .flex_none()
                        .gap(px(3.5))
                        .child(icon(glyph, 14., color))
                        .child(label(letter(i), ty::BODY, tone))
                })
                .child(icon(agent, 17., tone))
                .child(
                    col()
                        .min_w_0()
                        .flex_1()
                        // The Linux text backend centers the CJK fallback in
                        // the first line and Latin in the second. Separate
                        // their ink without moving the row or its hit box.
                        .child(
                            model_label(lead.to_owned(), ty::CONTROL, tone)
                                .when(cfg!(target_os = "linux"), |v| {
                                    v.relative().bottom(px(lead_offset))
                                })
                                .whitespace_normal()
                                .line_height(title_height)
                                .line_clamp(2)
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .when(!worker.is_empty(), |v| {
                            v.child(
                                model_label(format!("→ {worker}"), ty::META, c.sub)
                                    .font_features(tabular_numbers())
                                    .mt(px(2.))
                                    .line_height(subtitle_height)
                                    .when(cfg!(target_os = "linux") && r.comparing, |v| {
                                        v.relative().bottom(px(1.))
                                    })
                                    .whitespace_normal()
                                    .line_clamp(2),
                            )
                        })
                        .when(issue.is_some(), |v| {
                            v.child(label(label_status, ty::META, color))
                        })
                        .when_some(
                            round.acceptance.as_ref().filter(|_| issue.is_none()),
                            |v, plan| {
                                v.child(label(
                                    check_text(check_state(plan, group.root.s("id"))),
                                    ty::META,
                                    c.sub,
                                ))
                            },
                        ),
                )
                .when(r.pinned == Some(i), |v| v.child(icon("pin", 14., c.text))),
            )
        }
        if count == 0 {
            list = list.child(label(tr("noResults"), ty::BODY, c.muted).p(px(10.)))
        }
        col()
            .gap(px(10.))
            .min_h_0()
            .when(!r.comparing, |v| v.flex_1().w_full().overflow_hidden())
            .when(r.comparing, |v| {
                v.w(relative(0.21))
                    .min_w(px(224.))
                    .max_w(px(300.))
                    .h_full()
                    .flex_none()
                    .bg(c.surface)
                    .border_r_1()
                    .border_color(c.seam)
                    .px(px(12.))
                    .pt(px(20.))
                    .pb(px(8.))
                    .child(
                        row()
                            .h(px(19.))
                            .mb(px(6.))
                            .flex_none()
                            .px(px(4.))
                            .gap(px(6.))
                            .child(
                                label(tr("raceEntries"), ty::ACTION, c.text)
                                    .when(cfg!(target_os = "linux"), |v| {
                                        v.font_weight(FontWeight::SEMIBOLD)
                                    }),
                            )
                            .child(
                                label(round.groups.len().to_string(), ty::BODY_HINT, c.sub)
                                    .ml(px(4.))
                                    .font_features(tabular_numbers()),
                            ),
                    )
            })
            .child(
                row()
                    .h(px(34.))
                    .pl(px(10.))
                    .pr(px(2.))
                    .flex_none()
                    .bg((if r.comparing { c.surface } else { c.card }).blend(c.sub.opacity(0.09)))
                    .rounded(px(9.))
                    .when(r.search.focus_handle(cx).is_focused(w), |v| {
                        v.shadow(vec![BoxShadow {
                            inset: false,
                            offset: point(px(0.), px(0.)),
                            spread_radius: px(2.),
                            blur_radius: px(0.),
                            color: c.focus(),
                        }])
                    })
                    .child(icon("search", 16., c.sub))
                    .child(
                        div().flex_1().ml(px(-2.)).child(
                            Input::new(&r.search)
                                .cleanable(true)
                                .appearance(false)
                                .bordered(false)
                                .text_size(ty::BODY.size()),
                        ),
                    ),
            )
            .child(filter)
            .when(round.acceptance.is_some(), |v| {
                v.child(self.condition_picker(r, cx))
            })
            .child(
                col()
                    .relative()
                    .min_h_0()
                    .flex_1()
                    .w_full()
                    .child(list)
                    .on_children_prepainted(move |_, w, _| {
                        // A permanent scrollbar can wrap the model names. Reveal
                        // the selection again after the new row heights take effect.
                        if gutter > px(0.) && (scroll.max_offset().y > px(0.)) != overflow {
                            if let Some(index) = selected {
                                scroll.scroll_to_item(index);
                            }
                            w.request_animation_frame();
                        }
                    })
                    .vertical_scrollbar(&r.directory),
            )
    }

    pub(crate) fn input_focus(&mut self, target: &str, w: &mut Window, cx: &mut Cx) {
        self.activate_pane(target, w, cx);
        if let Some(r) = &self.race
            && r.comparing
            && let Some(i) = r.entries.iter().position(|id| id == target)
        {
            self.activate_entry(i, w, cx)
        }
    }
    fn comparison_input(
        &self,
        ch: &Chat,
        i: usize,
        current: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let c = self.colors;
        let task = self.board.task(&ch.id);
        let empty = ch.composer_empty(cx);
        let stop = active(task) && empty;
        let (glyph, action_name) = if stop {
            ("square", "chatStop")
        } else {
            self.send_control(ch, task, cx)
        };
        let id = ch.id.clone();
        let mut wrap = col()
            .px(entry_padding(w))
            .pb(px(16.))
            .pt(px(8.))
            .gap(px(6.))
            .flex_none();
        if current {
            if let Some(queue) = self.queue_view(ch, w, cx) {
                wrap = wrap.child(queue)
            }
            if self.has_completion() {
                wrap = wrap.child(self.completion_menu(cx))
            }
        }
        wrap = wrap
            .children(self.composer_references(ch, cx))
            .children(self.composer_files(ch, session::FileLayout::Compact, w, cx));
        let file_owner = ch.id.clone();
        wrap.child(
            row()
                .w_full()
                .min_h(px(46.))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |a, _, w, cx| a.activate_entry(i, w, cx)),
                )
                .p(px(6.))
                .gap(px(4.))
                .bg(c.card)
                .rounded(px(16.))
                .border_1()
                .border_color(if ch.input.focus_handle(cx).is_focused(w) {
                    c.focus()
                } else {
                    c.seam
                })
                .shadow_sm()
                .relative()
                .child(
                    action("attach", cx, move |a, w, cx| {
                        a.pick_chat_files(file_owner.clone(), None, w, cx)
                    })
                    .aria_label(tr("attachFiles"))
                    .size(px(32.))
                    .justify_center()
                    .child(icon("plus", 22., c.sub)),
                )
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .child(self.chat_textarea(ch, w, cx)),
                )
                .child(if current {
                    self.voice_control(voice::Target::Chat, Some(ch), cx)
                } else {
                    row().child(
                        tool("microphone", "mic", c, cx, move |a, w, cx| {
                            a.activate_entry(i, w, cx);
                            a.voice_press(voice::Target::Chat, None, w, cx)
                        })
                        .tool_label(tr("voiceInput"))
                        .size(px(32.)),
                    )
                })
                .when(
                    stop || !current || !self.voice.dictating(voice::Target::Chat),
                    |v| {
                        v.child(
                            action("send", cx, move |a, w, cx| {
                                a.activate_entry(i, w, cx);
                                if stop {
                                    a.task_action(&id, "interrupt", json!({}), w, cx)
                                } else {
                                    a.send_chat(w, cx)
                                }
                            })
                            .tool_label(tr(action_name))
                            .size(px(32.))
                            .rounded_full()
                            .justify_center()
                            .bg(if empty { c.selected } else { c.accent })
                            .child(session::send_icon(glyph, empty, c)),
                        )
                    },
                )
                .child(drop_surface(16., c, cx, move |a, files, w, cx| {
                    a.activate_entry(i, w, cx);
                    a.stage_files(files, cx)
                })),
        )
    }
    fn column(
        &self,
        r: &Comparison,
        round: &Round,
        i: usize,
        first_column: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Stateful<Div> {
        let c = self.colors;
        let group = &round.groups[i];
        let id = r.entries[i].clone();
        let pinned = r.pinned == Some(i);
        let current = r.index == i;
        let t = group.root;
        let elapsed = t["timing"].n("elapsed_ms");
        let mut pane = col()
            .id(("entry-column", i))
            .flex_1()
            .min_w_0()
            .h_full()
            .when(!first_column, |v| v.border_l_1().border_color(c.seam))
            .bg(c.card);
        let identity = describe(t);
        let (lead, worker) = identity.split_once(" → ").unwrap_or((&identity, ""));
        let head = row()
            .w_full()
            .px(entry_padding(w))
            .gap(px(8.))
            .h(px(58.))
            .flex_none()
            .bg(if current {
                c.card.blend(c.accent.opacity(0.03))
            } else if pinned {
                c.card.blend(c.info.opacity(0.05))
            } else {
                c.card
            })
            .border_b_1()
            .border_color(c.line)
            .when(current, |v| {
                v.shadow(vec![BoxShadow {
                    color: c.accent,
                    inset: true,
                    offset: point(px(0.), px(-2.)),
                    blur_radius: px(0.),
                    spread_radius: px(0.),
                }])
            })
            .child(badge(group, i, pinned, c))
            .child(icon(agent_icon(t["session"].s("agent")), 19., c.text))
            .child(
                col()
                    .flex_1()
                    .child(
                        model_label(lead.to_owned(), ty::BODY_TITLE, c.text)
                            .when(cfg!(target_os = "linux") && contains_han(lead), |v| {
                                v.relative().bottom(px(2.))
                            }),
                    )
                    .when(!worker.is_empty(), |v| {
                        v.child(
                            model_label(format!("→ {worker}"), ty::WORKER_DETAIL, c.sub)
                                .font_features(tabular_numbers())
                                .when(cfg!(target_os = "linux"), |v| v.relative().top(px(1.)))
                                .mt(px(2.))
                                .whitespace_normal()
                                .line_clamp(2),
                        )
                    }),
            )
            .when(elapsed > 0, |v| {
                v.child(label(duration(elapsed), ty::META, c.sub).font_features(tabular_numbers()))
            })
            .when(round.groups.len() > 2, |v| {
                v.child(
                    tool(
                        "pin",
                        "pin",
                        Colors {
                            sub: if pinned { c.info } else { c.text },
                            ..c
                        },
                        cx,
                        move |a, _, _| {
                            if let Some(r) = a.race.as_mut() {
                                r.pinned = (!pinned).then_some(i)
                            }
                        },
                    )
                    .size(px(32.))
                    .when(pinned, |p| p.bg(c.info.opacity(0.10)))
                    .tool_label(
                        tr(if pinned { "unpinEntry" } else { "pinEntry" })
                            .replace("{value}", &letter(i)),
                    ),
                )
            });
        pane = pane.child(head);
        let Some(ch) = self.entry(&id) else {
            return pane;
        };
        let width = f32::from(ch.list.viewport_bounds().size.width);
        let shared = t.s("fork_from").is_empty();
        let bottom = self.sync_message_tail(ch, false);
        let feed = list(
            ch.list.clone(),
            cx.processor(move |a, n: usize, w, cx| {
                let Some(ch) = a.entry(&id) else {
                    return div().into_any_element();
                };
                if let Some(m) = ch.transcript.rows.get(n) {
                    if n == 0 && shared && !ch.transcript.older && m.role == transcript::Role::User
                    {
                        return div().h(px(0.)).into_any_element();
                    }
                    a.chat_message(ch, m, n, width, w, cx)
                        .id(("message", m.event as usize))
                        .into_any_element()
                } else if let Some((index, request)) = n
                    .checked_sub(ch.transcript.rows.len())
                    .and_then(|ix| ch.requests.get(ix).map(|item| (ix, item)))
                {
                    if current {
                        a.request_row(index, request, width, w, cx)
                            .id(("request", index))
                            .into_any_element()
                    } else {
                        action("attention", cx, move |a, w, cx| {
                            a.race_choose(i, true, w, cx)
                        })
                        .p(px(16.))
                        .child(label(tr("boardNeedsYou"), ty::ITEM, c.attention))
                        .into_any_element()
                    }
                } else if let Some(m) = a.outbox.outgoing(&id).nth(n - bottom) {
                    a.chat_message(ch, m, n, width, w, cx)
                        .id(("outgoing", m.event as usize))
                        .into_any_element()
                } else {
                    div().into_any_element()
                }
            }),
        )
        .flex_1()
        .w_full();
        let mut foot = col()
            .w_full()
            .flex_none()
            .px(entry_padding(w))
            .gap(px(6.))
            .pt(px(8.));
        if group.attention().is_some_and(|t| t.s("id") != ch.id) {
            foot = foot.child(
                action("attention", cx, move |a, w, cx| {
                    a.race_choose(i, true, w, cx)
                })
                .h(px(32.))
                .gap(px(8.))
                .child(label(tr("boardNeedsYou"), ty::BODY, c.attention))
                .child(icon("chevron-right", 14., c.sub)),
            )
        }
        foot = foot
            .children(self.race_checks(round, i, true, cx))
            .children(self.race_choice(round, i, true, cx))
            .children(self.switch_notice(round, i, cx));
        let content = col()
            .flex_1()
            .min_h_0()
            .w_full()
            .relative()
            .child(feed)
            .on_children_prepainted(self.history_layout(ch, cx))
            .vertical_scrollbar(&ch.list);
        pane.child(
            col()
                .flex_1()
                .w_full()
                .min_h_0()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |a, _, w, cx| a.activate_entry(i, w, cx)),
                )
                .child(content),
        )
        .child(foot)
        .when(t.s("race_state") != "inactive", |v| {
            v.child(self.comparison_input(ch, i, current, w, cx))
        })
    }
    fn review_fork(&mut self, key: &str, origin: &str, w: &mut Window, cx: &mut Cx) {
        let Some(r) = self.race.as_mut() else { return };
        r.review_error.clear();
        r.reviewing = true;
        let target = origin.to_owned();
        let race = key.to_owned();
        let prompt = format!(
            "{}\n`cala race get {}` · `cala task read ID --last` · `cala task changes ID`",
            tr("forkReview"),
            native_id(key)
        );
        self.mutate_result(
            "POST",
            resource("tasks", origin, "reply"),
            json!({"prompt":prompt,"expected_idle":true}),
            w,
            cx,
            move |a, result, w, cx| {
                let Some(r) = a.race.as_mut().filter(|r| r.id == race) else {
                    return;
                };
                r.reviewing = false;
                match result {
                    Ok(_) => a.open_race_chat(&target, w, cx),
                    Err(error) => r.review_error = error.to_string(),
                }
            },
        );
    }
    pub(crate) fn race_view(&self, w: &mut Window, cx: &mut Cx) -> Stateful<Div> {
        let c = self.colors;
        let r = self.race.as_ref().unwrap();
        let round = r.round(&self.board).unwrap();
        let done = round.groups.iter().filter(|g| g.complete()).count();
        let mut pane = col()
            .id("race-session")
            .absolute()
            .inset_0()
            .occlude()
            .bg(c.surface)
            .overflow_hidden();
        let heading = title(self.board.topic(&r.topic));
        let mut header = row()
            .h(px(60.))
            .w_full()
            .flex_none()
            .px(px(20.))
            .pt(px(8.))
            .gap(px(12.))
            .child(
                tool("back", "x", c, cx, Self::back)
                    .tool_label(tr("close"))
                    .size(px(32.)),
            )
            .child(label(heading.to_string(), ty::TITLE, c.text).when(
                cfg!(target_os = "linux"),
                |v| {
                    v.font_weight(FontWeight::SEMIBOLD)
                        .relative()
                        .bottom(px(if contains_han(heading) { 2. } else { 0. }))
                },
            ))
            .child(label(
                format!("{done} / {}", round.groups.len()),
                ty::BODY,
                c.sub,
            ))
            .child(spacer());
        let fork = round.groups[0].root.s("fork_from");
        let origin = member(&owner(&r.topic), fork);
        let parent = self.board.task(&origin);
        if !fork.is_empty() && done > 1 && !parent.is_null() {
            let disabled = self.busy || parent.s("status") != "completed";
            let race = r.id.clone();
            let caption = tr(if r.reviewing {
                "loading"
            } else {
                "compareFork"
            });
            header = header.child(
                button("review", caption, false, c, cx, move |a, w, cx| {
                    if !disabled {
                        a.review_fork(&race, &origin, w, cx)
                    }
                })
                .when(disabled, |v| {
                    v.tab_stop(false).cursor_default().opacity(0.5)
                }),
            );
        }
        pane = pane.child(header.child(self.modes(r, cx)));
        if !r.review_error.is_empty() {
            pane = pane.child(
                div()
                    .px(px(24.))
                    .pb(px(8.))
                    .text_size(ty::CONTROL.size())
                    .text_color(c.red)
                    .child(r.review_error.clone()),
            );
        }
        if fork.is_empty() {
            let t = round.groups[r.index].root;
            let text = first(
                t.s("prompt_heading"),
                first(t.s("prompt").lines().next().unwrap_or(""), heading),
            );
            pane = pane.child(
                row()
                    .h(px(39.5))
                    .px(px(24.))
                    .pb(px(12.))
                    .gap(px(8.))
                    .flex_none()
                    .child(icon("message-square", 15., c.sub))
                    .child(
                        selectable_label("race-question", text.to_owned(), ty::BODY, c.sub)
                            .when(cfg!(target_os = "linux"), |v| v.relative().top(px(1.))),
                    ),
            )
        }
        let mut body = row()
            .items_start()
            .w_full()
            .min_h_0()
            .flex_1()
            .border_t_1()
            .border_color(c.seam);
        let entries = r.visible();
        if entries.len() < r.entries.len() {
            body = body.child(self.directory(r, &round, w, cx))
        }
        for (column, i) in entries.into_iter().enumerate() {
            body = body.child(self.column(r, &round, i, column == 0, w, cx))
        }
        pane.child(body)
    }
}
// GPUI snaps each text line before layout. Chromium keeps the fractional
// leading until paint. At 1x, alternating the font's line box moves its ink
// by a pixel, so distribute the difference in the row padding instead.
fn directory_leading(
    w: &Window,
    pos: usize,
    count: usize,
    rail: bool,
    worker: bool,
) -> (Pixels, Pixels, Pixels) {
    let title = f32::from(ty::WORKER_TITLE.leading());
    let subtitle = f32::from(ty::WORKER_DETAIL.leading());
    if cfg!(target_os = "linux") && w.scale_factor() == 1. && worker {
        // Browser layout units are 1/64 px. The narrow two-line rail is
        // aligned to the last visible entry, the single-line sheet to the first.
        let excess = |line: f32| line.round() - (line * 64.).floor() / 64.;
        let delta = excess(title) + excess(subtitle);
        let pad = if rail {
            row_leading(w, 2. * delta, count - pos - 1)
        } else {
            row_leading(w, delta, pos)
        };
        (px(title.round()), px(subtitle.round()), pad)
    } else {
        (
            row_leading(w, title, pos),
            row_leading(w, subtitle, pos),
            px(0.),
        )
    }
}

fn entry_padding(w: &Window) -> Pixels {
    px((f32::from(w.viewport_size().width) * 0.013).clamp(12., 22.))
}
pub(crate) fn describe(t: &Value) -> String {
    let lead = cards::agent_info(t);
    let worker = &t["worker_config"];
    if worker.s("agent").is_empty() {
        lead
    } else {
        format!("{lead} → {}", cards::config_info(worker, ""))
    }
}
pub(crate) fn badge(group: &Group, i: usize, pinned: bool, c: Colors) -> Div {
    let (glyph, _, tone) = group.style(c);
    row()
        .gap(px(8.))
        .flex_none()
        .child(icon(glyph, 14., tone))
        .child(
            row()
                .justify_center()
                .size(px(20.))
                .rounded(px(5.))
                .bg(if pinned { c.info } else { c.selected })
                .child(label(
                    letter(i),
                    ty::CONTROL_ACTION,
                    if pinned { c.ink } else { c.info },
                )),
        )
}

#[cfg(test)]
mod tests {
    use super::{Board, letter, visible};
    use serde_json::json;

    #[test]
    fn collapsed_preview_and_oldest_request_are_independent() {
        let board = Board::index(json!({"tasks":[
            {"id":"a","topic_id":"t","status":"failed","preview":{"event_id":12}},
            {"id":"b","topic_id":"t","status":"needs_input","attention":{"since":30}},
            {"id":"c","topic_id":"t","status":"running","preview":{"event_id":3}},
            {"id":"worker","topic_id":"t","orchestration_id":"c","status":"running","preview":{"event_id":7}},
            {"id":"review","topic_id":"t","orchestration_id":"c","status":"waiting_for_approval","attention":{"since":10}}
        ]}));
        let topic = json!({"id":"t","races":[{"id":"r","roots":["a","b","c"]}]});
        let round = board.round(&topic, &topic["races"][0]);
        assert_eq!(round.alert(), Some((2, board.task("review"))));
        assert_eq!(round.preview(None), Some((2, board.task("worker"))));
        assert_eq!(round.preview(Some(0)), Some((0, board.task("a"))));
    }

    #[test]
    fn before_first_output_the_first_running_entry_wins() {
        let board = Board::index(json!({"tasks":[
            {"id":"a","topic_id":"t","status":"queued"},
            {"id":"b","topic_id":"t","status":"running"},
            {"id":"c","topic_id":"t","status":"running"}
        ]}));
        let topic = json!({"id":"t","races":[{"id":"r","roots":["a","b","c"]}]});
        let round = board.round(&topic, &topic["races"][0]);
        assert_eq!(round.preview(None), Some((1, board.task("b"))));
        assert!(round.alert().is_none());
    }

    #[test]
    fn decided_round_keeps_the_latest_continuation_and_active_commanders() {
        let tasks = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"].map(|id| {
            json!({
                "id":id,"topic_id":"t","status":if id=="d" {"running"} else {"completed"}
            })
        });
        let board = Board::index(json!({"tasks":tasks}));
        let mut topic = json!({"id":"t","races":[
            {"id":"r1","roots":["a","b"],"decision":"a"},
            {"id":"r2","roots":["c","d"],"decision":"d"},
            {"id":"r3","roots":["e","f"],"decision":"f"},
            {"id":"r4","roots":["g","h"],"decision":"original"},
            {"id":"r5","kind":"worker","commander":"a","roots":["i","j"]}
        ]});
        let choices = |t: &serde_json::Value| {
            t["races"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| board.round(t, r).continuation)
                .collect::<Vec<_>>()
        };
        assert_eq!(choices(&topic), [Some(0), Some(1), Some(1), None, None]);
        let (visible, progress) = board.card_tasks(&topic);
        assert!(progress);
        assert_eq!(visible.len(), 5);
        topic["races"][4]["decision"] = json!("i");
        assert_eq!(choices(&topic), [None, Some(1), Some(1), None, None]);
        let (visible, progress) = board.card_tasks(&topic);
        assert!(progress);
        assert_eq!(
            visible
                .iter()
                .map(|t| t["id"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["d", "f"]
        );
    }
    #[test]
    fn worker_roots_stay_in_their_own_round_and_block_the_commander() {
        let board = Board::index(json!({"tasks":[
            {"id":"a","topic_id":"t","status":"completed"},
            {"id":"b","topic_id":"t","status":"completed"},
            {"id":"child","topic_id":"t","status":"completed","orchestration_id":"a"},
            {"id":"w1","topic_id":"t","status":"completed","orchestration_id":"a"},
            {"id":"w2","topic_id":"t","status":"completed","orchestration_id":"a"}
        ]}));
        let mut topic = json!({"id":"t","races":[
            {"id":"team","roots":["a","b"],"needs_decision":false},
            {"id":"workers","roots":["w1","w2"],"kind":"worker","commander":"a","automatic":true}
        ]});
        let team = board.round(&topic, &topic["races"][0]);
        assert!(team.pending && !team.needs_decision);
        assert_eq!(team.groups[0].others.len(), 1);
        assert!(!board.round(&topic, &topic["races"][1]).needs_decision);
        topic["races"][1]["decision"] = json!("w1");
        topic["races"][0]["needs_decision"] = json!(true);
        let team = board.round(&topic, &topic["races"][0]);
        assert!(!team.pending && team.needs_decision);
        assert_eq!(board.card_tasks(&topic).0.len(), 3);
    }
    #[test]
    fn pinned_and_active_are_distinct() {
        assert_eq!(visible(2, 0, 1, None), [0, 1]);
        assert_eq!(visible(3, 1, 0, None), [0, 1, 2]);
        assert_eq!(visible(3, 0, 2, Some(0)), [0, 2]);
        assert_eq!(visible(5, 3, 1, Some(1)), [1, 3]);
        assert_eq!(visible(20, 7, 18, None), [7, 18]);
        assert_eq!(visible(20, 18, 7, None), [7, 18]);
        assert_eq!(letter(25), "Z");
        assert_eq!(letter(26), "AA");
    }
}
