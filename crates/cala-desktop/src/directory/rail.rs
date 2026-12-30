//! Fullscreen topic navigation shares the board tree and session directory.
//! Keep its scroll, search and expansion local while moving between siblings.
use super::*;

pub(super) const ROW_HEIGHT: f32 = 48.;
pub(super) const ROW_GAP: f32 = 5.;

#[derive(Default)]
pub(crate) struct SessionRail {
    topic: String,
    current: String,
    width: f32,
    closed: bool,
    tight: bool,
    auto_closed: bool,
    tree: Option<Stack>,
    pub(super) directory: Option<Directory>,
    keyboard: Option<(String, FocusHandle)>,
    expanded: HashSet<String>,
}

impl<'a> race::Round<'a> {
    fn rail_entries(&self) -> impl Iterator<Item = (usize, &'a Value)> {
        self.groups
            .iter()
            .enumerate()
            .filter(|(index, _)| !self.decided || self.continuation != Some(*index))
            .map(|(index, group)| (index, group.attention().unwrap_or(group.root)))
    }
}

impl SessionRail {
    fn filtered(&self, cx: &App) -> Option<&Directory> {
        self.directory
            .as_ref()
            .filter(|d| d.filter != 0 || !d.field.read(cx).value().trim().is_empty())
    }

    pub(crate) fn list(&self, cx: &App) -> Option<&ListState> {
        self.filtered(cx)
            .map(|d| &d.list)
            .or_else(|| self.tree.as_ref().map(|s| &s.list))
    }

    pub(crate) const MIN: f32 = 188.;
    pub(crate) const MAX: f32 = 300.;

    pub(crate) fn clamp_width(width: f32) -> f32 {
        width.round().clamp(Self::MIN, Self::MAX)
    }

    fn preferred_width(width: Option<f32>) -> f32 {
        Self::clamp_width(width.unwrap_or(240.))
    }

    pub(crate) fn open(&self) -> bool {
        !self.auto_closed && !self.closed
    }

    fn layout(&mut self, full: bool, tight: bool, width: Option<f32>) {
        // An explicit expansion in a tight workspace lasts until the next transition.
        if self.tight != tight {
            self.auto_closed = tight;
            self.tight = tight;
        }
        self.width = if full && self.open() {
            Self::preferred_width(width)
        } else {
            0.
        };
    }

    fn toggle(&mut self) {
        self.closed = self.open();
        self.auto_closed = false;
    }

    fn rebuild_tree(&mut self, board: &Board) {
        let topic = board.topic(&self.topic);
        let s = self.tree.get_or_insert_with(|| Stack {
            rows: Vec::new(),
            hovered: false,
            list: ListState::new(0, ListAlignment::Top, px(120.)),
        });
        let held = if s.held() { &s.rows[..] } else { &[] };
        let rows = Plan::make(board, topic, &self.expanded, held).rows;
        if s.rows != rows {
            let prefix = s.rows.iter().zip(&rows).take_while(|(a, b)| a == b).count();
            s.list.splice(prefix..s.rows.len(), rows.len() - prefix);
            s.rows = rows;
        }
        s.list.remeasure();
    }

    pub(super) fn refresh(&mut self, board: &Board, cx: &App) {
        if self.topic.is_empty() {
            return;
        }
        self.rebuild_tree(board);
        if let Some(d) = &mut self.directory {
            d.index(board);
            d.filter(&d.field.read(cx).value(), Some(&self.current));
        }
    }

    fn reveal(&mut self, board: &Board) {
        let topic = board.topic(&self.topic);
        let host = owner(&self.topic);
        let mut ancestor = parent(board.task(&self.current));
        let mut opened = false;
        while !ancestor.is_empty() {
            let id = forms::qualified(&host, &ancestor);
            if !self.expanded.insert(id.clone()) {
                break;
            }
            opened = true;
            ancestor = parent(board.task(&id));
        }
        if opened || self.tree.is_none() {
            self.rebuild_tree(board);
        }
        if let Some(tree) = &self.tree
            && let Some(index) = tree.rows.iter().position(|row| {
                row.key == self.current
                    || row.round.is_some_and(|i| {
                        board
                            .round(topic, &topic["races"][i])
                            .groups
                            .iter()
                            .any(|g| g.members().any(|t| t.s("id") == self.current))
                    })
            })
        {
            tree.list.scroll_to_reveal_item(index);
        }
    }
}

impl Cala {
    pub(crate) fn empty_topic_visible(&self) -> bool {
        self.chat.is_none() && !self.rail.topic.is_empty() && self.rail.current.is_empty()
    }

