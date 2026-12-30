//! Board metrics. For local data the board revision covers ledger commits.
//! No monitor requests are needed when both token readings are hidden.
use super::*;
use chrono::{Local, NaiveDate, TimeZone};
use std::{cell::Cell, time::Instant};
const METRICS: [&str; 4] = [
    "monitorUsage",
    "monitorRate",
    "monitorRunning",
    "monitorDelivered",
];
const LABELS: [&str; 4] = ["metricTokens", "metricRate", "metricRunning", "metricDone"];
#[derive(Default)]
pub(super) struct Meter {
    route: String,
    reads: usize,
    loading: bool,
    revision: String,
    ticks: [Cell<Option<(f64, f32, Instant)>>; 4],
    toggle: Option<(usize, Instant)>,
    dial: std::rc::Rc<gpui_base::TransitionState<f32>>,
}
pub(super) fn scope(space: &str, id: &str) -> (String, String) {
    let prefix = format!("workspace/spaces/{}", enc(space));
    let mut query = String::new();
    if !id.is_empty() {
        query.push_str(&format!("&project_id={}", enc(&forms::native_id(id))));
        let device = owner(id);
        if !device.is_empty() {
            query.push_str(&format!("&host_id={}", enc(&device)))
        }
    }
    if let Ok(zone) = iana_time_zone::get_timezone() {
        query.push_str(&format!("&calendar_zone={}", enc(&zone)))
    }
    (prefix, query)
}
pub(super) fn midnight(day: NaiveDate) -> i64 {
    // Some time zones skip midnight during a DST change.
    (0..24)
        .find_map(|hour| {
            Local
                .from_local_datetime(&day.and_hms_opt(hour, 0, 0)?)
                .earliest()
        })
        .map_or(0, |d| d.timestamp_millis())
}
fn dial_ratio(rate: Option<f64>) -> f32 {
    rate.filter(|v| *v > 0.)
        .map_or(0., |v| (v / 120.).sqrt().clamp(0.08, 1.) as f32)
}

fn rate_dial(value: Option<f64>, meter: &Meter, c: Colors) -> impl IntoElement {
    let ratio = dial_ratio(value);
    let dial = meter.dial.clone();
    canvas(
        |_, _, _| (),
        move |b, _, w, cx| {
            let center = b.origin + point(px(9.), px(11.));
            let at = |t: f32, radius: f32| {
                let (sin, cos) = (std::f32::consts::PI * t).sin_cos();
                center - point(px(radius * cos), px(radius * sin))
            };
            let stroke = |width| {
                PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
                    line_width: width,
                    line_cap: LineCap::Round,
                    ..Default::default()
                }))
            };
            let sweep = dial
                .sample(
                    (ratio * 100.).round() / 100.,
                    gpui_base::Transition::new(Duration::from_millis(280))
                        .ease(gpui_base::animation::cubic_bezier(0.22, 1., 0.36, 1.)),
                    w,
                    cx,
                )
                .value;
            let tone = if ratio > 0. { c.work } else { c.muted };
            let track = if ratio > 0. { c.work } else { c.sub };
            for (end, width, color) in [(1., 1.75, track.opacity(0.22)), (sweep, 1.85, c.work)] {
                if end <= 0. {
                    continue;
                }
                let mut arc = stroke(width);
                arc.move_to(at(0., 6.8));
                arc.arc_to(point(px(6.8), px(6.8)), px(0.), false, true, at(end, 6.8));
                if let Ok(path) = arc.build() {
                    w.paint_path(path, color)
                }
            }
            let mut hand = stroke(1.3);
            hand.move_to(center);
            hand.line_to(at(ratio.max(0.08), 4.8));
            if let Ok(path) = hand.build() {
                w.paint_path(path, tone)
            }
            let pivot = Bounds::centered_at(center, size(px(2.7), px(2.7)));
            w.paint_quad(fill(pivot, tone).corner_radii(px(1.35)));
        },
    )
    .w(px(18.))
    .h(px(13.))
    .relative()
    .bottom(px(1.))
}
fn compact(v: f64, locale: &str) -> String {
    short(v, locale, 1)
}
pub(super) fn short(v: f64, locale: &str, precision: usize) -> String {
    let units: &[(f64, &str)] = match locale {
        "zh-CN" => &[(1e8, "亿"), (1e4, "万")],
        "ja" => &[(1e8, "億"), (1e4, "万")],
        "ko" => &[(1e8, "억"), (1e4, "만")],
        _ => &[(1e9, "B"), (1e6, "M"), (1e3, "K")],
    };
    let &(scale, unit) = units
        .iter()
        .find(|(threshold, _)| v >= *threshold)
        .unwrap_or(&(1., ""));
    let number = format!("{:.*}", precision, v / scale);
    let mut number = number
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned();
    if matches!(locale, "fr" | "de" | "es") {
        number = number.replace('.', ",")
    }
    format!("{number}{unit}")
}
fn complete(reading: &Value) -> bool {
    !reading["devices"]
        .items()
        .iter()
        .any(|d| d["available"] == false)
}

