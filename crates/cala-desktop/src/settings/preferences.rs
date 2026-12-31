use super::*;

#[derive(Default)]
pub(super) struct Keys {
    pub(super) by_key: bool,
    pub(super) recorded: String,
    last: Modifiers,
    pub(super) active: Option<usize>,
    pub(super) choices: ScrollHandle,
}
// ChoicePicker limits a popup to half the window and a whole number of rows.
const CHOICE_ROW: f32 = 38.;
fn choice_rows(anchor: Bounds<Pixels>, height: Pixels, count: usize) -> (bool, usize) {
    let below = height - anchor.bottom();
    let above = anchor.top() > below && below < px(24. + CHOICE_ROW * count as f32);
    let room = if above { anchor.top() } else { below };
    let available = f32::from((room - px(14.)).min(height * 0.5));
    (
        above,
        (((available - 12.) / CHOICE_ROW).floor() as usize).max(1),
    )
}
fn choice_text(id: &str, key: &str) -> String {
    match id {
        "mergedBranchExpiry" if key == "0" => tr("expiryNever"),
        "mergedBranchExpiry" => tr("expiryAfterDays").replace("{days}", key),
        "language" => language(key),
        "terminalTheme" if key.is_empty() => tr("followCala"),
        "terminalTheme" => key.to_owned(),
        "chatFontSize" => format!("{key} px"),
        "dockIcon" => tr(key),
        "completedFormat" => tr(match key {
            "relative" => "completedFormatRelative",
            "hybrid" => "completedFormatHybrid",
            _ => "completedFormatCalendar",
        }),
        "sendWhileRunning" => tr(if key == "queue" {
            "queueAfterThisTurn"
        } else {
            "steerSendNow"
        }),
        _ => shortcuts::display(id, key),
    }
}
pub(crate) fn options(id: &str) -> Vec<&'static str> {
    match id {
        "mergedBranchExpiry" => vec!["0", "3", "7", "14", "30"],
        "language" => LANGS.iter().map(|(code, _)| *code).collect(),
        "dockIcon" => vec!["light", "dark"],
        "completedFormat" => vec!["calendar", "relative", "hybrid"],
        "chatFontSize" => vec!["13", "14", "15", "16", "17", "18", "20"],
        "sendWhileRunning" => vec!["steer", "queue"],
        "terminalTheme" => vec![
            "",
            "Tokyo Night",
            "One Dark",
            "Solarized Light",
            "Catppuccin Mocha",
            "Catppuccin Latte",
        ],
        _ => shortcuts::find(id).map_or_else(Vec::new, |b| b.choices.to_vec()),
    }
}
fn content(id: &str, value: &str, text: String, menu: bool, c: Colors) -> Div {
    let mut line = row().gap(px(10.)).flex_1().min_w_0();
    if id == "dockIcon" {
        line = line.child(
            img(if value == "light" {
                "dock-light.svg"
            } else {
                "dock-dark.svg"
            })
            .size(px(20.)),
        )
    } else if id == "terminalTheme" {
        let ansi = terminal::Palette::settings(value, c.dark).0;
        let n = if menu { 18. } else { 38. };
        line = line.child(
            row()
                .h(px(20.))
                .w(px(n))
                .justify_center()
                .gap(px(if menu { 1. } else { 2. }))
                .rounded(px(4.))
                .bg(rgb(ansi[0]))
                .border_1()
                .border_color(c.seam.opacity(0.65))
                .children([5, 6, 8, 9].map(|i| {
                    div()
                        .h(px(10.))
                        .w(px(if menu { 3. } else { 5. }))
                        .rounded(px(1.))
                        .bg(rgb(ansi[i]))
                })),
        )
    } else if id == "language" {
        line = line.child(flag(value))
    }
    let style = if menu && id == "chatFontSize" {
        ty::font_preview(value.parse().unwrap_or_else(|_| ty::BODY.size().into()))
    } else {
        ty::CONTROL
    };
    line.child(label(text, style, c.text))
        .when(menu && id == "completedFormat", |v| {
            v.child(spacer()).child(
                label(
                    crate::extensions::completed_menu_sample(value),
                    ty::META,
                    c.sub,
                )
                .font_features(tabular_numbers())
                .flex_none(),
            )
        })
}
impl Cala {
    fn choice_options(&self, id: &str) -> Vec<SharedString> {
        if id == "sessionRetention" {
            return self.retention_options();
        }
        options(id).into_iter().map(Into::into).collect()
    }