    pub(crate) fn clear_topic_rail(&mut self) {
        self.rail = SessionRail {
            closed: self.rail.closed,
            ..Default::default()
        };
    }

    pub(crate) fn open_empty_topic(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        self.close_chat(cx);
        self.dismiss(w, cx);
        self.clear_topic_rail();
        self.rail.topic = id.to_owned();
        self.focus.focus(w, cx);
        cx.notify()
    }

    pub(crate) fn close_topic_rail(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.empty_topic_visible() {
            self.clear_topic_rail();
            self.focus.focus(w, cx);
            cx.notify()
        } else {
            self.release_child(cx);
            if let Some(ch) = &mut self.chat {
                ch.related.path.clear()
            }
            self.leave_session(w, cx);
        }
    }

    pub(crate) fn empty_topic_view(&self, cx: &Cx) -> Div {
        let id = self.rail.topic.clone();
        let topic = self.board.topic(&id);
        let c = self.colors;
        col()
            .size_full()
            .pl(px(self.session_rail_width()))
            .bg(c.surface)
            .items_center()
            .justify_center()
            .gap(px(14.))
            .child(
                label(title(topic).to_owned(), ty::LARGE_TITLE, c.text)
                    .max_w(px(360.))
                    .text_center(),
            )
            .child(button(
                "empty-topic-add",
                tr("addTask"),
                true,
                c,
                cx,
                move |a, w, cx| a.add_task(&id, w, cx),
            ))
    }

    pub(super) fn refresh_topic_rail(&mut self, w: &mut Window, cx: &mut Cx) {
        self.parked_terminals
            .retain(|id, _| !self.board.task(id).is_null());
        if self.rail.topic.is_empty() {
            return;
        }
        let topic = self.board.topic(&self.rail.topic);
        if topic.is_null() || topic.s("status") == "archived" {
            self.close_chat(cx);
            self.clear_topic_rail();
        } else if self.empty_topic_visible()
            || (!self.rail.current.is_empty() && self.board.task(&self.rail.current).is_null())
        {
            let id = self.rail.topic.clone();
            if self.board.topic_session(topic).is_some() || !self.empty_topic_visible() {
                self.open_topic_fullscreen(&id, w, cx)
            }
        }
        self.rail.refresh(&self.board, cx)
    }

    pub(crate) fn after_session_delete(&mut self, ids: &[String], w: &mut Window, cx: &mut Cx) {
        if self.main_chat().is_some_and(|ch| ids.contains(&ch.id)) {
            let ch = self.main_chat().unwrap();
            let topic_id = self.board.task(&ch.id).s("topic_id").to_string();
            let next = ch.full.then(|| {
                self.board
                    .remaining_session(self.board.topic(&topic_id), ids)
                    .map(|t| t.s("id").to_owned())
            });
            match next {
                Some(Some(target)) => {
                    self.detach_chat(cx);
                    self.open_race_chat(&target, w, cx)
                }
                Some(None) => self.open_empty_topic(&topic_id, w, cx),
                None => {
                    self.close_chat(cx);
                    self.clear_topic_rail()
                }
            }
        } else if self.child_chat().is_some_and(|ch| ids.contains(&ch.id)) {
            self.close_child(w, cx)
        }
        if let Some(ch) = self.chat.as_mut() {
            ch.related.path.retain(|id| !ids.contains(id))
        }
        for id in ids {
            self.expanded.remove(id);
            self.parked_terminals.remove(id);
            self.side_questions.remove(id);
            self.queries.remove(&format!("side:{id}"));
            self.prefs.side_tabs.remove(id);
            self.prefs.reading.remove(id);
            self.prefs.tabs.remove(id);
            self.prefs.active_file.remove(id);
            self.prefs.unknown.remove(id);
        }
        self.prefs.pane_layouts.retain(|key, _| {
            key.rsplit_once('/')
                .is_none_or(|(task, _)| ids.iter().all(|id| id != task))
        });
        self.prefs.queue.retain(|m| !ids.contains(&m.task));
        self.prefs.save();
        cx.notify()
    }

    pub(crate) fn session_rail_width(&self) -> f32 {
        self.rail.width
    }

    pub(crate) fn toggle_session_rail(&mut self, cx: &mut Cx) {
        self.rail.toggle();
        cx.notify()
    }

