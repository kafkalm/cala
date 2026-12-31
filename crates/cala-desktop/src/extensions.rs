use super::*;
use chrono::{DateTime, Datelike, Local};

pub const BUILTIN: [&str; 7] = [
    "sources",
    "git",
    "device",
    "timing",
    "finished_at",
    "usage",
    "agent",
];
pub fn extension_title(id: &str) -> String {
    tr(match id {
        "sources" => "linkedSources",
        "git" => "cardGit",
        "device" => "executionDevice",
        "timing" => "cardElapsed",
        "finished_at" => "cardCompleted",
        "usage" => "tokenUsage",
        "agent" => "agentsModels",
        _ => return id.to_string(),
    })
}
pub fn default_zone(id: &str) -> &'static str {
    if matches!(id, "device" | "timing" | "finished_at" | "usage" | "agent") {
        "footer"
    } else {
        "below_title"
    }
}
fn short_date(dt: DateTime<Local>, same_year: bool, locale: &str) -> String {
    let pattern = if same_year {
        match locale {
            "zh-CN" | "zh-TW" | "ja" => "%-m月%-d日",
            "ko" => "%-m월 %-d일",
            "en" => "%b %-d",
            _ => "%-d/%m",
        }
    } else {
        match locale {
            "zh-CN" | "zh-TW" | "ja" | "ko" => "%Y/%m/%d",
            "en" => "%b %-d, %Y",
            _ => "%-d/%m/%Y",
        }
    };
    dt.format(pattern).to_string()
}
fn calendar_time(dt: DateTime<Local>, now: DateTime<Local>, locale: &str) -> String {
    let today = now.date_naive();
    let day = dt.date_naive();
    if day == today {
        dt.format("%H:%M").to_string()
    } else if Some(day) == today.pred_opt() {
        format!("{} {}", tr("yesterday"), dt.format("%H:%M"))
    } else {
        short_date(dt, day.year() == today.year(), locale)
    }
}
fn relative_time(dt: DateTime<Local>, now: DateTime<Local>, locale: &str, hybrid: bool) -> String {
    let secs = (now.timestamp_millis() - dt.timestamp_millis()).max(0) / 1000;
    if secs < 60 {
        return tr("timestamp5");
    }
    if secs < 3600 {
        return tr("minutesAgo").replace("{count}", &(secs / 60).to_string());
    }
    if hybrid {
        return calendar_time(dt, now, locale);
    }
    let today = now.date_naive();
    let day = dt.date_naive();
    if day == today {
        tr("hoursAgo").replace("{count}", &(secs / 3600).to_string())
    } else if Some(day) == today.pred_opt() {
        tr("yesterday")
    } else {
        let days = (today - day).num_days();
        if (2..=7).contains(&days) {
            tr("daysAgo").replace("{count}", &days.to_string())
        } else {
            calendar_time(dt, now, locale)
        }
    }
}
fn active_locale() -> &'static str {
    match tr("today").as_str() {
        "今天" => "zh-CN",
        "今日" => "ja",
        "오늘" => "ko",
        "Hoy" => "es",
        "Aujourd’hui" | "Aujourd'hui" => "fr",
        _ => "en",
    }
}
pub(crate) fn format_completed(
    at: i64,
    started: Option<i64>,
    mode: &str,
    now: DateTime<Local>,
) -> Option<(String, String, String)> {
    let dt = DateTime::from_timestamp_millis(at)?.with_timezone(&Local);
    let locale = active_locale();
    let summary = match mode {
        "relative" => relative_time(dt, now, locale, false),
        "hybrid" => relative_time(dt, now, locale, true),
        _ => calendar_time(dt, now, locale),
    };
    let today = now.date_naive();
    let day = dt.date_naive();
    let value = if day == today {
        format!("{} {}", tr("today"), dt.format("%H:%M"))
    } else if Some(day) == today.pred_opt() {
        format!("{} {}", tr("yesterday"), dt.format("%H:%M"))
    } else {
        format!(
            "{} {}",
            short_date(dt, day.year() == today.year(), locale),
            dt.format("%H:%M")
        )
    };
    let full = dt.format("%Y-%m-%d %H:%M").to_string();
    let detail = if let Some(start) = started
        .and_then(DateTime::from_timestamp_millis)
        .map(|d| d.with_timezone(&Local))
    {
        let start_text = if start.date_naive() == day {
            start.format("%H:%M").to_string()
        } else {
            format!(
                "{} {}",
                short_date(start, start.year() == day.year(), locale),
                start.format("%H:%M")
            )
        };
        format!(
            "{full} · {}",
            tr("startedAt").replace("{time}", &start_text)
        )
    } else {
        full
    };
    Some((summary, value, detail))
}
pub(crate) fn completed_sample(mode: &str) -> String {
    let now = Local::now();
    let recent = (now - chrono::Duration::minutes(7)).timestamp_millis();
    format_completed(recent, None, mode, now)
        .map(|(summary, _, _)| summary)
        .unwrap_or_default()
}
pub(crate) fn completed_menu_sample(mode: &str) -> String {
    if mode == "hybrid" {
        let now = Local::now();
        let recent = (now - chrono::Duration::minutes(7)).timestamp_millis();
        let earlier = (now - chrono::Duration::hours(2)).timestamp_millis();
        let a = format_completed(recent, None, "hybrid", now)
            .map(|(s, _, _)| s)
            .unwrap_or_default();
        let b = format_completed(earlier, None, "hybrid", now)
            .map(|(s, _, _)| s)
            .unwrap_or_default();
        return format!("{a} / {b}");
    }
    completed_sample(mode)
}
pub fn row_zone(row: &Value) -> &str {
    first(
        row.s("zone"),
        first(row.s("default_zone"), default_zone(row.s("id"))),
    )
}
pub fn compact(n: i64) -> String {
    let zh = tr("settings") == "设置";
    let (scale, suffix) = match n {
        100000000.. if zh => (1e8, "亿"),
        10000.. if zh => (1e4, "万"),
        1000000000.. => (1e9, "B"),
        1000000.. => (1e6, "M"),
        1000.. if !zh => (1e3, "K"),
        _ => return n.to_string(),
    };
    format!(
        "{}{suffix}",
        format!("{:.1}", n as f64 / scale).trim_end_matches(".0")
    )
}
#[derive(Default, Clone)]
pub struct Item {
    pub key: String,
    pub id: String,
    pub name: String,
    pub value: String,
    pub summary: String,
    pub detail: String,
    pub url: String,
    pub icon: &'static str,
    pub tone: String,
    pub link: bool,
    pub error: String,
    pub provider: String,
}
fn localized_status(text: &str) -> String {
    tr(match text {
        "Open" => "githubOpen",
        "Closed" => "githubClosed",
        "Merged" => "githubMerged",
        "Draft" => "githubDraft",
        "Checks failed" => "githubChecksFailed",
        "Checks pending" => "githubChecksPending",
        "Checks passed" => "githubChecksPassed",
        "Changes requested" => "githubChangesRequested",
        "Approved" => "githubApproved",
        "Review required" => "githubReviewRequired",
        _ => return text.to_string(),
    })
}
fn join(mut values: impl Iterator<Item = String>, sep: &str) -> String {
    let mut parts = vec![];
    for x in values.by_ref() {
        if !x.is_empty() && !parts.contains(&x) {
            parts.push(x)
        }
    }
    parts.join(sep)
}
fn pair(a: &str, b: &str) -> String {
    if a.is_empty() {
        b.into()
    } else if b.is_empty() {
        a.into()
    } else {
        format!("{a} · {b}")
    }
}
impl Item {
    fn new(key: &str, value: String, icon: &'static str) -> Self {
        Self {
            key: key.into(),
            id: key.into(),
            name: extension_title(key),
            value,
            icon,
            ..Default::default()
        }
    }
    pub fn external(key: &str, item: &Value) -> Self {
        let platform = item.s("platform");
        let icon = if key == "sources" {
            match platform {
                "github" => "github",
                "slack" => "slack",
                _ => "link",
            }
        } else {
            "puzzle"
        };
        let text = if item.s("provider") == "sources" {
            localized_status(item.s("text"))
        } else {
            item.s("text").into()
        };
        let error = item.s("error");
        let name = item.s("label");
        let status = match error {
            "rate_limited" => "cardRateLimited",
            "auth" => "cardLogin",
            _ => "cardRetry",
        };
        let summary = if !item.s("compact").is_empty() {
            item.s("compact").to_string()
        } else if item.s("id") != key {
            pair(name, &text)
        } else {
            text.clone()
        };
        Self {
            key: key.into(),
            id: item.s("id").into(),
            name: name.into(),
            value: text,
            summary: if summary.is_empty() {
                tr(status)
            } else {
                summary
            },
            detail: item.s("detail").into(),
            url: item.s("url").into(),
            icon,
            tone: item.s("tone").into(),
            error: error.into(),
            link: item.yes("link"),
            provider: first(item.s("provider"), key).to_owned(),
        }
    }
    fn usage(tokens: i64) -> Self {
        Self::new("usage", compact(tokens), "layers")
    }
    pub(super) fn native(key: &str, t: &Value, tasks: &[&Value], format: &str) -> Option<Self> {
        let mut item = match key {
            "git" => {
                let git = &t["git"];
                let tone = match git.s("state") {
                    "unknown" | "dirty" | "unpushed" | "pending" => "",
                    "merged" => "positive",
                    _ => return None,
                };
                let (icon, label) = activity::git_status(git);
                let mut v = Self::new(key, label, icon);
                v.tone = tone.into();
                v.detail = git.s("oid").to_owned();
                v
            }
            "timing" if t["timing"]["elapsed_ms"].is_number() => {
                let timing = &t["timing"];
                let mut v = Self::new(key, duration(timing.n("elapsed_ms")), "clock");
                v.detail = format!(
                    "{} {} · {} {}",
                    tr("runningTime"),
                    duration(timing.n("running_ms")),
                    tr("waiting"),
                    duration(timing.n("waiting_ms"))
                );
                v
            }
            "finished_at"
                if (t.s("status") == "done" || status(t) == "completed")
                    && t["timing"]["finished_at"].as_i64().is_some() =>
            {
                let timing = &t["timing"];
                let (summary, value, detail) = format_completed(
                    timing["finished_at"].as_i64()?,
                    timing["started_at"].as_i64(),
                    format,
                    Local::now(),
                )?;
                let mut v = Self::new(key, value, "calendar-check");
                v.summary = summary;
                v.detail = detail;
                v
            }
            "usage" if t["usage"]["total_tokens"].is_number() => {
                let usage = &t["usage"];
                let mut v = Self::usage(usage.n("total_tokens"));
                v.detail = join(
                    [
                        ("inputTokens", "input_tokens"),
                        ("outputTokens", "output_tokens"),
                        ("cached", "cached_input_tokens"),
                    ]
                    .into_iter()
                    .filter(|(_, name)| usage[name].is_number())
                    .map(|(k, name)| format!("{} {}", tr(k), usage.n(name))),
                    " · ",
                );
                v
            }
            "device" if !t["device"].s("name").is_empty() => {
                let device = &t["device"];
                let mut v = Self::new(
                    key,
                    device.s("name").into(),
                    if device.s("device_type") == "laptop" {
                        "laptop"
                    } else {
                        "monitor"
                    },
                );
                v.detail = match device.s("state") {
                    "offline" => tr("offlineLabel"),
                    "unauthorized" => tr("pairAgain"),
                    "connecting" => tr("connectingLabel"),
                    _ if device.yes("stale") => tr("cached"),
                    _ => String::new(),
                };
                if !v.detail.is_empty() {
                    v.summary = pair(&v.value, &v.detail);
                    v.tone = "warning".into()
                }
                v
            }
            "agent" if !tasks.is_empty() => {
                let cfg = |t: &Value| t["session"]["effective_config"].is_object();
                let values = tasks.iter().map(|t| {
                    if cfg(t) {
                        &t["session"]["effective_config"]
                    } else {
                        &t["session"]
                    }
                });
                let mut v = Self::new(
                    key,
                    join(values.map(|s| agent_name(s.s("agent")).to_owned()), " · "),
                    "bot",
                );
                v.detail = join(tasks.iter().map(|t| cards::agent_info(t)), " / ");
                if tasks.len() == 1 {
                    v.summary = v.detail.clone()
                }
                v
            }
            _ => return None,
        };
        if item.summary.is_empty() {
            item.summary = item.value.clone()
        }
        Some(item)
    }
    pub fn sample(
        row: &Value,
        topic: &Value,
        tasks: &[&Value],
        project: &Value,
        format: &str,
    ) -> Self {
        let key = row.s("id");
        if let Some(item) = Self::native(key, topic, tasks, format) {
            return item;
        }
        if let Some(item) = topic["card_extensions"]["items"]
            .items()
            .iter()
            .find(|i| first(i.s("provider"), i.s("extension")) == key)
        {
            return Self::external(key, item);
        }
        if let Some(item) = row["preview"].items().first() {
            return Self::external(key, item);
        }
        // Display formats used by Cala's extension editor only. Never enter a board snapshot.
        match key {
            "git" => Self {
                tone: "positive".into(),
                ..Self::new(key, tr("gitMerged"), "git-merge")
            },
            "sources" => {
                let source = &topic["source_summary"]["primary"];
                let sample = if source.s("label").is_empty() {
                    format!("PR #284 · {}", tr("githubMerged"))
                } else {
                    source.s("label").into()
                };
                Self {
                    link: true,
                    ..Self::new(key, sample, "github")
                }
            }
            "device" => Self::new(key, tr("thisMac"), "monitor"),
            "timing" => Self::new(key, duration(720000), "clock"),
            "finished_at" => Self::new(key, completed_sample(format), "calendar-check"),
            "usage" => Self::usage(42800),
            "agent" => Self::new(
                key,
                agent_name(first(project.s("default_agent"), "codex")).to_owned(),
                "bot",
            ),
            _ => {
                let details = join(
                    ["origins", "fields"]
                        .into_iter()
                        .flat_map(|k| row[k].items().iter())
                        .filter_map(|item| item.as_str().map(String::from)),
                    ", ",
                );
                Self::new(
                    key,
                    first(&details, &tr("extensionNoSample")).to_owned(),
                    "puzzle",
                )
            }
        }
    }
    fn warning(&self) -> bool {
        self.error.is_empty() && matches!(self.tone.as_str(), "danger" | "warning")
    }
    pub fn color(&self, c: Colors) -> Hsla {
        if !self.error.is_empty() {
            return c.muted;
        }
        match self.tone.as_str() {
            "positive" => c.done,
            "danger" => c.red,
            "warning" | "pending" => c.attention,
            _ => c.sub,
        }
    }
    fn metric_text(&self) -> &str {
        first(&self.summary, &self.value)
    }
    fn inline_metric(self, color: Hsla) -> Stateful<Div> {
        metric_label(self.icon, self.metric_text().to_owned(), color)
            .id(self.key)
            .when(!self.detail.is_empty(), |v| {
                v.tooltip(move |w, cx| {
                    gpui_component::tooltip::Tooltip::new(self.detail.clone()).build(w, cx)
                })
            })
    }
    pub fn content(&self, chip: bool, style: ty::Style, c: Colors) -> Div {
        let color = self.color(c);
        row()
            .min_w_0()
            .gap(px(if chip { 4. } else { 6. }))
            .when(chip, |v| {
                v.h(px(24.))
                    .px(px(6.))
                    .rounded(px(6.))
                    .bg(color.opacity(0.10))
            })
            .child(icon(self.icon, 14., color))
            .child(
                summary_label(first(&self.summary, &self.value).to_owned(), style, color)
                    .when(cfg!(target_os = "linux") && !chip, |v| {
                        v.relative().bottom(px(
                            if contains_han(first(&self.summary, &self.value)) {
                                2.
                            } else {
                                1.
                            },
                        ))
                    })
                    .when(matches!(self.key.as_str(), "timing" | "finished_at"), |v| {
                        v.font_features(tabular_numbers())
                    }),
            )
            .when(!self.error.is_empty(), |v| {
                v.child(icon("clock", 12., color))
            })
            .when(!self.url.is_empty() || self.link, |v| {
                v.child(icon("arrow-up-right", 12., color))
            })
    }
}

