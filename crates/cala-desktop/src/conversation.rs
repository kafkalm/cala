//! Session reading, turn navigation and local focus handling.
use super::*;
use gpui_component::{
    label::Label,
    scroll::{ScrollableElement, ScrollbarHandle},
    text::{TextView, TextViewStyle},
};
use session::Chat;
use transcript::{Message, Role};

#[derive(IntoElement)]
struct Heading(String, Colors, bool);

struct TitleTip {
    bounds: Bounds<Pixels>,
    clipped: bool,
    open: bool,
    focus: FocusHandle,
    delay: Option<Task<()>>,
}

impl TitleTip {
    fn show(&mut self, open: bool, cx: &mut Context<Self>) {
        self.delay = None;
        if open != self.open {
            self.open = open;
            cx.notify();
        }
    }
    fn hover(&mut self, over: &bool, w: &mut Window, cx: &mut Context<Self>) {
        self.delay = None;
        if (self.focus.is_focused(w) && w.last_input_was_keyboard()) || *over == self.open {
            return;
        }
        let over = *over;
        let ms = if over { 240 } else { 120 };
        self.delay = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(ms))
                .await;
            let _ = this.update(cx, |s, cx| s.show(over, cx));
        }));
    }
}

impl RenderOnce for Heading {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self(name, c, full) = self;
        let style = if full {
            ty::EXPANDED_TITLE
        } else {
            ty::SESSION_TITLE
        };
        let state = w.use_keyed_state(
            format!("session-heading-{name}"),
            cx,
            |w, cx: &mut Context<TitleTip>| {
                let focus = cx.focus_handle().tab_stop(true);
                cx.on_focus(&focus, w, |s, w, cx| {
                    s.show(w.last_input_was_keyboard(), cx)
                })
                .detach();
                cx.on_blur(&focus, w, |s, _, cx| s.show(false, cx)).detach();
                TitleTip {
                    focus,
                    bounds: Bounds::default(),
                    clipped: false,
                    open: false,
                    delay: None,
                }
            },
        );
        let tip = state.read(cx);
        let (bounds, clipped, open, focus) = (tip.bounds, tip.clipped, tip.open, tip.focus.clone());
        let text = StyledText::new(name.clone());
        let layout = text.layout().clone();
        let measure = state.clone();
        let heading = div()
            .id("session-title")
            .role(gpui::Role::Label)
            .aria_label(name.clone())
            .min_w_0()
            .relative()
            .overflow_hidden()
            .whitespace_nowrap()
            .typography(style)
            .text_color(if c.dark { rgb(0xeeeef0).into() } else { c.text })
            .when(clipped, |s| {
                s.track_focus(&focus)
                    .on_hover(w.listener_for(&state, TitleTip::hover))
                    .on_key_down(w.listener_for(&state, |s, e: &KeyDownEvent, _, cx| {
                        if e.keystroke.key == "escape" && s.open {
                            s.show(false, cx);
                            cx.stop_propagation()
                        }
                    }))
            })
            .child(
                div()
                    .when(han_label(&name), |s| {
                        s.font_family(cjk_family()).relative().top(han_baseline(
                            w,
                            style.size().into(),
                            style.leading().into(),
                        ))
                    })
                    .child(text),
            )
            .child(
                canvas(
                    move |rect, w, cx| {
                        let overflow = layout.line_layout_for_index(0).is_some_and(|line| {
                            line.unwrapped_layout.width > rect.size.width + px(0.5)
                        });
                        if bounds != rect || overflow != clipped {
                            measure.update(cx, |s, cx| {
                                s.bounds = rect;
                                s.clipped = overflow;
                                if !overflow {
                                    s.show(false, cx);
                                }
                            });
                            if overflow != clipped || open {
                                w.request_animation_frame();
                            }
                        }
                        overflow
                    },
                    move |rect, overflow, w, _| {
                        if !overflow {
                            return;
                        }
                        let width = px(28.8).min(rect.size.width);
                        let gradient = linear_gradient(
                            90.,
                            linear_color_stop(c.surface.opacity(0.), 0.),
                            linear_color_stop(c.surface, 1.),
                        );
                        let area = Bounds::new(
                            point(rect.right() - width, rect.top()),
                            size(width, rect.size.height),
                        );
                        w.paint_quad(fill(area, gradient));
                    },
                )
                .absolute()
                .inset_0(),
            );
        if !open || !clipped {
            return heading;
        }
        let body = div()
            .id("session-tip")
            .role(gpui::Role::Label)
            .aria_label(name.clone())
            .on_hover(w.listener_for(&state, TitleTip::hover))
            .max_w(px(360.).min(w.viewport_size().width - px(24.)))
            .max_h(w.viewport_size().height - px(24.))
            .overflow_y_scroll()
            .px(px(12.))
            .py(px(8.))
            .border_1()
            .border_color(c.seam)
            .rounded(px(9.))
            .shadow_lg()
            .bg(c.card)
            .typography(ty::DESCRIPTION)
            .text_color(c.text)
            .whitespace_normal()
            .child(
                div()
                    .when(han_label(&name), |s| {
                        s.font_family(cjk_family())
                            .relative()
                            .top(han_baseline(w, 13., 20.15) + px(0.5))
                    })
                    .child(name),
            );
        let layer = gpui_base::Positioner::side(bounds)
            .placement(gpui_base::Placement::Bottom)
            .align(gpui_base::Align::Start)
            .offset(px(7.))
            .margin(px(12.))
            .occlude()
            .child(body);
        heading.child(
            deferred(layer).with_priority(gpui_base::layer_priority(gpui_base::POPUP_PRIORITY)),
        )
    }
}

pub(super) use ty::AUTHOR_HEIGHT;
pub(super) fn agent_line(agent: &str, turn: usize, c: Colors, w: &Window) -> Div {
    // CSS advances by 17.6 px. Rounding each author's height independently
    // moves the conversation by a full line after enough turns.
    row()
        .h(row_leading(w, AUTHOR_HEIGHT, turn))
        .mb(px(8.))
        .gap(px(8.))
        .child(agent_mark(agent, 16., Colors { text: c.sub, ..c }))
        .child(label(agent_name(agent).to_owned(), ty::CHAT_AUTHOR, c.sub))
}
pub(super) fn message_actions(m: &Message, c: Colors, w: &mut Window, cx: &mut App) -> Div {
    action_strip(m, c, false, w, cx)
        .0
        .child(label(m.time.clone(), ty::META, c.sub))
}
fn action_strip(
    m: &Message,
    c: Colors,
    receipt: bool,
    w: &mut Window,
    cx: &mut App,
) -> (Div, bool) {
    let question = m.role == Role::User;
    let mut copied = false;
    let strip = row()
        .h(px(28.))
        .gap(px(4.))
        .when(!question, |v| {
            v.ml(px(-4.)).mb(px(-4.)).mt(px(if m.text.is_empty() {
                0.
            } else if ends_with_code(&m.text) {
                12.
            } else {
                4.
            }))
        })
        .when(!m.text.is_empty(), |v| {
            let status = w.use_keyed_state(("copy-feedback", m.event as usize), cx, |_, _| 0u64);
            copied = *status.read(cx) != 0;
            v.child(copy_control(
                status,
                receipt,
                if question {
                    CopyKind::Question
                } else {
                    CopyKind::Answer
                },
                m.copy_text(w, cx),
                c,
                cx,
            ))
        });
    (strip, copied)
}

