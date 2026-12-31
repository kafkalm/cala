use super::*;
mod drafts;
mod files;
pub(crate) use files::FileLayout;
use forms::native_id;

use std::time::Instant;
use transcript::{EventPage, Transcript};

/// Matches the content-box queries on .session-compose. The absolute
/// canvas covers the padding box, so discount 8 px on each side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ComposerWidth {
    Tiny,
    Narrow,
    Medium,
    Wide,
}
impl ComposerWidth {
    fn of(width: Pixels) -> Self {
        let content = width - px(16.);
        if content <= px(300.) {
            Self::Tiny
        } else if content <= px(420.) {
            Self::Narrow
        } else if content < px(600.) {
            Self::Medium
        } else {
            Self::Wide
        }
    }
}

/// The first page may start half way through a turn. Replaying that turn
/// replaces rows that the reader can still see. A splice preserves indices
/// after its range, but resets an anchor *inside* the range to its start.
pub(super) fn prepend_history(
    list: &ListState,
    history: &mut Transcript,
    prefix: usize,
    page: &EventPage,
) -> bool {
    let top = list.logical_scroll_top();
    let anchor = top
        .item_ix
        .checked_sub(prefix)
        .and_then(|ix| history.rows.get(ix))
        .map(|m| (m.event, m.source));
    let (removed, added, updated) = history.prepend_with_updates(page);
    if removed + added == 0 && updated.is_empty() {
        return false;
    }
    list.splice(prefix..prefix + removed, added);
    for i in updated {
        list.remeasure_items(prefix + i..prefix + i + 1);
    }
    if removed == 0 && added < history.rows.len() {
        list.remeasure_items(prefix + added..prefix + added + 1);
    }
    if top.item_ix < prefix + removed
        && !list.is_following_tail()
        && let Some((event, source)) = anchor
    {
        let replayed = &history.rows[..added];
        if let Some(ix) = replayed
            .iter()
            .position(|m| m.event == event)
            .or_else(|| replayed.iter().position(|m| m.contains(source)))
        {
            list.scroll_to(ListOffset {
                item_ix: prefix + ix,
                ..top
            });
        }
    }
    true
}

// Allow for a header plus four lines of text and spacing per row.
// The virtual list replaces each estimate when it lays out that message.
pub(super) fn message_height(prefs: &Preferences) -> Pixels {
    px(16.) + ty::chat(prefs.chat_size as f32).leading() * 4.
}

