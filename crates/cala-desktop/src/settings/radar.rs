use super::*;
use feedback::Pager;
mod analysis;
mod header;
use analysis::{Analysis, Phase, Setting};

pub(super) fn source_name(s: &Value) -> &str {
    first(s.s("name"), s.s("target"))
}
pub(super) fn source_tile(s: &Value, c: Colors, cx: &Cx) -> AnyElement {
    if s.s("kind") == "feishu" {
        projects::group_avatar(s, c).into_any_element()
    } else {
        source_icon(s.s("kind"), 18., c, cx)
    }
}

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
    analysis: Analysis,
    help: bool,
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
fn workspace_padding(width: f32) -> f32 {
    if width <= 740. { 14. } else { 34. }
}
pub(super) fn pane_background(c: Colors) -> Hsla {
    rgb(if c.dark { 0x1b1b1e } else { 0xfafafb }).into()
}
pub(super) fn column_heading(key: &str, c: Colors) -> Div {
    label(tr(key), 11., c.muted)
        .font_weight(FontWeight::MEDIUM)
        .line_height(px(16.5))
}
pub(super) fn state_mark(on: bool, bad: bool, c: Colors) -> Div {
    let color = if bad {
        c.attention
    } else if on {
        c.done
    } else {
        c.sub
    };
    row()
        .gap(px(6.))
        .h(px(24.))
        .px(px(9.))
        .rounded_full()
        .when(on || bad, |v| v.bg(color.opacity(0.11)))
        .child(div().size(px(6.)).flex_none().rounded_full().bg(color))
        .child(
            label(
                tr(if bad {
                    "needsAttention"
                } else if on {
                    "sourceEnabled"
                } else {
                    "paused"
                }),
                12.,
                color,
            )
            .font_weight(FontWeight::MEDIUM),
        )
}
fn control(
    name: &'static str,
    symbol: &'static str,
    c: Colors,
    cx: &Cx,
    click: impl Fn(&mut Cala, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    action(name, cx, click)
        .aria_label(tr(name))
        .gap(px(6.))
        .h(px(34.))
        .px(px(13.))
        .rounded(px(9.))
        .border_1()
        .border_color(c.seam)
        .bg(c.card)
        .hover(move |v| v.bg(c.weak))
        .child(icon(symbol, 15., c.text))
        .child(label(tr(name), 12., c.text).font_weight(FontWeight(550.)))
}
impl Cala {
    pub(super) fn radar_state(&self, state: &mut Value) {
        let r = &self.preferences.radar;
        if r.project.is_empty() {
            return;
        }
        let data = self.data("radar");
        state["radar"] = json!(self.page == Page::Radar);
        state["radar_analysis_pending"] = data["analysis_pending"].clone();
        state["radar_analysis"] = json!(format!("{:?}", r.analysis.phase(data)));
        state["radar_controls"] = json!(self.panel == Some(Panel::RadarHint));
        state["radar_groups_selected"] = json!(self.feishu_selection_count());
        state["radar_running"] = json!(data.yes("running"));
        state["radar_saving"] = json!(r.analysis.saving.is_some());
        state["radar_auto"] = json!(data.yes("auto_start"));
        state["sources"] = json!(data["sources"].items().len());
        state["radar_enabled_sources"] = json!(
            data["sources"]
                .items()
                .iter()
                .filter(|s| s.yes("enabled"))
                .count()
        );
        state["radar_pages_busy"] = json!(r.pages.iter().any(|p| p.busy));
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
        self.close_radar_dialog();
        self.preferences.radar = Default::default();
        for key in [
            "radar",
            "radar-query-0",
            "radar-query-1",
            "radar-search-0",
            "radar-search-1",
            "radar-setting",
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
        if self.page != Page::Radar && self.preferences.tab != 1 {
            return;
        }
        let data = self.data("radar");
        let live = data.yes("running") && data.n("analysis_pending") > 0;
        // A running batch may finish while the user works in another window.
        // The shared poller already suspends reads on display sleep or lock.
        if live && !data.s("analysis_id").is_empty() && w.is_visible() {
            cx.notify()
        }
        if (live || w.is_window_active())
            && tick.is_multiple_of(if live { 3 } else { 21 })
            && !self.preferences.radar.analysis.reading
        {
            self.read_radar(w, cx)
        }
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
                        "{} {} {} {} {}",
                        s.s("name"),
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
        self.mutate(method, path, body, w, cx, move |a, _, w, cx| {
            if a.preferences.radar.project != id {
                return;
            }
            if tail == "sources" || tail.starts_with("channels/") {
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
    fn source_line(&self, s: &Value, last: bool, compact: bool, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let id = s.s("id");
        let enabled = s.yes("enabled");
        let bad = !s.s("error").is_empty();
        let key = id.to_string();
        let edit = key.clone();
        let more = key.clone();
        let mut metadata = key_name(s.s("kind"));
        if !s.s("account").is_empty() {
            metadata.push_str(" · ");
            metadata.push_str(s.s("account"))
        }
        row()
            .id(id.to_owned())
            .w_full()
            .flex_none()
            .px(px(if compact { 14. } else { 20. }))
            .h(px(65.5))
            .gap(px(if compact { 8. } else { 12. }))
            .when(!last, |v| v.border_b_1().border_color(c.seam.opacity(0.55)))
            .child(
                action("source", cx, move |a, w, cx| {
                    a.source_settings(&edit, false, w, cx)
                })
                .aria_label(source_name(s).to_owned())
                .h(px(if bad { 63. } else { 47.5 }))
                .mx(px(-6.))
                .px(px(6.))
                .gap(px(12.))
                .flex_1()
                .min_w_0()
                .rounded(px(8.))
                .hover(move |s| s.bg(c.weak))
                .child(
                    row()
                        .size(px(36.))
                        .flex_none()
                        .justify_center()
                        .rounded(px(10.))
                        .when(s.s("kind") != "feishu", |v| {
                            v.bg(pane_background(c)).border_1().border_color(c.line)
                        })
                        .child(source_tile(s, c, cx)),
                )
                .child(
                    col()
                        .min_w_0()
                        .flex_1()
                        .gap(px(2.))
                        .child(
                            label(source_name(s).to_owned(), 13., c.text)
                                .font_weight(FontWeight(580.))
                                .line_height(px(19.5)),
                        )
                        .child(label(metadata, 12., c.muted).line_height(px(18.)))
                        .when(bad, |v| {
                            v.child(label(s.s("error").to_string(), 11., c.attention))
                        }),
                ),
            )
            .child(
                row()
                    .flex_none()
                    .w(px(if compact { 84. } else { 150. }))
                    .child(state_mark(enabled, bad, c)),
            )
            .child(
                row()
                    .flex_none()
                    .w(px(84.))
                    .gap(px(6.))
                    .justify_end()
                    .child(
                        tool_sized(
                            "switch",
                            if enabled { "pause" } else { "play" },
                            13.5,
                            c,
                            cx,
                            move |a, w, cx| a.toggle_radar_source(&key, !enabled, w, cx),
                        )
                        .tool_label(tr(if enabled { "pause" } else { "enable" }) + source_name(s))
                        .size(px(32.))
                        .bg(pane_background(c))
                        .border_1()
                        .border_color(c.seam),
                    )
                    .child(
                        trigger("more", cx, move |a, w, cx| {
                            a.show(Panel::RadarSource(more.clone()), w, cx)
                        })
                        .aria_label(tr("moreOptionsFor") + source_name(s))
                        .size(px(32.))
                        .justify_center()
                        .rounded(px(8.))
                        .hover(move |s| s.bg(c.weak))
                        .child(icon("ellipsis", 16., c.sub)),
                    ),
            )
    }
    pub(super) fn radar_search(
        &self,
        name: &'static str,
        input: &Entity<InputState>,
        w: &Window,
        cx: &Cx,
    ) -> Div {
        let c = self.colors;
        let focused = input.read(cx).focus_handle(cx).is_focused(w);
        row()
            .h(px(34.))
            .gap(px(8.))
            .px(px(11.))
            .rounded(px(10.))
            .border_1()
            .border_color(if focused { c.focus() } else { c.seam })
            .bg(c.card)
            .when(focused, |v| v.shadow(c.focus_ring(2.5, 0.14)))
            .child(icon(
                "search",
                if name == "searchFeedbackLabel" {
                    15.
                } else {
                    14.
                },
                c.muted,
            ))
            .child(
                Input::new(input)
                    .aria_label(tr(name))
                    .flex_1()
                    .min_w_0()
                    .p_0()
                    .appearance(false)
                    .bordered(false)
                    .focus_bordered(false)
                    .text_size(px(12.)),
            )
            .when(!input.read(cx).value().is_empty(), |v| {
                let input = input.clone();
                v.child(
                    tool(name, "x", c, cx, move |_, w, cx| {
                        input.update(cx, |s, cx| {
                            // Clearing is a user edit. set_value suppresses Change.
                            s.replace_all("", w, cx);
                            s.focus(w, cx)
                        })
                    })
                    .tool_label(tr("clearSearch"))
                    .size(px(24.)),
                )
            })
    }
    fn radar_sources(&self, settings: bool, w: &Window, cx: &Cx) -> Div {
        let width = if settings {
            self.settings_content_width(w, cx)
        } else {
            self.stage_width(w) - 2. * workspace_padding(self.stage_width(w))
        };
        let compact = width <= 600.;
        let c = self.colors;
        let r = &self.preferences.radar;
        let mut view = col()
            .gap(px(14.))
            .when(settings, |v| v.flex_none())
            .when(!settings, |v| v.flex_1().min_h_0());
        if let Some(query) = &r.query {
            view = view.child(
                row()
                    .flex_none()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        self.radar_search("searchSources", query, w, cx)
                            .flex_1()
                            .min_w_0()
                            .when(width > 740., |v| v.max_w(px(320.))),
                    )
                    .child(control("addSource", "plus", c, cx, |a, w, cx| {
                        a.source_settings("", false, w, cx)
                    })),
            )
        }
        if r.targets.is_empty() {
            if self.data("radar").is_null() && !r.analysis.read_error.is_empty() {
                return view;
            }
            let key = if self.data("radar").is_null() {
                "loading"
            } else if self.data("radar")["sources"].items().is_empty() {
                "noSourcesYet"
            } else {
                "noMatchingSources"
            };
            return view.child(
                label(tr(key), 12., c.muted)
                    .h(px(92.))
                    .line_height(px(92.))
                    .text_center()
                    .bg(c.card)
                    .rounded(px(14.))
                    .border_1()
                    .border_color(c.seam),
            );
        }
        let header = row()
            .px(px(if compact { 14. } else { 20. }))
            .gap(px(if compact { 8. } else { 12. }))
            .h(px(36.))
            .flex_none()
            .bg(pane_background(c))
            .border_b_1()
            .border_color(c.seam)
            .child(column_heading("source", c).flex_1())
            .child(column_heading("sourceStatus", c).w(px(if compact { 84. } else { 150. })))
            .child(column_heading("actions", c).w(px(84.)).text_right());
        let mut body = col()
            .bg(c.card)
            .rounded(px(14.))
            .border_1()
            .border_color(c.seam)
            .overflow_hidden()
            .when(settings, |v| v.flex_none())
            .when(!settings, |v| v.flex_1().min_h_0())
            .child(header);
        let count = r.targets.len();
        if count <= 9 && settings {
            for (index, &i) in r.targets.iter().enumerate() {
                body = body.child(self.source_line(
                    &self.data("radar")["sources"][i],
                    index + 1 == count,
                    compact,
                    cx,
                ))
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
                                    app.source_line(
                                        &app.data("radar")["sources"][*ix],
                                        i + 1 == count,
                                        compact,
                                        cx,
                                    )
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
    pub(crate) fn radar_view(&self, w: &Window, cx: &mut Cx) -> Div {
        // Snapshot delivery redraws the page even if the periodic clock is paused.
        // Navigate after this frame, only while the originating issue is selected.
        let target = &self.preferences.radar.reveal;
        if !target.is_empty() && !self.board.topic(target).is_null() {
            let id = target.clone();
            cx.defer_in(w, move |a, w, cx| {
                if a.preferences.radar.reveal == id {
                    a.reveal_topic(&id, w, cx);
                    a.after_dispatch(w, cx);
                }
            });
        }
        self.radar_page(false, self.stage_width(w) <= 740., w, cx)
    }
    fn radar_page(&self, settings: bool, narrow: bool, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let r = &self.preferences.radar;
        let mut page = col()
            .gap(px(14.))
            .when(settings, |v| v.flex_none())
            .when(!settings, |v| {
                v.flex_1()
                    .min_w_0()
                    .h_full()
                    .px(px(workspace_padding(self.stage_width(w))))
                    .py(px(34.))
            })
            .child(self.radar_controls(settings, w, cx));
        for (key, msg) in [
            ("retry-radar", &r.analysis.read_error),
            ("retry-setting", &r.analysis.error),
        ] {
            if msg.is_empty() {
                continue;
            }
            page = page.child(
                row()
                    .gap(px(8.))
                    .flex_none()
                    .child(label(msg.clone(), 13., c.red).flex_1().whitespace_normal())
                    .child(
                        tool(key, "refresh-cw", c, cx, move |a, w, cx| {
                            if key == "retry-radar" {
                                a.refresh_radar(w, cx)
                            } else if let Some(setting) = a.preferences.radar.analysis.retry.clone()
                            {
                                a.set_radar(setting, true, w, cx)
                            }
                        })
                        .tool_label(tr("retry")),
                    ),
            );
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
        page.child(if r.sources {
            self.radar_sources(settings, w, cx)
        } else {
            self.feedback_view(narrow, w, cx)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn radar_source_prefers_feishu_group_name_and_falls_back_to_target() {
        let mut source = json!({"target":"oc_a","name":"产品反馈"});
        assert_eq!(source_name(&source), "产品反馈");
        source["name"] = Value::Null;
        assert_eq!(source_name(&source), "oc_a");
    }
}
