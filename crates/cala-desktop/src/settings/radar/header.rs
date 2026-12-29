use super::*;

fn spinner(id: &'static str, color: Hsla, cx: &Cx) -> AnyElement {
    let mark = icon("race-running", 14., color);
    if cx.reduce_motion() {
        return mark.into_any_element();
    }
    mark.with_animation(
        id,
        Animation::new(Duration::from_millis(900))
            .repeat()
            .with_max_fps(24.),
        |view, t| {
            view.with_transformation(Transformation::rotate(radians(t * std::f32::consts::TAU)))
        },
    )
    .into_any_element()
}
fn dot(on: bool, c: Colors) -> Div {
    div()
        .flex_none()
        .size(px(7.))
        .rounded_full()
        .bg(if on { c.done } else { c.muted })
}
impl Cala {
    fn analysis_pill(&self, cx: &Cx) -> Option<Div> {
        let data = self.data("radar");
        let a = &self.preferences.radar.analysis;
        let phase = a.phase(data);
        let c = self.colors;
        let color = match phase {
            Phase::Idle => return None,
            Phase::Waiting => c.attention,
            Phase::Queued => c.sub,
            _ => c.work,
        };
        let retry = phase == Phase::Waiting;
        let mut pill = row()
            .flex_none()
            .h(px(30.))
            .gap(px(6.))
            .px(px(10.))
            .rounded_full()
            .border_1()
            .border_color(color.opacity(0.2))
            .bg(color.opacity(0.09));
        if phase == Phase::Analyzing || phase == Phase::Restarting {
            pill = pill.child(spinner("radar-spin", color, cx)).child(strong(
                tr(if phase == Phase::Restarting {
                    "radarRestarting"
                } else {
                    "radarAnalyzing"
                }),
                12.,
                color,
            ));
            if phase == Phase::Analyzing
                && let Some(time) = a.elapsed()
            {
                pill = pill.child(label(time, 12., color))
            }
        } else if retry {
            let error = data["analysis_errors"][0].s("error").to_owned();
            pill = pill.child(
                row()
                    .id("retry-reason")
                    .gap(px(6.))
                    .child(icon("clock", 13., color))
                    .child(strong(tr("radarRetryPending"), 12., color))
                    .tooltip(move |w, cx| {
                        gpui_component::tooltip::Tooltip::new(error.clone()).build(w, cx)
                    }),
            )
        } else {
            pill = pill.child(div().size(px(6.)).rounded_full().bg(color))
        }
        let pending = data.n("analysis_pending");
        if pending > 0 {
            pill = pill
                .when(phase != Phase::Queued, |v| v.child(label("·", 12., color)))
                .child(label(
                    tr("radarAwaitingAnalysis").replace("{count}", &pending.to_string()),
                    12.,
                    color,
                ))
        }
        if retry || phase == Phase::Analyzing {
            let id = data.s("analysis_id").to_string();
            pill = pill
                .pr(px(3.))
                .child(div().w(px(1.)).h(px(14.)).bg(color.opacity(0.22)))
                .child(
                    action("radar-restart", cx, move |a, w, cx| {
                        a.set_radar(Setting::Restart(id.clone()), false, w, cx)
                    })
                    .tool_label(tr("restartAnalysis"))
                    .h(px(24.))
                    .px(px(8.))
                    .gap(px(4.))
                    .rounded_full()
                    .hover(move |v| v.bg(color.opacity(0.12)))
                    .when(self.busy || a.saving.is_some(), |v| v.opacity(0.5))
                    .child(icon("rotate-ccw", 12., color))
                    .child(strong(
                        tr(if retry { "retry" } else { "radarRestartAction" }),
                        12.,
                        color,
                    )),
                )
        }
        Some(pill)
    }
    fn radar_tabs(&self, settings: bool, cx: &Cx) -> Div {
        let c = self.colors;
        let mut tabs = row()
            .flex_none()
            .gap(px(2.))
            .rounded(px(9.))
            .bg(c.text.opacity(0.05))
            .p(px(3.));
        for source in [false, true] {
            let chosen = source == self.preferences.radar.sources;
            let key = if source { "sources" } else { "feedback" };
            tabs = tabs.child(
                action(key, cx, move |a, w, cx| {
                    if settings && !source {
                        a.prefs.project = a.preferences.radar.project.clone();
                        a.go(Page::Radar, w, cx)
                    } else if !chosen {
                        a.preferences.radar.sources = source;
                        a.preferences.radar.reveal.clear();
                        if !source {
                            a.refresh_radar(w, cx)
                        }
                    }
                })
                .aria_label(tr(key))
                .h(px(26.))
                .gap(px(5.))
                .px(px(11.))
                .rounded(px(7.))
                .when(chosen, |v| v.bg(c.card).shadow_sm())
                .when(!chosen, |v| v.hover(move |v| v.bg(c.selected)))
                .child(
                    label(tr(key), 12., if chosen { c.text } else { c.sub })
                        .font_weight(FontWeight(if chosen { 600. } else { 450. })),
                )
                .when(source, |v| {
                    let count = self.data("radar")["sources"]
                        .as_array()
                        .map(|v| v.len().to_string())
                        .unwrap_or_else(|| "—".into());
                    v.child(
                        label(count, 11., if chosen { c.sub } else { c.muted })
                            .font_weight(FontWeight(if chosen { 600. } else { 500. })),
                    )
                })
                .when(settings && !source, |v| {
                    v.child(icon("arrow-up-right", 13., c.sub))
                }),
            )
        }
        tabs
    }
    pub(super) fn radar_controls(&self, settings: bool, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let data = self.data("radar");
        let r = &self.preferences.radar;
        let active = data.yes("running");
        let loaded = data["running"].is_boolean();
        let open = self.panel == Some(Panel::RadarHint);
        let state = if loaded {
            tr(if active { "running" } else { "paused" })
        } else {
            "—".to_owned()
        };
        let pill = self.analysis_pill(cx);
        let compact = self.stage_width(w) < if pill.is_some() { 910. } else { 650. };
        let mut head = row().gap(px(10.)).min_w_0().flex_1();
        if settings {
            head =
                head.child(strong(tr("radarLabel"), 15., c.text).font_weight(FontWeight::SEMIBOLD))
        } else {
            head = head
                .child(
                    tool_sized("back-to-board", "arrow-left", 17., c, cx, |a, w, cx| {
                        a.go(Page::Board, w, cx)
                    })
                    .tool_label(tr("backToBoard"))
                    .size(px(32.))
                    .ml(px(-6.)),
                )
                .child(icon("radar", 19., c.sub))
                .child(
                    label(tr("radarLabel"), 16., c.text)
                        .line_height(px(24.))
                        .ml(px(-2.))
                        .flex_none(),
                )
                .when(!compact, |v| {
                    v.child(
                        row()
                            .gap(px(4.))
                            .min_w_0()
                            .rounded(px(7.))
                            .px(px(9.))
                            .py(px(3.))
                            .bg(c.text.opacity(0.05))
                            .child(icon("folder", 13.5, c.sub))
                            .child(
                                label(
                                    self.project_label(self.board.project(&r.project)),
                                    12.,
                                    c.sub,
                                )
                                .line_height(px(18.))
                                .font_weight(FontWeight(450.))
                                .min_w_0(),
                            ),
                    )
                })
        }
        let control = trigger("radar-control", cx, move |a, w, cx| {
            if loaded {
                a.preferences.radar.help = false;
                a.show(Panel::RadarHint, w, cx)
            }
        })
        .aria_label(format!("{} {state}", tr("radarLabel")))
        .h(px(32.))
        .flex_none()
        .gap(px(7.))
        .pl(px(12.))
        .pr(px(10.))
        .border_1()
        .border_color(if open { c.accent } else { c.seam })
        .rounded(px(9.))
        .bg(c.card)
        .hover(move |v| v.bg(c.weak))
        .child(
            if matches!(r.analysis.saving, Some(Setting::Run(_) | Setting::Auto(_))) {
                spinner("run-spinner", c.sub, cx)
            } else {
                dot(active, c).into_any_element()
            },
        )
        .child(label(state, 12., c.text).font_weight(FontWeight::MEDIUM))
        .when(data.yes("auto_start"), |v| {
            v.child(
                strong(tr("radarAutoBadge"), 11., c.accent)
                    .bg(c.accent.opacity(0.13))
                    .px(px(6.))
                    .line_height(px(18.))
                    .rounded(px(5.)),
            )
        })
        .child(icon(
            if open { "chevron-up" } else { "chevron-down" },
            13.,
            c.sub,
        ));
        let head = head
            .child(div().flex_none().mx(px(2.)).w(px(1.)).h(px(18.)).bg(c.seam))
            .child(self.radar_tabs(settings, cx));
        let bar = col()
            .flex_none()
            .gap(px(8.))
            .pb(px(12.))
            .border_b_1()
            .border_color(c.seam);
        let line = row().min_h(px(33.)).gap(px(12.)).child(head);
        if compact && pill.is_some() {
            bar.child(line.child(control)).children(pill)
        } else {
            bar.child(line.children(pill).child(control))
        }
    }
    pub(crate) fn radar_popover(&self, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let data = self.data("radar");
        let active = data.yes("running");
        let auto = data.yes("auto_start");
        let r = &self.preferences.radar;
        let busy = self.busy || r.analysis.saving.is_some();
        let line = || row().h(px(40.)).gap(px(8.)).px(px(10.));
        popup("radar-controls", 248., c)
            .gap(px(2.))
            .p(px(6.))
            .rounded(px(13.))
            .child(
                line()
                    .child(row().w(px(16.)).justify_center().child(dot(active, c)))
                    .child(label(tr("radarRunSwitch"), 13., c.text).flex_1())
                    .child(
                        action("radar-run", cx, move |a, w, cx| {
                            a.set_radar(Setting::Run(!active), false, w, cx)
                        })
                        .switch_label(tr("radarRunSwitch"), active)
                        .when(busy, |v| v.opacity(0.55))
                        .child(toggle(active, c)),
                    ),
            )
            .child(
                line()
                    .child(icon("speed", 16., c.accent))
                    .child(
                        action("radar-help", cx, |a, _, _| {
                            a.preferences.radar.help = !a.preferences.radar.help
                        })
                        .flex_1()
                        .min_w_0()
                        .gap(px(5.))
                        .h(px(32.))
                        .aria_label(tr("autoStartTopicsHint"))
                        .child(label(tr("autoStartTopics"), 13., c.text))
                        .child(icon("info", 14., if r.help { c.accent } else { c.sub }))
                        .when(!r.help, |v| {
                            v.tooltip(|w, cx| {
                                gpui_component::tooltip::Tooltip::new(tr("autoStartTopicsHint"))
                                    .build(w, cx)
                            })
                        }),
                    )
                    .child(
                        action("auto-start", cx, move |a, w, cx| {
                            a.set_radar(Setting::Auto(!auto), false, w, cx)
                        })
                        .switch_label(tr("autoStartTopics"), auto)
                        .when(busy, |v| v.opacity(0.55))
                        .child(toggle(auto, c)),
                    ),
            )
            .when(r.help, |v| {
                v.child(
                    div()
                        .px(px(10.))
                        .py(px(6.))
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .text_color(c.text)
                        .child(tr("autoStartTopicsHint")),
                )
            })
    }
}