struct Slice {
    page: EventPage,
    next: Option<EventPage>,
    target: i64,
    offset: f32,
}
pub(super) fn history_route(id: &str, anchor: &str) -> String {
    routed(
        &owner(id),
        &format!("events?task_id={}&{anchor}", enc(&native_id(id))),
    )
}
impl Slice {
    fn centered(core: &Core, id: &str, target: i64, offset: f32) -> anyhow::Result<Self> {
        let page = EventPage::read(core, &history_route(id, &format!("before={}", target + 1)))?;
        if page.meta.n("next_cursor") != target {
            return Ok(Self {
                page: EventPage::read(core, &history_route(id, "tail=true&requests=true"))?,
                next: None,
                target: 0,
                offset: 0.,
            });
        }
        let next = EventPage::read(
            core,
            &history_route(id, &format!("after={target}&requests=true")),
        )?;
        Ok(Self {
            page,
            next: Some(next),
            target,
            offset,
        })
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Latest {
    Idle,
    Loading,
    Retry,
}
// Requests, the local outbox and the footer follow the transcript in this
// list. Replace slots only for structural edits. Streaming preserves GPUI's
// last size hint, focus handle and the scroll offset within the active row.
fn update_rows(list: &ListState, prefix: usize, before: usize, after: usize, changed: usize) {
    if after < before {
        // At turn completion tools may fold into the answer, moving later rows.
        list.splice(prefix + changed..prefix + before, after - changed);
        return;
    }
    if after > before {
        list.splice(prefix + before..prefix + before, after - before);
    }
    // Appending a row also removes the previous last row's bottom padding.
    let first = if after > before {
        changed.min(before.saturating_sub(1))
    } else {
        changed
    };
    if first < before {
        list.remeasure_items(prefix + first..prefix + before);
    }
}

pub struct Chat {
    pub pane: FocusHandle,
    pub config: configuration::Configuration,
    pub context: context_meter::State,
    pub parent: ancestry::Ancestry,
    pub id: String,
    pub full: bool,
    pub related: related::Related,
    pub side_share: f32,
    pub tools: tools::Tools,
    pub show_tools: bool,
    pub input: Entity<TextareaState>,
    pub paths: Entity<links::Paths>,
    pub list: ListState,
    pub(crate) parsing_row: std::rc::Rc<std::cell::Cell<bool>>,
    pub(super) messages: Entity<conversation::Messages>,
    pub(super) media: rich::MediaCache,
    pub transcript: Transcript,
    pub requests: Vec<requests::Request>,
    pub target_request: Option<String>,
    pub files: attachment::Selection,
    pub uploads: Vec<Value>,
    pub references: Vec<Value>,
    pub expanded_quotes: HashSet<(i64, usize)>,
    pub(super) forward_receipt: Option<forward::Receipt>,
    draft_save: Option<Task<()>>,
    _focus: Subscription,
    pub loading: bool,
    // A short-lived follow-up belongs to the visible session, so closing
    // that pane (or replacing it in a race) cancels its next read.
    follow_up: Option<Task<()>>,
    last_output: Option<Instant>,
    acknowledged: i64,
    pub paging: bool,
    pub earlier: Option<EventPage>,
    generation: u64,
    seeking: Option<i64>,
    pending: Option<Slice>,
    pub later: bool,
    pub later_error: Option<String>,
    pub(super) latest: Latest,

    pub expanded: HashSet<i64>,
    pub groups: HashSet<i64>,
    pub patches: HashSet<(i64, bool, usize)>,
    pub find: conversation::Find,
    pub predicting: String,
    pub suggestion: String,
    pub dismissed: bool,
    pub turn_index: usize,
    pub search: Entity<InputState>,
    pub side_input: Option<Entity<TextareaState>>,
    pub side_history: Vec<side::Turn>,
    pub side_ready: bool,
    pub side_error: String,
    pub side_scroll: ListState,
}
pub(crate) fn active(t: &Value) -> bool {
    matches!(
        t.s("status"),
        "running" | "starting" | "waiting_for_approval" | "needs_input"
    )
}
// Match the foreground burst and pause thresholds of SessionFrame.
// After a long pause the ordinary workspace timer takes over. An idle,
// completed conversation issues no event requests at all.
fn live_delay(quiet: Duration, backlog: bool) -> Option<Duration> {
    if backlog {
        Some(Duration::ZERO)
    } else if quiet < Duration::from_millis(600) {
        Some(Duration::from_millis(120))
    } else if quiet < Duration::from_millis(2500) {
        Some(Duration::from_millis(300))
    } else {
        None
    }
}
pub(super) fn send_icon(glyph: &str, empty: bool, c: Colors) -> AnyElement {
    if glyph == "square" {
        div()
            .size(px(11.))
            .rounded(px(2.))
            .bg(c.text)
            .into_any_element()
    } else {
        icon(
            glyph,
            if glyph == "arrow-up" { 20. } else { 18. },
            if empty { c.sub } else { c.ink },
        )
        .into_any_element()
    }
}

// Core's unread_event is the id of the completion itself. Another turn may
// have finished between a board refresh and loading the transcript.
fn visible_completion(event: i64, closed: Option<i64>, later: bool, gap: Pixels) -> bool {
    event > 0 && Some(event) == closed && !later && gap <= px(3.)
}

impl Chat {
    pub(crate) fn compact_operation(&self, task: &Value) -> Option<&str> {
        if active(task) {
            return None;
        }
        let panel = self.context.active_id();
        if self.later {
            panel
        } else {
            self.transcript.compact_id(panel)
        }
    }
    pub(super) fn can_load_earlier(&self) -> bool {
        self.transcript.older && !self.paging && self.earlier.is_none() && self.seeking.is_none()
    }
    pub(crate) fn away_from_latest(&self) -> bool {
        if self.later {
            return true;
        }
        let list = &self.list;
        let viewport = list.viewport_bounds();
        if list.is_following_tail() || list.item_count() == 0 || viewport.size.height <= px(0.) {
            return false;
        }
        list.bounds_for_item(list.item_count() - 1)
            .is_none_or(|last| last.bottom() - viewport.bottom() > px(48.))
    }

    pub(super) fn retry_read(&mut self, event: i64) {
        if self.acknowledged == event {
            self.acknowledged = 0;
        }
    }
    pub(super) fn awaiting_read(&self, task: &Value) -> bool {
        unread(task)
            && self.acknowledged != task.n("unread_event")
            && self.seeking.is_none()
            && self.pending.is_none()
    }
    fn can_acknowledge(&self, task: &Value) -> bool {
        let event = task.n("unread_event");
        if !self.awaiting_read(task) {
            return false;
        }
        let viewport = self.list.viewport_bounds();
        if viewport.size.height <= px(0.) {
            return false;
        }
        let Some(last) = self
            .list
            .item_count()
            .checked_sub(1)
            .and_then(|i| self.list.bounds_for_item(i))
        else {
            return false;
        };
        let closed = self.transcript.last_closed();
        visible_completion(event, closed, self.later, last.bottom() - viewport.bottom())
    }
    pub(super) fn receiving_output(&self) -> bool {
        self.last_output
            .is_some_and(|time| live_delay(time.elapsed(), false).is_some())
    }
    pub(super) fn needs_events(&self, task: &Value) -> bool {
        !self.loading
            && !self.later
            && self.follow_up.is_none()
            && (!self.transcript.ended
                || active(task)
                || task.n("completed_event") > self.transcript.last)
    }
    fn follow_live(&mut self, events: usize, w: &mut Window, cx: &mut Cx) {
        if self.transcript.ended {
            self.last_output = None;
            return;
        }
        if events > 0 {
            self.last_output = Some(Instant::now())
        }
        if !w.is_visible() {
            return;
        }
        let Some(delay) = self
            .last_output
            .and_then(|time| live_delay(time.elapsed(), events == 100))
        else {
            return;
        };
        let field = self.input.entity_id();
        self.follow_up = Some(cx.spawn_in(w, async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update_in(cx, move |a, w, cx| {
                let Some(chat) = a.chat_by_field(field) else {
                    return;
                };
                chat.follow_up = None;
                if !chat.loading && !chat.later && !chat.transcript.ended && w.is_visible() {
                    let id = chat.id.clone();
                    a.fetch_for(id, false, w, cx)
                }
            });
        }));
    }
}
// Move and clip the entire panel, including the fullscreen topic rail.
// The task belongs to the transition. Replacing the panel cancels a delayed
// close, even if the user reopens the same task before the exit finishes.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Transition {
    Open,
    Close,
    Resize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SessionFrame {
    pub clip: f32,
    pub right: f32,
}

impl Transition {
    fn duration(self) -> Duration {
        Duration::from_millis(match self {
            Self::Open => 250,
            Self::Close => 180,
            Self::Resize => 240,
        })
    }

