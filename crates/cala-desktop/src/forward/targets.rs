//! Index the snapshot once when it changes. Typing filters cached names, and
//! GPUI measures only the visible rows including their section headings.
use super::*;
use gpui_component::scroll::ScrollableElement;

// Electron uses localeCompare on titles with the same recent/project rank.
#[cfg(target_os = "macos")]
fn compare_titles(a: &str, b: &str) -> std::cmp::Ordering {
    use objc2_foundation::NSString;
    NSString::from_str(a)
        .localizedCompare(&NSString::from_str(b))
        .into()
}

#[cfg(not(target_os = "macos"))]
fn compare_titles(a: &str, b: &str) -> std::cmp::Ordering {
    a.cmp(b)
}

pub(super) struct Target {
    pub id: String,
    project: String,
    pub title: String,
    meta: String,
    search: String,
    same: bool,
    pub offline: bool,
}

fn candidates(board: &Board, source: &str, visits: &[String]) -> Vec<Target> {
    let topic_id = board.task(source).s("topic_id");
    let project_id = board.topic(topic_id).s("project_id");
    let multi = board.data["projects"]
        .items()
        .iter()
        .any(|v| !v.s("hostId").is_empty())
        || !board.data["unavailable"].items().is_empty();
    let mut items = Vec::new();
    for t in board.data["tasks"].items() {
        let id = t.s("id");
        if id == source || t.s("race_state") == "inactive" {
            continue;
        }
        let topic = board.topic(t.s("topic_id"));
        if topic.is_null() || topic.s("status") == "archived" {
            continue;
        }
        let project = topic.s("project_id");
        let p = board.project(project);
        let title = directory::session_heading(t, topic, None);
        let same = t.s("topic_id") == topic_id;
        let session = &t["session"];
        let name = first(p.s("name"), project);
        let host = if multi {
            first(topic["device"].s("name"), p.s("deviceName"))
        } else {
            ""
        };
        let subtitle = topic.s("title");
        let meta = if same {
            let agent = agent_name(session.s("agent"));
            match session.s("model") {
                "" | "default" => agent.to_owned(),
                m => format!("{agent} · {m}"),
            }
        } else {
            [name, if subtitle == title { "" } else { subtitle }, host]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" · ")
        };
        let search = format!("{title}\n{subtitle}\n{name}\n{host}").to_lowercase();
        items.push(Target {
            id: id.into(),
            project: project.into(),
            title,
            meta,
            search,
            same,
            offline: topic["device"].s("state") == "offline",
        });
    }
    // Preserve snapshot order inside the source topic.
    let split = items.iter().filter(|item| item.same).count();
    items.sort_by_key(|item| !item.same);
    let recent = |item: &Target| {
        visits
            .iter()
            .position(|id| id == &item.id)
            .unwrap_or(usize::MAX)
    };
    items[split..].sort_by(|a, b| {
        (recent(a), a.project != project_id)
            .cmp(&(recent(b), b.project != project_id))
            .then_with(|| compare_titles(&a.title, &b.title))
    });
    items
}

pub(super) struct Targets {
    all: Vec<Target>,
    rows: Vec<usize>,
    current: Option<usize>,
    list: ListState,
    query: String,
    pattern: Option<regex::Regex>,
}
impl Default for Targets {
    fn default() -> Self {
        Self {
            all: Vec::new(),
            rows: Vec::new(),
            current: None,
            list: ListState::new(0, ListAlignment::Top, px(108.)),
            query: String::new(),
            pattern: None,
        }
    }
}
impl Targets {
    fn row(&self, i: usize) -> Option<&Target> {
        self.rows.get(i).map(|&index| &self.all[index])
    }
    pub fn selected(&self) -> Option<&Target> {
        self.row(self.current?)
    }
    pub fn count(&self) -> usize {
        self.rows.len()
    }
    pub fn selected_visible(&self) -> bool {
        let Some(current) = self.current else {
            return false;
        };
        let viewport = self.list.viewport_bounds();
        self.list.bounds_for_item(current).is_some_and(|b| {
            // A list item includes the optional heading and trailing gap.
            let bottom = b.bottom() - px(self.layout().2 - 48.);
            bottom - px(48.) >= viewport.top() && bottom <= viewport.bottom()
        })
    }

