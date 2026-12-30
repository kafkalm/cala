//! Scope and dates belong to the report, independently of the board. Both
//! distribution views use the same set of per-device readings.
use super::*;
use chrono::{Datelike, Days, Local, Months, NaiveDate as Date};
use gpui_component::scroll::Scrollbar;
use std::time::Instant;
mod brief;
mod calendar;
mod charts;
mod filters;
pub(super) use brief::Brief;
const PRESETS: [&str; 7] = [
    "today",
    "lastSevenDays",
    "lastThirtyDays",
    "thisMonth",
    "thisYear",
    "lastYear",
    "customRange",
];
fn today() -> Date {
    Local::now().date_naive()
}

#[derive(Copy, Clone, PartialEq, Eq)]
struct Period {
    from: Date,
    to: Date,
    preset: usize,
}
impl Period {
    fn new(preset: usize, now: Date) -> Self {
        let january = now.with_ordinal(1).unwrap();
        let from = match preset {
            1 => now - Days::new(6),
            2 => now - Days::new(29),
            3 => now.with_day(1).unwrap(),
            4 => january,
            5 => january - Months::new(12),
            _ => now,
        };
        Self {
            from,
            to: if preset == 5 {
                january - Days::new(1)
            } else {
                now
            },
            preset,
        }
    }
    fn days(self) -> usize {
        (self.to - self.from).num_days() as usize + 1
    }
    fn at(self, index: usize) -> Date {
        self.from + Days::new(index as u64)
    }
    fn route(self, space: &str, project: &str) -> String {
        let (prefix, scope) = telemetry::scope(space, project);
        let boundaries = (0..=self.days())
            .map(|i| telemetry::midnight(self.at(i)).to_string())
            .collect::<Vec<_>>()
            .join(",");
        format!("{prefix}/token-activity?group_by=none&boundaries_ms={boundaries}{scope}")
    }
    fn full(self, zh: bool) -> String {
        let f = if zh { "%Y/%-m/%-d" } else { "%b %-d, %Y" };
        if self.from == self.to {
            self.from.format(f).to_string()
        } else {
            format!("{} – {}", self.from.format(f), self.to.format(f))
        }
    }
}
impl Default for Period {
    fn default() -> Self {
        Self::new(4, today())
    }
}
pub(super) fn count(n: Option<i64>) -> String {
    let Some(n) = n else { return "—".into() };
    let s = n.to_string();
    let mut value = String::new();
    for (i, d) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            value.push(',')
        }
        value.push(d)
    }
    value
}
fn percent(x: f64) -> String {
    format!("{}%", format!("{:.1}", x * 100.).trim_end_matches(".0"))
}
fn compact(n: Option<i64>, locale: &str) -> String {
    n.map_or_else(|| "—".into(), |n| telemetry::short(n as f64, locale, 2))
}
fn cost(n: Option<f64>, locale: &str) -> String {
    let Some(n) = n else { return "—".into() };
    if n > 0. && n < 0.01 {
        "<$0.01".into()
    } else if n >= 1000. {
        format!("\u{24}{}", telemetry::short(n, locale, 2))
    } else {
        format!("\u{24}{n:.2}")
    }
}
fn number(v: &Value) -> Option<i64> {
    v["total_tokens"].as_i64()
}
// An idle day's zero cannot fill a missing reading on an active day.
fn total(days: &[Value]) -> Option<i64> {
    let active = days.iter().any(|d| d.n("turns") > 0);
    days.iter()
        .filter(|day| !active || day.n("turns") > 0)
        .filter_map(number)
        .reduce(|a, b| a + b)
}
#[derive(Default)]
struct Usage {
    tokens: Option<i64>,
    turns: i64,
    cache: Option<f64>,
    cost: Option<f64>,
    peak: i64,
    active: usize,
}
fn usage(days: &[Value]) -> Usage {
    let mut summary = Usage {
        tokens: total(days),
        ..Default::default()
    };
    let (mut input, mut cached) = (0, 0);
    for day in days {
        let n = day.n("total_tokens");
        if n > 0 {
            summary.active += 1;
            summary.peak = summary.peak.max(n)
        }
        let turns = day.n("turns");
        if turns == 0 {
            continue;
        }
        summary.turns += turns;
        input += day.n("cache_input_tokens");
        cached += day.n("cached_input_tokens");
        if let Some(cost) = day["cost_usd"].as_f64() {
            *summary.cost.get_or_insert(0.) += cost
        }
    }
    if input > 0 {
        summary.cache = Some(cached as f64 / input as f64)
    }
    if summary.turns == 0 && days.iter().any(|d| d["cost_usd"].as_f64() == Some(0.)) {
        summary.cost = Some(0.)
    }
    summary
}
#[derive(Default)]
struct Report {
    value: Value,
    summary: Usage,
    readings: bool,
    offline: usize,
    groups: [Vec<(String, Option<i64>)>; 2],
}
impl Report {
    fn new(value: Value) -> Self {
        let mut totals = [HashMap::<String, Option<i64>>::new(), HashMap::new()];
        let mut offline = 0;
        let mut readings = false;
        for device in value["devices"].items() {
            if device["report"].is_null() {
                offline += 1;
                continue;
            }
            readings = true;
            for day in device["report"]["days"].items() {
                if day.n("turns") == 0 && day.n("total_tokens") == 0 {
                    continue;
                }
                for row in day["breakdown"]
                    .as_array()
                    .map_or(std::slice::from_ref(day), |v| v.as_slice())
                {
                    for (i, key) in ["agent", "model"].into_iter().enumerate() {
                        let sum = totals[i].entry(row.s(key).into()).or_default();
                        if let Some(n) = number(row) {
                            *sum.get_or_insert(0) += n
                        }
                    }
                }
            }
        }
        let groups = totals.map(|t| {
            let mut entries = t.into_iter().collect::<Vec<_>>();
            entries.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            entries
        });
        Self {
            summary: usage(value["days"].items()),
            value,
            groups,
            offline,
            readings,
        }
    }
    fn days(&self) -> &[Value] {
        self.value["days"].items()
    }
}
#[derive(Default)]
pub(super) struct Statistics {
    period: Period,
    project: String,
    name: String,
    request: u64,
    revision: i64,
    stale_since: Option<Instant>,
    loading: bool,
    error: String,
    details: bool,
    report: Report,
    model: bool,
    selected: usize,
    cursor: Option<usize>,
    hover: Option<usize>,
    search: Option<Entity<InputState>>,
    choices: ScrollHandle,
    option: Option<usize>,
    draft: Option<filters::Range>,
    scroll: ScrollHandle,
}
fn surface(c: Colors) -> Div {
    col()
        .flex_none()
        .px(px(20.))
        .py(px(16.))
        .border_1()
        .rounded(px(16.))
        .border_color(if c.dark { c.seam } else { rgb(0xe2e2e3).into() })
        .bg(c.card)
}
fn section_heading(key: &str, c: Colors) -> Div {
    label(tr(key), ty::SECTION, c.text)
}
fn tint(level: usize, c: Colors) -> Hsla {
    let colors = if c.dark {
        [0x333542, 0x49476d, 0x6761a0, 0x9387d7, 0xb5a3fa]
    } else {
        [0xedeff3, 0xd0d9e9, 0xa0b1cf, 0x62769d, 0x465987]
    };
    rgb(colors[level.min(4)]).into()
}
pub(super) fn selected(c: Colors) -> Hsla {
    if c.dark {
        c.selected
    } else {
        rgb(0xd7d9de).into()
    }
}

