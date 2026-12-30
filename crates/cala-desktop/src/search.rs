//! Global Go To. Title matches are local. A debounced Core query replaces
//! matching task rows with a snippet and an exact message destination.
use super::*;
use archive::Pager;
use forms::{native_id, qualified};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Project,
    Topic,
    Task,
    Quick,
    Create,
    Settings,
}
#[derive(Clone)]
struct Hit {
    kind: Kind,
    id: String,
    project: String,
    text: String,
    hint: String,
    event: i64,
}
impl Hit {
    fn action(kind: Kind, key: &str) -> Self {
        Self {
            kind,
            id: String::new(),
            project: String::new(),
            text: tr(key),
            hint: String::new(),
            event: 0,
        }
    }
}
#[derive(Default)]
pub(super) struct Search {
    project: String,
    scope: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    pattern: Option<regex::Regex>,
    kind: usize,
    term: String,
    command: bool,
    hits: Vec<Hit>,
    current: usize,
    remote: Vec<Value>,
    scroll: UniformListScrollHandle,
    list: ScrollHandle,
    request: Option<Instant>,
    next: Option<Pager>,
    pending: bool,
    posting: bool,
    error: String,
    key: String,
}
/// Go To and Forward use the same project list, key navigation and anchor.
pub(super) struct ProjectPicker {
    index: usize,
    anchor: Bounds<Pixels>,
    scroll: ScrollHandle,
}
fn rank(title: &str, term: &str, scoped: bool, snippet: bool) -> Option<u8> {
    let folded = title.to_lowercase();
    if folded == term {
        return Some(0);
    }
    if scoped && folded.contains(term) {
        return Some(if folded.starts_with(term) { 1 } else { 2 });
    }
    snippet.then_some(3)
}
impl Cala {
    pub(super) fn goto_state(&self, state: &mut Value) {
        let search = self.panel == Some(Panel::Search);
        state["goto"] = json!(search);
        if search {
            let s = &self.goto;
            state["matches"] = json!(s.hits.len());
            state["snippets"] = json!(s.remote.len());
            state["cursor"] = json!(s.current);
            state["goto_menu"] = json!(self.popup.project_picker.is_some());
            state["goto_error"] = json!(!s.error.is_empty());
            state["goto_scoped"] = json!(!s.project.is_empty());
            state["goto_active"] = json!(s.hits.get(s.current).map(|h| format!("{:?}", h.kind)))
        }
        if let Some(ch) = &self.chat {
            state["find_open"] = json!(ch.find.open);
            state["find_event"] = json!(ch.find.hit());
            state["find_ordinal"] = json!(ch.find.local_hit());
            state["find_aligned"] = json!(ch.find.hit().is_some() && ch.find.align.is_none());
        }
    }
    pub(super) fn open_search(&mut self, w: &mut Window, cx: &mut Cx) {
        self.goto = Search {
            project: self.prefs.project.clone(),
            ..Default::default()
        };
        self.query.update(cx, |s, cx| {
            s.set_placeholder(tr("goToOrStartWork"), w, cx);
            s.set_value("", w, cx);
            s.focus(w, cx)
        });
        self.rank_results()
    }
    pub(super) fn rank_results(&mut self) {
        let inspiration = self.space().s("inspiration_id").to_owned();
        let inspiration_name = tr("inspiration");
        let s = &mut self.goto;
        let current = s.hits.get(s.current).map(|h| (h.kind, h.id.clone()));
        s.hits.clear();
        let lower = s.term.to_lowercase();
        let q = lower.as_str();
        if s.command {
            for (kind, key) in [(Kind::Create, "newTopic"), (Kind::Settings, "settings")] {
                let row = Hit::action(kind, key);
                if row.text.to_lowercase().contains(q) {
                    s.hits.push(row)
                }
            }
        } else {
            let mut hits = vec![];
            let recent = self.prefs.visits.get(&self.prefs.space);
            let remote: HashMap<_, _> = s
                .remote
                .iter()
                .enumerate()
                .map(|(i, v)| (v.s("id"), (i, v)))
                .collect();
            let mut add = |kind: Kind, row: &Value, topic: &Value| {
                let id = row.s("id");
                let project = if kind == Kind::Project {
                    id
                } else {
                    topic.s("project_id")
                };
                let same = s.project.is_empty() || s.project == project;
                let text = if kind == Kind::Project && id == inspiration {
                    &inspiration_name
                } else {
                    title(row)
                };
                let snippet = if kind == Kind::Task {
                    remote.get(id)
                } else {
                    None
                };
                let order = if q.is_empty() {
                    if !same {
                        return;
                    }
                    let Some(rank) = recent.and_then(|list| list.iter().position(|v| v == id))
                    else {
                        return;
                    };
                    rank
                } else {
                    let Some(rank) = rank(text, q, same, snippet.is_some()) else {
                        return;
                    };
                    rank as usize
                };
                let hint = if let Some((_, item)) = snippet {
                    item.s("snippet").replace('\n', " ")
                } else if s.project == project || kind == Kind::Project {
                    String::new()
                } else {
                    let name = if project == inspiration {
                        &inspiration_name
                    } else {
                        self.board.project(project).s("name")
                    };
                    if kind == Kind::Topic {
                        name.to_owned()
                    } else {
                        format!("{name} / {}", title(topic))
                    }
                };
                let sort = if order == 3 {
                    snippet.map(|(i, _)| *i).unwrap_or(0)
                } else {
                    0
                };
                hits.push((
                    order,
                    project != s.project,
                    sort,
                    Hit {
                        kind,
                        id: id.into(),
                        project: project.into(),
                        text: text.to_owned(),
                        hint,
                        event: snippet.map_or(0, |(_, item)| item.n("event_id")),
                    },
                ))
            };
            if matches!(s.kind, 0 | 1) {
                for p in self.board.data["projects"].items() {
                    add(Kind::Project, p, p)
                }
            }
            for t in self.board.data["topics"]
                .items()
                .iter()
                .filter(|t| t.s("status") != "archived")
            {
                if matches!(s.kind, 0 | 2) {
                    add(Kind::Topic, t, t)
                }
                if matches!(s.kind, 0 | 3) {
                    for task in self.board.tasks(t.s("id")) {
                        add(Kind::Task, task, t)
                    }
                }
            }
            for item in &s.remote {
                if self.board.task(item.s("id")).is_null() {
                    add(Kind::Task, item, item)
                }
            }
            hits.sort_by(|a, b| {
                a.0.cmp(&b.0)
                    .then(a.1.cmp(&b.1))
                    .then(a.2.cmp(&b.2))
                    .then_with(|| a.3.text.cmp(&b.3.text))
            });
            let exact = hits.first().is_some_and(|hit| hit.0 == 0);
            if q.is_empty() {
                hits.truncate(8)
            }
            s.hits.extend(hits.into_iter().map(|t| t.3));
            if !q.is_empty() {
                let mut quick = Hit::action(
                    Kind::Quick,
                    if s.project.is_empty() {
                        "chooseAProjectToCreateATopic"
                    } else {
                        "createTopic"
                    },
                );
                if !s.project.is_empty() {
                    quick.hint = if exact {
                        format!("“{}”", s.term)
                    } else {
                        format!(
                            "{}{}",
                            tr("in"),
                            if s.project == inspiration {
                                &inspiration_name
                            } else {
                                self.board.project(&s.project).s("name")
                            }
                        )
                    }
                }
                s.hits.insert(if exact { s.hits.len() } else { 0 }, quick)
            }
        }
        s.current = current
            .and_then(|(kind, id)| s.hits.iter().position(|h| h.id == id && h.kind == kind))
            .unwrap_or(0);
    }
    pub(super) fn query_changed(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.panel != Some(Panel::Search) || self.goto.posting {
            return;
        }
        let value = self.query.read(cx).value();
        let command = value.starts_with('>');
        let text = value.strip_prefix('>').unwrap_or(&value).trim();
        self.goto = Search {
            project: std::mem::take(&mut self.goto.project),
            kind: self.goto.kind,
            command,
            term: text.into(),
            key: uuid::Uuid::new_v4().to_string(),
            pattern: if text.is_empty() {
                None
            } else {
                regex::RegexBuilder::new(&regex::escape(text))
                    .case_insensitive(true)
                    .build()
                    .ok()
            },
            ..Default::default()
        };
        self.rank_results();
        cx.notify();
        if command || text.is_empty() || !matches!(self.goto.kind, 0 | 3) {
            return;
        }
        let request = Instant::now();
        self.goto.request = Some(request);
        self.goto.pending = true;
        let kind = if self.goto.kind == 3 { "task" } else { "all" };
        self.goto.next = Some(Pager::new(
            &self.board,
            &self.prefs.space,
            &self.goto.project,
            text,
            Some(kind),
        ));
        cx.spawn_in(w, async move |weak, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(120))
                .await;
            let _ = weak.update_in(cx, |a, w, cx| {
                if a.goto.request == Some(request) && a.panel == Some(Panel::Search) {
                    a.goto.pending = false;
                    a.more_matches(w, cx)
                }
            });
        })
        .detach()
    }
    fn more_matches(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.goto.pending || self.panel != Some(Panel::Search) {
            return;
        }
        let Some(mut next) = self.goto.next.take() else {
            return;
        };
        let request = self.goto.request;
        self.goto.pending = true;
        self.job(
            w,
            cx,
            move |core| Ok((next.next(&core), next)),
            move |a, result, _, cx| {
                if a.panel != Some(Panel::Search) || a.goto.request != request {
                    return;
                }
                a.goto.pending = false;
                if let Ok(((rows, error), next)) = result {
                    if next.more() {
                        a.goto.next = Some(next)
                    }
                    a.goto.remote.extend(rows);
                    a.goto.error = error.unwrap_or_default();
                    a.rank_results();
                    cx.notify()
                }
            },
        )
    }
    pub(super) fn reveal_topic(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let pid = self.board.topic(id).s("project_id").to_owned();
        self.collapsed.remove(id);
        self.project(&pid, w, cx);
        self.board_layout.reveal(&self.board, id);
    }
    fn start_from_search(&mut self, w: &mut Window, cx: &mut Cx) {
        let s = &mut self.goto;
        if s.project.is_empty() {
            return self.open_scope(w, cx);
        }
        if s.posting {
            return;
        }
        let project = s.project.clone();
        let host = owner(&project);
        let mut body = forms::Form::project_choice(self.board.project(&project));
        body["project_id"] = json!(native_id(&project));
        body["title"] = json!(forms::prompt_title(&s.term));
        body["prompt"] = json!(s.term);
        body["auto_title"] = json!(true);
        let key = s.key.clone();
        let unconfirmed = tr("operationUnknown").replace("{id}", &key);
        s.posting = true;
        s.error.clear();
        cx.notify();
        self.job(
            w,
            cx,
            move |core| {
                let v = core.send("POST", &routed(&host, "topics/start"), body, Some(&key))?;
                let id = v["task"].s("id");
                anyhow::ensure!(!id.is_empty(), unconfirmed);
                Ok(qualified(&host, id))
            },
            move |a, result, w, cx| {
                a.goto.posting = false;
                match result {
                    Ok(id) => {
                        a.project(&project, w, cx);
                        a.open_session(&id, false, w, cx);
                        a.poll_board(true, w, cx)
                    }
                    Err(error) => {
                        if api::is_rejected(&error) {
                            a.goto.key = uuid::Uuid::new_v4().to_string();
                        }
                        a.goto.error = error.to_string()
                    }
                }
                cx.notify()
            },
        )
    }
    fn new_from_search(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.goto.posting {
            return;
        }
        let q = if self.goto.command {
            String::new()
        } else {
            self.query.read(cx).value().to_string()
        };
        self.new_topic(Some(self.goto.project.clone()), w, cx);
        if !q.is_empty()
            && let Some(p) = &self.form.prompt
        {
            p.update(cx, |s, cx| s.set_value(q, w, cx))
        }
        self.goto = Default::default();
    }
    pub(super) fn enter(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.panel != Some(Panel::Search)
            || self.query.read(cx).is_composing()
            || self.goto.posting
        {
            return;
        }
        let Some(hit) = self.goto.hits.get(self.goto.current).cloned() else {
            return;
        };
        match hit.kind {
            Kind::Quick => return self.start_from_search(w, cx),
            Kind::Create => return self.new_from_search(w, cx),
            Kind::Settings => return self.go(Page::Settings(0), w, cx),
            _ => (),
        }
        let visits = self
            .prefs
            .visits
            .entry(self.prefs.space.clone())
            .or_default();
        visits.retain(|id| *id != hit.id);
        visits.insert(0, hit.id.clone());
        visits.truncate(16);
        let term = std::mem::take(&mut self.goto.term);
        if hit.kind == Kind::Topic {
            self.reveal_topic(&hit.id, w, cx)
        } else {
            self.project(&hit.project, w, cx);
            if hit.kind == Kind::Task {
                self.open_session(&hit.id, false, w, cx);
                if hit.event > 0 {
                    self.open_match(hit.event, &term, w, cx)
                }
            }
        }
    }
}

