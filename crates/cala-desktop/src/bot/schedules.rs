use super::*;
mod binding;
#[path = "../schedules.rs"]
mod scoped;
use gpui_component::label::Label;
use jiff::{Timestamp, tz::TimeZone};

#[derive(Default)]
pub(super) struct Schedules {
    scope: Option<scoped::Scope>,
    target: Option<ScheduleTarget>,
    clock: Option<gpui::Task<()>>,
    archived: bool,
    editing: Option<Editor>,
    removing: bool,
    pending: bool,
    write: api::RetryKey,
    generation: u64,
    next: Option<i64>,
    preview_error: String,
}
#[derive(Clone)]
struct ScheduleTarget {
    space: String,
    task: String,
    topic: String,
    start: i64,
}
impl ScheduleTarget {
    fn new(plan: &Value, source: &Value) -> Self {
        // Historical runs retain their own session even after the plan is detached.
        Self {
            space: plan.s("space").into(),
            task: source.s("task").into(),
            topic: source.s("topic").into(),
            start: source.n("start"),
        }
    }
}
struct Editor {
    binding: Option<binding::Binding>,
    item: Value,
    name: Entity<InputState>,
    time: Entity<InputState>,
    prompt: Entity<TextareaState>,
    project: String,
    zone: String,
    zones: std::rc::Rc<[(String, String)]>,
    days: Vec<u8>,
    repeat: String,
    minutes: Entity<InputState>,
    cron: Entity<InputState>,
    at: Entity<InputState>,
    follow: bool,
    task: String,
    bound: bool,
    targets: Vec<(String, String)>,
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
pub(crate) fn frequency(item: &Value, locale: &str) -> String {
    let rule = &item["rule"];
    if let Some(every) = rule["every"].as_i64() {
        return tr("botEveryMinutes").replace("{count}", &every.to_string());
    }
    if !rule.s("cron").is_empty() {
        return rule.s("cron").into();
    }
    if !rule.s("at").is_empty() {
        return rule.s("at").replace('T', " ");
    }
    let days = days(item);
    let label = match days.as_slice() {
        [6, 7] => tr("botWeekends"),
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
    status(plan).unwrap_or_else(|| in_zone(plan.n("next"), plan.s("zone")))
}
fn schedule_day(when: &jiff::Zoned, locale: &str) -> String {
    let (m, d) = (when.month(), when.day());
    match locale {
        "zh-CN" | "zh-TW" | "ja" => format!("{m}月{d}日"),
        "ko" => format!("{m}월 {d}일"),
        "es" | "fr" => {
            let months = if locale == "es" {
                [
                    "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov",
                    "dic",
                ]
            } else {
                [
                    "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.",
                    "oct.", "nov.", "déc.",
                ]
            };
            format!("{d} {}", months[m as usize - 1])
        }
        _ => when.strftime("%b %-d").to_string(),
    }
}
pub(crate) fn in_zone(time: i64, zone: &str) -> String {
    let (Ok(zone), Ok(instant)) = (TimeZone::get(zone), Timestamp::from_millisecond(time)) else {
        return stamp(time);
    };
    let when = instant.to_zoned(zone.clone());
    let day = if when.date() == Timestamp::now().to_zoned(zone).date() {
        tr("today")
    } else {
        schedule_day(&when, &gpui_component::locale())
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
        [6, 7] => "weekends",
        [1, 2, 3, 4, 5] => "work",
        [1, 2, 3, 4, 5, 6, 7] => "daily",
        _ => "custom",
    }
}
pub(crate) fn status(item: &Value) -> Option<String> {
    let key = if item.yes("archived") {
        "scheduleArchive"
    } else if item.yes("busy") {
        "botWorking"
    } else if !item.yes("enabled") {
        "botPaused"
    } else {
        match item.s("blockedReason") {
            "approval" => "needsApproval",
            "input" => "pendingInput",
            "session" => "scheduleSessionBusy",
            "maintenance" => "scheduleMaintenance",
            "firstTurn" => "sessionHasNotStarted",
            _ if item.yes("blocked") && item.s("taskStatus") == "queued" => "sessionHasNotStarted",
            "attention" => "needsYou",
            "target" => "planUnavailable",
            _ if item.yes("blocked") => "needsYou",
            _ => "",
        }
    };
    let mut text = (!key.is_empty()).then(|| tr(key));
    if item.yes("deferred") && !item.yes("archived") && (item.yes("enabled") || item.yes("busy")) {
        let due = tr("scheduleDeferred");
        text = Some(text.map_or_else(|| due.clone(), |v| format!("{v} · {due}")));
    }
    text
}
fn timing(repeat: &str, value: &str, days: &[u8]) -> Option<Value> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    Some(match repeat {
        "every" => json!({"every":value.parse::<i64>().ok().filter(|v|*v>0)?}),
        "cron" => json!({"cron":value}),
        "at" => json!({"at":value.replace(' ',"T")}),
        _ if !days.is_empty() && value.len() == 5 => json!({"time":value,"days":days}),
        _ => return None,
    })
}
impl Editor {
    fn timing(&self, cx: &App) -> Option<Value> {
        let field = match self.repeat.as_str() {
            "every" => &self.minutes,
            "cron" => &self.cron,
            "at" => &self.at,
            _ => &self.time,
        };
        timing(&self.repeat, &field.read(cx).value(), &self.days)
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
        let path = resource("schedules", id, "");
        self.assistant.schedules.generation += 1;
        let generation = self.assistant.schedules.generation;
        let id = id.to_string();
        self.job(
            w,
            cx,
            move |api| api.get(&path),
            move |a, res, w, cx| {
                if generation != a.assistant.schedules.generation
                    || !matches!(a.assistant.nav.stack.last(),Some(Detail::Plan(key)) if key==&id)
                {
                    return;
                }
                match res {
                    Ok(mut data) => {
                        feed::qualify(&mut data, &owner(&id), &a.assistant.feed.home);
                        a.queries.insert("bot-plan".to_string(), data);
                        a.arm_schedule_clock(w, cx);
                    }
                    Err(e) => a.assistant.error = e.to_string(),
                }
                cx.notify()
            },
        );
        self.bot_query("runs", false, w, cx)
    }
    pub(super) fn bot_editor(&mut self, item: Value, w: &mut Window, cx: &mut Cx) {
        let scope = self
            .assistant
            .schedules
            .scope
            .as_ref()
            .filter(|s| !s.project && item.is_null());
        let topic = scope.filter(|s| s.topic).map(|s| s.id.as_str());
        let task = scope
            .filter(|s| !s.topic)
            .map_or(item.s("task"), |s| s.id.as_str())
            .to_owned();
        let bound = !task.is_empty();
        let follow = bound || topic.is_some();
        let project = if !item.is_null() {
            item.s("project").to_owned()
        } else if bound {
            self.board
                .topic(self.board.task(&task).s("topic_id"))
                .s("project_id")
                .to_owned()
        } else {
            self.prefs.project.clone()
        };
        let project = topic.map_or(project, |id| self.board.topic(id).s("project_id").into());
        let binding = (item.s("owner") != "legacy_bot"
            && (self.schedule_open() || !item.s("owner").is_empty()))
        .then(|| binding::Binding::initial(&item, topic, &task));
        let targets = if binding.is_some() {
            vec![]
        } else {
            self.board.data["tasks"]
                .items()
                .iter()
                .filter_map(|t| {
                    let parent = self.board.topic(t.s("topic_id"));
                    if t.s("race_state") == "inactive"
                        || parent.is_null()
                        || parent.s("status") == "archived"
                        || (!item.is_null() && owner(item.s("id")) != owner(t.s("id")))
                    {
                        return None;
                    }
                    let label = format!(
                        "{} / {} / {}",
                        self.board.project(parent.s("project_id")).s("name"),
                        parent.s("title"),
                        t.s("title")
                    );
                    Some((t.s("id").to_owned(), label))
                })
                .collect()
        };
        if binding.is_some() {
            self.load(
                "schedule-agents",
                &routed(
                    &owner(&project),
                    "agents/installations?executables_only=true",
                ),
                w,
                cx,
            );
        }
        let name = cx.new(|cx| InputState::new(w, cx).default_value(item.s("name").to_owned()));
        name.update(cx, |field, cx| field.focus(w, cx));
        let prompt = cx.new(|cx| {
            TextareaState::new(w, cx)
                .rows(5)
                .default_value(item.s("prompt").to_owned())
        });
        let time = cx.new(|cx| {
            InputState::new(w, cx).default_value(first(item.s("time"), "09:00").to_owned())
        });
        let days = if item["days"].items().is_empty() {
            (1..=5).collect()
        } else {
            days(&item)
        };
        let rule = &item["rule"];
        let repeat = ["every", "cron", "at"]
            .into_iter()
            .find(|k| !rule[*k].is_null())
            .unwrap_or_else(|| preset(&days))
            .to_owned();
        let minutes = cx.new(|cx| {
            InputState::new(w, cx).default_value(rule["every"].as_i64().unwrap_or(5).to_string())
        });
        let cron = cx.new(|cx| {
            InputState::new(w, cx)
                .placeholder("0 9 * * 1-5")
                .default_value(rule.s("cron").to_owned())
        });
        let at = cx.new(|cx| {
            InputState::new(w, cx)
                .placeholder("YYYY-MM-DD HH:MM")
                .default_value(rule.s("at").replace('T', " "))
        });
        let zone = first(item.s("zone"), &zone()).to_owned();
        cx.subscribe(&name, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        cx.subscribe(&prompt, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        for field in [&time, &minutes, &cron, &at] {
            cx.subscribe_in(field, w, |a, _, event, w, cx| {
                if matches!(event, InputEvent::Change) {
                    a.bot_next_time(w, cx)
                }
            })
            .detach();
        }
        self.assistant.schedules.editing = Some(Editor {
            binding,
            item,
            name,
            time,
            prompt,
            project,
            zones: zones(&zone).into(),
            zone,
            days,
            repeat,
            minutes,
            cron,
            at,
            follow,
            task,
            bound,
            targets,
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
            Filter::PlanTopic | Filter::PlanSession | Filter::PlanAgent => {
                let Some(binding) = &mut edit.binding else {
                    return;
                };
                binding.select(k, key);
            }
            Filter::Schedule if edit.follow => {
                edit.task = key.into();
                edit.project = self
                    .board
                    .topic(self.board.task(key).s("topic_id"))
                    .s("project_id")
                    .into()
            }
            Filter::Schedule => edit.project = key.into(),
            Filter::Zone => edit.zone = key.into(),
            Filter::Days => {
                edit.repeat = key.into();
                match key {
                    "daily" => edit.days = (1..=7).collect(),
                    "work" => edit.days = (1..=5).collect(),
                    "weekends" => edit.days = vec![6, 7],
                    _ => {}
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
        let Some(fields) = edit.timing(cx) else {
            return;
        };
        if edit.repeat == "every"
            && edit.item.yes("enabled")
            && edit.item["rule"] == fields
            && edit.item.s("zone") == edit.zone
            && edit.item.s("task") == if edit.follow { edit.task.as_str() } else { "" }
        {
            s.next = Some(edit.item.n("next"));
            return;
        }
        let mut path = format!("schedules/next?zone={}", enc(&edit.zone));
        for (key, v) in fields.as_object().unwrap() {
            let value = if key == "days" {
                edit.days
                    .iter()
                    .map(u8::to_string)
                    .collect::<Vec<_>>()
                    .join(",")
            } else if let Some(t) = v.as_str() {
                t.to_owned()
            } else {
                v.to_string()
            };
            path.push_str(&format!("&{key}={}", enc(&value)));
        }
        let host = owner(first(edit.item.s("id"), first(&edit.task, &edit.project)));
        let path = routed(&host, &path);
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
        if edit.binding.is_none() && edit.follow && edit.task.is_empty() {
            return None;
        }
        let timing = edit.timing(cx)?;
        let mut body = if timing.get("time").is_some() {
            timing
        } else {
            json!({"rule":timing})
        };
        body["name"] = json!(name);
        body["prompt"] = json!(prompt);
        body["zone"] = json!(edit.zone);
        body["space"] = json!(first(edit.item.s("space"), &self.prefs.space));
        if let Some(b) = &edit.binding {
            b.apply(&mut body, &edit.item, &edit.project)?;
        } else {
            body["task"] = json!(edit.follow.then_some(&edit.task));
            if !edit.follow {
                body["project"] = json!((!edit.project.is_empty()).then_some(&edit.project))
            }
        }
        if !edit.item.is_null() {
            body["id"] = edit.item["id"].clone();
            body["updated"] = edit.item["updated"].clone()
        }
        if edit.binding.is_none()
            && let Some(value) = self.data("bot-agent")["selection"].as_object()
        {
            body.as_object_mut().unwrap().extend(value.clone())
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
                ("DELETE", resource("schedules", &id, ""))
            }
            Save::Run => {
                payload = json!({});
                ("POST", resource("schedules", &id, "run"))
            }
            _ => {
                let host = owner(first(&id, first(payload.s("task"), payload.s("project"))));
                if !id.is_empty() {
                    payload["id"] = json!(native_id(&id))
                }
                if !payload.s("task").is_empty() {
                    if host != owner(payload.s("task")) {
                        self.assistant.error = tr("botMissing");
                        return;
                    }
                    payload["task"] = json!(native_id(payload.s("task")));
                }
                if !payload.s("project").is_empty() {
                    if host != owner(payload.s("project")) {
                        self.assistant.error = tr("botMissing");
                        return;
                    }
                    payload["project"] = json!(native_id(payload.s("project")));
                }
                for field in ["topic", "target_topic", "target_task"] {
                    if !payload.s(field).is_empty() {
                        if owner(payload.s(field)) != host {
                            self.assistant.error = tr("botMissing");
                            return;
                        }
                        payload[field] = json!(native_id(payload.s(field)));
                    }
                }
                let route = if payload.get("owner").is_some() || op != Save::Edit {
                    "schedules"
                } else {
                    "bot/schedules"
                };
                ("POST", routed(&host, route))
            }
        };
        let key = s.write.begin(verb, &path, &payload);
        let sent = key.clone();
        s.pending = true;
        self.assistant.error.clear();
        let depth = self.assistant.nav.stack.len();
        let current = self.data("bot-plan");
        let destination =
            (op == Save::Run && current.s("id") == id && !current.s("task").is_empty())
                .then(|| ScheduleTarget::new(current, current));
        self.job(
            w,
            cx,
            move |api| api.send(verb, &path, payload, Some(&key)),
            move |a, res, w, cx| {
                let s = &mut a.assistant.schedules;
                if !s.write.finish(&sent, &res) {
                    return;
                }
                s.pending = false;
                match res {
                    Ok(result) if !result.s("operation_id").is_empty() => {
                        a.assistant.error =
                            tr("operationUnknown").replace("{id}", result.s("operation_id"))
                    }
                    Ok(result) => {
                        s.write = Default::default();
                        s.removing = false;
                        if op == Save::Edit && s.scope.as_ref().is_some_and(|s| s.project) {
                            a.close_schedules(w, cx);
                            a.planner_saved(result, w, cx);
                            a.poll_board(true, w, cx);
                            return;
                        }
                        if matches!(op, Save::Edit | Save::Delete)
                            && depth == a.assistant.nav.stack.len()
                        {
                            a.previous_bot(w, cx)
                        } else {
                            a.refresh_bot_panel(false, w, cx)
                        }
                        if op == Save::Run {
                            if let Some(target) = destination {
                                a.reveal_schedule(target, w, cx)
                            } else {
                                a.close_schedules(w, cx);
                                if !a.bot {
                                    a.show_bot_chat(w, cx)
                                }
                                a.bot_latest(w, cx)
                            }
                        }
                        // change_space already requested the destination snapshot.
                        if a.assistant.schedules.target.is_none() {
                            a.poll_board(true, w, cx);
                        }
                        if a.bot {
                            a.refresh_bot(w, cx)
                        }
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
        .switch_label(
            format!(
                "{} · {}",
                tr(if enabled {
                    "pauseAction"
                } else {
                    "enableAction"
                }),
                item.s("name")
            ),
            enabled,
        )
        .child(toggle(enabled, self.colors))
        .when(self.assistant.schedules.pending, |v| v.opacity(0.6))
    }

    pub(super) fn bot_plans(&self, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let plans = self.results("plans");
        let term = self.assistant.find.text(cx);
        let scope = self.assistant.schedules.scope.as_ref();
        let header = if scope.is_some() {
            row()
                .flex_none()
                .h(px(55.))
                .pl(px(16.))
                .pr(px(14.))
                .border_b_1()
                .border_color(c.line)
                .gap(px(8.))
                .child(label(tr("botSchedules"), 15., c.text).font_weight(FontWeight::MEDIUM))
                .when(!plans.is_empty(), |v| {
                    v.child(label(plans.len().to_string(), 12., c.sub))
                })
                .child(spacer())
                .child(
                    tool("new-schedule", "plus", c, cx, |a, w, cx| {
                        a.inspect_bot(Detail::Edit(Value::Null), w, cx)
                    })
                    .size(px(30.))
                    .rounded(px(8.))
                    .tool_label(tr("botNewSchedule")),
                )
        } else {
            self.collection_title(Pane::Schedules, cx)
        };
        let mut body = col();
        let archived = self
            .assistant
            .collections
            .get("plans")
            .map_or(0, |r| r.archived_count);
        if plans.len() > 7 || archived > 7 || !term.is_empty() {
            body = body.child(self.bot_search_box(w, cx))
        }
        if let Some(scope) = scope {
            let mut groups: Vec<(&str, Vec<&Value>)> = vec![];
            let mut indexes = HashMap::new();
            for plan in plans {
                let id = plan.s("task");
                let index = *indexes.entry(id).or_insert_with(|| {
                    groups.push((id, vec![]));
                    groups.len() - 1
                });
                groups[index].1.push(plan);
            }
            if !scope.topic {
                groups.sort_by_key(|(id, _)| id.is_empty())
            }
            let collapse = scope.topic && groups.len() > 1 && term.is_empty();
            for (i, (id, rows)) in groups.into_iter().enumerate() {
                let open = !collapse
                    || scope
                        .groups
                        .get(id)
                        .copied()
                        .unwrap_or(plans.len() <= 12 || i == 0);
                if scope.topic {
                    let task = id.to_owned();
                    body = body.child(
                        action(("schedule-group", i), cx, move |a, _, _| {
                            if collapse && let Some(scope) = &mut a.assistant.schedules.scope {
                                scope.groups.insert(task.clone(), !open);
                            }
                        })
                        .gap(px(6.))
                        .h(px(32.))
                        .tab_stop(collapse)
                        .when(collapse, |v| {
                            v.child(icon(
                                if open {
                                    "chevron-down"
                                } else {
                                    "chevron-right"
                                },
                                13.,
                                c.sub,
                            ))
                        })
                        .child(icon("message-square", 13., c.sub))
                        .child(
                            strong(
                                if id.is_empty() {
                                    tr("topics")
                                } else {
                                    rows[0].s("taskName").to_owned()
                                },
                                13.,
                                c.text,
                            )
                            .flex_1(),
                        )
                        .child(label(rows.len().to_string(), 12., c.sub)),
                    );
                } else {
                    body = body.child(
                        strong(
                            tr(if id.is_empty() {
                                "planExternal"
                            } else {
                                "planHere"
                            }),
                            12.,
                            c.sub,
                        )
                        .py(px(8.)),
                    );
                }
                if open {
                    for plan in rows {
                        body = body.child(self.schedule_row(plan, cx))
                    }
                }
            }
        } else {
            for (enabled, key) in [(true, "botUpcoming"), (false, "botPaused")] {
                let rows = plans.iter().filter(|v| v.yes("enabled") == enabled);
                let count = rows.clone().count();
                if count == 0 {
                    continue;
                }
                body = body.child(
                    row()
                        .gap(px(8.))
                        .h(px(36.))
                        .child(strong(tr(key), 15., c.text))
                        .child(label(count.to_string(), 12., c.sub)),
                );
                for plan in rows {
                    body = body.child(self.schedule_row(plan, cx))
                }
            }
        }
        let empty = plans.is_empty() && archived == 0;
        body = body.child(self.collect_end("plans", empty, cx));
        if let Some(scope) = scope {
            let topic = if scope.topic {
                scope.id.as_str()
            } else {
                self.board.task(&scope.id).s("topic_id")
            };
            let project = self.board.topic(topic).s("project_id").to_string();
            if !project.is_empty() {
                body = body.child(button(
                    "to-project",
                    tr("planProject"),
                    false,
                    c,
                    cx,
                    move |a, w, cx| a.open_plan_source(&project, "", 0, w, cx),
                ));
            }
        }
        if scope.is_none() && archived > 0 {
            let searching = !term.is_empty();
            let open = self.assistant.schedules.archived || searching;
            body = body.child(
                action("archive-schedules", cx, move |a, w, cx| {
                    if !searching {
                        a.assistant.schedules.archived = !open;
                        if !open {
                            a.bot_query("archived-plans", false, w, cx)
                        }
                    }
                })
                .gap(px(8.))
                .h(px(36.))
                .tab_stop(!searching)
                .aria_label(format!("{} · {archived}", tr("archived")))
                .child(icon("archive", 15., c.sub))
                .child(strong(tr("archived"), 15., c.text))
                .child(label(archived.to_string(), 12., c.sub))
                .child(spacer())
                .child(icon(
                    if open {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    14.,
                    c.sub,
                )),
            );
            if open {
                let mut list = col().id("archive-rows");
                for plan in self.results("archived-plans") {
                    list = list.child(self.schedule_row(plan, cx))
                }
                body = body.child(list.child(self.collect_end("archived-plans", false, cx)))
            }
        }
        if empty && term.is_empty() {
            body = body.when(scope.is_none(), |v| v.mt(px(8.))).child(
                row().when(scope.is_some(), |v| v.mt(px(4.))).child(
                    bot_button(
                        "create-plan",
                        "plus",
                        "botNewSchedule",
                        true,
                        c,
                        cx,
                        |a, w, cx| a.inspect_bot(Detail::Edit(Value::Null), w, cx),
                    )
                    .gap(px(6.))
                    .when(scope.is_some(), |v| v.w_full()),
                ),
            )
        }
        let page = col().child(header);
        if scope.is_some() {
            page.child(
                col()
                    .id("schedule-list")
                    .overflow_y_scroll()
                    .child(body.flex_none().px(px(16.)).pt(px(8.)).pb(px(14.))),
            )
        } else {
            page.child(body)
        }
    }
    fn schedule_row(&self, plan: &Value, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let id = plan.s("id").to_owned();
        let when = if plan.yes("busy")
            || plan.yes("deferred")
            || (!self.schedule_open() && plan.yes("enabled") && !plan.yes("archived"))
        {
            next_stamp(plan)
        } else if plan.yes("enabled") && plan.yes("blocked") && !plan.yes("archived") {
            format!(
                "{} · {}",
                next_stamp(plan),
                frequency(plan, &self.prefs.locale)
            )
        } else {
            frequency(plan, &self.prefs.locale)
        };
        let external = matches!(plan.s("owner"), "project" | "topic");
        let project = plan.s("project").to_owned();
        let origin = if external {
            if plan.s("owner") == "topic" {
                plan.s("topicName").to_owned()
            } else {
                plan.s("projectName").to_owned()
            }
        } else if self.schedule_open() {
            String::new()
        } else if !plan.s("task").is_empty() {
            plan.s("taskName").to_owned()
        } else {
            format!(
                "{} · {}",
                first(plan.s("projectName"), &tr("allProjects")),
                tr("scheduleIndependent")
            )
        };
        row()
            .id(format!("plan-{id}"))
            .gap(px(8.))
            .h(px(62.))
            .child(
                action("open-plan", cx, move |a, w, cx| {
                    a.assistant.error.clear();
                    if external {
                        a.open_plan_source(&project, &id, 0, w, cx)
                    } else {
                        a.inspect_bot(Detail::Plan(id.clone()), w, cx)
                    }
                })
                .aria_label(plan.s("name").to_owned())
                .gap(px(10.))
                .h_full()
                .flex_1()
                .min_w_0()
                .rounded(px(9.))
                .hover(move |s| s.bg(c.selected))
                .child(icon("calendar-clock", 16., c.sub))
                .child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(4.))
                        .child(strong(plan.s("name").to_owned(), 13., c.text).line_height(px(20.)))
                        .child(
                            row()
                                .gap(px(8.))
                                .child(label(
                                    when,
                                    12.,
                                    if plan.yes("busy") {
                                        c.accent
                                    } else if plan.yes("blocked") && plan.yes("enabled") {
                                        c.attention
                                    } else {
                                        c.sub
                                    },
                                ))
                                .when(!origin.is_empty(), |v| {
                                    v.child(label(origin, 12., c.sub).flex_1())
                                }),
                        ),
                ),
            )
            .when(!external && !plan.yes("archived"), |v| {
                let item = plan.clone();
                v.child(
                    tool("quick-edit-plan", "pencil", c, cx, move |a, w, cx| {
                        a.assistant.error.clear();
                        a.inspect_bot(Detail::Edit(item.clone()), w, cx)
                    })
                    .tool_label(format!(
                        "{} · {}",
                        tr("botEditSchedule"),
                        plan.s("name")
                    )),
                )
                .child(self.bot_toggle_plan(plan, cx))
            })
    }
    fn reveal_schedule(&mut self, target: ScheduleTarget, w: &mut Window, cx: &mut Cx) {
        let switch = !target.space.is_empty() && target.space != self.prefs.space;
        if switch
            && !self
                .spaces
                .items()
                .iter()
                .any(|s| s.s("id") == target.space)
        {
            self.assistant.error = tr("botMissing");
            return;
        }
        self.close_schedules(w, cx);
        self.queries.remove("schedule-archive");
        self.assistant.schedules.target = None;
        if switch {
            self.dock_on_reveal();
            let space = target.space.clone();
            self.assistant.schedules.target = Some(target);
            self.change_space(space, w, cx);
        } else {
            self.visit_schedule_target(target, w, cx)
        }
    }
    pub(crate) fn consume_schedule_target(&mut self, w: &mut Window, cx: &mut Cx) {
        if let Some(target) = self.assistant.schedules.target.take()
            && target.space == self.prefs.space
        {
            self.visit_schedule_target(target, w, cx)
        }
    }
    fn visit_schedule_target(&mut self, target: ScheduleTarget, w: &mut Window, cx: &mut Cx) {
        if self.board.task(&target.task).is_null()
            || self.board.topic(&target.topic).s("status") == "archived"
        {
            self.locate_archived_schedule(first(&target.topic, &target.task), w, cx);
            return;
        }
        self.reveal_bot_task(&target.task, w, cx);
        if target.start > 0 && self.chat.as_ref().is_some_and(|ch| ch.id == target.task) {
            self.open_match(target.start, "", w, cx)
        }
    }
    pub(super) fn bot_plan_detail(&self, id: &str, cx: &Cx) -> Div {
        let c = self.colors;
        let current = self.data("bot-plan");
        if current.s("id") != id {
            if !self.assistant.error.is_empty() {
                return row().justify_center().child(button(
                    "retry-plan",
                    tr("retry"),
                    false,
                    c,
                    cx,
                    |a, w, cx| {
                        a.assistant.error.clear();
                        a.refresh_bot_panel(false, w, cx)
                    },
                ));
            }
            return row()
                .justify_center()
                .child(icon("loader-circle", 16., c.sub));
        }
        let editing = current.clone();
        let run_id = id.to_string();
        let s = &self.assistant.schedules;
        let archived = current.yes("archived");
        let busy = s.pending || current.yes("busy");
        let disabled = busy || (current.yes("blocked") && !current.yes("retryable"));
        let next = status(current)
            .unwrap_or_else(|| format!("{} · {}", tr("botNext"), next_stamp(current)));
        let destination = ScheduleTarget::new(current, current);
        let mut body = col()
            .child(
                row()
                    .gap(px(8.))
                    .h(px(30.))
                    .child(strong(current.s("name").to_owned(), 17., c.text).flex_1())
                    .when(!archived, |v| v.child(self.bot_toggle_plan(current, cx)))
                    .when(archived, |v| v.child(icon("archive", 16., c.sub))),
            )
            .child(
                label(
                    next,
                    13.,
                    if current.yes("busy") {
                        c.accent
                    } else if archived || !current.yes("enabled") {
                        c.sub
                    } else if current.yes("blocked") || current.yes("deferred") {
                        c.attention
                    } else {
                        c.accent
                    },
                )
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
            .when(!destination.task.is_empty(), |v| {
                v.child(
                    action("schedule-target", cx, move |a, w, cx| {
                        a.reveal_schedule(destination.clone(), w, cx)
                    })
                    .aria_label(current.s("taskName").to_owned())
                    .gap(px(8.))
                    .h(px(39.))
                    .child(icon("message-square", 15., c.sub))
                    .child(label(current.s("taskName").to_owned(), 13., c.text).flex_1())
                    .child(icon("chevron-right", 14., c.sub)),
                )
            })
            .when(current.s("task").is_empty(), |v| {
                v.child(
                    row()
                        .gap(px(8.))
                        .h(px(39.))
                        .child(deliveries::project(current.s("projectName"), c))
                        .child(label(tr("scheduleIndependent"), 12., c.sub)),
                )
            })
            .child(strong(tr("botPrompt"), 13., c.sub).mt(px(12.)))
            .child(
                div()
                    .mt(px(16.))
                    .mb(px(18.))
                    .text_size(px(14.))
                    .line_height(px(24.))
                    .child(Label::new(current.s("prompt").to_owned()).selectable(true)),
            )
            .when(!archived, |v| {
                v.child(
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
                                    if !disabled {
                                        a.save_bot_plan(Save::Run, json!({"id":run_id}), w, cx)
                                    }
                                },
                            )
                            .flex_1()
                            .when(disabled, |v| v.tab_stop(false).opacity(0.6)),
                        ),
                )
            })
            .child(separator(c).mt(px(20.)).mb(px(16.)))
            .child(
                strong(
                    if self.results("runs").is_empty() {
                        tr("botRuns")
                    } else {
                        format!("{} · {}", tr("botRuns"), self.results("runs").len())
                    },
                    15.,
                    c.text,
                )
                .font_weight(FontWeight::SEMIBOLD)
                .line_height(px(23.))
                .mb(px(10.)),
            );
        let runs = self.results("runs");
        for (i, run) in runs.iter().enumerate() {
            let target = first(run.s("result"), run.s("id")).to_string();
            let file = qualified(&owner(id), &native_id(run.s("file")));
            let destination = ScheduleTarget::new(current, run);
            let at = in_zone(run.n("at"), current.s("zone"));
            let state = step(run);
            let done = run.s("state") == "idle";
            let has_file = !run.s("file").is_empty();
            body = body.child(
                action(("run", i), cx, move |a, w, cx| {
                    if !destination.task.is_empty() {
                        a.reveal_schedule(destination.clone(), w, cx)
                    } else if done && has_file {
                        a.close_schedules(w, cx);
                        if !a.bot {
                            a.show_bot_chat(w, cx)
                        }
                        a.inspect_bot(Detail::File(file.clone()), w, cx)
                    } else {
                        a.close_schedules(w, cx);
                        if !a.bot {
                            a.show_bot_chat(w, cx)
                        }
                        a.bot_locate(&target, w, cx)
                    }
                })
                .aria_label(format!("{state} · {at}"))
                .pt(px(14.))
                .pb(px(10.))
                .gap(px(12.))
                .hover(move |s| s.bg(c.selected))
                .child(job_icon(run, c))
                .child(
                    col()
                        .flex_1()
                        .child(label(at, 12., c.sub).line_height(px(18.)))
                        .when(has_file, |v| v.child(icon("file-text", 14., c.sub)))
                        .child(strong(state, 13., c.text).line_height(px(19.5))),
                )
                .child(icon("chevron-right", 15., c.sub)),
            )
        }
        body = body
            .child(self.collect_end("runs", runs.is_empty(), cx))
            .child(separator(c).mt(px(20.)));
        if archived {
            return body;
        }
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
                        if confirm { "confirmDelete" } else { "delete" },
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
        let scoped = s.scope.is_some();
        let nav = &self.assistant.nav;
        let sheet = scoped || !nav.side;
        let (height, radius, font) = if scoped {
            (36., 9., 13.)
        } else {
            (37., 10., 14.)
        };
        let surface = if scoped || !sheet || c.dark {
            c.text.opacity(if c.dark && !scoped { 0.05 } else { 0.04 })
        } else {
            c.card
        };
        let cap = |id| {
            label(tr(id), 12., c.sub)
                .line_height(px(18.))
                .font_weight(FontWeight::MEDIUM)
        };
        let field = |input: &Entity<InputState>| {
            row()
                .h(px(height))
                .bg(c.card)
                .rounded(px(radius))
                .border_1()
                .border_color(c.seam)
                .when(input.focus_handle(cx).is_focused(w), |v| {
                    v.border_color(c.focus()).shadow(c.focus_ring(2., 0.14))
                })
                .child(
                    div().min_w_0().flex_1().child(
                        Input::new(input)
                            .appearance(false)
                            .bordered(false)
                            .text_size(px(font))
                            .line_height(px(font * 1.5))
                            .text_color(c.text),
                    ),
                )
        };
        let select = |choice: Stateful<Div>| {
            choice
                .bg(c.card)
                .border_1()
                .border_color(c.seam)
                .rounded(px(radius))
                .h(px(height))
                .px(px(10.))
                .justify_between()
                .max_w_full()
        };
        let valid = self.plan_request(cx).is_some() && !s.pending;
        let repeat = edit.repeat.as_str();
        let locked =
            edit.item.yes("busy") || matches!(edit.item.s("blockedReason"), "approval" | "input");
        let target = if let Some(b) = &edit.binding {
            self.plan_binding(edit, b, locked, cx)
        } else {
            let mut modes = row()
                .gap(px(3.))
                .p(px(3.))
                .rounded(px(10.))
                .bg(c.text.opacity(0.08));
            for (follow, key) in [(true, "scheduleFollow"), (false, "scheduleIndependent")] {
                let selected = edit.follow == follow;
                modes = modes.child(
                    action(key, cx, move |a, w, cx| {
                        if !locked
                            && !selected
                            && let Some(edit) = &mut a.assistant.schedules.editing
                        {
                            edit.follow = follow;
                            a.bot_next_time(w, cx)
                        }
                    })
                    .h(px(30.))
                    .flex_1()
                    .rounded(px(7.))
                    .justify_center()
                    .when(selected, |v| v.bg(c.card).shadow_sm())
                    .when(!selected && locked, |v| v.opacity(0.48).tab_stop(false))
                    .child(
                        label(tr(key), 12., if selected { c.text } else { c.sub })
                            .font_weight(FontWeight::MEDIUM),
                    ),
                );
            }
            let mut target = col().gap(px(6.)).child(cap("scheduleMode")).child(modes);
            if edit.follow && edit.bound {
                let name = first(
                    edit.item.s("taskName"),
                    self.board.task(&edit.task).s("title"),
                );
                target = target.child(
                    row()
                        .gap(px(8.))
                        .h(px(36.))
                        .px(px(10.))
                        .bg(surface)
                        .rounded(px(9.))
                        .border_1()
                        .border_color(c.line)
                        .child(icon("message-square", 14., c.sub))
                        .child(label(name.to_owned(), 13., c.text)),
                )
            } else {
                let (items, value) = if edit.follow {
                    let mut choices = vec![(String::new(), tr("schedulePick"))];
                    choices.extend(edit.targets.iter().cloned());
                    (choices, &edit.task)
                } else {
                    let mut choices = self.bot_projects("allProjects");
                    if !edit.item.is_null() {
                        choices.retain(|(id, _)| {
                            id.is_empty() || owner(id) == owner(edit.item.s("id"))
                        })
                    }
                    (choices, &edit.project)
                };
                target = target.child(select(self.bot_choice(Filter::Schedule, items, value, cx)))
            }
            target
        };
        // Both controls reserve 10px of padding and a 1px border per side
        // before sharing the remaining width with the CSS flex factors.
        let clock = match repeat {
            "every" => field(&edit.minutes),
            "cron" => field(&edit.cron),
            "at" => field(&edit.at),
            _ => field(&edit.time)
                .pr(px(12.))
                .child(icon("clock", 13., c.text)),
        }
        .flex_basis(px(22.))
        .flex_grow(if matches!(repeat, "cron" | "at") {
            3.
        } else {
            1.
        });
        let mut timing = col()
            .gap(px(6.))
            .child(
                row().child(cap("botWhen")).child(spacer()).child(
                    self.bot_choice(Filter::Zone, edit.zones.clone(), &edit.zone, cx)
                        .h(px(if scoped { 36. } else { 26. }))
                        .px(px(6.))
                        .max_w(relative(0.65))
                        .rounded(px(if scoped { 9. } else { 6. }))
                        .bg(transparent_black()),
                ),
            )
            .child(
                row()
                    .gap(px(8.))
                    .child(
                        select(self.bot_choice(
                            Filter::Days,
                            vec![
                                ("work".into(), tr("botWeekdays")),
                                ("daily".into(), tr("botEveryDay")),
                                ("weekends".into(), tr("botWeekends")),
                                ("custom".into(), tr("botCustom")),
                                ("every".into(), tr("botInterval")),
                                ("at".into(), tr("botOnce")),
                                ("cron".into(), tr("botCron")),
                            ],
                            repeat,
                            cx,
                        ))
                        .flex_basis(px(22.))
                        .flex_grow(1.45),
                    )
                    .child(clock)
                    .when(repeat == "every", |v| {
                        v.child(label(tr("botMinutes"), 13., c.sub).flex_none())
                    }),
            );
        if repeat == "custom" {
            let mut days = row().mt(px(2.)).gap(px(4.));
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
                    .h(px(30.))
                    .bg(if selected { c.accent } else { surface })
                    .rounded(px(8.))
                    .when(!selected, |v| v.hover(move |v| v.bg(c.selected)))
                    .child(
                        label(
                            weekday(day, &self.prefs.locale),
                            12.,
                            if selected { c.ink } else { c.sub },
                        )
                        .when(selected, |v| v.font_weight(FontWeight::SEMIBOLD)),
                    ),
                )
            }
            timing = timing.child(days);
        }
        let when = s
            .next
            .map(|at| in_zone(at, &edit.zone))
            .unwrap_or_else(|| "—".into());
        timing = timing.child(
            row()
                .h(px(28.5))
                .px(px(10.))
                .rounded(px(8.))
                .bg(surface)
                .gap(px(6.))
                .child(icon("calendar-clock", 13., c.muted))
                .child(
                    label(format!("{} · {}", tr("botNext"), when), 11., c.sub)
                        .line_height(px(16.5)),
                ),
        );
        let prompt = col()
            .h(px(if scoped { 100. } else { 130.5 }))
            .rounded(px(10.))
            .bg(c.card)
            .border_1()
            .border_color(c.seam)
            .when(edit.prompt.focus_handle(cx).is_focused(w), |v| {
                if scoped {
                    v.shadow(c.focus_outline())
                } else {
                    v.border_color(c.focus()).shadow(c.focus_ring(2., 0.14))
                }
            })
            .p(px(2.))
            .textarea(&edit.prompt, |area| {
                area.appearance(false)
                    .bordered(false)
                    .text_size(px(font))
                    .line_height(px(font * 1.55))
                    .text_color(c.text)
                    .h(relative(1.))
            });
        let form = col()
            .flex_none()
            .gap(px(8.))
            .when(sheet, |v| v.px(px(16.)).pt(px(16.)).pb(px(20.)))
            .when(!sheet, |v| {
                v.child(strong(tr(key), 17., c.text).line_height(px(24.)))
            })
            .child(
                col()
                    .gap(px(6.))
                    .child(cap("botName"))
                    .child(field(&edit.name)),
            );
        let instruction = col().gap(px(6.)).child(cap("botPrompt")).child(prompt);
        let form = if s.scope.as_ref().is_some_and(|scope| scope.project) {
            form.child(instruction).child(timing).child(target)
        } else {
            form.child(target).child(timing).child(instruction)
        };
        let footer = col()
            .flex_none()
            .gap(px(8.))
            .pt(px(12.))
            .when(sheet, |v| {
                v.px(px(16.)).pb(px(14.)).border_t_1().border_color(c.line)
            })
            .when(!s.preview_error.is_empty(), |v| {
                let message = if s.preview_error.starts_with("HTTP ") {
                    s.preview_error.replacen(" · ", ": ", 1)
                } else {
                    s.preview_error.clone()
                };
                v.child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(17.4))
                        .text_color(c.red)
                        .px(px(10.))
                        .py(px(8.))
                        .rounded(px(8.))
                        .bg(c.red.opacity(0.1))
                        .child(message),
                )
            })
            .child(
                row()
                    .gap(px(8.))
                    .child(
                        bot_button(
                            "cancel-plan",
                            "",
                            "cancelEdit",
                            false,
                            c,
                            cx,
                            Self::schedule_back,
                        )
                        .bg(c.control_surface())
                        .when(s.pending, |v| v.tab_stop(false).opacity(0.48))
                        .flex_1(),
                    )
                    .child(
                        bot_button(
                            "save-plan",
                            if s.pending { "loader-circle" } else { "" },
                            if !s.preview_error.is_empty() || !self.assistant.error.is_empty() {
                                "retry"
                            } else {
                                "save"
                            },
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
                        .border_1()
                        .border_color(transparent_black())
                        .gap(px(6.))
                        .when(!valid, |v| v.tab_stop(false).opacity(0.48)),
                    ),
            );
        if !sheet {
            return col().child(form).child(footer);
        }
        let back = if nav.stack.len() > 1 {
            "back"
        } else if nav.pane == Pane::Pulse {
            "overview"
        } else {
            "botSchedules"
        };
        let bar = row()
            .relative()
            .h(px(45.))
            .flex_none()
            .border_b_1()
            .border_color(c.line)
            .justify_center()
            .child(
                label(tr(key), 13., c.text)
                    .line_height(px(18.2))
                    .font_weight(FontWeight::MEDIUM)
                    .max_w(relative(0.48)),
            )
            .child(
                action("schedule-parent", cx, Self::schedule_back)
                    .absolute()
                    .left(px(10.))
                    .top(px(7.))
                    .h(px(30.))
                    .pl(px(4.))
                    .pr(px(8.))
                    .gap(px(4.))
                    .rounded(px(8.))
                    .max_w(relative(0.52))
                    .hover(move |v| v.bg(c.selected))
                    .child(icon("chevron-left", 16., c.sub))
                    .child(cap(back)),
            );
        col()
            .when(!scoped, |v| v.size_full())
            .child(bar)
            .child(
                col()
                    .id("schedule-form")
                    .overflow_y_scroll()
                    .when(!scoped, |v| v.flex_1())
                    .child(form),
            )
            .child(footer)
    }
}

pub(super) fn state(a: &Cala, out: &mut Value, cx: &App) {
    let s = &a.assistant.schedules;
    out["schedule_open"] = a.schedule_open().into();
    out["schedule_scope"] = json!(s.scope.as_ref().map(|scope| &scope.id));
    out["schedule_rule"] = json!(s.editing.as_ref().map(|edit| &edit.repeat));
    a.inspect_planner(out);
    out["schedule_follow"] = json!(s.editing.as_ref().map(|edit| edit.follow));
    out["schedule_count"] = a.results("plans").len().into();
    out["schedule_preview_error"] = (!s.preview_error.is_empty()).into();
    out["bot_edit"] = s.editing.is_some().into();
    out["bot_next"] = s.next.is_some().into();
    out["bot_valid"] = a.plan_request(cx).is_some().into();
    out["bot_remove"] = s.removing.into();
    out["bot_writing"] = s.pending.into();
    out["bot_runs"] = a.results("runs").len().into();
}
impl Schedules {
    pub fn leave(&mut self) {
        self.clock = None;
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
    #[test]
    fn rules_have_exclusive_wire_shapes() {
        assert_eq!(timing("every", " 15 ", &[]), Some(json!({"every":15})));
        for invalid in ["", "0", "-5", "1.5"] {
            assert!(timing("every", invalid, &[]).is_none())
        }
        assert_eq!(
            timing("cron", " 0 9,18 * * MON-FRI ", &[1]),
            Some(json!({"cron":"0 9,18 * * MON-FRI"}))
        );
        assert_eq!(
            timing("at", "2030-05-02 10:30", &[]),
            Some(json!({"at":"2030-05-02T10:30"}))
        );
        assert_eq!(
            timing("weekends", "09:00", &[6, 7]),
            Some(json!({"time":"09:00","days":[6,7]}))
        );
        assert_eq!(preset(&[6, 7]), "weekends");
        assert!(timing("custom", "09:00", &[]).is_none());
    }
    #[test]
    fn only_scheduled_turns_force_queue() {
        assert!(Cala::scheduled_turn(
            &json!({"session":{"active_schedule":"s","active_turn_id":"t"}})
        ));
        assert!(!Cala::scheduled_turn(
            &json!({"session":{"active_turn_id":"t"}})
        ));
        assert!(!Cala::scheduled_turn(
            &json!({"session":{"active_schedule":null}})
        ));
    }
    #[test]
    fn archived_and_active_states_take_priority_over_pause() {
        assert_eq!(
            status(&json!({"archived":true,"enabled":false})),
            Some(tr("scheduleArchive"))
        );
        assert_eq!(
            status(&json!({"busy":true,"enabled":false})),
            Some(tr("botWorking"))
        );
        assert_eq!(
            status(&json!({"enabled":true,"blockedReason":"approval","deferred":true})),
            Some(format!(
                "{} · {}",
                tr("needsApproval"),
                tr("scheduleDeferred")
            ))
        );
        assert_eq!(status(&json!({"enabled":true})), None);
    }
    #[test]
    fn schedule_dates_use_the_execution_day_and_locale() {
        let when = "2026-02-01T00:30Z"
            .parse::<Timestamp>()
            .unwrap()
            .to_zoned(TimeZone::get("America/New_York").unwrap());
        for (locale, expected) in [
            ("zh-CN", "1月31日"),
            ("zh-TW", "1月31日"),
            ("ja", "1月31日"),
            ("ko", "1월 31일"),
            ("en", "Jan 31"),
            ("es", "31 ene"),
            ("fr", "31 janv."),
        ] {
            assert_eq!(schedule_day(&when, locale), expected);
        }
    }
    #[test]
    fn history_keeps_original_host_and_event_after_detaching() {
        let plan = json!({"space":"other","task":null,"topic":null});
        let task = qualified("workstation", "task");
        let topic = qualified("workstation", "topic");
        let run = json!({"task":task,"topic":topic,"start":77});
        let target = ScheduleTarget::new(&plan, &run);
        assert_eq!(target.task, task);
        assert_eq!(target.topic, topic);
        assert_eq!(target.space, "other");
        assert_eq!(target.start, 77);
    }
}
