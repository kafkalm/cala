use super::*;
use feedback::Pager;

#[derive(Default)]
pub(super) struct Radar {
    pub project: String,
    pub sources: bool,
    pub query: Option<Entity<InputState>>,
    pub pages: [Pager; 2],
    pub filter: usize,
    pub selected: Value,
    pub searching: bool,
    pub archived: Value,
    pub dialog: Option<radar_source::Dialog>,
    pub pending: String,
    pub targets: Vec<usize>,
    pub reveal: String,
}
pub(super) fn key_name(kind: &str) -> String {
    match kind {
        "github" => "GitHub".into(),
        "feishu" => tr("feishuGroup"),
        "gmail" => "Gmail".into(),
        "email" => tr("emailIMAP"),
        "reddit" => "Reddit".into(),
        "x-mail" => tr("xNotifications"),
        "x" => tr("xAPISearch"),
        "push" => tr("push"),
        _ => kind.into(),
    }
}
pub(crate) fn source_icon(kind: &str, size: f32, c: Colors, cx: &Cx) -> AnyElement {
    match kind {
        "feishu" | "gmail" => connections::brand_logo(kind, size, cx).into_any_element(),
        "email" => icon("mail", size, rgb(0x7687d7).into()).into_any_element(),
        "github" => icon("github", size, c.sub).into_any_element(),
        "reddit" => icon("message-circle", size, rgb(0xff4500).into()).into_any_element(),
        "x-mail" | "x" => label("𝕏", size * 0.83, c.sub)
            .w(px(size))
            .text_center()
            .into_any_element(),
        "push" => icon("webhook", size, c.sub).into_any_element(),
        _ => icon("link-2", size, c.sub).into_any_element(),
    }
}
pub(super) fn state_mark(on: bool, bad: bool, c: Colors) -> Div {
    let color = if bad {
        c.red
    } else if on {
        c.done
    } else {
        c.sub
    };
    row()
        .gap(px(5.))
        .child(div().size(px(5.)).rounded_full().bg(color))
        .child(label(
            tr(if bad {
                "needsAttention"
            } else if on {
                "sourceEnabled"
            } else {
                "paused"
            }),
            12.,
            color,
        ))
}
fn control(
    name: &'static str,
    symbol: &'static str,
    c: Colors,
    cx: &Cx,
    click: impl Fn(&mut Cala, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    action(name, cx, click)
        .gap(px(6.))
        .h(px(32.))
        .px(px(10.))
        .rounded(px(8.))
        .border_1()
        .border_color(c.seam)
        .bg(c.card)
        .hover(move |v| v.bg(c.weak))
        .child(icon(symbol, 15., c.text))
        .child(strong(tr(name), 12., c.text))
}
impl Cala {
    pub(super) fn radar_state(&self, state: &mut Value) {
        let r = &self.preferences.radar;
        if r.project.is_empty() {
            return;
        }
        let data = self.data("radar");
        state["radar"] = json!(self.page == Page::Radar);
        state["radar_running"] = json!(data.yes("running"));
        state["radar_auto"] = json!(data.yes("auto_start"));
        state["sources"] = json!(data["sources"].items().len());
        state["sources_view"] = json!(r.sources);
        state["sources_open"] = json!(r.dialog.is_some());
        state["issue_count"] = json!(r.pages[0].items.len());
        state["evidence"] = json!(r.pages[1].items.len());
        state["issue"] = json!(r.selected.is_object());
        state["undo_issue"] = json!(r.archived.is_object());
        state["radar_filter"] = json!(r.filter);
    }
    pub(crate) fn leave_radar(&mut self) {
        if self.preferences.radar.project.is_empty() {
            return;
        }
        self.preferences.radar = Default::default();
        for key in [
            "radar",
            "radar-query-0",
            "radar-query-1",
            "radar-dialog",
            "radar-login",
        ] {
            self.queries.remove(key);
        }
    }
    pub(super) fn radar_path(&self, tail: &str) -> String {
        let suffix = if tail.is_empty() {
            "radar".to_string()
        } else {
            format!("radar/{tail}")
        };
        resource("projects", &self.preferences.radar.project, &suffix)
    }
    pub(super) fn open_project_radar(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        if self.preferences.radar.project != id {
            self.leave_radar();
            let query =
                cx.new(|cx| InputState::new(w, cx).placeholder(tr("searchSourcesPlaceholder")));
            cx.subscribe_in(&query, w, |a, _, _: &InputEvent, _, cx| {
                a.targets(cx);
                cx.notify()
            })
            .detach();
            let r = &mut self.preferences.radar;
            r.query = Some(query);
            r.project = id.into();
            r.sources = self.page != Page::Radar;
            self.feedback_inputs(w, cx)
        }
        self.read_radar(w, cx);
        if self.page == Page::Radar {
            self.load_feedback(0, true, w, cx)
        }
    }
    pub(crate) fn poll_radar(&mut self, tick: u32, w: &mut Window, cx: &mut Cx) {
        if self.preferences.radar.project.is_empty() {
            return;
        }
        if tick.is_multiple_of(21)
            && (self.page == Page::Radar || self.preferences.tab == 1)
            && w.is_window_active()
        {
            self.read_radar(w, cx)
        }
        let r = &self.preferences.radar;
        if !r.reveal.is_empty() && !self.board.topic(&r.reveal).is_null() {
            let id = r.reveal.clone();
            self.reveal_topic(&id, w, cx);
        }
    }
    pub(super) fn read_radar(&mut self, w: &mut Window, cx: &mut Cx) {
        let id = self.preferences.radar.project.clone();
        let route = resource("projects", &id, "radar?include_findings=false");
        self.latest_job(
            "radar",
            w,
            cx,
            move |core| core.get(&route),
            move |a, result, _, cx| {
                a.queries.insert(
                    "radar".into(),
                    result.unwrap_or_else(|e| json!({"error":e.to_string()})),
                );
                a.targets(cx);
                cx.notify()
            },
        )
    }
    fn targets(&mut self, cx: &App) {
        let r = &self.preferences.radar;
        let q = r
            .query
            .as_ref()
            .map(|q| q.read(cx).value().trim().to_lowercase())
            .unwrap_or_default();
        self.preferences.radar.targets = self.data("radar")["sources"]
            .items()
            .iter()
            .enumerate()
            .filter_map(|(ix, s)| {
                (q.is_empty()
                    || format!(
                        "{} {} {} {}",
                        s.s("target"),
                        s.s("account"),
                        s.s("kind"),
                        key_name(s.s("kind"))
                    )
                    .to_lowercase()
                    .contains(&q))
                .then_some(ix)
            })
            .collect();
    }
    pub(super) fn radar_change(
        &mut self,
        method: &'static str,
        tail: String,
        body: Value,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if self.busy {
            return;
        }
        let id = self.preferences.radar.project.clone();
        let path = self.radar_path(&tail);
        self.preferences.radar.pending = tail.clone();
        self.mutate(method, path, body, w, cx, move |a, v, w, cx| {
            if a.preferences.radar.project != id {
                return;
            }
            a.preferences.radar.pending.clear();
            if tail == "start" || tail == "stop" || tail.is_empty() {
                let data = a.queries.get_or_default("radar");
                for k in ["running", "auto_start"] {
                    if v[k].is_boolean() {
                        data[k] = v[k].clone()
                    }
                }
            } else if tail == "sources" || tail.starts_with("channels/") {
                a.dismiss(w, cx);
                if tail == "sources" {
                    a.preferences.radar.sources = true;
                    if let Some(input) = &a.preferences.radar.query {
                        input.update(cx, |s, cx| s.set_value("", w, cx))
                    }
                }
            }
            a.read_radar(w, cx)
        })
    }
    pub(super) fn toggle_radar_source(
        &mut self,
        id: &str,
        enabled: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        self.radar_change(
            "PATCH",
            format!("sources/{}", enc(id)),
            json!({"enabled":enabled}),
            w,
            cx,
        )
    }
    pub(super) fn source(&self, id: &str) -> &Value {
        self.data("radar")["sources"]
            .items()
            .iter()
            .find(|v| v.s("id") == id)
            .unwrap_or(&Value::Null)
    }
    pub(crate) fn radar_actions(&self, id: &str, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let mut menu = popup("radar-source-menu", 164., c);
        for (name, remove) in [("configure", false), ("remove", true)] {
            let item = id.to_string();
            menu = menu.child(
                action(name, cx, move |a, w, cx| {
                    a.source_settings(&item, remove, w, cx)
                })
                .px(px(12.))
                .rounded(px(7.))
                .h(px(34.))
                .hover(move |s| s.bg(c.weak))
                .child(label(tr(name), 13., if remove { c.red } else { c.text })),
            )
        }
        menu
    }
    fn radar_controls(&self, settings: bool, cx: &Cx) -> Div {
        let c = self.colors;
        let data = self.data("radar");
        let active = data.yes("running");
        let mut head = row().flex_none().gap(px(12.)).h(px(36.));
        if settings {
            head = head.child(strong(tr("radarLabel"), 15., c.text))
        } else {
            let project = self.board.project(&self.preferences.radar.project);
            head = head
                .child(
                    tool("back-to-board", "arrow-left", c, cx, |a, w, cx| {
                        a.go(Page::Board, w, cx)
                    })
                    .tool_label(tr("backToBoard"))
                    .size(px(36.))
                    .ml(px(-8.)),
                )
                .child(
                    row()
                        .gap(px(8.))
                        .child(icon("radar", 19., c.sub))
                        .child(strong(tr("radarLabel"), 21., c.text)),
                )
                .child(
                    row()
                        .gap(px(6.))
                        .child(icon("folder", 14., c.sub))
                        .child(label(self.project_label(project), 13., c.sub)),
                )
        }
        head.child(spacer())
            .child(
                row()
                    .gap(px(8.))
                    .h(px(32.))
                    .border_1()
                    .border_color(c.seam)
                    .rounded(px(8.))
                    .px(px(10.))
                    .child(div().size(px(7.)).rounded_full().bg(if active {
                        c.done
                    } else {
                        c.muted
                    }))
                    .child(label(
                        if data.is_null() {
                            "—".into()
                        } else {
                            tr(if active { "running" } else { "paused" })
                        },
                        12.,
                        c.text,
                    )),
            )
            .child(control(
                if active { "pauseAction" } else { "resume" },
                if active { "pause" } else { "play" },
                c,
                cx,
                move |a, w, cx| {
                    if a.data("radar")["running"].is_boolean() {
                        a.radar_change(
                            "POST",
                            if active { "stop" } else { "start" }.into(),
                            json!({}),
                            w,
                            cx,
                        )
                    }
                },
            ))
            .child(control("addSource", "plus", c, cx, |a, w, cx| {
                a.source_settings("", false, w, cx)
            }))
    }
    fn radar_tabs(&self, settings: bool, cx: &Cx) -> Div {
        let c = self.colors;
        let r = &self.preferences.radar;
        let data = self.data("radar");
        let auto = data.yes("auto_start");
        let mut nav = row()
            .flex_none()
            .h(px(41.))
            .gap(px(12.))
            .border_b_1()
            .border_color(c.seam);
        for source in [false, true] {
            let chosen = source == r.sources;
            let color = if chosen { c.text } else { c.sub };
            nav = nav.child(
                action(
                    if source { "sources" } else { "feedback" },
                    cx,
                    move |a, w, cx| {
                        if !source && settings {
                            let project = a.preferences.radar.project.clone();
                            a.prefs.project = project;
                            a.go(Page::Radar, w, cx)
                        } else {
                            a.preferences.radar.sources = source;
                            if !source {
                                a.load_feedback(0, true, w, cx)
                            }
                        }
                    },
                )
                .h_full()
                .relative()
                .px(px(8.))
                .gap(px(6.))
                .child(
                    label(tr(if source { "sources" } else { "feedback" }), 13., color)
                        .when(chosen, |v| v.font_weight(FontWeight(550.))),
                )
                .when(source, |v| {
                    v.child(label(data["sources"].items().len().to_string(), 12., color))
                })
                .when(!source && settings, |v| {
                    v.child(icon("arrow-up-right", 14., c.sub))
                })
                .when(chosen, |v| {
                    v.child(
                        div()
                            .absolute()
                            .bottom(px(-1.))
                            .left_0()
                            .right_0()
                            .h(px(2.))
                            .bg(c.text),
                    )
                }),
            )
        }
        nav.child(spacer())
            .child(
                trigger("radar-help", cx, |a, w, cx| a.show(Panel::RadarHint, w, cx))
                    .h_full()
                    .gap(px(6.))
                    .child(label(tr("autoStartTopics"), 13., c.text))
                    .child(icon("info", 14., c.sub))
                    .tooltip(|w, cx| {
                        gpui_component::tooltip::Tooltip::new(tr("autoStartTopicsHint"))
                            .build(w, cx)
                    }),
            )
            .child(
                action("auto-start", cx, move |a, w, cx| {
                    if a.data("radar")["auto_start"].is_boolean() {
                        a.radar_change("PATCH", "".into(), json!({"auto_start":!auto}), w, cx)
                    }
                })
                .ml(px(4.))
                .switch_label(tr("autoStartTopics"), auto)
                .child(toggle(auto, c)),
            )
    }
    fn source_line(&self, s: &Value, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let id = s.s("id");
        let enabled = s.yes("enabled");
        let bad = !s.s("error").is_empty();
        let key = id.to_string();
        let edit = key.clone();
        let more = key.clone();
        row()
            .id(id.to_owned())
            .w_full()
            .flex_none()
            .px(px(8.))
            .h(px(53.))
            .gap(px(8.))
            .border_b_1()
            .border_color(c.seam)
            .child(
                action("source", cx, move |a, w, cx| {
                    a.source_settings(&edit, false, w, cx)
                })
                .h(px(36.))
                .px(px(8.))
                .gap(px(12.))
                .flex_1()
                .min_w_0()
                .rounded(px(8.))
                .hover(move |s| s.bg(c.weak))
                .child(source_icon(s.s("kind"), 20., c, cx))
                .child(label(s.s("target").to_owned(), 13., c.text)),
            )
            .child(state_mark(enabled, bad, c).w(relative(0.3)))
            .child(
                tool(
                    "switch",
                    if enabled { "pause" } else { "play" },
                    c,
                    cx,
                    move |a, w, cx| a.toggle_radar_source(&key, !enabled, w, cx),
                )
                .tool_label(tr(if enabled { "pauseRadar" } else { "resumeRadar" }))
                .size(px(34.))
                .border_1()
                .border_color(c.seam),
            )
            .child(
                trigger("more", cx, move |a, w, cx| {
                    a.show(Panel::RadarSource(more.clone()), w, cx)
                })
                .aria_label(tr("moreOptionsFor") + s.s("target"))
                .size(px(36.))
                .justify_center()
                .rounded(px(8.))
                .hover(move |s| s.bg(c.weak))
                .child(icon("ellipsis", 18., c.sub)),
            )
    }
    fn radar_sources(&self, settings: bool, cx: &Cx) -> Div {
        let c = self.colors;
        let r = &self.preferences.radar;
        let mut view = col()
            .gap(px(16.))
            .when(settings, |v| v.flex_none())
            .when(!settings, |v| v.flex_1().min_h_0());
        if let Some(query) = &r.query {
            view = view.child(projects::search_box(query, "searchSources", c).h(px(36.)))
        }
        if r.targets.is_empty() {
            let key = if self.data("radar").is_null() {
                "loading"
            } else if self.data("radar")["sources"].items().is_empty() {
                "noSourcesYet"
            } else {
                "noMatchingSources"
            };
            return view.child(label(tr(key), 13., c.sub).h(px(68.)).line_height(px(68.)));
        }
        let header = row()
            .px(px(8.))
            .gap(px(8.))
            .h(px(35.))
            .flex_none()
            .border_b_1()
            .border_color(c.seam)
            .child(label(tr("source"), 12., c.sub).flex_1())
            .child(label(tr("sourceStatus"), 12., c.sub).w(relative(0.3)))
            .child(label(tr("actions"), 12., c.sub).w(px(80.)).text_center());
        let mut body = col()
            .when(settings, |v| v.flex_none())
            .when(!settings, |v| v.flex_1().min_h_0())
            .child(header);
        let count = r.targets.len();
        if count <= 9 && settings {
            for &i in &r.targets {
                body = body.child(self.source_line(&self.data("radar")["sources"][i], cx))
            }
        } else {
            body = body.child(
                uniform_list(
                    "sources",
                    count,
                    cx.processor(move |app, range: std::ops::Range<usize>, _, cx| {
                        range
                            .filter_map(|i| {
                                app.preferences.radar.targets.get(i).map(|ix| {
                                    app.source_line(&app.data("radar")["sources"][*ix], cx)
                                })
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .w_full()
                .when(settings, |v| v.h(px(410.)))
                .when(!settings, |v| v.flex_1()),
            )
        }
        view.child(body)
    }
    pub(super) fn project_radar(&self, w: &Window, cx: &Cx) -> Div {
        self.radar_page(true, false, w, cx)
    }
    pub(crate) fn radar_view(&self, w: &Window, cx: &Cx) -> Div {
        self.radar_page(false, self.stage_width(w) <= 740., w, cx)
    }
    fn radar_page(&self, settings: bool, narrow: bool, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let r = &self.preferences.radar;
        let mut page = col()
            .gap(px(16.))
            .when(settings, |v| v.flex_none())
            .when(!settings, |v| {
                v.flex_1().min_w_0().h_full().px(px(34.)).py(px(34.))
            })
            .child(self.radar_controls(settings, cx));
        if let Some(msg) = self.data("radar")["error"].as_str() {
            page = page.child(
                row()
                    .gap(px(8.))
                    .child(label(msg.to_owned(), 13., c.red))
                    .child(
                        tool("retry-radar", "refresh-cw", c, cx, Self::read_radar)
                            .tool_label(tr("retry")),
                    ),
            )
        }
        if !r.archived.is_null() {
            let key = r.archived.s("id").to_owned();
            page = page.child(
                row()
                    .h(px(36.))
                    .flex_none()
                    .gap(px(16.))
                    .child(
                        label(
                            first(title(&r.archived), &tr("archived")).to_string(),
                            13.,
                            c.text,
                        )
                        .flex_1()
                        .truncate(),
                    )
                    .child(
                        button("undo", tr("undoArchive"), false, c, cx, move |a, w, cx| {
                            a.finding_change(&key, "restore", w, cx)
                        })
                        .h(px(36.))
                        .flex_none()
                        .px(px(10.)),
                    ),
            )
        }
        page.child(self.radar_tabs(settings, cx))
            .child(if r.sources {
                self.radar_sources(settings, cx)
            } else {
                self.feedback_view(narrow, w, cx)
            })
    }
}