pub(super) fn marked(text: &str, re: Option<&regex::Regex>, c: Colors) -> StyledText {
    let style = HighlightStyle {
        color: Some(c.info),
        background_color: Some(c.info.opacity(0.14)),
        ..Default::default()
    };
    let ranges = re
        .into_iter()
        .flat_map(|re| re.find_iter(text))
        .map(|m| (m.range(), style));
    StyledText::new(text.to_owned()).with_highlights(ranges)
}
pub(super) fn wrapped(key: &str, current: usize, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    match key {
        "up" => (current + len - 1) % len,
        "home" => 0,
        "end" => len - 1,
        _ => (current + 1) % len,
    }
}
impl Cala {
    pub(super) fn back_search(&mut self, w: &mut Window, cx: &mut Cx) -> bool {
        if self.panel == Some(Panel::Search) && self.goto.posting {
            return true;
        }
        if self.popup.project_picker.take().is_some() {
            self.focus_project_query(w, cx);
            cx.notify();
            return true;
        }
        false
    }
    fn focus_project_query(&self, w: &mut Window, cx: &mut Cx) {
        self.popup
            .forward
            .as_ref()
            .map_or(&self.query, |v| &v.search)
            .update(cx, |s, cx| s.focus(w, cx));
    }
    fn scope_project(&self) -> &str {
        self.popup
            .forward
            .as_ref()
            .map_or(&self.goto.project, |v| &v.project)
    }
    pub(super) fn open_scope(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.goto.posting || self.busy {
            return;
        }
        let i = self.board.data["projects"]
            .items()
            .iter()
            .position(|p| p.s("id") == self.scope_project())
            .map_or(0, |i| i + 1);
        let scroll = ScrollHandle::new();
        scroll.scroll_to_item(i);
        self.popup.project_picker = Some(ProjectPicker {
            index: i,
            scroll,
            anchor: if self.panel == Some(Panel::Forward) {
                self.popup.trigger
            } else {
                self.goto.scope.get()
            },
        });
        self.completions.clear();
        self.panel_focus.focus(w, cx);
        cx.notify()
    }
    fn select_scope(&mut self, index: usize, w: &mut Window, cx: &mut Cx) {
        let project = if index == 0 {
            String::new()
        } else {
            self.board.data["projects"][index - 1].s("id").to_owned()
        };
        self.popup.project_picker = None;
        self.focus_project_query(w, cx);
        if let Some(d) = &mut self.popup.forward {
            d.project = project;
            self.filter_forwards(cx)
        } else {
            self.goto.project = project;
            self.query_changed(w, cx)
        }
    }
    pub(super) fn goto_key(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Cx) -> bool {
        let key = k.key.as_str();
        if let Some(menu) = &mut self.popup.project_picker {
            let i = menu.index;
            match key {
                "down" | "up" | "home" | "end" => {
                    let next = wrapped(key, i, self.board.data["projects"].items().len() + 1);
                    menu.index = next;
                    menu.scroll.scroll_to_item(next)
                }
                "enter" | "space" => self.select_scope(i, w, cx),
                "escape" => {
                    self.back_search(w, cx);
                }
                _ => return false,
            }
            return true;
        }
        if self.panel != Some(Panel::Search) || self.query.read(cx).is_composing() {
            return false;
        }
        if key == "escape" {
            self.back(w, cx);
            return true;
        }
        if self.goto.posting {
            return true;
        }
        if !matches!(key, "up" | "down") || k.modifiers.modified() {
            return false;
        }
        let s = &mut self.goto;
        s.current = wrapped(key, s.current, s.hits.len());
        if s.hits.len() > 32 {
            s.scroll.scroll_to_item(s.current, ScrollStrategy::Nearest)
        } else {
            s.list
                .scroll_to_item(s.current + usize::from(s.term.is_empty()))
        }
        true
    }
    pub(super) fn goto_picker(&self, w: &Window, cx: &Cx) -> Option<Stateful<Div>> {
        let menu = self.popup.project_picker.as_ref()?;
        let i = menu.index;
        let c = self.colors;
        let b = menu.anchor;
        let items = self.board.data["projects"].items();
        let forward = self.panel == Some(Panel::Forward);
        let width = (f32::from(b.size.width) + if forward { 0. } else { 28. }).clamp(116., 296.);
        let offset = if forward {
            point((b.size.width - px(width)) * 0.5, px(6.))
        } else {
            point(px(0.), px(5.))
        };
        let mut list = popup("goto-projects", width, c)
            .max_w(px(296.))
            .max_h((w.viewport_size().height - px(144.)).clamp(px(82.), px(388.)))
            .overflow_y_scroll()
            .track_scroll(&menu.scroll)
            .p(px(4.))
            .gap_0()
            .rounded(px(10.));
        for j in 0..=items.len() {
            let (id, name) = if j == 0 {
                ("", tr("allProjects"))
            } else {
                let p = &items[j - 1];
                (p.s("id"), self.project_label(p))
            };
            list = list.child(
                action(("goto-project", j), cx, move |a, w, cx| {
                    a.select_scope(j, w, cx)
                })
                .px(px(10.))
                .gap(px(8.))
                .rounded(px(6.))
                .h(px(38.))
                .flex_none()
                .when(i == j, |v| v.bg(c.selected))
                .hover(move |v| v.bg(c.selected))
                .child(label(name, ty::CONTROL, c.text).flex_1())
                .when(self.scope_project() == id, |v| {
                    v.child(icon("check", 15., c.text))
                }),
            )
        }
        Some(
            click_area("outside-goto-picker", cx, Self::back)
                .absolute()
                .inset_0()
                .occlude()
                .cursor_default()
                .child(
                    anchored()
                        .attach(b, Anchor::BottomLeft)
                        .anchor(Anchor::TopLeft)
                        .offset(offset)
                        .snap_to_window_with_margin(px(8.))
                        .child(list),
                ),
        )
    }
    fn goto_result(&self, index: usize, cx: &Cx) -> Stateful<Div> {
        let s = &self.goto;
        let h = &s.hits[index];
        let c = self.colors;
        let selected = s.current == index;
        let command = matches!(h.kind, Kind::Create | Kind::Settings);
        let (glyph, kind) = match h.kind {
            Kind::Topic => ("diamond", "topicLabel"),
            Kind::Task => ("arrow-up-right", "taskLabel"),
            Kind::Project => ("folder", "project"),
            Kind::Quick => ("plus", ""),
            _ => ("arrow-up-right", ""),
        };
        let submit = h.kind == Kind::Quick;
        let title = if submit && s.posting {
            tr("creatingTopic")
        } else {
            h.text.clone()
        };
        let more = !h.hint.is_empty() && !(submit && s.posting);
        let pattern = if command || submit {
            None
        } else {
            s.pattern.as_ref()
        };
        action(("goto-hit", index), cx, move |a, w, cx| {
            a.goto.current = index;
            a.enter(w, cx)
        })
        .h(px(if s.hits.len() > 32 || more && !submit {
            54.
        } else {
            44.
        }))
        .w_full()
        .flex_none()
        .gap(px(12.))
        .px(px(10.))
        .rounded(px(10.))
        .when(selected, |v| v.bg(c.selected))
        .when(!selected && submit && index > 0, |v| {
            v.border_t_1().rounded_none().border_color(c.seam)
        })
        .on_hover(cx.listener(move |a, over: &bool, _, cx| {
            if *over && !a.goto.posting && a.goto.current != index {
                a.goto.current = index;
                cx.notify()
            }
        }))
        .child(icon(
            if submit && s.posting {
                "loader-circle"
            } else {
                glyph
            },
            16.,
            c.sub,
        ))
        .child(
            col()
                .flex_1()
                .gap(px(2.))
                .child(
                    div()
                        .truncate()
                        .typography(if command { ty::LARGE } else { ty::TEXT_ROW })
                        .text_color(c.text)
                        .font_weight(if selected || submit {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .child(marked(&title, pattern, c)),
                )
                .when(more && !submit, |v| {
                    v.child(
                        div()
                            .truncate()
                            .typography(ty::INLINE_META)
                            .text_color(c.sub)
                            .child(marked(&h.hint, pattern, c)),
                    )
                }),
        )
        .when(more && submit, |v| {
            v.child(label(h.hint.clone(), ty::META, c.sub).max_w(relative(0.52)))
        })
        .when(!kind.is_empty(), |v| {
            v.child(label(tr(kind), ty::META, c.sub).flex_none())
        })
        .child(icon("corner-down-left", 15., c.sub).when(!selected, |v| v.invisible()))
    }
    fn goto_results(&self, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let s = &self.goto;
        let count = s.hits.len();
        let height = (w.viewport_size().height * 0.45).min(px(372.));
        let mut list = col().px(px(8.)).py(px(4.)).max_h(height);
        if count > 32 {
            list = list.child(
                uniform_list(
                    "results",
                    count,
                    cx.processor(move |a, range: std::ops::Range<usize>, w, cx| {
                        if range.end + 4 >= count
                            && !a.goto.pending
                            && a.goto.next.is_some()
                            && a.goto.error.is_empty()
                        {
                            let weak = cx.weak_entity();
                            w.on_next_frame(move |w, cx| {
                                let _ = weak.update(cx, |a, cx| a.more_matches(w, cx));
                            });
                        }
                        range
                            .filter(|i| *i < a.goto.hits.len())
                            .map(|i| a.goto_result(i, cx))
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&s.scroll)
                .h(height - px(8.))
                .w_full(),
            );
            return list;
        }
        let mut rows = col()
            .id("goto-results")
            .max_h(height - px(8.))
            .overflow_y_scroll()
            .track_scroll(&s.list);
        if s.term.is_empty() {
            rows = rows.child(row().h(px(32.5)).px(px(12.)).flex_none().child(label(
                tr(if s.command { "actions" } else { "recent" }),
                ty::NOTE,
                c.sub,
            )))
        }
        if count == 0 {
            rows = rows.child(row().h(px(44.)).px(px(12.)).flex_none().child(label(
                tr(if s.term.is_empty() {
                    "noRecentVisits"
                } else {
                    "noResults"
                }),
                ty::FIELD,
                c.sub,
            )))
        }
        list.child(rows.children((0..count).map(|i| self.goto_result(i, cx))))
    }
}

impl Cala {
    fn search_span(&self, w: &Window) -> (Pixels, Pixels) {
        let width = f32::from(w.viewport_size().width);
        let left = if self.prefs.compact {
            76.
        } else {
            (width * 0.18).clamp(220., 262.) + 16.
        };
        (px(left), px((width - left - 32.).clamp(200., 600.)))
    }

    // An inline web view receives its own clicks, just like an iframe. Only
    // replace it with a still when a popup could actually cover the pane.
    pub(super) fn inline_web_visible(&self, ch: &session::Chat, w: &Window) -> bool {
        match self.panel {
            None => true,
            Some(Panel::Search) if self.popup.project_picker.is_none() && self.split.is_none() => {
                let (left, width) = self.search_span(w);
                w.viewport_size().width - px(self.session_width(ch.full, w)) >= left + width
            }
            _ => false,
        }
    }

    pub(super) fn search_view(&self, w: &Window, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let s = &self.goto;
        let (left, width) = self.search_span(w);
        let focused = self.query.focus_handle(cx).is_focused(w);
        let bounds = s.scope.clone();
        let name = if s.project.is_empty() {
            tr("allProjects")
        } else {
            self.project_label(self.board.project(&s.project))
        };
        let scope = row()
            .h(px(52.))
            .flex_none()
            .px(px(16.))
            .pt(px(2.))
            .pb(px(8.))
            .gap(px(5.))
            .child(
                label(
                    first(self.space().s("icon"), "🏝️").to_owned(),
                    ty::CAPTION,
                    c.text,
                )
                .flex_none(),
            )
            .child(
                label(self.space().s("name").to_owned(), ty::CAPTION, c.sub).max_w(relative(0.4)),
            )
            .child(label("/", ty::CAPTION, c.sub))
            .child(
                action("scope-project", cx, Self::open_scope)
                    .relative()
                    .h(px(42.))
                    .px(px(8.))
                    .gap(px(10.))
                    .rounded(px(8.))
                    .hover(move |v| v.bg(c.selected))
                    .child(
                        canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .child(label(name, ty::CONTROL, c.sub))
                    .child(icon("chevrons-up-down", 12., c.sub)),
            );
        let tabs = row()
            .h(px(37.))
            .flex_none()
            .gap(px(16.))
            .mx(px(20.))
            .border_b_1()
            .border_color(c.line)
            .children(
                ["all", "projects", "topics", "tasks"]
                    .into_iter()
                    .enumerate()
                    .map(|(i, key)| {
                        let on = s.kind == i;
                        action(("scope", i), cx, move |a, w, cx| {
                            a.goto.kind = i;
                            a.query_changed(w, cx);
                            a.query.update(cx, |s, cx| s.focus(w, cx))
                        })
                        .h_full()
                        .when(on, |v| v.border_b_2().border_color(c.text))
                        .child(label(
                            tr(key),
                            ty::CAPTION,
                            if on { c.text } else { c.muted },
                        ))
                    }),
            );
        let footer = row()
            .h(px(49.))
            .flex_none()
            .mx(px(12.))
            .border_t_1()
            .border_color(c.seam)
            .child(
                action("options", cx, Self::new_from_search)
                    .px(px(8.))
                    .h(px(32.))
                    .rounded(px(7.))
                    .hover(move |v| v.bg(c.selected))
                    .child(label(tr("createOptions"), ty::CAPTION, c.sub)),
            )
            .child(spacer())
            .child(
                tool("goto-settings", "settings-2", c, cx, |a, w, cx| {
                    if !a.goto.posting {
                        a.go(Page::Settings(0), w, cx)
                    }
                })
                .tool_label(tr("settings"))
                .size(px(32.)),
            );
        let controls = popup("goto-body", 600., c)
            .max_w_full()
            .w_full()
            .rounded(px(14.))
            .gap_0()
            .p_0()
            .pt(px(8.))
            .border_color(c.seam)
            .max_h((w.viewport_size().height - px(65.)).min(px(600.)))
            .overflow_y_scroll()
            .child(scope)
            .when(!s.command && s.term.is_empty(), |v| v.child(tabs))
            .child(self.goto_results(w, cx))
            .when(
                self.has_unavailable_hosts() || !s.error.is_empty() && s.next.is_some(),
                |v| {
                    v.child(
                        label(
                            tr("someDevicesUnavailableCachedResults"),
                            ty::CONTROL,
                            c.sub,
                        )
                        .px(px(16.))
                        .py(px(8.)),
                    )
                },
            )
            .when(!s.error.is_empty(), |v| {
                v.child(
                    row()
                        .p(px(12.))
                        .gap(px(8.))
                        .child(label(s.error.clone(), ty::CONTROL, c.red).flex_1())
                        .when(s.next.is_some(), |v| {
                            v.child(button(
                                "again",
                                tr("retry"),
                                false,
                                c,
                                cx,
                                Self::more_matches,
                            ))
                        }),
                )
            })
            .when(!s.command, |v| v.child(footer));
        col()
            .id("search-popup")
            .role(gpui::Role::Dialog)
            .aria_label(tr("workspaceCommands"))
            .absolute()
            .left(left)
            .top_0()
            .mt(px(12.))
            .w(width)
            .gap(px(4.))
            .occlude()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                row()
                    .h(px(36.))
                    .flex_none()
                    .px(px(12.))
                    .gap(px(10.))
                    .rounded(px(10.))
                    .bg(if focused {
                        c.card
                    } else if c.dark {
                        white().opacity(0.04)
                    } else {
                        white().opacity(0.64)
                    })
                    .border_1()
                    .border_color(if focused { c.focus() } else { c.line })
                    .when(focused, |v| {
                        v.shadow(vec![BoxShadow {
                            inset: false,
                            color: c.accent.opacity(0.11),
                            offset: Point::default(),
                            blur_radius: px(1.),
                            spread_radius: px(3.),
                        }])
                    })
                    .child(icon(
                        "search",
                        if focused { 17. } else { 15. },
                        if focused { c.text } else { c.sub },
                    ))
                    .child(
                        col().flex_1().child(
                            Input::new(&self.query)
                                .text_size(ty::BODY.size())
                                .px_0()
                                .appearance(false)
                                .bordered(false)
                                .focus_bordered(false)
                                .disabled(s.posting),
                        ),
                    )
                    .when(!self.prefs.binding("search").is_empty(), |v| {
                        v.child(hint_key(&self.prefs.hint("search"), c))
                    }),
            )
            .child(controls)
    }
}
#[cfg(test)]
mod tests {
    use super::{rank, wrapped};
    #[test]
    fn exact_title_can_cross_scope() {
        assert_eq!(rank("Cala", "cala", false, false), Some(0));
        assert_eq!(rank("Cala client", "cala", false, false), None);
        assert_eq!(rank("Cala client", "cala", true, true), Some(1));
        assert_eq!(rank("支付", "回调", true, true), Some(3));
        assert_eq!(rank("支付", "回调", true, false), None);
        assert_eq!(wrapped("up", 0, 200), 199)
    }
    #[test]
    fn prompt_bullet_and_sentence() {
        use crate::forms::prompt_title;
        assert_eq!(prompt_title("12、 测试完成！ 继续"), "测试完成！");
        assert_eq!(prompt_title(" + 中文🦀\n下一行"), "中文🦀");
        assert_eq!(prompt_title("v1.2.3 修复。继续"), "v1.2.3 修复。继续");
    }
}
