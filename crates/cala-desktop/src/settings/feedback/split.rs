//! Presentation for settings::feedback. Both panes keep their own virtual list.
use super::*;
use radar::{column_heading, pane_background, source_icon};

fn count_badge(n: i64, high: bool, c: Colors) -> Div {
    let color = if high { c.work } else { c.sub };
    strong(n.to_string(), 12., color)
        .min_w(px(24.))
        .px(px(7.))
        .line_height(px(22.))
        .text_center()
        .rounded_full()
        .bg(if high { color.opacity(0.13) } else { c.weak })
}
impl Cala {
    pub(super) fn feedback_row(&self, v: &Value, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let id = v.s("id").to_owned();
        let selected = self.preferences.radar.selected.s("id") == id;
        let count = v.n("evidence_count");
        let sources = row()
            .gap(px(5.))
            .h(px(16.))
            .overflow_hidden()
            .children(
                v["source_kinds"]
                    .items()
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|kind| source_icon(kind, 14., c, cx)),
            )
            .child(label(counts(v, "source_count"), 11., c.sub));
        action(id.clone(), cx, move |a, w, cx| a.select_finding(&id, w, cx))
            .aria_label(title(v).to_string())
            .h(px(ISSUE_HEIGHT))
            .w_full()
            .px(px(8.))
            .py(px(1.))
            .child(
                row()
                    .relative()
                    .size_full()
                    .gap(px(8.))
                    .px(px(12.))
                    .rounded(px(10.))
                    .when(selected, |v| {
                        v.bg(if c.dark { rgb(0x28282e).into() } else { c.card })
                            .border_1()
                            .border_color(c.seam)
                            .shadow_sm()
                            .child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top(px(11.))
                                    .bottom(px(11.))
                                    .w(px(3.))
                                    .rounded_full()
                                    .bg(c.work),
                            )
                    })
                    .when(!selected, |v| {
                        v.hover(move |h| h.bg(c.selected)).child(
                            div()
                                .absolute()
                                .left(px(12.))
                                .right(px(12.))
                                .bottom_0()
                                .h(px(1.))
                                .bg(c.seam.opacity(0.5)),
                        )
                    })
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(5.))
                            .child(strong(title(v).to_owned(), 13., c.text).line_height(px(18.)))
                            .child(sources),
                    )
                    .child(row().w(count_width()).justify_end().child(count_badge(
                        count,
                        count >= 5,
                        c,
                    )))
                    .child(
                        label(ago(v.n("latest_at")), 11., c.sub)
                            .w(px(56.))
                            .text_right(),
                    ),
            )
    }
    pub(super) fn evidence_row(&self, v: &Value, cx: &Cx) -> Div {
        let c = self.colors;
        let link = v.s("url").to_owned();
        let heading = row()
            .gap(px(8.))
            .h(px(20.))
            .child(source_icon(v.s("source_kind"), 15., c, cx))
            .child(strong(v.s("target").to_owned(), 12., c.text).min_w_0())
            .child(label(ago(v.n("received_at")), 11., c.sub).flex_none())
            .when(
                link.starts_with("https://") || link.starts_with("http://"),
                |v| {
                    v.child(spacer()).child(
                        tool("original", "external-link", c, cx, move |_, _, cx| {
                            cx.open_url(&link)
                        })
                        .tool_label(tr("openOriginal"))
                        .size(px(24.)),
                    )
                },
            );
        div().w_full().px(px(22.)).pb(px(10.)).child(
            col()
                .px(px(14.))
                .py(px(12.))
                .gap(px(7.))
                .rounded(px(11.))
                .border_1()
                .border_color(c.seam.opacity(0.55))
                .bg(if c.dark {
                    gpui::white().opacity(0.032)
                } else {
                    pane_background(c)
                })
                .child(heading)
                .child(
                    gpui_component::label::Label::new(v.s("text").to_owned())
                        .text_size(px(13.))
                        .line_height(px(21.))
                        .text_color(c.text)
                        .selectable(true),
                ),
        )
    }
    pub(in crate::settings) fn feedback_view(&self, narrow: bool, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let r = &self.preferences.radar;
        let heading = row()
            .h(px(36.))
            .flex_none()
            .px(px(20.))
            .gap(px(8.))
            .border_b_1()
            .border_color(c.seam)
            .child(column_heading("issue", c).flex_1())
            .child(column_heading("reports", c).w(count_width()).text_right())
            .child(column_heading("latest", c).w(px(56.)).text_right());
        let left = col()
            .w(relative(0.47))
            .flex_none()
            .min_h_0()
            .h_full()
            .bg(pane_background(c))
            .border_r_1()
            .border_color(c.seam)
            .child(heading)
            .child(self.feed(0, cx));
        let right = col()
            .h_full()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden();
        let detail = if r.selected.is_null() {
            right
                .items_center()
                .justify_center()
                .gap(px(12.))
                .child(icon("radio", 26., c.muted.opacity(0.36)))
                .child(label(tr("selectAnIssue"), 12., c.muted).line_height(px(18.)))
                .into_any_element()
        } else {
            Entrance::Finding(r.selected.s("id"))
                .reveal(right.child(self.feedback_detail(w, cx)), cx)
        };
        col()
            .flex_1()
            .min_h_0()
            .gap(px(14.))
            .child(self.feedback_controls(narrow, w, cx))
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .rounded(px(14.))
                    .bg(c.card)
                    .border_1()
                    .border_color(c.seam)
                    .overflow_hidden()
                    .child(left)
                    .child(detail),
            )
    }
    fn feedback_detail(&self, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let r = &self.preferences.radar;
        let issue = &r.selected;
        let state = issue.s("status");
        let color = match state {
            "working" => c.work,
            "done" => c.done,
            "archived" => c.sub,
            _ => c.attention,
        };
        let mut stats = format!(
            "{} · {}",
            counts(issue, "evidence_count"),
            counts(issue, "source_count")
        );
        if issue.n("latest_at") > 0 {
            stats.push_str(" · ");
            stats.push_str(&ago(issue.n("latest_at")))
        }
        let top = row()
            .gap(px(9.))
            .child(
                strong(status_name(state), 11., color)
                    .flex_none()
                    .px(px(8.))
                    .rounded(px(6.))
                    .line_height(px(22.))
                    .bg(color.opacity(0.12)),
            )
            .child(label(stats, 12., c.sub).flex_1().min_w_0())
            .child(
                tool("close-issue", "x", c, cx, Self::close_issue)
                    .tool_label(tr("closeDetail"))
                    .size(px(28.)),
            );
        let linked = !issue.s("topic_id").is_empty();
        let mut summary = col()
            .flex_none()
            .pt(px(18.))
            .pb(px(16.))
            .px(px(22.))
            .gap(px(8.))
            .border_b_1()
            .border_color(c.seam)
            .child(top)
            .child(
                gpui_component::label::Label::new(title(issue).to_string())
                    .text_size(px(17.))
                    .line_height(px(23.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c.text)
                    .selectable(true),
            )
            .when(!issue.s("start_error").is_empty(), |v| {
                v.child(
                    label(issue.s("start_error").to_owned(), 12., c.attention).whitespace_normal(),
                )
            });
        if linked {
            let topic = issue.s("topic_id").to_owned();
            summary = summary.child(
                action("topic", cx, move |a, w, cx| {
                    a.open_radar_topic(&topic, w, cx)
                })
                .h(px(36.))
                .px(px(12.))
                .gap(px(8.))
                .rounded(px(9.))
                .bg(c.work.opacity(0.08))
                .border_1()
                .border_color(c.work.opacity(0.18))
                .hover(move |v| v.bg(c.work.opacity(0.13)))
                .child(div().size(px(7.)).rounded_full().bg(color))
                .child(
                    label(
                        first(issue.s("topic_title"), title(issue)).to_owned(),
                        12.,
                        c.text,
                    )
                    .flex_1()
                    .min_w_0(),
                )
                .child(icon("arrow-up-right", 15., c.work)),
            )
        }
        let mut evidence = col().flex_none().px(px(22.)).pb(px(10.)).child(
            row()
                .h(px(46.))
                .gap(px(7.))
                .child(strong(tr("feedback"), 12., c.sub))
                .child(count_badge(issue.n("evidence_count"), false, c))
                .child(spacer())
                .child(
                    tool("search-in", "search", c, cx, Self::toggle_evidence_search)
                        .tool_label(tr("searchThisIssue"))
                        .size(px(28.))
                        .when(r.searching, |v| v.bg(c.selected)),
                ),
        );
        if r.searching
            && let Some(input) = &r.pages[1].input
        {
            evidence = evidence.child(
                self.radar_search("searchThisIssueFeedback", input, w, cx)
                    .h(px(32.)),
            )
        }
        let mut actions = row()
            .flex_none()
            .h(px(59.))
            .px(px(22.))
            .gap(px(12.))
            .bg(pane_background(c))
            .border_t_1()
            .border_color(c.seam);
        if !linked {
            let verb = if state == "archived" {
                "restore"
            } else {
                "archive"
            };
            let id = issue.s("id").to_owned();
            actions = actions.child(
                action("archive", cx, move |a, w, cx| {
                    a.finding_change(&id, verb, w, cx)
                })
                .aria_label(tr(verb))
                .h(px(34.))
                .px(px(12.))
                .gap(px(6.))
                .rounded(px(8.))
                .hover(move |v| v.bg(c.selected))
                .child(icon("archive", 14., c.sub))
                .child(label(tr(verb), 12., c.sub)),
            )
        }
        if linked || state == "pending" {
            let key = issue.s("id").to_owned();
            actions = actions.child(spacer()).child(
                button(
                    "run",
                    tr(if self.busy || !r.reveal.is_empty() {
                        "loading"
                    } else if linked {
                        "openTopic"
                    } else {
                        "startTopic"
                    }),
                    true,
                    c,
                    cx,
                    move |a, w, cx| {
                        a.finding_change(&key, if linked { "open" } else { "start" }, w, cx)
                    },
                )
                .h(px(34.))
                .child(icon("arrow-up-right", 15., c.ink)),
            )
        }
        col()
            .flex_1()
            .min_h_0()
            .child(summary)
            .child(evidence)
            .child(self.feed(1, cx))
            .child(actions)
    }
    fn toggle_evidence_search(&mut self, w: &mut Window, cx: &mut Cx) {
        let r = &mut self.preferences.radar;
        r.searching = !r.searching;
        let searching = r.searching;
        if let Some(input) = &r.pages[1].input {
            input.update(cx, |s, cx| {
                if searching {
                    s.focus(w, cx)
                } else {
                    s.set_value("", w, cx)
                }
            })
        }
        if !searching {
            self.queries.remove("radar-search-1");
            r.pages[1].search.clear();
            self.focus.focus(w, cx);
            self.load_feedback(1, true, w, cx)
        }
    }
}
