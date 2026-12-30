//! Core's archive and conversation search share an endpoint. Saved timestamps
//! order archived topics. Search uses a distinct-session offset per device.
use super::*;
use std::collections::VecDeque;
mod history;
mod target;
pub(super) use history::ProjectHistory;

struct Source {
    host: String,
    route: String,
    pending: VecDeque<Value>,
}
#[derive(Default)]
pub(super) struct Pager {
    sources: Vec<Source>,
    search: bool,
}
impl Pager {
    pub(super) fn new(
        board: &Board,
        space: &str,
        project: &str,
        query: &str,
        kind: Option<&str>,
    ) -> Self {
        let mut route = format!("spaces/{}/archive?q={}", enc(space), enc(query));
        let mut hosts = vec![];
        if project.is_empty() {
            for item in board.data["projects"].items() {
                let host = owner(item.s("id"));
                if !hosts.contains(&host) {
                    hosts.push(host)
                }
            }
            if hosts.is_empty() {
                hosts.push(String::new())
            }
        } else {
            route.push_str(&format!("&project_id={}", enc(&forms::native_id(project))));
            hosts.push(owner(project))
        }
        if let Some(kind) = kind {
            route.push_str(&format!("&kind={kind}"))
        }
        Self {
            sources: hosts
                .into_iter()
                .map(|host| Source {
                    route: routed(&host, &route),
                    host,
                    pending: VecDeque::new(),
                })
                .collect(),
            search: kind.is_some(),
        }
    }
    pub(super) fn more(&self) -> bool {
        self.sources
            .iter()
            .any(|s| !s.route.is_empty() || !s.pending.is_empty())
    }
    pub(super) fn next(&mut self, core: &Core) -> (Vec<Value>, Option<String>) {
        let mut rows = vec![];
        let mut error = None;
        loop {
            let need: Vec<_> = self
                .sources
                .iter_mut()
                .filter(|s| s.pending.is_empty() && !s.route.is_empty())
                .collect();
            let search = self.search;
            let mut read = |source: &mut Source, result: anyhow::Result<Value>| {
                if let Err(e) = source.fill(result, search) {
                    error = Some(e.to_string())
                }
            };
            // Never block a GPUI frame or perform serial round trips across peers.
            if need.len() == 1 {
                let source = need.into_iter().next().unwrap();
                read(source, core.get(&source.route))
            } else if !need.is_empty() {
                std::thread::scope(|scope| {
                    let jobs: Vec<_> = need
                        .into_iter()
                        .map(|s| {
                            let route = s.route.clone();
                            (s, scope.spawn(move || core.get(&route)))
                        })
                        .collect();
                    for (s, job) in jobs {
                        read(s, job.join().unwrap())
                    }
                })
            }
            if search {
                for source in &mut self.sources {
                    rows.extend(source.pending.drain(..))
                }
                break;
            }
            while rows.len() < 50 {
                let Some(s) = self
                    .sources
                    .iter_mut()
                    .filter(|s| !s.pending.is_empty())
                    .max_by(|a, b| {
                        let a = &a.pending[0];
                        let b = &b.pending[0];
                        a.n("archived_at")
                            .cmp(&b.n("archived_at"))
                            .then_with(|| a.s("id").cmp(b.s("id")))
                    })
                else {
                    break;
                };
                rows.push(s.pending.pop_front().unwrap());
                if s.pending.is_empty() && !s.route.is_empty() {
                    break;
                }
            }
            if rows.len() >= 50 || error.is_some() || !self.more() {
                break;
            }
        }
        (rows, error)
    }
}
impl Source {
    fn fill(&mut self, result: anyhow::Result<Value>, search: bool) -> anyhow::Result<()> {
        let mut value = result?;
        let more = value.yes("more");
        let Some(rows) = value["items"].as_array_mut() else {
            self.route.clear();
            return Ok(());
        };
        if let Some(last) = rows.last().filter(|_| more) {
            if search {
                let (base, offset) = self
                    .route
                    .split_once("&offset=")
                    .unwrap_or((&self.route, "0"));
                self.route = format!(
                    "{base}&offset={}",
                    offset.parse::<usize>().unwrap_or(0) + rows.len()
                )
            } else {
                let base = self.route.split("&before_ms=").next().unwrap_or_default();
                self.route = format!(
                    "{base}&before_ms={}&before_id={}",
                    last.n("archived_at"),
                    enc(last.s("id"))
                )
            }
        } else {
            self.route.clear()
        }
        for mut row in rows.drain(..) {
            if !self.host.is_empty() {
                for name in ["id", "project_id", "topic_id"] {
                    if !row.s(name).is_empty() {
                        row[name] = json!(forms::qualified(&self.host, row.s(name)))
                    }
                }
            }
            self.pending.push_back(row)
        }
        Ok(())
    }
}