impl Cala {
    fn visible_metrics(&self) -> [bool; 4] {
        self.prefs.telemetry.unwrap_or([true, true, false, false])
    }
    pub(super) fn meter_state(&self, state: &mut Value) {
        state["metric_menu"] = json!(self.panel == Some(Panel::Metrics));
        state["metrics"] = json!(
            self.visible_metrics()
                .into_iter()
                .enumerate()
                .map(|(i, on)| usize::from(on) << i)
                .sum::<usize>()
        );
        state["meter_reads"] = json!(self.meter.reads);
    }
    pub(super) fn refresh_meter(&mut self, w: &mut Window, cx: &mut Cx) {
        if !self.visible_metrics()[..2].contains(&true) {
            if !self.meter.route.is_empty() {
                self.queries.remove("today");
                self.meter.route.clear()
            }
            return;
        }
        let today = Local::now().date_naive();
        let (prefix, scope) = scope(&self.prefs.space, &self.prefs.project);
        let route = format!(
            "{prefix}/monitor?from_ms={}&to_ms={}{scope}",
            midnight(today),
            midnight(today.succ_opt().unwrap())
        );
        let rev = self.board.data.s("revision");
        if self.meter.route != route {
            self.queries.remove("today");
            self.meter.ticks = Default::default();
            self.meter.route = route.clone();
        } else if self.meter.loading || (!rev.is_empty() && self.meter.revision == rev) {
            return;
        }
        self.meter.loading = true;
        self.meter.revision.clear();
        let revision = rev.to_owned();
        self.meter.reads += 1;
        self.latest_job(
            "today",
            w,
            cx,
            move |core| core.get(&route),
            move |a, result, _, cx| {
                a.meter.loading = false;
                // Only a complete reading can mark this revision as seen. The
                // previous reading is valid until the day or project changes.
                if let Ok(value) = result
                    && complete(&value)
                {
                    a.meter.revision = revision;
                    a.queries.insert("today".into(), value);
                }
                cx.notify()
            },
        );
    }
    fn meter_value(&self, index: usize) -> Option<f64> {
        match index {
            0 => self.data("today")["total_tokens"].as_f64(),
            1 => self.data("today")["output_tokens_per_second"].as_f64(),
            2 => Some(self.board_layout.topic_count(1) as f64),
            _ => Some(self.board_layout.topic_count(2) as f64),
        }
    }
    fn metric_number(&self, index: usize) -> String {
        self.meter_value(index)
            .map_or_else(|| "—".into(), |v| compact(v, &self.prefs.locale))
    }
    fn metric_glyph(&self, i: usize) -> Div {
        let c = self.colors;
        let value = self.meter_value(i);
        let active = value.is_some_and(|n| n > 0.);
        let mut v = row()
            .w(px(if i == 1 { 18. } else { 16. }))
            .flex_none()
            .justify_center();
        if i == 1 {
            v = v.child(rate_dial(value, &self.meter, c));
        } else if i == 2 {
            let color = if active { c.work } else { c.sub };
            for h in [8., 14., 6.] {
                v = v.child(
                    div()
                        .w(px(2.))
                        .h(px(h))
                        .bg(color)
                        .rounded_full()
                        .mx(px(1.25)),
                )
            }
        } else {
            v = v.child(if i == 3 {
                icon("circle-check", 14., if active { c.done } else { c.sub })
            } else {
                icon("token-stack", 16., c.sub)
            })
        }
        v
    }
    fn toolbar_reading(&self, i: usize, w: &mut Window, cx: &Cx) -> Div {
        let value = self.meter_value(i);
        let c = self.colors;
        let last = &self.meter.ticks[i];
        let before = last.get();
        let active = value.is_some_and(|v| v > 0.);
        if value != before.map(|v| v.0) {
            last.set(value.map(|v| {
                (
                    v,
                    before.map_or(0., |(n, ..)| if n < v { 3. } else { -2. }),
                    Instant::now(),
                )
            }))
        }
        let mut item = label(
            self.metric_number(i),
            12.,
            if i == 3 && active {
                c.done
            } else if i == 2 && active {
                c.work
            } else {
                c.sub
            },
        )
        .font_weight(FontWeight::MEDIUM)
        .flex_none();
        if !cx.reduce_motion()
            && let Some((_, amount, t)) = last.get()
            && amount != 0.
        {
            let progress = (t.elapsed().as_secs_f32() / 0.24).min(1.);
            if progress < 1. {
                let left = (1. - progress).powi(3);
                item = item
                    .relative()
                    .top(px(left * amount))
                    .opacity(1. - left * 0.55);
                w.request_animation_frame();
            }
        }
        item
    }
    pub(super) fn meter_bar(&self, w: &mut Window, cx: &Cx) -> Div {
        let c = self.colors;
        let mut bar = row().gap(px(4.)).pb(px(2.)).overflow_hidden();
        let mut n = 0;
        for (i, show) in self.visible_metrics().iter().enumerate() {
            if !show {
                continue;
            }
            let title = format!(
                "{} · {}",
                tr(METRICS[i]),
                tr(if self.meter_value(i).is_some() {
                    "monitorScope"
                } else {
                    "monitorNoTelemetry"
                })
            );
            let caption = label(tr(LABELS[i]), 12., c.sub).flex_none();
            let value = self.toolbar_reading(i, w, cx);
            let cell = row()
                .id(("metric-cell", i))
                .flex_none()
                .px(px(6.))
                .h(px(30.))
                .gap(px(5.))
                .rounded(px(6.))
                .tooltip(move |w, cx| {
                    gpui_component::tooltip::Tooltip::new(title.clone()).build(w, cx)
                })
                .when(i == 0, |v| {
                    v.key_button(c.focus())
                        .aria_label(tr(METRICS[i]))
                        .cursor_pointer()
                        .hover(move |s| s.bg(c.selected))
                        .on_click(cx.listener(|a, _, w, cx| a.go(Page::Stats, w, cx)))
                })
                .child(self.metric_glyph(i));
            let cell = if i == 0 {
                cell.child(caption).child(value)
            } else {
                cell.child(value).child(caption)
            };
            if n > 0 {
                bar = bar.child(divider(c))
            }
            bar = bar.child(cell);
            n += 1
        }
        row().gap(px(4.)).child(bar).child(
            trigger("metric-options", cx, |a, w, cx| {
                a.popup.option = None;
                a.show(Panel::Metrics, w, cx)
            })
            .aria_label(tr("monitorConfigure"))
            .size(px(36.))
            .flex_none()
            .justify_center()
            .rounded(px(8.))
            .hover(move |s| s.bg(c.selected))
            .when(self.panel == Some(Panel::Metrics), |v| {
                v.bg(c.info.opacity(0.12))
                    .border_1()
                    .border_color(c.info.opacity(0.32))
            })
            .child(icon(
                "sliders-horizontal",
                16.,
                if self.panel == Some(Panel::Metrics) {
                    c.accent
                } else {
                    c.sub
                },
            )),
        )
    }
    fn flip_meter(&mut self, i: usize, w: &mut Window, cx: &mut Cx) {
        let mut enabled = self.visible_metrics();
        enabled[i] = !enabled[i];
        self.prefs.telemetry = Some(enabled);
        self.prefs.save();
        self.meter.toggle = Some((i, Instant::now()));
        if i < 2 {
            self.refresh_meter(w, cx)
        }
        cx.notify()
    }
    pub(super) fn meter_key(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Cx) -> bool {
        if self.panel != Some(Panel::Metrics) {
            return false;
        }
        let i = self.popup.option;
        self.popup.option = match k.key.as_str() {
            "up" => Some(i.map_or(3, |i| (i + 3) % 4)),
            "tab" if k.modifiers.shift => Some(i.map_or(3, |i| (i + 3) % 4)),
            "tab" | "down" => Some(i.map_or(0, |i| (i + 1) % 4)),
            "home" => Some(0),
            "end" => Some(3),
            "enter" | "space" => {
                self.flip_meter(i.unwrap_or(0), w, cx);
                i
            }
            _ => return false,
        };
        true
    }

