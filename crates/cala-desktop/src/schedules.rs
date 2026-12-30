//! Session and Topic popovers share the Bot inspector, including its search,
//! host cursors and navigation stack. Restore a docked Bot on dismissal.
use super::*;
use gpui_base::FocusTrapElement;

pub(super) struct Scope {
    pub id: String,
    pub topic: bool,
    pub project: bool,
    anchor: Bounds<Pixels>,
    focus: Option<WeakFocusHandle>,
    nav: Navigation,
    find: collections::Find,
    schedules: Box<Schedules>,
    error: String,
    pub groups: HashMap<String, bool>,
}
impl Scope {
    fn suspend(
        bot: &mut Assistant,
        id: String,
        topic: bool,
        anchor: Bounds<Pixels>,
        focus: Option<WeakFocusHandle>,
    ) -> Self {
        Self {
            id,
            topic,
            project: false,
            anchor,
            focus,
            nav: std::mem::take(&mut bot.nav),
            find: std::mem::take(&mut bot.find),
            schedules: Box::new(std::mem::take(&mut bot.schedules)),
            error: std::mem::take(&mut bot.error),
            groups: Default::default(),
        }
    }

    fn restore(self, bot: &mut Assistant) -> Option<String> {
        bot.nav = self.nav;
        bot.find = self.find;
        bot.error = self.error;
        bot.schedules = *self.schedules;
        // Opening the popover released the file preview. The schedule editor
        // itself is still live and must not be reconstructed from its plan.
        match bot.nav.stack.last() {
            Some(Detail::File(id)) => Some(id.clone()),
            _ => None,
        }
    }
}
impl Cala {
    pub(crate) fn edit_project_plan(&mut self, item: Value, w: &mut Window, cx: &mut Cx) {
        let bot = &mut self.assistant;
        if bot.schedules.pending {
            return;
        }
        let mut scope = Scope::suspend(
            bot,
            self.prefs.project.clone(),
            false,
            Bounds::default(),
            w.focused(cx).map(|f| f.downgrade()),
        );
        scope.project = true;
        bot.schedules.generation = scope.schedules.generation + 1;
        bot.schedules.scope = Some(scope);
        bot.nav.pane = Pane::Schedules;
        self.inspect_bot(Detail::Edit(item), w, cx);
    }
    pub(crate) fn open_schedule_turn(
        &mut self,
        task: &str,
        topic: &str,
        start: i64,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        self.reveal_schedule(
            ScheduleTarget {
                space: self.prefs.space.clone(),
                task: task.to_owned(),
                topic: topic.to_owned(),
                start,
            },
            w,
            cx,
        );
    }
    pub(crate) fn scheduled_turn(task: &Value) -> bool {
        !task["session"].s("active_schedule").is_empty()
    }

    pub(crate) fn show_scope(&mut self, id: String, topic: bool, w: &mut Window, cx: &mut Cx) {
        let bot = &mut self.assistant;
        if bot.schedules.pending {
            return;
        }
        let scope = Scope::suspend(
            bot,
            id,
            topic,
            self.popup.trigger,
            w.focused(cx).map(|f| f.downgrade()),
        );
        bot.schedules.generation = scope.schedules.generation + 1;
        bot.nav.side = scope.nav.side;
        bot.schedules.scope = Some(scope);
        self.panel_focus.focus(w, cx);
        self.open_bot_pane(Pane::Schedules, w, cx);
    }
    pub(crate) fn schedule_button(
        &self,
        id: &str,
        topic: bool,
        count: i64,
        cx: &Cx,
    ) -> Stateful<Div> {
        let active = self
            .assistant
            .schedules
            .scope
            .as_ref()
            .is_some_and(|s| s.topic == topic && s.id == id);
        let id = id.to_owned();
        let c = self.colors;
        trigger(format!("calendar-{topic}-{id}"), cx, move |a, w, cx| {
            a.show_scope(id.clone(), topic, w, cx);
        })
        .tool_label(tr("botSchedules"))
        .when(active, |v| v.bg(c.text.opacity(0.08)))
        .h(px(if topic { 24. } else { 28. }))
        .px(px(6.))
        .gap(px(4.))
        .rounded(px(7.))
        .hover(move |s| s.bg(c.selected))
        .child(icon("calendar-clock", if topic { 14. } else { 16. }, c.sub))
        .when(count > 0, |v| {
            v.child(label(count.to_string(), ty::CONTROL_ACTION, c.sub))
        })
    }

