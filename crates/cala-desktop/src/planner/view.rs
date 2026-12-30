use super::*;

fn chip(
    id: &'static str,
    text: String,
    on: bool,
    c: Colors,
    cx: &Cx,
    click: impl Fn(&mut Cala, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    action(id, cx, click)
        .aria_label(text.clone())
        .h(px(28.))
        .px(px(9.))
        .rounded(px(7.))
        .when(on, |el| el.bg(c.accent.opacity(0.11)))
        .hover(move |s| s.bg(c.selected))
        .child(strong(text, 12., if on { c.accent } else { c.sub }))
}
fn prose(text: &str, ink: Hsla) -> Div {
    div()
        .w_full()
        .text_size(px(14.))
        .line_height(px(22.))
        .text_color(ink)
        .child(Label::new(text.to_string()).selectable(true))
}
fn spec(name: &str, value: String, c: Colors) -> Div {
    row()
        .min_h(px(26.))
        .gap(px(8.))
        .child(label(name.to_owned(), 13., c.sub).w(px(108.)).flex_none())
        .child(label(value, 13., c.text).min_w_0())
}
fn result(v: &Value, c: Colors) -> (&'static str, Hsla, &'static str) {
    match v.s("state") {
        "idle" => ("circle-check", c.done, "botDone"),
        "waiting" => ("clock", c.attention, "needsYou"),
        "error" => ("circle-x", c.red, "botFailed"),
        "interrupted" => ("circle-stop", c.sub, "interrupted"),
        _ => ("loader-circle", c.work, "running"),
    }
}
fn duration(v: &Value) -> String {
    let mut items = vec![bot::stamp(v.n("at"))];
    match v.s("trigger") {
        "manual" => items.push(tr("planManual")),
        "automatic" => items.push(tr("planAuto")),
        _ => {}
    }
    if let Some(ms) = v["duration_ms"].as_i64() {
        items.push(format!("{} s", (ms + 999) / 1000))
    }
    if v.n("merged") > 1 {
        items.push(tr("planMerged").replace("{count}", &v.n("merged").to_string()))
    }
    items.join(" · ")
}
impl Cala {
    pub(crate) fn planner_tabs(&self, cx: &Cx) -> Div {
        let c = self.colors;
        let mut bar = row().flex_none().gap(px(4.));
        for (key, page) in [("kanban", Page::Board), ("botSchedules", Page::Schedules)] {
            let active = self.page == page;
            let ink = if active { c.accent } else { c.sub };
            bar = bar.child(
                action(format!("switch-{key}"), cx, move |a, w, cx| {
                    if !active {
                        a.go(page, w, cx)
                    }
                })
                .aria_label(tr(key))
                .h(px(32.))
                .px(px(8.))
                .border_b_2()
                .border_color(if active { ink } else { transparent_black() })
                .hover(move |v| v.bg(c.selected))
                .child(strong(tr(key), 13., ink)),
            )
        }
        bar
    }
    pub(crate) fn planner_view(&self, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let p = &self.planner;
        let narrow = self.stage_width(w) < 790.;
        let title = self.board.project(&self.prefs.project).s("name");
        let header = row()
            .flex_none()
            .h(px(36.))
            .gap(px(8.))
            .child(strong(title.to_owned(), 22., c.text).min_w_0())
            .child(self.planner_tabs(cx))
            .child(
                tool("radar", "radar", c, cx, |a, w, cx| a.go(Page::Radar, w, cx))
                    .tool_label(tr("radar")),
            )
            .child(spacer())
            .child(
                button("add-plan", tr("botNewSchedule"), true, c, cx, |a, w, cx| {
                    a.edit_project_plan(Value::Null, w, cx)
                })
                .flex_none(),
            );
        let mut left = col()
            .h_full()
            .w(px((self.stage_width(w) * 0.35).clamp(250., 366.)))
            .flex_none()
            .border_r_1()
            .border_color(c.line)
            .child(
                row()
                    .gap(px(3.))
                    .p(px(10.))
                    .flex_none()
                    .child(chip(
                        "plans",
                        tr("planList"),
                        !p.history,
                        c,
                        cx,
                        |a, w, cx| {
                            if a.planner.history {
                                a.planner_tab(false, w, cx)
                            }
                        },
                    ))
                    .child(chip(
                        "runs",
                        tr("planHistory"),
                        p.history,
                        c,
                        cx,
                        |a, w, cx| {
                            if !a.planner.history {
                                a.planner_tab(true, w, cx)
                            }
                        },
                    ))
                    .child(spacer())
                    .child(
                        tool("reload-plans", "refresh-cw", c, cx, |a, w, cx| {
                            a.planner.error.clear();
                            a.planner_fetch(PLANS, false, w, cx);
                            a.planner_fetch(RUNS, false, w, cx);
                            if !a.planner.run.is_null() {
                                let id = a.planner.run.s("id").to_owned();
                                a.planner_run(&id, w, cx)
                            }
                        })
                        .tool_label(tr("refresh")),
                    ),
            );
        if p.history {
            left = left
                .child(self.plan_filters(cx))
                .child(self.plan_rows(RUNS, cx));
        } else {
            if let Some(field) = &p.search {
                left = left.child(
                    div()
                        .px(px(12.))
                        .pb(px(8.))
                        .flex_none()
                        .child(Input::new(field).text_size(px(13.))),
                );
            }
            left = left
                .child(self.plan_rows(PLANS, cx))
                .child(separator(c))
                .child(
                    action("plan-archive", cx, |a, w, cx| {
                        a.planner.archived = !a.planner.archived;
                        a.planner_reset(PLANS, w, cx)
                    })
                    .aria_label(tr("archived"))
                    .flex_none()
                    .h(px(42.))
                    .px(px(14.))
                    .gap(px(8.))
                    .when(p.archived, |v| v.bg(c.selected))
                    .child(icon("archive", 15., c.sub))
                    .child(strong(
                        tr(if p.archived { "back" } else { "archived" }),
                        13.,
                        c.text,
                    ))
                    .child(spacer())
                    .child(icon("chevron-right", 14., c.sub)),
                );
        }
        let mut right = col()
            .flex_1()
            .min_w_0()
            .h_full()
            .p(px(if narrow { 12. } else { 20. }))
            .gap(px(12.));
        if !p.error.is_empty() {
            right = right.child(prose(&p.error, c.red))
        }
        right = if !p.run.is_null() {
            right.child(self.run_detail(cx))
        } else if !p.history && !p.plan.s("name").is_empty() {
            right.child(self.plan_detail(cx))
        } else {
            let empty = !p.history
                && !p.archived
                && p.plans.items.is_empty()
                && p.plans.error.is_empty()
                && !self.queries.pending(PLANS)
                && p.search
                    .as_ref()
                    .is_none_or(|q| q.read(cx).value().is_empty());
            right.items_center().justify_center().when(empty, |v| {
                v.child(icon("calendar-clock", 32., c.muted)).child(strong(
                    tr("planEmpty"),
                    15.,
                    c.sub,
                ))
            })
        };
        col()
            .size_full()
            .p(px(14.))
            .gap(px(12.))
            .child(header)
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .rounded(px(14.))
                    .border_1()
                    .border_color(c.seam)
                    .bg(c.card)
                    .overflow_hidden()
                    .child(left)
                    .child(right),
            )
    }
    fn plan_filters(&self, cx: &Cx) -> Div {
        let c = self.colors;
        let p = &self.planner;
        let mut bar = row()
            .flex_none()
            .flex_wrap()
            .gap(px(3.))
            .px(px(8.))
            .pb(px(6.));
        for (key, name) in [
            ("", "all"),
            ("error", "planFailed"),
            ("waiting", "waiting"),
            ("interrupted", "interrupted"),
            ("running", "running"),
            ("idle", "botDone"),
        ] {
            if !p.history && !matches!(key, "" | "error") {
                continue;
            }
            bar = bar.child(chip(
                name,
                tr(name),
                key == p.filter,
                c,
                cx,
                move |a, w, cx| {
                    a.planner.filter = key;
                    a.planner_reset(RUNS, w, cx)
                },
            ));
        }
        if p.history {
            let name = match p.days {
                7 => "planWeek",
                30 => "planMonth",
                _ => "planAllTime",
            };
            bar = bar.child(
                chip("date-range", tr(name), true, c, cx, |a, w, cx| {
                    a.planner.days = match a.planner.days {
                        7 => 30,
                        30 => 0,
                        _ => 7,
                    };
                    a.planner_reset(RUNS, w, cx);
                })
                .child(icon("chevron-right", 12., c.sub)),
            )
        }
        bar
    }
    fn plan_rows(&self, key: &'static str, cx: &Cx) -> Div {
        let c = self.colors;
        let rows = self.planner.rows(key);
        let count = rows.items.len();
        let mut list = col().flex_1().min_h_0().w_full();
        if !rows.error.is_empty() {
            list = list.child(prose(&rows.error, c.red)).child(button(
                format!("retry-{key}"),
                tr("retry"),
                false,
                c,
                cx,
                move |a, w, cx| a.planner_fetch(key, false, w, cx),
            ))
        } else if count == 0 {
            if key == PLANS
                && !self.planner.archived
                && self
                    .planner
                    .search
                    .as_ref()
                    .is_none_or(|q| q.read(cx).value().is_empty())
            {
                return list;
            }
            return list.items_center().justify_center().child(label(
                tr(if self.queries.pending(key) {
                    "loading"
                } else if key == PLANS {
                    "scheduleNoMatch"
                } else {
                    "botEmpty"
                }),
                13.,
                c.sub,
            ));
        }
        list.child(
            uniform_list(
                key,
                count,
                cx.processor(move |a, range: std::ops::Range<usize>, w, cx| {
                    let rows = a.planner.rows(key);
                    if range.end + 4 >= count
                        && rows.next.is_some()
                        && rows.error.is_empty()
                        && !a.queries.pending(key)
                    {
                        let weak = cx.weak_entity();
                        w.on_next_frame(move |w, cx| {
                            let _ = weak.update(cx, |a, cx| a.planner_fetch(key, true, w, cx));
                        });
                    }
                    range
                        .filter_map(|i| rows.items.get(i))
                        .map(|v| {
                            if key == PLANS {
                                a.plan_row(v, cx)
                            } else {
                                a.run_row(v, cx)
                            }
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&rows.scroll)
            .size_full(),
        )
    }
    fn plan_row(&self, v: &Value, cx: &Cx) -> Div {
        let c = self.colors;
        let p = &self.planner;
        let id = v.s("id").to_string();
        let active = p.plan.s("id") == id;
        let (scope, ink) = match v.s("owner") {
            "session" => (tr("planSession"), c.done),
            "topic" => (tr("topics"), c.info),
            "legacy_bot" => ("Bot".into(), c.sub),
            _ => (tr("project"), c.accent),
        };
        let state = status(v).unwrap_or_else(|| frequency(v, &self.prefs.locale));
        let mode = execution(v);
        let name = v.s("name").to_string();
        let selected = id.clone();
        let enabled = v.yes("enabled");
        let body = json!({"id":native_id(&id),"updated":v["updated"],"enabled":!enabled});
        let mut line = row()
            .h(px(60.))
            .gap(px(6.))
            .px(px(9.))
            .rounded(px(9.))
            .when(active, |v| v.bg(c.accent.opacity(0.1)))
            .child(
                action(format!("plan-{id}"), cx, move |a, w, cx| {
                    if let Some(v) = a
                        .planner
                        .plans
                        .items
                        .iter()
                        .find(|v| v.s("id") == selected)
                        .cloned()
                    {
                        a.planner_select(v, w, cx);
                    }
                })
                .aria_label(name.clone())
                .flex_1()
                .min_w_0()
                .gap(px(8.))
                .h_full()
                .hover(move |v| v.bg(c.selected))
                .child(
                    label(scope, 11., ink)
                        .min_w(px(42.))
                        .px(px(5.))
                        .py(px(3.))
                        .rounded(px(6.))
                        .text_center()
                        .bg(ink.opacity(0.10))
                        .flex_none(),
                )
                .child(
                    col()
                        .gap(px(5.))
                        .min_w_0()
                        .flex_1()
                        .child(strong(name.clone(), 14., c.text))
                        .child(label(
                            format!("{mode} · {state}"),
                            12.,
                            if v.yes("blocked") && enabled {
                                c.attention
                            } else {
                                c.sub
                            },
                        )),
                ),
            );
        if !v.yes("archived") {
            let busy = p.writing == id;
            line = line.child(
                action(format!("switch-{id}"), cx, move |a, w, cx| {
                    a.planner_write(&id, "toggle", body.clone(), w, cx)
                })
                .switch_label(
                    format!(
                        "{} · {name}",
                        tr(if enabled {
                            "pauseAction"
                        } else {
                            "enableAction"
                        })
                    ),
                    enabled,
                )
                .h_full()
                .flex_none()
                .when(!busy, |v| v.child(toggle(enabled, c)))
                .when(busy, |v| v.child(icon("loader-circle", 16., c.accent))),
            )
        }
        div().h(px(64.)).px(px(6.)).py(px(2.)).child(line)
    }
    fn run_row(&self, v: &Value, cx: &Cx) -> Div {
        let c = self.colors;
        let p = &self.planner;
        let id = v.s("id").to_owned();
        let active = p.run.s("id") == id;
        let (symbol, color, state) = result(v, c);
        let mut summary = first(v.s("error"), v.s("summary"))
            .lines()
            .next()
            .unwrap_or_default()
            .to_owned();
        if summary.is_empty() {
            summary = tr(state)
        }
        let stamp = duration(v);
        let mut content = col().flex_1().min_w_0().gap(px(4.));
        if p.history {
            content = content.child(strong(v.s("name").to_owned(), 14., c.text))
        }
        content = content.child(label(stamp.clone(), 11., c.sub)).child(label(
            summary,
            13.,
            if state == "botFailed" { c.red } else { c.text },
        ));
        div()
            .h(px(if p.history { 82. } else { 58. }))
            .px(px(4.))
            .child(
                action(format!("run-{id}"), cx, move |a, w, cx| {
                    a.planner_run(&id, w, cx)
                })
                .aria_label(format!("{} · {stamp}", v.s("name")))
                .size_full()
                .gap(px(8.))
                .px(px(8.))
                .rounded(px(8.))
                .when(active, |v| v.bg(c.accent.opacity(0.1)))
                .hover(move |s| s.bg(c.selected))
                .child(icon(symbol, 16., color))
                .child(content)
                .child(icon("chevron-right", 14., c.muted)),
            )
    }
}

pub(super) fn execution(v: &Value) -> String {
    match v.s("execution") {
        "new_session" => tr("planNewSession"),
        "continue_session" => tr("planContinue"),
        _ => "Cala Bot".into(),
    }
}
fn can_run(v: &Value) -> bool {
    !v.yes("busy") && !v.yes("archived") && (!v.yes("blocked") || v.yes("retryable"))
}

impl Cala {
    fn plan_detail(&self, cx: &Cx) -> Div {
        let c = self.colors;
        let p = &self.planner;
        let v = &p.plan;
        let id = v.s("id").to_owned();
        let disabled = !can_run(v) || !p.writing.is_empty();
        let missing = v.s("blockedReason") == "target";
        let task = first(v.s("task"), v.s("target_task")).to_owned();
        let topic = first(v.s("executionTopic"), v.s("topic")).to_owned();
        let subject = match v.s("owner") {
            "session" => format!("{} · {}", tr("planSession"), v.s("taskName")),
            "topic" => format!("Topic · {}", v.s("topicName")),
            _ => format!("{} · {}", tr("project"), v.s("projectName")),
        };
        let mut top = row()
            .gap(px(6.))
            .flex_none()
            .child(strong(v.s("name").to_string(), 19., c.text).flex_1());
        if !v.yes("archived") {
            if p.removing {
                top = top
                    .child(button(
                        "cancel-remove",
                        tr("cancelEdit"),
                        false,
                        c,
                        cx,
                        |a, _, cx| {
                            a.planner.removing = false;
                            cx.notify()
                        },
                    ))
                    .child(
                        button(
                            "confirm-remove",
                            tr("delete"),
                            true,
                            c,
                            cx,
                            move |a, w, cx| a.planner_write(&id, "delete", Value::Null, w, cx),
                        )
                        .bg(c.red),
                    );
            } else {
                let edit = v.clone();
                top = top
                    .child(
                        button("run-now", tr("botRun"), false, c, cx, move |a, w, cx| {
                            if !disabled {
                                a.planner_write(&id, "run", json!({}), w, cx)
                            }
                        })
                        .when(disabled, |el| el.tab_stop(false).opacity(0.45)),
                    )
                    .child(button(
                        "edit-schedule",
                        tr(if missing { "planRebind" } else { "edit" }),
                        false,
                        c,
                        cx,
                        move |a, w, cx| a.edit_project_plan(edit.clone(), w, cx),
                    ))
                    .child(
                        tool("remove-schedule", "trash-2", c, cx, |a, _, cx| {
                            a.planner.removing = true;
                            cx.notify()
                        })
                        .tool_label(tr("delete")),
                    );
            }
        }
        let mut details = col().w_full().flex_none().gap(px(7.));
        if let Some(mut text) = status(v) {
            if v.yes("deferred") {
                text = format!("{} · {text}", in_zone(v.n("next"), v.s("zone")))
            }
            let ink = if v.yes("blocked") || v.yes("deferred") {
                c.attention
            } else {
                c.sub
            };
            let archived = if v.yes("archived") {
                v.s("topic")
            } else if v.yes("targetArchived") {
                v.s("executionTopic")
            } else {
                ""
            }
            .to_owned();
            if !archived.is_empty() {
                text = format!(
                    "{text} · {}",
                    first(v.s("targetTopicName"), v.s("topicName"))
                )
            }
            details = details.child(
                row()
                    .gap(px(6.))
                    .bg(ink.opacity(0.08))
                    .px(px(10.))
                    .py(px(6.))
                    .rounded(px(8.))
                    .child(icon("clock", 15., ink))
                    .child(label(text, 13., ink).flex_1())
                    .when(!archived.is_empty(), |el| {
                        el.child(button(
                            "restore-target",
                            tr("restore"),
                            false,
                            c,
                            cx,
                            move |a, w, cx| {
                                a.planner_write(&archived, "restore", Value::Null, w, cx)
                            },
                        ))
                    }),
            );
        }
        details = details.child(spec(&tr("planOwner"), subject, c));
        let name = if task.is_empty() && v.s("execution") == "continue_session" {
            ""
        } else if !task.is_empty() {
            v.s("taskName")
        } else {
            first(v.s("targetTopicName"), v.s("topicName"))
        };
        let target = if name.is_empty() && !missing {
            tr("planFirst")
        } else {
            name.to_owned()
        };
        let mut line = row()
            .gap(px(8.))
            .min_h(px(26.))
            .child(
                label(tr("planExecution"), 13., c.sub)
                    .w(px(108.))
                    .flex_none(),
            )
            .child(label(execution(v), 13., c.text));
        if !missing && (!task.is_empty() || !topic.is_empty() && v.s("execution") == "new_session")
        {
            line = line.child(
                action("target-session", cx, move |a, w, cx| {
                    if !task.is_empty() {
                        a.open_schedule_turn(&task, &topic, 0, w, cx)
                    } else if !a.board.topic(&topic).is_null() {
                        a.go(Page::Board, w, cx);
                        a.open_topic_fullscreen(&topic, w, cx)
                    } else {
                        a.locate_archived_schedule(&topic, w, cx)
                    }
                })
                .gap(px(4.))
                .min_w_0()
                .aria_label(target.clone())
                .child(label(target, 13., c.accent))
                .child(icon("arrow-up-right", 13., c.accent)),
            );
        } else if v.s("execution") != "legacy_bot" {
            line = line.child(label(target, 13., c.sub))
        }
        details = details.child(line).child(spec(
            &tr("botRepeat"),
            format!("{} · {}", frequency(v, &self.prefs.locale), v.s("zone")),
            c,
        ));
        if v.yes("enabled") && !v.yes("archived") && !v.yes("deferred") && !missing {
            details = details.child(spec(&tr("botNext"), in_zone(v.n("next"), v.s("zone")), c))
        }
        details = details
            .child(separator(c))
            .child(strong(tr("botPrompt"), 15., c.text))
            .child(prose(v.s("prompt"), c.text));
        col()
            .size_full()
            .gap(px(10.))
            .child(top)
            .child(
                col()
                    .id(format!("spec-{}", v.s("id")))
                    .overflow_y_scroll()
                    .max_h(relative(0.52))
                    .child(details),
            )
            .child(separator(c))
            .child(
                row()
                    .flex_none()
                    .flex_wrap()
                    .justify_between()
                    .child(strong(tr("planHistory"), 15., c.text))
                    .child(self.plan_filters(cx)),
            )
            .child(self.plan_rows(RUNS, cx))
    }
    fn run_detail(&self, cx: &Cx) -> Div {
        let p = &self.planner;
        let v = &p.run;
        let c = self.colors;
        let mut panel = col().size_full().gap(px(12.));
        if !p.history {
            panel = panel.child(
                action("back-to-plan", cx, |a, _, cx| {
                    a.queries.remove(DETAIL);
                    a.planner.run = Value::Null;
                    cx.notify()
                })
                .gap(px(4.))
                .aria_label(tr("back"))
                .child(icon("chevron-left", 14., c.sub))
                .child(label(p.plan.s("name").to_owned(), 13., c.sub)),
            );
        }
        if v.s("state").is_empty() {
            return panel.child(label(tr("loading"), 13., c.sub));
        }
        let (symbol, ink, state) = result(v, c);
        let task = v.s("task").to_string();
        let topic = v.s("topic").to_string();
        let start = v.n("start");
        let plan = v.s("schedule").to_string();
        panel = panel
            .child(
                row()
                    .flex_none()
                    .gap(px(7.))
                    .flex_wrap()
                    .child(strong(v.s("name").to_owned(), 19., c.text))
                    .child(icon(symbol, 16., ink))
                    .child(label(tr(state), 13., ink))
                    .child(spacer())
                    .when(!task.is_empty(), |el| {
                        el.child(button(
                            "open-turn",
                            tr(if state == "needsYou" {
                                "planHandle"
                            } else {
                                "planTurn"
                            }),
                            true,
                            c,
                            cx,
                            move |a, w, cx| a.open_schedule_turn(&task, &topic, start, w, cx),
                        ))
                    }),
            )
            .child(label(duration(v), 13., c.sub))
            .child(separator(c));
        let mut body = col().flex_none().gap(px(12.));
        let failed = matches!(v.s("state"), "error" | "interrupted");
        let content = first(v.s("error"), v.s("summary"));
        if !content.is_empty() {
            body = body
                .child(strong(
                    tr(if failed { "botFailed" } else { "planResult" }),
                    16.,
                    c.text,
                ))
                .child(prose(content, if failed { c.red } else { c.text }));
        }
        if state == "needsYou" {
            for request in v["requests"].items() {
                body = body.child(prose(
                    first(request.s("title"), request.s("question")),
                    c.attention,
                ))
            }
        }
        if v.yes("deleted") {
            body = body.child(label(tr("planDeleted"), 12., c.sub))
        } else if failed && v.yes("canRun") && !plan.is_empty() {
            body = body.child(row().child(button(
                "retry-current",
                tr("planRetry"),
                false,
                c,
                cx,
                move |a, w, cx| a.planner_write(&plan, "run", json!({}), w, cx),
            )));
        }
        for (name, open) in [("planPrompt", p.show_prompt), ("planParams", p.show_params)] {
            body = body.child(separator(c)).child(
                action(name, cx, move |a, _, cx| {
                    if name == "planPrompt" {
                        a.planner.show_prompt = !open
                    } else {
                        a.planner.show_params = !open
                    }
                    cx.notify()
                })
                .aria_label(tr(name))
                .h(px(30.))
                .gap(px(6.))
                .child(icon(
                    if open {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    14.,
                    c.sub,
                ))
                .child(strong(tr(name), 14., c.text)),
            );
            if !open {
                continue;
            }
            if name == "planPrompt" {
                body = body.child(prose(v.s("prompt"), c.text));
                continue;
            }
            body = body
                .child(spec(&tr("planExecution"), execution(v), c))
                .child(spec(
                    "Agent",
                    format!("{} {}", agent_name(v.s("agent")), v.s("model")),
                    c,
                ))
                .child(spec(&tr("botWhen"), bot::stamp(v.n("at")), c));
            if v["planned_at"].is_number() {
                body = body
                    .child(spec(&tr("planDue"), bot::stamp(v.n("planned_at")), c))
                    .child(spec(&tr("planDelay"), format!("{} ms", v.n("delay_ms")), c))
            }
            body = body.child(spec("ID", native_id(v.s("id")), c));
        }
        panel.child(
            col()
                .id(format!("result-{}", v.s("id")))
                .overflow_y_scroll()
                .flex_1()
                .child(body),
        )
    }
}