    pub(crate) fn choice_value(&self, id: &str) -> String {
        let p = &self.prefs;
        match id {
            "sessionRetention" => self.retention_days().to_string(),
            "mergedBranchExpiry" => self
                .preferences
                .worktree
                .expiry_days()
                .unwrap_or_default()
                .to_string(),
            "language" => p.locale.clone(),
            "terminalTheme" => p.terminal_theme.clone(),
            "chatFontSize" => p.chat_size.to_string(),
            "dockIcon" => first(&p.dock, "light").into(),
            "completedFormat" => first(&p.completed_time_format, "calendar").into(),
            "sendWhileRunning" => {
                if p.queue_default {
                    "queue".into()
                } else {
                    "steer".into()
                }
            }
            _ => p.binding(id).into(),
        }
    }
    pub(super) fn open_choices(&mut self, id: &'static str, w: &mut Window, cx: &mut Cx) {
        let current = self.choice_value(id);
        let values = self.choice_options(id);
        let keys = &mut self.preferences.keys;
        keys.active = values.iter().position(|value| value.as_ref() == current);
        keys.choices = ScrollHandle::new();
        if let Some(index) = keys.active {
            let (_, rows) = choice_rows(self.popup.trigger, w.viewport_size().height, values.len());
            let first = index.saturating_sub(rows.saturating_sub(1) / 2);
            keys.choices
                .set_offset(point(px(0.), -px(CHOICE_ROW * first as f32)));
        }
        self.show(Panel::Preference(id.into()), w, cx)
    }
    pub(super) fn choice_row(&self, id: &'static str, cx: &Cx) -> Div {
        let c = self.colors;
        let label_key = shortcuts::find(id).map_or(id, |b| b.label);
        row()
            .h(px(60.))
            .flex_none()
            .pl(px(16.))
            .child(
                label(tr(label_key), ty::FIELD_LABEL, c.text)
                    .flex_1()
                    .truncate(),
            )
            .child(self.preference_button(id, cx).w(relative(0.48)))
    }
    pub(super) fn preference_button(&self, id: &'static str, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let open = matches!(&self.panel,Some(Panel::Preference(key))if key==id);
        let label_key = shortcuts::find(id).map_or(id, |b| b.label);
        let current = self.choice_value(id);
        trigger(id, cx, move |a, w, cx| a.open_choices(id, w, cx))
            .aria_label(format!("{} · {}", tr(label_key), choice_text(id, &current)))
            .aria_expanded(open)
            .h(px(38.))
            .px(px(12.))
            .gap(px(10.))
            .rounded(px(9.))
            .border_1()
            .border_color(if open { c.accent } else { c.seam })
            .bg(c.card)
            .hover(move |s| s.border_color(c.muted))
            .child(content(id, &current, choice_text(id, &current), false, c))
            .child(icon("chevrons-up-down", 14., c.sub))
    }
    fn choose_preference(&mut self, id: &str, value: &str, w: &mut Window, cx: &mut Cx) {
        if id == "sessionRetention" {
            self.select_retention(value.parse().unwrap(), false, w, cx);
        } else if id == "mergedBranchExpiry" {
            if let Ok(days) = value.parse::<i64>()
                && self
                    .preferences
                    .worktree
                    .expiry_days()
                    .is_some_and(|current| current != days)
            {
                self.save_tree(json!({"merged_branch_expiry_days":days}), w, cx);
            }
        } else {
            self.apply_preference(id, value, w, cx);
        }
        self.dismiss(w, cx)
    }
    pub(crate) fn apply_preference(&mut self, id: &str, value: &str, w: &mut Window, cx: &mut Cx) {
        match id {
            "language" => {
                self.prefs.locale = value.into();
                locale(value);
                if let Some(core) = &self.core {
                    core.set_receipt_message(tr("operationUnknown"));
                }
                application::menus(&self.prefs, cx);
                self.page_data(w, cx)
            }
            "chatFontSize" => self.prefs.chat_size = value.parse().unwrap_or(15),
            "sendWhileRunning" => self.prefs.queue_default = value == "queue",
            "terminalTheme" => self.prefs.terminal_theme = value.into(),
            "completedFormat" => {
                self.prefs.completed_time_format = if value == "calendar" {
                    String::new()
                } else {
                    value.into()
                };
            }
            "dockIcon" => {
                let previous = std::mem::replace(&mut self.prefs.dock, value.into());
                self.preferences.dock_error = self.prefs.try_save().is_err();
                if self.preferences.dock_error {
                    self.prefs.dock = previous;
                } else {
                    self.sync_dock();
                }
                return;
            }
            _ => {
                if let Some(binding) = shortcuts::find(id) {
                    if binding.choices[0] == value {
                        self.prefs.bindings.remove(id);
                    } else {
                        self.prefs.bindings.insert(id.into(), value.into());
                    }
                    self.sync_bindings(cx);
                    if self.preferences.keys.by_key && !self.preferences.keys.recorded.is_empty() {
                        self.record_key(
                            if shortcuts::click(id) && !value.is_empty() {
                                format!("{value}+Click")
                            } else {
                                value.to_owned()
                            },
                            w,
                            cx,
                        );
                    }
                }
            }
        }
        self.prefs.save();
    }
    pub(crate) fn choice_popup(&self, id: &str, w: &Window, cx: &Cx) -> impl IntoElement + use<> {
        let c = self.colors;
        let values = self.choice_options(id);
        let anchor = self.popup.trigger;
        let (above, rows) = choice_rows(anchor, w.viewport_size().height, values.len());
        let right = id == "completedFormat";
        let (side, alignment, dy) = match (above, right) {
            (true, true) => (Anchor::TopRight, Anchor::BottomRight, -6.),
            (false, true) => (Anchor::BottomRight, Anchor::TopRight, 6.),
            (true, false) => (Anchor::TopLeft, Anchor::BottomLeft, -6.),
            (false, false) => (Anchor::BottomLeft, Anchor::TopLeft, 6.),
        };
        let current = self.choice_value(id);
        let width = f32::from(anchor.size.width).max(if right { 256. } else { 158. });
        let scroll = &self.preferences.keys.choices;
        let clipped = values.len() > rows;
        let gutter = if clipped { scrollbar_gutter(cx) } else { 0. };
        let mut items = col()
            .id("choice-items")
            .track_scroll(scroll)
            .p(px(4.))
            .pr(px(4. + gutter))
            .max_h(px(rows as f32 * CHOICE_ROW + 10.))
            .overflow_y_scroll();
        for (i, value) in values.into_iter().enumerate() {
            let checked = current == value.as_ref();
            let text = if id == "sessionRetention" {
                worktree::duration_label(value.parse().unwrap(), 2, &self.prefs.locale)
            } else {
                choice_text(id, &value)
            };
            let item = content(id, &value, text.clone(), true, c);
            let selected = self.preferences.keys.active.map_or(checked, |n| n == i);
            let key = id.to_owned();
            items = items.child(
                action(("choice", i), cx, move |a, w, cx| {
                    a.choose_preference(&key, &value, w, cx)
                })
                .tab_stop(false)
                .role(gpui::Role::MenuItemRadio)
                .aria_label(text)
                .aria_toggled(if checked {
                    gpui::Toggled::True
                } else {
                    gpui::Toggled::False
                })
                .h(px(CHOICE_ROW))
                .flex_none()
                .px(px(10.))
                .gap(px(8.))
                .rounded(px(6.))
                .relative()
                .when(checked || selected, |v| v.bg(c.selected))
                .when(selected, |v| v.aria_active_descendant())
                .when(selected && w.last_input_was_keyboard(), |v| {
                    v.child(
                        div()
                            .absolute()
                            .inset(px(1.))
                            .rounded(px(5.))
                            .border_1()
                            .border_color(c.text),
                    )
                })
                .hover(move |v| v.bg(c.selected))
                .child(item)
                .when(right, |v| {
                    v.child(
                        row()
                            .w(px(15.))
                            .flex_none()
                            .justify_center()
                            .when(checked, |v| v.child(icon("check", 15., c.text))),
                    )
                })
                .when(!right && checked, |v| v.child(icon("check", 15., c.text))),
            );
        }
        let menu = popup("choices", width, c)
            .max_w(w.viewport_size().width - px(16.))
            .role(gpui::Role::Menu)
            .aria_label(tr(shortcuts::find(id).map_or(id, |b| b.label)))
            .relative()
            .p_0()
            .gap_0()
            .rounded(px(10.))
            .child(items)
            .when(clipped, |v| v.child(Scrollbar::vertical(scroll)));
        let dx = if id == "sessionRetention" {
            (anchor.size.width - px(width)) * 0.5
        } else {
            px(0.)
        };
        anchored()
            .attach(anchor, side)
            .anchor(alignment)
            .offset(point(dx, px(dy)))
            .snap_to_window_with_margin(px(8.))
            .child(menu)
    }
    fn record_key(&mut self, query: String, w: &mut Window, cx: &mut Cx) {
        if let Some(f) = &self.preferences.field {
            let value = shortcuts::format_key(&query);
            self.preferences.keys.recorded = query;
            f.update(cx, |s, cx| s.set_value(value, w, cx));
        }
    }
    pub(super) fn restore_shortcuts(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.prefs.bindings.is_empty() {
            return;
        }
        self.prefs.bindings.clear();
        self.sync_bindings(cx);
        self.prefs.save();
        self.record_key(String::new(), w, cx)
    }
    fn search_focused(&self, w: &Window, cx: &App) -> bool {
        self.page == Page::Settings(1)
            && self.panel.is_none()
            && self
                .preferences
                .field
                .as_ref()
                .is_some_and(|e| e.focus_handle(cx).is_focused(w) && !e.read(cx).is_composing())
    }
    pub(crate) fn record_modifier(
        &mut self,
        e: &ModifiersChangedEvent,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if self.preferences.keys.by_key && self.search_focused(w, cx) {
            let m = &mut self.preferences.keys.last;
            let pressed = e.modifiers != *m
                && [
                    e.modifiers.platform && !m.platform,
                    e.modifiers.shift && !m.shift,
                    e.modifiers.control && !m.control,
                    e.modifiers.alt && !m.alt,
                ]
                .contains(&true);
            *m = e.modifiers;
            if pressed {
                self.record_key(shortcuts::modifiers(&e.modifiers), w, cx);
                cx.notify()
            }
        }
    }
    pub(crate) fn record_bot_shortcut(&mut self, w: &mut Window, cx: &mut Cx) -> bool {
        if self.preferences.keys.by_key && self.search_focused(w, cx) {
            self.record_key(self.prefs.binding("bot").into(), w, cx);
            return true;
        }
        false
    }
    pub(crate) fn preference_key(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Cx) -> bool {
        if let Some(Panel::Preference(id)) = self.panel.clone() {
            let values = self.choice_options(&id);
            if values.is_empty() {
                return false;
            }
            let n = values.len();
            let i = self.preferences.keys.active.unwrap_or_default();
            let next = match k.key.as_str() {
                "up" => (i + n - 1) % n,
                "down" => (i + 1) % n,
                "home" => 0,
                "end" => n - 1,
                "enter" | "space" => {
                    self.choose_preference(&id, &values[i], w, cx);
                    return true;
                }
                _ => return false,
            };
            self.preferences.keys.active = Some(next);
            self.preferences.keys.choices.scroll_to_item(next);
            return true;
        }
        if !self.search_focused(w, cx)
            || k.key == "tab"
            || !self.preferences.keys.by_key && k.key != "escape"
        {
            return false;
        }
        let query = if matches!(k.key.as_str(), "escape" | "delete" | "backspace") {
            String::new()
        } else {
            shortcuts::chord(k)
        };
        self.record_key(query, w, cx);
        true
    }
    pub(super) fn shortcuts_view(&self, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let Some(field) = self.preferences.field.as_ref() else {
            return col();
        };
        let by_key = self.preferences.keys.by_key;
        let focused = self.search_focused(w, cx);
        let query = field.read(cx).value().trim().to_lowercase();
        let mut panel = col()
            .flex_none()
            .pt(px(4.))
            .when(!query.is_empty(), |v| v.min_h(px(1340.)))
            .child(
                row()
                    .id("keys-search")
                    .h(px(38.))
                    .flex_none()
                    .bg(c.card)
                    .rounded(px(9.))
                    .border_1()
                    .border_color(if focused { c.accent } else { c.seam })
                    .pl(px(12.))
                    .pr(px(6.))
                    .gap(px(4.))
                    .child(icon("search", 16., c.sub))
                    .child(
                        div()
                            .id("keys-input")
                            .flex_1()
                            .capture_any_mouse_down(cx.listener(|a, e: &MouseDownEvent, w, cx| {
                                if e.button == MouseButton::Left
                                    && a.preferences.keys.by_key
                                    && e.modifiers.modified()
                                {
                                    a.record_key(
                                        format!("{}+Click", shortcuts::modifiers(&e.modifiers)),
                                        w,
                                        cx,
                                    )
                                }
                            }))
                            .child(
                                Input::new(field)
                                    .appearance(false)
                                    .bordered(false)
                                    .focus_bordered(false)
                                    .readonly(by_key),
                            ),
                    )
                    .when(!query.is_empty(), |v| {
                        v.child(
                            tool("clear-key", "x", c, cx, |a, w, cx| {
                                a.record_key(String::new(), w, cx);
                                if let Some(f) = &a.preferences.field {
                                    f.update(cx, |s, cx| s.focus(w, cx))
                                }
                            })
                            .tool_label(tr("clearSearch"))
                            .size(px(24.)),
                        )
                    })
                    .child(
                        tool("by-keys", "keyboard", c, cx, |a, w, cx| {
                            let state = !a.preferences.keys.by_key;
                            a.preferences.keys.by_key = state;
                            a.record_key(String::new(), w, cx);
                            if let Some(f) = &a.preferences.field {
                                f.update(cx, |s, cx| {
                                    s.set_placeholder(
                                        tr(if state {
                                            "searchShortcut"
                                        } else {
                                            "searchShortcuts"
                                        }),
                                        w,
                                        cx,
                                    );
                                    s.focus(w, cx)
                                })
                            }
                        })
                        .tool_label(tr("searchByKeys"))
                        .size(px(26.))
                        .rounded_full()
                        .when(by_key, |v| v.bg(c.selected)),
                    ),
            );
        let mut matches = 0;
        for (title, group) in shortcuts::GROUPS {
            let mut started = false;
            for item in *group {
                if by_key {
                    if !self
                        .prefs
                        .search_key(item.id, &self.preferences.keys.recorded)
                    {
                        continue;
                    }
                } else if !tr(item.label).to_lowercase().contains(&query) {
                    continue;
                }
                if !started {
                    panel = panel.child(
                        row()
                            .h(px(if matches == 0 { 44. } else { 38. }))
                            .flex_none()
                            .pl(px(16.))
                            .pt(px(if matches == 0 { 14. } else { 8. }))
                            .child(label(tr(title), ty::CAPTION_TITLE, c.sub)),
                    );
                    started = true
                }
                panel = panel.child(self.choice_row(item.id, cx));
                if item.id == "bot" && self.shortcut_conflict {
                    panel =
                        panel.child(label(tr("botShortcutLocal"), ty::CONTROL, c.sub).pl(px(16.)))
                }
                matches += 1
            }
        }
        panel.when(matches == 0, |v| {
            v.child(
                label(tr("noMatches"), ty::BODY, c.sub)
                    .mt(px(32.))
                    .text_center(),
            )
        })
    }
}
