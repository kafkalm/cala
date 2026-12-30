use super::*;
use std::{collections::BTreeMap, rc::Rc, time::Instant};

#[derive(Default)]
pub(super) struct Results {
    query: String,
    pub items: Vec<Value>,
    pub archived_count: i64,
    next: BTreeMap<String, String>,
    pending: usize,
    error: String,
    generation: u64,
    group: Vec<Value>,
    rows_requested: usize,
}
impl Results {
    pub(super) fn has_more(&self) -> bool {
        !self.next.is_empty()
    }
}
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub(super) enum Filter {
    #[default]
    Project,
    Type,
    State,
    Schedule,
    PlanTopic,
    PlanSession,
    PlanAgent,
    Days,
    Zone,
}
pub(super) struct Menu {
    pub which: Filter,
    pub items: Rc<[(String, String)]>,
    scroll: UniformListScrollHandle,
    typed: Option<(String, Instant)>,
    pub selected: String,
    pub pos: usize,
}
#[derive(Default)]
pub(super) struct Find {
    pub query: Option<Entity<InputState>>,
    pub project: String,
    pub kind: String,
    pub open: Option<Menu>,
    pub page: Option<Pane>,
    ticket: u64,
}
impl Find {
    pub fn text(&self, cx: &App) -> String {
        self.query
            .as_ref()
            .map(|s| s.read(cx).value().trim().to_owned())
            .unwrap_or_default()
    }
}
impl Cala {
    pub(super) fn results(&self, key: &str) -> &[Value] {
        self.assistant
            .collections
            .get(key)
            .map(|s| s.items.as_slice())
            .unwrap_or_default()
    }
    pub(super) fn collect_bot(
        &mut self,
        key: &'static str,
        host: Option<String>,
        route: String,
        more: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let bot = &mut self.assistant;
        let collection = bot.collections.entry(key).or_default();
        let name = format!("{host:?}-{route}");
        if collection.query != name {
            collection.items.clear();
            collection.next.clear();
            collection.query = name;
            collection.rows_requested = 0;
        }
        if more {
            if collection.pending > 0 || collection.next.is_empty() {
                return;
            }
            collection.rows_requested = collection.items.len() + 1
        }
        let mut hosts: Vec<_> = host
            .map(|v| vec![v])
            .unwrap_or_else(|| bot.feed.online_hosts().cloned().collect());
        if hosts.is_empty() && bot.feed.home.is_empty() {
            hosts.push(String::new())
        }
        if more {
            hosts.retain(|h| collection.next.contains_key(h))
        }
        if hosts.is_empty() {
            return;
        }
        if !more {
            collection.archived_count = 0;
        }
        collection.pending = hosts.len();
        collection.error.clear();
        collection.group.clear();
        collection.generation += 1;
        let stamp = (bot.feed.epoch, collection.generation);
        let mut jobs = vec![];
        for host in hosts {
            let next = if more {
                collection.next.remove(&host)
            } else {
                None
            };
            let desired = if more || collection.rows_requested == 0 {
                0
            } else {
                collection
                    .items
                    .iter()
                    .filter(|v| owner(v.s("id")) == host)
                    .count()
            };
            let home = bot.feed.home.clone();
            jobs.push((host, next, home, desired));
        }
        for (host, before, home, desired) in jobs {
            let path = route.clone();
            let via = host.clone();
            self.job(
                w,
                cx,
                move |api| {
                    let mut cursor = before;
                    let mut group = vec![];
                    loop {
                        let mut query = path.clone();
                        if let Some(before) = &cursor {
                            query.push(if query.contains('?') { '&' } else { '?' });
                            query.push_str(&format!("before={}", enc(before)))
                        }
                        let mut data = api.get(&routed(&via, &query))?;
                        if let Some(Value::Array(rows)) = data.get_mut("items").map(Value::take) {
                            for mut row in rows {
                                if path.starts_with("bot/memory") {
                                    if !row.s("flow").is_empty() {
                                        row["flow"] = json!(qualified(&via, row.s("flow")))
                                    }
                                    row["source"] = json!(via);
                                    row["id"] =
                                        json!(qualified(&via, &row.n("revision").to_string()));
                                } else {
                                    feed::qualify(&mut row, &via, &home)
                                }
                                group.push(row)
                            }
                        }
                        let next = match &data["next"] {
                            Value::String(s) if !s.is_empty() => Some(s.clone()),
                            Value::Number(v) if v.as_i64() != Some(0) => Some(v.to_string()),
                            _ => None,
                        };
                        if group.len() >= desired || next.is_none() || next == cursor {
                            return Ok((group, next, data.n("archivedCount")));
                        }
                        cursor = next;
                    }
                },
                move |a, res, w, cx| {
                    let bot = &mut a.assistant;
                    let Some(results) = bot.collections.get_mut(key) else {
                        return;
                    };
                    if stamp != (bot.feed.epoch, results.generation) {
                        return;
                    }
                    results.pending -= 1;
                    match res {
                        Ok((mut group, next, archived)) => {
                            if !more {
                                results.archived_count += archived;
                            }
                            if let Some(next) = next {
                                results.next.insert(host, next);
                            } else {
                                results.next.remove(&host);
                            }
                            results.group.append(&mut group);
                        }
                        Err(e) => results.error = e.to_string(),
                    }
                    if results.pending == 0 {
                        if more {
                            results.items.append(&mut results.group)
                        } else if !results.group.is_empty() || results.error.is_empty() {
                            results.items = std::mem::take(&mut results.group)
                        }
                        let mut seen = HashSet::new();
                        results
                            .items
                            .retain(|v| v.s("id").is_empty() || seen.insert(v.s("id").to_owned()));
                        if matches!(
                            key,
                            "files" | "preview" | "history" | "following" | "decisions"
                        ) {
                            results.items.sort_by_key(|v| std::cmp::Reverse(v.n("at")))
                        }
                        if key == "memories" {
                            merge_memories(&mut results.items, &bot.agent_host);
                        }
                        if matches!(key, "plans" | "plan-preview" | "archived-plans") {
                            results
                                .items
                                .sort_by_key(|v| (!v.yes("enabled"), v.n("next")))
                        }
                        if key == "plans" {
                            a.arm_schedule_clock(w, cx);
                        }
                        cx.notify()
                    }
                },
            )
        }
    }
    pub(super) fn collect_end(&self, key: &'static str, blank: bool, cx: &Cx) -> Div {
        let c = self.colors;
        let Some(results) = self.assistant.collections.get(key) else {
            return div();
        };
        if !results.error.is_empty() {
            return col()
                .child(label(results.error.clone(), 12., c.red))
                .child(button(
                    "retry-collection",
                    tr("retry"),
                    false,
                    c,
                    cx,
                    |a, w, cx| a.refresh_bot_panel(false, w, cx),
                ));
        }
        if results.pending != 0 {
            return row()
                .justify_center()
                .p(px(8.))
                .child(icon("loader-circle", 16., c.sub));
        }
        if results.has_more() {
            return row().justify_center().child(
                action("more-records", cx, move |a, w, cx| {
                    a.bot_query(key, true, w, cx)
                })
                .py(px(10.))
                .child(strong(tr("botMore"), 13., c.accent)),
            );
        }
        if blank {
            let empty = if key == "plans" && !self.assistant.find.text(cx).is_empty() {
                "scheduleNoMatch"
            } else {
                "botEmpty"
            };
            return label(tr(empty), 13., c.sub)
                .line_height(px(19.5))
                .py(px(34.))
                .text_center();
        }
        div()
    }
    pub(super) fn prepare_find(&mut self, pane: Pane, w: &mut Window, cx: &mut Cx) {
        if self.assistant.find.page == Some(pane) {
            return;
        }
        let key = match pane {
            Pane::Jobs => "botFindJob",
            Pane::Schedules => "scheduleFind",
            Pane::Memory => "botFindMemory",
            Pane::Files => "botFileSearch",
            Pane::Search => "botSearch",
            _ => return,
        };
        let input = cx.new(|cx| InputState::new(w, cx).placeholder(tr(key)));
        cx.subscribe_in(&input, w, move |a, field, event, w, cx| {
            if !matches!(event, InputEvent::Change) || field.read(cx).is_composing() {
                return;
            }
            a.assistant.overview.limit = 40;
            if pane == Pane::Search {
                a.assistant.history.target.clear();
                a.assistant.history.query.clear()
            }
            a.assistant.find.ticket += 1;
            let ticket = a.assistant.find.ticket;
            let id = field.entity_id();
            cx.notify();
            if pane == Pane::Jobs {
                return;
            }
            cx.spawn_in(w, async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(155))
                    .await;
                let _ = this.update_in(cx, |a, w, cx| {
                    let find = &a.assistant.find;
                    if (a.bot || a.schedule_open())
                        && find.ticket == ticket
                        && find.query.as_ref().is_some_and(|s| s.entity_id() == id)
                    {
                        a.refresh_bot_panel(false, w, cx)
                    }
                });
            })
            .detach();
        })
        .detach();
        let project = if pane == Pane::Memory && owner(&self.prefs.project).is_empty() {
            self.prefs.project.clone()
        } else {
            String::new()
        };
        self.assistant.settings = Default::default();
        self.assistant.find = Find {
            query: Some(input),
            project,
            page: Some(pane),
            ..Default::default()
        };
    }
    pub(super) fn bot_search_box(&self, w: &Window, cx: &Cx) -> Div {
        let Some(input) = self.assistant.find.query.as_ref() else {
            return div();
        };
        let c = self.colors;
        row()
            .h(px(37.))
            .flex_none()
            .bg(c.card)
            .rounded(px(10.))
            .border_1()
            .border_color(c.seam)
            .when(input.focus_handle(cx).is_focused(w), |v| {
                v.border_color(c.focus()).shadow(vec![BoxShadow {
                    inset: false,
                    color: c.accent.opacity(0.10),
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(2.),
                }])
            })
            .px(px(10.))
            .child(icon("search", 16., c.sub))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(input).appearance(false).bordered(false)),
            )
            .when(!input.read(cx).value().is_empty(), |v| {
                v.child(
                    tool("clear-bot", "x", c, cx, |a, w, cx| {
                        if let Some(field) = &a.assistant.find.query {
                            field.update(cx, |s, cx| {
                                s.set_value("", w, cx);
                                s.focus(w, cx)
                            })
                        }
                    })
                    .tool_label(tr("botClearSearch"))
                    .size(px(22.)),
                )
            })
    }
    pub(super) fn bot_projects(&self, default: &str) -> Vec<(String, String)> {
        let mut choices = vec![(String::new(), tr(default))];
        for p in self.board.data["projects"]
            .items()
            .iter()
            .filter(|v| !v.yes("archived"))
        {
            choices.push((p.s("id").to_string(), self.project_label(p)))
        }
        choices
    }
    pub(super) fn bot_choice(
        &self,
        which: Filter,
        items: impl Into<Rc<[(String, String)]>>,
        value: &str,
        cx: &Cx,
    ) -> Stateful<Div> {
        let c = self.colors;
        let items = items.into();
        let field = matches!(
            which,
            Filter::Schedule
                | Filter::PlanTopic
                | Filter::PlanSession
                | Filter::PlanAgent
                | Filter::Days
        );
        let zone = which == Filter::Zone;
        let font = if (zone || field) && self.schedule_open() {
            13.
        } else if zone {
            11.
        } else if field {
            14.
        } else {
            12.
        };
        let pos = items.iter().position(|(id, _)| id == value).unwrap_or(0);
        let text = items
            .get(pos)
            .map(|(_, label)| label.clone())
            .unwrap_or_default();
        let selected = value.to_owned();
        let label_key = match which {
            Filter::PlanTopic => "topics",
            Filter::PlanSession => "planSession",
            Filter::PlanAgent => "defaultAgent",
            Filter::Project | Filter::Schedule => "project",
            Filter::Zone => "botZone",
            Filter::Days => "botRepeat",
            Filter::Type => "botTypes",
            Filter::State => "all",
        };
        let expanded = self
            .assistant
            .find
            .open
            .as_ref()
            .is_some_and(|m| m.which == which);
        let focus = move |s: StyleRefinement| {
            // A GPUI shadow also paints behind transparent controls.
            s.bg(if field { c.card } else { pane_bg(c) })
                .border_color(c.focus())
                .shadow(c.focus_ring(2., 0.14))
        };
        trigger(format!("bot-choice-{which:?}"), cx, move |a, _, _| {
            let scroll = UniformListScrollHandle::default();
            scroll.scroll_to_item(pos, ScrollStrategy::Nearest);
            a.assistant.find.open = Some(Menu {
                which,
                items: items.clone(),
                selected: selected.clone(),
                pos,
                scroll,
                typed: None,
            });
        })
        .focus(focus)
        .focus_visible(focus)
        .aria_label(tr(label_key))
        .aria_value(text.clone())
        .aria_expanded(expanded)
        .max_w(relative(match which {
            Filter::Zone => 0.61,
            Filter::Days | Filter::Schedule => 0.84,
            _ => 0.49,
        }))
        .h(px(28.))
        .gap(px(8.))
        .px(px(if field { 7. } else { 2. }))
        .when(field, |v| v.bg(c.selected))
        .rounded(px(10.))
        .hover(move |s| s.bg(c.seam))
        .child(label(text, font, if field { c.text } else { c.sub }))
        .child(icon(
            "chevron-down",
            if field || zone { 14. } else { 12. },
            if field { c.text } else { c.sub },
        ))
    }
    pub(super) fn select_bot_choice(&mut self, i: usize, w: &mut Window, cx: &mut Cx) {
        let Some(menu) = self.assistant.find.open.take() else {
            return;
        };
        let Some((key, _)) = menu.items.get(i) else {
            return;
        };
        match menu.which {
            Filter::Project => {
                self.assistant.settings = Default::default();
                self.assistant.find.project = key.clone()
            }
            Filter::State | Filter::Type => self.assistant.find.kind = key.clone(),
            Filter::Schedule
            | Filter::PlanTopic
            | Filter::PlanSession
            | Filter::PlanAgent
            | Filter::Days
            | Filter::Zone => {
                self.select_bot_schedule(menu.which, key, w, cx);
                return;
            }
        }
        self.assistant.overview.limit = 40;
        self.refresh_bot_panel(false, w, cx);
    }
    pub(crate) fn bot_choice_layer(&self, cx: &Cx) -> Option<Stateful<Div>> {
        let menu = self.assistant.find.open.as_ref()?;
        let c = self.colors;
        let height = (menu.items.len().min(10) as f32) * 34.;
        let list = uniform_list(
            "options",
            menu.items.len(),
            cx.processor(move |a, range: std::ops::Range<usize>, _, cx| {
                let Some(menu) = a.assistant.find.open.as_ref() else {
                    return Vec::new();
                };
                range
                    .filter_map(|i| {
                        let (key, name) = menu.items.get(i)?;
                        Some(
                            div().w_full().h(px(34.)).child(
                                action(("bot-option", i), cx, move |a, w, cx| {
                                    a.select_bot_choice(i, w, cx)
                                })
                                .role(gpui::Role::ListBoxOption)
                                .aria_label(name.clone())
                                .aria_selected(key == &menu.selected)
                                .w_full()
                                .h(px(32.))
                                .px(px(8.))
                                .gap(px(8.))
                                .flex_none()
                                .rounded(px(7.))
                                .hover(move |s| s.bg(c.selected))
                                .when(i == menu.pos, |v| v.bg(tint(c)))
                                .child(label(name.clone(), 13., c.text).flex_1())
                                .when(key == &menu.selected, |v| {
                                    v.child(icon("check", 16., c.accent))
                                }),
                            ),
                        )
                    })
                    .collect()
            }),
        )
        .track_scroll(&menu.scroll)
        .h(px(height))
        .w_full();
        let items = popup(
            "bot-options",
            if menu.which == Filter::Zone {
                273.
            } else {
                218.
            },
            c,
        )
        .role(gpui::Role::ListBox)
        .child(list);
        Some(
            div()
                .id("bot-list-layer")
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|a, _, _, cx| {
                        a.assistant.find.open = None;
                        cx.notify();
                        cx.stop_propagation()
                    }),
                )
                .child(
                    anchored()
                        .attach(self.popup.trigger, Anchor::BottomLeft)
                        .anchor(Anchor::TopLeft)
                        .offset(point(px(0.), px(5.)))
                        .snap_to_window_with_margin(px(8.))
                        .child(
                            items
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                        ),
                ),
        )
    }
    pub(crate) fn bot_choice_key(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Cx) -> bool {
        let Some(menu) = &mut self.assistant.find.open else {
            return false;
        };
        let n = menu.items.len().max(1);
        match k.key.as_str() {
            "escape" => {
                self.assistant.find.open = None;
                return true;
            }
            "up" => menu.pos = (menu.pos + n - 1) % n,
            "down" => menu.pos = (menu.pos + 1) % n,
            "home" => menu.pos = 0,
            "end" => menu.pos = n - 1,
            "pageup" => menu.pos = menu.pos.saturating_sub(10),
            "pagedown" => menu.pos = (menu.pos + 10).min(n - 1),
            "enter" | "space" => {
                let i = menu.pos;
                self.select_bot_choice(i, w, cx);
                return true;
            }
            _ => {
                let input = k.key_char.as_deref().unwrap_or(&k.key);
                if input.is_empty() || k.modifiers.platform || k.modifiers.control {
                    return false;
                }
                let mut query = menu
                    .typed
                    .take()
                    .filter(|(_, t)| t.elapsed() < Duration::from_millis(800))
                    .map(|(s, _)| s)
                    .unwrap_or_default();
                query.push_str(&input.to_lowercase());
                if let Some(i) = menu
                    .items
                    .iter()
                    .position(|(_, name)| name.to_lowercase().contains(&query))
                {
                    menu.pos = i
                }
                menu.typed = Some((query, Instant::now()));
            }
        }
        menu.scroll
            .scroll_to_item(menu.pos, ScrollStrategy::Nearest);
        true
    }
}

// Replicas can disagree. Collapse only identical global facts and keep the
// selected Core's revision as the write target.
fn merge_memories(items: &mut Vec<Value>, preferred: &str) {
    items.sort_by_key(|v| {
        (
            v.s("source") != preferred,
            std::cmp::Reverse(v.n("updated_at")),
        )
    });
    let mut seen = HashSet::new();
    items.retain(|v| {
        v.s("scope") != "global"
            || seen.insert(json!([v["key"], v["kind"], v["value"], v["choices"]]).to_string())
    });
    items.sort_by_key(|v| std::cmp::Reverse(v.n("updated_at")));
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn global_replicas_prefer_selected_host_without_hiding_conflicts() {
        let mut items = vec![
            json!({"scope":"global","key":"style","value":"short","source":"local","updated_at":3}),
            json!({"scope":"global","key":"style","value":"short","source":"peer","updated_at":2}),
            json!({"scope":"global","key":"style","value":"long","source":"other","updated_at":1}),
            json!({"scope":"project","key":"style","value":"short","source":"local"}),
        ];
        merge_memories(&mut items, "peer");
        assert_eq!(items.len(), 3);
        assert_eq!(items[0]["source"], "peer");
        assert_eq!(items[1]["value"], "long");
    }
}
