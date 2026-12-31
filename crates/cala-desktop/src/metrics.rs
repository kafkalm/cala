use super::*;
fn periods(row: &Value) -> Vec<&Value> {
    let mut known: Vec<_> = row["quota"]["windows"]
        .items()
        .iter()
        .filter(|w| w["remaining_percent"].is_number())
        .collect();
    if let (Some(h), Some(d)) = (
        known.iter().find(|w| w.n("window_minutes") == 300),
        known.iter().find(|w| w.n("window_minutes") == 10080),
    ) {
        return vec![*h, *d];
    }
    known.sort_by(|a, b| {
        a["remaining_percent"]
            .as_f64()
            .partial_cmp(&b["remaining_percent"].as_f64())
            .unwrap()
    });
    known.truncate(1);
    known
}
pub fn fmt_count(n: i64) -> String {
    match n {
        n if n >= 1_000_000 => format!("{:.1}M", n as f64 / 1e6),
        n if n >= 1000 => format!("{:.1}K", n as f64 / 1e3),
        _ => n.to_string(),
    }
}

use std::time::Instant;

fn visible_quota(row: &Value) -> bool {
    let q = &row["quota"];
    !q.is_null()
        && q.s("status") != "unsupported"
        && (!row.yes("builtin") || !q["windows"].items().is_empty() || !q.s("email").is_empty())
}

// A cached provider failure may be returned by several reads. Count it
// once and never carry over a reading from another signed-in account.
fn retained_quota(saved: &Value, row: &Value, failed: bool) -> Option<Value> {
    let q = &row["quota"];
    if !failed && q.s("status") != "unavailable" {
        return None;
    }
    let old = saved.items().iter().find(|old| {
        old.s("id") == row.s("id")
            && visible_quota(old)
            && (q.s("email").is_empty() || q.s("email") == old["quota"].s("email"))
    })?;
    let mut keep = old.clone();
    if !failed && !row.yes("builtin") {
        keep["name"] = row["name"].clone()
    }
    let failure = if failed {
        None
    } else {
        q["failed_at_ms"].as_i64()
    };
    if failure.is_none() || old["last_failure"].as_i64() != failure {
        let count = (old.n("failures") + 1).min(3);
        keep["failures"] = json!(count);
        if let Some(at) = failure {
            keep["last_failure"] = json!(at)
        }
        if count == 3 {
            keep["quota"]["status"] = json!("unavailable");
            keep["quota"]["windows"] = json!([]);
        }
    }
    Some(keep)
}

/// A refresh never puts the provider config or credentials in UI preferences.
fn roster(saved: &Value, new: Option<&Value>) -> Value {
    let rows = new.map_or(saved.items(), |v| v["providers"].items());
    let mut visible = Vec::new();
    for r in rows {
        let q = &r["quota"];
        if let Some(keep) = retained_quota(saved, r, new.is_none()) {
            visible.push(keep);
            continue;
        }
        if !visible_quota(r) {
            continue;
        }
        let name = if r.yes("builtin") {
            agent_name(r["agents"][0].as_str().unwrap_or_default())
        } else {
            r.s("name")
        };
        let windows=q["windows"].items().iter().map(|p|json!({"id":p["id"],"label":p["label"],"remaining_percent":p["remaining_percent"],"resets_at_ms":p["resets_at_ms"],"window_minutes":p["window_minutes"]})).collect::<Vec<_>>();
        visible.push(json!({"id":r["id"],"name":name,"agents":r["agents"],"quota":{
            "windows":windows,"status":q["status"],"email":q["email"],"plan":q["plan"],"observed_at_ms":q["observed_at_ms"]}}));
    }
    Value::Array(visible)
}