// Topic totals already include their child tasks. Only the open report
// needs this comparison, including corrections when a round completes.
fn usage_revision(board: &Value) -> i64 {
    board["topics"]
        .items()
        .iter()
        .map(|t| t["usage"].n("total_tokens"))
        .sum()
}
impl Statistics {
    fn refresh_due(&mut self, day: Date, board: &Value, now: Instant) -> bool {
        if self.loading {
            return false;
        }
        if self.period.preset != 6 && self.period != Period::new(self.period.preset, day) {
            return true;
        }
        if !self.error.is_empty() || self.period.to != day || self.revision == usage_revision(board)
        {
            self.stale_since = None;
            return false;
        }
        now.duration_since(*self.stale_since.get_or_insert(now)) >= Duration::from_secs(4)
    }
}
impl Cala {
    pub(crate) fn poll_usage(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.page == Page::Stats
            && self
                .stats
                .refresh_due(today(), &self.board.data, Instant::now())
        {
            self.reload_stats(w, cx);
        }
        if self.brief.visible && self.panel.is_none() {
            self.poll_brief(w, cx)
        }
        self.retry_settings_quota(w, cx);
    }

    pub(super) fn stats_state(&self, v: &mut Value) {
        let s = &self.stats;
        v["statistics"] = json!(self.page == Page::Stats);
        v["token_brief"] = json!(self.brief.visible);
        if self.page != Page::Stats {
            return;
        }
        v["report_days"] = json!(s.report.days().len());
        v["report_range"] = json!(self.panel == Some(Panel::StatRange));
        v["report_projects"] = json!(self.panel == Some(Panel::StatProjects));
        v["report_groups"] = json!(s.report.groups[usize::from(s.model)].len());
        v["report_model"] = json!(s.model);
        v["report_project"] = json!(s.name);
        v["report_custom"] = json!(s.period.preset == 6);
        v["report_token"] = json!(s.report.summary.tokens);
        v["report_turns"] = json!(s.report.summary.turns);
        v["report_load"] = json!(s.loading);
        v["report_refresh"] = json!(s.request);
        v["report_error"] = json!(!s.error.is_empty());
        v["report_selection"] = json!(s.selected);
        v["report_cursor"] = json!(s.cursor);
        v["report_offline"] = json!(s.report.offline);
    }
    pub(super) fn start_stats(&mut self, w: &mut Window, cx: &mut Cx) {
        let project = self.prefs.project.clone();
        let name = if !project.is_empty() && project == self.space().s("inspiration_id") {
            tr("inspiration")
        } else {
            self.board.project(&project).s("name").to_owned()
        };
        let period = Period::default();
        self.stats = Statistics {
            period,
            project,
            name,
            request: self.stats.request,
            selected: period.days() - 1,
            ..Default::default()
        };
        self.reload_stats(w, cx)
    }
    pub(super) fn leave_stats(&mut self) {
        self.stats = Statistics {
            request: self.stats.request + 1,
            ..Default::default()
        }
    }
    fn reload_stats(&mut self, w: &mut Window, cx: &mut Cx) {
        let s = &mut self.stats;
        let range = if s.period.preset == 6 {
            s.period
        } else {
            Period::new(s.period.preset, today())
        };
        if s.period != range {
            s.period = range;
            s.selected = s.selected.min(range.days() - 1);
            s.report = Report::default()
        }
        s.revision = usage_revision(&self.board.data);
        s.stale_since = None;
        s.request += 1;
        s.loading = true;
        s.error.clear();
        s.hover = None;
        s.details = false;
        let request = s.request;
        let route = s.period.route(&self.prefs.space, &s.project);
        self.job(
            w,
            cx,
            move |core| Ok(Report::new(core.get(&route)?)),
            move |a, result, _, cx| {
                let s = &mut a.stats;
                if s.request != request || a.page != Page::Stats {
                    return;
                }
                s.loading = false;
                match result {
                    Ok(report) => s.report = report,
                    Err(e) => s.error = e.to_string(),
                }
                cx.notify()
            },
        )
    }
    fn redo_stats(&mut self, w: &mut Window, cx: &mut Cx) {
        if !self.stats.loading {
            self.reload_stats(w, cx)
        }
    }
    fn overview(&self, width: f32) -> Div {
        let c = self.colors;
        let s = &self.stats;
        let m = &s.report.summary;
        let locale = &self.prefs.locale;
        let turns = s.report.readings.then_some(m.turns);
        let items = [
            ("totalTokens", compact(m.tokens, locale), count(m.tokens)),
            ("turns", compact(turns, locale), count(turns)),
            (
                "cacheHit",
                m.cache.map_or_else(|| "—".into(), percent),
                String::new(),
            ),
            ("costEstimate", cost(m.cost, locale), String::new()),
        ];
        let narrow = width <= 850.;
        let small = width <= 540.;
        let mut view = col()
            .flex_none()
            .gap(px(12.))
            .rounded(px(14.))
            .border_1()
            .border_color(c.seam)
            .p(px(16.))
            .px(px(if narrow { 16. } else { 24. }))
            .bg(c.panel);
        for cols in items.chunks(if small { 2 } else { 4 }) {
            let slot = if narrow { 10. } else { 24. };
            let pad = if narrow { 16. } else { 24. };
            let cell = (width - pad * 2. - 2. - slot * (cols.len() - 1) as f32) / cols.len() as f32;
            let mut line = row().h(px(if narrow { 50. } else { 57.5 })).gap(px(slot));
            for (i, (key, value, tooltip)) in cols.iter().enumerate() {
                let hint = tooltip.clone();
                let loading = s.loading && s.report.days().is_empty();
                line = line.child(
                    col()
                        .id(*key)
                        .w(px(cell))
                        .flex_none()
                        .h_full()
                        .gap(px(4.))
                        .when(i > 0, |v| {
                            v.border_l_1().border_color(c.seam).pl(px(if narrow {
                                12.
                            } else {
                                24.
                            }))
                        })
                        .child(label(
                            tr(key),
                            if width < 720. {
                                ty::STAT_NOTE
                            } else {
                                ty::FIELD
                            },
                            c.sub,
                        ))
                        .when(!loading, |v| {
                            v.child(label(
                                value.to_owned(),
                                if narrow {
                                    ty::STAT_COMPACT
                                } else {
                                    ty::STAT_TOTAL
                                },
                                c.text,
                            ))
                        })
                        .when(loading, |v| {
                            v.child(
                                div()
                                    .w(px(65.))
                                    .my(px(4.))
                                    .h(px(24.))
                                    .rounded(px(5.))
                                    .bg(c.weak),
                            )
                        })
                        .when(!hint.is_empty(), |v| {
                            v.tooltip(move |w, cx| {
                                gpui_component::tooltip::Tooltip::new(hint.clone()).build(w, cx)
                            })
                        }),
                );
            }
            view = view.child(line)
        }
        view
    }
    pub(super) fn stats_view(&self, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let s = &self.stats;
        // Unlike lists with thin scrollbars, the report uses the system width.
        let gutter = if cx.should_auto_hide_scrollbars() {
            0.
        } else {
            15.
        };
        let width = (self.stage_width(w) - 68. - gutter).min(1280.);
        let mut body = col()
            .flex_none()
            .w_full()
            .max_w(px(1280.))
            .gap(px(16.))
            .child(
                row()
                    .gap(px(12.))
                    .h(px(36.))
                    .child(
                        tool("close-stats", "x", c, cx, |a, w, cx| {
                            a.go(Page::Board, w, cx)
                        })
                        .tool_label(tr("close"))
                        .rounded(px(9.))
                        .w(px(34.))
                        .h_full()
                        .bg(c.card)
                        .border_1()
                        .border_color(c.line),
                    )
                    .child(label(tr("tokenStatistics"), ty::PAGE, c.text))
                    .child(spacer())
                    .child(
                        tool("refresh-stats", "refresh-cw", c, cx, Self::redo_stats)
                            .tool_label(tr("refreshStatistics"))
                            .size(px(36.))
                            .rounded(px(9.))
                            .border_1()
                            .border_color(c.seam)
                            .bg(c.card)
                            .when(s.loading, |v| v.opacity(0.5)),
                    ),
            )
            .child(self.stat_filters(cx).mt(px(-4.)));
        if !s.error.is_empty() {
            body = body.child(
                col()
                    .gap(px(8.))
                    .child(
                        row()
                            .gap(px(9.))
                            .child(label(tr("statisticsUnavailable"), ty::BODY, c.red))
                            .child(button(
                                "retry-stats",
                                tr("retry"),
                                false,
                                c,
                                cx,
                                Self::redo_stats,
                            ))
                            .child(
                                action("toggle-details", cx, |a, _, _| {
                                    a.stats.details = !a.stats.details
                                })
                                .child(label(
                                    tr("details"),
                                    ty::BODY,
                                    c.sub,
                                )),
                            ),
                    )
                    .when(s.details, |v| {
                        v.child(label(s.error.clone(), ty::BODY, c.sub))
                    }),
            )
        }
        let mut charts = div()
            .flex()
            .gap(px(16.))
            .flex_none()
            .when(width <= 850., |v| v.flex_col());
        let left = if width <= 850. {
            width
        } else {
            (width - 16.) * 1.1 / 2.1
        };
        charts = charts.child(self.trend(cx).w(px(left))).child(
            self.distribution(width, cx)
                .when(width > 850., |v| v.flex_1()),
        );
        body = body
            .child(self.overview(width))
            .child(charts)
            .child(self.heatmap(width, cx))
            .child(self.daily(width));
        if s.report.offline > 0 {
            body = body.child(
                row()
                    .justify_center()
                    .gap(px(10.))
                    .child(label(
                        format!(
                            "{} {}",
                            s.report.offline,
                            tr(if s.report.offline == 1 {
                                "unavailableDevice"
                            } else {
                                "unavailableDevices"
                            })
                        ),
                        ty::BODY,
                        c.sub,
                    ))
                    .child(button(
                        "retry-offline",
                        tr("retry"),
                        false,
                        c,
                        cx,
                        Self::redo_stats,
                    )),
            );
        }
        col()
            .relative()
            .size_full()
            .p(px(10.))
            .child(
                col()
                    .id("statistics")
                    .size_full()
                    .items_center()
                    .pt(px(20.))
                    .pl(px(24.))
                    .pr(px(24. + gutter))
                    .pb(px(32.))
                    .track_scroll(&s.scroll)
                    .overflow_y_scroll()
                    .child(body),
            )
            .child(Scrollbar::vertical(&s.scroll).styles(|styles| {
                styles
                    .track(|t| t.width(px(15.)).bg(c.bg.opacity(0.6)))
                    .thumb(|t| t.width(px(8.)).bg(c.sub.opacity(0.34)))
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn stream_coalesces_without_postponing_a_refresh_or_canceling_a_read() {
        let day = today();
        let now = Instant::now();
        let board = |n| json!({"topics":[{"usage":{"total_tokens":n}},{"usage":{"total_tokens":3}}],"tasks":[{"usage":{"total_tokens":42}}]});
        let mut stats = Statistics {
            revision: 13,
            ..Default::default()
        };
        assert!(!stats.refresh_due(day, &board(10), now));
        assert!(!stats.refresh_due(day, &board(40), now));
        assert!(!stats.refresh_due(day, &board(50), now + Duration::from_secs(3)));
        assert!(stats.refresh_due(day, &board(8), now + Duration::from_secs(4)));
        stats.loading = true;
        assert!(!stats.refresh_due(day, &board(60), now + Duration::from_secs(5)));
        stats.loading = false;
        stats.period = Period::new(5, day);
        assert!(!stats.refresh_due(day, &board(60), now + Duration::from_secs(6)));
        stats.period = Period::new(1, day);
        assert!(stats.refresh_due(day + Days::new(1), &board(10), now));
    }
    #[test]
    fn calendar_boundaries() {
        let date = Date::from_ymd_opt(2025, 1, 1).unwrap();
        let period = Period::new(5, date);
        assert_eq!(period.days(), 366);
        let path = period.route("s", "[\"device\",\"id\"]");
        assert_eq!(path.matches(',').count(), 366);
        assert!(path.contains("project_id=id&host_id=device"));
        assert_eq!(Period::new(1, date).days(), 7);
        assert_eq!(Period::new(4, date).days(), 1)
    }
    #[test]
    fn distinguish_absent_from_idle() {
        let idle = json!({"turns":0,"total_tokens":0,"cost_usd":0});
        let unknown = json!({"turns":2,"total_tokens":null,"cost_usd":null});
        let m = usage(&[idle.clone(), unknown.clone()]);
        assert_eq!(m.tokens, None);
        assert_eq!(m.cost, None);
        let measured = usage(&[idle]);
        assert_eq!(measured.tokens, Some(0));
        assert_eq!(measured.cost, Some(0.));
        let rows = [
            unknown,
            json!({"turns":1,"total_tokens":21,"cache_input_tokens":16,"cached_input_tokens":12,"cost_usd":0.4}),
        ];
        let m = usage(&rows);
        assert_eq!(m.cache, Some(0.75));
        assert_eq!(m.active, 1);
        assert_eq!(m.tokens, Some(21));
        assert_eq!(m.turns, 3);
        assert_eq!(count(Some(2000102)), "2,000,102");
        assert_eq!(compact(Some(12500), "zh-CN"), "1.25万");
        assert_eq!(percent(0.995), "99.5%")
    }
    #[test]
    fn partial_report() {
        let r = Report::new(
            json!({"devices":[{"report":null},{"report":{"days":[{"turns":3,
            "breakdown":[{"agent":"pi","model":"a","total_tokens":3},
            {"agent":"pi","model":"b","total_tokens":8},{"agent":"codex","model":"b","total_tokens":5}]}]}}]}),
        );
        assert_eq!(r.offline, 1);
        assert_eq!(r.groups[0][0], ("pi".to_string(), Some(11)));
        assert_eq!(r.groups[1][0], ("b".to_string(), Some(13)))
    }
}