use chrono::{Local, TimeZone};
use gpui_component::{label::Label, scroll::ScrollableElement};
use std::time::Instant;

pub(super) struct Archive {
    field: Entity<InputState>,
    rows: Vec<Value>,
    list: ListState,
    page: Option<Pager>,
    request: Instant,
    loading: bool,
    error: String,
    restoring: String,
    selected: Option<usize>,
    target: Option<String>,
    removed: HashSet<String>,
}
impl Cala {
    pub(super) fn archive_state(&self, state: &mut Value) {
        if let Some(v) = &self.archived {
            state["archive_rows"] = json!(v.rows.len());
            state["archive_selected"] = json!(v.selected);
            state["archive_topic"] = json!(
                v.selected
                    .and_then(|i| v.rows.get(i))
                    .map(|row| row.s("id"))
            );
            state["archive_error"] = json!(!v.error.is_empty());
            state["archive_more"] = json!(v.page.as_ref().is_some_and(Pager::more));
        }
    }
    pub(super) fn open_archive(&mut self, w: &mut Window, cx: &mut Cx) {
        let field = cx.new(|cx| InputState::new(w, cx).placeholder(tr("searchTopics")));
        cx.subscribe_in(&field, w, |a, field, event: &InputEvent, w, cx| {
            if a.archived.as_ref().is_some_and(|v| v.field == *field)
                && matches!(event, InputEvent::Change)
            {
                a.archive_query(field.clone(), w, cx)
            }
        })
        .detach();
        self.archive_query(field, w, cx)
    }
    fn archive_query(&mut self, field: Entity<InputState>, w: &mut Window, cx: &mut Cx) {
        let q = field.read(cx).value();
        let page = Pager::new(
            &self.board,
            &self.prefs.space,
            &self.prefs.project,
            q.trim(),
            None,
        );
        let request = Instant::now();
        self.archived = Some(Archive {
            field,
            rows: vec![],
            list: ListState::new(2, ListAlignment::Top, px(400.)),
            page: Some(page),
            request,
            loading: !q.trim().is_empty(),
            error: String::new(),
            restoring: String::new(),
            selected: None,
            target: None,
            removed: HashSet::new(),
        });
        if q.trim().is_empty() {
            self.archive_more(w, cx)
        } else {
            cx.spawn_in(w, async move |weak, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let _ = weak.update_in(cx, |a, w, cx| {
                    if let Some(v) = a.archived.as_mut().filter(|v| v.request == request) {
                        v.loading = false;
                        a.archive_more(w, cx)
                    }
                });
            })
            .detach()
        }
        cx.notify()
    }
    fn archive_more(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(v) = self.archived.as_mut().filter(|v| !v.loading) else {
            return;
        };
        let Some(mut page) = v.page.take() else {
            return;
        };
        let request = v.request;
        v.loading = true;
        v.error.clear();
        cx.notify();
        self.job(
            w,
            cx,
            move |core| Ok((page.next(&core), page)),
            move |a, r, w, cx| {
                let Some(v) = a.archived.as_mut().filter(|v| v.request == request) else {
                    return;
                };
                v.loading = false;
                if let Ok(((rows, error), next)) = r {
                    let before = v.rows.len();
                    v.rows.extend(
                        rows.into_iter()
                            .filter(|row| !v.removed.contains(row.s("id"))),
                    );
                    v.list
                        .splice(before + 1..before + 2, v.rows.len() - before + 1);
                    v.error = error.unwrap_or_default();
                    if next.more() {
                        v.page = Some(next)
                    }
                    if v.seek_target(before) {
                        a.archive_more(w, cx)
                    }
                }
                cx.notify()
            },
        )
    }
    fn restore_topic(&mut self, index: usize, w: &mut Window, cx: &mut Cx) {
        let Some(v) = self.archived.as_mut().filter(|v| v.restoring.is_empty()) else {
            return;
        };
        let Some(row) = v.rows.get(index) else { return };
        let id = row.s("id").to_owned();
        v.target = None;
        v.restoring = id.clone();
        let request = v.request;
        v.selected = Some(index);
        v.error.clear();
        self.focus.focus(w, cx);
        let route = resource("topics", &id, "archive");
        cx.notify();
        self.job(
            w,
            cx,
            move |core| core.request("DELETE", &route, Value::Null),
            move |a, r, w, cx| {
                if r.is_ok() {
                    a.poll_board(true, w, cx)
                }
                let Some(v) = a.archived.as_mut() else { return };
                if v.request != request {
                    if r.is_ok() {
                        let field = v.field.clone();
                        a.archive_query(field, w, cx)
                    }
                    return;
                }
                v.restoring.clear();
                match r {
                    Ok(_) => {
                        v.removed.insert(id);
                        v.rows.remove(index);
                        v.list.splice(index + 1..index + 2, 0);
                        if v.rows.is_empty() {
                            v.selected = None;
                            v.field.update(cx, |s, cx| s.focus(w, cx))
                        } else {
                            let i = index.min(v.rows.len() - 1);
                            v.selected = Some(i);
                            v.list.scroll_to_reveal_item(i + 1)
                        }
                    }
                    Err(e) => v.error = e.to_string(),
                }
                cx.notify()
            },
        )
    }
    pub(super) fn archive_key(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Cx) -> bool {
        if self.panel == Some(Panel::BoardMenu) {
            match k.key.as_str() {
                "home" => self.popup.option = Some(0),
                "end" => self.popup.option = Some(1),
                "up" | "down" => {
                    self.popup.option = Some(
                        self.popup
                            .option
                            .map_or(usize::from(k.key == "up"), |i| 1 - i),
                    )
                }
                "enter" | "space" => self.go(
                    if self.popup.option == Some(1) {
                        Page::Archive
                    } else {
                        Page::Stats
                    },
                    w,
                    cx,
                ),
                _ => return false,
            }
            return true;
        }
        if self.panel.is_some() || self.bot_has_focus(w, cx) {
            return false;
        }
        let Some(v) = self.archived.as_mut() else {
            return false;
        };
        let entry = v.field.focus_handle(cx).is_focused(w);
        if v.field.read(cx).is_composing() {
            return false;
        }
        let up = k.key == "up" || k.key == "tab" && k.modifiers.shift;
        let n = v.rows.len();
        match k.key.as_str() {
            "enter" | "space" if !entry && v.selected.is_some() => {
                let i = v.selected.unwrap();
                self.restore_topic(i, w, cx)
            }
            "tab" | "down" | "up" | "home" | "end" => {
                let i = if entry { None } else { v.selected };
                let next = match k.key.as_str() {
                    "home" | "end" if entry => return false,
                    "home" => Some(0),
                    "end" => n.checked_sub(1),
                    _ if up => i.and_then(|i| i.checked_sub(1)),
                    _ => Some(i.map_or(0, |i| i + 1)),
                };
                v.target = None;
                v.selected = next.filter(|i| *i < n);
                if let Some(i) = v.selected {
                    self.focus.focus(w, cx);
                    if k.key == "end" {
                        v.list.scroll_to_end()
                    } else {
                        v.list.scroll_to_reveal_item(i + 1)
                    }
                } else {
                    v.list.scroll_to_reveal_item(0);
                    v.field.update(cx, |s, cx| s.focus(w, cx))
                }
            }
            _ => return false,
        }
        true
    }
}