// Settings also display API spend. Apply the subscription failure policy
// in memory without replacing API rows with the sidebar's reduced roster.
fn reconcile_accounts(previous: &Value, report: &mut Value) -> bool {
    let failed = report["providers"].is_null();
    let saved = &previous["providers"];
    if failed {
        report["providers"] = saved.clone();
    }
    if let Some(rows) = report["providers"].as_array_mut() {
        for row in rows {
            if let Some(kept) = retained_quota(saved, row, failed) {
                for field in ["quota", "failures", "last_failure"] {
                    row[field] = kept[field].clone();
                }
            }
        }
    }
    retry_pending(&report["providers"])
}
fn retry_pending(rows: &Value) -> bool {
    rows.items()
        .iter()
        .any(|v| matches!(v.n("failures"), 1 | 2))
}
#[derive(Default)]
pub(super) struct Quota {
    settings_retry: Option<Instant>,
    host: String,
    request: u64,
    loading: bool,
    error: bool,
    next: Option<Instant>,
}

pub(crate) fn plan_badge(plan: &str, sm: bool, c: Colors) -> Div {
    let mut words = plan
        .split([' ', '-', '_'])
        .filter(|s| !s.is_empty())
        .peekable();
    if words
        .peek()
        .is_some_and(|s| s.eq_ignore_ascii_case("chatgpt") || s.eq_ignore_ascii_case("claude"))
    {
        words.next();
    }
    let text = words
        .map(|s| {
            let mut it = s.chars();
            it.next().unwrap().to_uppercase().collect::<String>() + it.as_str()
        })
        .collect::<Vec<_>>()
        .join(" ");
    let tier = text
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let tone: Hsla = match tier.as_str() {
        "pro" | "max" => rgb(if c.dark { 0x9466e8 } else { 0x8269b0 }).into(),
        "plus" => rgb(if c.dark { 0x388ddd } else { 0x527cb1 }).into(),
        "team" | "business" | "enterprise" => rgb(if c.dark { 0xcc8518 } else { 0xb27324 }).into(),
        _ => c.sub,
    };
    label(text, ty::META_HEADING, c.text.blend(tone.opacity(0.68)))
        .rounded(px(6.))
        .px(px(if sm { 4. } else { 8. }))
        .py(px(2.))
        .bg(tone.opacity(0.13))
}
pub(crate) fn duration(p: &Value, zh: bool) -> String {
    match p.n("window_minutes") {
        10080 => tr("weekly"),
        0 => String::new(),
        n if n % 60 == 0 => tr("quotaHours").replace("{value}", &(n / 60).to_string()),
        n => format!("{n} {}", if zh { "分钟" } else { "min" }),
    }
}
fn window_label(p: &Value, zh: bool) -> String {
    let period = duration(p, zh);
    if period.is_empty() {
        return p.s("label").to_owned();
    }
    let kind = p.s("id").split('/').next().unwrap_or_default();
    if matches!(kind, "codex" | "five_hour" | "seven_day") {
        return period;
    }
    let name = kind
        .strip_prefix("seven_day_")
        .unwrap_or_else(|| p.s("label").split(" · ").next().unwrap_or_default());
    if name.is_empty() {
        period
    } else {
        format!("{name} · {period}")
    }
}
pub(crate) fn reset_label(p: &Value, zh: bool) -> Option<String> {
    let ms = p.n("resets_at_ms");
    if ms <= 0 {
        return None;
    }
    let at = chrono::DateTime::from_timestamp_millis(ms)?.with_timezone(&chrono::Local);
    let date = if at.date_naive() == chrono::Local::now().date_naive() {
        tr("today").to_lowercase()
    } else {
        at.format(if zh { "%-m月%-d日" } else { "%b %-d" })
            .to_string()
    };
    let time = at
        .format(if zh { "%H:%M" } else { "%-I:%M %p" })
        .to_string();
    Some(
        tr("resetsAt")
            .replace("{value}", &date)
            .replace("{value2}", &time),
    )
}
fn quota_tone(left: f64, c: Colors, summary: bool) -> Hsla {
    if left == 0. {
        c.red
    } else if left <= 20. {
        rgb(if c.dark { 0xcf851d } else { 0xb27324 }).into()
    } else if !c.dark {
        rgb(0x3264c5).into()
    } else {
        rgb(if summary { 0x219d97 } else { 0x218e89 }).into()
    }
}
fn meter_bar(left: f64, height: f32, tint: Hsla, track: Hsla) -> Div {
    div().h(px(height)).rounded_full().bg(track).child(
        div()
            .h_full()
            .rounded_full()
            .bg(tint)
            .w(relative((left / 100.).clamp(0., 1.) as f32)),
    )
}
pub(crate) fn quota_bar(left: f64, height: f32, c: Colors) -> Div {
    let tint = quota_tone(left, c, false);
    meter_bar(left, height, tint, tint.opacity(0.13))
}
pub(crate) fn remaining(p: &Value, c: Colors) -> Div {
    let left = p["remaining_percent"].as_f64();
    let tint = left.map_or(c.sub, |n| {
        c.text.blend(quota_tone(n, c, false).opacity(0.70))
    });
    label(
        left.map_or_else(
            || "—".into(),
            |n| tr("quotaRemaining").replace("{value}", &n.to_string()),
        ),
        ty::QUOTA_VALUE,
        tint,
    )
    .flex_none()
}
impl Cala {
    fn quota_data(&self) -> &Value {
        self.prefs
            .quotas
            .get(&owner(&self.prefs.project))
            .unwrap_or(&Value::Null)
    }
    pub(super) fn quota_state(&self, v: &mut Value) {
        v["quota_open"] = json!(self.panel == Some(Panel::Quota));
        v["quota_count"] = json!(self.quota_data().items().len());
        v["quota_loading"] = json!(self.quota.loading);
        v["quota_request"] = json!(self.quota.request);
    }
    pub(super) fn update_quota(&mut self, refresh: bool, w: &mut Window, cx: &mut Cx) {
        let host = owner(&self.prefs.project);
        if self.core.is_none()
            || self.quota.host == host
                && (self.quota.loading
                    || !refresh && self.quota.next.is_some_and(|next| Instant::now() < next))
        {
            return;
        }
        let request = self.quota.request + 1;
        self.quota = Quota {
            settings_retry: self.quota.settings_retry,
            host: host.clone(),
            request,
            loading: true,
            ..Default::default()
        };
        let path = routed(
            &host,
            if refresh {
                "providers/usage?settings=false&refresh=true"
            } else {
                "providers/usage?settings=false"
            },
        );
        self.job(
            w,
            cx,
            move |core| core.get(&path),
            move |a, result, _, cx| {
                if request != a.quota.request {
                    return;
                }
                a.apply_quota(host, result.as_ref().ok());
                cx.notify()
            },
        );
        cx.notify()
    }