impl Cala {
    fn chat_actions(&self, ch: &Chat, m: &Message, i: usize, w: &mut Window, cx: &mut Cx) -> Div {
        let c = self.colors;
        let parent = i < ch.prefix();
        let event = m.event;
        let receipt = ch
            .message_receipt(m)
            .and_then(|key| self.forward_receipt(&ch.id, key, w, cx));
        let (mut strip, copied) = action_strip(m, c, receipt.is_some(), w, cx);
        if !parent && let Some(completion) = m.completion_event() {
            let task = self.board.task(&ch.id);
            let topic = task.s("topic_id");
            if !topic.is_empty()
                && task.s("race_state") != "inactive"
                && self.board.topic(topic)["device"].s("state") != "offline"
            {
                let id = ch.id.clone();
                let topic = topic.to_owned();
                strip = strip.child(
                    tool_sized("fork-turn", "git-fork", 17., c, cx, move |a, w, cx| {
                        let Some(answer) = a
                            .entry(&id)
                            .and_then(|ch| ch.history_from(i))
                            .and_then(|rows| rows.first())
                            .filter(|m| m.completion_event() == Some(completion))
                        else {
                            return;
                        };
                        let preview = answer.answer_preview().into_owned();
                        a.fork_turn(&topic, &id, completion, preview, w, cx);
                    })
                    .tool_label(tr("forkSession")),
                );
            }
        }
        if !m.text.trim().is_empty() || !m.references.is_empty() {
            let id = ch.id.clone();
            let user = m.role == Role::User;
            strip = strip.child(
                tool_sized(
                    "message-forward",
                    "forward",
                    if user { 14. } else { 17. },
                    c,
                    cx,
                    move |a, w, cx| a.forward_message(&id, i, event, None, w, cx),
                )
                .tool_label(tr("forward"))
                .when(user && !copied && receipt.is_none(), question_hover),
            );
        }
        strip
            .children(receipt)
            .child(label(m.time.clone(), ty::TIMESTAMP, c.sub))
    }
}
fn question_hover(v: Stateful<Div>) -> Stateful<Div> {
    v.invisible()
        .focus(|s| s.visible())
        .group_hover("chat-question", |s| s.visible())
}
pub(super) fn question_row(
    m: &Message,
    bubble: Div,
    files: bool,
    c: Colors,
    w: &mut Window,
    cx: &mut App,
) -> Div {
    question_with_actions(m, bubble, files, message_actions(m, c, w, cx))
}
fn question_with_actions(m: &Message, bubble: Div, files: bool, actions: Div) -> Div {
    col()
        .group("chat-question")
        .max_w(relative(0.94))
        .items_end()
        .when(
            !m.text.is_empty() || !m.references.is_empty() || files,
            |v| v.child(bubble),
        )
        .child(actions)
}
// Label otherwise applies a fixed 1.25rem line box, even inside chat
// text. Give selectable text the same leading as its Markdown sibling.
#[track_caller]
pub(super) fn question_label(
    text: impl Into<SharedString>,
    size: f32,
    c: Colors,
    w: &Window,
) -> Label {
    let text = text.into();
    let han = han_label(&text);
    Label::new(text)
        .selectable(true)
        .typography(ty::chat(size))
        .when(han, |v| {
            v.font_family(cjk_family()).relative().top(han_baseline(
                w,
                size,
                ty::chat(size).leading().into(),
            ))
        })
        .text_color(c.text)
}
fn ends_with_code(text: &str) -> bool {
    let mut lines = text.trim_end().lines().rev();
    let Some(last) = lines.next() else {
        return false;
    };
    let Some(mark) = last
        .trim()
        .chars()
        .next()
        .filter(|c| matches!(c, '~' | '\u{60}'))
    else {
        return false;
    };
    let last = last.trim();
    if last.len() < 3 || !last.chars().all(|c| c == mark) {
        return false;
    }
    let Some(lang) = lines.find_map(|l| {
        let line = l.trim_start();
        let body = line.trim_start_matches(mark);
        (line.len() - body.len() >= 3).then(|| {
            body.split_whitespace()
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase()
        })
    }) else {
        return false;
    };
    !matches!(lang.as_str(), "md" | "markdown" | "mermaid" | "visualize")
}
#[derive(Default)]
pub struct Find {
    pub open: bool,
    pub(super) term: String,
    results: Vec<(i64, usize)>,
    current: usize,
    count: usize,
    pending: bool,
    jump: Option<i64>,
    pub(super) align: Option<i64>,
    revision: u64,
    target: Option<i64>,
}
impl Find {
    pub(super) fn local_hit(&self) -> usize {
        let mut at = self.current;
        for (_, n) in &self.results {
            if at < *n {
                return at;
            }
            at -= *n
        }
        0
    }
    pub fn hit(&self) -> Option<i64> {
        if !self.open {
            return self.target;
        }
        let mut at = self.current;
        for (event, n) in &self.results {
            if at < *n {
                return Some(*event);
            }
            at -= *n
        }
        None
    }
}
impl Chat {
    fn turn_answer(&self, event: i64) -> Option<String> {
        let rows = &self.transcript.rows;
        let prompts = &self.transcript.prompts;
        let turn = prompts
            .iter()
            .position(|&index| rows[index].event == event)?;
        let end = prompts.get(turn + 1).copied().unwrap_or(rows.len());
        rows[prompts[turn] + 1..end]
            .iter()
            .rev()
            .find(|m| m.role == Role::Agent && !m.text.trim().is_empty())
            .map(|m| m.answer_preview().chars().take(180).collect())
    }
    fn previous_message(&self, i: usize) -> Option<&Message> {
        i.checked_sub(self.prefix())
            .and_then(|end| self.transcript.rows.get(..end))
            .and_then(|rows| rows.iter().rev().find(|m| !self.live_receipt(m)))
    }
    // After the virtual row mounts, position the matching *text* a third
    // down the reading area, as SessionFrame does. Never pin it on re-paint.
    pub(super) fn align_hit(
        &self,
        field: &Entity<gpui_base::TextViewState>,
        at: usize,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(event) = self.find.align else { return };
        let id = self.input.entity_id();
        // Chromium's inline mark follows the glyph box, while GPUI
        // exposes the full line. Exclude the extra leading from its top.
        let ordinal = self.find.current;
        let field = field.clone();
        cx.defer_in(w, move |a, _, cx| {
            let size = px(a.prefs.chat_size as f32);
            let Some(ch) = a
                .chat_by_field(id)
                .filter(|ch| ch.find.align == Some(event) && ch.find.current == ordinal)
            else {
                return;
            };
            let Some(hit) = field
                .read(cx)
                .bounds_for_source_offset(at, gpui_base::text::CaretAffinity::Downstream)
            else {
                return;
            };
            let rect = ch.list.viewport_bounds();
            if rect.size.height <= px(0.) {
                return;
            }
            ch.find.align = None;
            ch.list
                .scroll_by(hit.center().y - size * 0.625 - rect.top() - rect.size.height / 3.);
            cx.notify()
        });
    }
    pub(super) fn message_top(&self, i: usize, comparing: bool) -> f32 {
        // A window into older history has no start-of-chat margin. Reserve
        // the minimum gap until the preceding message is known.
        if i == 0 && self.transcript.older {
            return 2.;
        }
        let gap = if self.full { 24. } else { 20. };
        let prev = self.previous_message(i);
        if let Some(index) = i.checked_sub(self.prefix())
            && self
                .transcript
                .rows
                .get(index)
                .is_some_and(|row| row.role == Role::Image)
        {
            return if prev.is_some_and(|m| m.role == Role::User) {
                2.
            } else {
                gap
            };
        }
        if i == self.prefix() && i != 0 {
            24.
        } else if i == 0 || i == 1 && comparing && self.transcript.prompts.first() == Some(&0) {
            gap
        } else if prev.is_some_and(|p| {
            matches!(
                p.role,
                Role::User | Role::Children | Role::Subagents | Role::Image
            )
        }) {
            2.
        } else {
            24.
        }
    }
}
impl Cala {
    pub(crate) fn predict(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = self.chat.as_mut() else { return };
        let t = self.board.task(&ch.id);
        let turn = ch.transcript.prediction_turn.clone();
        if ch.predicting == turn {
            return;
        }
        if !turn.is_empty() && t.s("status") != "completed" {
            return;
        }
        ch.predicting = turn.clone();
        ch.suggestion.clear();
        ch.dismissed = false;
        if turn.is_empty()
            || t["session"].s("agent") != "codex"
            || !t.s("race_state").is_empty()
            || !t.s("orchestration_id").is_empty()
        {
            return;
        }
        let id = ch.input.entity_id();
        let route = resource("tasks", &ch.id, "session/prediction");
        let payload = json!({"turn":turn});
        self.job(
            w,
            cx,
            move |api| api.request("POST", &route, payload),
            move |a, r, _, cx| {
                if let Some(ch) = a.chat_by_field(id).filter(|c| c.predicting == turn)
                    && let Ok(result) = r
                {
                    ch.suggestion = result.s("text").to_owned();
                    if !ch.suggestion.is_empty() && !ch.dismissed {
                        cx.notify();
                    }
                }
            },
        )
    }
    pub(crate) fn open_match(&mut self, event: i64, term: &str, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = self.chat.as_mut() else { return };
        // Go To already identified the exact event. Keep it highlighted
        // without a second search or an in-session toolbar until Cmd/Ctrl+F.
        ch.find = Find {
            term: term.to_owned(),
            target: Some(event),
            jump: Some(event),
            revision: ch.find.revision + 1,
            ..Default::default()
        };
        ch.search
            .update(cx, |s, cx| s.set_value(term.to_owned(), w, cx));
        self.seek_history(event, 0., w, cx)
    }
    pub(crate) fn toggle_find(&mut self, open: bool, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = self.chat.as_mut() else { return };
        ch.find.open = open;
        if open {
            ch.search.update(cx, |s, cx| {
                s.focus(w, cx);
                s.select_all(w, cx)
            });
            let term = ch.search.read(cx).value().trim().to_string();
            self.find_messages(term, w, cx)
        } else {
            ch.find.jump = None;
            ch.find.align = None;
            ch.find.pending = false;
            ch.input.update(cx, |s, cx| s.focus(w, cx));
        }
        cx.notify()
    }
    pub(crate) fn find_messages(&mut self, term: String, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = self.chat.as_mut() else { return };
        if !ch.find.open || (ch.find.pending && ch.find.term == term) {
            return;
        }
        let revision = ch.find.revision + 1;
        let entity = ch.search.entity_id();
        let route = resource(
            "tasks",
            &ch.id,
            &format!("session/history?q={}", enc(&term)),
        );
        ch.find = Find {
            open: true,
            pending: !term.is_empty(),
            revision,
            term,
            ..Default::default()
        };
        cx.notify();
        if !ch.find.pending {
            return;
        }
        cx.spawn_in(w, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(120))
                .await;
            let _ = this.update_in(cx, |a, w, cx| {
                if !a.chat.as_ref().is_some_and(|ch| {
                    ch.find.revision == revision && ch.find.open && ch.search.entity_id() == entity
                }) {
                    return;
                }
                a.job(
                    w,
                    cx,
                    move |core| core.get(&route),
                    move |a, r, w, cx| {
                        let Some(ch) = a.chat.as_mut().filter(|ch| {
                            ch.find.revision == revision
                                && ch.find.open
                                && ch.search.entity_id() == entity
                        }) else {
                            return;
                        };
                        ch.find.pending = false;
                        match r {
                            Ok(v) => {
                                ch.find.results = v["matches"]
                                    .items()
                                    .iter()
                                    .map(|m| (m.n("event"), m.n("count") as usize))
                                    .collect();
                                ch.find.count = ch.find.results.iter().map(|(_, n)| n).sum();
                                a.next_hit(0, w, cx)
                            }
                            Err(e) => a.error = e.to_string(),
                        }
                        cx.notify()
                    },
                )
            });
        })
        .detach();
    }
    pub(crate) fn next_hit(&mut self, step: i32, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = self.chat.as_mut() else { return };
        if ch.find.count == 0 {
            return;
        }
        ch.find.current = (ch.find.current as i32 + step).rem_euclid(ch.find.count as i32) as usize;
        ch.find.jump = ch.find.hit();
        self.focus_hit(w, cx);
        cx.notify()
    }
    pub(crate) fn focus_hit(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = self.chat.as_mut() else { return };
        let Some(event) = ch.find.jump else { return };
        if let Some(i) = ch.transcript.rows.iter().position(|r| r.contains(event)) {
            let m = &ch.transcript.rows[i];
            let i = if m.activity() {
                let start = ch.transcript.group_start(i);
                ch.groups.insert(ch.transcript.rows[start].event);
                ch.expanded.insert(m.event);
                start
            } else {
                if !m.owns_event(event) {
                    ch.expanded.insert(m.event);
                    if let Some(step) = m.steps.iter().find(|step| step.contains(event)) {
                        ch.expanded.insert(step.event);
                    }
                }
                i
            };
            ch.list
                .remeasure_items(i + ch.prefix()..i + ch.prefix() + 1);
            ch.find.jump = None;
            ch.find.align = Some(event);
            ch.list.pause_following_tail();
            ch.list.scroll_to(ListOffset {
                item_ix: i + ch.prefix(),
                offset_in_item: px(0.),
            });
            ch.turn_index = ch.transcript.turn_at(i);
        } else if ch.find.term.is_empty() && !ch.transcript.needs_earlier_for(event) {
            // A reference already requested a centered page. Only an unfinished
            // leading turn can gain a missing message by reading backwards.
            ch.find.jump = None;
        } else if (ch.transcript.older && event < ch.transcript.first)
            || (ch.later && event > ch.transcript.last)
        {
            self.seek_history(event, 0., w, cx)
        } else if ch.transcript.older && event >= ch.transcript.first && event <= ch.transcript.last
        {
            self.previous(w, cx)
        } else {
            ch.find.jump = None
        }
    }
    fn find_bar(&self, ch: &Chat, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let f = &ch.find;
        let info = if f.pending {
            "…".into()
        } else if f.term.is_empty() {
            String::new()
        } else {
            format!("{}/{}", (f.current + 1).min(f.count), f.count)
        };
        find_controls(
            &ch.search,
            "find",
            (info, f.count),
            c,
            w,
            cx,
            |a, step, w, cx| {
                if step == 0 {
                    a.toggle_find(false, w, cx)
                } else {
                    a.next_hit(step, w, cx)
                }
            },
        )
        .mx(px(16.))
        .mt(px(4.))
        .mb(px(8.))
    }
    fn turn_nav(&self, ch: &Chat, w: &mut Window, cx: &mut Cx) -> Div {
        let c = self.colors;
        let count = ch.transcript.prompts.len();
        let active = if ch.list.is_following_tail() {
            count - 1
        } else {
            ch.turn_index.min(count - 1)
        };
        let room = (f32::from(ch.list.viewport_bounds().size.height) * 0.76 - 8.).max(24.);
        let step = (room / count as f32).clamp(9., 12.);
        let chat_key = ch.id.clone();
        let state = w.use_keyed_state(
            SharedString::from(format!("turn-rail-{chat_key}")),
            cx,
            |_, _| (UniformListScrollHandle::new(), std::cell::Cell::new(None)),
        );
        let (scroll, index) = state.read(cx);
        let position = Some((count, active, room as u32));
        if index.replace(position) != position {
            scroll.scroll_to_item(active, ScrollStrategy::Center)
        }
        let nav = uniform_list(
            "turns",
            count,
            cx.processor(move |a, range: std::ops::Range<usize>, _, cx| {
                let Some(ch) = a.entry(&chat_key) else {
                    return vec![];
                };
                let rows = &ch.transcript.rows;
                let starts = &ch.transcript.prompts;
                range
                    .filter_map(|i| {
                        let target = *starts.get(i)?;
                        let msg = &rows[target];
                        let question = if msg.text.trim().is_empty() {
                            msg.references
                                .first()
                                .map(|r| r.s("text").chars().take(160).collect())
                                .unwrap_or_else(|| msg.attachments.join(", "))
                        } else {
                            msg.text.chars().take(160).collect()
                        };
                        // Scrolling rebuilds the visible ticks. Read the answer
                        // only when the user actually hovers one of them.
                        let owner = cx.weak_entity();
                        let event = msg.event;
                        let chat_id = ch.id.clone();
                        Some(
                            action(("turn", i), cx, move |a, w, cx| {
                                let Some(ch) = a.chat.as_mut() else { return };
                                ch.list.pause_following_tail();
                                ch.list.scroll_to(ListOffset {
                                    item_ix: target + ch.prefix(),
                                    offset_in_item: px(0.),
                                });
                                ch.turn_index = i;
                                if i < 4 {
                                    a.previous(w, cx)
                                }
                            })
                            .aria_label(question.clone())
                            .group("turn")
                            .justify_end()
                            .pr(px(4.))
                            .w_full()
                            .h(px(step))
                            .rounded_sm()
                            .tooltip(move |_, cx| {
                                let question = question.clone();
                                let answer = owner
                                    .upgrade()
                                    .and_then(|owner| {
                                        owner.read(cx).entry(&chat_id)?.turn_answer(event)
                                    })
                                    .unwrap_or_default();
                                cx.new(move |_| TurnPreview {
                                    question,
                                    answer,
                                    colors: c,
                                })
                                .into()
                            })
                            .child(
                                div()
                                    .rounded_full()
                                    .w(px(if i == active { 17. } else { 11. }))
                                    .h(px(2.))
                                    .bg(c.text.opacity(if i == active { 0.95 } else { 0.43 }))
                                    .group_hover("turn", move |s| s.w(px(20.)).bg(c.text)),
                            ),
                        )
                    })
                    .collect()
            }),
        )
        .w(px(26.))
        .h(px((step * count as f32).min(room)))
        .track_scroll(scroll);
        col()
            .absolute()
            .right(px(4.))
            .top_0()
            .bottom_0()
            .justify_center()
            .child(nav)
    }
    fn session_meta(&self, ch: &Chat, cx: &Cx) -> Div {
        let c = self.colors;
        let task = self.board.task(&ch.id);
        let topic = self.board.topic(task.s("topic_id"));
        let (_, _, base) = cards::task_style(task, c);
        let restoring = !session::active(task) && self.outbox.show_restore(&ch.id);
        let (status_text, tone) = if restoring {
            (tr("restoringSession"), c.work)
        } else {
            match status(task) {
                "queued" => (tr("chatReady"), c.sub),
                "completed" => (
                    tr(match task.s("status") {
                        "failed" => "taskFailed",
                        "interrupted" => "interrupted",
                        _ => "sessionCompleted",
                    }),
                    base,
                ),
                "needs_input" if task["attention"].s("kind") == "unknown" => {
                    (tr("pendingVerification"), c.attention)
                }
                "failed" | "interrupted" | "waiting_for_approval" | "needs_input" => {
                    (tr("boardNeedsYou"), c.attention)
                }
                _ => (tr("boardWorking"), c.work),
            }
        };
        let glyph = if restoring {
            "loader-circle"
        } else {
            "session-working"
        };
        let dot = !restoring && !matches!(status(task), "running" | "starting");
        let pill = row()
            .px(px(8.))
            .h(px(24.))
            .gap(px(4.))
            .rounded(px(7.))
            .bg(tone.opacity(0.10))
            .when(dot, |v| v.child(div().size(px(5.)).rounded_full().bg(tone)))
            .when(!dot, |v| v.child(icon(glyph, 13., tone)))
            .child(label(status_text, ty::STATUS, tone));
        let mut meta = row().min_w_0().gap(px(6.)).child(pill);
        let git = &topic["git"];
        if !matches!(git.s("state"), "" | "checking") && task.s("race_state").is_empty() {
            let key = topic.s("id").to_owned();
            let (glyph, mut text) = activity::git_status(git);
            let tone = if git.s("state") == "merged" {
                c.done
            } else {
                c.sub
            };
            if git.s("state") == "dirty" {
                text = tr("codeUncommitted");
            }
            let oid = git.s("oid").chars().take(7).collect::<String>();
            meta = meta.child(
                trigger("git", cx, move |a, w, cx| {
                    a.show(Panel::Git(key.clone()), w, cx)
                })
                .gap(px(4.))
                .px(px(8.))
                .h(px(24.))
                .rounded(px(7.))
                .bg(tone.opacity(0.10))
                .when(ch.full, |v| v.max_w(px(114.)))
                .when(!ch.full, |v| v.max_w(px(188.)))
                .child(icon(glyph, 14., tone))
                .child(label(text, ty::STATUS, tone))
                .when(!oid.is_empty(), |v| {
                    v.child(
                        selectable_label("git-oid", oid, ty::META, c.sub)
                            .font_family(MONO)
                            .flex_none(),
                    )
                }),
            );
        }
        meta
    }
    fn session_header(&self, ch: &Chat, width: f32, cx: &Cx) -> Div {
        let c = self.colors;
        let t = self.board.task(&ch.id);
        let topic = self.board.topic(t.s("topic_id"));
        let p = self.board.project(topic.s("project_id"));
        let (entry, name) = directory::session_title(t, topic);
        let full = ch.full;
        let mark = &t["attention"];
        let can_review = t.s("race_state") != "inactive"
            && (t.s("status") == "completed" && t.n("completed_event") != 0
                || mark.s("kind") == "issue");
        let needs_review =
            matches!(mark.s("kind"), "issue" | "reply" | "unknown") && !mark.yes("dismissed");
        let key = ch.id.clone();
        let close = action("back", cx, |a, w, cx| {
            a.release_child(cx);
            a.leave_session(w, cx)
        })
        .aria_label(tr("chatClose"))
        .size(px(32.))
        .flex_none()
        .rounded(px(7.))
        .justify_center()
        .hover(move |s| s.bg(c.selected))
        .child(if full {
            icon("x@1.7", 18., c.sub)
        } else {
            icon("x@1.6", 21., c.sub)
        });
        let context = if entry.is_some() || name != title(topic) {
            title(topic).to_owned()
        } else {
            self.project_label(p)
        };
        let mut actions = row().gap(px(4.)).justify_end();
        if t.s("race_state") != "inactive" {
            actions = actions.child(self.schedule_button(
                &ch.id,
                false,
                t.n("schedule_count") + t.n("external_schedule_count"),
                cx,
            ));
        }
        if full {
            actions = actions.child(self.session_meta(ch, cx));
        }
        if can_review {
            actions = actions.child(
                action("reminder", cx, move |a, w, cx| a.review(&key, w, cx))
                    .aria_label(tr(if !needs_review {
                        "addNeedsYou"
                    } else if mark.s("kind") == "issue" {
                        "markAsHandled"
                    } else {
                        "noReplyNeeded"
                    }))
                    .justify_center()
                    .rounded(px(7.))
                    .hover(move |s| s.bg(c.selected))
                    .child(icon(
                        if needs_review {
                            "diamond-filled"
                        } else {
                            "diamond"
                        },
                        16.,
                        if needs_review { c.attention } else { c.sub },
                    ))
                    .size(px(32.))
                    .when(needs_review, |v| v.bg(c.attention.opacity(0.13))),
            );
        }
        if full {
            actions = actions
                .child(div().flex_none().mx(px(2.)).w(px(1.)).h(px(14.)).bg(c.seam))
                .child(
                    trigger("tools", cx, |a, w, cx| a.show(Panel::NewTool, w, cx))
                        .tool_label(tr("toolsWorkspace"))
                        .flex_none()
                        .rounded(px(8.))
                        .h(px(32.))
                        .gap(px(2.))
                        .px(px(6.))
                        .justify_center()
                        .when(self.panel == Some(Panel::NewTool), |v| v.bg(c.selected))
                        .hover(move |s| s.bg(c.selected))
                        .child(icon("panels-top-left", 15., c.sub))
                        .child(icon("chevron-down", 11., c.sub.opacity(0.65))),
                );
        }
        actions = actions.child(
            tool_sized(
                "expand",
                if full { "minimize-2" } else { "maximize-2" },
                15.,
                c,
                cx,
                |a, w, cx| {
                    a.resize_session(w, cx);
                    a.close_bot(w, cx);
                    a.release_child(cx);
                    let ch = a.chat.as_mut().unwrap();
                    ch.full = !ch.full;
                    if !ch.full {
                        ch.related.close_inspector();
                        ch.show_tools = false;
                        if let Some(r) = a.race.as_mut() {
                            r.comparing = false
                        }
                    }
                },
            )
            .tool_label(tr(if full { "chatCollapse" } else { "chatExpand" }))
            .size(px(32.)),
        );
        let heading = row()
            .min_w_0()
            .gap(px(8.))
            .children(entry.map(|index| {
                label(race::letter(index), ty::MENU_ACTION, c.info)
                    .flex_none()
                    .min_w(px(20.))
                    .text_center()
                    .px(px(4.))
                    .bg(c.selected)
                    .rounded(px(6.))
            }))
            .child(Heading(name, c, full));
        let heading = heading.when(!t.is_null() && t.s("race_state") != "inactive", |v| {
            panels::context_actions(v, Panel::Task(ch.id.clone()), cx)
        });
        let head = col().flex_none();
        if full {
            let open = self.rail.open();
            let mut toggle = tool(
                "rail-toggle",
                if open {
                    "panel-left-close"
                } else {
                    "panel-left"
                },
                c,
                cx,
                |a, _, cx| a.toggle_session_rail(cx),
            )
            .size(px(32.))
            .relative()
            .tool_label(tr(if open {
                "collapseTopicSidebar"
            } else {
                "expandTopicSidebar"
            }));
            if !open {
                let mut badge = None;
                for sibling in self
                    .board
                    .tasks(t.s("topic_id"))
                    .filter(|s| s.s("id") != ch.id && s.s("race_state") != "inactive")
                {
                    if matches!(status(sibling), "waiting_for_approval" | "needs_input") {
                        badge = Some(c.attention);
                        break;
                    }
                    if unread(sibling) {
                        badge = Some(c.info)
                    }
                }
                toggle = toggle.when_some(badge, |v, tone| {
                    v.child(
                        div()
                            .absolute()
                            .top(px(5.))
                            .right(px(5.))
                            .rounded_full()
                            .size(px(6.))
                            .bg(tone),
                    )
                });
            }
            let head = head.child(
                row()
                    .h(px(48.))
                    .px(px(14.))
                    .gap(px(8.))
                    .child(toggle)
                    .when(!open && !context.is_empty(), |v| {
                        v.child(
                            label(context, ty::CAPTION, c.muted)
                                .max_w(px((width * 0.24).min(220.))),
                        )
                        .child(label("/", ty::CONTROL, c.muted))
                    })
                    .child(heading.flex_1())
                    .child(actions)
                    .child(close),
            );
            if self.race.is_some() {
                return head;
            }
            let team = self.delegations(ch, cx);
            head.border_b_1()
                .border_color(c.line)
                .when_some(team, |v, team| v.child(team.mx(px(16.)).mb(px(12.))))
        } else {
            let left = row()
                .gap(px(8.))
                .flex_1()
                .child(close)
                .child(label(context, ty::CAPTION, c.sub).flex_1());
            let sources = self.topic_source_line(topic, cx);
            let team = self.delegations(ch, cx);
            head.border_b_1()
                .border_color(c.line)
                .pt(px(10.))
                .pb(px(16.))
                .gap(px(12.))
                .child(row().h(px(32.)).px(px(12.)).child(left).child(actions))
                .child(
                    row()
                        .px(px(20.))
                        .gap(px(12.))
                        .h(px(24.))
                        .child(heading.flex_1())
                        .child(self.session_meta(ch, cx)),
                )
                .when_some(sources, |v, s| v.child(s.mx(px(20.)).mt(px(8.))))
                .when_some(team, |v, team| v.child(team.mx(px(20.))))
        }
    }
    pub(crate) fn markdown(&self, view: TextView, source: i64, width: f32, cx: &Cx) -> TextView {
        let c = self.colors;
        let owner = cx.weak_entity();
        let size = self.prefs.chat_size as f32;

        let mut table = StyleRefinement::default()
            .rounded(px(12.))
            .border_color(c.seam)
            .bg(c.surface);
        table.overflow.x = Some(Overflow::Scroll);
        let theme = TextViewStyle::default()
            .code_block(code_style(ty::chat_code(size), c))
            .paragraph_gap(rems(
                if cfg!(target_os = "linux") {
                    (size * 0.9).ceil()
                } else {
                    size * 0.9
                } / 16.,
            ))
            .table(table)
            .table_head(
                StyleRefinement::default()
                    .text_color(c.text)
                    .bg(c.text.opacity(0.045))
                    .font_weight(ty::ACTION_WEIGHT),
            )
            .table_cell(
                StyleRefinement::default()
                    .px(px(10.))
                    .py(px(8.))
                    .text_size(px((size - 1.).max(13.)))
                    .line_height(ty::PARAGRAPH.leading()),
            )
            .heading_font_size(move |level, _| {
                px(size
                    * match level {
                        1 => 1.4,
                        2 => 1.2,
                        3 => 1.07,
                        _ => 1.,
                    })
            });
        view.on_link_click(links::on_click(owner, String::new(), Some(source)))
            .style(theme)
            .blockquote_style(
                StyleRefinement::default()
                    .border_color(c.text)
                    .pl(px(16.))
                    .text_color(c.sub),
            )
            .list_style(
                StyleRefinement::default()
                    .text_color(c.text)
                    // CSS places ordered markers outside the 1.5em text indent.
                    // Extra digits hang left without moving the item body.
                    .min_w_0()
                    .w(px(size * 1.5))
                    .whitespace_nowrap()
                    .pr(px(size * 0.25))
                    .pb(rich::marker_pad(size)),
            )
            .selectable(true)
            .scrollable(false)
            .code_block_actions(code_bar(width, source as usize, c, false))
    }
    pub(crate) fn open_link(&mut self, url: &str, external: bool, w: &mut Window, cx: &mut Cx) {
        if url.starts_with("https://") || url.starts_with("http://") || url.starts_with("mailto:") {
            if external || url.starts_with("mailto:") {
                cx.open_url(url)
            } else {
                self.add_browser(url, w, cx)
            }
        } else if !url.contains("://") || url.starts_with("file://") {
            let path = url.trim_start_matches("file://");
            if external {
                cx.open_url(&format!("file://{path}"))
            } else if self.chat.is_some() {
                self.open_file(path, w, cx)
            }
        }
    }
    pub(super) fn message_body(&self, m: &Message) -> Div {
        let size = self.prefs.chat_size as f32;
        col()
            .flex_none()
            .w_full()
            .typography(ty::chat(size))
            .font_weight(FontWeight::NORMAL)
            .when(
                cfg!(target_os = "macos") && m.role == Role::Agent && contains_han(&m.text),
                |v| v.font(prose_font()),
            )
    }
    pub(super) fn question_bubble(
        &self,
        m: &Message,
        row: Option<(&Chat, usize)>,
        available: f32,
        c: Colors,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let search =
            row.and_then(|(ch, _)| ch.find.hit().is_some_and(|id| m.contains(id)).then_some(ch));
        let quotes = row
            .filter(|_| !m.references.is_empty())
            .map(|(ch, index)| self.sent_quotes(ch, m, index, cx));
        let size = self.prefs.chat_size as f32;
        let event = m.event;
        let text = &m.text;
        let mut bubble = col()
            .max_w_full()
            .py(px(8.))
            .px(px(12.))
            .bg(c.selected)
            .rounded(px(12.))
            .rounded_br(px(4.))
            .children(quotes);
        if text.is_empty() {
            return bubble;
        }
        if search.is_some()
            || text.contains(['*', '[', '`', '#', '~', '\n', '<', '_'])
            || text.contains("://")
        {
            let view = rich::search_view(
                format!("question-{event}"),
                text,
                row.map(|(ch, _)| ch),
                search.is_some(),
                w,
                cx,
            );
            bubble = bubble.child(self.markdown(view, m.source, available * 0.94 - 24., cx));
        } else {
            bubble = bubble.child(question_label(text.clone(), size, c, w))
        }
        rich::copyable_message(bubble, m.event as u64, m.copy_text(w, cx), cx)
    }
    pub(crate) fn chat_message(
        &self,
        ch: &Chat,
        m: &Message,
        i: usize,
        width: f32,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let c = self.colors;
        let nav = ch.transcript.prompts.len() > 1;
        let inset = if self.split.is_some() || self.comparing() {
            scrollbar_gutter(cx) + if nav { 30. } else { 16. }
        } else if ch.full {
            if nav { 30. } else { 16. }
        } else {
            20.
        };
        let bottom = ch.prefix() + ch.transcript.rows.len() + ch.requests.len();
        let last = i + 1 >= bottom && i + 1 == bottom + self.outbox.outgoing(&ch.id).count();
        let gap = if last && ch.later {
            ch.message_top(i + 1, self.comparing())
        } else if ch.full {
            24.
        } else {
            20.
        };
        if ch.live_receipt(m) {
            return col();
        }
        let parent = i < ch.prefix();
        let mut body = self
            .message_body(m)
            .when(parent, |v| v.text_color(c.sub))
            .px(px(inset))
            .when(nav && !ch.full && self.split.is_none(), |v| v.pr(px(30.)))
            .pt(px(ch.message_top(i, self.comparing())))
            .pb(px(if last { gap } else { 0. }));
        if m.question.is_some() && ch.requests.iter().any(|q| q.is_async(m.event)) {
            return col();
        }
        let available = width
            - inset
            - if nav && !ch.full && self.split.is_none() {
                30.
            } else {
                inset
            };
        if m.role == Role::Image {
            return body
                .pb(px(if last { gap } else { 22. }))
                .child(self.message_picture(ch, m, 0, available, w, cx));
        }
        let event = m.event;
        if m.role == Role::User {
            if !m.schedule_name.is_empty() {
                let project = self
                    .board
                    .topic(self.board.task(&ch.id).s("topic_id"))
                    .s("project_id")
                    .to_owned();
                let id = forms::qualified(&owner(&ch.id), &m.schedule_id);
                let can_open = !project.is_empty() && !m.schedule_id.is_empty() && !parent;
                body = body.child(
                    row().justify_end().w_full().mb(px(6.)).child(
                        action(("schedule-source", i), cx, move |a, w, cx| {
                            if can_open {
                                a.open_plan_source(&project, &id, event, w, cx);
                            }
                        })
                        .tab_stop(can_open)
                        .aria_label(m.schedule_name.clone())
                        .gap(px(4.))
                        .child(icon("calendar-clock", 13., c.sub))
                        .child(label(
                            m.schedule_name.clone(),
                            ty::CONTROL,
                            if can_open { c.accent } else { c.sub },
                        )),
                    ),
                );
            }
            let ink = if parent {
                Colors { text: c.sub, ..c }
            } else {
                c
            };
            let mut bubble = self.question_bubble(m, Some((ch, i)), available, ink, w, cx);
            let local = i >= bottom;
            if !local {
                bubble = self.selection_target(bubble, ch, i, event, w, cx);
            }
            let mut pictures = row()
                .flex_wrap()
                .justify_end()
                .gap(px(6.))
                .max_w(relative(0.94))
                .mb(px(12.));
            let mut files = row().flex_wrap().gap(px(8.)).mt(px(6.));
            let (mut has_pictures, mut has_files) = (false, false);
            for (j, path) in m.attachments.iter().enumerate() {
                if document::picture(path) {
                    has_pictures = true;
                    pictures = pictures.child(self.message_picture(ch, m, j, available, w, cx));
                    continue;
                }
                has_files = true;
                let link = path.clone();
                files = files.child(
                    row()
                        .id(("attachment", j))
                        .tooltip(move |w, cx| {
                            gpui_component::tooltip::Tooltip::new(link.clone()).build(w, cx)
                        })
                        .gap(px(4.))
                        .h(px(20.))
                        .child(icon("file-text", 14., c.sub))
                        .child(label(
                            path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned(),
                            ty::CONTROL,
                            c.sub,
                        )),
                );
            }
            if has_pictures {
                body = body.items_end().child(pictures)
            }
            if has_files {
                bubble = bubble.child(files)
            }
            if parent {
                // The parent transcript is a block inside the fork disclosure.
                // Its actions float below the bubble without reserving a row.
                return body.child(
                    col()
                        .relative()
                        .group("chat-question")
                        .w(relative(0.94))
                        .mb(px(6.))
                        .when(
                            !m.text.is_empty() || !m.references.is_empty() || has_files,
                            |v| v.child(bubble.w_full()),
                        )
                        .child(
                            self.chat_actions(ch, m, i, w, cx)
                                .absolute()
                                .top_full()
                                .right_0(),
                        ),
                );
            }
            let actions = if local {
                self.outgoing_actions(ch, m, cx)
            } else {
                self.chat_actions(ch, m, i, w, cx)
            };
            return body
                .items_end()
                .child(question_with_actions(m, bubble, has_files, actions));
        }
        if matches!(m.role, Role::Tool | Role::Diff) {
            if i > ch.prefix() && ch.previous_message(i).is_some_and(Message::activity) {
                return col();
            }
            return body.child(self.action_group(ch, m, i, w, cx));
        }
        if m.role == Role::Receipt {
            return body.child(self.receipt_view(m, false));
        }
        if m.role == Role::Plan {
            return body.child(self.plan_view(ch, m));
        }
        if m.role == Role::Subagents {
            let side =
                ch.full && !self.comparing() && self.split.is_none() && self.stage_width(w) >= 720.;
            return body
                .pb(px(22.))
                .child(self.native_agents(ch, m, available, w, cx, side));
        }
        if m.role == Role::Children {
            return body.pb(px(22.)).child(self.children_view(ch, m, i, cx));
        }
        if matches!(m.role, Role::File | Role::Browser) {
            let target = first(&m.path, &m.text).to_string();
            let snapshot =
                (m.role == Role::File && !m.text.is_empty()).then(|| (m.event, m.text.clone()));
            let session = ch.id.clone();
            return body.child(
                action("open", cx, move |a, w, cx| {
                    a.activate_pane(&session, w, cx);
                    if let Some((event, text)) = &snapshot {
                        a.open_snapshot(&target, *event, text, w, cx)
                    } else {
                        a.open_link(&target, false, w, cx)
                    }
                })
                .py(px(10.))
                .px(px(12.))
                .gap(px(8.))
                .border_1()
                .border_color(c.seam)
                .rounded(px(8.))
                .child(icon(
                    if m.role == Role::Browser {
                        "globe"
                    } else {
                        "file-text"
                    },
                    16.,
                    c.sub,
                ))
                .child(label(m.heading.clone(), ty::META, c.text).flex_1())
                .child(icon("maximize-2", 14., c.sub)),
            );
        }
        if m.role != Role::Agent {
            return body.child(
                label(first(&m.text, &m.heading).to_owned(), ty::CAPTION, c.sub)
                    .text_center()
                    .whitespace_normal(),
            );
        }
        let agent = first(&m.agent, self.board.task(&ch.id)["session"].s("agent"));
        let field = ch.input.entity_id();
        let expanded = ch.expanded.contains(&event);
        let turn = ch.message_turn(i);
        let mut author = agent_line(agent, turn, c, w);
        if m.elapsed.is_some() || !m.steps.is_empty() {
            let summary = m.elapsed.map_or_else(
                || tr("sessionActivity"),
                |ms| {
                    let elapsed = if ms < 1000 {
                        format!("<{}", duration(1000))
                    } else {
                        duration(ms)
                    };
                    tr("workedFor").replace("{duration}", &elapsed)
                },
            );
            author = author.child(label("·", ty::CHAT_TIME, c.muted)).child(
                action("details", cx, move |a, w, cx| {
                    a.toggle_activity(field, event, i, w, cx)
                })
                .gap(px(4.))
                .child(label(summary, ty::CHAT_TIME, c.sub))
                .child(icon(
                    if expanded {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    14.,
                    c.sub,
                )),
            );
        }
        body = body.child(author);
        if expanded {
            body = body.child(self.execution(ch, m, i, available, w, cx))
        }
        let answer = self.rich_answer(ch, m, available, Some(turn), w, cx);
        body = body.child(self.selection_target(answer, ch, i, event, w, cx));
        if parent || !ch.transcript.pending_reply(i - ch.prefix()) {
            body = body.child(self.chat_actions(ch, m, i, w, cx));
        } else if let Some(receipt) = self.forward_receipt(&ch.id, event, w, cx) {
            // A selection can be forwarded before the reply has a footer.
            body = body.child(row().mt(px(4.)).h(px(28.)).child(receipt));
        }
        if !m.files.is_empty() {
            body = body.child(self.patch_group(ch, m, i, false, cx).mt(px(24.)))
        }
        body
    }
    fn session_tail(&self, ch: &Chat, w: &Window, cx: &Cx) -> Option<Div> {
        if ch.later {
            // Reserve the jump button's hit area for both the busy and retry
            // states. The retry control must stay clickable at the end.
            let tail = row().w_full().justify_center().pb(px(56.));
            return Some(if let Some(error) = &ch.later_error {
                let id = ch.id.clone();
                tail.child(
                    action("later-retry", cx, move |a, w, cx| {
                        a.fetch_for(id.clone(), false, w, cx);
                        cx.notify();
                    })
                    .aria_label(tr("retry"))
                    .child(label(
                        format!("{error} · {}", tr("retry")),
                        ty::BRAND,
                        self.colors.text,
                    )),
                )
            } else {
                // Retrying at the bottom must not shorten the scroll range.
                tail.child(
                    row()
                        .h(px(24.))
                        .child(icon("loader-circle", 16., self.colors.text)),
                )
            });
        }
        if ch.pending_requests() > 0 {
            return None;
        }
        let task = self.board.task(&ch.id);
        let pending = task.s("status") == "queued";
        let inactive = task.s("race_state") == "inactive";
        let start = pending
            || !inactive
                && task.s("status") == "failed"
                && task["session"].s("native_session_id").is_empty()
                && !ch.transcript.cleared;
        let review = &task["attention"];
        let mark = !inactive
            && task.s("status") == "completed"
            && !review["id"].is_null()
            && matches!(review.s("kind"), "reply" | "unknown");
        if !start && !mark {
            return None;
        }
        let c = self.colors;
        let id = ch.id.clone();
        let mut wrap = col()
            .w_full()
            .items_start()
            .px(px(if ch.full { 16. } else { 20. }))
            .pt(px(12.))
            .pb(px(28.));
        if start {
            if ch.transcript.rows.is_empty() && !ch.transcript.cleared {
                let detail = self.data("task-detail");
                let text = if detail.s("id") == forms::native_id(&id) {
                    detail.s("prompt")
                } else {
                    task.s("prompt_heading")
                };
                if !text.is_empty() {
                    let size = self.prefs.chat_size as f32;
                    wrap = wrap.child(
                        row()
                            .pt(px(if ch.full { 12. } else { 8. }))
                            .pb(px(30.))
                            .w_full()
                            .justify_end()
                            .child(
                                div()
                                    .max_w(relative(0.87))
                                    .py(px(8.))
                                    .px(px(12.))
                                    .bg(c.selected)
                                    .rounded(px(12.))
                                    .rounded_br(px(4.))
                                    .child(question_label(text.to_owned(), size, c, w)),
                            ),
                    )
                }
            }
            let verb = tr(if pending { "spaceRun" } else { "retry" });
            let run = action("run", cx, move |a, w, cx| {
                a.task_action(&id, "run", json!({}), w, cx)
            })
            .role(gpui::Role::Button)
            .aria_label(verb.clone())
            .px(px(16.))
            .h(px(34.))
            .bg(c.text)
            .rounded(px(8.))
            .hover(move |v| v.bg(c.sub))
            .child(label(verb, ty::CONTROL, c.card));
            return Some(wrap.child(run.when(self.busy, |v| v.tab_stop(false).opacity(0.5))));
        }
        let dismissed = review.yes("dismissed");
        let text = if dismissed {
            tr("noReplyNeeded")
        } else if review.yes("manual") {
            tr("replyLater")
        } else {
            first(review.s("title"), &tr("pendingVerification")).to_owned()
        };
        let tone = if dismissed { c.sub } else { c.attention };
        let change = action("review", cx, move |a, w, cx| a.review(&id, w, cx))
            .px(px(8.))
            .h(px(30.))
            .rounded(px(7.))
            .hover(move |s| s.bg(c.selected))
            .when(self.busy, |v| v.child(icon("loader-circle", 14., c.sub)))
            .child(label(
                tr(if dismissed {
                    "undoMove"
                } else {
                    "noReplyNeeded"
                }),
                ty::ACTION,
                c.sub,
            ));
        wrap = wrap.child(
            row()
                .w_full()
                .pl(px(12.))
                .pr(px(6.))
                .py(px(4.))
                .gap(px(8.))
                .rounded(px(10.))
                .bg(tone.opacity(0.08))
                .child(icon("message-square", 15., tone))
                .child(div().flex_1().typography(ty::ROW).child(text))
                .child(change),
        );
        Some(wrap)
    }
    pub(crate) fn session_view(&self, w: &mut Window, cx: &mut Cx) -> Stateful<Div> {
        let ch = self.main_chat().unwrap();
        let c = self.colors;
        if self.comparing() {
            return self.race_view(w, cx);
        }
        let width = self.session_width(ch.full, w);
        let rail = self.session_rail_width();
        let panel_width = width + rail;
        let session::SessionFrame { clip, right } = self.session_motion.as_ref().map_or(
            session::SessionFrame {
                clip: panel_width,
                right: 0.,
            },
            |motion| motion.frame(panel_width, w),
        );
        let shell = col()
            .id("session")
            .absolute()
            .top_0()
            .bottom_0()
            .right(px(right))
            .max_w(relative(1.))
            .bg(c.surface)
            .occlude()
            .overflow_hidden()
            .w(px(clip))
            .when(ch.full && clip == panel_width, |v| v.w_full())
            .when(!ch.full, |v| {
                v.shadow_lg()
                    .rounded_tl(px(16.))
                    .border_l_1()
                    .border_color(c.seam)
            });
        let content = col()
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .w_full()
            .when(clip != panel_width, |v| {
                v.w(px(panel_width - if ch.full { 0. } else { 1. }))
            })
            .when(rail > 0., |v| {
                v.pl(px(rail)).child(self.session_rail(w, cx))
            })
            .child(self.session_header(ch, width, cx))
            .children(self.race_nav(cx));
        let mut body = row().flex_1().min_h_0().w_full().items_start();
        if let Some(width) = self.main_chat_width(w)
            && let Some(pane) = self.side_pane(ch, self.stage_width(w) - width - 1., w, cx)
        {
            let parent_header = row()
                .px(px(20.))
                .gap(px(8.))
                .h(px(46.))
                .flex_none()
                .child(icon("message-square", 16., c.sub))
                .child(label(tr("mainChat"), ty::ACTION, c.text));
            let main = col()
                .id("main-chat")
                .h_full()
                .flex_none()
                .w(px(width))
                .child(parent_header)
                .child(self.timeline(ch, w, cx));
            body = body.relative().child(main).child(pane.ml(px(1.))).child(
                self.splitter(tools::Resize::Child, w, cx)
                    .absolute()
                    .top_0()
                    .left(px(width)),
            )
        } else {
            body = body.child(self.timeline(ch, w, cx));
            if ch.show_tools {
                body = body.child(self.tools_view(w, cx))
            }
        }
        shell
            .child(content.child(body))
            .when(self.session_closing(), |panel| {
                panel.child(div().absolute().inset_0().occlude())
            })
    }
    // Both kinds of detail use the parent session's divider and heading.
    fn side_pane(
        &self,
        ch: &Chat,
        width: f32,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Option<Stateful<Div>> {
        let Some(other) = self.child_chat() else {
            return self.native_inspector(ch, width, w, cx).map(|panel| {
                panel
                    .id("agent-inspector")
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
            });
        };
        let c = self.colors;
        let child_header = row()
            .pl(px(20.))
            .pr(px(12.))
            .gap(px(8.))
            .h(px(46.))
            .flex_none()
            .child(
                label(
                    title(self.board.task(&other.id)).to_owned(),
                    ty::ACTION,
                    c.text,
                )
                .flex_1(),
            )
            .child(
                tool("close-child", "x", c, cx, Self::close_child)
                    .tool_label(tr("chatClose"))
                    .size(px(32.)),
            );
        let mut pane = col()
            .id("child-chat")
            .h_full()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .child(child_header);
        if other.show_tools && self.tools_visible() {
            pane = pane
                .child(button(
                    "return-chat",
                    tr("back"),
                    false,
                    c,
                    cx,
                    Self::hide_tools,
                ))
                .child(self.tools_view(w, cx).w_full().flex_1().min_h_0())
        } else {
            pane = pane.child(self.timeline(other, w, cx))
        }
        Some(pane)
    }

    // A hundred Core events can collapse into a single reply. Keep a measured
    // buffer above the reader even before the first wheel event, in every pane.
    pub(super) fn history_layout(
        &self,
        ch: &Chat,
        cx: &Cx,
    ) -> impl Fn(Vec<Bounds<Pixels>>, &mut Window, &mut App) + 'static {
        let state = ch.list.clone();
        let old_width = state.viewport_bounds().size.width;
        let estimate = session::message_height(&self.prefs);
        let earlier = (self.error.is_empty() && ch.can_load_earlier())
            .then(|| (cx.weak_entity(), ch.id.clone()));
        move |_, w, cx| {
            let viewport = state.viewport_bounds();
            // GPUI drops offscreen height hints on width changes.
            if state.item_count() > 0 && viewport.size.width != old_width {
                state.clone().with_uniform_item_height(estimate);
                let view = w.current_view();
                cx.defer(move |cx| cx.notify(view));
            }
            if let Some((owner, id)) = &earlier
                && viewport.size.height > px(0.)
                && !state.is_scrollbar_dragging()
                && state.scroll_px_offset_for_scrollbar().y >= -px(440.)
            {
                let owner = owner.clone();
                let id = id.clone();
                w.defer(cx, move |w, cx| {
                    let _ = owner.update(cx, |a, cx| {
                        if a.entry(&id).is_some_and(Chat::can_load_earlier) {
                            a.fetch_for(id, true, w, cx);
                        }
                    });
                });
            }
        }
    }

    // Keep unconfirmed prompts outside the history reducer, page cursors and search.
    pub(super) fn sync_message_tail(&self, ch: &Chat, footer: bool) -> usize {
        let bottom = ch.prefix() + ch.transcript.rows.len() + ch.requests.len();
        let outgoing = self.outbox.outgoing(&ch.id).count();
        let count = outgoing + usize::from(footer && outgoing == 0);
        if ch.list.item_count() != bottom + count {
            let pinned = ch.list.is_following_tail();
            ch.list.splice(bottom..ch.list.item_count(), count);
            if pinned {
                ch.list.scroll_to_end()
            }
        }
        bottom
    }

    fn messages(&self, ch: &Chat, track: &HistoryTrack, w: &mut Window, cx: &mut Cx) -> Div {
        let id = ch.id.clone();
        // A list's bounds still describe its previous frame during expand/collapse.
        // Size media and code headers against this frame's chat pane.
        let limit = if ch.full && ch.transcript.prompts.len() > 1 {
            796.
        } else {
            768.
        };
        let width = if self.split.is_some() {
            f32::from(ch.list.viewport_bounds().size.width)
        } else if !ch.full {
            self.session_width(false, w) - 1.
        } else if let Some(width) = self.main_chat_width(w) {
            width
        } else if ch.show_tools {
            self.stage_width(w) - self.session_tool_width(w)
        } else {
            self.stage_width(w)
        };
        let gutter = if ch.full && self.split.is_none() {
            scrollbar_gutter(cx)
        } else {
            0.
        };
        // Reserve the non-overlay scrollbar before measuring the first line.
        let scrollbar = if ch.full { 0. } else { scrollbar_gutter(cx) };
        let width = (width - 2. * gutter - scrollbar).min(limit);
        let bottom = self.sync_message_tail(ch, self.session_tail(ch, w, cx).is_some());
        let feed = list(
            ch.list.clone(),
            cx.processor(move |a, i: usize, w, cx| {
                let Some(ch) = a.entry(&id) else {
                    return div().into_any_element();
                };
                ch.parsing_row.set(false);
                let content = if i < ch.prefix() {
                    a.ancestry_row(ch, i, width, w, cx)
                        .id(("parent-message", i))
                        .into_any_element()
                } else if let Some(m) = ch.transcript.rows.get(i - ch.prefix()) {
                    a.chat_message(ch, m, i, width, w, cx)
                        .id(("message", m.receipt_event() as usize))
                        .into_any_element()
                } else if let Some((index, req)) = i
                    .checked_sub(ch.prefix() + ch.transcript.rows.len())
                    .and_then(|n| ch.requests.get(n).map(|q| (n, q)))
                {
                    a.request_row(index, req, width, w, cx)
                        .id(("request", index))
                        .into_any_element()
                } else if let Some(m) = a.outbox.outgoing(&id).nth(i - bottom) {
                    a.chat_message(ch, m, i, width, w, cx)
                        .id(("outgoing", m.event as usize))
                        .into_any_element()
                } else if let Some(tail) = a.session_tail(ch, w, cx) {
                    tail.id("session-tail").into_any_element()
                } else {
                    div().into_any_element()
                };
                // An empty Markdown document would expose older turns, then
                // push them offscreen. Leave only this row's space unpainted
                // until its parser notifies the view. The height is provisional.
                if ch.parsing_row.get() {
                    return div()
                        .w_full()
                        .h(w.viewport_size().height)
                        .into_any_element();
                }
                // Keep the viewport wide for wide-mode artifacts and wheel events.
                // Ordinary text and prompts retain the centered reading measure.
                if ch.full {
                    row()
                        .w_full()
                        .justify_center()
                        .child(div().w_full().max_w(px(limit)).child(content))
                        .into_any_element()
                } else {
                    content
                }
            }),
        )
        .flex_1()
        .w_full();
        let state = ch.list.clone();
        let layout = self.history_layout(ch, cx);
        let later = (ch.later && !ch.loading && ch.later_error.is_none())
            .then(|| (cx.weak_entity(), ch.id.clone()));
        let receipt = (self.error.is_empty() && ch.awaiting_read(self.board.task(&ch.id)))
            .then(|| cx.weak_entity());
        let content = col()
            .h_full()
            .w_full()
            .pl(px(gutter))
            .pr(px(gutter + scrollbar))
            .relative()
            .child(feed)
            .on_children_prepainted(move |bounds, w, cx| {
                // Check the actual tail bounds in the frame that shows them.
                // A quick return to the board can precede the next poll.
                if let Some(owner) = receipt.clone() {
                    w.defer(cx, move |w, cx| {
                        let _ = owner.update(cx, |a, cx| a.acknowledge_sessions(w, cx));
                    });
                }
                // The next page begins at the measured footer, not the
                // scrollbar estimate. Recheck after layout in case a page
                // only added events to an already collapsed tool group.
                if let Some((owner, id)) = &later
                    && !state.is_scrollbar_dragging()
                    && state
                        .bounds_for_item(bottom)
                        .is_some_and(|b| b.top() <= state.viewport_bounds().bottom() + px(240.))
                {
                    let owner = owner.clone();
                    let id = id.clone();
                    w.defer(cx, move |w, cx| {
                        let _ = owner.update(cx, |a, cx| {
                            if a.entry(&id).is_some_and(|ch| {
                                ch.later && !ch.loading && ch.later_error.is_none()
                            }) {
                                a.fetch_for(id, false, w, cx);
                            }
                        });
                    });
                }
                layout(bounds, w, cx);
            })
            .vertical_scrollbar(track);
        let mut reading = row()
            .flex_1()
            .min_h_0()
            .relative()
            .justify_center()
            .child(content);
        if ch.transcript.prompts.len() > 1 {
            reading = reading.child(self.turn_nav(ch, w, cx))
        }
        let away = ch.away_from_latest();
        let count = track.unread(&ch.transcript.rows, away && !ch.later);
        if away {
            let id = ch.id.clone();
            let (glyph, mut caption) = if ch.latest == session::Latest::Loading {
                ("loader-circle", tr("loading"))
            } else if ch.latest == session::Latest::Retry {
                ("rotate-cw", tr("retry"))
            } else {
                ("arrow-down", tr("botLatest"))
            };
            if count > 0 {
                caption.push_str(&format!(
                    " · {}",
                    tr("botUnread").replace("{count}", &count.to_string())
                ))
            }
            let c = self.colors;
            let busy = session::active(self.board.task(&ch.id));
            reading = reading.child(
                row()
                    .absolute()
                    .bottom(px(12.))
                    .left_0()
                    .right_0()
                    .justify_center()
                    .child(
                        action("session-latest", cx, move |a, w, cx| {
                            a.jump_to_latest(id.clone(), w, cx)
                        })
                        .tool_label(caption)
                        .h(px(32.))
                        .min_w(px(32.))
                        .justify_center()
                        .gap(px(5.))
                        .px(px(if busy || count > 0 { 11. } else { 6. }))
                        .rounded_full()
                        .shadow_md()
                        .border_1()
                        .border_color(c.seam)
                        .bg(c.card.opacity(0.96))
                        .hover(move |s| s.bg(c.card))
                        .when(busy, |v| {
                            v.child(div().size(px(6.)).rounded_full().bg(c.text))
                        })
                        .child(icon(glyph, 17., c.text))
                        .when(count > 0, |v| {
                            v.child(
                                label(count.to_string(), ty::CONTROL_ACTION, c.text)
                                    .font_features(tabular_numbers()),
                            )
                        }),
                    ),
            );
        }
        reading
    }

    fn timeline(&self, ch: &Chat, w: &mut Window, cx: &mut Cx) -> Stateful<Div> {
        let target = ch.id.clone();
        col()
            .id(format!("timeline-{target}"))
            .track_focus(&ch.pane)
            .flex_1()
            .min_h_0()
            .min_w_0()
            .size_full()
            .when(self.split.is_some(), |v| {
                v.capture_any_mouse_down(
                    cx.listener(move |a, _, w, cx| a.activate_pane(&target, w, cx)),
                )
            })
            .when(ch.find.open, |v| v.child(self.find_bar(ch, w, cx)))
            // The GPUI paint cache replays pixels and handlers, but doesn't rebuild
            // AccessKit nodes. Publish the visible message controls on every
            // frame while assistive technology is connected.
            .child(if w.is_a11y_active() {
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(ch.messages.clone())
                    .into_any_element()
            } else {
                ch.messages
                    .clone()
                    .cached(StyleRefinement::default().flex_1().min_h_0().w_full())
                    .into_any_element()
            })
            .children(self.race_session_actions(ch, cx))
            .child(
                row()
                    .w_full()
                    .justify_center()
                    .flex_none()
                    .child(self.composer(ch, w, cx).w_full().max_w(px(768.))),
            )
    }
}
// ListState only reports wheel events. The scrollbar writes offsets directly.
// Process both after the offset has changed and defer pagination until release
// so that inserting a page cannot move the thumb out from under the pointer.
#[derive(Clone)]
struct HistoryTrack {
    list: ListState,
    changed: std::rc::Rc<std::cell::Cell<bool>>,
    last_seen: std::cell::Cell<Option<i64>>,
}
impl HistoryTrack {
    // A streamed reply keeps the same id. Only count later user/assistant
    // messages, never tool output or older pages inserted above the reader.
    fn unread(&self, rows: &[Message], away: bool) -> usize {
        let mut messages = rows
            .iter()
            .rev()
            .filter(|m| matches!(m.role, Role::Agent | Role::User));
        if !away || self.last_seen.get().is_none() {
            self.last_seen.set(messages.next().map(|m| m.event));
            return 0;
        }
        messages
            .position(|m| Some(m.event) == self.last_seen.get())
            .unwrap_or_default()
    }
}
impl ScrollbarHandle for HistoryTrack {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.list.viewport_bounds()
    }
    fn offset(&self) -> Point<Pixels> {
        self.list.offset()
    }
    fn content_size(&self) -> Size<Pixels> {
        self.list.content_size()
    }
    fn set_offset(&self, offset: Point<Pixels>) {
        self.list.set_offset(offset);
        self.changed.set(true);
    }
    fn start_drag(&self) {
        self.list.start_drag()
    }
    fn end_drag(&self) {
        self.list.end_drag()
    }
}

