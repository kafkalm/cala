use super::*;
#[derive(Default)]
pub(super) struct Overview {
    pub group: String,
    pub limit: usize,
}

fn title_key(pane: Pane) -> &'static str {
    match pane {
        Pane::Pulse => "overview",
        Pane::Search => "botHistory",
        Pane::Settings => "settings",
        Pane::Memory => "botMemory",
        Pane::Jobs => "botCurrent",
        Pane::Files => "botFiles",
        Pane::Schedules => "botSchedules",
    }
}
impl Cala {
    pub(crate) fn bot_search(&mut self, w: &mut Window, cx: &mut Cx) {
        self.open_bot_pane(Pane::Search, w, cx);
        if let Some(input) = &self.assistant.find.query {
            input.update(cx, |s, cx| s.focus(w, cx))
        }
    }
    pub(super) fn refresh_bot_panel(&mut self, opened: bool, w: &mut Window, cx: &mut Cx) {
        if opened {
            self.assistant.schedules.leave();
            self.assistant.files.hide();
            self.queries.remove("bot-file");
        }
        let Some(pane) = self
            .assistant
            .nav
            .shown()
            .filter(|_| self.bot || self.schedule_open())
        else {
            return;
        };
        if let Some(d) = self.assistant.nav.stack.last().cloned() {
            match d {
                Detail::File(id) => {
                    if opened {
                        self.open_bot_file(&id, w, cx)
                    }
                }
                Detail::Plan(id) => self.load_bot_plan(&id, w, cx),
                Detail::Edit(item) => {
                    if opened {
                        self.bot_editor(item, w, cx)
                    }
                }
                Detail::Entry(e) => self.load_bot_record(&e, w, cx),
            }
            return;
        }
        self.prepare_find(pane, w, cx);
        match pane {
            Pane::Pulse => {
                for key in ["preview", "plan-preview"] {
                    self.bot_query(key, false, w, cx)
                }
            }
            Pane::Jobs => {
                if opened {
                    self.assistant.overview.limit = 40
                }
                if self.assistant.overview.group.is_empty() {
                    for key in ["following", "decisions"] {
                        self.bot_query(key, false, w, cx)
                    }
                }
            }
            Pane::Files => self.bot_query("files", false, w, cx),
            Pane::Schedules => self.bot_query("plans", false, w, cx),
            Pane::Search => self.bot_query("history", false, w, cx),
            Pane::Memory => self.bot_query("memories", false, w, cx),
            Pane::Settings => self.load_bot_agent(w, cx),
        }
    }
    pub(super) fn bot_query(&mut self, key: &'static str, more: bool, w: &mut Window, cx: &mut Cx) {
        let b = &self.assistant;
        let q = enc(&b.find.text(cx));
        let project = &b.find.project;
        let mut host = None;
        let path = match key {
            "preview" => "bot/files?limit=3".into(),
            "plan-preview" => "schedules?archived=false".into(),
            "plans" => return self.query_schedules(more, w, cx),
            "archived-plans" => format!("schedules?archived=true&q={q}"),
            "files" => {
                let mut path = format!("bot/files?q={q}");
                if !project.is_empty() {
                    host = Some(owner(project));
                    path.push_str(&format!("&project={}", enc(&native_id(project))))
                }
                if !b.find.kind.is_empty() {
                    path.push_str(&format!("&type={}", enc(&b.find.kind)))
                }
                path
            }
            "memories" => {
                host = (!project.is_empty()).then(|| owner(project));
                if project.is_empty() {
                    format!("bot/memory?q={q}&space={}", enc(&self.prefs.space))
                } else {
                    format!("bot/memory?q={q}&project={}", enc(&native_id(project)))
                }
            }
            "history" => format!("workspace/activity?tab=chat&q={q}"),
            "following" | "decisions" => format!("workspace/activity?tab={key}&limit=3"),
            "runs" => {
                if let Some(Detail::Plan(id)) = b.nav.stack.last() {
                    host = Some(owner(id));
                    format!("schedules/{}/runs", enc(&native_id(id)))
                } else {
                    return;
                }
            }
            "versions" => {
                let file = self.data("bot-file");
                host = Some(owner(file.s("id")));
                format!("bot/files?series={}", enc(&native_id(file.s("series"))))
            }
            "operations" => {
                if let Some(Detail::Entry(e)) = b.nav.stack.last() {
                    let id = e.s("flow");
                    host = Some(owner(id));
                    format!("bot/operations?flow={}", enc(&native_id(id)))
                } else {
                    return;
                }
            }
            _ => return,
        };
        self.collect_bot(key, host, path, more, w, cx);
    }
    pub(super) fn bot_panel(&self, p: Pane, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let b = &self.assistant;
        let detail = b.nav.stack.last();
        if !b.nav.side && matches!(detail, Some(Detail::Edit(_))) {
            return self.bot_plan_edit(w, cx);
        }
        let mut scroll = col()
            .id(format!("bot-panel-{p:?}-{}", b.nav.stack.len()))
            .size_full()
            .overflow_y_scroll()
            .px(px(20.))
            .pt(px(if p == Pane::Pulse && detail.is_none() {
                12.
            } else {
                16.
            }))
            .pb(px(24.))
            .text_size(px(13.))
            .line_height(px(20.));
        if !b.nav.side && (detail.is_some() || p == Pane::Memory) {
            let key = if b.nav.stack.len() > 1 {
                "back"
            } else if detail.is_some() {
                title_key(p)
            } else {
                "settings"
            };
            scroll = scroll.child(
                row().mb(px(16.)).flex_none().child(
                    action("parent", cx, Self::previous_bot)
                        .ml(px(-4.))
                        .gap(px(3.))
                        .h(px(25.))
                        .child(icon("chevron-left", 15., c.sub))
                        .child(strong(tr(key), 13., c.sub)),
                ),
            )
        }
        let contents = match detail {
            Some(Detail::File(id)) => self.bot_file_detail(id, w, cx),
            Some(Detail::Plan(id)) => self.bot_plan_detail(id, cx),
            Some(Detail::Edit(_)) => self.bot_plan_edit(w, cx),
            Some(Detail::Entry(e)) => self.bot_record_detail(e, w, cx),
            None => match p {
                Pane::Pulse => self.bot_pulse(w, cx),
                Pane::Jobs => self.bot_jobs(w, cx),
                Pane::Files => self.bot_files(w, cx),
                Pane::Schedules => self.bot_plans(w, cx),
                Pane::Search => self.bot_history(w, cx),
                Pane::Settings => self.bot_preferences(cx),
                Pane::Memory => self.bot_memory(w, cx),
            },
        };
        col()
            .size_full()
            .child(scroll.child(contents.flex_none().w_full()))
    }
    pub(super) fn collection_title(&self, pane: Pane, cx: &Cx) -> Div {
        let c = self.colors;
        row()
            .h(px(if pane == Pane::Schedules { 34. } else { 32. }))
            .gap(px(6.))
            .mb(px(8.))
            .flex_none()
            .child(
                tool("back-overview", "chevron-left", c, cx, Self::previous_bot)
                    .tool_label(tr("back"))
                    .ml(px(-6.))
                    .h(px(32.)),
            )
            .child(strong(tr(title_key(pane)), 17., c.text).font_weight(FontWeight::SEMIBOLD))
            .child(spacer())
            .when(pane == Pane::Schedules, |v| {
                v.child(self.add_bot_plan(cx).size(px(34.)))
            })
    }
    fn add_bot_plan(&self, cx: &Cx) -> Stateful<Div> {
        tool("new-plan", "plus", self.colors, cx, |a, w, cx| {
            a.inspect_bot(Detail::Edit(Value::Null), w, cx)
        })
        .tool_label(tr("botNewSchedule"))
        .size(px(30.))
    }
    pub(super) fn bot_shortcuts(&self, inline: bool, cx: &Cx) -> Div {
        let c = self.colors;
        let mut body = if inline {
            row().gap(px(6.)).flex_wrap()
        } else {
            col().child(
                strong(tr("botShortcuts"), 12., c.sub)
                    .line_height(px(18.))
                    .my(px(4.)),
            )
        };
        for (key, glyph) in [("botTriage", "scan-search"), ("botBrief", "milestone")] {
            body = body.child(
                action(key, cx, move |a, w, cx| {
                    a.focus_bot(w, cx);
                    a.submit_bot(&tr(key), Value::Null, false, false, w, cx)
                })
                .h(px(if inline { 34. } else { 41. }))
                .rounded(px(9.))
                .gap(px(if inline { 8. } else { 10. }))
                .hover(move |s| s.bg(c.selected))
                .when(inline, |v| v.px(px(10.)).border_1().border_color(c.seam))
                .child(icon(glyph, 17., c.sub))
                .child(strong(tr(key), 13., if inline { c.sub } else { c.text }))
                .when(!inline, |v| {
                    v.child(spacer()).child(icon("arrow-up-right", 14., c.sub))
                }),
            )
        }
        body
    }
    fn overview_heading(
        &self,
        pane: Pane,
        glyph: &str,
        key: &'static str,
        more: Option<String>,
        cx: &Cx,
    ) -> Div {
        let c = self.colors;
        row().h(px(42.)).flex_none().child(
            action(key, cx, move |a, w, cx| {
                a.assistant.overview.group.clear();
                a.open_bot_pane(pane, w, cx)
            })
            .aria_label(tr(key))
            .size_full()
            .gap(px(10.))
            .rounded(px(8.))
            .hover(move |s| s.bg(c.selected))
            .child(icon(glyph, 17., c.sub))
            .child(
                strong(tr(key), 14., c.text)
                    .font_weight(FontWeight(590.))
                    .flex_1(),
            )
            .when_some(more, |v, s| {
                v.child(
                    label(s, 12., c.sub)
                        .font_weight(FontWeight(450.))
                        .flex_none(),
                )
            })
            .when(pane == Pane::Schedules, |v| v.child(self.add_bot_plan(cx)))
            .child(icon("chevron-right", 14., c.sub)),
        )
    }
    fn bot_pulse(&self, w: &Window, cx: &Cx) -> Div {
        let b = &self.assistant;
        let c = self.colors;
        let jobs = self.bot_activity("");
        let files = self.results("preview");
        let plans = self.results("plan-preview");
        let free = f32::from(w.viewport_size().height)
            - 60.
            - 66.
            - 8.
            - 36.
            - 126.
            - if b.first() { 132. } else { 0. }
            - if files.is_empty() {
                0.
            } else {
                74. + self.bot_tile_width(true, w) / 1.56
            }
            - if jobs.is_empty() { 0. } else { 25. };
        let (rows, schedules) = fit(free, jobs.len(), plans.len());
        let line = || separator(c).mt(px(12.)).mb(px(10.)).flex_none();
        let more = |key: &str, count: usize, shown: usize| {
            (count > shown
                || b.collections
                    .get(key)
                    .is_some_and(|v| v.has_more() || v.archived_count > 0))
            .then(|| tr("botViewAll"))
        };
        let mut body = col().child(
            self.overview_heading(
                Pane::Jobs,
                "activity",
                "botPulse",
                (jobs.len() > rows)
                    .then(|| tr("botAllJobs").replace("{count}", &jobs.len().to_string())),
                cx,
            ),
        );
        if !jobs.is_empty() {
            body = body
                .child(
                    col().mt(px(2.)).children(
                        jobs.iter()
                            .take(rows)
                            .map(|j| self.bot_job_row(j, true, cx)),
                    ),
                )
                .child(line())
        }
        body = body.child(self.overview_heading(
            Pane::Files,
            "folder",
            "botFiles",
            more("preview", files.len(), 3),
            cx,
        ));
        if !files.is_empty() {
            body = body
                .child(
                    row()
                        .mt(px(2.))
                        .gap(px(10.))
                        .children(files.iter().take(3).map(|f| self.bot_tile(f, true, w, cx))),
                )
                .child(line())
        }
        body = body.child(self.overview_heading(
            Pane::Schedules,
            "clock",
            "botSchedules",
            more("plan-preview", plans.len(), schedules),
            cx,
        ));
        for plan in plans.iter().take(schedules) {
            let id = plan.s("id").to_owned();
            let status = schedules::next_stamp(plan);
            let project = plan.s("project").to_owned();
            let external = matches!(plan.s("owner"), "project" | "topic");
            body = body.child(
                action(format!("preview-{id}"), cx, move |a, w, cx| {
                    if external {
                        a.open_plan_source(&project, &id, 0, w, cx)
                    } else {
                        a.inspect_bot(Detail::Plan(id.clone()), w, cx)
                    }
                })
                .h(px(42.))
                .gap(px(10.))
                .rounded(px(8.))
                .hover(move |s| s.bg(c.selected))
                .child(icon("calendar-clock", 16., c.sub))
                .child(label(plan.s("name").to_owned(), 13., c.text).flex_1())
                .child(label(status, 12., c.sub)),
            )
        }
        if b.first() {
            body = body.child(line()).child(self.bot_shortcuts(false, cx))
        }
        body
    }
}
fn fit(mut space: f32, n: usize, m: usize) -> (usize, usize) {
    let mut jobs = n.min(1);
    let mut plans = m.min(1);
    space -= (jobs * 64 + plans * 42) as f32;
    loop {
        let add = plans < m && space >= 42.;
        if jobs < n && space >= 64. && (!add || jobs * 2 <= plans * 3) {
            jobs += 1;
            space -= 64.
        } else if add {
            plans += 1;
            space -= 42.
        } else {
            break;
        }
    }
    (jobs, plans)
}