    pub(crate) fn schedule_open(&self) -> bool {
        self.assistant.schedules.scope.is_some()
    }

    pub(crate) fn schedule_composing(&self, w: &Window, cx: &App) -> bool {
        let composing = |input: &Entity<InputState>| {
            input.focus_handle(cx).is_focused(w) && input.read(cx).is_composing()
        };
        self.assistant.find.query.as_ref().is_some_and(composing)
            || self.assistant.schedules.editing.as_ref().is_some_and(|e| {
                [&e.name, &e.time, &e.minutes, &e.cron, &e.at]
                    .into_iter()
                    .any(composing)
                    || (e.prompt.focus_handle(cx).is_focused(w) && e.prompt.read(cx).is_composing())
            })
    }

    pub(crate) fn schedule_back(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.assistant.schedules.pending {
            return;
        }
        if self
            .assistant
            .schedules
            .scope
            .as_ref()
            .is_some_and(|s| s.project)
        {
            self.close_schedules(w, cx);
            return;
        }
        if self.assistant.schedules.removing {
            self.assistant.schedules.removing = false;
        } else if self.assistant.nav.stack.is_empty() {
            self.close_schedules(w, cx);
        } else {
            self.assistant.error.clear();
            self.previous_bot(w, cx);
        }
        cx.notify()
    }
    pub(crate) fn close_schedules(&mut self, w: &mut Window, cx: &mut Cx) {
        let bot = &mut self.assistant;
        let Some(mut scope) = bot.schedules.scope.take() else {
            return;
        };
        let focus = scope.focus.take();
        let file = scope.restore(bot);
        if let Some(f) = focus.and_then(|f| f.upgrade()) {
            f.focus(w, cx)
        }
        if self.bot {
            if let Some(id) = file {
                self.open_bot_file(&id, w, cx)
            } else {
                self.refresh_bot_panel(false, w, cx)
            }
        }
        cx.notify();
    }

