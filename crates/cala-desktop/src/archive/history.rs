use super::*;
use gpui_component::Sizable;

const SOURCES: [&str; 3] = ["linked", "local", "codex"];

#[derive(Default)]
pub(crate) struct ProjectHistory {
    focused: Option<EntityId>,
    query: Option<Entity<InputState>>,
    project: String,
    host: String,
    generation: Option<Instant>,
    rows: Vec<Value>,
    scroll: UniformListScrollHandle,
    cursors: HashMap<&'static str, String>,
    pending: usize,
    warning: String,
    selected: Value,
    messages: Vec<Value>,
    chat: Option<ListState>,
    files: Value,
    next: String,
    reading: Option<Instant>,
    error: String,
    copy: Option<usize>,
    prompt: Option<Entity<TextareaState>>,
    changes: bool,
    request: (Value, String),
}

fn timestamp(v: &Value) -> i64 {
    v["at"]
        .as_i64()
        .or_else(|| {
            chrono::DateTime::parse_from_rfc3339(v.s("at"))
                .ok()
                .map(|d| d.timestamp_millis())
        })
        .unwrap_or_default()
}
fn merge(rows: &mut Vec<Value>, page: &Value) {
    let mut index = HashMap::new();
    let key = |v: &Value| {
        if !v.s("ready").is_empty() {
            v.s("ready").to_string()
        } else {
            json!([v["agent"], v["account"], v["thread"]]).to_string()
        }
    };
    for (i, row) in rows.iter().enumerate() {
        index.insert(key(row), i);
    }
    for row in page["items"].items() {
        let i = *index.entry(key(row)).or_insert(rows.len());
        if i == rows.len() {
            rows.push(row.clone())
        } else {
            rows[i] = row.clone()
        }
    }
    rows.sort_by_cached_key(|v| std::cmp::Reverse(timestamp(v)));
}
fn page_route(
    project: &str,
    host: &str,
    source: &str,
    query: &str,
    selected: &Value,
    cursor: &str,
) -> String {
    let mut route = format!(
        "project-sessions?project_id={}&history={}",
        enc(&forms::native_id(project)),
        enc(source)
    );
    for (name, value) in [
        ("search", query.trim()),
        ("cursor", cursor),
        ("ready", selected.s("ready")),
        ("thread", selected.s("thread")),
        ("account", selected.s("account")),
    ] {
        if !value.is_empty() {
            route.push_str(&format!("&{name}={}", enc(value)))
        }
    }
    routed(host, &route)
}
fn can_open(row: &Value, task: &Value) -> bool {
    row.yes("open")
        && task["session"]["native_session_id"] == row["native"]
        && task["session"]["agent"] == row["agent"]
        && task.s("race_state") != "inactive"
}
impl ProjectHistory {
    fn field_event(&mut self, id: EntityId, e: &InputEvent) {
        match e {
            InputEvent::Focus => self.focused = Some(id),
            InputEvent::Blur if self.focused == Some(id) => self.focused = None,
            _ => (),
        }
    }

    fn copy_body(&self, prompt: &str) -> Value {
        let msg = &self.messages[self.copy.unwrap()];
        let row = &self.selected;
        json!({
            "project_id": forms::native_id(&self.project),
            "title": row["title"],
            "prompt": prompt,
            "from_session": {
                "agent": row["agent"],
                "thread": row["thread"],
                "account": row["account"],
                "turn": msg["turn"],
                "cursor": msg["cursor"],
                "commit": self.files["commit"]
            }
        })
    }
}

impl Cala {
    pub(crate) fn project_history_rows(&self) -> i64 {
        let h = &self.project_history;
        if self.panel == Some(Panel::ProjectHistory)
            && h.selected.is_null()
            && h.pending == 0
            && h.error.is_empty()
            && h.warning.is_empty()
        {
            h.rows.len() as i64
        } else {
            -1
        }
    }