const FOOTER_INSET: f32 = 12.;
const FOOTER_GAP: f32 = 9.;
const METRIC_ICON: f32 = 12.;
const METRIC_GAP: f32 = 4.;

pub(super) fn sidebar_footer(c: Colors) -> Div {
    row()
        .h(px(36.))
        .flex_none()
        .border_t_1()
        .border_color(c.line)
        .px(px(FOOTER_INSET))
        .gap(px(FOOTER_GAP))
}

pub(super) fn topic_footer(
    [mut device, timing, usage]: [Option<Item>; 3],
    width: f32,
    c: Colors,
    w: &Window,
) -> Div {
    // Truncate before distributing space so the remainder of a clipped glyph
    // is shared by both gaps instead of accumulating after the device name.
    if let Some(device) = &mut device {
        let mut style = w.text_style();
        style.font_features = tabular_numbers();
        let shape = |s: &str| {
            w.text_system().shape_line(
                s.to_owned().into(),
                ty::META.size(),
                &[style.to_run(s.len())],
                None,
            )
        };
        let prefix = METRIC_ICON + METRIC_GAP;
        let mut available = px(width - 2. * FOOTER_INSET - prefix);
        for item in [&timing, &usage].into_iter().flatten() {
            available -= px(FOOTER_GAP + prefix) + shape(item.metric_text()).width.ceil();
        }
        let line = shape(device.metric_text());
        if line.width > available {
            let end = line.index_for_x(available - shape("…").width).unwrap_or(0);
            device.detail = device.metric_text().to_owned();
            if end == 0 {
                device.value.clear();
                device.summary.clear();
            } else {
                device.summary = format!("{}…", &device.detail[..end]);
            }
        }
    }
    sidebar_footer(c)
        .justify_between()
        .children([device, timing, usage].into_iter().flatten().map(|item| {
            let color = item.color(c);
            item.inline_metric(color)
        }))
}