    pub(crate) fn sync_session_rail(&mut self, w: &mut Window, cx: &mut Cx) {
        let empty = self.empty_topic_visible();
        let full = self.page == Page::Board
            && (empty || self.main_chat().is_some_and(|ch| ch.full))
            && !self.full_bot();
        let active = full && !self.comparing();
        let width = self.workspace_width(w);
        let inspecting = self.chat.as_ref().is_some_and(|ch| ch.related.inspecting());
        let enabled = active
            && !inspecting
            && self.split.is_none()
            && self
                .chat
                .as_ref()
                .and_then(|ch| self.parked_terminals.get(&ch.id))
                .map_or(
                    width >= 1000. && self.prefs.topic_explorer_open.unwrap_or(true),
                    |tabs| tabs.visible,
                );
        self.sync_default_explorer(enabled, w, cx);
        let tools = self
            .chat
            .as_ref()
            .is_some_and(|ch| ch.show_tools && !ch.tools.tabs.is_empty());
        let tight = (tools || self.split.is_some() || inspecting) && width < 1140.;
        let previous = self.rail.width;
        self.rail.layout(active, tight, self.prefs.topic_rail_width);
        // The list slides at its natural width. All adjacent panes use the
        // same visible inset, including when a toggle reverses mid-flight.
        if active && !empty {
            let openness = gpui_base::transition(
                "session-rail",
                f32::from(self.rail.width > 0.),
                gpui_base::Transition::new(Duration::from_millis(180)),
                w,
                cx,
            );
            self.rail.width = openness * SessionRail::preferred_width(self.prefs.topic_rail_width);
        }
        if previous != self.rail.width {
            if let Some(ch) = self.main_chat() {
                ch.list.remeasure()
            }
            if let Some(ch) = self.child_chat() {
                ch.list.remeasure()
            }
            self.chat_layer.update(cx, |_, cx| cx.notify());
        }
        if !full {
            if !self.rail.topic.is_empty() {
                self.clear_topic_rail();
            }
            return;
        }
        if empty {
            self.rail.width = SessionRail::preferred_width(self.prefs.topic_rail_width);
        } else if active {
            let id = &self.main_chat().unwrap().id;
            let topic = self.board.task(id).s("topic_id");
            if self.rail.current != *id || topic != self.rail.topic {
                let id = id.clone();
                if self.rail.topic != topic {
                    self.rail.topic = topic.into();
                    self.rail.tree = None;
                    self.rail.directory = None;
                    self.rail.keyboard = None;
                    self.rail.expanded.clear();
                }
                self.rail.current = id;
                self.rail.reveal(&self.board);
            }
        } else {
            return;
        }
        if self.rail.directory.is_none() {
            self.rail.directory = Some(Directory::new(
                DirectoryHost::Rail,
                self.rail.topic.clone(),
                &self.board,
                w,
                cx,
            ));
        }
    }

    // Resolve the visible order on a key press, not on every paint. A single
    // focus handle can follow a session beyond the virtual list's viewport.
    fn rail_key(&mut self, id: &str, key: &str, w: &mut Window, cx: &mut Cx) {
        if !matches!(key, "up" | "down") {
            return;
        }
        let mut targets = Vec::new();
        let list = if let Some(d) = self.rail.filtered(cx) {
            targets.extend(d.shown.iter().map(|&i| d.rows[i].id.as_str()).enumerate());
            &d.list
        } else if let Some(tree) = &self.rail.tree {
            let topic = self.board.topic(&self.rail.topic);
            for (i, row) in tree.rows.iter().enumerate() {
                let Some(round) = row.round else {
                    targets.push((i, row.key.as_str()));
                    continue;
                };
                let round = self.board.round(topic, &topic["races"][round]);
                if round.decided {
                    if let Some(chosen) = round.continuation {
                        targets.push((i, round.groups[chosen].root.s("id")));
                    }
                    if !self.rail.expanded.contains(&row.key) {
                        continue;
                    }
                }
                targets.extend(round.rail_entries().map(|(_, t)| (i, t.s("id"))));
            }
            &tree.list
        } else {
            return;
        };
        let Some(index) = targets.iter().position(|(_, task)| *task == id) else {
            return;
        };
        let delta = if key == "up" { targets.len() - 1 } else { 1 };
        let (row, next) = targets[(index + delta) % targets.len()];
        list.scroll_to_reveal_item(row);
        let handle = cx.focus_handle().tab_stop(true);
        handle.focus(w, cx);
        self.rail.keyboard = Some((next.to_owned(), handle));
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }

    fn rail_expand(&mut self, key: &str, cx: &mut Cx) {
        if !self.rail.expanded.remove(key) {
            self.rail.expanded.insert(key.to_string());
        }
        self.rail.rebuild_tree(&self.board);
        cx.notify()
    }