    fn sample(self, from: SessionFrame, target: f32, t: f32) -> SessionFrame {
        match self {
            Self::Open => SessionFrame {
                clip: target,
                right: -target * (1. - t),
            },
            // Slide the actual visible shell, even halfway through a resize.
            Self::Close => SessionFrame {
                clip: from.clip,
                right: from.right - (from.clip + from.right) * t,
            },
            Self::Resize => SessionFrame {
                clip: from.clip + (target - from.clip) * t,
                right: from.right * (1. - t),
            },
        }
    }
}

pub(super) struct SessionMotion {
    started: Instant,
    kind: Transition,
    from: SessionFrame,
    last: std::cell::Cell<SessionFrame>,
    _finish: gpui::Task<()>,
}

impl SessionMotion {
    pub(super) fn closing(&self) -> bool {
        self.kind == Transition::Close
    }

    pub(super) fn width(&self) -> f32 {
        self.last.get().clip
    }

    pub(super) fn frame(&self, target: f32, w: &mut Window) -> SessionFrame {
        use gpui_base::animation::cubic_bezier;
        w.request_animation_frame();
        let elapsed = self.started.elapsed().as_secs_f32();
        let t = (elapsed / self.kind.duration().as_secs_f32()).min(1.);
        let eased = if self.closing() {
            cubic_bezier(0.4, 0., 0.8, 0.2)(t)
        } else {
            cubic_bezier(0.2, 0.8, 0.2, 1.)(t)
        };
        let frame = self.kind.sample(self.from, target, eased);
        self.last.set(frame);
        frame
    }
}

impl Cala {
    pub(super) fn session_width(&self, full: bool, w: &Window) -> f32 {
        let stage = self.stage_width(w);
        if full {
            stage
        } else {
            (f32::from(w.viewport_size().width) * 0.32)
                .round()
                .clamp(380., 500.)
                .min(stage)
        }
    }

    pub(super) fn resize_session(&mut self, w: &Window, cx: &mut Cx) {
        self.animate_session(Transition::Resize, w, cx);
    }

    pub(super) fn session_closing(&self) -> bool {
        self.session_motion
            .as_ref()
            .is_some_and(SessionMotion::closing)
    }

    pub(super) fn animate_session(&mut self, kind: Transition, w: &Window, cx: &mut Cx) {
        let Some(ch) = self.main_chat() else { return };
        // The pending close owns the panel until detach_chat replaces it.
        if self.session_closing() {
            return;
        }
        let from = self.session_motion.as_ref().map_or_else(
            || {
                let clip = self.session_width(ch.full, w) + self.session_rail_width();
                SessionFrame {
                    clip,
                    right: if kind == Transition::Open { -clip } else { 0. },
                }
            },
            |motion| motion.last.get(),
        );
        if cx.reduce_motion() || self.comparing() {
            self.session_motion = None;
            if kind == Transition::Close {
                self.close_chat(cx);
            }
            return;
        }
        let started = Instant::now();
        let delay = cx.background_executor().timer(kind.duration());
        let finish = cx.spawn(async move |weak, cx| {
            delay.await;
            let _ = weak.update(cx, |app, cx| {
                app.session_motion = None;
                if kind == Transition::Close {
                    app.close_chat(cx);
                } else {
                    cx.notify();
                }
            });
        });
        self.session_motion = Some(SessionMotion {
            started,
            from,
            last: std::cell::Cell::new(from),
            kind,
            _finish: finish,
        });
        cx.notify();
    }