// The regular transcript and the race comparison use different list views.
// Keep the drag and its popover on the body that owns both endpoints.
#[derive(Default)]
struct MessageSelection {
    start: Option<Point<Pixels>>,
    pill: Option<(Point<Pixels>, String, Size<Pixels>)>,
}

impl Cala {
    fn selection_target(
        &self,
        body: Div,
        ch: &Chat,
        i: usize,
        event: i64,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        use gpui_base::ElementExt as _;
        let state = w.use_keyed_state(("message-selection", event as usize), cx, |_, _| {
            MessageSelection::default()
        });
        let owner = cx.weak_entity();
        let body = body
            .capture_any_mouse_down(w.listener_for(&state, |s, e: &MouseDownEvent, _, _| {
                s.start = (e.button == MouseButton::Left).then_some(e.position);
            }))
            .on_mouse_up_out(
                MouseButton::Left,
                w.listener_for(&state, |s, _, _, _| s.start = None),
            )
            .capture_any_mouse_up(w.listener_for(&state, move |s, e: &MouseUpEvent, w, cx| {
                let Some(from) = s.start.take() else { return };
                if e.button != MouseButton::Left {
                    return;
                }
                let to = e.position;
                let handle = cx.weak_entity();
                let owner = owner.clone();
                // Read the selection after GPUI has processed the release.
                w.defer(cx, move |w, cx| {
                    let text = gpui_base::TextSelection::selected_text(w, cx);
                    if text.trim().is_empty() {
                        return;
                    }
                    let text = owner
                        .upgrade()
                        .and_then(|a| a.read(cx).selected_body(&text))
                        .unwrap_or(text);
                    let anchor = point((from.x + to.x) * 0.5, from.y.min(to.y).max(px(94.)));
                    let _ = handle.update(cx, |s, cx| {
                        s.pill = Some((anchor, text, w.viewport_size()));
                        cx.notify();
                    });
                });
            }));
        let Some((anchor, viewport)) = state
            .read(cx)
            .pill
            .as_ref()
            .map(|(anchor, _, viewport)| (*anchor, *viewport))
        else {
            return body;
        };
        if viewport != w.viewport_size() || !gpui_base::TextSelection::has_selection(w, cx) {
            state.update(cx, |s, _| s.pill = None);
            return body;
        }
        let id = ch.id.clone();
        let click = state.clone();
        let c = self.colors;
        let pill = action("forward-selection", cx, move |a, w, cx| {
            let Some((_, text, _)) = click.update(cx, |s, cx| {
                cx.notify();
                s.pill.take()
            }) else {
                return;
            };
            gpui_base::TextSelection::clear(w, cx);
            a.forward_message(&id, i, event, Some(&text), w, cx);
        })
        .aria_label(tr("forwardSelection"))
        .keep_text_selection("forward-selected-text")
        .on_mouse_down_out(w.listener_for(&state, |s, _, _, cx| {
            s.pill = None;
            cx.notify();
        }))
        .gap(px(6.))
        .px(px(11.))
        .h(px(30.))
        .rounded_full()
        .shadow_md()
        .border_1()
        .border_color(c.seam)
        .bg(c.panel)
        .hover(move |v| v.bg(c.card))
        .child(icon("forward", 13., c.accent))
        .child(label(tr("forwardSelection"), ty::CONTROL_VALUE, c.text));
        let layer = gpui_base::Positioner::side(Bounds::new(anchor, Size::default()))
            .placement(gpui_base::Placement::Top)
            .align(gpui_base::Align::Center)
            .margin(px(16.))
            .offset(px(8.))
            .occlude()
            .child(pill);
        body.on_scroll(w.listener_for(&state, |s, _, _, cx| {
            s.pill = None;
            cx.notify();
        }))
        .child(deferred(layer).with_priority(gpui_base::layer_priority(gpui_base::POPUP_PRIORITY)))
    }
}