    pub(crate) fn project_history_button(&self, cx: &Cx) -> Stateful<Div> {
        tool(
            "project-history",
            "history",
            self.colors,
            cx,
            Self::open_project_history,
        )
        .tool_label(tr("existingSessions"))
        .when(self.busy || self.form.project.is_empty(), |v| {
            v.opacity(0.45).cursor_default().tab_stop(false)
        })
    }
    fn open_project_history(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.busy || self.form.project.is_empty() {
            return;
        }
        let query = cx.new(|cx| InputState::new(w, cx).placeholder(tr("searchSessions")));
        cx.subscribe_in(&query, w, |a, field, e: &InputEvent, w, cx| {
            if a.project_history.query.as_ref() != Some(field) {
                return;
            }
            a.project_history.field_event(field.entity_id(), e);
            cx.notify();
            if matches!(e, InputEvent::Change) {
                a.search_project_history(w, cx)
            }
        })
        .detach();
        self.project_history = ProjectHistory {
            query: Some(query.clone()),
            project: self.form.project.clone(),
            host: self.form.host.clone(),
            ..Default::default()
        };
        self.show(Panel::ProjectHistory, w, cx);
        query.update(cx, |q, cx| q.focus(w, cx));
        self.search_project_history(w, cx)
    }
    fn search_project_history(&mut self, w: &mut Window, cx: &mut Cx) {
        let h = &mut self.project_history;
        let generation = Instant::now();
        h.generation = Some(generation);
        h.rows.clear();
        h.cursors.clear();
        h.scroll = Default::default();
        h.warning.clear();
        h.error.clear();
        h.reading = None;
        h.pending = 1;
        if h.query.as_ref().unwrap().read(cx).value().is_empty() {
            self.list_project_history(w, cx)
        } else {
            cx.spawn_in(w, async move |weak, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(180))
                    .await;
                let _ = weak.update_in(cx, |a, w, cx| {
                    if a.project_history.generation == Some(generation) {
                        a.list_project_history(w, cx)
                    }
                });
            })
            .detach()
        }
        cx.notify()
    }
    fn list_project_history(&mut self, w: &mut Window, cx: &mut Cx) {
        let h = &mut self.project_history;
        let first = h.cursors.is_empty();
        let generation = h.generation;
        let query = h.query.as_ref().unwrap().read(cx).value().to_string();
        let mut pages = Vec::new();
        for source in SOURCES {
            let cursor = h.cursors.get(source).cloned().unwrap_or_default();
            if !first && cursor.is_empty() {
                continue;
            }
            let route = page_route(&h.project, &h.host, source, &query, &Value::Null, "");
            pages.push((source, route, cursor))
        }
        h.pending = pages.len();
        for (source, route, mut cursor) in pages {
            self.job(
                w,
                cx,
                move |api| loop {
                    let path = if cursor.is_empty() {
                        route.clone()
                    } else {
                        format!("{route}&cursor={}", enc(&cursor))
                    };
                    let page = api.get(&path)?;
                    cursor = page.s("next").to_string();
                    if cursor.is_empty() || !page["items"].items().is_empty() {
                        break Ok(page);
                    }
                },
                move |a, r, _, cx| {
                    let h = &mut a.project_history;
                    if h.generation != generation {
                        return;
                    }
                    h.pending -= 1;
                    match r {
                        Ok(page) => {
                            h.cursors.insert(source, page.s("next").into());
                            merge(&mut h.rows, &page);
                            let missing = page["unavailable"]
                                .items()
                                .iter()
                                .filter_map(Value::as_str)
                                .map(agent_name)
                                .collect::<Vec<_>>();
                            if !missing.is_empty() {
                                h.warning =
                                    format!("{} · {}", missing.join(" · "), tr("historyLoadError"))
                            }
                        }
                        Err(_) => {
                            h.cursors.remove(source);
                            h.warning = if source == "codex" {
                                format!("Codex · {}", tr("historyLoadError"))
                            } else {
                                tr("historyLoadError")
                            }
                        }
                    }
                    cx.notify()
                },
            )
        }
        cx.notify()
    }
    fn visit_history(&mut self, row: Value, w: &mut Window, cx: &mut Cx) {
        let h = &mut self.project_history;
        h.error.clear();
        self.panel_focus.focus(w, cx);
        h.selected = row;
        h.chat = Some(ListState::new(
            1,
            ListAlignment::Top,
            w.viewport_size().height * 0.54,
        ));
        h.messages.clear();
        h.next.clear();
        h.files = Value::Null;
        self.read_project_history(w, cx)
    }
    fn read_project_history(&mut self, w: &mut Window, cx: &mut Cx) {
        let h = &mut self.project_history;
        if h.reading.is_some() {
            return;
        }
        let token = Instant::now();
        h.reading = Some(token);
        h.error.clear();
        let row = h.selected.clone();
        let first = h.next.is_empty();
        let source = if row.s("thread").is_empty() {
            "linked"
        } else {
            row.s("agent")
        };
        let route = page_route(&h.project, &h.host, source, "", &row, &h.next);
        let task = forms::qualified(&h.host, row.s("task"));
        let target = task.clone();
        self.job(
            w,
            cx,
            move |api| {
                if first
                    && row.yes("open")
                    && can_open(&row, &api.get(&resource("tasks", &target, ""))?)
                {
                    return Ok(None);
                }
                api.get(&route).map(Some)
            },
            move |a, result, w, cx| {
                let h = &mut a.project_history;
                if h.reading != Some(token) {
                    return;
                }
                h.reading = None;
                match result {
                    Ok(None) => a.open_history_task(&task, w, cx),
                    Ok(Some(page)) => {
                        h.files = page["files"].clone();
                        h.next = page.s("next").to_string();
                        let messages = page["messages"].items();
                        h.messages.splice(0..0, messages.iter().cloned());
                        let chat = h.chat.as_ref().unwrap();
                        chat.splice(1..1, messages.len());
                        if first {
                            chat.scroll_to_end()
                        }
                    }
                    Err(_) => h.error = tr("historyLoadError"),
                }
                cx.notify()
            },
        );
        cx.notify()
    }
    fn open_history_task(&mut self, task: &str, w: &mut Window, cx: &mut Cx) {
        let project = self.project_history.project.clone();
        self.dismiss(w, cx);
        self.project(&project, w, cx);
        self.open_session(task, false, w, cx)
    }
    fn choose_history_copy(&mut self, index: usize, w: &mut Window, cx: &mut Cx) {
        let h = &mut self.project_history;
        if h.reading.is_some() {
            return;
        }
        h.copy = Some(index);
        h.changes = true;
        h.error.clear();
        let input = h.prompt.get_or_insert_with(|| {
            let p = cx.new(|cx| {
                TextareaState::new(w, cx)
                    .auto_grow(3, 3)
                    .placeholder(tr("whatWouldYouLikeToDo"))
            });
            cx.subscribe(&p, |a, field, e: &InputEvent, cx| {
                a.project_history.field_event(field.entity_id(), e);
                cx.notify()
            })
            .detach();
            p
        });
        input.update(cx, |q, cx| q.focus(w, cx));
        cx.notify()
    }
    fn send_history_copy(&mut self, w: &mut Window, cx: &mut Cx) {
        let h = &mut self.project_history;
        let prompt = h.prompt.as_ref().unwrap().read(cx).value().to_string();
        if self.busy || prompt.trim().is_empty() {
            return;
        }
        let body = h.copy_body(&prompt);
        if h.request.0 != body {
            h.request = (body.clone(), uuid::Uuid::new_v4().to_string())
        }
        let key = h.request.1.clone();
        let sent = key.clone();
        let host = h.host.clone();
        let route = routed(&host, "topics/start");
        self.busy = true;
        h.error.clear();
        self.job(
            w,
            cx,
            move |api| api.send("POST", &route, body, Some(&key)),
            move |a, r, w, cx| {
                a.busy = false;
                if a.project_history.request.1 != sent {
                    return;
                }
                match r {
                    Ok(v) if !v["task"].s("id").is_empty() => {
                        a.open_history_task(&forms::qualified(&host, v["task"].s("id")), w, cx);
                        a.poll_board(true, w, cx)
                    }
                    result => {
                        let reason = result
                            .err()
                            .map(|e| e.to_string().to_lowercase())
                            .unwrap_or_default();
                        let stale = [
                            "source changed",
                            "reply changed",
                            "account changed",
                            "session unavailable",
                        ]
                        .iter()
                        .any(|s| reason.contains(s));
                        a.project_history.error = tr(if stale {
                            "historyChanged"
                        } else {
                            "historyCreateError"
                        })
                    }
                }
                cx.notify()
            },
        );
        cx.notify()
    }
    fn history_previous(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.busy {
            return;
        }
        let h = &mut self.project_history;
        h.error.clear();
        if h.copy.take().is_some() {
            self.panel_focus.focus(w, cx)
        } else if !h.selected.is_null() {
            h.reading = None;
            h.selected = Value::Null;
            h.prompt = None;
            h.chat = None;
            h.query.as_ref().unwrap().update(cx, |q, cx| q.focus(w, cx));
        } else {
            self.project_history = Default::default();
            self.show(Panel::Form, w, cx);
            if let Some(p) = &self.form.prompt {
                p.update(cx, |q, cx| q.focus(w, cx));
            }
        }
        cx.notify()
    }
}