    pub(crate) fn schedule_layer(&self, w: &Window, cx: &Cx) -> Option<Stateful<Div>> {
        let scope = self.assistant.schedules.scope.as_ref()?;
        let c = self.colors;
        let page = match self.assistant.nav.stack.last() {
            Some(Detail::Plan(id)) => col()
                .id("schedule-detail")
                .overflow_y_scroll()
                .p(px(16.))
                .gap(px(8.))
                .child(
                    row().flex_none().child(
                        action("schedule-parent", cx, Self::schedule_back)
                            .h(px(28.))
                            .gap(px(4.))
                            .child(icon("chevron-left", 15., c.sub))
                            .child(label(tr("back"), ty::ACTION, c.sub)),
                    ),
                )
                .child(self.bot_plan_detail(id, cx).flex_none().w_full())
                .into_any_element(),
            Some(Detail::Edit(_)) => self.bot_plan_edit(w, cx).into_any_element(),
            _ => self.bot_plans(w, cx).into_any_element(),
        };
        let panel = col()
            .w(px(if scope.project { 550. } else { 388. }).min(w.viewport_size().width - px(24.)))
            .max_h(w.viewport_size().height * 0.76)
            .rounded(px(16.))
            .shadow_lg()
            .border_1()
            .border_color(c.seam)
            .bg(c.card)
            .overflow_hidden()
            // GPUI's input Escape action unmarks the composition, then propagates
            // to key-down. Preserve ownership for this event without blocking IME.
            .capture_action(cx.listener(|a, _: &gpui_base::input::Escape, w, cx| {
                if a.schedule_composing(w, cx) {
                    w.prevent_default();
                }
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when(!self.assistant.error.is_empty(), |v| {
                v.child(label(self.assistant.error.clone(), ty::BODY, c.red).p(px(12.)))
            })
            .child(page)
            .focus_trap("schedule-popup", &self.panel_focus);
        let panel = if scope.project {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(black().opacity(0.2))
                .child(panel)
                .into_any_element()
        } else {
            anchored()
                .attach(scope.anchor, Anchor::BottomRight)
                .anchor(Anchor::TopRight)
                .offset(point(px(0.), px(8.)))
                .snap_to_window_with_margin(px(12.))
                .child(panel)
                .into_any_element()
        };
        Some(
            div()
                .id("schedule-shade")
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|a, _, w, cx| {
                        if !a.assistant.schedules.pending {
                            a.close_schedules(w, cx)
                        }
                        cx.stop_propagation()
                    }),
                )
                .child(panel),
        )
    }

    pub(in crate::bot) fn query_schedules(&mut self, more: bool, w: &mut Window, cx: &mut Cx) {
        let q = enc(&self.assistant.find.text(cx));
        if !more && !self.schedule_open() && (self.assistant.schedules.archived || !q.is_empty()) {
            self.collect_bot(
                "archived-plans",
                None,
                format!("schedules?archived=true&q={q}"),
                false,
                w,
                cx,
            );
        }
        let mut route = format!("schedules?archived=false&q={q}");
        let host = self.assistant.schedules.scope.as_ref().map(|scope| {
            let field = if scope.topic {
                "topic"
            } else {
                "include_targets=true&task"
            };
            route.push_str(&format!("&{field}={}", enc(&native_id(&scope.id))));
            owner(&scope.id)
        });
        self.collect_bot("plans", host, route, more, w, cx)
    }

    pub(in crate::bot) fn arm_schedule_clock(&mut self, w: &mut Window, cx: &mut Cx) {
        let now = Timestamp::now().as_millisecond();
        let plans = if let Some(Detail::Plan(_)) = self.assistant.nav.stack.last() {
            std::slice::from_ref(self.data("bot-plan"))
        } else {
            self.results("plans")
        };
        let delay = plans
            .iter()
            .filter(|v| !v.yes("archived"))
            .filter_map(|v| {
                if v.yes("busy") || v.yes("deferred") || v.yes("enabled") && v.yes("blocked") {
                    Some(5000)
                } else if v.yes("enabled") {
                    Some((v.n("next") - now + 100).clamp(1000, i32::MAX as i64))
                } else {
                    None
                }
            })
            .min();
        let s = &mut self.assistant.schedules;
        s.clock = None;
        let Some(delay) = delay else { return };
        s.clock = Some(cx.spawn_in(w, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(delay as u64))
                .await;
            let _ = this.update_in(cx, |a, w, cx| {
                if matches!(a.assistant.nav.stack.last(), Some(Detail::Plan(_)))
                    || (a.assistant.nav.stack.is_empty()
                        && a.assistant.nav.shown() == Some(Pane::Schedules))
                {
                    a.refresh_bot_panel(false, w, cx)
                }
            });
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;

    #[test]
    fn closing_schedules_reopens_the_docked_file_but_preserves_an_editor() {
        let mut bot = Assistant::default();
        bot.nav.side = true;
        bot.nav.auxiliary = true;
        bot.nav.pane = Pane::Files;
        bot.nav.stack.push(Detail::File("version-2".into()));
        let scope = Scope::suspend(&mut bot, "topic".into(), true, Bounds::default(), None);
        bot.nav.pane = Pane::Schedules;
        assert_eq!(scope.restore(&mut bot).as_deref(), Some("version-2"));
        assert_eq!(bot.nav.shown(), Some(Pane::Files));

        bot.nav.pane = Pane::Schedules;
        bot.nav.stack = vec![Detail::Edit(json!({"id":"plan"}))];
        bot.schedules.preview_error = "invalid cron".into();
        let scope = Scope::suspend(&mut bot, "task".into(), false, Bounds::default(), None);
        assert!(bot.schedules.preview_error.is_empty());
        assert!(scope.restore(&mut bot).is_none());
        assert_eq!(bot.schedules.preview_error, "invalid cron");
    }
}
