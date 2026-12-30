use super::*;

fn part(kind: &str) -> (usize, &'static str) {
    match kind {
        "messages" => (0, "contextMessages"),
        "results" => (0, "contextResults"),
        "calls" => (0, "contextCalls"),
        "skills" => (1, ""),
        "system" => (2, ""),
        "tools" => (3, ""),
        "instructions" => (4, "contextProject"),
        "developer" => (4, "contextDeveloper"),
        "memory" => (4, "contextMemory"),
        _ => (5, ""),
    }
}
fn reason(value: &str) -> String {
    match value {
        "unsupported" => tr("thisAgentDoesNotSupportCompaction"),
        "compacting" => tr("compacting"),
        "waiting_for_user" => tr("resolveThePendingRequestFirst"),
        "running" => tr("availableAfterThisTurn"),
        "no_session" => tr("sessionHasNotStarted"),
        "session_offline" => tr("sessionIsOffline"),
        "switch_pending" => tr("agentSwitchPending"),
        _ => value.into(),
    }
}
use crate::statistics::count;
use gpui_component::scroll::Scrollbar;

#[derive(Default)]
pub struct State {
    pub status: Value,
    usage: Value,
    breakdown: Value,
    loading: bool,
    reading: bool,
    open: [bool; 6],
    filter: Option<Entity<InputState>>,
    rows: Option<ListState>,
    scroll: ScrollHandle,
    checking: bool,
    sending: bool,
    retry: Option<String>,
    error: String,
}