struct Activity<'a> {
    job: Option<&'a Value>,
    id: &'a str,
    name: &'a str,
    device: &'a str,
    project: String,
    label: String,
    key: &'a str,
    status: &'a str,
}
impl Cala {
    fn bot_activity<'a>(&'a self, group: &str) -> Vec<Activity<'a>> {
        let feed = &self.assistant.feed;
        let item = |job: &'a Value| {
            let linked = job["tasks"].items();
            let task = if linked.len() == 1 {
                linked[0].s("id")
            } else {
                ""
            };
            let topic = self.board.topic(self.board.task(task).s("topic_id"));
            let project = self
                .board
                .project(first(topic.s("project_id"), job.s("project")));
            Activity {
                job: Some(job),
                id: job.s("id"),
                name: job.s("title"),
                device: first(
                    topic["device"].s("name"),
                    feed.sources
                        .get(&owner(job.s("id")))
                        .filter(|_| feed.sources.len() > 1)
                        .map_or("", |s| s.name.as_str()),
                ),
                project: if project.is_null() {
                    job.s("projectName").into()
                } else {
                    self.project_label(project)
                },
                label: step(job),
                key: "",
                status: job.s("state"),
            }
        };
        if !group.is_empty() {
            let mut items: Vec<_> = feed
                .jobs
                .values()
                .filter(|j| {
                    j.s("anchor") == group
                        && (!j.s("parent").is_empty()
                            || matches!(j.s("state"), "waiting" | "error" | "interrupted"))
                })
                .map(item)
                .collect();
            items.sort_by_key(|v| v.job.unwrap().n("seq"));
            return items;
        }
        let mut all: Vec<_> = feed
            .active()
            .filter(|j| j.s("state") == "waiting")
            .map(item)
            .collect();
        for (id, key) in self.board.activity.pending_tasks() {
            let task = self.board.task(id);
            let topic = self.board.topic(task.s("topic_id"));
            let project = self.board.project(topic.s("project_id"));
            all.push(Activity {
                job: None,
                id,
                name: first(title(topic), title(task)),
                project: self.project_label(project),
                device: topic["device"].s("name"),
                label: tr(key),
                key,
                status: "waiting",
            })
        }
        all.extend(
            feed.active()
                .filter(|j| j.s("state") != "waiting")
                .map(item),
        );
        all
    }
    fn bot_job_row(&self, item: &Activity, preview: bool, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let waiting = item.status == "waiting";
        let tone = if waiting {
            c.attention
        } else if item.status == "running" {
            c.info
        } else {
            c.sub
        };
        let context = !item.project.is_empty() || !item.device.is_empty();
        let mut label_view = col()
            .flex_1()
            .gap(px(4.))
            .child(strong(item.name.to_string(), 13., c.text).line_height(px(18.)));
        if context {
            label_view = label_view.child(
                row()
                    .gap(px(6.))
                    .h(px(16.))
                    .when(!item.project.is_empty(), |v| {
                        v.child(label(item.project.clone(), 12., c.sub))
                    })
                    .when(!item.device.is_empty(), |v| {
                        v.when(!item.project.is_empty(), |v| {
                            v.child(label("·", 12., c.sub))
                        })
                        .child(icon("hard-drive", 13., c.sub))
                        .child(label(item.device.to_owned(), 12., c.sub))
                    }),
            )
        }
        let id = item.id.to_string();
        let symbol = if let Some(j) = item.job {
            job_icon(j, c).into_any_element()
        } else {
            icon(
                if item.key == "pendingApproval" {
                    "shield-question-mark"
                } else {
                    "message-circle-question-mark"
                },
                17.,
                c.attention,
            )
            .into_any_element()
        };
        let job = item.job.map(|j| {
            (
                j.s("result").to_owned(),
                j.s("anchor").to_owned(),
                j.s("state").to_owned(),
            )
        });
        action(format!("job-{id}"), cx, move |a, w, cx| {
            if let Some((result, anchor, status)) = &job {
                if !matches!(status.as_str(), "running" | "stopping" | "stopped")
                    && !result.is_empty()
                {
                    a.bot_locate(result, w, cx)
                } else {
                    a.open_bot_job(&id, anchor, w, cx);
                }
            } else {
                a.reveal_bot_task(&id, w, cx)
            }
        })
        .h(px(if context || !preview { 64. } else { 52. }))
        .flex_none()
        .gap(px(10.))
        .rounded(px(9.))
        .hover(move |s| s.bg(c.selected))
        .child(row().w(px(18.)).justify_center().child(symbol))
        .child(label_view)
        .child(
            row()
                .max_w(relative(0.48))
                .when(waiting, |v| {
                    v.rounded_full().px(px(8.)).py(px(4.)).bg(if c.dark {
                        c.attention.opacity(0.12)
                    } else {
                        rgb(0xfff5ea).into()
                    })
                })
                .child(
                    label(item.label.clone(), 12., tone)
                        .line_height(px(16.))
                        .when(waiting, |v| v.font_weight(FontWeight(550.))),
                ),
        )
        .child(icon("chevron-right", 14., c.sub).ml(px(-4.)))
    }
    fn bot_jobs(&self, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let b = &self.assistant;
        let term = b.find.text(cx).to_lowercase();
        let k = &b.find.kind;
        let limit = b.overview.limit.max(40);
        let jobs = self.bot_activity(&b.overview.group);
        let choices: Vec<(String, String)> = [
            ("", "all"),
            ("running", "botRunning"),
            ("waiting", "boardNeedsYou"),
            ("stopping", "botStopping"),
            ("idle", "botDone"),
            ("error", "botFailed"),
            ("stopped", "botStopped"),
            ("interrupted", "botInterrupted"),
        ]
        .into_iter()
        .filter(|(id, _)| id.is_empty() || *id == k || jobs.iter().any(|j| j.status == *id))
        .map(|(id, key)| (id.to_string(), tr(key)))
        .collect();
        let mut body = col()
            .child(self.collection_title(Pane::Jobs, cx))
            .child(self.bot_search_box(w, cx))
            .child(
                row()
                    .mt(px(8.))
                    .pb(px(8.))
                    .mb(px(8.))
                    .border_b_1()
                    .border_color(c.line)
                    .child(self.bot_choice(Filter::State, choices, k, cx)),
            );
        let mut n = 0;
        for j in jobs.iter().filter(|j| k.is_empty() || *k == j.status) {
            if !term.is_empty()
                && ![
                    j.name,
                    &j.project,
                    j.device,
                    &j.label,
                    title(self.board.task(j.id)),
                ]
                .iter()
                .any(|s| s.to_lowercase().contains(&term))
            {
                continue;
            }
            if n == limit {
                body = body.child(button(
                    "more-jobs",
                    tr("botMore"),
                    false,
                    c,
                    cx,
                    move |a, _, _| a.assistant.overview.limit = limit + 40,
                ));
                break;
            }
            body = body.child(self.bot_job_row(j, false, cx));
            n += 1;
        }
        if n == 0 {
            body = body.child(
                label(tr("botEmpty"), 13., c.sub)
                    .py(px(34.))
                    .line_height(px(20.))
                    .text_center(),
            )
        }
        if b.overview.group.is_empty() && term.is_empty() && k.is_empty() {
            for key in ["following", "decisions"] {
                if let Some(section) = self.recent_bot_entries(key, cx) {
                    body = body.child(section);
                }
            }
        }
        body
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn short_overview_keeps_each_section() {
        assert_eq!(fit(50., 20, 20), (1, 1));
        assert_eq!(fit(276., 18, 25), (3, 2));
        assert_eq!(fit(244., 0, 16), (0, 5))
    }
}