    // The reference picker adds spacing to virtualized rows above 32 items.
    fn layout(&self) -> (usize, f32, f32) {
        let groups = 1 + usize::from(
            self.row(0).is_some_and(|v| v.same)
                && self
                    .row(self.rows.len().saturating_sub(1))
                    .is_some_and(|v| !v.same),
        );
        if self.rows.len() + groups > 32 {
            (groups, 28., 54.)
        } else {
            (groups, 25., 50.)
        }
    }

    fn filter(&mut self, project: &str, previous: Option<&str>, select_first: bool) {
        self.rows.clear();
        for (i, t) in self.all.iter().enumerate() {
            if (project.is_empty() || project == t.project) && t.search.contains(&self.query) {
                self.rows.push(i);
            }
        }
        self.current = self
            .rows
            .iter()
            .position(|&i| Some(self.all[i].id.as_str()) == previous)
            // Only opening the chooser or editing a filter can pick a new
            // destination. A background refresh must never redirect a send.
            .or_else(|| (select_first && !self.rows.is_empty()).then_some(0));
        self.list
            .reset_with_uniform_height(self.rows.len(), px(self.layout().2));
        if let Some(i) = self.current.filter(|i| *i > 0) {
            self.list.scroll_to_reveal_item(i);
        }
    }
    pub fn step(&mut self, key: &str) {
        if self.rows.is_empty() {
            return;
        }
        let next = match self.current {
            Some(i) => search::wrapped(key, i, self.rows.len()),
            None if key == "up" => self.rows.len() - 1,
            None => 0,
        };
        self.current = Some(next);
        self.list.scroll_to_reveal_item(next);
    }
}

impl Cala {
    pub(crate) fn forward_completion_target(&self) -> Option<&str> {
        self.popup
            .forward
            .as_ref()?
            .targets
            .selected()
            .filter(|t| !t.offline)
            .map(|t| t.id.as_str())
    }
    pub(crate) fn refresh_forward_targets(&mut self) {
        self.update_forward_targets(false)
    }
    pub(super) fn update_forward_targets(&mut self, select_first: bool) {
        let Some(d) = self.popup.forward.as_mut() else {
            return;
        };
        let visits = self
            .prefs
            .visits
            .get(&self.prefs.space)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let items = candidates(&self.board, &d.source, visits);
        let t = &mut d.targets;
        let stable = t.all.len() == items.len()
            && t.all.iter().zip(&items).all(|(a, b)| {
                a.id == b.id && a.search == b.search && a.project == b.project && a.same == b.same
            });
        let previous = t.selected().map(|s| s.id.clone());
        t.all = items;
        if !stable {
            t.filter(&d.project, previous.as_deref(), select_first);
        }
        if previous.as_deref() != t.selected().map(|s| s.id.as_str()) {
            self.completions.clear();
            if !self.busy {
                self.outbox.forward_key = None;
            }
        }
    }

    pub(crate) fn filter_forwards(&mut self, cx: &mut Cx) {
        let Some(d) = &mut self.popup.forward else {
            return;
        };
        let t = &mut d.targets;
        let previous = t.selected().map(|s| s.id.clone());
        let q = d.search.read(cx).value();
        let term = q.trim();
        t.query = term.to_lowercase();
        t.pattern = if term.is_empty() {
            None
        } else {
            regex::RegexBuilder::new(&regex::escape(term))
                .case_insensitive(true)
                .build()
                .ok()
        };
        t.filter(&d.project, previous.as_deref(), true);
        self.completions.clear();
        self.error.clear();
        self.outbox.forward_key = None;
        cx.notify();
    }

