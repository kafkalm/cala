//! Project schedules are a workspace page. Only navigation and query results live here.
use super::*;
use bot::schedules::{frequency, in_zone, status};
use forms::{native_id, qualified};
use gpui_component::label::Label;
use jiff::Timestamp;

mod view;

#[derive(Default)]
pub(crate) struct Planner {
    search: Option<Entity<InputState>>,
    debounce: Option<gpui::Task<()>>,
    clock: Option<gpui::Task<()>>,
    plans: Rows,
    runs: Rows,
    history: bool,
    archived: bool,
    plan: Value,
    run: Value,
    filter: &'static str,
    days: i64,
    show_prompt: bool,
    show_params: bool,
    removing: bool,
    writing: String,
    receipt: api::RetryKey,
    error: String,
}

#[derive(Default)]
struct Rows {
    items: Vec<Value>,
    next: Option<i64>,
    error: String,
    scroll: UniformListScrollHandle,
}

const PLANS: &str = "planner/plans";
const RUNS: &str = "planner/runs";
const DETAIL: &str = "planner/detail";

impl Rows {
    fn apply(&mut self, mut page: Value, more: bool) {
        self.error.clear();
        let Some(Value::Array(mut rows)) = page.get_mut("items").map(Value::take) else {
            return;
        };
        // History is ordered by immutable start event. Preserve the older pages
        // when a refreshed first page overlaps, even if new turns have arrived.
        if !more
            && let Some(cursor) = page["next"].as_i64()
            && rows.last().is_some_and(|v| v["start"] == cursor)
            && let Some(i) = self.items.iter().position(|v| v["start"] == cursor)
        {
            rows.extend(self.items.drain(i + 1..));
        } else {
            self.next = page["next"].as_i64();
        }
        if !more {
            self.items.clear()
        }
        self.items.extend(rows);
        let mut ids = HashSet::new();
        self.items.retain(|v| ids.insert(v.s("id").to_owned()));
    }
}
impl Planner {
    fn rows(&self, key: &str) -> &Rows {
        if key == PLANS {
            &self.plans
        } else {
            &self.runs
        }
    }
    fn run_route(&self, project: &str) -> String {
        let mut path = if self.history {
            format!("schedule-runs?project={}", enc(&native_id(project)))
        } else {
            format!(
                "schedules/{}/runs?limit=40",
                enc(&native_id(self.plan.s("id")))
            )
        };
        if !self.filter.is_empty() {
            path.push_str(&format!("&state={}", self.filter))
        }
        if self.days > 0 && self.history {
            let start = Timestamp::now().as_millisecond() - self.days * 86_400_000;
            path.push_str(&format!("&from={start}"));
        }
        path
    }
}

