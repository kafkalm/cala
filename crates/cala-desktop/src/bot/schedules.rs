use super::*;
use gpui_component::label::Label;
use jiff::{Timestamp, tz::TimeZone};

#[derive(Default)]
pub(super) struct Schedules {
    editing: Option<Editor>,
    removing: bool,
    pending: bool,
    write: Option<(String, Value, String)>,
    generation: u64,
    next: Option<i64>,
    preview_error: String,
}
struct Editor {
    item: Value,
    name: Entity<InputState>,
    time: Entity<InputState>,
    prompt: Entity<TextareaState>,
    project: String,
    zone: String,
    zones: std::rc::Rc<[(String, String)]>,
    days: Vec<u8>,
    custom: bool,
}
fn weekday(i: u8, code: &str) -> String {
    let names = match code {
        "zh-CN" | "zh-TW" => ["周一", "周二", "周三", "周四", "周五", "周六", "周日"],
        "ja" => ["月", "火", "水", "木", "金", "土", "日"],
        "ko" => ["월", "화", "수", "목", "금", "토", "일"],
        "es" => ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"],
        "fr" => ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."],
        _ => ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
    };
    names[i as usize - 1].to_string()
}
fn days(item: &Value) -> Vec<u8> {
    item["days"]
        .items()
        .iter()
        .filter_map(|v| v.as_u64().map(|d| d as u8))
        .collect()
}
fn frequency(item: &Value, locale: &str) -> String {
    let days = days(item);
    let label = match days.as_slice() {
        [1, 2, 3, 4, 5] => tr("botWeekdays"),
        [1, 2, 3, 4, 5, 6, 7] => tr("botEveryDay"),
        _ => days
            .into_iter()
            .map(|i| weekday(i, locale))
            .collect::<Vec<_>>()
            .join(" · "),
    };
    format!("{} {}", label, item.s("time"))
}
pub(super) fn next_stamp(plan: &Value) -> String {
    in_zone(plan.n("next"), plan.s("zone"))
}
fn in_zone(time: i64, zone: &str) -> String {
    let (Ok(zone), Ok(instant)) = (TimeZone::get(zone), Timestamp::from_millisecond(time)) else {
        return stamp(time);
    };
    let when = instant.to_zoned(zone.clone());
    let day = if when.date() == Timestamp::now().to_zoned(zone).date() {
        tr("today")
    } else if tr("today") == "今天" {
        format!("{}月{}日", when.month(), when.day())
    } else {
        when.strftime("%b %-d").to_string()
    };
    format!("{} {:02}:{:02}", day, when.hour(), when.minute())
}
fn zones(current: &str) -> Vec<(String, String)> {
    let mut items = vec![];
    let mut unique = HashSet::new();
    for name in [current.to_string(), zone(), "UTC".into()]
        .into_iter()
        .chain(jiff::tz::db().available().map(|v| v.to_string()))
    {
        if unique.insert(name.clone()) {
            items.push((name.clone(), name))
        }
    }
    items
}
fn preset(days: &[u8]) -> &'static str {
    match days {
        [1, 2, 3, 4, 5] => "work",
        [1, 2, 3, 4, 5, 6, 7] => "daily",
        _ => "custom",
    }
}
#[derive(Copy, Clone, PartialEq)]
enum Save {
    Edit,
    Toggle,
    Run,
    Delete,
}
impl Cala {
    pub(super) fn load_bot_plan(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let path = resource("bot/schedules", id, "");
        let id = id.to_string();
        self.job(
            w,
            cx,
            move |api| api.get(&path),
            move |a, res, _, cx| {
                if !matches!(a.assistant.nav.stack.last(),Some(Detail::Plan(key)) if key==&id) {
                    return;
                }
                match res {
                    Ok(mut data) => {
                        feed::qualify(&mut data, &owner(&id), &a.assistant.feed.home);
                        a.queries.insert("bot-plan".to_string(), data);
                    }
                    Err(e) => a.assistant.error = e.to_string(),
                }
                cx.notify()
            },
        );
        self.bot_query("runs", false, w, cx)
    }
    pub(super) fn bot_editor(&mut self, item: Value, w: &mut Window, cx: &mut Cx) {
        let project = if item.is_null() && owner(&self.prefs.project).is_empty() {
            self.prefs.project.clone()
        } else {
            item.s("project").into()
        };
        let name = cx.new(|cx| InputState::new(w, cx).default_value(item.s("name").to_owned()));
        let prompt = cx.new(|cx| {
            TextareaState::new(w, cx)
                .auto_grow(6, 10)
                .default_value(item.s("prompt").to_owned())
        });
        let time = cx.new(|cx| {
            InputState::new(w, cx).default_value(first(item.s("time"), "09:00").to_owned())
        });
        let days = if item.is_null() {
            (1..=5).collect()
        } else {
            days(&item)
        };
        let custom = preset(&days) == "custom";
        let zone = first(item.s("zone"), &zone()).to_owned();
        cx.subscribe(&name, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        cx.subscribe(&prompt, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        cx.subscribe_in(&time, w, |a, _, event, w, cx| {
            if matches!(event, InputEvent::Change) {
                a.bot_next_time(w, cx)
            }
        })
        .detach();
        self.assistant.schedules.editing = Some(Editor {
            item,
            name,
            time,
            prompt,
            project,
            zones: zones(&zone).into(),
            zone,
            days,
            custom,
        });
        self.bot_next_time(w, cx)
    }
    pub(super) fn select_bot_schedule(
        &mut self,
        k: Filter,
        key: &str,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(edit) = &mut self.assistant.schedules.editing else {
            return;
        };
        match k {
            Filter::Schedule => edit.project = key.into(),
            Filter::Zone => edit.zone = key.into(),
            Filter::Days => {
                edit.custom = key == "custom";
                if !edit.custom {
                    edit.days = (1..=if key == "daily" { 7 } else { 5 }).collect()
                }
            }
            _ => return,
        }
        self.bot_next_time(w, cx);
    }
    fn bot_next_time(&mut self, w: &mut Window, cx: &mut Cx) {
        let s = &mut self.assistant.schedules;
        s.generation += 1;
        let generation = s.generation;
        s.next = None;
        s.preview_error.clear();
        cx.notify();
        let Some(edit) = &s.editing else { return };
        let value = edit.time.read(cx).value();
        if edit.days.is_empty() || value.len() != 5 {
            return;
        }
        let path = format!(
            "bot/schedules/next?zone={}&time={}&days={}",
            enc(&edit.zone),
            enc(&value),
            edit.days
                .iter()
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join(",")
        );
        cx.spawn_in(w, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(170))
                .await;
            let _ = this.update_in(cx, |a, w, cx| {
                if a.assistant.schedules.generation != generation {
                    return;
                }
                a.job(
                    w,
                    cx,
                    move |api| api.get(&path),
                    move |a, res, _, cx| {
                        let s = &mut a.assistant.schedules;
                        if s.generation != generation {
                            return;
                        }
                        match res {
                            Ok(data) => s.next = Some(data.n("next")),
                            Err(e) => s.preview_error = e.to_string(),
                        }
                        cx.notify()
                    },
                );
            });
        })
        .detach()
    }
    fn plan_request(&self, cx: &App) -> Option<Value> {
        let s = &self.assistant.schedules;
        let edit = s.editing.as_ref()?;
        let next = s.next?;
        let name = edit.name.read(cx).value().trim().to_string();
        let prompt = edit.prompt.read(cx).value().trim().to_string();
        if next <= 0 || name.is_empty() || name.encode_utf16().count() > 120 || prompt.is_empty() {
            return None;
        }
        let mut body = json!({"name":name,"prompt":prompt,"time":edit.time.read(cx).value().to_string(),"days":edit.days,"zone":edit.zone,
            "project":(!edit.project.is_empty()).then_some(&edit.project),"space":self.prefs.space});
        if !edit.item.is_null() {
            body["id"] = edit.item["id"].clone();
            body["updated"] = edit.item["updated"].clone()
        }
        if let Some(value) = self.data("bot-agent")["selection"].as_object() {
            body.as_object_mut().unwrap().extend(value.clone())
        } else {
            body["agent"] = json!("codex")
        }
        Some(body)
    }
    fn save_bot_plan(&mut self, op: Save, mut payload: Value, w: &mut Window, cx: &mut Cx) {
        let s = &mut self.assistant.schedules;
        if s.pending {
            return;
        }
        let id = payload.s("id").to_string();
        let (verb, path) = match op {
            Save::Delete => {
                payload = Value::Null;
                ("DELETE", resource("bot/schedules", &id, ""))
            }
            Save::Run => {
                payload = json!({});
                ("POST", resource("bot/schedules", &id, "run"))
            }
            _ => {
                let host = owner(first(&id, payload.s("project")));
                if !id.is_empty() {
                    payload["id"] = json!(native_id(&id))
                }
                if !payload.s("project").is_empty() {
                    if host != owner(payload.s("project")) {
                        self.assistant.error = tr("botMissing");
                        return;
                    }
                    payload["project"] = json!(native_id(payload.s("project")));
                }
                ("POST", routed(&host, "bot/schedules"))
            }
        };
        let key = if let Some((route, body, key)) = &s.write
            && route == &path
            && body == &payload
        {
            key.clone()
        } else {
            uuid::Uuid::new_v4().to_string()
        };
        s.write = Some((path.clone(), payload.clone(), key.clone()));
        s.pending = true;
        self.assistant.error.clear();
        let depth = self.assistant.nav.stack.len();
        self.job(
            w,
            cx,
            move |api| api.send(verb, &path, payload, Some(&key)),
            move |a, res, w, cx| {
                let s = &mut a.assistant.schedules;
                s.pending = false;
                match res {
                    Ok(result) if !result.s("operation_id").is_empty() => {
                        a.assistant.error =
                            tr("operationUnknown").replace("{id}", result.s("operation_id"))
                    }
                    Ok(_) => {
                        s.write = None;
                        s.removing = false;
                        if matches!(op, Save::Edit | Save::Delete)
                            && depth == a.assistant.nav.stack.len()
                        {
                            a.previous_bot(w, cx)
                        } else {
                            a.refresh_bot_panel(false, w, cx)
                        }
                        if op == Save::Run {
                            a.bot_latest(w, cx)
                        }
                        a.refresh_bot(w, cx)
                    }
                    Err(e) => a.assistant.error = e.to_string(),
                }
                cx.notify()
            },
        );
    }
    fn bot_toggle_plan(&self, item: &Value, cx: &Cx) -> Stateful<Div> {
        let enabled = item.yes("enabled");
        let body = json!({"id":item["id"],"enabled":!enabled,"updated":item["updated"]});
        action("toggle-plan", cx, move |a, w, cx| {
            a.save_bot_plan(Save::Toggle, body.clone(), w, cx)
        })
        .switch_label(item.s("name").to_owned(), enabled)
        .child(toggle(enabled, self.colors))
        .when(self.assistant.schedules.pending, |v| v.opacity(0.6))
    }

