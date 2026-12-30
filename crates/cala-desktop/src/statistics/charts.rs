use super::*;
use std::f32::consts::{FRAC_PI_2, TAU};
fn series_color(i: usize, c: Colors) -> Hsla {
    match i {
        0 => tint(4, c),
        1..=5 => rgb([0x29b5a4, 0x76c9e2, 0xf1ae61, 0xc681c7, 0x8b99b2][i - 1]).into(),
        _ => hsla((i as f32 * 137.5 / 360.).fract(), 0.54, 0.57, 1.),
    }
}
fn ring(slices: Vec<(f32, Hsla)>, c: Colors) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, w, _| {
            let diameter = b.size.width;
            let centre = b.center();
            let radius = diameter * 0.433;
            let at = |t: f32| {
                let radians = TAU * t - FRAC_PI_2;
                centre + point(radius * radians.cos(), radius * radians.sin())
            };
            let mut start = 0.;
            if slices.len() < 2 {
                let color = slices.first().map_or_else(|| tint(0, c), |s| s.1);
                w.paint_quad(fill(b, color).corner_radii(diameter * 0.5));
                w.paint_quad(
                    fill(b.inset(diameter * 0.134), c.card).corner_radii(diameter * 0.366),
                );
                return;
            }
            for (part, color) in slices {
                let mut path = PathBuilder::stroke(diameter * 0.134);
                path.move_to(at(start));
                let count = (part * 128.).ceil().max(2.) as usize;
                for j in 1..=count {
                    path.line_to(at(start + part * (j as f32 / count as f32)))
                }
                if let Ok(path) = path.build() {
                    w.paint_path(path, color)
                }
                start += part;
            }
        },
    )
    .absolute()
    .inset_0()
}
fn empty(zero: bool, c: Colors) -> Div {
    row().h(px(146.)).justify_center().child(label(
        if zero { tr("noActivity") } else { "—".into() },
        ty::BODY,
        c.sub,
    ))
}
fn trend_bars(days: &[Value], period: Period) -> Vec<(Date, Date, Option<i64>)> {
    let mut bars = Vec::new();
    let mut i = 0;
    while i < days.len() {
        let first = period.at(i);
        let mut j = i + 1;
        if days.len() > 42 {
            while j < days.len() && period.at(j).month() == first.month() {
                j += 1
            }
        }
        bars.push((first, period.at(j - 1), total(&days[i..j])));
        i = j
    }
    bars
}
impl Cala {
    pub(super) fn trend(&self, cx: &Cx) -> Div {
        let c = self.colors;
        let s = &self.stats;
        let days = s.report.days();
        let bars = trend_bars(days, s.period);
        let locale = &self.prefs.locale;
        let zh = locale.starts_with("zh");
        let mut head = row()
            .h(px(38.))
            .gap(px(8.))
            .mb(px(16.))
            .child(section_heading("tokenActivity", c))
            .child(spacer());
        if let Some((from, to, x)) = s.hover.and_then(|i| bars.get(i)) {
            head = head.child(label(
                format!("{} · {}", calendar::short_range(*from, *to, zh), count(*x)),
                ty::META,
                c.sub,
            ))
        }
        let panel = surface(c).h(px(236.)).child(head);
        let peak = bars.iter().filter_map(|b| b.2).max().unwrap_or_default();
        if peak < 1 {
            return panel.child(empty(
                !days.is_empty() && days.iter().all(|d| number(d) == Some(0)),
                c,
            ));
        }
        let scale = col().h(px(130.)).justify_between().items_end().children(
            [peak, (peak + 1) / 2, 0]
                .into_iter()
                .map(|n| label(compact(Some(n), locale), ty::META, c.sub)),
        );
        let mut plot = row()
            .flex_1()
            .relative()
            .h(px(114.))
            .mt(px(8.))
            .border_y_1()
            .border_color(c.seam)
            .child(
                canvas(
                    |_, _, _| (),
                    move |b, _, w, _| {
                        let mut path = PathBuilder::stroke(px(1.)).dash_array(&[px(3.), px(2.)]);
                        path.move_to(point(b.left(), b.center().y));
                        path.line_to(point(b.right(), b.center().y));
                        if let Ok(path) = path.build() {
                            w.paint_path(path, c.seam)
                        }
                    },
                )
                .absolute()
                .inset_0(),
            );
        let step = bars.len().div_ceil(7);
        for (i, (day, _, value)) in bars.iter().enumerate() {
            let active = s.hover == Some(i);
            let h = value
                .filter(|n| *n > 0)
                .map(|n| (n as f32 / peak as f32).max(0.02));
            let x = if days.len() > 42 {
                calendar::month(*day, zh)
            } else {
                day.day().to_string()
            };
            plot = plot.child(
                action(("bar", i), cx, move |a, _, _| a.stats.hover = Some(i))
                    .relative()
                    .on_hover(cx.listener(move |a, over: &bool, _, cx| {
                        if *over {
                            a.stats.hover = Some(i)
                        } else if a.stats.hover == Some(i) {
                            a.stats.hover = None
                        }
                        cx.notify()
                    }))
                    .flex_1()
                    .h_full()
                    .items_end()
                    .justify_center()
                    .rounded(px(4.))
                    .when(active, |v| v.bg(c.selected))
                    .when_some(h, |v, h| {
                        v.child(
                            div()
                                .w(relative(0.66))
                                .max_w(px(32.))
                                .h(relative(h))
                                .rounded_t(px(4.))
                                .bg(linear_gradient(
                                    180.,
                                    linear_color_stop(tint(4, c), 0.),
                                    linear_color_stop(tint(3, c), 1.),
                                )),
                        )
                    })
                    .when(
                        i + 1 == bars.len() || i % step == 0 && bars.len() - i > step,
                        |v| {
                            v.child(
                                label(x, ty::META, c.sub)
                                    .absolute()
                                    .top(px(119.))
                                    .w(px(44.))
                                    .text_center(),
                            )
                        },
                    ),
            )
        }
        panel.child(
            row()
                .items_start()
                .gap(px(12.))
                .h(px(146.))
                .child(scale)
                .child(plot),
        )
    }
    pub(super) fn distribution(&self, width: f32, cx: &Cx) -> Div {
        let c = self.colors;
        let s = &self.stats;
        let locale = &self.prefs.locale;
        let total = s.report.summary.tokens;
        let groups = &s.report.groups[usize::from(s.model)];
        let mut toggle = row()
            .h(px(40.))
            .p(px(4.))
            .gap(px(2.))
            .rounded(px(12.))
            .border_1()
            .border_color(c.seam);
        for model in [false, true] {
            let active = model == s.model;
            toggle = toggle.child(
                action(
                    if model { "by-model" } else { "by-agent" },
                    cx,
                    move |a, _, _| a.stats.model = model,
                )
                .h_full()
                .px(px(12.))
                .rounded(px(8.))
                .hover(move |v| v.bg(c.weak))
                .when(active, |v| v.bg(c.selected))
                .child(
                    label(
                        tr(if model { "modelLabel" } else { "agentLabel" }),
                        ty::INLINE,
                        if active { c.info } else { c.text },
                    )
                    .when(active, |v| v.font_weight(ty::ACTION_WEIGHT)),
                ),
            )
        }
        let view = surface(c).h(px(236.)).child(
            row()
                .mb(px(16.))
                .child(section_heading("tokenDistribution", c))
                .child(spacer())
                .child(toggle),
        );
        if groups.is_empty() {
            return view.child(empty(total == Some(0), c));
        }
        let mut slices = Vec::new();
        let mut legends = col()
            .id(if s.model { "models" } else { "agents" })
            .flex_1()
            .max_h(px(146.))
            .overflow_y_scroll();
        for (i, (key, n)) in groups.iter().enumerate() {
            let color = series_color(i, c);
            let share = (*n)
                .zip(total)
                .and_then(|(v, t)| (t > 0).then_some(v as f64 / t as f64));
            if let Some(r) = share.filter(|r| *r > 0.) {
                slices.push((r as f32, color))
            }
            let name = if key.is_empty() {
                tr("unknown")
            } else if s.model {
                key.clone()
            } else {
                agent_name(key).into()
            };
            let hint = format!("{} · {}", name, count(*n));
            legends = legends.child(
                row()
                    .id(("item", i))
                    .h(px(36.))
                    .flex_none()
                    .gap(px(8.))
                    .when(i > 0, |v| v.border_t_1().border_color(c.seam))
                    .child(div().size(px(9.)).flex_none().rounded(px(3.)).bg(color))
                    .child(label(name, ty::FIELD, c.text).flex_1())
                    .when(width > 540., |v| {
                        v.child(label(compact(*n, locale), ty::NOTE, c.sub))
                    })
                    .child(
                        label(
                            share.map_or_else(|| "—".into(), percent),
                            ty::FIELD_ACTION,
                            c.text,
                        )
                        .text_right()
                        .min_w(px(52.)),
                    )
                    .tooltip(move |w, cx| {
                        gpui_component::tooltip::Tooltip::new(hint.clone()).build(w, cx)
                    }),
            )
        }
        let diameter = ((if width <= 850. {
            width
        } else {
            (width - 16.) / 2.1
        } - 42.)
            * 0.36)
            .clamp(70., 142.);
        let donut = col()
            .relative()
            .size(px(diameter))
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(4.))
            .child(ring(slices, c))
            .child({
                let size = (0.0165 * width).clamp(14., 20.);
                label(compact(total, locale), ty::ring_total(size), c.text)
            })
            .child(label(tr("tokenUnit"), ty::NOTE, c.sub));
        view.child(
            row()
                .h(px(146.))
                .gap(px((width * 0.02).clamp(12., 32.)))
                .child(donut)
                .child(legends),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn months() {
        let period = Period::new(4, Date::from_ymd_opt(2024, 3, 1).unwrap());
        let days = vec![json!({"turns":1,"total_tokens":1}); period.days()];
        let series = trend_bars(&days, period);
        assert_eq!(
            series.iter().map(|b| b.2.unwrap()).collect::<Vec<_>>(),
            [31, 29, 1]
        );
    }
}