impl Cala {
    pub(crate) fn inspect_planner(&self, out: &mut Value) {
        let p = &self.planner;
        out["plan_count"] = json!(p.plans.items.len());
        out["plan_next"] = json!(p.plans.next);
        out["plan_pending"] = json!(self.queries.pending(PLANS));
        out["plan_error"] = json!(!p.plans.error.is_empty());
        out["plan_name"] = p.plan["name"].clone();
        out["plan_enabled"] = p.plan["enabled"].clone();
        out["plan_history"] = json!(p.history);
        out["plan_runs"] = json!(p.runs.items.len());
        out["plan_state"] = p.run["state"].clone();
    }
    pub(crate) fn leave_planner(&mut self) {
        self.queries.remove_where(|k| k.starts_with("planner/"));
        self.planner = Default::default();
    }
    pub(crate) fn start_planner(&mut self, w: &mut Window, cx: &mut Cx) {
        let input = cx.new(|cx| InputState::new(w, cx).placeholder(tr("scheduleFind")));
        cx.subscribe_in(&input, w, |a, field, e: &InputEvent, w, cx| {
            if !matches!(e, InputEvent::Change) || a.planner.search.as_ref() != Some(field) {
                return;
            }
            a.planner.debounce = Some(cx.spawn_in(w, async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(180))
                    .await;
                let _ = this.update_in(cx, |a, w, cx| {
                    if !a.planner.history {
                        a.planner_reset(PLANS, w, cx)
                    }
                });
            }));
        })
        .detach();
        self.planner.search = Some(input);
        self.planner.days = 7;
        self.planner_fetch(PLANS, false, w, cx);
    }
    pub(crate) fn open_plan_source(
        &mut self,
        project: &str,
        id: &str,
        start: i64,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        self.close_schedules(w, cx);
        if self.prefs.project != project {
            self.project(project, w, cx)
        }
        self.go(Page::Schedules, w, cx);
        if id.is_empty() {
            return;
        }
        let id = id.to_string();
        self.planner.plan = json!({"id":id});
        let route = resource("schedules", &id, "");
        self.latest_job(
            "planner/source",
            w,
            cx,
            move |api| api.get(&route),
            move |a, res, w, cx| {
                if a.planner.plan.s("id") != id || a.planner.history {
                    return;
                }
                match res {
                    Ok(mut plan) => {
                        bot::qualify_schedule(&mut plan, &owner(&id));
                        if plan.yes("archived") {
                            a.planner.archived = true;
                            a.planner_fetch(PLANS, false, w, cx)
                        }
                        a.planner_select(plan, w, cx);
                    }
                    Err(_) if start > 0 => {
                        a.planner_tab(true, w, cx);
                        a.planner_run(&qualified(&owner(&id), &format!("turn-{start}")), w, cx);
                    }
                    Err(e) => a.planner.error = e.to_string(),
                }
                cx.notify();
            },
        )
    }
    fn planner_tab(&mut self, history: bool, w: &mut Window, cx: &mut Cx) {
        self.planner.history = history;
        self.planner.filter = "";
        self.planner.removing = false;
        self.queries.remove("planner/source");
        if history || self.planner.plan.s("name").is_empty() {
            self.planner_reset(if history { RUNS } else { PLANS }, w, cx);
        } else {
            self.planner_reset(RUNS, w, cx);
            self.planner_fetch(PLANS, false, w, cx);
        }
    }
    fn planner_reset(&mut self, key: &'static str, w: &mut Window, cx: &mut Cx) {
        self.queries.remove(DETAIL);
        self.planner.run = Value::Null;
        self.planner.runs = Default::default();
        self.planner.error.clear();
        if key == PLANS {
            self.queries.remove(RUNS);
            self.planner.plans = Default::default();
            self.planner.plan = Value::Null;
        }
        self.planner_fetch(key, false, w, cx);
        cx.notify();
    }
    fn planner_fetch(&mut self, key: &'static str, more: bool, w: &mut Window, cx: &mut Cx) {
        if self.page != Page::Schedules || (key == PLANS && self.planner.history) {
            return;
        }
        let p = &self.planner;
        if key == RUNS && !p.history && p.plan.s("id").is_empty() {
            return;
        }
        let project = &self.prefs.project;
        let host = owner(project);
        let mut path = if key == PLANS {
            let q = p
                .search
                .as_ref()
                .map(|i| i.read(cx).value())
                .unwrap_or_default();
            format!(
                "schedules?core_only=true&project={}&archived={}&q={}",
                enc(&native_id(project)),
                p.archived,
                enc(q.trim())
            )
        } else {
            p.run_route(project)
        };
        let rows = p.rows(key);
        if more {
            let Some(next) = rows.next else { return };
            if self.queries.pending(key) {
                return;
            }
            path.push_str(&format!("&before={next}"));
        }
        let desired = if more || key == RUNS {
            0
        } else {
            rows.items.len()
        };
        let path = routed(&host, &path);
        self.latest_job(
            key,
            w,
            cx,
            move |api| {
                let mut page = api.get(&path)?;
                while page["items"].items().len() < desired {
                    let Some(cursor) = page["next"].as_i64() else {
                        break;
                    };
                    let mut next = api.get(&format!("{path}&before={cursor}"))?;
                    if let (Some(items), Some(chunk)) =
                        (page["items"].as_array_mut(), next["items"].as_array_mut())
                    {
                        items.append(chunk)
                    }
                    page["next"] = next["next"].take();
                }
                if let Some(rows) = page["items"].as_array_mut() {
                    for item in rows {
                        bot::qualify_schedule(item, &host)
                    }
                }
                Ok(page)
            },
            move |a, result, w, cx| {
                let p = &mut a.planner;
                let rows = if key == PLANS {
                    &mut p.plans
                } else {
                    &mut p.runs
                };
                match result {
                    Err(e) => rows.error = e.to_string(),
                    Ok(page) => {
                        rows.apply(page, more);
                        if !more && key == PLANS && !p.history {
                            if let Some(plan) = rows.items.iter().find(|v| v["id"] == p.plan["id"])
                            {
                                p.plan = plan.clone();
                            } else if p.plan.is_null()
                                && let Some(first) = rows.items.first()
                            {
                                let first = first.clone();
                                a.planner_select(first, w, cx);
                            }
                        } else if !more
                            && key == RUNS
                            && p.history
                            && p.run.is_null()
                            && let Some(first) = rows.items.first()
                        {
                            let id = first.s("id").to_owned();
                            a.planner_run(&id, w, cx);
                        }
                    }
                }
                a.planner_clock(w, cx);
                cx.notify()
            },
        );
    }
    fn planner_clock(&mut self, w: &mut Window, cx: &mut Cx) {
        let p = &mut self.planner;
        p.clock = None;
        let active = |r: &Value| matches!(r.s("state"), "running" | "waiting");
        let mut delay = if active(&p.run) || p.runs.items.iter().any(active) {
            4000
        } else {
            60000
        };
        if !p.history {
            let now = Timestamp::now().as_millisecond();
            for v in &p.plans.items {
                if v.yes("busy") || v.yes("deferred") {
                    delay = delay.min(4000)
                } else if v.yes("enabled") && !v.yes("archived") {
                    delay = delay.min((v.n("next") - now + 200).max(1500))
                }
            }
        }
        p.clock = Some(cx.spawn_in(w, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(delay as u64))
                .await;
            let _ = this.update_in(cx, |a, w, cx| {
                if !a.planner.history {
                    a.planner_fetch(PLANS, false, w, cx)
                }
                a.planner_fetch(RUNS, false, w, cx);
                if active(&a.planner.run) {
                    let id = a.planner.run.s("id").to_owned();
                    a.planner_run(&id, w, cx)
                }
            });
        }));
    }
    fn planner_select(&mut self, plan: Value, w: &mut Window, cx: &mut Cx) {
        self.planner.plan = plan;
        self.planner.removing = false;
        self.planner.filter = "";
        self.planner_reset(RUNS, w, cx);
    }
    fn planner_run(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let path = resource("schedule-runs", id, "");
        let host = owner(id);
        if self.planner.run.s("id") != id {
            self.planner.show_params = false;
            self.planner.show_prompt = false;
            self.planner.run = json!({"id":id});
        }
        self.planner.error.clear();
        self.latest_job(
            DETAIL,
            w,
            cx,
            move |api| api.get(&path),
            move |a, r, w, cx| {
                match r {
                    Ok(mut v) => {
                        bot::qualify_schedule(&mut v, &host);
                        // A short turn can finish between the launch snapshot and
                        // the next board poll. Refresh before opening its session.
                        let task = a.board.task(v.s("task"));
                        if task.is_null()
                            || (task.s("status") == "running" && v.s("state") != "running")
                        {
                            a.poll_board(true, w, cx);
                        }
                        a.planner.run = v;
                    }
                    Err(e) => a.planner.error = e.to_string(),
                }
                a.planner_clock(w, cx);
                cx.notify()
            },
        );
    }
    pub(crate) fn planner_saved(&mut self, mut plan: Value, w: &mut Window, cx: &mut Cx) {
        if self.page != Page::Schedules {
            return;
        }
        bot::qualify_schedule(&mut plan, &owner(&self.prefs.project));
        self.planner.history = false;
        self.planner.archived = false;
        self.planner_select(plan, w, cx);
        self.planner_fetch(PLANS, false, w, cx);
    }
    fn planner_write(
        &mut self,
        id: &str,
        op: &'static str,
        body: Value,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if !self.planner.writing.is_empty() {
            return;
        }
        let (verb, path) = match op {
            "delete" => ("DELETE", resource("schedules", id, "")),
            "restore" => ("DELETE", resource("topics", id, "archive")),
            "run" => ("POST", resource("schedules", id, "run")),
            _ => ("POST", routed(&owner(id), "schedules")),
        };
        let key = self.planner.receipt.begin(verb, &path, &body);
        let sent = key.clone();
        self.planner.writing = id.into();
        self.planner.error.clear();
        let host = owner(id);
        let id = id.to_string();
        self.job(
            w,
            cx,
            move |api| api.send(verb, &path, body, Some(&key)),
            move |a, result, w, cx| {
                let p = &mut a.planner;
                if !p.receipt.finish(&sent, &result) {
                    return;
                }
                p.writing.clear();
                match result {
                    Err(e) => p.error = e.to_string(),
                    Ok(v) if !v.s("operation_id").is_empty() => {
                        p.error = tr("operationUnknown").replace("{id}", v.s("operation_id"))
                    }
                    Ok(v) => {
                        p.receipt = Default::default();
                        p.removing = false;
                        if op == "restore" && p.plan.yes("archived") {
                            p.archived = false;
                            p.plans = Default::default();
                        }
                        if op == "delete" && p.plan.s("id") == id {
                            p.plan = Value::Null;
                            p.run = Value::Null;
                            p.runs = Default::default();
                            a.queries.remove(RUNS);
                            a.queries.remove(DETAIL);
                        }
                        if op == "run"
                            && !v.s("run_id").is_empty()
                            && (p.history && p.run.s("schedule") == id
                                || !p.history && p.plan.s("id") == id)
                        {
                            a.planner_run(&qualified(&host, v.s("run_id")), w, cx)
                        }
                        a.planner_fetch(PLANS, false, w, cx);
                        a.planner_fetch(RUNS, false, w, cx);
                        a.poll_board(true, w, cx);
                    }
                }
                cx.notify()
            },
        );
        cx.notify();
    }
}