    pub(crate) fn clear_rail_search(&self, w: &mut Window, cx: &mut Cx) -> bool {
        let Some(d) = &self.rail.directory else {
            return false;
        };
        let field = d.field.read(cx);
        if self.rail.width == 0.
            || !field.focus_handle(cx).is_focused(w)
            || field.is_composing()
            || field.value().is_empty()
        {
            return false;
        }
        // Use the same edit as the clear button so Change refreshes the results.
        d.field.update(cx, |input, cx| input.clean(w, cx));
        true
    }

    fn rail_search(&self, d: &Directory, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let selected = d.field.focus_handle(cx).is_focused(w);
        col()
            .flex_none()
            .px(px(8.))
            .pt(px(8.))
            .border_b_1()
            .border_color(c.line)
            .pb(px(6.))
            .gap(px(6.))
            .child(
                row()
                    .h(px(28.))
                    .gap(px(6.))
                    .px(px(7.))
                    .bg(if selected {
                        c.card
                    } else {
                        c.control_surface()
                    })
                    .rounded(px(7.))
                    .border_1()
                    .border_color(if selected { c.accent } else { c.line })
                    .child(icon("search", 13., c.sub))
                    .child(
                        Input::new(&d.field)
                            .aria_label(tr("searchSessions"))
                            .flex_1()
                            .p_0()
                            .appearance(false)
                            .focus_bordered(false)
                            .text_size(ty::CONTROL.size())
                            .bordered(false)
                            .cleanable(true),
                    ),
            )
            .child(d.filters(c, cx))
    }