impl Cala {
    fn history_item(&self, i: usize, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let item = &self.project_history.rows[i];
        let when = timestamp(item);
        let time = Local
            .timestamp_millis_opt(when)
            .single()
            .map(|t| t.format("%H:%M").to_string())
            .unwrap_or_default();
        let info = format!(
            "{} · {} {time}",
            agent_name(item.s("agent")),
            stamp(when, &self.prefs.locale)
        );
        let status = if item.yes("open") {
            "openSession"
        } else if item.yes("active") {
            "sessionsWorking"
        } else {
            "historyReadOnly"
        };
        let selected = item.clone();
        action(("history-row", i), cx, move |a, w, cx| {
            a.visit_history(selected.clone(), w, cx)
        })
        .aria_label(item.s("title").to_owned())
        .w_full()
        .h(px(65.5))
        .rounded(px(10.))
        .px(px(8.))
        .gap(px(10.))
        .hover(move |v| v.bg(c.weak))
        .child(agent_mark(item.s("agent"), 20., c))
        .child(
            col()
                .flex_1()
                .min_w_0()
                .gap(px(4.))
                .child(strong(item.s("title").to_owned(), 13., c.text).line_height(px(19.5)))
                .child(label(info, 12., c.sub).line_height(px(18.))),
        )
        .child(label(tr(status), 12., c.sub).flex_none())
        .child(icon("chevron-right", 15., c.sub))
    }
    fn history_message(&self, i: usize, width: Pixels, cx: &Cx) -> Div {
        let c = self.colors;
        let h = &self.project_history;
        // Infer measures list items before the list itself has a layout width.
        let width = (width - px(32.)).min(px(540.)) - px(50.);
        let mut body = col().w(width).items_start();
        if i == 0 {
            if !h.next.is_empty() {
                body = body.child(
                    action("earlier", cx, Self::read_project_history)
                        .aria_label(tr("earlierTurns"))
                        .h(px(32.))
                        .px(px(8.))
                        .rounded(px(8.))
                        .hover(move |v| v.bg(c.selected))
                        .child(label(tr("earlierTurns"), 12., c.accent))
                        .when(h.reading.is_some(), |v| v.opacity(0.5)),
                )
            }
            return body;
        }
        let Some(m) = h.messages.get(i - 1) else {
            return body;
        };
        let user = m.s("role") == "user";
        body.gap(px(4.))
            .pb(px(16.))
            .pr(px(4.))
            .when(user, |v| {
                v.items_end()
                    .when(i == 1 && h.next.is_empty(), |v| v.pt(px(8.)))
            })
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(21.45))
                    .text_color(c.text)
                    .whitespace_normal()
                    .when(user, |v| {
                        v.max_w(relative(0.9))
                            .bg(c.selected)
                            .rounded(px(14.))
                            .px(px(14.))
                            .py(px(10.))
                    })
                    .child(
                        Label::new(m.s("text").to_owned())
                            .id(("history-message", i))
                            .selectable(true),
                    ),
            )
            .when(
                !m.s("turn").is_empty() && !h.files.s("commit").is_empty(),
                |v| {
                    v.child(
                        action(("open-copy", i), cx, move |a, w, cx| {
                            a.choose_history_copy(i - 1, w, cx)
                        })
                        .aria_label(tr("openCopy"))
                        .gap(px(8.))
                        .px(px(8.))
                        .h(px(32.))
                        .rounded(px(8.))
                        .hover(move |s| s.bg(c.selected))
                        .child(label(tr("openCopy"), 12., c.accent))
                        .child(icon("chevron-right", 14., c.accent)),
                    )
                },
            )
    }
    fn history_copy_view(&self, index: usize, height: Pixels, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let h = &self.project_history;
        let p = h.prompt.as_ref().unwrap();
        let commit = h.files.s("commit").chars().take(10).collect::<String>();
        col()
            .id("history-excerpt")
            .overflow_y_scroll()
            .max_h(height * 0.54)
            .text_size(px(13.))
            .line_height(px(19.5))
            .text_color(c.text)
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .flex_none()
                    .child(h.selected.s("title").to_owned()),
            )
            .child(
                div()
                    .id("history-quote-scroll")
                    .overflow_y_scroll()
                    .flex_none()
                    .max_h(height * 0.16)
                    .mt(px(8.))
                    .mb(px(10.))
                    .bg(c.selected)
                    .rounded(px(14.))
                    .px(px(14.))
                    .py(px(10.))
                    .child(
                        Label::new(h.messages[index].s("text").to_owned())
                            .id("history-quote")
                            .selectable(true),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .child(tr("newSessionAt").replace("{value}", &commit)),
            )
            .when(!h.files.s("changes").is_empty(), |v| {
                v.child(
                    action("history-changes", cx, |a, _, cx| {
                        a.project_history.changes = !a.project_history.changes;
                        cx.notify()
                    })
                    .flex_none()
                    .gap(px(6.))
                    .h(px(30.))
                    .child(icon(
                        if h.changes {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        },
                        14.,
                        c.sub,
                    ))
                    .child(label(tr("excludedChanges"), 13., c.text)),
                )
                .when(h.changes, |v| {
                    v.child(
                        div()
                            .id("history-diff")
                            .overflow_y_scroll()
                            .max_h(height * 0.16)
                            .flex_none()
                            .font_family(MONO)
                            .child(
                                Label::new(h.files.s("changes").to_owned())
                                    .id("history-files")
                                    .selectable(true),
                            ),
                    )
                })
            })
            .child(
                col()
                    .flex_none()
                    .mt(px(12.))
                    .mb(px(5.))
                    .h(px(84.5))
                    .px(px(6.))
                    .py(px(10.))
                    .bg(c.card)
                    .border_1()
                    .rounded(px(12.))
                    .border_color(if h.focused == Some(p.entity_id()) {
                        c.focus()
                    } else {
                        c.seam
                    })
                    .textarea(p, |t| {
                        t.small()
                            .aria_label(tr("whatWouldYouLikeToDo"))
                            .disabled(self.busy)
                            .appearance(false)
                            .bordered(false)
                            .text_size(px(13.))
                            .line_height(px(19.5))
                            .text_color(c.text)
                            .when(cfg!(target_os = "macos"), |t| t.font(prose_font()))
                    }),
            )
    }

    pub(crate) fn project_history_dialog(&self, viewport: Size<Pixels>, cx: &Cx) -> Stateful<Div> {
        let h = &self.project_history;
        let c = self.colors;
        let listing = h.selected.is_null();
        let name = if h.copy.is_some() {
            tr("openCopy")
        } else if listing {
            tr("existingSessions")
        } else {
            h.selected.s("title").to_owned()
        };
        let loading = if listing {
            h.pending > 0
        } else {
            h.reading.is_some()
        };
        let issue = if listing { &h.warning } else { &h.error };
        let status = |key| {
            label(tr(key), 12., c.sub)
                .line_height(px(18.))
                .text_center()
                .py(px(16.))
                .w_full()
                .flex_none()
        };
        let mut sheet = dialog("history", 540., c)
            .max_w(viewport.width - px(32.))
            .max_h(relative(0.92))
            .bg(c.card.opacity(0.94))
            .child(
                row()
                    .gap(px(8.))
                    .flex_none()
                    .px(px(24.))
                    .pt(px(24.))
                    .child(
                        tool_sized(
                            "history-back",
                            "chevron-left",
                            19.,
                            c,
                            cx,
                            Self::history_previous,
                        )
                        .size(px(30.))
                        .rounded(px(8.))
                        .tool_label(tr("back")),
                    )
                    .child(
                        strong(name, 22., c.text)
                            .line_height(px(26.))
                            .flex_1()
                            .min_w_0(),
                    )
                    .child(
                        tool_sized("history-close", "x", 18., c, cx, Self::back)
                            .size(px(30.))
                            .rounded(px(8.))
                            .tool_label(tr("close")),
                    ),
            );
        let mut fields = col().px(px(24.)).pt(px(20.)).pb(px(16.)).gap(px(12.));
        let limit = viewport.height * 0.54;
        if let Some(i) = h.copy {
            fields = fields.child(self.history_copy_view(i, viewport.height, cx))
        } else if let Some(chat) = &h.chat {
            if !h.messages.is_empty() || !h.next.is_empty() {
                fields = fields.child(
                    list(
                        chat.clone(),
                        cx.processor(move |a, i, _, cx| {
                            a.history_message(i, viewport.width, cx).into_any_element()
                        }),
                    )
                    .with_sizing_behavior(ListSizingBehavior::Infer)
                    .max_h(limit)
                    .w_full(),
                )
            } else if !loading && issue.is_empty() {
                fields = fields.child(status("noHistory"))
            }
        } else if let Some(q) = &h.query {
            let min = (viewport.height * 0.34).min(px(260.));
            let height = px(h.rows.len() as f32 * 65.5).clamp(min, limit);
            fields = fields.child(
                row()
                    .flex_none()
                    .gap(px(8.))
                    .px(px(12.))
                    .h(px(46.))
                    .bg(c.card)
                    .border_1()
                    .border_color(if h.focused == Some(q.entity_id()) {
                        c.focus()
                    } else {
                        c.seam
                    })
                    .rounded(px(10.))
                    .child(icon("search", 16., c.sub))
                    .child(
                        div().flex_1().child(
                            Input::new(q)
                                .aria_label(tr("searchSessions"))
                                .cleanable(true)
                                .appearance(false)
                                .bordered(false)
                                .p_0()
                                .text_size(px(15.))
                                .line_height(px(22.5))
                                .text_color(c.sub),
                        ),
                    ),
            );
            if h.rows.is_empty() {
                fields = fields.child(col().h(height).when(!loading && issue.is_empty(), |v| {
                    v.child(status("noHistory"))
                }))
            } else {
                fields = fields.child(
                    uniform_list(
                        "history-list",
                        h.rows.len(),
                        cx.processor(|a, range: std::ops::Range<usize>, w, cx| {
                            let h = &a.project_history;
                            if range.end + 3 >= h.rows.len()
                                && h.pending == 0
                                && h.cursors.values().any(|s| !s.is_empty())
                            {
                                cx.defer_in(w, |a, w, cx| {
                                    let h = &a.project_history;
                                    if h.pending == 0
                                        && h.query.is_some()
                                        && h.selected.is_null()
                                        && h.cursors.values().any(|s| !s.is_empty())
                                    {
                                        a.list_project_history(w, cx)
                                    }
                                })
                            }
                            range.map(|i| a.history_item(i, cx)).collect::<Vec<_>>()
                        }),
                    )
                    .track_scroll(&h.scroll)
                    .w_full()
                    .h(height),
                )
            }
        }
        if loading {
            fields = fields.child(status("loading"))
        }
        if !issue.is_empty() {
            fields = fields.child(
                row()
                    .flex_none()
                    .gap(px(8.))
                    .child(label(issue.clone(), 13., c.attention).whitespace_normal())
                    .when(h.copy.is_none(), |v| {
                        v.child(
                            action("history-retry", cx, move |a, w, cx| {
                                if listing {
                                    a.search_project_history(w, cx)
                                } else {
                                    a.read_project_history(w, cx)
                                }
                            })
                            .aria_label(tr("retry"))
                            .px(px(8.))
                            .h(px(32.))
                            .rounded(px(8.))
                            .hover(move |s| s.bg(c.selected))
                            .child(label(tr("retry"), 12., c.accent)),
                        )
                    }),
            )
        }
        sheet = sheet.child(fields);
        if h.copy.is_some()
            && let Some(p) = &h.prompt
        {
            let disabled = self.busy || p.read(cx).value().trim().is_empty();
            sheet = sheet.child(
                row()
                    .flex_none()
                    .justify_end()
                    .border_t_1()
                    .border_color(c.seam)
                    .px(px(24.))
                    .py(px(16.))
                    .child(
                        button(
                            "send-history-copy",
                            tr(if self.busy { "loading" } else { "sendCopy" }),
                            true,
                            c,
                            cx,
                            Self::send_history_copy,
                        )
                        .min_w(px(128.))
                        .h(px(38.))
                        .when(disabled, |v| {
                            v.opacity(0.45).tab_stop(false).cursor_default()
                        }),
                    ),
            )
        }
        sheet
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn merge_linked_dates_and_native_milliseconds_by_account() {
        let mut rows = vec![json!({"ready":"17","at":"1970-01-01T00:00:02Z"})];
        merge(
            &mut rows,
            &json!({"items":[{"agent":"pi","thread":"a","account":"x","at":1000},{"agent":"pi","thread":"a","account":"y","at":3000},{"agent":"pi","thread":"a","account":"y","at":4000}]}),
        );
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0]["at"], 4000);
        assert_eq!(rows[1]["ready"], "17");
    }
    #[test]
    fn changing_agent_or_archiving_racer_prevents_direct_open() {
        let row = json!({"open":true,"native":"n","agent":"pi"});
        let mut task = json!({"session":{"agent":"pi","native_session_id":"n"}});
        assert!(can_open(&row, &task));
        task["race_state"] = json!("inactive");
        assert!(!can_open(&row, &task));
        task["race_state"] = Value::Null;
        task["session"]["agent"] = json!("codex");
        assert!(!can_open(&row, &task));
    }
    #[test]
    fn copy_pins_reply_account_cursor_and_checkout() {
        let project = forms::qualified("peer", "a/b");
        let selected = json!({"agent":"codex","thread":"x?","account":"b+c","title":"title"});
        assert_eq!(
            page_route(&project, "peer", "codex", "", &selected, "z="),
            "hosts/peer/project-sessions?project_id=a%2Fb&history=codex&cursor=z%3D&thread=x%3F&account=b%2Bc"
        );
        let history = ProjectHistory {
            project,
            selected,
            messages: vec![json!({"turn":"t","cursor":"c"})],
            copy: Some(0),
            files: json!({"commit":"abc"}),
            ..Default::default()
        };
        assert_eq!(
            history.copy_body("continue"),
            json!({"project_id":"a/b","title":"title","prompt":"continue","from_session":{"agent":"codex","thread":"x?","account":"b+c","turn":"t","cursor":"c","commit":"abc"}})
        );
    }
}