    fn target_row(&self, index: usize, cx: &Cx) -> Div {
        let Some(d) = &self.popup.forward else {
            return div();
        };
        let targets = &d.targets;
        let Some(t) = targets.row(index) else {
            return div();
        };
        let c = self.colors;
        let (_, header, stride) = targets.layout();
        let mut row_box = col().w_full();
        if index == 0
            || targets
                .row(index - 1)
                .is_some_and(|prev| prev.same != t.same)
        {
            row_box = row_box.child(
                row()
                    .h(px(header))
                    .pb(px(header - 23.))
                    .pl(px(8.))
                    .pt(px(3.))
                    .child(label(
                        tr(if t.same {
                            "sameTopic"
                        } else {
                            "recentSessions"
                        }),
                        ty::META,
                        c.muted,
                    )),
            );
        }
        let selected = Some(index) == targets.current;
        let task = self.board.task(&t.id);
        let (symbol, tint) = if t.offline {
            ("wifi-off", c.sub)
        } else {
            match status(task) {
                "running" => ("circle-dashed", c.info),
                "completed" => ("circle-check", c.done),
                "failed" | "interrupted" => ("triangle-alert", c.attention),
                "waiting_for_approval" => ("shield-check", c.attention),
                "needs_input" => ("message-circle-question-mark", c.attention),
                _ => ("circle", c.sub),
            }
        };
        let badge = if t.offline {
            Some("offline")
        } else {
            match task.s("status") {
                "running" => Some("boardWorking"),
                "waiting_for_approval" => Some("reviewRequest"),
                "needs_input" => Some("answerQuestion"),
                "failed" | "interrupted" => Some("interrupted"),
                _ => None,
            }
        };
        let text = |value: &str, style: ty::Style, color| {
            div()
                .min_w_0()
                .typography(style)
                .text_color(color)
                .truncate()
                .child(search::marked(value, targets.pattern.as_ref(), c))
        };
        let line = row()
            .gap(px(6.))
            .child(text(
                &t.title,
                if selected {
                    ty::BODY_TITLE
                } else {
                    ty::BODY_VALUE
                },
                c.text,
            ))
            .when_some(badge, |v, name| {
                v.child(
                    label(tr(name), ty::META, tint)
                        .flex_none()
                        .rounded_full()
                        .px(px(7.))
                        .py(px(1.))
                        .bg(tint.opacity(0.13)),
                )
            });
        let id = t.id.clone();
        let button = action(("forward-target", index), cx, move |a, w, cx| {
            if a.busy {
                return;
            }
            let Some(d) = a.popup.forward.as_mut() else {
                return;
            };
            if let Some(i) = d
                .targets
                .rows
                .iter()
                .position(|&i| d.targets.all[i].id == id)
            {
                d.targets.current = Some(i);
                a.error.clear();
                a.outbox.forward_key = None;
                a.completions.clear();
                d.search.update(cx, |s, cx| s.focus(w, cx));
            }
        })
        .aria_label(t.title.clone())
        .role(gpui::Role::ListBoxOption)
        .aria_selected(selected)
        .tab_stop(false)
        .h(px(48.))
        .w_full()
        .rounded(px(10.))
        .gap(px(10.))
        .px(px(10.))
        .when(selected, |v| v.bg(c.accent.opacity(0.11)))
        .when(!selected, |v| v.hover(move |s| s.bg(c.selected)))
        .when(t.offline, |v| v.opacity(0.72))
        .child(icon(symbol, 15., tint))
        .child(
            col()
                .flex_1()
                .gap(px(2.))
                .child(line)
                .when(!t.meta.is_empty(), |v| {
                    v.child(text(&t.meta, ty::META, c.sub))
                }),
        )
        .when(selected, |v| v.child(icon("check", 15., c.accent)));
        row_box.child(button).pb(px(stride - 48.))
    }