    pub(crate) fn chat_by_field(&mut self, id: EntityId) -> Option<&mut Chat> {
        self.chat
            .as_mut()
            .filter(|ch| ch.input.entity_id() == id)
            .or_else(|| {
                self.split
                    .as_mut()
                    .map(|p| &mut p.held)
                    .filter(|ch| ch.input.entity_id() == id)
            })
            .or_else(|| {
                self.race
                    .as_mut()?
                    .held
                    .values_mut()
                    .find(|ch| ch.input.entity_id() == id)
            })
    }
    pub(crate) fn open_session(&mut self, id: &str, full: bool, w: &mut Window, cx: &mut Cx) {
        if id.is_empty() {
            return;
        }
        let entering = self.chat.is_none();
        if entering {
            self.session_origin = None;
        }
        self.detach_chat(cx);
        let topic = self.board.task(id).s("topic_id");
        self.parked_terminals
            .retain(|task, _| !topic.is_empty() && self.board.task(task).s("topic_id") == topic);
        self.dismiss(w, cx);
        if self.bot {
            self.dock_on_reveal()
        }
        self.change_page(Page::Board, w, cx);
        let ch = self.make_chat(id, full || self.bot, w, cx);
        ch.input.update(cx, |s, cx| s.focus(w, cx));
        self.chat = Some(ch);
        self.start_chat(id, w, cx);
        self.enter_race(id, w, cx);
        if entering {
            self.animate_session(Transition::Open, w, cx);
        }
    }
    pub(super) fn scrolled(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = self.chat.as_mut().filter(|ch| ch.id == id) else {
            return;
        };
        let top = ch.list.logical_scroll_top().item_ix;
        ch.find.align = None;
        ch.turn_index = ch
            .transcript
            .prompts
            .partition_point(|i| *i <= top.saturating_sub(ch.prefix()))
            .saturating_sub(1);
        if top < 8 && ch.prefix() > 1 {
            cx.defer_in(w, Self::older_parent)
        }
    }
    pub(crate) fn make_chat(&self, id: &str, full: bool, w: &mut Window, cx: &mut Cx) -> Chat {
        let draft = self.prefs.drafts.get(id).cloned().unwrap_or_default();
        let input = cx.new(|cx| {
            TextareaState::new(w, cx)
                .auto_grow(1, 11)
                .placeholder(tr("chatMessage"))
                .default_value(draft)
        });
        let target = id.to_owned();
        let focus = cx.on_focus(&input.focus_handle(cx), w, move |a, w, cx| {
            a.input_focus(&target, w, cx)
        });
        let target = id.to_owned();
        cx.subscribe_in(&input, w, move |a, s, event, w, cx| {
            if let InputEvent::Change = event {
                if a.comparing() {
                    a.input_focus(&target, w, cx)
                }
                if !a.chat.as_ref().is_some_and(|ch| ch.input == *s) {
                    return;
                }
                if let Some(pending) = a.prefs.unknown.get_mut(&target) {
                    pending.note_text(&s.read(cx).value());
                }
                a.composer_changed(w, cx);
                a.schedule_draft_save(w, cx);
                // Draft edits affect the composer and suggestions, not the board.
                // Notify the chat view directly, so the card lists stay cached.
                a.chat_layer.update(cx, |_, cx| cx.notify());
            }
        })
        .detach();
        let search = cx.new(|cx| InputState::new(w, cx).placeholder(tr("find")));
        cx.subscribe_in(&search, w, |a, field, event, w, cx| match event {
            InputEvent::Change if a.chat.as_ref().is_some_and(|ch| ch.search == *field) => {
                a.find_messages(field.read(cx).value().trim().into(), w, cx)
            }
            InputEvent::PressEnter { shift, .. } => a.next_hit(if *shift { -1 } else { 1 }, w, cx),
            _ => (),
        })
        .detach();
        let list = ListState::new(0, ListAlignment::Top, px(440.));
        list.set_follow_mode(FollowMode::Tail);
        let parsing_row = std::rc::Rc::new(std::cell::Cell::new(false));
        let parsing = parsing_row.clone();
        // GPUI checks readiness immediately after measuring each item.
        list.set_item_measurement_readiness(move |_, _| !parsing.replace(false));
        Chat {
            pane: cx.focus_handle(),
            config: Default::default(),
            context: Default::default(),
            parent: ancestry::Ancestry::new(self.board.task(id)),
            id: id.into(),
            full,
            tools: Default::default(),
            show_tools: false,
            input,
            paths: cx.new(|_| links::Paths::default()),
            search,
            messages: conversation::Messages::new(id, list.clone(), cx),
            media: Default::default(),
            list,
            parsing_row,
            transcript: Default::default(),
            requests: Vec::new(),
            related: Default::default(),
            side_share: 0.56,
            target_request: None,
            files: attachment::Selection::restore(
                self.prefs.draft_files.get(id).cloned().unwrap_or_default(),
                false,
            ),
            uploads: self
                .prefs
                .draft_uploads
                .get(id)
                .cloned()
                .unwrap_or_default(),
            references: self
                .prefs
                .draft_references
                .get(id)
                .cloned()
                .unwrap_or_default(),
            expanded_quotes: Default::default(),
            forward_receipt: None,
            draft_save: None,
            _focus: focus,
            loading: false,
            follow_up: None,
            last_output: None,
            acknowledged: 0,
            paging: false,
            earlier: None,
            pending: None,
            seeking: None,
            generation: 0,
            later: false,
            later_error: None,
            latest: Latest::Idle,

            expanded: Default::default(),
            groups: Default::default(),
            patches: Default::default(),
            find: Default::default(),
            predicting: String::new(),
            suggestion: String::new(),
            dismissed: false,
            turn_index: usize::MAX,
            side_input: None,
            side_history: Vec::new(),
            side_ready: false,
            side_error: String::new(),
            side_scroll: ListState::new(0, ListAlignment::Top, px(120.)),
        }
    }
    pub(crate) fn start_chat(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        self.restore_session(id, w, cx);
        self.poll_configuration(w, cx);
        let host = owner(id);
        if !host.is_empty() {
            self.load("session-agents", &routed(&host, "agents"), w, cx)
        }
        // New completions open at the latest reply, even if the last visit
        // left a reading position in an older page.
        if !unread(self.board.task(id))
            && self.outbox.outgoing(id).next().is_none()
            && let Some(&(event, offset)) = self.prefs.reading.get(id)
        {
            self.seek_history(event, offset, w, cx)
        } else {
            self.fetch_events(false, w, cx)
        }
        self.read_meter(true, w, cx)
    }
    pub(crate) fn close_chat(&mut self, cx: &mut Cx) {
        self.detach_chat(cx);
        // Leaving the topic also releases the shells of inactive siblings.
        self.parked_terminals.clear();
    }
    pub(crate) fn detach_chat(&mut self, cx: &mut Cx) {
        // A delayed file acknowledgement must not close a different session.
        self.pending_exit = None;
        self.session_motion = None;
        self.release_child(cx);
        self.completions.clear();
        self.voice.clear();
        self.save_session_state(cx);
        self.outbox.leave_transcript();
        self.drop_peers(cx);
        if let Some(chat) = self.chat.take() {
            self.retain_session_tools(chat, cx);
            for key in [
                "task-detail",
                "file",
                "history",
                "files",
                "patch",
                "session-agents",
                "race",
                "suggestions",
                "changes",
            ] {
                self.queries.remove(key);
            }
            cx.notify();
        }
    }
    // Core indexes events by (task, id). Read one page either side of a
    // search result, even if years of tool output separate it from the tail.
    pub(crate) fn seek_history(&mut self, event: i64, offset: f32, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = self.chat.as_mut() else { return };
        if ch.seeking == Some(event) {
            return;
        }
        ch.generation += 1;
        ch.follow_up = None;
        let generation = ch.generation;
        ch.earlier = None;
        ch.pending = None;
        ch.paging = false;
        ch.loading = true;
        ch.seeking = Some(event);
        ch.latest = Latest::Idle;
        let id = ch.id.clone();
        let field = ch.input.entity_id();
        self.job(
            w,
            cx,
            move |core| Slice::centered(&core, &id, event, offset),
            move |a, r, _, cx| {
                let Some(ch) = a
                    .chat_by_field(field)
                    .filter(|ch| ch.generation == generation)
                else {
                    return;
                };
                match r {
                    Ok(slice) => ch.pending = Some(slice),
                    Err(e) => {
                        ch.seeking = None;
                        ch.loading = false;
                        a.error = e.to_string();
                    }
                }
                cx.notify()
            },
        )
    }
    pub(crate) fn latest(&mut self, w: &mut Window, cx: &mut Cx) {
        if let Some(ch) = self.chat.as_ref() {
            self.jump_to_latest(ch.id.clone(), w, cx);
        }
    }

