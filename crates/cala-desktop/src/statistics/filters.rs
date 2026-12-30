use super::*;
pub(super) struct Range {
    draft: Period,
    end_month: Date,
    focus: Date,
    pending: bool,
    keys: bool,
}
impl Range {
    fn new(draft: Period) -> Self {
        Self {
            draft,
            end_month: draft.to.with_day(1).unwrap(),
            focus: draft.to,
            pending: false,
            keys: false,
        }
    }
    fn valid(&self, date: Date) -> bool {
        date <= today() && (!self.pending || (date - self.draft.from).num_days().abs() <= 365)
    }
    fn pick(&mut self, at: Date) {
        if !self.valid(at) {
            return;
        }
        let start = if self.pending { self.draft.from } else { at };
        self.draft = Period {
            preset: 6,
            from: start.min(at),
            to: start.max(at),
        };
        self.pending = !self.pending;
        self.focus = at;
    }
    fn can_shift(&self, next: bool) -> bool {
        if next {
            self.valid(self.end_month + Months::new(1))
        } else {
            let Some(prev) = self.end_month.checked_sub_months(Months::new(1)) else {
                return false;
            };
            prev.pred_opt().is_some_and(|d| self.valid(d))
        }
    }
    fn shift(&mut self, next: bool) {
        if !self.can_shift(next) {
            return;
        }
        self.end_month = if next {
            self.end_month + Months::new(1)
        } else {
            self.end_month - Months::new(1)
        };
        self.focus = if self.pending {
            self.end_month.max(self.draft.from - Days::new(365))
        } else {
            self.end_month
        }
    }
    fn navigate(&mut self, n: i64) {
        let Some(day) = self.focus.checked_add_signed(chrono::Duration::days(n)) else {
            return;
        };
        if !self.valid(day) {
            return;
        }
        if day < self.end_month - Months::new(1) {
            self.shift(false)
        } else if day >= self.end_month + Months::new(1) {
            self.shift(true)
        }
        self.focus = day;
        self.keys = true
    }
}
type Project = (String, String, String);
fn device(p: &Value) -> String {
    let fallback = owner(p.s("id"));
    first(p.s("deviceName"), &fallback).to_owned()
}
impl Cala {
    fn project_choices(&self, cx: &Cx) -> Vec<Project> {
        let search = self
            .stats
            .search
            .as_ref()
            .map(|s| s.read(cx).value().trim().to_lowercase())
            .unwrap_or_default();
        let mut items = vec![(String::new(), tr("allProjects"), String::new())];
        for p in self.board.data["projects"].items() {
            items.push((
                p.s("id").into(),
                if p.s("id") == self.space().s("inspiration_id") {
                    tr("inspiration")
                } else {
                    p.s("name").into()
                },
                device(p),
            ))
        }
        if !items.iter().any(|(id, _, _)| id == &self.stats.project) {
            items.push((
                self.stats.project.clone(),
                self.stats.name.clone(),
                owner(&self.stats.project),
            ))
        }
        if !search.is_empty() {
            items
                .retain(|(_, name, host)| format!("{name} {host}").to_lowercase().contains(&search))
        }
        items
    }
    fn stat_project(&mut self, project: String, name: String, w: &mut Window, cx: &mut Cx) {
        self.dismiss(w, cx);
        self.stats.search = None;
        if self.stats.project != project {
            self.stats.name = if project.is_empty() {
                String::new()
            } else {
                name
            };
            self.stats.project = project;
            self.stats.report = Default::default();
            self.reload_stats(w, cx)
        }
    }
    fn stat_range(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(draft) = self.stats.draft.take() else {
            return;
        };
        self.dismiss(w, cx);
        let period = draft.draft;
        self.stats.selected = period.days() - 1;
        self.stats.cursor = None;
        if self.stats.period != period {
            self.stats.period = period;
            self.stats.report = Default::default();
            self.reload_stats(w, cx)
        }
    }
    pub(crate) fn stat_key(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Cx) -> bool {
        if self.page != Page::Stats || self.bot_has_focus(w, cx) || self.chat.is_some() {
            return false;
        }
        let key = k.key.as_str();
        if k.modifiers.platform || k.modifiers.alt || k.modifiers.control {
            return false;
        }
        if self.panel == Some(Panel::StatProjects) {
            if self
                .stats
                .search
                .as_ref()
                .is_some_and(|field| field.read(cx).is_composing())
            {
                return false;
            }
            let mut rows = self.project_choices(cx);
            if rows.is_empty() {
                return false;
            }
            let pos = self.stats.option;
            match key {
                "down" | "up" => {
                    let index = if key == "down" {
                        pos.map_or(0, |i| (i + 1).min(rows.len() - 1))
                    } else {
                        pos.unwrap_or_default().saturating_sub(1)
                    };
                    self.stats.option = Some(index);
                    self.stats.choices.scroll_to_item(index);
                }
                "enter" if pos.is_some() || rows.len() == 1 => {
                    let i = pos.unwrap_or(0).min(rows.len() - 1);
                    let (id, name, _) = rows.swap_remove(i);
                    self.stat_project(id, name, w, cx)
                }
                _ => return false,
            }
            return true;
        }
        if self.panel == Some(Panel::StatRange)
            && let Some(d) = self.stats.draft.as_mut()
        {
            match key {
                "left" => d.navigate(-1),
                "right" => d.navigate(1),
                "up" => d.navigate(-7),
                "down" => d.navigate(7),
                "pageup" => d.shift(false),
                "pagedown" => d.shift(true),
                "space" => d.pick(d.focus),
                "enter" if d.keys => {
                    d.pick(d.focus);
                    if !d.pending {
                        d.keys = false
                    }
                }
                "enter" => self.stat_range(w, cx),
                _ => return false,
            }
            return true;
        }
        if self.panel.is_some() {
            return false;
        }
        self.stat_day_key(key)
    }
    fn open_stat_projects(&mut self, w: &mut Window, cx: &mut Cx) {
        self.show(Panel::StatProjects, w, cx);
        let field = cx.new(|cx| InputState::new(w, cx).placeholder(tr("projectDeviceSearch")));
        field.update(cx, |f, cx| f.focus(w, cx));
        cx.subscribe(&field, |a, _, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change) {
                a.stats.option = None;
                a.stats.choices.set_offset(Point::default());
                cx.notify()
            }
        })
        .detach();
        self.stats.choices = ScrollHandle::new();
        self.stats.search = Some(field);
        self.stats.option = None
    }
    pub(super) fn stat_filters(&self, cx: &Cx) -> Div {
        let c = self.colors;
        let s = &self.stats;
        let mut name = if s.project.is_empty() {
            tr("allProjects")
        } else {
            s.name.clone()
        };
        if !s.project.is_empty()
            && self.board.data["projects"]
                .items()
                .iter()
                .filter(|r| r.s("name") == name)
                .count()
                > 1
        {
            let host = device(self.board.project(&s.project));
            if !host.is_empty() {
                name += &format!(" · {host}")
            }
        }
        let label_range = if s.period.preset == 6 {
            s.period.full(self.prefs.locale.starts_with("zh"))
        } else {
            tr(PRESETS[s.period.preset])
        };
        let mut row = row()
            .border_t_1()
            .border_color(c.seam)
            .gap(px(10.))
            .h(px(49.))
            .pt(px(12.));
        for (is_date, name) in [(false, name), (true, label_range)] {
            let open = self.panel
                == Some(if is_date {
                    Panel::StatRange
                } else {
                    Panel::StatProjects
                });
            let ink = if open { c.accent } else { c.text };
            let icon_name = if is_date {
                "calendar-days"
            } else if s.project.is_empty() {
                "layout-grid"
            } else {
                "folder"
            };
            row = row.child(
                trigger(
                    if is_date { "period" } else { "projects" },
                    cx,
                    move |a, w, cx| {
                        if is_date {
                            a.stats.draft = Some(Range::new(a.stats.period));
                            a.show(Panel::StatRange, w, cx)
                        } else {
                            a.open_stat_projects(w, cx)
                        }
                    },
                )
                .h(px(36.))
                .max_w(relative(0.45))
                .rounded(px(10.))
                .px(px(12.))
                .border_1()
                .gap(px(8.))
                .border_color(if open { c.accent } else { c.seam })
                .bg(if open { c.selected } else { c.card })
                .hover(move |s| s.bg(c.weak))
                .child(icon(icon_name, 16., ink))
                .child(label(name, ty::BODY, ink).when(open, |v| v.font_weight(ty::ACTION_WEIGHT)))
                .child(icon("chevron-down", 14., ink)),
            )
        }
        row
    }
    fn stat_options(&self, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let s = &self.stats;
        let mut rows = col()
            .id("projects")
            .max_h(px(340.))
            .track_scroll(&s.choices)
            .overflow_y_scroll();
        let choices = self.project_choices(cx);
        if choices.is_empty() {
            rows = rows.child(label(tr("noMatchingProjects"), ty::BODY, c.sub).p(px(12.)))
        }
        for (i, (id, name, host)) in choices.into_iter().enumerate() {
            let selected = id == s.project;
            let mark = if id.is_empty() {
                "layout-grid"
            } else {
                "folder"
            };
            let title = name.clone();
            rows = rows.child(
                action(("project", i), cx, move |a, w, cx| {
                    a.stat_project(id.clone(), title.clone(), w, cx)
                })
                .h(px(if host.is_empty() { 44. } else { 52. }))
                .flex_none()
                .px(px(12.))
                .gap(px(8.))
                .rounded(px(10.))
                .when(s.option == Some(i), |v| v.bg(c.selected))
                .hover(move |s| s.bg(c.selected))
                .child(icon(mark, 16., c.text))
                .child(
                    col()
                        .flex_1()
                        .gap(px(4.))
                        .child(label(name, ty::BODY, c.text))
                        .when(!host.is_empty(), |v| {
                            v.child(label(host, ty::INLINE_META, c.sub))
                        }),
                )
                .when(selected, |v| v.child(icon("check", 16., c.accent))),
            )
        }
        popup("stat-project", 362., c)
            .max_w(px(362.))
            .p(px(16.))
            .gap(px(10.))
            .rounded(px(16.))
            .border_color(c.seam)
            .child(
                row()
                    .h(px(36.))
                    .border_1()
                    .border_color(c.accent)
                    .rounded(px(10.))
                    .px(px(12.))
                    .gap(px(8.))
                    .bg(c.panel)
                    .child(icon("search", 16., c.sub))
                    .when_some(s.search.as_ref(), |v, field| {
                        v.child(
                            Input::new(field)
                                .flex_1()
                                .appearance(false)
                                .bordered(false)
                                .text_size(ty::BODY.size()),
                        )
                    }),
            )
            .child(rows)
    }
}