pub(super) fn metric_label(name: &str, text: String, color: Hsla) -> Div {
    row()
        .gap(px(METRIC_GAP))
        .h(ty::META.leading())
        .child(icon(name, METRIC_ICON, color))
        .when(!text.is_empty(), |v| {
            v.child(summary_label(text, ty::META, color).font_features(tabular_numbers()))
        })
}

// Align the summary optically with its icon on macOS.
fn summary_label(text: String, style: ty::Style, color: Hsla) -> Div {
    label(text, style, color).when(cfg!(target_os = "macos"), |v| v.relative().bottom(px(0.5)))
}

#[derive(Default)]
pub struct Group {
    pub items: Vec<Item>,
    pub total: usize,
    alerts: usize,
}
impl Group {
    pub fn push(&mut self, item: Item) {
        self.total += 1;
        self.alerts += usize::from(item.warning());
        self.items.push(item)
    }
    fn pick(&self, cap: usize) -> Vec<usize> {
        let mut selected = vec![];
        for (i, item) in self.items.iter().enumerate() {
            if selected.len() == cap {
                break;
            }
            if !selected
                .iter()
                .any(|&j: &usize| self.items[j].key == item.key)
            {
                selected.push(i)
            }
        }
        for (i, item) in self.items.iter().enumerate() {
            if selected.len() == cap {
                break;
            }
            if item.key != "sources" && !selected.contains(&i) {
                selected.push(i)
            }
        }
        selected
    }
    pub fn row(&self, topic: &str, footer: bool, width: f32, c: Colors, cx: &Cx) -> Div {
        let cap = usize::from(footer) + if width > 1. && width < 310. { 1 } else { 2 };
        let visible = self.pick(cap);
        let mut row = row().flex_none().gap(px(6.)).h(px(28.));
        let mut hidden_alerts = self.alerts;
        for (slot, i) in visible.iter().copied().enumerate() {
            let item = &self.items[i];
            if item.warning() {
                hidden_alerts = hidden_alerts.saturating_sub(1)
            }
            let id = topic.to_owned();
            let url = item.url.clone();
            let git = item.key == "git";
            let mut count = trigger(
                (if footer { "foot-chip" } else { "head-chip" }, i),
                cx,
                move |a, w, cx| {
                    if id.is_empty() {
                        return;
                    }
                    if git {
                        a.show(Panel::Git(id.clone()), w, cx)
                    } else if url.starts_with("https://") || url.starts_with("http://") {
                        cx.open_url(&url)
                    } else {
                        a.toggle_card_details(&id, footer, w, cx)
                    }
                },
            )
            .min_w_0()
            .h(px(28.))
            .max_w(relative(if visible.len() == 1 { 0.88 } else { 0.52 }))
            .when(item.key == "finished_at" && !item.detail.is_empty(), |v| {
                let tip = item.detail.clone();
                v.tooltip(move |w, cx| {
                    gpui_component::tooltip::Tooltip::new(tip.clone()).build(w, cx)
                })
            })
            .child(item.content(
                !footer,
                if footer {
                    ty::CARD_DETAIL
                } else {
                    ty::CARD_CHIP
                },
                c,
            ));
            if matches!(item.key.as_str(), "timing" | "finished_at" | "usage") {
                count = count.flex_none()
            }
            if footer && slot > 0 {
                row = row.child(divider(c).mx(px(5.)))
            }
            row = row.child(count)
        }
        let extra = self.total.saturating_sub(visible.len());
        let id = topic.to_owned();
        row.child(
            action(
                if footer { "foot-more" } else { "head-more" },
                cx,
                move |a, w, cx| {
                    if !id.is_empty() {
                        a.toggle_card_details(&id, footer, w, cx)
                    }
                },
            )
            .when(footer, |v| v.flex_1().justify_end())
            .min_w(px(if footer && extra > 0 { 34. } else { 18. }))
            .h_full()
            .gap(px(5.))
            .px(px(if footer { 0. } else { 7. }))
            .when(extra > 0, |v| {
                let color = if hidden_alerts > 0 {
                    c.attention
                } else {
                    c.sub
                };
                v.child(summary_label(format!("+{extra}"), ty::CARD_DETAIL, color))
            })
            .child(icon("chevron-down", 13., c.sub)),
        )
    }
}
pub(super) fn order(project: &Value) -> Vec<&str> {
    if project["card_extensions"].is_array() {
        project["card_extensions"]
            .items()
            .iter()
            .filter_map(Value::as_str)
            .collect()
    } else {
        BUILTIN.to_vec()
    }
}

