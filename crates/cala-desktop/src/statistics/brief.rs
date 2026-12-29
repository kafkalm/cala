use super::*;
#[derive(Default)]
pub(crate) struct Brief {
    pub(super) visible: bool,
    hover: Option<Instant>,
    route: String,
    day: Option<Date>,
    retry: Option<Instant>,
    attempts: u8,
}
fn complete(report: &Value) -> bool {
    report["devices"]
        .items()
        .iter()
        .all(|device| !device["report"].is_null())
}
impl Cala {
    pub(super) fn poll_brief(&mut self, w: &mut Window, cx: &mut Cx) {
        let day = today();
        if self.brief.day != Some(day) {
            self.brief.day = Some(day);
            self.brief.route = Period::new(1, day).route(&self.prefs.space, &self.prefs.project);
            self.brief.attempts = 0;
            if self.data("token-brief").s("route") != self.brief.route {
                self.queries.remove("token-brief");
                cx.notify();
            }
        } else if self.brief.retry.is_none_or(|at| Instant::now() < at) {
            return;
        }
        self.brief.retry = None;
        self.brief.attempts += 1;
        let route = self.brief.route.clone();
        let hover = self.brief.hover;
        self.latest_job(
            "token-brief",
            w,
            cx,
            move |core| core.get(&route),
            move |a, result, _, cx| {
                if a.brief.hover != hover || a.brief.day != Some(day) {
                    return;
                }
                let retry = match result {
                    Ok(mut value) if complete(&value) => {
                        let reading = json!({"route":a.brief.route, "days":value["days"].take()});
                        a.queries.insert("token-brief".into(), reading);
                        cx.notify();
                        return;
                    }
                    Ok(_) => true,
                    Err(e) => api::transient(&e),
                };
                if retry && a.brief.attempts < 3 {
                    a.brief.retry =
                        Some(Instant::now() + Duration::from_secs(a.brief.attempts.into()));
                } else if a.data("token-brief").is_null() {
                    a.queries
                        .insert("token-brief".into(), json!({"route":a.brief.route}));
                    cx.notify()
                }
            },
        );
    }

    pub(crate) fn statistics_button(&self, rail: bool, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let active = self.page == Page::Stats && !self.full_bot();
        action("stats", cx, move |a, w, cx| {
            a.go(if active { Page::Board } else { Page::Stats }, w, cx)
        })
        .aria_label(tr("tokenStatistics"))
        .size(px(36.))
        .flex_none()
        .justify_center()
        .rounded(px(9.))
        .when(active, |v| v.bg(selected(c)))
        .hover(move |s| s.bg(c.selected))
        .child(icon(
            "chart-no-axes-column",
            if rail { 17. } else { 19. },
            if active { c.info } else { c.sub },
        ))
        .on_hover(cx.listener(|a, over: &bool, w, cx| {
            a.brief = Default::default();
            if *over && a.panel.is_none() {
                let at = Instant::now();
                a.brief.hover = Some(at);
                cx.spawn_in(w, async move |weak, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(220))
                        .await;
                    let _ = weak.update_in(cx, |a, w, cx| {
                        if a.brief.hover != Some(at) || a.panel.is_some() {
                            return;
                        }
                        a.brief.visible = true;
                        a.poll_brief(w, cx);
                        cx.notify()
                    });
                })
                .detach();
            }
            cx.notify()
        }))
    }
    pub(crate) fn brief_panel(&self) -> Option<Stateful<Div>> {
        if !self.brief.visible || self.panel.is_some() {
            return None;
        }
        let c = self.colors;
        let value = self.data("token-brief");
        let days = value["days"].items();
        let peak = days.iter().filter_map(number).max().unwrap_or_default();
        let scope = if self.prefs.project.is_empty() {
            tr("allProjects")
        } else if self.prefs.project == self.space().s("inspiration_id") {
            tr("inspiration")
        } else {
            self.board.project(&self.prefs.project).s("name").into()
        };
        let mut panel = popup("token-brief", 248., c)
            .p_0()
            .gap_0()
            .absolute()
            .left(px(12.))
            .bottom(px(if self.prefs.compact { 137. } else { 56. }))
            .child(
                row()
                    .h(px(41.))
                    .px(px(16.))
                    .gap(px(12.))
                    .border_b_1()
                    .border_color(c.seam)
                    .child(strong(scope, 13., c.text).flex_1())
                    .child(label(tr("tokenUnit"), 12., c.sub)),
            );
        if let Some(last) = days.last() {
            let pair = |title: &str, tokens| {
                col()
                    .gap(px(4.))
                    .child(label(tr(title), 12., c.sub))
                    .child(strong(count(tokens), 17., c.text).line_height(px(21.)))
            };
            panel = panel.child(
                row()
                    .h(px(66.))
                    .px(px(16.))
                    .justify_between()
                    .child(pair("today", number(last)))
                    .child(pair("lastSevenDays", total(days))),
            );
            if peak > 0 {
                let period = Period::new(1, today());
                let zh = self.prefs.locale.starts_with("zh");
                let mut week = row().h(px(80.)).pb(px(12.)).px(px(12.));
                for (i, item) in days.iter().enumerate() {
                    let n = number(item);
                    let d = period.at(i);
                    week = week.child(
                        col()
                            .items_center()
                            .gap(px(6.))
                            .flex_1()
                            .child(
                                col()
                                    .h(px(46.))
                                    .justify_end()
                                    .when(n.is_none(), |v| v.child(label("—", 12., c.sub)))
                                    .when_some(n.filter(|v| *v > 0), |v, n| {
                                        v.child(
                                            div()
                                                .rounded_t(px(3.))
                                                .w(px(20.))
                                                .h(px((n as f32 / peak as f32 * 46.).max(2.)))
                                                .bg(tint(3, c)),
                                        )
                                    }),
                            )
                            .child(label(
                                calendar::weekday(
                                    d.weekday().num_days_from_monday() as usize,
                                    zh,
                                    true,
                                ),
                                11.,
                                c.sub,
                            )),
                    )
                }
                panel = panel.child(week)
            }
        } else {
            panel = panel.child(
                label(
                    tr(if value.is_null() {
                        "loading"
                    } else {
                        "statisticsUnavailable"
                    }),
                    13.,
                    c.sub,
                )
                .p(px(16.)),
            )
        }
        Some(panel)
    }
}

#[cfg(test)]
mod tests {
    use super::complete;
    use serde_json::json;
    #[test]
    fn incomplete_week_cannot_replace_the_previous_total() {
        assert!(!complete(
            &json!({"devices":[{"report":{"days":[]}},{"report":null}]})
        ));
        assert!(complete(&json!({"devices":[{"report":{"days":[]}}]})));
    }
}