impl Cala {
    fn stat_month(&self, d: &Range, second: bool, width: f32, cx: &Cx) -> Div {
        let c = self.colors;
        let zh = self.prefs.locale.starts_with("zh");
        let month = if second {
            d.end_month
        } else {
            d.end_month - Months::new(1)
        };
        let skip = month.weekday().num_days_from_monday() as usize;
        let days = ((month + Months::new(1)) - month).num_days() as usize;
        let can_shift = d.can_shift(second);
        let mut top = row().h(ty::MONTH_TITLE.leading()).child(
            label(
                month
                    .format(if zh { "%Y年%-m月" } else { "%B %Y" })
                    .to_string(),
                ty::MONTH_TITLE,
                c.text,
            )
            .flex_1()
            .text_center(),
        );
        top = top.relative().child(
            tool(
                if second { "next-month" } else { "prev-month" },
                if second {
                    "chevron-right"
                } else {
                    "chevron-left"
                },
                c,
                cx,
                move |a, _, _| {
                    if let Some(d) = &mut a.stats.draft {
                        d.shift(second)
                    }
                },
            )
            .tool_label(tr(if second { "nextMonth" } else { "previousMonth" }))
            .absolute()
            .size(px(32.))
            .when(second, |v| v.right_0())
            .when(!second, |v| v.left_0())
            .when(!can_shift, |v| {
                v.tab_stop(false).opacity(0.32).cursor_default()
            }),
        );
        let mut grid = col().w(px(width)).gap(px(2.)).child(top).child(
            row()
                .h(ty::MONTH_WEEKDAY.leading())
                .children((0..7).map(|i| {
                    label(calendar::weekday(i, zh, true), ty::MONTH_WEEKDAY, c.sub)
                        .text_center()
                        .flex_1()
                })),
        );
        let now = today();
        for week in 0..(skip + days).div_ceil(7) {
            let mut line = row().h(px(31.));
            for col in 0..7 {
                let cell = week * 7 + col;
                if !(skip..skip + days).contains(&cell) {
                    line = line.child(spacer());
                    continue;
                }
                let date = month + Days::new((cell - skip) as u64);
                let in_range = date >= d.draft.from && date <= d.draft.to;
                let edge = date == d.draft.from || date == d.draft.to;
                let enabled =
                    date <= now && (!d.pending || (date - d.draft.from).num_days().abs() <= 365);
                line = line.child(
                    action(
                        ("date", date.num_days_from_ce() as usize),
                        cx,
                        move |a, _, _| {
                            if let Some(d) = &mut a.stats.draft {
                                d.pick(date);
                                d.keys = false
                            }
                        },
                    )
                    .h_full()
                    .flex_1()
                    .justify_center()
                    .when(!in_range, |v| {
                        v.rounded(px(7.)).hover(move |s| s.bg(c.selected))
                    })
                    .when(in_range, |v| v.bg(c.accent.opacity(0.12)))
                    .when(edge, |v| v.bg(c.accent).rounded(px(8.)))
                    .when(!enabled, |v| {
                        v.tab_stop(false).cursor_default().opacity(0.32)
                    })
                    .when(d.keys && d.focus == date, |v| {
                        v.border_1().border_color(c.text).rounded(px(7.))
                    })
                    .child(label(
                        date.day().to_string(),
                        ty::CAPTION,
                        if edge { c.ink } else { c.text },
                    )),
                )
            }
            grid = grid.child(line);
        }
        grid
    }
    pub(crate) fn stat_picker(&self, w: &Window, cx: &Cx) -> Stateful<Div> {
        if self.panel == Some(Panel::StatProjects) {
            return self.stat_options(cx);
        }
        let c = self.colors;
        let width = ((f32::from(w.viewport_size().width) - 215.) / 2.).clamp(163., 252.);
        let width_all = 191. + 2. * width;
        let mut panel = popup("stat-period", width_all, c)
            .max_w(px(width_all))
            .gap(px(16.))
            .p(px(16.))
            .rounded(px(16.))
            .border_color(c.seam)
            .max_h(w.viewport_size().height - px(60.))
            .overflow_y_scroll();
        if let Some(d) = &self.stats.draft {
            let mut presets = col()
                .pr(px(14.))
                .gap(px(2.))
                .border_r_1()
                .border_color(c.seam);
            for (i, key) in PRESETS.iter().enumerate() {
                let active = i == d.draft.preset;
                let tint = if active { c.info } else { c.text };
                presets = presets.child(
                    action(("preset", i), cx, move |a, _, _| {
                        if let Some(d) = a.stats.draft.as_mut() {
                            if i == 6 {
                                d.draft.preset = 6;
                                d.pending = false;
                                d.keys = true
                            } else {
                                *d = Range::new(Period::new(i, today()))
                            }
                        }
                    })
                    .min_w(px(110.))
                    .h(px(36.))
                    .gap(px(8.))
                    .rounded(px(10.))
                    .px(px(12.))
                    .when(active, |v| v.bg(c.selected))
                    .hover(move |s| s.bg(c.selected))
                    .child(
                        label(tr(key), ty::BODY, tint)
                            .when(active, |v| v.font_weight(ty::ACTION_WEIGHT)),
                    )
                    .child(spacer())
                    .when(active, |v| v.child(icon("check", 14., c.info))),
                )
            }
            let mut value = d.draft.full(self.prefs.locale.starts_with("zh"));
            if d.pending {
                value += " – …"
            }
            panel = panel
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .gap(px(16.))
                        .child(presets)
                        .child(self.stat_month(d, false, width, cx))
                        .child(self.stat_month(d, true, width, cx)),
                )
                .child(
                    row()
                        .gap(px(8.))
                        .flex_none()
                        .border_t_1()
                        .border_color(c.seam)
                        .pt(px(12.))
                        .child(label(value, ty::CAPTION, c.text).flex_1())
                        .child(
                            action("cancel-range", cx, Self::dismiss)
                                .rounded(px(8.))
                                .h(px(38.))
                                .px(px(16.))
                                .hover(move |s| s.bg(c.selected))
                                .child(label(tr("cancelEdit"), ty::CAPTION, c.sub)),
                        )
                        .child(
                            button(
                                "apply-range",
                                tr("applyRange"),
                                true,
                                c.neutral_action(),
                                cx,
                                Self::stat_range,
                            )
                            .w(px(60.))
                            .h(px(38.)),
                        ),
                )
        }
        panel
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn reversed_selection_and_limit() {
        let end = today() - Days::new(30);
        let mut range = Range::new(Period::new(0, end));
        range.pick(end);
        range.pick(end - Days::new(366));
        assert!(range.pending);
        range.pick(end - Days::new(365));
        assert_eq!(range.draft.days(), 366);
        assert_eq!(range.draft.to, end);
        assert!(!range.valid(today() + Days::new(1)));
    }
}