// Keep the visible messages when typing or blinking the caret. GPUI invalidates
// this view on scroll, child updates, size changes (including wrapped input)
// and notifications from Cala such as deltas, approvals and theme changes.
pub(super) struct Messages {
    owner: WeakEntity<Cala>,
    id: String,
    track: HistoryTrack,
}
impl Messages {
    pub(super) fn new(id: &str, list: ListState, cx: &mut Cx) -> Entity<Self> {
        let owner = cx.entity();
        cx.new(|cx| {
            cx.observe(&owner, |_, _, cx| cx.notify()).detach();
            let changed = std::rc::Rc::new(std::cell::Cell::new(false));
            let wheel = changed.clone();
            list.set_scroll_handler(move |_, _, _| wheel.set(true));
            Self {
                owner: owner.downgrade(),
                id: id.to_owned(),
                track: HistoryTrack {
                    list,
                    changed,
                    last_seen: Default::default(),
                },
            }
        })
    }
}
impl Render for Messages {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.owner
            .update(cx, |a, cx| {
                if !self.track.list.is_scrollbar_dragging() && self.track.changed.replace(false) {
                    a.scrolled(&self.id, w, cx);
                }
                a.entry(&self.id)
                    .map(|ch| a.messages(ch, &self.track, w, cx).size_full())
            })
            .ok()
            .flatten()
            .unwrap_or_else(div)
    }
}
struct TurnPreview {
    question: String,
    answer: String,
    colors: Colors,
}
impl Render for TurnPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let c = self.colors;
        col()
            .w(px(288.))
            .gap(px(4.))
            .p(px(16.))
            .rounded(px(9.))
            .border_1()
            .border_color(c.seam)
            .shadow_lg()
            .bg(c.card)
            .typography(ty::PANEL_ROW)
            .child(
                div()
                    .line_clamp(2)
                    .text_ellipsis()
                    .text_color(c.text)
                    .child(self.question.clone()),
            )
            .when(!self.answer.is_empty(), |v| {
                v.child(
                    div()
                        .line_clamp(3)
                        .text_ellipsis()
                        .text_color(c.sub)
                        .child(self.answer.clone()),
                )
            })
    }
}
#[derive(Clone, Copy)]
pub(super) enum CopyKind {
    Question,
    Answer,
    Code,
}