fn stamp(ms: i64, locale: &str) -> String {
    let pattern = match locale {
        "zh-CN" | "ja" => "%-m月%-d日",
        "ko" => "%-m월 %-d일",
        "en" => "%b %-d",
        _ => "%-d/%m",
    };
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|t| t.format(pattern).to_string())
        .unwrap_or_default()
}
impl Cala {
    pub(super) fn project_caption(&self) -> Div {
        let c = self.colors;
        let current = &self.prefs.project;
        row()
            .gap(px(5.))
            .max_w(relative(0.46))
            .child(icon(
                if current.is_empty() {
                    "layout-grid"
                } else {
                    "folder"
                },
                15.,
                c.sub,
            ))
            .child(label(
                if current.is_empty() {
                    tr("allProjects")
                } else {
                    self.project_label(self.board.project(current))
                },
                ty::FIELD_HINT,
                c.sub,
            ))
    }
    fn archive_heading(&self, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let v = self.archived.as_ref().unwrap();
        let focused = v.field.focus_handle(cx).is_focused(w);
        col()
            .pt(px(20.))
            .pb(px(20.))
            .gap(px(24.))
            .child(
                row()
                    .h(px(36.))
                    .gap(px(12.))
                    .child(
                        action("back-to-board", cx, |a, w, cx| a.go(Page::Board, w, cx))
                            .aria_label(tr("backToBoard"))
                            .h_full()
                            .w(px(52.))
                            .justify_center()
                            .flex_none()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(c.seam)
                            .bg(c.card)
                            .hover(move |s| s.bg(c.selected))
                            .child(icon("arrow-left", 18., c.text)),
                    )
                    .child(
                        row()
                            .gap(px(8.))
                            .child(icon("archive", 19., c.sub))
                            .child(label(tr("archived"), ty::PAGE, c.text)),
                    )
                    .child(spacer())
                    .child(self.project_caption()),
            )
            .child(
                action("archive-query", cx, |a, w, cx| {
                    if let Some(v) = a.archived.as_mut() {
                        v.selected = None;
                        v.field.update(cx, |s, cx| s.focus(w, cx))
                    }
                })
                .cursor_text()
                .h(px(37.5))
                .px(px(12.))
                .gap(px(10.))
                .rounded(px(10.))
                .bg(c.surface)
                .border_1()
                .border_color(if focused { c.accent } else { c.seam })
                .when(focused, |v| {
                    v.shadow(vec![BoxShadow {
                        inset: false,
                        color: c.accent.opacity(0.1),
                        offset: Point::default(),
                        blur_radius: px(1.),
                        spread_radius: px(3.),
                    }])
                })
                .child(icon("search", 16., c.sub))
                .child(
                    col().flex_1().child(
                        Input::new(&v.field)
                            .aria_label(tr("searchTopicsLabel"))
                            .appearance(false)
                            .bordered(false)
                            .focus_bordered(false)
                            .px_0()
                            .text_size(ty::BODY.size())
                            .cleanable(true),
                    ),
                ),
            )
    }
    fn archive_row(&self, t: &Value, index: usize, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let v = self.archived.as_ref().unwrap();
        let title = title(t).to_owned();
        let restore = format!("{}{title}", tr("restorePrefix"));
        let restoring = v.restoring == t.s("id");
        let focused = v.selected == Some(index) && !v.field.focus_handle(cx).is_focused(w);
        row()
            .w_full()
            .gap(px(12.))
            .px(px(8.))
            .py(px(16.))
            .border_b_1()
            .border_color(c.seam)
            .child(icon("file-text", 17., c.sub))
            .child(
                col()
                    .flex_1()
                    .gap(px(4.))
                    .child(
                        div()
                            .typography(ty::TEXT_ROW)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c.text)
                            .child(
                                Label::new(title)
                                    .id(format!("archived-{}", t.s("id")))
                                    .selectable(true),
                            ),
                    )
                    .when(self.prefs.project.is_empty(), |r| {
                        r.child(
                            row()
                                .gap(px(4.))
                                .h(px(16.5))
                                .child(icon("folder", 12., c.sub))
                                .child(label(
                                    self.project_label(self.board.project(t.s("project_id"))),
                                    ty::META,
                                    c.sub,
                                )),
                        )
                    }),
            )
            .child(
                label(
                    stamp(t.n("archived_at"), &self.prefs.locale),
                    ty::META,
                    c.sub,
                )
                .flex_none(),
            )
            .child(
                action(("restore-archive", index), cx, move |a, w, cx| {
                    a.restore_topic(index, w, cx)
                })
                .role(gpui::Role::Button)
                .aria_label(restore)
                .h(px(38.))
                .flex_none()
                .px(px(16.))
                .gap(px(8.))
                .rounded(px(8.))
                .border_1()
                .bg(c.card)
                .border_color(c.seam)
                .when(focused, |b| b.shadow(c.focus_ring(2., 0.9)))
                .hover(move |s| s.bg(c.selected))
                .when(!v.restoring.is_empty() && !restoring, |b| {
                    b.tab_stop(false).opacity(0.58)
                })
                .child(icon(
                    if restoring {
                        "loader-circle"
                    } else {
                        "rotate-ccw"
                    },
                    16.,
                    c.text,
                ))
                .child(label(tr("restore"), ty::CONTROL, c.text)),
            )
    }
    pub(super) fn archive_view(&self, cx: &Cx) -> Div {
        let c = self.colors;
        let Some(v) = &self.archived else {
            return col();
        };
        // The list knows its exact height only after every row has been
        // measured. Row minima suffice for a virtualized archive.
        let height = v.list.viewport_bounds().size.height;
        let row_height = if self.prefs.project.is_empty() {
            73.5
        } else {
            53.
        };
        let scrolling = v.list.is_scrolled_to_end().is_some()
            || (height > px(0.) && px(166. + row_height * v.rows.len() as f32) > height);
        let feed = list(
            v.list.clone(),
            cx.processor(move |a, index: usize, w, cx| {
                let Some(v) = &a.archived else {
                    return div().into_any_element();
                };
                let mut holder = col().w_full().items_center();
                let body = if index == 0 {
                    a.archive_heading(w, cx)
                } else if let Some(t) = v.rows.get(index - 1) {
                    a.archive_row(t, index - 1, w, cx)
                } else {
                    if v.page.is_some() && !v.loading && v.error.is_empty() {
                        cx.defer_in(w, |a, w, cx| a.archive_more(w, cx))
                    }
                    let mut footer = col().items_center().pb(px(28.));
                    if !v.error.is_empty() {
                        footer = footer.child(
                            row()
                                .gap(px(12.))
                                .py(px(16.))
                                .child(label(v.error.clone(), ty::BODY, c.red))
                                .when(v.page.is_some(), |r| {
                                    r.child(button(
                                        "archive-retry",
                                        tr("retry"),
                                        false,
                                        c,
                                        cx,
                                        Self::archive_more,
                                    ))
                                }),
                        )
                    } else if v.loading || v.rows.is_empty() {
                        let key = if v.loading {
                            "loading"
                        } else if v.field.read(cx).value().is_empty() {
                            "noArchivedTopics"
                        } else {
                            "noMatchingTopics"
                        };
                        footer = footer.child(row().h(px(92.)).justify_center().child(label(
                            tr(key),
                            ty::FIELD,
                            c.sub,
                        )))
                    }
                    footer
                };
                holder = holder.child(body.w_full().max_w(px(1084.)));
                holder.into_any_element()
            }),
        )
        .flex_1()
        .w_full();
        col()
            .relative()
            .h_full()
            .flex_1()
            .p(px(10.))
            .px(px(38.))
            .when(scrolling, |v| v.pr(px(38. + scrollbar_gutter(cx))))
            .child(feed)
            .vertical_scrollbar(&v.list)
    }
}