    fn rail_task(
        &self,
        t: &Value,
        result: Option<&ResultRow>,
        entry: Option<usize>,
        cx: &Cx,
    ) -> Div {
        let c = self.colors;
        let id = t.s("id");
        let current = id == self.rail.current;
        let unread = !current && unread(t);
        let alert = if result.is_none() && t.s("race_state") != "inactive" {
            cards::Attention::new(t, &self.board)
        } else {
            None
        };
        let attention = alert.is_some() || result.is_some_and(|r| r.filter == 1);
        let (glyph, tone) = if let Some(r) = result {
            let (icon, color) = r.style(t, c);
            (icon, if r.filter == 2 { c.work } else { color })
        } else if let Some(a) = &alert {
            (a.icon, a.color(c))
        } else {
            let (icon, _, color) = cards::task_style(t, c);
            (
                if t.yes("orchestrate") {
                    "users-round"
                } else {
                    icon
                },
                color,
            )
        };
        let name = result
            .map(|r| r.name.clone())
            .unwrap_or_else(|| session_heading(t, self.board.topic(&self.rail.topic), entry));
        let config = cards::config(t);
        let agent = first(config.s("agent"), t["session"].s("agent"));
        let info = if let Some(r) = result {
            r.subtitle(t)
        } else if let Some(a) = &alert {
            if a.issue
                && let preview = cards::task_summary(t)
                && !preview.is_empty()
            {
                preview
            } else {
                a.label.clone()
            }
        } else if status(t) == "running"
            && let preview = cards::task_summary(t)
            && !preview.is_empty()
        {
            preview
        } else {
            let model = match config.s("model") {
                "" | "default" => agent_name(agent),
                name => name,
            };
            let effort = cards::effort_label(config);
            if effort.is_empty() {
                model.to_owned()
            } else {
                format!("{model} · {effort}")
            }
        };
        let target = id.to_string();
        let menu = id.to_string();
        let keyboard = self.rail.keyboard.as_ref().filter(|(task, _)| task == id);
        let key_target = id.to_string();
        let item = action(format!("rail-session-{id}"), cx, move |a, w, cx| {
            if a.rail.current != target {
                a.open_race_chat(&target, w, cx)
            }
        })
        .min_w_0()
        .flex_1()
        .h_full()
        .px(px(8.))
        .gap(px(5.))
        .aria_label(name.clone())
        .aria_selected(current)
        .when_some(keyboard, |v, (_, handle)| v.track_focus(handle))
        .on_key_down(cx.listener(move |a, e: &KeyDownEvent, w, cx| {
            a.rail_key(&key_target, &e.keystroke.key, w, cx)
        }))
        .child(
            col()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(
                    row()
                        .h(px(17.))
                        .gap(px(6.))
                        .when_some(entry, |v, i| {
                            v.child(
                                label(race::letter(i), ty::META_ACTION, tone)
                                    .min_w(px(13.))
                                    .text_center(),
                            )
                        })
                        .when(entry.is_none(), |v| v.child(icon(glyph, 13., tone)))
                        .when(result.is_none(), |v| v.pr(px(20.)))
                        .child(
                            label(name, ty::LIST_DETAIL, c.text)
                                .flex_1()
                                .min_w_0()
                                .font_weight(if current || unread {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                }),
                        )
                        .when(unread, |v| {
                            v.child(
                                div()
                                    .size(px(6.))
                                    .flex_none()
                                    .rounded_full()
                                    .bg(cards::unread_color(c)),
                            )
                        }),
                )
                .child(
                    row()
                        .pl(px(19.))
                        .gap(px(4.))
                        .when(result.is_none() && alert.is_none(), |v| {
                            v.child(agent_mark(agent, 12., Colors { text: c.sub, ..c }))
                        })
                        .child(
                            label(
                                info,
                                ty::LIST_META,
                                if alert.is_some() { tone } else { c.sub },
                            )
                            .when(alert.is_some(), |v| v.font_weight(FontWeight::MEDIUM))
                            .flex_1()
                            .min_w_0(),
                        )
                        .when_some(alert.as_ref().and_then(|a| a.wait), |v, ms| {
                            v.child(
                                label(duration(ms), ty::META, tone)
                                    .flex_none()
                                    .opacity(0.85)
                                    .font_features(tabular_numbers()),
                            )
                        })
                        .when(alert.is_some(), |v| v.child(icon("arrow-right", 11., tone))),
                ),
        );
        row()
            .h(px(ROW_HEIGHT))
            .relative()
            .w_full()
            .rounded(px(8.))
            .group("rail-row")
            .hover(move |s| s.bg(c.weak))
            .when(attention, |v| {
                v.bg(c
                    .card
                    .blend(tone.opacity(if alert.as_ref().is_some_and(|a| a.issue) {
                        0.07
                    } else {
                        0.09
                    })))
            })
            .when(current || unread, |v| {
                let stripe = if unread {
                    cards::unread_color(c)
                } else {
                    c.accent
                };
                let surface = if unread {
                    c.card
                        .blend(stripe.opacity(if c.dark { 0.10 } else { 0.06 }))
                } else if c.dark {
                    rgb(0x24252c).into()
                } else {
                    c.card
                };
                v.bg(surface)
                    .border_1()
                    .border_color(if unread {
                        stripe.opacity(if c.dark { 0.26 } else { 0.22 })
                    } else {
                        c.line
                    })
                    .when(current, |v| v.shadow_xs())
                    .overflow_hidden()
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(8.))
                            .border_l(px(2.5))
                            .border_color(stripe),
                    )
            })
            .child(self.task_context(item, t, cx))
            .when(result.is_none(), |v| {
                v.child(
                    trigger(format!("rail-actions-{id}"), cx, move |a, w, cx| {
                        a.show(Panel::Task(menu.clone()), w, cx)
                    })
                    .tool_label(tr("sessionActions"))
                    .absolute()
                    .top(px(5.))
                    .right(px(4.))
                    .size(px(22.))
                    .rounded(px(5.))
                    .justify_center()
                    .hover(move |s| s.bg(c.seam))
                    .opacity(0.)
                    .group_hover("rail-row", |s| s.opacity(1.))
                    .focus(|s| s.opacity(1.))
                    .child(icon("ellipsis", 14., c.sub)),
                )
            })
    }

    fn rail_round(&self, row_data: &Row, i: usize, cx: &Cx) -> Div {
        let c = self.colors;
        let topic = self.board.topic(&self.rail.topic);
        let record = &topic["races"][i];
        let round = self.board.round(topic, record);
        let active = round
            .groups
            .iter()
            .position(|g| g.members().any(|t| t.s("id") == self.rail.current));
        let label_key = if record.s("kind") == "worker" {
            "workerRace"
        } else {
            "race"
        };
        let mut block = col().gap(px(3.)).w_full();
        if round.decided {
            let key = row_data.key.clone();
            let open = self.rail.expanded.contains(&key);
            if let Some(index) = round.continuation {
                block =
                    block.child(self.rail_task(round.groups[index].root, None, Some(index), cx));
            }
            let picked = record["roots"]
                .items()
                .iter()
                .position(|v| v.as_str() == Some(record.s("decision")));
            let decision = picked.map_or_else(
                || tr("noSelection"),
                |i| format!("{} {}", tr("selected"), race::letter(i)),
            );
            block = block.child(
                action(format!("rail-history-{key}"), cx, move |a, _, cx| {
                    a.rail_expand(&key, cx)
                })
                .h(px(28.))
                .px(px(8.))
                .rounded(px(6.))
                .gap(px(5.))
                .hover(move |s| s.bg(c.selected))
                .child(icon("trophy", 12., c.sub))
                .child(label(tr(label_key), ty::META, c.sub).flex_1())
                .child(label(decision, ty::META, c.sub))
                .child(icon(
                    if open {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    13.,
                    c.sub,
                )),
            );
            if !open {
                return block;
            }
        } else if let Some(target) = round.groups.get(active.unwrap_or(0)) {
            let key = target.root.s("id").to_owned();
            let done = round.groups.iter().filter(|g| g.complete()).count();
            let total = round.groups.len();
            let tone = if round.needs_decision {
                c.attention
            } else {
                c.sub
            };
            let checks = key.clone();
            block = block
                .px(px(6.))
                .py(px(5.))
                .rounded(px(9.))
                .border_1()
                .border_color(c.seam)
                .child(
                    row()
                        .gap(px(5.))
                        .h(px(24.))
                        .child(icon("trophy", 13., tone))
                        .child(label(tr(label_key), ty::CONTROL_ACTION, c.text).flex_1())
                        .child(label(format!("{done}/{total}"), ty::META, tone))
                        .child(
                            action(format!("rail-compare-{key}"), cx, move |a, w, cx| {
                                a.open_race_compare(&key, w, cx)
                            })
                            .px(px(5.))
                            .h(px(22.))
                            .rounded(px(6.))
                            .hover(move |s| s.bg(c.selected))
                            .child(label(
                                tr("compareRace"),
                                ty::META,
                                c.info,
                            )),
                        ),
                );
            if let Some(plan) = &round.acceptance {
                let passed = round
                    .groups
                    .iter()
                    .filter(|g| race::check_state(plan, g.root.s("id")) == "passed")
                    .count();
                block = block.child(
                    action(format!("rail-checks-{checks}"), cx, move |a, w, cx| {
                        a.open_race_checks(&checks, w, cx)
                    })
                    .h(px(23.))
                    .rounded(px(5.))
                    .gap(px(6.))
                    .px(px(7.))
                    .bg(c.weak)
                    .child(icon("list-checks", 12., c.sub))
                    .child(label(
                        format!("{} · {passed}/{total}", tr("acceptance")),
                        ty::META,
                        c.sub,
                    ))
                    .child(icon("chevron-right", 12., c.sub)),
                );
            }
        }
        for (index, task) in round.rail_entries() {
            block = block.child(self.rail_task(task, None, Some(index), cx));
        }
        block
    }

    fn rail_item(&self, i: usize, filtered: bool, cx: &Cx) -> Div {
        if filtered {
            let Some(d) = &self.rail.directory else {
                return div();
            };
            let Some(row) = d.shown.get(i).and_then(|index| d.rows.get(*index)) else {
                return div();
            };
            // The virtual list measures the root box without its outer margins.
            return col().pb(px(ROW_GAP)).child(self.rail_task(
                self.board.task(&row.id),
                Some(row),
                None,
                cx,
            ));
        }
        let Some(r) = self.rail.tree.as_ref().and_then(|s| s.rows.get(i)) else {
            return div();
        };
        let c = self.colors;
        let mut unit = col().pb(px(ROW_GAP)).pl(px(13. * r.depth.min(4) as f32));
        if let Some(k) = r.round {
            return unit.child(self.rail_round(r, k, cx));
        }
        unit = unit.child(self.rail_task(self.board.task(&r.key), None, None, cx));
        if r.has_children {
            let key = r.key.clone();
            let expanded = self.rail.expanded.contains(&key);
            unit = unit.child(
                action(format!("rail-children-{key}"), cx, move |a, _, cx| {
                    a.rail_expand(&key, cx)
                })
                .ml(px(18.))
                .gap(px(5.))
                .rounded(px(6.))
                .px(px(8.))
                .h(px(26.))
                .hover(move |s| s.bg(c.selected))
                .child(icon("users-round", 13., c.sub))
                .child(label(tr("subSessions"), ty::META, c.sub))
                .when(r.count > 0, |v| {
                    v.child(label(format!("{}/{}", r.done, r.count), ty::META, c.sub))
                })
                .child(spacer())
                .child(icon(
                    if expanded {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    13.,
                    c.sub,
                )),
            );
            if !expanded && let Some(target) = r.pending.clone() {
                let task = self.board.task(&target);
                unit = unit.child(
                    action(format!("rail-pending-{target}"), cx, move |a, w, cx| {
                        a.open_session(&target, true, w, cx)
                    })
                    .ml(px(18.))
                    .gap(px(5.))
                    .rounded(px(6.))
                    .px(px(8.))
                    .h(px(24.))
                    .bg(c.attention.opacity(0.1))
                    .child(icon("diamond", 12., c.attention))
                    .child(
                        label(
                            first(task["attention"].s("title"), title(task)).to_string(),
                            ty::META,
                            c.attention,
                        )
                        .flex_1(),
                    )
                    .child(icon("arrow-right", 12., c.attention)),
                );
            }
        }
        if r.has_children {
            return panels::context_actions(unit, Panel::Task(r.key.clone()), cx);
        }
        unit
    }

    pub(crate) fn session_rail(&self, w: &mut Window, cx: &mut Cx) -> Div {
        let c = self.colors;
        let rail = &self.rail;
        let width = SessionRail::preferred_width(self.prefs.topic_rail_width);
        let topic = self.board.topic(&rail.topic);
        let project = self.board.project(topic.s("project_id"));
        let (tasks, show_progress) = self.board.card_tasks(topic);
        let schedules =
            topic.n("schedule_count") + tasks.iter().map(|t| t.n("schedule_count")).sum::<i64>();
        let add = rail.topic.clone();
        let menu = rail.topic.clone();
        let bar = row()
            .pl(px(8.))
            .pr(px(6.))
            .gap(px(3.))
            .h(px(48.))
            .border_b_1()
            .border_color(c.line)
            .flex_none()
            .child(
                tool("rail-back", "arrow-left", c, cx, |a, w, cx| {
                    a.close_topic_rail(w, cx)
                })
                .tool_label(tr("backToBoard")),
            )
            .child(row().flex_1().min_w_0().when(!project.is_null(), |v| {
                v.child(
                    row()
                        .px(px(7.))
                        .py(px(3.))
                        .rounded(px(6.))
                        .gap(px(5.))
                        .min_w_0()
                        .bg(c.selected.opacity(0.72))
                        .when(project.s("icon").is_empty(), |v| {
                            v.child(icon("folder", 13., c.sub))
                        })
                        .when(!project.s("icon").is_empty(), |v| {
                            v.child(
                                label(project.s("icon").to_string(), ty::CONTROL_VALUE, c.sub)
                                    .flex_none(),
                            )
                        })
                        .child(label(self.project_label(project), ty::TAB_COUNT, c.sub)),
                )
            }))
            .when(schedules > 0, |v| {
                v.child(self.schedule_button(&rail.topic, true, schedules, cx))
            })
            .child(
                tool_sized("rail-add", "plus", 15., c, cx, move |a, w, cx| {
                    a.add_task(&add, w, cx)
                })
                .size(px(26.))
                .tool_label(tr("addTask")),
            )
            .child(
                trigger("rail-menu", cx, move |a, w, cx| {
                    a.show(Panel::Topic(menu.clone()), w, cx)
                })
                .tool_label(tr("topicActions"))
                .size(px(26.))
                .rounded(px(7.))
                .justify_center()
                .hover(move |s| s.bg(c.selected))
                .child(icon("ellipsis", 15., c.sub)),
            );
        let bar = panels::context_actions(bar, Panel::Topic(rail.topic.clone()), cx);
        let mut header = col()
            .flex_none()
            .pt(px(10.))
            .px(px(10.))
            .pb(px(8.))
            .gap(px(7.))
            .border_b_1()
            .border_color(c.line)
            .child(
                row()
                    .gap(px(5.))
                    .child(
                        selectable_label(
                            "rail-title",
                            title(topic).to_string(),
                            ty::PANEL_ROW,
                            c.text,
                        )
                        .flex_1()
                        .min_w_0()
                        .font_weight(FontWeight::SEMIBOLD),
                    )
                    .when(show_progress, |v| {
                        let done = tasks.iter().filter(|t| status(t) == "completed").count();
                        v.child(
                            row()
                                .gap(px(3.))
                                .flex_none()
                                .child(icon("list-checks", 12., c.sub))
                                .child(label(format!("{done}/{}", tasks.len()), ty::META, c.sub)),
                        )
                    }),
            );
        header = panels::context_actions(header, Panel::Topic(rail.topic.clone()), cx);
        let git = &topic["git"];
        let sources = self.topic_source_line(topic, cx);
        if !matches!(git.s("state"), "" | "checking") || sources.is_some() {
            let mut strip = col().items_start().gap(px(6.)).overflow_hidden();
            if !matches!(git.s("state"), "" | "checking") {
                let text = navigation::git_detail(git);
                let target = tasks
                    .iter()
                    .find(|t| status(t) == "completed")
                    .map(|t| t.s("id").to_owned());
                let tone = match git.s("state") {
                    "merged" => c.done,

                    _ => c.sub,
                };
                let detail = label(text, ty::META_VALUE, tone);
                strip = if let Some(id) = target {
                    strip.child(
                        trigger("rail-git", cx, move |a, w, cx| {
                            a.show(Panel::Git(id.clone()), w, cx)
                        })
                        .rounded(px(6.))
                        .px(px(7.))
                        .h(px(20.))
                        .gap(px(3.))
                        .min_w_0()
                        .bg(tone.opacity(0.10))
                        .hover(move |s| s.bg(c.selected))
                        .child(detail)
                        .child(icon("chevron-down", 11., c.sub)),
                    )
                } else {
                    strip.child(detail)
                };
            }
            header = header.child(strip.children(sources));
        }
        let filtered = rail.filtered(cx);
        let filtering = filtered.is_some();
        let mut content = col().relative().flex_1().min_h_0().p(px(8.));
        if filtered.is_some_and(|d| d.shown.is_empty()) {
            content = content.items_center().pt(px(28.)).child(label(
                tr("noResults"),
                ty::CONTROL,
                c.muted,
            ));
        } else if self.empty_topic_visible() {
            let topic = rail.topic.clone();
            content = content.items_center().pt(px(28.)).child(
                action("rail-empty-add", cx, move |a, w, cx| {
                    a.add_task(&topic, w, cx)
                })
                .aria_label(tr("addTask"))
                .h(px(38.))
                .px(px(16.))
                .gap(px(5.))
                .border_1()
                .border_color(c.seam)
                .bg(c.card)
                .shadow_xs()
                .rounded(px(8.))
                .hover(move |s| s.bg(c.weak))
                .child(icon("plus", 14., c.text))
                .child(label(tr("addTask"), ty::CONTROL, c.text)),
            );
        } else if let Some(state) = rail.list(cx) {
            content = content
                .child(
                    list(
                        state.clone(),
                        cx.processor(move |a, i: usize, _, cx| {
                            a.rail_item(i, filtering, cx)
                                .w(px(width - 16.))
                                .into_any_element()
                        }),
                    )
                    .flex_1()
                    .w_full(),
                )
                .vertical_scrollbar(state);
        }
        let device = &topic["device"];
        let muted = if device.s("state") == "offline" {
            c.red
        } else {
            c.sub
        };
        let footer =
            row()
                .h(px(36.))
                .flex_none()
                .border_t_1()
                .border_color(c.line)
                .px(px(12.))
                .gap(px(9.))
                .child(row().flex_1().min_w_0().gap(px(4.)).when(
                    !device.s("name").is_empty(),
                    |v| {
                        v.child(icon("monitor", 12., muted))
                            .child(label(device.s("name").to_string(), ty::META, muted).flex_1())
                    },
                ))
                .when_some(topic["timing"]["elapsed_ms"].as_i64(), |v, n| {
                    v.child(
                        row()
                            .gap(px(4.))
                            .child(icon("clock", 12., c.sub))
                            .child(label(duration(n), ty::META, c.sub)),
                    )
                })
                .when_some(topic["usage"]["total_tokens"].as_i64(), |v, n| {
                    v.child(
                        row()
                            .gap(px(4.))
                            .child(icon("coins", 12., c.sub))
                            .child(label(extensions::compact(n), ty::META, c.sub)),
                    )
                });
        col()
            .absolute()
            .left(px(rail.width - width))
            .top_0()
            .bottom_0()
            .w(px(width))
            .occlude()
            .bg(c.panel)
            .child(bar)
            .child(header)
            .when_some(rail.directory.as_ref(), |v, d| {
                v.child(self.rail_search(d, w, cx))
            })
            .child(
                content
                    .id("rail-scroll")
                    .on_hover(cx.listener(|a, on: &bool, _, cx| {
                        if let Some(tree) = a.rail.tree.as_mut() {
                            tree.hovered = *on;
                            if !tree.held() {
                                a.rail.rebuild_tree(&a.board);
                                cx.notify()
                            }
                        }
                    })),
            )
            .child(footer)
            .child(
                self.splitter(tools::Resize::Rail, w, cx)
                    .absolute()
                    .right_0()
                    .top_0()
                    .bottom_0(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::SessionRail;
    #[test]
    fn explicit_visibility_overrides_tight_layout_and_survives_session_changes() {
        let mut rail = SessionRail::default();
        rail.layout(true, false, None);
        assert_eq!(rail.width, 240.);
        rail.layout(true, true, None);
        assert_eq!(rail.width, 0.);
        rail.toggle();
        rail.layout(true, true, Some(165.));
        assert_eq!(rail.width, 188.);
        rail.toggle();
        rail.layout(true, false, None);
        assert_eq!(rail.width, 0.);
        rail.toggle();
        rail.layout(true, false, Some(380.));
        assert_eq!(rail.width, 300.);
        rail.layout(false, false, None);
        assert_eq!(rail.width, 0.);
    }
}