#[derive(Default, Debug)]
struct Skill {
    name: String,
    listing: i64,
    body: i64,
    occurrences: i64,
}
impl Skill {
    fn total(&self) -> i64 {
        self.listing + self.body
    }
    fn row(&self, c: Colors) -> Div {
        let mut name = col()
            .flex_1()
            .typography(ty::CAPTION)
            .text_color(c.text)
            .child(self.name.clone());
        if self.body > 0 {
            name = name.child(label(
                tr("contextSkillSources")
                    .replace("{catalog}", &count(Some(self.listing)))
                    .replace("{body}", &count(Some(self.body))),
                ty::NOTE,
                c.sub,
            ));
        }
        let times = (self.occurrences > 0).then_some(self.occurrences);
        row()
            .w_full()
            .min_h(px(28.))
            .flex_none()
            .border_t_1()
            .border_color(c.seam)
            .py(px(4.))
            .gap(px(6.))
            .child(name)
            .child(
                label(count(times), ty::CONTROL, c.text)
                    .w(px(56.))
                    .text_right(),
            )
            .child(
                label(count(Some(self.total())), ty::CONTROL, c.text)
                    .w(px(52.))
                    .text_right(),
            )
    }
}
struct Catalog {
    shared: i64,
    entries: Vec<Skill>,
}
impl Catalog {
    fn from_usage(data: &Value) -> Self {
        let mut entries = HashMap::new();
        let mut shared = data.n("catalog_tokens");
        for skill in data["catalog_entries"].items() {
            let name = skill.s("name");
            let listing = skill.n("tokens");
            shared -= listing;
            entries.insert(
                name,
                Skill {
                    name: name.into(),
                    listing,
                    occurrences: skill.n("occurrences"),
                    body: 0,
                },
            );
        }
        for skill in data["skills"].items() {
            let name = skill.s("name");
            entries
                .entry(name)
                .or_insert_with(|| Skill {
                    name: name.into(),
                    ..Skill::default()
                })
                .body = skill.n("tokens");
        }
        let mut entries: Vec<_> = entries.into_values().collect();
        entries.sort_by(|a, b| b.total().cmp(&a.total()).then_with(|| a.name.cmp(&b.name)));
        Self { shared, entries }
    }
    fn filter(&mut self, needle: &str) {
        let needle = needle.trim().to_lowercase();
        if !needle.is_empty() {
            self.entries
                .retain(|e| e.name.to_lowercase().contains(&needle))
        }
    }
}
fn tone(used: Option<f64>, c: Colors) -> Hsla {
    match used {
        Some(n) if n >= 90. => rgb(if c.dark { 0xf1919b } else { 0xc44854 }).into(),
        Some(n) if n >= 60. => c.attention,
        Some(_) => c.done,
        None => c.sub,
    }
}
fn share(n: i64, total: i64) -> String {
    if n <= 0 || total <= 0 {
        return "—".into();
    }
    let f = n as f64 * 100. / total as f64;
    if f < 0.1 {
        "<0.1%".into()
    } else {
        format!("{}%", format!("{f:.1}").trim_end_matches(".0"))
    }
}
fn usage_label(v: Option<f64>) -> String {
    v.map_or("—".into(), |x| format!("{x:.0}%"))
}
fn usage(v: &Value) -> Option<f64> {
    v["remaining_percent"]
        .as_f64()
        .map(|n| (100. - n).clamp(0., 100.))
}
impl State {
    pub(crate) fn active_id(&self) -> Option<&str> {
        let op = &self.status["operation"];
        (op.s("status") == "running" && !op.s("id").is_empty()).then(|| op.s("id"))
    }
    pub fn running(&self) -> bool {
        self.sending
            || self.status["operation"].s("status") == "running"
            || self.status.s("reason") == "compacting"
    }
    fn measured(&self) -> &Value {
        if self.running() || self.breakdown["used_tokens"].is_null() {
            &self.usage
        } else {
            &self.breakdown
        }
    }
}
pub fn meter(
    state: &State,
    layout: session::ComposerWidth,
    c: Colors,
    opened: bool,
    cx: &Cx,
) -> Stateful<Div> {
    let used = usage(state.measured());
    let color = tone(used, c);
    // Same 20-unit SVG as ContextWindow.tsx. GPUI caches each percentage
    // as a small alpha mask, reusing the existing icon pipeline.
    let arc = if let Some(pct) = used {
        let dash = std::f64::consts::TAU * 8. * pct.round() / 100.;
        let data = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20" fill="none" stroke="black" stroke-width="2">
            <circle cx="10" cy="10" r="8" opacity=".18"/>
            <circle cx="10" cy="10" r="8" stroke-dasharray="{dash:.3} 51" transform="rotate(-90 10 10)"/>
        </svg>"#
        );
        svg()
            .data(data.as_bytes())
            .size(px(21.))
            .flex_none()
            .text_color(color)
    } else {
        icon("circle", 21., color)
    };
    let reading = usage_label(used);
    trigger("context", cx, |a, w, cx| a.show(Panel::Context, w, cx))
        .tool_label(tr("contextUsedPercent").replace("{value}", &reading))
        .h(px(32.))
        .flex_none()
        .gap(px(if layout == session::ComposerWidth::Wide {
            8.
        } else {
            4.
        }))
        .px(px(8.))
        .rounded(px(7.))
        .hover(move |v| v.bg(c.selected))
        .when(opened, |v| v.bg(c.selected))
        .child(arc)
        .when(layout != session::ComposerWidth::Tiny, |v| {
            v.child(label(reading, ty::CAPTION, color).font_features(tabular_numbers()))
        })
}
impl Cala {
    // Only non-compact, open sessions need the context measurement.
    // Reuse the first task request that also loads the original prompt.
    pub(crate) fn read_meter(&mut self, initial: bool, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = self.chat.as_mut() else { return };
        let field = ch.input.entity_id();
        if !initial && ch.context.reading {
            return;
        }
        let mut route = resource("tasks", &ch.id, "");
        if !initial {
            route.push_str("?metrics=true")
        }
        ch.context.reading = true;
        self.job(
            w,
            cx,
            move |core| core.get(&route),
            move |app, result, w, cx| {
                let current = app
                    .chat
                    .as_ref()
                    .is_some_and(|ch| ch.input.entity_id() == field);
                let Some(ch) = app.chat_by_field(field) else {
                    return;
                };
                ch.context.reading = false;
                let Ok(mut task) = result else { return };
                let usage = task["session"]
                    .get("context_usage")
                    .cloned()
                    .unwrap_or_default();
                let changed = ch.context.usage != usage;
                if changed {
                    ch.context.usage = usage;
                    ch.context.loading = false;
                    ch.context.breakdown = Value::Null;
                }
                if current && initial {
                    app.queries.insert("task-detail".into(), task.take());
                }
                if current && changed {
                    app.read_breakdown(w, cx)
                }
                if initial || changed {
                    cx.notify()
                }
            },
        )
    }
    fn read_breakdown(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.panel != Some(Panel::Context) {
            return;
        }
        let Some(ch) = &mut self.chat else { return };
        if ch.context.usage.n("used_tokens") == 0 || ch.context.running() {
            return;
        }
        let route = resource("tasks", &ch.id, "session/context");
        let field = ch.input.entity_id();
        let version = ch.context.usage.clone();
        ch.context.loading = true;
        self.job(
            w,
            cx,
            move |core| core.get(&route),
            move |app, result, _, cx| {
                let Some(ch) = app.chat_by_field(field) else {
                    return;
                };
                if ch.context.usage != version {
                    return;
                }
                ch.context.loading = false;
                ch.context.breakdown = result.unwrap_or_default();
                cx.notify()
            },
        );
    }
    pub(crate) fn load_context(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = &mut self.chat else { return };
        ch.context.open = [false; 6];
        ch.context.scroll = ScrollHandle::new();
        ch.context.filter = None;
        ch.context.rows = None;
        self.read_breakdown(w, cx);
        self.poll_compact(w, cx)
    }
    pub(crate) fn poll_compact(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = &mut self.chat else { return };
        let state = &mut ch.context;
        if self.panel != Some(Panel::Context) && !state.running() || state.checking || state.sending
        {
            return;
        }
        let route = resource("tasks", &ch.id, "session/compact");
        let field = ch.input.entity_id();
        let before = state.status["operation"].s("id").to_owned();
        state.checking = true;
        self.job(
            w,
            cx,
            move |core| core.get(&route),
            move |app, result, w, cx| {
                let current = app
                    .chat
                    .as_ref()
                    .is_some_and(|ch| ch.input.entity_id() == field);
                let Some(ch) = app.chat_by_field(field) else {
                    return;
                };
                let state = &mut ch.context;
                state.checking = false;
                let previous = &state.status["operation"];
                if state.sending || previous.s("id") != before {
                    return;
                }
                match result {
                    Ok(status) => {
                        let op = &status["operation"];
                        let completed = op.s("status") == "succeeded"
                            && (previous.s("id") != op.s("id")
                                || previous.s("status") != "succeeded");
                        let refresh =
                            state.running() && matches!(op.s("status"), "failed" | "cancelled");
                        if !op.s("id").is_empty() && previous.s("id") != op.s("id") {
                            state.retry = None;
                        }
                        state.status = status;
                        state.error.clear();
                        if current && refresh {
                            app.read_breakdown(w, cx)
                        } else if completed {
                            state.usage = Value::Null;
                            state.breakdown = Value::Null;
                            state.loading = false;
                            ch.transcript.ended = false;
                            if current {
                                app.poll_board(true, w, cx);
                                app.poll_session(w, cx);
                                app.read_meter(false, w, cx);
                            }
                        }
                    }
                    Err(e) => state.error = e.to_string(),
                }
                cx.notify()
            },
        )
    }
    fn compact(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = &mut self.chat else { return };
        let state = &mut ch.context;
        if state.sending {
            return;
        }
        if let Some(id) = state.active_id() {
            let route = resource(
                "tasks",
                &ch.id,
                &format!("interrupt?compact_id={}", enc(id)),
            );
            let field = ch.input.entity_id();
            state.sending = true;
            state.error.clear();
            self.job(
                w,
                cx,
                move |core| core.request("POST", &route, Value::Null),
                move |a, result, w, cx| {
                    let Some(ch) = a.chat_by_field(field) else {
                        return;
                    };
                    ch.context.sending = false;
                    if let Err(e) = result {
                        ch.context.error = e.to_string()
                    } else if a
                        .chat
                        .as_ref()
                        .is_some_and(|ch| ch.input.entity_id() == field)
                    {
                        a.poll_compact(w, cx)
                    }
                    cx.notify()
                },
            );
            cx.notify();
            return;
        }
        if !state.status.yes("can_compact") {
            return;
        }
        let field = ch.input.entity_id();
        let route = resource("tasks", &ch.id, "session/compact");
        let key = state
            .retry
            .get_or_insert_with(|| uuid::Uuid::new_v4().to_string())
            .clone();
        state.sending = true;
        state.error.clear();
        self.job(
            w,
            cx,
            move |core| core.send("POST", &route, Value::Null, Some(&key)),
            move |app, result, _, cx| {
                let Some(ch) = app.chat_by_field(field) else {
                    return;
                };
                let state = &mut ch.context;
                state.sending = false;
                match result {
                    Ok(op) => {
                        ch.transcript.ended = false;
                        state.retry = None;
                        state.status =
                            json!({"can_compact":false,"operation":op,"reason":"compacting"});
                    }
                    Err(e) => {
                        state.error = e.to_string();
                        if state.error.starts_with("HTTP 409") {
                            state.retry = None
                        }
                    }
                }
                cx.notify()
            },
        )
    }
    fn toggle_context(&mut self, i: usize, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = &mut self.chat else { return };
        let state = &mut ch.context;
        state.open[i] = !state.open[i];
        if i != 1 {
            return;
        }
        if !state.open[i] {
            state.rows = None;
            state.filter = None;
            self.panel_focus.focus(w, cx);
            return;
        }
        let n = Catalog::from_usage(&state.breakdown).entries.len();
        if n <= 6 {
            return;
        }
        let field = cx.new(|cx| {
            InputState::new(w, cx)
                .placeholder(tr("contextSkillSearch").replace("{count}", &n.to_string()))
        });
        cx.subscribe(&field, |app, field, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change)
                && let Some(ch) = &app.chat
                && ch.context.filter.as_ref() == Some(&field)
            {
                if let Some(list) = &ch.context.rows {
                    list.reset(0)
                }
                cx.notify()
            }
        })
        .detach();
        state.filter = Some(field);
        state.rows =
            Some(ListState::new(n, ListAlignment::Top, px(96.)).with_uniform_item_height(px(28.)));
    }
    pub(crate) fn context_state(&self, state: &mut Value, cx: &App) {
        let Some(ch) = &self.chat else { return };
        let view = &ch.context;
        let data = view.measured();
        let mut catalog = Catalog::from_usage(data);
        if let Some(field) = &view.filter {
            catalog.filter(&field.read(cx).value())
        }
        state["ctx_limit"] = data["limit_tokens"].clone();
        state["ctx_cancellable"] = json!(view.active_id().is_some() && !view.sending);
        state["ctx_used"] = data["used_tokens"].clone();
        state["ctx_matches"] = json!(catalog.entries.len());
        state["ctx_shared"] = json!(catalog.shared);
        state["ctx_first"] = json!(catalog.entries.first().map(|v| &v.name));
        state["ctx_compact"] = view.status["operation"]["status"].clone();
        state["ctx_allowed"] = view.status["can_compact"].clone();
        state["ctx_skills"] = json!(view.open[1]);
        state["ctx_messages"] = json!(view.open[0]);
    }
    fn context_skills(&self, state: &State, data: &Value, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let mut catalog = Catalog::from_usage(data);
        let mut body = col().px(px(8.)).pt(px(4.)).pb(px(2.)).flex_none();
        if data.n("catalogs") > 0 {
            let total =
                tr("contextCatalogCount").replace("{count}", &data.n("catalogs").to_string());
            let mut line = row()
                .justify_between()
                .flex_wrap()
                .min_h(px(16.))
                .mb(px(4.))
                .child(label(total, ty::META, c.sub));
            if catalog.shared > 0 {
                let n = count(Some(catalog.shared));
                let shared = if data["catalog_entries"].items().is_empty() {
                    format!("{} {n}", tr("contextCatalog"))
                } else {
                    tr("contextCatalogShared").replace("{tokens}", &n)
                };
                line = line.child(label(shared, ty::META, c.sub))
            }
            body = body.child(line)
        }
        if catalog.entries.is_empty() {
            return body;
        }
        let mut header = row().h(px(28.)).mb(px(4.)).gap(px(6.)).flex_none();
        if let Some(field) = &state.filter {
            catalog.filter(&field.read(cx).value());
            let active = field.focus_handle(cx).is_focused(w);
            header = header.child(
                row()
                    .flex_1()
                    .gap(px(4.))
                    .h(px(26.))
                    .px(px(5.))
                    .bg(c.selected)
                    .rounded(px(6.))
                    .border_1()
                    .border_color(if active {
                        rgb(0x9568ec).into()
                    } else {
                        transparent_black()
                    })
                    .child(icon("search", 13., c.sub))
                    .child(
                        Input::new(field)
                            .flex_1()
                            .cleanable(true)
                            .p_0()
                            .text_size(ty::META.size())
                            .appearance(false)
                            .bordered(false)
                            .focus_bordered(false),
                    ),
            )
        } else {
            header = header.child(label(tr("contextSkills"), ty::META, c.sub).flex_1())
        }
        body = body.child(
            header
                .child(
                    label(tr("contextSkillListings"), ty::META, c.sub)
                        .w(px(56.))
                        .text_right(),
                )
                .child(
                    label(tr("tokenUnit"), ty::META, c.sub)
                        .w(px(52.))
                        .text_right(),
                ),
        );
        if let Some(rows) = &state.rows {
            let count = catalog.entries.len();
            if count != rows.item_count() {
                rows.reset_with_uniform_height(count, px(28.))
            }
            let mut pane = col()
                .relative()
                .flex_none()
                .h(px(168.).min(w.viewport_size().height * 0.26));
            if count == 0 {
                pane = pane.child(
                    label(tr("noMatches"), ty::CONTROL, c.sub)
                        .mt(px(12.))
                        .text_center(),
                )
            } else {
                let scroll = count > 6
                    || catalog
                        .entries
                        .iter()
                        .map(|r| if r.body > 0 { 44 } else { 28 })
                        .sum::<i32>()
                        > 168;
                let view = list(rows.clone(), move |i, _, _| {
                    catalog.entries[i].row(c).into_any_element()
                })
                .size_full();
                pane = pane
                    .child(
                        col()
                            .size_full()
                            .when(scroll, |v| v.pr(px(scrollbar_gutter(cx))))
                            .child(view),
                    )
                    .when(scroll, |v| {
                        v.child(
                            div().absolute().inset_0().child(
                                Scrollbar::vertical(rows)
                                    .viewport_from_layout()
                                    .styles(|s| {
                                        s.track(|t| t.width(px(11.)).bg(c.bg)).thumb(|t| {
                                            t.width(px(6.)).inset(px(2.5)).bg(c.text.opacity(0.25))
                                        })
                                    }),
                            ),
                        )
                    });
            }
            body.child(pane)
        } else {
            body.children(catalog.entries.iter().map(|item| item.row(c)))
        }
    }
    pub(crate) fn context_view(&self, state: &State, w: &Window, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let data = state.measured();
        let used = usage(data);
        let total = data.n("used_tokens");
        let mut sums = [0; 6];
        let mut details: [Vec<(String, i64)>; 6] = Default::default();
        for v in data["parts"].items() {
            let (i, key) = part(v.s("kind"));
            sums[i] += v.n("tokens");
            if !key.is_empty() {
                details[i].push((tr(key), v.n("tokens")))
            }
        }
        let skills = data.n("catalogs") > 0 || !data["skills"].items().is_empty();
        let keys = [
            "contextConversation",
            "contextSkills",
            "contextSystem",
            "contextTools",
            "contextInstructions",
            "contextOther",
        ];
        let colors = [0x4385f8, 0x9568ec, 0x25b2a4, 0xf79639, 0x6bac67, 0x9da3af];
        let mut meter = row()
            .id("context-usage")
            .role(gpui::Role::Meter)
            .aria_label(tr("contextUsed"))
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(100.)
            .when_some(used, |v, n| {
                v.aria_numeric_value(n).aria_value(usage_label(Some(n)))
            })
            .when(used.is_none(), |v| v.aria_value(tr("noMeasurement")))
            .h(px(9.))
            .mt(px(10.))
            .mb(px(16.))
            .rounded_full()
            .overflow_hidden()
            .bg(c.selected)
            .flex_none();
        let fraction = used.unwrap_or_default() as f32 / 100.;
        let measured = sums.iter().sum::<i64>();
        if measured == 0 {
            meter = meter.child(
                div()
                    .h_full()
                    .w(relative(fraction))
                    .rounded_full()
                    .bg(c.sub.opacity(0.35)),
            )
        } else {
            let mut offset = 0;
            for (n, &sum) in sums.iter().enumerate() {
                if sum <= 0 {
                    continue;
                }
                meter = meter.child(
                    div()
                        .h_full()
                        .w(relative(fraction * sum as f32 / measured as f32))
                        .bg(rgb(colors[n]))
                        .when(offset == 0, |v| v.rounded_l(px(4.5)))
                        .when(offset + sum == measured && fraction >= 1., |v| {
                            v.rounded_r(px(4.5))
                        }),
                );
                offset += sum
            }
        }
        let trigger = self.popup.trigger;
        let width = px(350.).min(w.viewport_size().width - px(24.));
        let left = (trigger.right() - width)
            .min(w.viewport_size().width - width - px(12.))
            .max(px(12.));
        let bottom = (w.viewport_size().height - trigger.top() + px(10.)).max(px(15.));
        let loading = state.loading && !state.running() && state.breakdown.is_null();
        let root = popup("context-window", f32::from(width), c)
            .font_weight(FontWeight::NORMAL)
            .absolute()
            .left(left)
            .bottom(bottom)
            .max_h(w.viewport_size().height - bottom - px(12.))
            .p(px(16.))
            .gap_0()
            .rounded(px(14.))
            .child(
                row()
                    .h(px(24.))
                    .flex_none()
                    .child(label(tr("contextWindow"), ty::LARGE_TITLE, c.text))
                    .child(spacer())
                    .child(label(
                        tr("contextUsedPercent").replace("{value}", &usage_label(used)),
                        ty::CONTROL,
                        tone(used, c),
                    )),
            )
            .child(
                row()
                    .h(px(18.))
                    .mt(px(4.))
                    .flex_none()
                    .gap(px(6.))
                    .child(label(
                        format!(
                            "{} / {} {}",
                            count(data["used_tokens"].as_i64()),
                            count(data["limit_tokens"].as_i64()),
                            tr("tokenUnit")
                        ),
                        ty::CAPTION,
                        c.sub,
                    ))
                    .when(loading, |v| v.child(icon("loader-circle", 13., c.sub))),
            )
            .child(meter);
        let mut parts = col()
            .id("context-parts")
            .track_scroll(&state.scroll)
            .overflow_y_scroll()
            .border_y_1()
            .border_color(c.seam)
            .child(
                row()
                    .h(px(31.))
                    .pr(px(19.))
                    .flex_none()
                    .child(label(tr("contextEstimate"), ty::META, c.sub))
                    .child(spacer())
                    .child(label(tr("tokenUnit"), ty::META, c.sub))
                    .child(
                        label(tr("contextShare"), ty::META, c.sub)
                            .w(px(64.))
                            .text_right(),
                    ),
            );
        for i in 0..6 {
            let n = sums[i];
            let open = state.open[i];
            let mut line = row()
                .h(px(31.))
                .flex_none()
                .border_t_1()
                .border_color(c.seam)
                .child(
                    div()
                        .size(px(9.))
                        .rounded_full()
                        .bg(rgb(colors[i]))
                        .mr(px(8.)),
                )
                .child(label(tr(keys[i]), ty::CONTROL, c.text))
                .child(spacer())
                .when(loading, |v| {
                    let bar = || div().w(px(42.)).h(px(9.)).rounded(px(4.)).bg(c.selected);
                    v.child(bar()).child(div().w(px(22.))).child(bar())
                })
                .when(!loading, |v| {
                    v.child(label(count((n > 0).then_some(n)), ty::CONTROL, c.text))
                        .child(
                            label(share(n, total), ty::CONTROL, c.text)
                                .w(px(64.))
                                .text_right(),
                        )
                });
            if details[i].is_empty() && !(i == 1 && skills) {
                parts = parts.child(line.pr(px(19.)))
            } else {
                line = line.child(
                    icon(
                        if open {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        },
                        14.,
                        c.sub,
                    )
                    .ml(px(5.)),
                );
                parts = parts.child(
                    action(("parts", i), cx, move |a, w, cx| a.toggle_context(i, w, cx))
                        .aria_expanded(open)
                        .flex_none()
                        .child(line.w_full()),
                );
                if open {
                    let mut group = col()
                        .flex_none()
                        .py(px(4.))
                        .rounded(px(6.))
                        .bg(Hsla::from(rgb(colors[i])).opacity(0.09));
                    if i == 1 && skills {
                        group = group.child(self.context_skills(state, data, w, cx))
                    }
                    for (name, tokens) in &details[i] {
                        group = group.child(
                            row()
                                .h(px(25.))
                                .flex_none()
                                .pl(px(24.))
                                .pr(px(83.))
                                .child(label(name.clone(), ty::CONTROL, c.sub).flex_1())
                                .child(label(count(Some(*tokens)), ty::CONTROL, c.sub)),
                        );
                    }
                    parts = parts.child(group)
                }
            }
        }
        let status = &state.status;
        let op = &status["operation"];
        let running = state.running();
        let stop = state.active_id().is_some() && !state.sending;
        let off = !stop && (running || !status.yes("can_compact"));
        let notice = if !state.error.is_empty() {
            state.error.clone()
        } else {
            match op.s("status") {
                "failed" => first(op.s("error"), &tr("compactionFailed")).to_string(),
                "succeeded" if !off => tr("compacted"),
                _ => String::new(),
            }
        };
        let hint = reason(status.s("reason"));
        let compact = action("compact", cx, Self::compact)
            .h(px(30.))
            .rounded(px(7.))
            .px(px(8.))
            .gap(px(4.))
            .bg(c.selected)
            .flex_none()
            .when(off, |v| v.opacity(0.55).cursor_default())
            .when(!off, |v| v.hover(move |s| s.bg(c.line)))
            .when(off && !hint.is_empty(), |v| {
                v.tooltip(move |w, cx| {
                    gpui_component::tooltip::Tooltip::new(hint.clone()).build(w, cx)
                })
            })
            .child(icon(
                if stop {
                    "square"
                } else if running {
                    "loader-circle"
                } else {
                    "arrow-right-to-line"
                },
                14.,
                c.text,
            ))
            .child(label(
                tr(if stop {
                    "chatStop"
                } else if running {
                    "compacting"
                } else {
                    "compact"
                }),
                ty::CONTROL,
                c.text,
            ));
        root.child(parts).child(
            row()
                .flex_none()
                .pt(px(10.))
                .gap(px(12.))
                .child(
                    label(
                        notice,
                        ty::CONTROL,
                        if op.s("status") == "failed" || !state.error.is_empty() {
                            c.red
                        } else {
                            c.sub
                        },
                    )
                    .whitespace_normal()
                    .flex_1(),
                )
                .child(compact),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn only_the_running_operation_can_be_cancelled() {
        let mut state = State {
            status: json!({"operation":{"id":"op","status":"running"}}),
            ..Default::default()
        };
        assert_eq!(state.active_id(), Some("op"));
        state.status["operation"]["status"] = json!("cancelled");
        assert_eq!(state.active_id(), None);
        assert!(!state.running());
    }
    #[test]
    fn skill_catalog_joins_parent_and_body_once() {
        let mut c = Catalog::from_usage(&json!({
            "catalog_tokens":98,
            "catalog_entries":[{"name":"Refund","tokens":38,"occurrences":2},{"name":"明细","tokens":40,"occurrences":1}],
            "skills":[{"name":"Refund","tokens":63},{"name":"退款","tokens":54}]
        }));
        assert_eq!(c.shared, 20);
        assert_eq!(
            c.entries
                .iter()
                .map(|s| (s.name.as_str(), s.total(), s.occurrences))
                .collect::<Vec<_>>(),
            vec![("Refund", 101, 2), ("退款", 54, 0), ("明细", 40, 1)]
        );
        c.filter(" rEf ");
        assert_eq!(c.entries.len(), 1);
        assert_eq!(c.entries[0].name, "Refund");
    }
    #[test]
    fn shares_include_the_unknown_and_negligible_cases() {
        assert_eq!(share(0, 0), "—");
        assert_eq!(share(1, 8192), "<0.1%");
        assert_eq!(share(182, 5700), "3.2%");
        assert_eq!(share(4000, 8000), "50%");
    }
}