    pub(super) fn forward_list(&self, d: &Dialog, cx: &Cx) -> Div {
        let t = &d.targets;
        let c = self.colors;
        if t.rows.is_empty() {
            return col()
                .min_h(px(120.))
                .items_center()
                .justify_center()
                .child(label(tr("noMatchingSessions"), ty::BODY, c.sub));
        }
        let (groups, header, stride) = t.layout();
        let content = stride * t.rows.len() as f32 + header * groups as f32 - 2.;
        let h = content.clamp(120., 240.);
        let gutter = if content > 240. {
            scrollbar_gutter(cx)
        } else {
            0.
        };
        col().h(px(h)).min_h(px(64.)).child(
            col()
                .id("forward-list")
                .role(gpui::Role::ListBox)
                .aria_label(tr("forwardToSession"))
                .relative()
                .flex_1()
                .mr(px(-8.))
                .pr(px(8. + gutter))
                .child(
                    // Keep the width hint inside the scrollbar gutter so
                    // it only resets offscreen measurements on a resize.
                    col()
                        .size_full()
                        .relative()
                        .child(list_height_hint(&t.list, px(stride)))
                        .child(
                            list(
                                t.list.clone(),
                                cx.processor(|a, i: usize, _, cx| {
                                    a.target_row(i, cx).into_any_element()
                                }),
                            )
                            .size_full(),
                        ),
                )
                .vertical_scrollbar(&t.list),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn destinations_respect_topic_host_history_and_read_only_sources() {
        let remote = forms::qualified("mac", "a");
        let b = Board::index(json!({
            "projects":[{"id":"p","name":"原项目"},{"id":"r","name":"另一个项目","hostId":"mac"}],
            "topics":[{"id":"t","project_id":"p"},{"id":"u","project_id":"p"},{"id":"s","project_id":"r","device":{"state":"offline","name":"Mini"}},{"id":"old","project_id":"p","status":"archived"}],
            "tasks":[{"id":"a","topic_id":"t"},{"id":"inactive","topic_id":"t","race_state":"inactive"},
               {"id":"b","topic_id":"u"},{"id":"c","topic_id":"t"},{"id":"d","topic_id":"old"},{"id":remote,"topic_id":"s","title":"订单"}]
        }));
        let list = candidates(&b, "a", std::slice::from_ref(&remote));
        assert_eq!(
            list.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(),
            vec!["c", remote.as_str(), "b"]
        );
        assert!(list[1].offline && list[1].search.contains("mini"));
        let mut targets = Targets {
            all: list,
            ..Default::default()
        };
        targets.filter("", Some(&remote), true);
        assert_eq!(targets.selected().unwrap().id, remote);
        targets.filter("p", Some(&remote), true);
        assert_eq!(targets.selected().unwrap().id, "c");
        targets.step("up");
        assert_eq!(targets.selected().unwrap().id, "b");
        targets.query = "订单".into();
        targets.filter("p", None, true);
        assert_eq!(targets.count(), 0);
    }

    #[test]
    fn refresh_keeps_the_selected_id_or_requires_a_new_selection() {
        let board = Board::index(json!({
            "projects":[{"id":"p","name":"Checkout"}],
            "topics":[{"id":"t","project_id":"p"}],
            "tasks":[{"id":"source","topic_id":"t"},{"id":"a","topic_id":"t"},
                {"id":"b","topic_id":"t"},{"id":"c","topic_id":"t"}]
        }));
        let mut targets = Targets {
            all: candidates(&board, "source", &[]),
            ..Default::default()
        };
        targets.filter("", None, true);
        targets.step("down");
        assert_eq!(targets.selected().unwrap().id, "b");
        targets.all.swap(0, 1);
        targets.filter("", Some("b"), false);
        assert_eq!(targets.selected().unwrap().id, "b");
        targets.all.remove(0);
        targets.filter("", Some("b"), false);
        assert!(targets.selected().is_none());
        targets.filter("", None, false);
        assert!(targets.selected().is_none());
        targets.step("up");
        assert_eq!(targets.selected().unwrap().id, "c");
        targets.step("down");
        assert_eq!(targets.selected().unwrap().id, "a");
    }
}
