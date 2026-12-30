use super::*;
pub(super) fn weekday(day: usize, zh: bool, narrow: bool) -> String {
    if zh {
        let d = ["一", "二", "三", "四", "五", "六", "日"][day];
        if narrow { d.into() } else { format!("周{d}") }
    } else {
        let d = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][day];
        if narrow { d[..1].into() } else { d.into() }
    }
}
pub(super) fn month(d: Date, zh: bool) -> String {
    d.format(if zh { "%-m月" } else { "%b" }).to_string()
}
pub(super) fn short_range(from: Date, to: Date, zh: bool) -> String {
    if from == to {
        return from
            .format(if zh { "%-m月%-d日" } else { "%b %-d" })
            .to_string();
    }
    let format = if zh { "%-m/%-d" } else { "%b %-d" };
    format!("{} – {}", from.format(format), to.format(format))
}
struct DayInfo {
    day: Date,
    tokens: Option<i64>,
    zh: bool,
    colors: Colors,
}
fn day_title(day: Date, zh: bool) -> String {
    day.format(if zh {
        "%Y年%-m月%-d日"
    } else {
        "%B %-d, %Y"
    })
    .to_string()
}
impl Render for DayInfo {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let c = self.colors;
        col()
            .gap(px(4.))
            .bg(c.card)
            .border_1()
            .border_color(c.seam)
            .rounded(px(10.))
            .shadow_lg()
            .px(px(12.))
            .py(px(10.))
            .child(label(day_title(self.day, self.zh), ty::CONTROL, c.text))
            .child(label(
                format!("{} {}", count(self.tokens), tr("tokenUnit")),
                ty::ACTION,
                c.text,
            ))
    }
}
impl Cala {
    pub(super) fn stat_day_key(&mut self, key: &str) -> bool {
        let s = &mut self.stats;
        let Some(i) = s.cursor else { return false };
        let short = s.period.days() <= 42;
        let step: isize = match key {
            "left" | "right" => {
                if short {
                    1
                } else {
                    7
                }
            }
            "up" | "down" => {
                if short {
                    7
                } else {
                    1
                }
            }
            "space" | "enter" => {
                s.selected = i;
                return true;
            }
            _ => return false,
        };
        let delta = if matches!(key, "left" | "up") {
            -step
        } else {
            step
        };
        if let Some(next) = i.checked_add_signed(delta).filter(|i| *i < s.period.days()) {
            s.cursor = Some(next)
        }
        true
    }
    pub(super) fn heatmap(&self, width: f32, cx: &Cx) -> Div {
        let c = self.colors;
        let zh = self.prefs.locale.starts_with("zh");
        let s = &self.stats;
        let r = &s.report;
        let stats = &r.summary;
        let period = s.period;
        let narrow = width <= 720.;
        let short = period.days() <= 42;
        let first = period.from.weekday().num_days_from_monday() as usize;
        let weeks = (period.days() + first).div_ceil(7);
        let cell = if short {
            36.
        } else {
            (width * 0.016).clamp(10., 18.)
        };
        let spacing = if narrow { 1. } else { 4. };
        let height = if short { weeks } else { 7 };
        let columns = if short { 7 } else { weeks };
        let grid_width = if narrow {
            width - 42. - 8. - 22.
        } else {
            width - 42. - 8. - 38.
        };
        let weekday_width = if narrow { 18. } else { 30. };
        let label_style = if narrow { ty::FINE_NOTE } else { ty::NOTE };
        let mut panel = surface(c).child(
            row()
                .h(px(22.1))
                .gap(px(12.))
                .mb(px(16.))
                .child(section_heading("activityCalendar", c))
                .child(spacer())
                .child(
                    row()
                        .gap(px(6.))
                        .child(label(tr("activeDays"), ty::CAPTION, c.sub))
                        .child(label(
                            if stats.tokens.is_none() {
                                "—".into()
                            } else {
                                stats.active.to_string()
                            },
                            ty::BUTTON,
                            c.text,
                        )),
                )
                .child(
                    row()
                        .gap(px(6.))
                        .child(label(tr("peakDay"), ty::CAPTION, c.sub))
                        .child(label(
                            compact(stats.tokens.map(|_| stats.peak), &self.prefs.locale),
                            ty::BUTTON,
                            c.text,
                        )),
                ),
        );
        let mut area = col()
            .flex_none()
            .w_full()
            .max_w(px(if short { 520. } else { width }))
            .pt(px(4.))
            .pb(px(8.));
        if short {
            area = area
                .child(
                    label(
                        short_range(period.from, period.to, zh),
                        ty::FIELD_ACTION,
                        c.text,
                    )
                    .h(ty::FIELD_ACTION.leading())
                    .text_center()
                    .mb(px(12.)),
                )
                .child(
                    row()
                        .h(px(16.5))
                        .gap(px(spacing))
                        .mb(px(10.))
                        .children((0..7).map(|i| {
                            label(weekday(i, zh, false), label_style, c.sub)
                                .flex_1()
                                .text_center()
                        })),
                );
        } else {
            let stride = (grid_width + spacing) / weeks as f32;
            let mut months = row()
                .relative()
                .ml(px(if narrow { 22. } else { 38. }))
                .h(px(18.))
                .mb(px(10.));
            for i in 0..period.days() {
                let day = period.at(i);
                let slot = (first + i) / 7;
                if (i == 0 && day.day() <= 14 || day.day() == 1) && slot + 1 < weeks {
                    months = months.child(
                        label(
                            month(day, zh),
                            if narrow { ty::FINE_PRINT } else { ty::META },
                            c.sub,
                        )
                        .absolute()
                        .left(px(slot as f32 * stride))
                        .top_0(),
                    )
                }
            }
            area = area.child(months);
        }
        for y in 0..height {
            let mut cells = row().flex_1().h_full().gap(px(spacing));
            for x in 0..columns {
                let n = if short { y * 7 + x } else { x * 7 + y };
                if n < first || n >= first + period.days() {
                    cells = cells.child(spacer());
                    continue;
                }
                let i = n - first;
                let date = period.at(i);
                let tokens = r.days().get(i).and_then(number);
                let level = tokens.map_or(0, |n| {
                    (4. * n as f64 / stats.peak.max(1) as f64).ceil() as usize
                });
                let bg = if r.days().is_empty() {
                    c.selected
                } else {
                    tint(level, c)
                };
                let chosen = s.selected == i;
                let keyboard = s.cursor == Some(i) && !chosen;
                let radius = if short { 6. } else { 3. };
                let overhang = if short || narrow { 2. } else { 4. };
                let active = !r.days().is_empty();
                cells = cells.child(
                    action(("day", i), cx, move |a, w, cx| {
                        if active {
                            a.stats.selected = i;
                            a.stats.cursor = Some(i);
                            a.focus.focus(w, cx);
                        }
                    })
                    .relative()
                    .flex_1()
                    .h_full()
                    .justify_center()
                    .bg(bg)
                    .rounded(px(radius))
                    .when(active, |v| {
                        v.role(gpui::Role::Button)
                            .aria_label(day_title(date, zh))
                            // Paint in the gap. A border would redistribute the row's width.
                            .hover(move |s| {
                                s.shadow(vec![
                                    BoxShadow::new(px(0.), px(0.), c.sub)
                                        .spread_radius(px(spacing.min(2.))),
                                ])
                            })
                    })
                    .when(short, |v| {
                        v.child(label(
                            date.day().to_string(),
                            ty::CONTROL,
                            if level >= 3 { c.ink } else { c.text },
                        ))
                    })
                    .when(chosen || keyboard, |v| {
                        v.child(
                            div()
                                .absolute()
                                .inset(px(-overhang))
                                .border_2()
                                .border_color(if keyboard { c.info } else { c.text })
                                .rounded(px(radius + overhang)),
                        )
                    })
                    .tooltip(move |_, cx| {
                        cx.new(|_| DayInfo {
                            day: date,
                            tokens,
                            zh,
                            colors: c,
                        })
                        .into()
                    }),
                )
            }
            area = area.child(
                row()
                    .h(px(cell))
                    .when(y > 0, |v| v.mt(px(4.)))
                    .when(!short, |v| {
                        v.child(
                            label(weekday(y, zh, false), label_style, c.sub)
                                .w(px(weekday_width))
                                .mr(px(if narrow { 4. } else { 8. })),
                        )
                    })
                    .child(cells),
            );
        }
        panel = panel.child(row().justify_center().px(px(4.)).child(area));
        panel.child(
            row()
                .h(px(16.5))
                .mt(px(4.))
                .justify_end()
                .gap(px(4.))
                .child(label(tr("less"), ty::NOTE, c.sub))
                .children((0..5).map(|i| div().size(px(12.)).rounded(px(3.)).bg(tint(i, c))))
                .child(label(tr("more"), ty::NOTE, c.sub)),
        )
    }
    pub(super) fn daily(&self, width: f32) -> Div {
        let c = self.colors;
        let s = &self.stats;
        let r = &s.report;
        let day = r.days().get(s.selected).unwrap_or(&Value::Null);
        let m = usage(std::slice::from_ref(day));
        let d = s.period.at(s.selected);
        let date = d
            .format(if self.prefs.locale.starts_with("zh") {
                "%-m月%-d日"
            } else {
                "%b %-d"
            })
            .to_string();
        let gap = if width <= 720. { 10. } else { width * 0.019 };
        let part = || {
            row().gap(px(8.)).h(px(22.)).when(width > 720., |v| {
                v.border_l_1().border_color(c.seam).pl(px(gap))
            })
        };
        let mut line = row()
            .gap(px(gap))
            .flex_wrap()
            .min_h(px(37.5))
            .py(px(6.))
            .child(
                row()
                    .gap(px(8.))
                    .child(icon("calendar-days", 15., c.text))
                    .child(label(date, ty::BODY, c.text)),
            )
            .child(
                part()
                    .child(label(count(number(day)), ty::SECTION, c.text))
                    .child(label(tr("tokenUnit"), ty::BODY, c.text)),
            )
            .child(
                part()
                    .child(icon("message-square", 15., c.text))
                    .child(label(
                        format!(
                            "{} {}",
                            count(r.readings.then_some(m.turns)),
                            tr(if m.turns == 1 {
                                "turnUnit"
                            } else {
                                "turnsUnit"
                            })
                        ),
                        ty::BODY,
                        c.text,
                    )),
            );
        if let Some(f) = m.cache {
            line = line.child(
                part()
                    .child(label(tr("cacheHit"), ty::BODY, c.sub))
                    .child(label(percent(f), ty::ACTION, c.text)),
            )
        }
        if m.cost.is_some() {
            line = line.child(
                part()
                    .child(label(tr("costEstimate"), ty::BODY, c.sub))
                    .child(label(cost(m.cost, &self.prefs.locale), ty::ACTION, c.text)),
            )
        }
        let mut body = surface(c).child(line);
        for (i, device) in r.value["devices"].items().iter().enumerate() {
            let name = if device.s("name").is_empty() {
                tr("thisDevice")
            } else {
                device.s("name").to_owned()
            };
            let n = if device["report"].is_null() {
                tr("unavailable")
            } else {
                count(
                    device["report"]["days"]
                        .items()
                        .get(s.selected)
                        .and_then(number),
                )
            };
            body = body.child(
                row()
                    .mt(px(if i == 0 { 12. } else { 8. }))
                    .border_t_1()
                    .border_color(c.seam)
                    .pt(px(10.))
                    .pb(px(2.))
                    .h(px(31.))
                    .gap(px(8.))
                    .child(icon("monitor", 14., c.sub))
                    .child(label(name, ty::CONTROL, c.sub).flex_1())
                    .child(label(n, ty::CONTROL_ACTION, c.text)),
            )
        }
        body
    }
}