    pub(super) fn bot_plans(&self, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let plans = self.results("plans");
        let term = self.assistant.find.text(cx);
        let mut body = col().child(self.collection_title(Pane::Schedules, cx));
        if plans.len() > 7 || !term.is_empty() {
            body = body.child(self.bot_search_box(w, cx))
        }
        for enabled in [true, false] {
            let rows = plans.iter().filter(|v| v.yes("enabled") == enabled);
            if rows.clone().next().is_none() {
                continue;
            }
            body = body.child(
                strong(
                    tr(if enabled { "botUpcoming" } else { "botPaused" }),
                    15.,
                    c.text,
                )
                .mt(px(8.))
                .line_height(px(25.))
                .mb(px(8.)),
            );
            for plan in rows {
                let id = plan.s("id").to_owned();
                let when = if enabled {
                    next_stamp(plan)
                } else {
                    frequency(plan, &self.prefs.locale)
                };
                body = body.child(
                    row()
                        .id(format!("plan-{id}"))
                        .gap(px(8.))
                        .h(px(62.))
                        .child(
                            action("open-plan", cx, move |a, w, cx| {
                                a.inspect_bot(Detail::Plan(id.clone()), w, cx)
                            })
                            .gap(px(12.))
                            .h_full()
                            .flex_1()
                            .rounded(px(9.))
                            .hover(move |s| s.bg(c.selected))
                            .child(icon("calendar-clock", 17., c.sub))
                            .child(
                                col()
                                    .flex_1()
                                    .gap(px(4.))
                                    .child(
                                        strong(plan.s("name").to_owned(), 13., c.text)
                                            .line_height(px(20.)),
                                    )
                                    .child(
                                        row()
                                            .gap(px(8.))
                                            .child(deliveries::project(plan.s("projectName"), c))
                                            .child(label(when, 12., c.sub).line_height(px(18.))),
                                    ),
                            ),
                        )
                        .child(self.bot_toggle_plan(plan, cx)),
                )
            }
        }
        body = body.child(
            self.collect_end("plans", plans.is_empty(), cx)
                .when(plans.is_empty(), |v| v.mt(px(8.))),
        );
        if plans.is_empty() && term.is_empty() {
            body = body.child(row().child(bot_button(
                "create-plan",
                "plus",
                "botNewSchedule",
                true,
                c,
                cx,
                |a, w, cx| a.inspect_bot(Detail::Edit(Value::Null), w, cx),
            )))
        }
        body
    }
    pub(super) fn bot_plan_detail(&self, id: &str, cx: &Cx) -> Div {
        let c = self.colors;
        let current = self.data("bot-plan");
        if current.s("id") != id {
            return row()
                .justify_center()
                .child(icon("loader-circle", 16., c.sub));
        }
        let editing = current.clone();
        let run_id = id.to_string();
        let s = &self.assistant.schedules;
        let busy = s.pending || current.yes("busy");
        let next = if current.yes("enabled") {
            format!("{} · {}", tr("botNext"), next_stamp(current))
        } else {
            tr("botPaused")
        };
        let mut body = col()
            .child(
                row()
                    .gap(px(8.))
                    .h(px(30.))
                    .child(strong(current.s("name").to_owned(), 17., c.text).flex_1())
                    .child(self.bot_toggle_plan(current, cx)),
            )
            .child(
                label(next, 13., c.accent)
                    .mt(px(9.))
                    .line_height(px(20.))
                    .mb(px(20.)),
            )
            .child(separator(c))
            .child(
                row()
                    .mt(px(16.))
                    .gap(px(10.))
                    .h(px(39.))
                    .child(icon("calendar-clock", 16., c.sub))
                    .child(label(frequency(current, &self.prefs.locale), 13., c.text).flex_1())
                    .child(label(current.s("zone").to_owned(), 12., c.sub)),
            )
            .child(deliveries::project(current.s("projectName"), c).h(px(39.)))
            .child(
                div()
                    .mt(px(16.))
                    .mb(px(18.))
                    .text_size(px(14.))
                    .line_height(px(24.))
                    .child(Label::new(current.s("prompt").to_owned()).selectable(true)),
            )
            .child(
                row()
                    .gap(px(12.))
                    .child(
                        bot_button(
                            "edit-plan",
                            "pencil",
                            "botEditSchedule",
                            false,
                            c,
                            cx,
                            move |a, w, cx| a.inspect_bot(Detail::Edit(editing.clone()), w, cx),
                        )
                        .flex_1(),
                    )
                    .child(
                        bot_button(
                            "run-plan",
                            if busy { "loader-circle" } else { "play" },
                            if busy { "botWorking" } else { "botRun" },
                            false,
                            c,
                            cx,
                            move |a, w, cx| {
                                if !busy {
                                    a.save_bot_plan(Save::Run, json!({"id":run_id}), w, cx)
                                }
                            },
                        )
                        .flex_1()
                        .when(busy, |v| v.tab_stop(false).opacity(0.6)),
                    ),
            )
            .child(separator(c).mt(px(20.)).mb(px(16.)))
            .child(
                strong(tr("botRuns"), 15., c.text)
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_height(px(23.))
                    .mb(px(10.)),
            );
        let runs = self.results("runs");
        for (i, run) in runs.iter().enumerate() {
            let target = first(run.s("result"), run.s("id")).to_string();
            let file = run.s("file").to_owned();
            let done = run.s("state") == "idle";
            let has_file = !file.is_empty();
            body = body.child(
                action(("run", i), cx, move |a, w, cx| {
                    if done && !file.is_empty() {
                        a.inspect_bot(Detail::File(file.clone()), w, cx)
                    } else {
                        a.bot_locate(&target, w, cx)
                    }
                })
                .pt(px(14.))
                .pb(px(10.))
                .gap(px(12.))
                .hover(move |s| s.bg(c.selected))
                .child(job_icon(run, c))
                .child(
                    col()
                        .flex_1()
                        .child(
                            label(in_zone(run.n("at"), current.s("zone")), 12., c.sub)
                                .line_height(px(18.)),
                        )
                        .when(has_file, |v| v.child(icon("file-text", 14., c.sub)))
                        .child(strong(step(run), 13., c.text).line_height(px(19.5))),
                )
                .child(icon("chevron-right", 15., c.sub)),
            )
        }
        body = body
            .child(self.collect_end("runs", runs.is_empty(), cx))
            .child(separator(c).mt(px(20.)));
        let confirm = s.removing;
        let id = id.to_owned();
        body.child(
            row()
                .gap(px(12.))
                .mt(px(16.))
                .when(confirm, |v| {
                    v.child(
                        bot_button(
                            "cancel-delete",
                            "",
                            "cancelEdit",
                            false,
                            c,
                            cx,
                            |a, _, _| a.assistant.schedules.removing = false,
                        )
                        .flex_1(),
                    )
                })
                .child(
                    bot_button(
                        "delete-plan",
                        "trash-2",
                        if confirm {
                            "botConfirmDelete"
                        } else {
                            "delete"
                        },
                        false,
                        c,
                        cx,
                        move |a, w, cx| {
                            if confirm {
                                a.save_bot_plan(Save::Delete, json!({"id":id}), w, cx)
                            } else {
                                a.assistant.schedules.removing = true
                            }
                        },
                    )
                    .flex_1(),
                ),
        )
    }
    pub(super) fn bot_plan_edit(&self, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let s = &self.assistant.schedules;
        let Some(edit) = &s.editing else { return col() };
        let key = if edit.item.is_null() {
            "botNewSchedule"
        } else {
            "botEditSchedule"
        };
        let cap = |id| label(tr(id), 13., c.sub).line_height(px(20.)).mb(px(8.));
        let field = |input: &Entity<InputState>| {
            row()
                .h(px(37.))
                .bg(c.card)
                .rounded(px(10.))
                .border_1()
                .border_color(if input.focus_handle(cx).is_focused(w) {
                    c.info
                } else {
                    c.seam
                })
                .child(
                    div()
                        .flex_1()
                        .child(Input::new(input).appearance(false).bordered(false)),
                )
        };
        let select = |choice: Stateful<Div>| {
            choice
                .bg(c.card)
                .border_1()
                .border_color(c.seam)
                .rounded(px(10.))
                .h(px(37.))
                .px(px(10.))
                .justify_between()
                .max_w_full()
        };
        let valid = self.plan_request(cx).is_some() && !s.pending;
        let repeat = if edit.custom {
            "custom"
        } else {
            preset(&edit.days)
        };
        let mut timing = col()
            .gap(px(8.))
            .child(
                row()
                    .h(px(30.))
                    .child(label(tr("botWhen"), 13., c.sub))
                    .child(spacer())
                    .child(
                        self.bot_choice(Filter::Zone, edit.zones.clone(), &edit.zone, cx)
                            .bg(transparent_black()),
                    ),
            )
            .child(
                row()
                    .gap(px(12.))
                    .child(
                        select(self.bot_choice(
                            Filter::Days,
                            vec![
                                ("work".into(), tr("botWeekdays")),
                                ("daily".into(), tr("botEveryDay")),
                                ("custom".into(), tr("botCustom")),
                            ],
                            repeat,
                            cx,
                        ))
                        .flex_1(),
                    )
                    .child(
                        field(&edit.time)
                            .w(px(134.))
                            .pr(px(12.))
                            .child(icon("clock", 13., c.text)),
                    ),
            );
        if edit.custom {
            let mut days = row().gap(px(4.));
            for day in 1..=7u8 {
                let selected = edit.days.contains(&day);
                days = days.child(
                    action(("week-day", day as usize), cx, move |a, w, cx| {
                        if let Some(d) = &mut a.assistant.schedules.editing {
                            if selected {
                                d.days.retain(|n| *n != day)
                            } else {
                                d.days.push(day);
                                d.days.sort_unstable()
                            }
                            a.bot_next_time(w, cx)
                        }
                    })
                    .flex_1()
                    .justify_center()
                    .h(px(33.))
                    .bg(if selected { tint(c) } else { c.card })
                    .rounded(px(9.))
                    .border_1()
                    .border_color(if selected { c.info } else { c.seam })
                    .child(strong(
                        weekday(day, &self.prefs.locale),
                        12.,
                        if selected { c.accent } else { c.text },
                    )),
                )
            }
            timing = timing.child(days);
        }
        let when = s
            .next
            .map(|at| in_zone(at, &edit.zone))
            .unwrap_or_else(|| "—".into());
        col()
            .gap(px(20.))
            .child(strong(tr(key), 17., c.text).line_height(px(24.)))
            .child(col().child(cap("botName")).child(field(&edit.name)))
            .child(col().child(cap("project")).child(select(self.bot_choice(
                Filter::Schedule,
                self.bot_projects("allProjects"),
                &edit.project,
                cx,
            ))))
            .child(timing)
            .child(
                col().child(cap("botPrompt")).child(
                    col()
                        .min_h(px(156.))
                        .rounded(px(10.))
                        .bg(c.card)
                        .border_1()
                        .border_color(if edit.prompt.focus_handle(cx).is_focused(w) {
                            c.info
                        } else {
                            c.seam
                        })
                        .textarea(&edit.prompt, |area| area.appearance(false).bordered(false)),
                ),
            )
            .child(
                row()
                    .gap(px(10.))
                    .h(px(39.))
                    .child(icon("calendar-clock", 16., c.sub))
                    .child(label(format!("{} · {}", tr("botNext"), when), 13., c.sub)),
            )
            .when(!s.preview_error.is_empty(), |v| {
                v.child(label(s.preview_error.clone(), 13., c.red))
            })
            .child(
                row()
                    .gap(px(12.))
                    .child(
                        bot_button(
                            "cancel-plan",
                            "",
                            "cancelEdit",
                            false,
                            c,
                            cx,
                            Self::previous_bot,
                        )
                        .flex_1(),
                    )
                    .child(
                        bot_button(
                            "save-plan",
                            if s.pending { "loader-circle" } else { "" },
                            "save",
                            true,
                            c,
                            cx,
                            |a, w, cx| {
                                if let Some(payload) = a.plan_request(cx) {
                                    a.save_bot_plan(Save::Edit, payload, w, cx)
                                }
                            },
                        )
                        .flex_1()
                        .when(!valid, |v| v.tab_stop(false).opacity(0.52)),
                    ),
            )
    }
}

pub(super) fn state(a: &Cala, out: &mut Value, cx: &App) {
    let s = &a.assistant.schedules;
    out["bot_edit"] = s.editing.is_some().into();
    out["bot_next"] = s.next.is_some().into();
    out["bot_valid"] = a.plan_request(cx).is_some().into();
    out["bot_remove"] = s.removing.into();
    out["bot_writing"] = s.pending.into();
    out["bot_runs"] = a.results("runs").len().into();
}
impl Schedules {
    pub fn leave(&mut self) {
        self.generation += 1;
        self.removing = false;
        self.editing = None;
        self.next = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn schedule_preview_uses_its_timezone_across_dst() {
        let zone = "America/New_York";
        let before = "2026-03-08T06:30Z"
            .parse::<Timestamp>()
            .unwrap()
            .as_millisecond();
        assert!(in_zone(before, zone).ends_with("01:30"));
        assert!(in_zone(before + 3600000, zone).ends_with("03:30"));
        assert_eq!(preset(&[1, 3, 5]), "custom");
        assert_eq!(preset(&[1, 2, 3, 4, 5]), "work");
    }
}