pub(super) fn task_metrics(task: &Value, order: &[&str], format: &str, c: Colors) -> Option<Div> {
    let mut metrics = order
        .iter()
        .filter(|&&key| matches!(key, "timing" | "finished_at" | "usage"))
        .filter_map(|key| Item::native(key, task, &[task], format))
        .peekable();
    metrics.peek()?;
    Some(
        row()
            .mt(px(4.))
            .pl(px(49.))
            .gap(px(10.))
            .flex_wrap()
            .children(metrics.map(|item| item.inline_metric(c.muted).flex_none())),
    )
}
pub fn groups(
    topic: &Value,
    tasks: &[&Value],
    project: &Value,
    full: Option<&Value>,
    format: &str,
) -> [Group; 2] {
    let mut parts = [Group::default(), Group::default()];
    let summary = &topic["card_extensions"];
    let extra = full.filter(|v| v["items"].is_array()).unwrap_or(summary);
    let order = order(project);
    let mut old_totals = true;
    for key in order {
        let zone = first(project["card_extension_zones"].s(key), default_zone(key));
        let g = &mut parts[usize::from(zone == "footer")];
        if let Some(item) = Item::native(key, topic, tasks, format) {
            g.push(item)
        }
        let before = g.total;
        let warnings = g.alerts;
        for item in extra["items"]
            .items()
            .iter()
            .filter(|i| i.s("extension") == key)
        {
            g.push(Item::external(key, item))
        }
        let counts = &summary["by_extension"][key];
        if counts.is_object() {
            g.total = g.total.max(before + counts.n("total") as usize);
            g.alerts = g.alerts.max(warnings + counts.n("alerts") as usize);
        } else if old_totals
            && g.total > before
            && summary["by_extension"].is_null()
            && full.is_none()
        {
            old_totals = false;
            g.total += (summary.n("total") as usize).saturating_sub(summary["items"].items().len());
            g.alerts += (summary.n("alerts") as usize).saturating_sub(g.alerts - warnings);
        }
    }
    parts
}