    pub(super) fn meter_menu(&self, w: &mut Window, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let mut menu = popup("wm-config", 304., c)
            .border_color(c.seam)
            .max_w(px(304.))
            .gap_0()
            .p(px(10.))
            .pb(px(12.))
            .rounded(px(16.))
            .overflow_y_scroll()
            .max_h((w.viewport_size().height - px(130.)).max(px(100.)))
            .child(
                row()
                    .h(px(43.))
                    .flex_none()
                    .pl(px(8.))
                    .pr(px(8.))
                    .pb(px(9.))
                    .gap(px(8.))
                    .border_b_1()
                    .border_color(c.seam)
                    .child(icon("sliders-horizontal", 16., c.accent))
                    .child(strong(tr("toolbarMetrics"), 13., c.text).flex_1())
                    .child(
                        tool("close-meters", "x", c, cx, Self::back)
                            .tool_label(tr("close"))
                            .size(px(26.)),
                    ),
            );
        for (j, group) in ["tokenMetrics", "workMetrics"].into_iter().enumerate() {
            menu = menu.child(
                row()
                    .flex_none()
                    .pl(px(8.))
                    .gap(px(8.))
                    .h(px(if j == 0 { 32.5 } else { 42.5 }))
                    .pb(px(if j == 0 { 1. } else { 3. }))
                    .child(strong(tr(group), 11., c.sub))
                    .when(j == 1, |v| v.child(separator(c).flex_1())),
            );
            for (i, key) in METRICS.iter().enumerate().skip(j * 2).take(2) {
                let on = self.visible_metrics()[i];
                let mut t = if on { 1. } else { 0. };
                if let Some((index, time)) = self.meter.toggle
                    && i == index
                    && !cx.reduce_motion()
                {
                    let x = time.elapsed().as_secs_f32() / 0.18;
                    if x < 1. {
                        let rem = (1. - x).powi(3);
                        t = if on { 1. - rem } else { rem };
                        w.request_animation_frame()
                    }
                }
                let control = row()
                    .flex_none()
                    .w(px(34.))
                    .h(px(20.))
                    .rounded_full()
                    .bg(if on { c.accent } else { c.text.opacity(0.18) })
                    .child(
                        div()
                            .ml(px(2.5 + t * 14.))
                            .size(px(15.))
                            .rounded_full()
                            .bg(gpui::white())
                            .shadow_sm(),
                    );
                menu = menu.child(
                    action(("metric-option", i), cx, move |a, w, cx| {
                        a.flip_meter(i, w, cx)
                    })
                    .h(px(38.))
                    .flex_none()
                    .px(px(8.))
                    .rounded(px(8.))
                    .gap(px(10.))
                    .when(self.popup.option == Some(i), |v| v.bg(c.selected))
                    .hover(move |s| s.bg(c.selected))
                    .child(self.metric_glyph(i).w(px(20.)))
                    .child(
                        label(tr(key), 12., c.text)
                            .line_height(px(18.))
                            .pl(px(0.5))
                            .flex_1(),
                    )
                    .child(label(self.metric_number(i), 11., c.sub))
                    .child(control),
                )
            }
        }
        menu
    }
}
#[cfg(test)]
mod tests {
    use super::{compact, complete, scope};
    use serde_json::json;
    #[test]
    fn rate_dial_is_idle_at_zero_and_saturates_at_120() {
        use super::dial_ratio;
        assert_eq!(dial_ratio(None), 0.);
        assert_eq!(dial_ratio(Some(0.)), 0.);
        assert_eq!(dial_ratio(Some(0.1)), 0.08);
        assert_eq!(dial_ratio(Some(30.)), 0.5);
        assert_eq!(dial_ratio(Some(149.)), 1.);
    }
    #[test]
    fn workspace_subtotal_is_not_a_completed_revision() {
        assert!(!complete(
            &json!({"total_tokens":80,"devices":[{"available":true},{"available":false}]})
        ));
        assert!(complete(
            &json!({"total_tokens":0,"devices":[{"available":true}]})
        ));
        assert!(complete(&json!({"total_tokens":null})));
    }
    #[test]
    fn scope_splits_host_from_project() {
        let (prefix, query) = scope("personal", r#"["h","p/1"]"#);
        assert_eq!(prefix, "workspace/spaces/personal");
        assert!(query.contains("&project_id=p%2F1&host_id=h"));
        assert_eq!(compact(11498., "zh-CN"), "1.1万");
        assert_eq!(compact(0., "en"), "0");
    }
}