pub(super) fn code_style(style: ty::Style, c: Colors) -> StyleRefinement {
    let mut code = StyleRefinement::default()
        .px(px(12.))
        .pt(px(49.))
        .pb(px(12.))
        .typography(style)
        .rounded(px(9.))
        .bg(c.panel)
        .border_color(c.seam)
        .whitespace_nowrap();
    code.overflow.x = Some(Overflow::Scroll);
    code
}
pub(super) fn code_bar(
    width: f32,
    key: usize,
    c: Colors,
    failed: bool,
) -> impl Fn(&gpui_base::text::CodeBlock, &mut Window, &mut App) -> Div + Send + Sync + 'static {
    move |block, w, cx| {
        let text = block.code();
        let mut title = block.lang().unwrap_or_else(|| "text".into());
        if failed {
            title = format!("{title} · {}", tr("unableToRender")).into();
        }
        row()
            .w(px((width - 3.).max(90.)))
            .mt(px(-7.))
            .mr(px(-7.))
            .bg(c.panel)
            .rounded_t(px(8.))
            .h(px(37.))
            .px(px(12.))
            .border_b_1()
            .border_color(c.seam)
            .child(label(title, ty::META, c.sub))
            .child(spacer())
            .child(copy_button(key, CopyKind::Code, text, c, w, cx))
    }
}