    pub(super) fn jump_to_latest(&mut self, id: String, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = self.chat_mut(&id) else { return };
        if ch.latest == Latest::Loading {
            return;
        }
        ch.follow_up = None;
        if ch.later || ch.seeking.is_some() {
            // Keep the reader’s current page until the tail actually arrives.
            // Generation also invalidates a forward read still in flight.
            ch.generation += 1;
            ch.pending = None;
            ch.seeking = None;
            ch.earlier = None;
            ch.paging = false;
            ch.latest = Latest::Loading;
            self.fetch_for(id, false, w, cx);
        } else {
            ch.list.scroll_to_end();
            ch.turn_index = usize::MAX;
            self.poll_session(w, cx);
        }
        cx.notify();
    }
    // A wheel event dispatched before the next paint still refers to the old list.
    // Apply a prepend in render so its indices and the handler always change together.
    pub(crate) fn present_history(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = self.chat.as_mut() else { return };
        if ch.apply_slice(&mut self.prefs, true, w, cx) {
            self.focus_hit(w, cx)
        }
        self.refresh_commands(w, cx);
    }
    pub(crate) fn previous(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.chat.as_ref().is_some_and(Chat::can_load_earlier) {
            self.fetch_events(true, w, cx)
        }
    }
    // Only the panes on screen can consume a completion. In particular,
    // preloading a contestant, restoring history or opening in the background
    // must leave the marker intact.
    pub(super) fn acknowledge_sessions(&mut self, w: &mut Window, cx: &mut Cx) {
        if !w.is_window_active()
            || !w.is_visible()
            || self.full_bot()
            || self.global_tools
            || self.session_closing()
        {
            return;
        }
        let ready = [self.main_chat(), self.child_chat()].map(|ch| {
            let ch = ch?;
            let task = self.board.task(&ch.id);
            ch.can_acknowledge(task)
                .then(|| (ch.id.clone(), task.n("unread_event")))
        });
        for (id, event) in ready.into_iter().flatten() {
            if let Some(ch) = self.chat_mut(&id) {
                ch.acknowledged = event;
                self.mark_read(Some(&id), w, cx)
            }
        }
    }
    pub(crate) fn poll_session(&mut self, w: &mut Window, cx: &mut Cx) {
        self.acknowledge_sessions(w, cx);
        self.poll_peers(w, cx);
        self.poll_pair(w, cx);
        self.poll_side(w, cx);
        let Some(chat) = self.chat.as_ref() else {
            return;
        };
        if chat.needs_events(self.board.task(&chat.id)) {
            self.fetch_events(false, w, cx)
        }
    }
    fn fetch_events(&mut self, older: bool, w: &mut Window, cx: &mut Cx) {
        if let Some(ch) = &self.chat {
            self.fetch_for(ch.id.clone(), older, w, cx)
        }
    }
    pub(crate) fn fetch_for(&mut self, id: String, older: bool, w: &mut Window, cx: &mut Cx) {
        let Some(chat) = self.chat_mut(&id) else {
            return;
        };
        let entity = chat.input.entity_id();
        let generation = chat.generation;
        let anchor = if older {
            chat.paging = true;
            format!("before={}", chat.transcript.first)
        } else {
            chat.follow_up = None;
            chat.later_error = None;
            chat.loading = true;
            if chat.transcript.last == 0 || chat.latest == Latest::Loading {
                "tail=true".into()
            } else {
                format!("after={}", chat.transcript.last)
            }
        };
        let uri = if older {
            history_route(&id, &anchor)
        } else {
            history_route(&id, &format!("{anchor}&requests=true"))
        };
        self.job(
            w,
            cx,
            move |core| EventPage::read(&core, &uri),
            move |a, result, w, cx| {
                let peer = a.chat.as_ref().is_some_and(|t| t.id != id);
                let target = if peer {
                    a.split
                        .as_mut()
                        .map(|p| &mut p.held)
                        .filter(|ch| ch.id == id)
                        .or_else(|| a.race.as_mut()?.held.get_mut(&id))
                } else {
                    a.chat.as_mut()
                };
                let Some(chat) =
                    target.filter(|t| t.input.entity_id() == entity && generation == t.generation)
                else {
                    return;
                };
                let jump = !older && chat.latest == Latest::Loading;
                if older {
                    chat.paging = false
                } else {
                    chat.loading = false
                }
                let page = match result {
                    Ok(page) => page,
                    Err(e) => {
                        if jump {
                            chat.latest = Latest::Retry;
                        } else if !older && chat.later {
                            chat.later_error = Some(e.to_string());
                        } else {
                            a.error = e.to_string();
                        }
                        cx.notify();
                        return;
                    }
                };
                if jump {
                    chat.latest = Latest::Idle;
                    chat.later = false;
                    chat.list.set_follow_mode(FollowMode::Tail);
                }
                if jump || page.meta.yes("reset") || page.meta.yes("rebased") {
                    chat.transcript = Transcript::default();
                    chat.requests.clear();
                    chat.parent.visible = 0;
                    chat.list.reset(0)
                }
                if older {
                    chat.earlier = Some(page);
                    cx.notify();
                    return;
                } else {
                    let initial = chat.transcript.last == 0;
                    let previous = chat.transcript.rows.len();
                    let pinned = chat.list.is_following_tail();
                    let last = chat.transcript.last;
                    let was_ended = chat.transcript.ended;
                    let paging_forward = chat.later;
                    let top = chat.list.logical_scroll_top();
                    let reading = top
                        .item_ix
                        .checked_sub(chat.prefix())
                        .and_then(|i| chat.transcript.rows.get(i))
                        .map(|row| row.event);
                    let changed = chat.transcript.apply(&page);
                    a.outbox.received_prompts(&id, &page, chat.transcript.last);
                    if !chat.later {
                        chat.follow_live(page.events.len(), w, cx);
                    }
                    if !initial && !chat.later && chat.tools.explorer.is_some() {
                        let mut edit = false;
                        let mut command = false;
                        let updated = &chat.transcript.rows[changed..];
                        for r in updated
                            .iter()
                            .flat_map(|r| std::iter::once(r).chain(&r.steps))
                            .filter(|r| r.source > last)
                        {
                            edit |= r.role == transcript::Role::Diff;
                            command |= !r.command.is_empty()
                                && r.status == "completed"
                                && !matches!(r.action.as_str(), "read" | "search")
                        }
                        if edit || command || was_ended != chat.transcript.ended {
                            chat.tools.changed(edit, cx)
                        }
                    }
                    if chat.later && page.events.len() < 100 {
                        chat.later = false;
                        let at = chat.list.logical_scroll_top();
                        chat.list.set_follow_mode(FollowMode::Tail);
                        chat.list.scroll_to(at);
                    } else if page.events.is_empty() && !initial {
                        chat.requests_changed(&page.meta, changed, &mut a.prefs, !peer, w, cx);
                        return;
                    }
                    let n = chat.transcript.rows.len();
                    if initial && previous == 0 && chat.prefix() == 0 {
                        chat.list
                            .reset_with_uniform_height(n, message_height(&a.prefs));
                    } else if changed < previous || n != previous {
                        update_rows(&chat.list, chat.prefix(), previous, n, changed);
                        // Folding tools can move a reply. Ordinary deltas keep
                        // their existing anchor without a second scroll request.
                        if !pinned
                            && top.item_ix >= changed + chat.prefix()
                            && let Some(event) = reading
                            && let Some(index) = chat.transcript.rows[changed..]
                                .iter()
                                .position(|row| row.owns_event(event))
                            && (n < previous || chat.prefix() + changed + index != top.item_ix)
                        {
                            chat.list.scroll_to(ListOffset {
                                item_ix: chat.prefix() + changed + index,
                                ..top
                            });
                        }
                        if paging_forward {
                            // Spliced rows start with zero height. Give this page
                            // the same estimate as a restored slice, or the next
                            // wheel event still sees the old end of the list.
                            chat.list
                                .clone()
                                .with_uniform_item_height(message_height(&a.prefs));
                        }
                    }
                    chat.requests_changed(&page.meta, changed, &mut a.prefs, !peer, w, cx);
                    if initial || pinned {
                        chat.list.scroll_to_end()
                    }
                    if !initial
                        && !chat.paging
                        && chat.earlier.is_none()
                        && (chat.transcript.ended || page.events.len() == 100)
                    {
                        let at = chat
                            .list
                            .logical_scroll_top()
                            .item_ix
                            .saturating_sub(chat.prefix());
                        let old = chat.transcript.prompts.len();
                        let removed = chat.transcript.shed_first(at.saturating_sub(24));
                        if removed > 0 {
                            chat.list.splice(chat.prefix()..chat.prefix() + removed, 0);
                            chat.turn_index = chat
                                .turn_index
                                .saturating_sub(old - chat.transcript.prompts.len());
                        }
                    }
                    if !initial {
                        let ended = chat.transcript.ended;
                        if !peer && (ended && !was_ended || page.changes_context()) {
                            a.read_meter(false, w, cx)
                        }
                        if ended {
                            a.poll_board(true, w, cx)
                        }
                    }
                }
                a.focus_hit(w, cx);
                a.predict(w, cx);
                cx.notify();
            },
        )
    }
    pub(crate) fn composer(&self, chat: &Chat, w: &mut Window, cx: &mut Cx) -> Div {
        let current = self.chat.as_ref().is_some_and(|ch| ch.id == chat.id);
        let c = self.colors;
        let id = chat.id.clone();
        let t = self.board.task(&id);
        let empty = chat.composer_empty(cx);
        let inset = if chat.full { 16. } else { 12. };
        let mut area = col()
            .px(px(inset))
            .pb(px(inset))
            .pt(px(inset - 4.))
            .gap(px(6.))
            .flex_none();
        if let Some(queue) = self.queue_view(chat, w, cx) {
            area = area.child(queue)
        }
        if current && self.has_completion() && self.panel.is_none() {
            area = area.child(self.completion_menu(cx))
        }
        let anchor = chat.config.bounds.clone();
        let layout = ComposerWidth::of(anchor.get().size.width);
        let wide = layout == ComposerWidth::Wide;
        let parent = cx.entity_id();
        let mut input = col()
            .id("compose-box")
            .when(current, |v| {
                v.drag_over::<crate::explorer::FileDrag>(move |v, _, _, _| v.border_color(c.info))
                    .on_drop(cx.listener(Self::drop_file_references))
            })
            .child(
                canvas(
                    move |bounds, w, _| {
                        let old = anchor.replace(bounds);
                        if ComposerWidth::of(old.size.width) != ComposerWidth::of(bounds.size.width)
                        {
                            w.on_next_frame(move |_, cx| cx.notify(parent))
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .relative()
            .min_h(px(102.))
            .bg(c.card)
            .border_1()
            .border_color(c.seam)
            .rounded(px(21.))
            .p(px(8.))
            .gap(px(6.))
            .shadow_md();
        input = input
            .children(self.composer_references(chat, cx))
            .children(self.composer_files(chat, FileLayout::Standard, w, cx))
            .child(self.chat_textarea(chat, w, cx))
            .when(current, |v| {
                v.children(self.voice_error(voice::Target::Chat))
            });
        if !chat.config.error.is_empty() {
            input = input.child(label(chat.config.error.clone(), ty::CONTROL, c.red))
        }
        let target = chat.id.clone();
        let file_owner = chat.id.clone();
        let mut controls = row()
            .gap(px(if wide { 8. } else { 4. }))
            .h(px(32.))
            .child(
                action("attach", cx, move |a, w, cx| {
                    a.pick_chat_files(file_owner.clone(), None, w, cx)
                })
                .tool_label(tr("attachFiles"))
                .size(px(32.))
                .justify_center()
                .flex_none()
                .relative()
                .rounded(px(7.))
                .hover(move |v| v.bg(c.selected))
                .child(icon("plus", 22., if wide { c.text } else { c.sub }))
                .when(wide, |v| {
                    v.child(divider(c).h(px(16.)).absolute().right(px(-4.)).top(px(8.)))
                }),
            )
            .child(self.config_control(chat, layout, cx))
            .child(spacer())
            .child(context_meter::meter(
                &chat.context,
                layout,
                c,
                current && self.panel == Some(Panel::Context),
                cx,
            ))
            .child(self.voice_control(voice::Target::Chat, Some(chat), cx));
        let compact = chat.compact_operation(t);
        if (active(t) || compact.is_some()) && empty {
            let stop = compact.map_or_else(
                || "interrupt".to_string(),
                |op| format!("interrupt?compact_id={}", enc(op)),
            );
            controls = controls.child(
                action("stop", cx, move |a, w, cx| {
                    a.task_action(&id, &stop, json!({}), w, cx)
                })
                .tool_label(tr("chatStop"))
                .size(px(32.))
                .justify_center()
                .rounded_full()
                .bg(c.selected)
                .hover(move |v| v.bg(c.seam))
                .child(send_icon("square", true, c)),
            )
        } else if !current || !self.voice.dictating(voice::Target::Chat) {
            let (glyph, action_name) = self.send_control(chat, t, cx);
            controls = controls.child(
                action("send", cx, Self::send_chat)
                    .tool_label(tr(action_name))
                    .size(px(32.))
                    .rounded_full()
                    .justify_center()
                    .bg(if empty { c.selected } else { c.accent })
                    .child(send_icon(glyph, empty, c)),
            )
        }
        area.child(
            input
                .child(controls)
                .child(drop_surface(21., c, cx, move |a, files, w, cx| {
                    a.activate_pane(&target, w, cx);
                    a.stage_files(files, cx)
                })),
        )
    }
}

impl Chat {
    pub(crate) fn apply_slice(
        &mut self,
        prefs: &mut Preferences,
        focus: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) -> bool {
        let ch = self;
        if let Some(slice) = ch.pending.take() {
            ch.loading = false;
            ch.seeking = None;
            ch.transcript = Transcript::default();
            ch.later_error = None;
            ch.transcript.apply(&slice.page);
            ch.later = false;
            if let Some(next) = &slice.next {
                ch.later = next.events.len() == 100;
                ch.transcript.apply(next);
            }
            ch.requests.clear();
            ch.parent.visible = 0;
            ch.list
                .reset_with_uniform_height(ch.transcript.rows.len(), message_height(prefs));
            ch.list.set_follow_mode(if ch.later {
                FollowMode::Normal
            } else {
                FollowMode::Tail
            });
            if let Some(i) = ch
                .transcript
                .rows
                .iter()
                .position(|m| m.contains(slice.target))
            {
                ch.list.scroll_to(ListOffset {
                    item_ix: i,
                    offset_in_item: px(slice.offset),
                });
                ch.turn_index = ch.transcript.turn_at(i);
            } else {
                ch.list.scroll_to_end()
            }
            ch.requests_changed(
                &slice.next.as_ref().unwrap_or(&slice.page).meta,
                0,
                prefs,
                focus,
                w,
                cx,
            );
            return true;
        }
        let Some(page) = ch.earlier.take() else {
            return false;
        };
        let was_first = ch.list.logical_scroll_top().item_ix == 0 && !ch.list.is_following_tail();
        let previous_gap = ch.message_top(0, false);
        if prepend_history(&ch.list, &mut ch.transcript, ch.parent.visible, &page) {
            ch.list
                .clone()
                .with_uniform_item_height(message_height(prefs));
            // At the page boundary the real predecessor can change the space
            // above a message. Anchor the message contents, not its padding.
            if was_first {
                let mut pos = ch.list.logical_scroll_top();
                pos.offset_in_item += px(ch.message_top(pos.item_ix, false) - previous_gap);
                ch.list.scroll_to(pos);
            }
            let at = ch
                .list
                .logical_scroll_top()
                .item_ix
                .saturating_sub(ch.prefix());
            ch.turn_index = ch.transcript.turn_at(at);
            if !ch.loading
                && (ch.later || ch.transcript.ended)
                && ch.requests.is_empty()
                && !ch.list.is_following_tail()
            {
                let height: f32 = ch.list.viewport_bounds().size.height.into();
                let keep = at + ((height / 22.).ceil() as usize + 8).max(32);
                let removed = ch.transcript.shed_last(keep);
                if removed > 0 {
                    let end = ch.prefix() + ch.transcript.rows.len();
                    ch.list.splice(end..end + removed, 0);
                    ch.later = true;
                    ch.list.set_follow_mode(FollowMode::Normal);
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{ComposerWidth, ComposerWidth::*, Duration, live_delay, px};
    #[test]
    fn closing_slides_the_last_painted_clip_without_completing_a_resize() {
        use super::{SessionFrame, Transition::*};
        for (width, target) in [(460., 1170.), (1170., 460.)] {
            let from = SessionFrame {
                clip: width,
                right: 0.,
            };
            let halfway = Resize.sample(from, target, 0.5);
            assert_eq!(Close.sample(halfway, target, 0.), halfway);
            let exiting = Close.sample(halfway, target, 0.5);
            assert_eq!(exiting.clip, halfway.clip);
            assert_eq!(exiting.right, -halfway.clip / 2.);
            let opened = Open.sample(from, width, 0.5);
            assert_eq!(Close.sample(opened, width, 0.), opened);
            assert_eq!(Resize.sample(opened, target, 0.), opened);
        }
    }

    #[test]
    fn streaming_keeps_the_reading_offset_and_the_surrounding_slots() {
        use gpui::{ListAlignment, ListOffset, ListState};
        // One history loader, two messages, one pending request and the footer.
        let list = ListState::new(5, ListAlignment::Top, px(200.));
        list.scroll_to(ListOffset {
            item_ix: 2,
            offset_in_item: px(137.),
        });
        for (before, after, changed) in [(2, 2, 1), (2, 3, 2), (3, 3, 1), (3, 2, 2)] {
            super::update_rows(&list, 1, before, after, changed);
            assert_eq!(list.item_count(), after + 3);
            assert_eq!(list.logical_scroll_top().item_ix, 2);
            assert_eq!(list.logical_scroll_top().offset_in_item, px(137.));
        }
    }

    #[test]
    fn only_the_visible_completion_clears_an_unread_event() {
        use super::visible_completion;
        assert!(visible_completion(8, Some(8), false, px(3.)));
        assert!(visible_completion(8, Some(8), false, px(-30.)));
        assert!(!visible_completion(8, None, false, px(0.)));
        assert!(!visible_completion(9, Some(8), false, px(0.)));
        assert!(!visible_completion(8, Some(8), true, px(0.)));
        assert!(!visible_completion(8, Some(8), false, px(3.5)));
    }
    #[test]
    fn composer_queries_use_content_width_when_resizing_panes() {
        for (width, expected) in [
            (300., Tiny),
            (301., Narrow),
            (420., Narrow),
            (421., Medium),
            (599., Medium),
            (600., Wide),
        ] {
            assert_eq!(ComposerWidth::of(px(width + 16.)), expected);
        }
    }
    #[test]
    fn live_reads_drain_full_pages_then_back_off_during_quiet_periods() {
        let ms = Duration::from_millis;
        assert_eq!(live_delay(ms(0), true), Some(Duration::ZERO));
        assert_eq!(live_delay(ms(599), false), Some(ms(120)));
        assert_eq!(live_delay(ms(600), false), Some(ms(300)));
        assert_eq!(live_delay(ms(2499), false), Some(ms(300)));
        assert_eq!(live_delay(ms(2500), false), None);
    }
}