#[derive(Default)]
pub struct Details {
    filter: [Option<Entity<InputState>>; 2],
    alerts: [bool; 2],
    revision: String,
    data: Value,
}
impl Cala {
    fn toggle_card_details(&mut self, id: &str, footer: bool, w: &mut Window, cx: &mut Cx) {
        let slot = usize::from(footer);
        let state = self.details.entry(id.to_string()).or_default();
        if state.filter[slot].take().is_none() {
            let query = cx.new(|cx| InputState::new(w, cx).placeholder(tr("searchCardItems")));
            let key = id.to_string();
            cx.subscribe_in(&query, w, move |a, _, _: &InputEvent, _, cx| {
                a.remeasure(&key);
                cx.notify()
            })
            .detach();
            state.filter[slot] = Some(query);
            state.alerts[slot] = false;
            self.refresh_card_details(w, cx)
        } else if state.filter.iter().all(Option::is_none) {
            self.details.remove(id);
        }
        self.remeasure(id);
        cx.notify()
    }
    pub(crate) fn refresh_card_details(&mut self, w: &mut Window, cx: &mut Cx) {
        self.details.retain(|id, _| !self.board.topic(id).is_null());
        let mut pending = vec![];
        for (id, state) in &mut self.details {
            let revision = self.board.topic(id)["card_extensions"].s("revision");
            if state.revision == revision {
                continue;
            }
            state.revision = revision.into();
            state.data = Value::Null;
            if !revision.is_empty() {
                pending.push((id.clone(), revision.to_owned()))
            }
        }
        for (id, revision) in pending {
            let host = owner(&id);
            let mut route = resource(
                "workspace/topics",
                &forms::native_id(&id),
                "card-extensions",
            );
            if !host.is_empty() {
                route += &format!("?host_id={}", enc(&host))
            }
            self.job(
                w,
                cx,
                move |core| core.get(&route),
                move |a, res, _, cx| {
                    if let Some(state) = a.details.get_mut(&id)
                        && state.revision == revision
                    {
                        state.data = res.unwrap_or_else(|e| json!({"error":e.to_string()}));
                        a.remeasure(&id);
                        cx.notify()
                    }
                },
            );
        }
    }
    pub(crate) fn render_extensions(&self, topic: &Value, tasks: &[&Value]) -> [Group; 2] {
        groups(
            topic,
            tasks,
            self.board.project(topic.s("project_id")),
            None,
            &self.prefs.completed_time_format,
        )
    }
    pub(crate) fn extension_row(
        &self,
        g: &Group,
        topic: &Value,
        tasks: &[&Value],
        footer: bool,
        width: f32,
        cx: &Cx,
    ) -> Div {
        let c = self.colors;
        let id = topic.s("id");
        let direct = shared_title(topic, tasks);
        let mut view = col()
            .mx(px(16.))
            .flex_none()
            .when(footer, |v| {
                v.border_t_1()
                    .border_color(c.line)
                    .pt(px(if cfg!(target_os = "linux") { 5. } else { 4. }))
                    .pb(px(6.))
            })
            .when(!footer, |v| {
                v.mb(px(4.))
                    .when(direct, |v| v.pb(px(6.)).border_b_1().border_color(c.line))
            });
        let slot = usize::from(footer);
        let state = self.details.get(id);
        let Some(query) = state.and_then(|d| d.filter[slot].as_ref()) else {
            return view.child(g.row(id, footer, width, c, cx));
        };
        let state = state.unwrap();
        let full = if state.data["items"].is_array() {
            Some(groups(
                topic,
                tasks,
                self.board.project(topic.s("project_id")),
                Some(&state.data),
                &self.prefs.completed_time_format,
            ))
        } else {
            None
        };
        let detail = full.as_ref().map_or(g, |f| &f[slot]);
        let alert = state.alerts[slot];
        let search = query.read(cx).value().trim().to_lowercase();
        let tid = id.to_string();
        let mut header = if footer {
            row().h(px(26.)).child(spacer()).child(
                tool("less", "chevron-up", c, cx, move |a, w, cx| {
                    a.toggle_card_details(&tid, true, w, cx)
                })
                .tool_label(tr("collapse")),
            )
        } else {
            g.row(id, false, width, c, cx)
        };
        if !footer {
            header = header.mb(px(4.))
        }
        view = view.child(header);
        if detail.total > 6 || !search.is_empty() || detail.alerts > 0 || alert {
            let tid = id.to_string();
            view = view.child(
                row()
                    .h(px(32.))
                    .gap(px(5.))
                    .child(icon("search", 14., c.sub))
                    .child(
                        div().flex_1().child(
                            Input::new(query)
                                .text_size(ty::BODY.size())
                                .bordered(false)
                                .appearance(false)
                                .cleanable(true),
                        ),
                    )
                    .when(detail.alerts > 0 || alert, |v| {
                        v.child(
                            action(("alerts", slot), cx, move |a, _, _| {
                                if let Some(d) = a.details.get_mut(&tid) {
                                    d.alerts[slot] = !alert;
                                    a.remeasure(&tid)
                                }
                            })
                            .gap(px(4.))
                            .px(px(6.))
                            .h(px(24.))
                            .rounded(px(6.))
                            .when(alert, |v| v.bg(c.selected))
                            .child(icon("triangle-alert", 13., c.attention))
                            .child(label(
                                tr("cardAlerts"),
                                ty::CONTROL,
                                c.sub,
                            )),
                        )
                    }),
            )
        }
        let mut list = col()
            .id(("extension-list", slot))
            .max_h(px(240.))
            .overflow_y_scroll()
            .flex_none();
        let mut matches = 0;
        for (i, item) in detail.items.iter().enumerate() {
            if alert && !item.warning() {
                continue;
            }
            if !search.is_empty()
                && ![
                    &item.name,
                    &item.value,
                    &item.detail,
                    &item.url,
                    &item.provider,
                    &extension_title(&item.key),
                ]
                .iter()
                .any(|v| v.to_lowercase().contains(&search))
            {
                continue;
            }
            matches += 1;
            let tid = id.to_string();
            let key = item.key.clone();
            let url = item.url.clone();
            let name = if item.name.is_empty() {
                extension_title(&key)
            } else {
                item.name.clone()
            };
            let mut line = trigger(
                format!("extension-{slot}-{i}-{}", item.id),
                cx,
                move |a, w, cx| {
                    if key == "git" {
                        a.show(Panel::Git(tid.clone()), w, cx)
                    } else if url.starts_with("https://") || url.starts_with("http://") {
                        cx.open_url(&url)
                    } else if key == "sources" {
                        a.show(Panel::Sources(tid.clone()), w, cx)
                    }
                },
            )
            .gap(px(8.))
            .py(px(6.))
            .min_h(px(30.))
            .items_start()
            .flex_none()
            .rounded(px(6.))
            .hover(move |s| s.bg(c.weak))
            .child(icon(item.icon, 14., item.color(c)).mt(px(1.)))
            .child(
                col()
                    .min_w_0()
                    .flex_1()
                    .gap(px(4.))
                    .child(
                        row()
                            .gap(px(8.))
                            .items_start()
                            .justify_between()
                            .when(width < 330., |v| v.flex_wrap().gap_y(px(2.)))
                            .child(label(name, ty::EXTENSION_NAME, c.text))
                            .child(
                                div()
                                    .min_w_0()
                                    .typography(ty::BODY)
                                    .text_color(item.color(c))
                                    .text_right()
                                    .child(item.value.clone()),
                            ),
                    )
                    .when(!item.detail.is_empty(), |v| {
                        v.child(
                            div()
                                .typography(ty::DETAIL_TEXT)
                                .text_color(c.sub)
                                .child(item.detail.clone()),
                        )
                    }),
            );
            if !item.error.is_empty() {
                let tid = id.to_string();
                let provider = item.provider.clone();
                line = line.child(
                    tool(
                        format!("retry-{slot}-{i}"),
                        "refresh-cw",
                        c,
                        cx,
                        move |a, w, cx| {
                            a.mutate(
                                "POST",
                                resource("topics", &tid, "card-extensions/refresh"),
                                json!({"extension":provider}),
                                w,
                                cx,
                                |_, _, _, _| {},
                            )
                        },
                    )
                    .tool_label(tr("retry")),
                )
            }
            if !item.url.is_empty() {
                line = line.child(icon("arrow-up-right", 13., c.sub))
            }
            list = list.child(line)
        }
        if matches == 0 {
            list = list.child(label(tr("noResults"), ty::CONTROL, c.sub).py(px(12.)))
        }
        view = view.child(list);
        if !state.data.s("error").is_empty() {
            let tid = id.to_string();
            view = view.child(
                row()
                    .child(label(state.data.s("error").to_owned(), ty::META, c.red).flex_1())
                    .child(
                        tool(
                            ("retry-extensions", slot),
                            "refresh-cw",
                            c,
                            cx,
                            move |a, w, cx| {
                                if let Some(state) = a.details.get_mut(&tid) {
                                    state.revision.clear()
                                }
                                a.refresh_card_details(w, cx)
                            },
                        )
                        .tool_label(tr("retry")),
                    ),
            )
        }
        view
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn git_card_distinguishes_checking_unknown_and_local_branches() {
        locale("zh-CN");
        let item = |state| {
            Item::native(
                "git",
                &json!({"git":{"state":state,"local":true,"target":"main"}}),
                &[],
                "",
            )
        };
        assert!(item("checking").is_none());
        let pending = item("pending").unwrap();
        assert_eq!(pending.value, "未合入");
        assert!(!pending.warning());
        assert_eq!(item("unpushed").unwrap().value, "未推送 · 本地 main");
        assert_eq!(item("merged").unwrap().value, "已合入 本地 main");
        let unknown = item("unknown").unwrap();
        assert_eq!(unknown.icon, "circle-help");
        assert_eq!(unknown.value, "待核实");
        assert!(!unknown.warning());
    }
    #[test]
    fn unmerged_card_matches_the_done_filter() {
        locale("en");
        let topic = json!({"git":{"state":"pending","target":"master"}});
        let item = Item::native("git", &topic, &[], "").unwrap();
        assert_eq!(item.summary, "Unmerged");
        assert_eq!(item.summary, tr("gitUnmerged"));
    }
    #[test]
    fn agent_summary_uses_effective_model_and_groups_effort() {
        locale("en");
        let task = json!({"session":{"agent":"codex","model":"old","effective_config":{
            "agent":"codex","model":"default","service_tier":"default"}}});
        let single = Item::native("agent", &Value::Null, &[&task], "").unwrap();
        assert_eq!(single.summary, agent_name("codex"));
        let second = json!({"session":{"agent":"codex","model":"m","reasoning_effort":"high"}});
        let many = Item::native("agent", &Value::Null, &[&second, &task, &second], "").unwrap();
        assert_eq!(many.summary, single.summary);
        assert_eq!(
            many.detail,
            format!(
                "{} · m {} / {}",
                single.summary,
                forms::effort("high"),
                single.summary
            )
        );
    }
    #[test]
    fn summary_respects_zones_limits_order_and_alerts() {
        let p = json!({"card_extensions":["usage","sources","timing","ci"],"card_extension_zones":{"timing":"below_title"}});
        let t = json!({"usage":{"total_tokens":111},"timing":{"elapsed_ms":200},"card_extensions":{
            "items":[{"id":"a","extension":"sources"},{"id":"b","extension":"sources"},{"id":"c","extension":"ci"}],
            "by_extension":{"sources":{"total":17,"alerts":2},"ci":{"total":1,"alerts":0}}
        }});
        let [tags, footer] = groups(&t, &[], &p, None, "");
        assert_eq!(tags.total, 19);
        assert_eq!(tags.pick(2), [0, 2]);
        assert_eq!(tags.alerts, 2);
        assert_eq!(footer.total, 1);
        assert_eq!(footer.items[0].value, "111");
        let off = json!({"card_extensions":[]});
        assert!(
            groups(&t, &[], &off, None, "")
                .iter()
                .all(|g| g.items.is_empty())
        )
    }
    #[test]
    fn finished_at_only_shows_on_completed_items_and_respects_format() {
        use chrono::TimeZone;
        locale("zh-CN");
        let now = Local.with_ymd_and_hms(2026, 12, 31, 16, 0, 0).unwrap();
        let seven_min_ago = Local.with_ymd_and_hms(2026, 12, 31, 15, 53, 0).unwrap();
        let started = Local.with_ymd_and_hms(2026, 12, 31, 15, 48, 0).unwrap();
        let two_hours_ago = Local.with_ymd_and_hms(2026, 12, 31, 14, 0, 0).unwrap();
        let yesterday = Local.with_ymd_and_hms(2026, 12, 30, 18, 5, 0).unwrap();
        let older = Local.with_ymd_and_hms(2026, 12, 20, 9, 15, 0).unwrap();
        let prev_year = Local.with_ymd_and_hms(2025, 11, 2, 10, 0, 0).unwrap();

        let (sum, val, detail) = format_completed(
            seven_min_ago.timestamp_millis(),
            Some(started.timestamp_millis()),
            "calendar",
            now,
        )
        .unwrap();
        assert_eq!(sum, "15:53");
        assert_eq!(val, "今天 15:53");
        assert_eq!(detail, "2026-12-31 15:53 · 始于 15:48");

        assert_eq!(
            format_completed(seven_min_ago.timestamp_millis(), None, "relative", now)
                .unwrap()
                .0,
            "7分钟前"
        );
        assert_eq!(
            format_completed(two_hours_ago.timestamp_millis(), None, "relative", now)
                .unwrap()
                .0,
            "2小时前"
        );
        assert_eq!(
            format_completed(two_hours_ago.timestamp_millis(), None, "hybrid", now)
                .unwrap()
                .0,
            "14:00"
        );
        assert_eq!(
            format_completed(yesterday.timestamp_millis(), None, "calendar", now)
                .unwrap()
                .0,
            "昨天 18:05"
        );
        assert_eq!(
            format_completed(yesterday.timestamp_millis(), None, "relative", now)
                .unwrap()
                .0,
            "昨天"
        );
        assert_eq!(
            format_completed(older.timestamp_millis(), None, "relative", now)
                .unwrap()
                .0,
            "12月20日"
        );
        assert_eq!(
            format_completed(prev_year.timestamp_millis(), None, "calendar", now)
                .unwrap()
                .0,
            "2025/11/02"
        );

        let working =
            json!({"status":"working","timing":{"finished_at":seven_min_ago.timestamp_millis()}});
        assert!(Item::native("finished_at", &working, &[], "calendar").is_none());
        let needs_you =
            json!({"status":"needs_you","timing":{"finished_at":seven_min_ago.timestamp_millis()}});
        assert!(Item::native("finished_at", &needs_you, &[], "calendar").is_none());
        let done =
            json!({"status":"done","timing":{"finished_at":seven_min_ago.timestamp_millis()}});
        assert!(Item::native("finished_at", &done, &[], "calendar").is_some());
        let reply_task = json!({"status":"completed","attention":{"kind":"reply"},"timing":{"finished_at":seven_min_ago.timestamp_millis()}});
        assert!(Item::native("finished_at", &reply_task, &[], "calendar").is_none());
        let done_task =
            json!({"status":"completed","timing":{"finished_at":seven_min_ago.timestamp_millis()}});
        assert!(Item::native("finished_at", &done_task, &[], "calendar").is_some());
        assert!(Assets.load("icons/calendar-check.svg").unwrap().is_some());
    }
}