impl Cala {
    pub(super) fn board_menu(&self, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        popup("board-options", 208., c)
            .p(px(4.))
            .gap_0()
            .max_w(px(208.))
            .rounded(px(10.))
            .children(
                [
                    ("chart-no-axes-column", "tokenStatistics", Page::Stats),
                    ("archive", "archived", Page::Archive),
                ]
                .into_iter()
                .enumerate()
                .map(|(i, (glyph, key, page))| {
                    action(("board-option", i), cx, move |a, w, cx| a.go(page, w, cx))
                        .h(px(36.))
                        .flex_none()
                        .gap(px(10.))
                        .px(px(10.))
                        .rounded(px(6.))
                        .when(self.popup.option == Some(i), |v| v.bg(c.selected))
                        .hover(move |s| s.bg(c.selected))
                        .child(icon(glyph, 16., c.text))
                        .child(label(tr(key), ty::CONTROL, c.text))
                }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Source, VecDeque, json};
    #[test]
    fn qualify_after_advancing_raw_cursor() {
        let mut source = Source {
            host: "peer".into(),
            route: "archive?q=%26".into(),
            pending: VecDeque::new(),
        };
        source
            .fill(
                Ok(json!({"items":[{"id":"p:1","archived_at":501,"project_id":"P"}],"more":true})),
                false,
            )
            .unwrap();
        assert_eq!(source.route, "archive?q=%26&before_ms=501&before_id=p%3A1");
        assert_eq!(source.pending[0]["id"], r#"["peer","p:1"]"#);
        source
            .fill(
                Ok(json!({"items":[{"id":"two","archived_at":240}],"more":true})),
                false,
            )
            .unwrap();
        assert_eq!(source.route, "archive?q=%26&before_ms=240&before_id=two");
    }
}