pub(super) fn copy_button(
    key: usize,
    kind: CopyKind,
    text: SharedString,
    c: Colors,
    w: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let status = w.use_keyed_state(("copy-feedback", key), cx, |_, _| 0u64);
    copy_control(status, false, kind, text, c, cx)
}
fn copy_control(
    status: Entity<u64>,
    receipt: bool,
    kind: CopyKind,
    text: SharedString,
    c: Colors,
    cx: &App,
) -> Stateful<Div> {
    let copied = *status.read(cx) != 0;
    let color = if copied { c.done } else { c.sub };
    let hint = tr(if copied { "copied" } else { "copy" });
    let part = row()
        .id("copy")
        .key_button(c.focus())
        .aria_label(hint.clone())
        .cursor_pointer()
        .justify_center()
        .rounded(px(7.))
        .hover(move |v| v.bg(c.selected))
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
            status.update(cx, |counter, cx| {
                *counter += 1;
                let target = *counter;
                cx.notify();
                cx.spawn(async move |state, cx| {
                    cx.background_executor().timer(Duration::from_secs(2)).await;
                    let _ = state.update(cx, |counter, cx| {
                        if *counter == target {
                            *counter = 0;
                            cx.notify()
                        }
                    });
                })
                .detach()
            })
        });
    if matches!(kind, CopyKind::Code) {
        return part
            .px(px(8.))
            .py(px(3.))
            .child(label(hint, ty::META, color));
    }
    let user = matches!(kind, CopyKind::Question);
    part.size(px(28.))
        .flex_none()
        .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(hint.clone()).build(w, cx))
        .when(user && !copied && !receipt, question_hover)
        .child(icon(
            if copied { "check" } else { "copy" },
            if user { 14. } else { 17. },
            color,
        ))
}