    pub(crate) fn settings_quota(&mut self, report: &mut Value) {
        let host = owner(&self.prefs.project);
        if host == self.preferences_host() && !report["providers"].is_null() {
            self.quota.request += 1;
            self.quota.host = host.clone();
            self.apply_quota(host, Some(report));
        }
        self.quota.settings_retry = reconcile_accounts(self.data("account-usage"), report)
            .then(|| Instant::now() + Duration::from_secs(30));
    }
    pub(crate) fn retry_settings_quota(&mut self, w: &mut Window, cx: &mut Cx) {
        if self
            .quota
            .settings_retry
            .is_some_and(|at| Instant::now() >= at)
        {
            self.quota.settings_retry = None;
            if matches!(self.page, Page::Settings(4) | Page::Setup(1))
                && retry_pending(&self.data("account-usage")["providers"])
            {
                self.load(
                    "account-usage",
                    &self.setting_path("providers/usage?settings=false"),
                    w,
                    cx,
                );
            }
        }
    }
    fn apply_quota(&mut self, host: String, report: Option<&Value>) {
        let saved = self.prefs.quotas.get(&host).unwrap_or(&Value::Null);
        let rows = roster(saved, report);
        let retry = retry_pending(&rows);
        self.quota.next = Some(Instant::now() + Duration::from_secs(if retry { 30 } else { 180 }));
        self.quota.loading = false;
        self.quota.error = report.is_none_or(|v| {
            v["providers"]
                .items()
                .iter()
                .any(|r| r["quota"].s("status") == "unavailable")
        });
        if &rows != saved {
            self.prefs.quotas.insert(host, rows);
            self.prefs.save()
        }
    }
    pub(super) fn quota_rows(&self, rail: bool, cx: &Cx) -> Option<Stateful<Div>> {
        let c = self.colors;
        let rows = self.quota_data().items();
        if rows.is_empty() && (rail || !self.quota.loading && !self.quota.error) {
            return None;
        }
        let track = if c.dark {
            Hsla::from(rgb(0xc4d4f5)).opacity(0.08)
        } else {
            c.seam.opacity(0.52)
        };
        let many = rows.iter().take(3).any(|q| periods(q).len() > 1);
        let mut summary = trigger("quota", cx, |a, w, cx| a.show(Panel::Quota, w, cx))
            .flex_col()
            .items_start()
            .flex_none()
            .px(px(if rail { 8. } else { 6. }))
            .pt(px(5.))
            .pb(px(6.))
            .gap(px(6.))
            .rounded(px(9.))
            .hover(move |s| s.bg(c.selected))
            .when(self.panel == Some(Panel::Quota), |v| v.bg(c.selected))
            .when(rail, |v| {
                v.w(px(36.)).min_h(px(36.)).justify_center().gap(px(4.))
            })
            .when(!rail, |v| {
                v.mt(px(8.)).mb(px(4.)).child(
                    row()
                        .w_full()
                        .h(px(23.))
                        .pb(px(4.))
                        .child(label(tr("remainingQuota"), ty::NOTE, c.sub))
                        .child(spacer())
                        .when(rows.len() > 3, |v| {
                            v.child(label(format!("+{}", rows.len() - 3), ty::META, c.sub))
                        })
                        .when(rows.len() <= 3, |v| {
                            v.child(icon("chevron-right", 13., c.sub))
                        }),
                )
            });
        for (i, r) in rows.iter().take(3).enumerate() {
            let q = &r["quota"];
            let agent = r["agents"][0].as_str().unwrap_or_default();
            let plan = q.s("plan");
            let periods = periods(r);
            let mut bars = col()
                .gap(px(if rail { 2. } else { 4. }))
                .when(rail, |v| v.w_full())
                .when(!rail, |v| v.flex_1());
            let mut hint = [r.s("name"), plan, q.s("email")]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            if periods.is_empty() && !rail {
                bars = bars.child(label("—", ty::CONTROL, c.sub).text_right())
            }
            for p in &periods {
                let left = p["remaining_percent"].as_f64().unwrap_or_default();
                hint += &format!(
                    "\n{} · {left}%",
                    window_label(p, self.prefs.locale.starts_with("zh"))
                );
                let bar = meter_bar(
                    left,
                    if rail {
                        3.
                    } else if many {
                        4.
                    } else {
                        5.
                    },
                    quota_tone(left, c, true),
                    track,
                );
                if rail {
                    bars = bars.child(bar);
                    continue;
                }
                let time = match p.n("window_minutes") {
                    300 => "5h",
                    10080 => "7d",
                    _ => "",
                };
                let style = if many { ty::META } else { ty::CAPTION };
                bars = bars.child(
                    row()
                        .gap(px(5.))
                        .h(style.leading())
                        .when(many, |v| {
                            v.child(label(time, ty::META, c.sub).w(px(16.)).text_right())
                        })
                        .child(bar.flex_1())
                        .child(
                            label(
                                format!("{left}%"),
                                style,
                                if left == 0. { c.red } else { c.text },
                            )
                            .w(px(35.))
                            .text_right(),
                        ),
                )
            }
            summary = summary.child(
                row()
                    .id(("quota-row", i))
                    .gap(px(8.))
                    .w_full()
                    .when(!rail, |v| {
                        // Keep the plan inside the account column so all meters line up.
                        let account = row()
                            .w(px(92.))
                            .flex_none()
                            .gap(px(4.))
                            .child(agent_mark(agent, 15., c))
                            .child(
                                label(r.s("name").to_owned(), ty::CAPTION, c.text)
                                    .flex_1()
                                    .min_w_0(),
                            )
                            .when(!plan.is_empty(), |v| {
                                v.child(plan_badge(plan, true, c).max_w(px(48.)).flex_none())
                            });
                        v.min_h(px(28.))
                            .when(periods.len() > 1, |v| v.py(px(4.)))
                            .child(account)
                    })
                    .child(bars)
                    .tooltip(move |w, cx| {
                        gpui_component::tooltip::Tooltip::new(hint.clone()).build(w, cx)
                    }),
            );
        }
        Some(summary)
    }
    pub(super) fn quota_panel(&self, w: &Window, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let rows = self.quota_data().items();
        let zh = self.prefs.locale.starts_with("zh");
        let mut list = col()
            .id("accounts")
            .overflow_y_scroll()
            .max_h((w.viewport_size().height * 0.6).min(px(520.)))
            .px(px(16.));
        if rows.is_empty() {
            list = list.child(
                label(
                    tr(if self.quota.loading {
                        "loadingQuota"
                    } else if self.quota.error {
                        "couldNotLoadQuota"
                    } else {
                        "noQuotaData"
                    }),
                    ty::CONTROL,
                    c.sub,
                )
                .py(px(16.)),
            )
        }
        for (i, r) in rows.iter().enumerate() {
            let agent = r["agents"][0].as_str().unwrap_or_default();
            let q = &r["quota"];
            let mut account = col()
                .flex_none()
                .py(px(16.))
                .when(i > 0, |v| v.border_t_1().border_color(c.seam))
                .child(
                    row()
                        .gap(px(8.))
                        .h(px(20.))
                        .child(agent_mark(agent, 16., c))
                        .child(label(r.s("name").to_string(), ty::ACTION, c.text))
                        .when(!q.s("plan").is_empty(), |v| {
                            v.child(plan_badge(q.s("plan"), false, c).max_w(relative(0.5)))
                        }),
                )
                .when(!q.s("email").is_empty(), |v| {
                    v.child(
                        label(q.s("email").to_string(), ty::CONTROL, c.sub)
                            .ml(px(24.))
                            .mt(px(4.)),
                    )
                });
            if q["windows"].items().is_empty() {
                account = account.child(
                    label(
                        tr(if self.quota.loading {
                            "loadingQuota"
                        } else if q.s("status") == "unavailable" {
                            "couldNotLoadQuota"
                        } else {
                            "quotaUnavailable"
                        }),
                        ty::CONTROL,
                        c.sub,
                    )
                    .mt(px(10.)),
                )
            }
            for (index, p) in q["windows"].items().iter().enumerate() {
                account = account.child(
                    col()
                        .gap(px(4.))
                        .mt(px(if index == 0 { 10. } else { 12. }))
                        .child(
                            row()
                                .gap(px(12.))
                                .h(px(16.))
                                .child(label(window_label(p, zh), ty::CONTROL, c.sub).flex_1())
                                .child(remaining(p, c)),
                        )
                        .when_some(p["remaining_percent"].as_f64(), |v, n| {
                            v.child(quota_bar(n, 5., c))
                        })
                        .when_some(reset_label(p, zh), |v, s| {
                            v.child(label(s, ty::LIST_META, c.sub))
                        }),
                );
            }
            list = list.child(account);
        }
        popup("account-quota", 344., c)
            .max_w(px(344.))
            .p_0()
            .gap_0()
            .child(
                row()
                    .flex_none()
                    .h(px(45.))
                    .pl(px(16.))
                    .pr(px(8.))
                    .border_b_1()
                    .border_color(c.seam)
                    .child(label(tr("accountQuota"), ty::ACTION, c.text))
                    .child(spacer())
                    .child(
                        tool("refresh", "refresh-cw", c, cx, |a, w, cx| {
                            a.update_quota(true, w, cx)
                        })
                        .tool_label(tr("refreshQuota"))
                        .size(px(32.))
                        .when(self.quota.loading, |v| v.opacity(0.5)),
                    ),
            )
            .child(list)
            .child(
                action("manage-quota", cx, Self::manage_subscriptions)
                    .flex_none()
                    .h(px(44.))
                    .border_t_1()
                    .border_color(c.seam)
                    .px(px(16.))
                    .hover(move |s| s.bg(c.weak))
                    .child(label(tr("manageSubscriptions"), ty::BODY, c.text))
                    .child(spacer())
                    .child(icon("chevron-right", 15., c.sub)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    fn report(q: Value) -> Value {
        json!({"providers":[{"id":"one","builtin":true,"agents":["codex"],"config":"not display data","quota":q}]})
    }
    #[test]
    fn sidebar_quota_uses_the_summary_palette_and_low_threshold() {
        let dark = Colors::new(true);
        assert_eq!(quota_tone(91., dark, true), Hsla::from(rgb(0x219d97)));
        assert_eq!(quota_tone(20., dark, true), Hsla::from(rgb(0xcf851d)));
        assert_eq!(quota_tone(0., dark, true), dark.red);
        assert_eq!(
            quota_tone(91., Colors::new(false), true),
            Hsla::from(rgb(0x3264c5))
        );
    }
    #[test]
    fn retry_and_identity() {
        let good = report(json!({"status":"ok","email":"a","windows":[{"remaining_percent":74}]}));
        let saved = roster(&Value::Null, Some(&good));
        assert!(saved[0]["config"].is_null());
        let fail = report(json!({"status":"unavailable","failed_at_ms":2}));
        let first = roster(&saved, Some(&fail));
        assert_eq!(first[0].n("failures"), 1);
        assert_eq!(roster(&first, Some(&fail)), first);
        let second = roster(&first, None);
        assert_eq!(second[0]["quota"]["windows"][0].n("remaining_percent"), 74);
        let third = roster(&second, None);
        assert_eq!(third[0]["quota"].s("status"), "unavailable");
        assert!(periods(&third[0]).is_empty());
        assert_eq!(roster(&second, Some(&good)), saved);
        let other = report(json!({"status":"unavailable","email":"b"}));
        assert!(periods(&roster(&saved, Some(&other))[0]).is_empty());
        assert!(
            roster(&saved, Some(&json!({"providers":[]})))
                .items()
                .is_empty()
        );
    }
    #[test]
    fn settings_keep_api_spend_and_expire_only_failed_subscriptions() {
        let mut current =
            report(json!({"status":"ok","email":"a","windows":[{"remaining_percent":74}]}));
        current["providers"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":"api","usage":{"total_tokens":160}}));
        for attempt in 1..=3 {
            let mut failed = json!({"error":"offline"});
            assert_eq!(reconcile_accounts(&current, &mut failed), attempt < 3);
            assert_eq!(failed["providers"][1], current["providers"][1]);
            assert_eq!(periods(&failed["providers"][0]).is_empty(), attempt == 3);
            current = failed;
        }
        let mut removed = json!({"providers":[]});
        assert!(!reconcile_accounts(&current, &mut removed));
        assert!(removed["providers"].items().is_empty());
    }
    #[test]
    fn choose_periods() {
        let mut p = json!({"quota":{"windows":[{"remaining_percent":2},{"remaining_percent":45,"window_minutes":10080},{"remaining_percent":64,"window_minutes":300}]}});
        assert_eq!(
            periods(&p)
                .iter()
                .map(|v| v.n("remaining_percent"))
                .collect::<Vec<_>>(),
            [64, 45]
        );
        p["quota"]["windows"][1]["remaining_percent"] = Value::Null;
        assert_eq!(periods(&p)[0].n("remaining_percent"), 2);
    }
}
