use super::*;
use gpui_base::Scrollbar;
use gpui_base::{Easing, Transition, TransitionState, animation::cubic_bezier};
use gpui_component::scroll::ScrollbarAxis;
use std::{cell::Cell, rc::Rc};
mod heading;
mod preview;
mod roster;
pub(crate) use preview::Attention;
use preview::Preview;
pub(crate) use roster::RosterMotion;

// Only visible rows keep a clock. A newly mounted card starts at its saved
// position. Reversals pick up at the last interpolated value.
#[derive(Default)]
struct Disclosure {
    block: TransitionState<f32>,
    fade: TransitionState<f32>,
    arrow: TransitionState<f32>,
    measured: Cell<Pixels>,
    unread: TransitionState<f32>,
    title_click: Cell<Option<(bool, gpui::Task<()>)>>,
}
impl Disclosure {
    fn sample(&self, collapsed: bool, w: &mut Window, cx: &mut App) -> (f32, f32, f32) {
        let target = if collapsed { 0. } else { 1. };
        let timing = |open, close| {
            Transition::new(Duration::from_millis(if collapsed { close } else { open }))
        };
        let fraction = self
            .block
            .sample(
                target,
                timing(270, 210).ease(cubic_bezier(0.22, 1., 0.36, 1.)),
                w,
                cx,
            )
            .value;
        let opacity = self
            .fade
            .sample(target, timing(180, 130).easing(Easing::Ease), w, cx)
            .value;
        let turn = self
            .arrow
            .sample(
                target,
                timing(240, 240).ease(cubic_bezier(0.22, 1.14, 0.36, 1.)),
                w,
                cx,
            )
            .value;
        (fraction, opacity, turn)
    }
}

#[derive(PartialEq)]
pub(super) enum TaskLabel {
    Direct,
    Title,
    Child,
    Adopted,
}

pub(crate) fn task_summary(t: &Value) -> String {
    Preview::new(t, None).map(|p| p.plain()).unwrap_or_default()
}
pub(crate) fn request_title(q: &Value) -> String {
    let i = &q["interaction"];
    let d = &i["detail"];
    first(
        i["questions"][0].s("text"),
        first(
            d.s("reason"),
            first(
                d.s("command"),
                first(d["toolCall"].s("title"), &tr("pendingApproval")),
            ),
        ),
    )
    .to_owned()
}
pub(crate) fn task_style(t: &Value, c: Colors) -> (&'static str, String, Hsla) {
    match status(t) {
        "completed" => ("circle-check", tr("boardDone"), c.done),
        "running" | "starting" => ("circle-dashed", tr("boardWorking"), c.work),
        "failed" => ("circle-alert", tr("taskFailed"), c.red),
        "interrupted" => ("circle-pause", tr("botInterrupted"), c.attention),
        "queued" => ("circle", tr("spaceQueued"), c.sub),
        _ => ("diamond", tr("boardNeedsYou"), c.attention),
    }
}
pub(crate) fn config(t: &Value) -> &Value {
    let session = &t["session"];
    if session["effective_config"].is_object() {
        &session["effective_config"]
    } else {
        session
    }
}

pub(crate) fn effort_label(cfg: &Value) -> String {
    let mut label = String::new();
    if !cfg.s("reasoning_effort").is_empty() {
        label = forms::effort(cfg.s("reasoning_effort"));
    }
    let tier = cfg.s("service_tier");
    if !matches!(tier, "" | "default") {
        if !label.is_empty() {
            label.push(' ')
        }
        label.push_str(&speed_label(tier));
    }
    label
}

pub(crate) fn model_effort(t: &Value) -> String {
    config_model_effort(config(t))
}
fn config_model_effort(cfg: &Value) -> String {
    let effort = effort_label(cfg);
    match cfg.s("model") {
        "" | "default" => effort,
        model if effort.is_empty() => model.into(),
        model => format!("{model} {effort}"),
    }
}

fn race_letter(index: usize, color: Hsla) -> Div {
    label(race::letter(index), ty::LETTER_BADGE, color)
        .text_center()
        .size(px(20.))
        .rounded(px(6.))
}

// The lane includes the 10 px inset at either edge of the card.
fn compact_lane(width: f32) -> bool {
    width - 20. <= 280.
}

fn agent_chip(t: &Value, c: Colors, max_width: f32, icon_only: bool, style: ty::Style) -> Div {
    let cfg = config(t);
    let agent = first(cfg.s("agent"), t["session"].s("agent"));
    let mark = agent_mark(agent, 14., Colors { text: c.sub, ..c });
    if icon_only {
        return row().flex_none().child(mark);
    }
    let effort = effort_label(cfg);
    let model = match cfg.s("model") {
        "" | "default" => agent_name(agent),
        model => model,
    };
    row()
        .gap(px(4.))
        .flex_none()
        .min_w_0()
        .max_w(relative(max_width))
        .child(mark)
        .child(label(model.to_owned(), style, c.sub).min_w_0())
        .when(!effort.is_empty(), |v| {
            v.child(label(effort, style, c.muted).flex_none())
        })
}

pub(crate) fn agent_info(t: &Value) -> String {
    config_info(config(t), t["session"].s("agent"))
}
pub(crate) fn config_info(cfg: &Value, fallback: &str) -> String {
    let name = agent_name(first(cfg.s("agent"), fallback));
    let model = config_model_effort(cfg);
    if model.is_empty() {
        name.into()
    } else {
        format!("{name} · {model}")
    }
}

pub(crate) fn unread_color(c: Colors) -> Hsla {
    rgb(if c.dark { 0x4c95ff } else { 0x2574f4 }).into()
}
pub(super) fn unread_panel(c: Colors) -> (Hsla, Hsla, BoxShadow) {
    let accent = unread_color(c);
    (
        c.card
            .blend(accent.opacity(if c.dark { 0.10 } else { 0.06 })),
        accent.opacity(if c.dark { 0.26 } else { 0.22 }),
        BoxShadow::new(px(2.5), px(0.), accent).inset(),
    )
}
// Dark glass is 64% of the 10% selection tint. Let the dimmed Topic
// surface show through instead of painting every session the same gray.
fn session_inset(c: Colors) -> Hsla {
    if c.dark {
        Hsla::from(rgb(0xd4d4da)).opacity(0.064)
    } else {
        c.weak
    }
}
fn glow(color: Hsla, blur: f32, spread: f32) -> BoxShadow {
    BoxShadow {
        inset: false,
        color,
        offset: point(px(0.), px(0.)),
        blur_radius: px(blur),
        spread_radius: px(spread),
    }
}

impl Cala {
    pub(crate) fn open_topic_fullscreen(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let Some(t) = self.board.topic_session(self.board.topic(id)) else {
            self.open_empty_topic(id, w, cx);
            return;
        };
        let target = t.s("id").to_owned();
        let request = t["attention"]
            .get("request_id")
            .and_then(Value::as_str)
            .map(str::to_owned);
        if matches!(
            status(t),
            "waiting_for_approval" | "needs_input" | "failed" | "interrupted"
        ) {
            self.prefs.reading.remove(&target);
        }
        self.open_race_chat(&target, w, cx);
        if let Some(chat) = &mut self.chat {
            chat.target_request = request;
        }
    }
    pub(crate) fn card(
        &self,
        topic: &Value,
        width: f32,
        height: f32,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Stateful<Div> {
        let c = self.colors;
        let id = topic.s("id");
        let all = self.prefs.project.is_empty();
        let (tasks, show_progress) = self.board.card_tasks(topic);
        let collapsed = self.collapsed.contains(id);
        let shared = shared_title(topic, &tasks);
        let (motion, heading) = w
            .use_keyed_state(format!("disclosure-{id}"), cx, |_, cx| {
                (Rc::<Disclosure>::default(), cx.focus_handle())
            })
            .read(cx)
            .clone();
        let (fraction, opacity, turn) = motion.sample(collapsed, w, cx);
        let done = lane(topic) == 2;
        let accent = unread_color(c);
        let beacon = (done || collapsed) && tasks.iter().any(|t| unread(t));
        let highlight = motion
            .unread
            .sample(
                if beacon { 1. } else { 0. },
                Transition::new(Duration::from_millis(180)).easing(Easing::Ease),
                w,
                cx,
            )
            .value;
        let key = id.to_owned();
        let title_id = id.to_owned();
        let folding = motion.clone();
        let clicking = motion.clone();
        let schedules =
            topic.n("schedule_count") + tasks.iter().map(|t| t.n("schedule_count")).sum::<i64>();
        let compact = !all && compact_lane(width);
        let head = col()
            .relative()
            .id("fold")
            .track_focus(&heading)
            .key_button(c.focus())
            .cursor_pointer()
            .aria_label(format!("{} · {}", tr("topicLabel"), title(topic)))
            .aria_expanded(!collapsed)
            .on_click(cx.listener(move |a, event: &ClickEvent, w, cx| {
                cx.stop_propagation();
                if matches!(event, ClickEvent::Mouse(_))
                    && gpui_base::TextSelection::has_selection(w, cx)
                {
                    return;
                }
                folding.title_click.take();
                a.set_topic_folded(&key, !a.collapsed.contains(&key), cx);
            }))
            .pt(px(12.))
            .pb(px(8. + if shared { 2. * (1. - fraction) } else { 0. }))
            .px(px(if compact { 8. } else { 16. }))
            .when(all, |v| {
                v.child(heading::project(
                    self.board.project(topic.s("project_id")),
                    c,
                ))
            });
        let title_text = row()
            .flex_1()
            .gap(px(if compact { 4. } else { 8. }))
            .min_h(px(20.))
            .child(
                icon("chevron-down", 14., c.sub).with_transformation(Transformation::rotate(
                    radians((turn - 1.) * std::f32::consts::FRAC_PI_2),
                )),
            )
            .child(
                selectable_label(
                    "heading-title",
                    title(topic).to_owned(),
                    ty::CARD_TITLE,
                    c.text,
                )
                .min_w_0()
                .on_click(cx.listener(move |a, event: &ClickEvent, w, cx| {
                    a.click_topic_title(&title_id, &clicking, event, w, cx);
                }))
                .when(
                    cfg!(target_os = "macos") && contains_han(title(topic)),
                    |v| v.font_family(cjk_family()),
                )
                .tooltip({
                    let title = title(topic).to_owned();
                    move |w, cx| gpui_component::tooltip::Tooltip::new(title.clone()).build(w, cx)
                }),
            )
            .when(beacon || highlight > 0., |v| {
                v.child(
                    div()
                        .id("unread")
                        .ml(px(2.))
                        .when(beacon, |v| {
                            v.role(gpui::Role::Label).aria_label(tr("unread"))
                        })
                        .size(px(8.))
                        .relative()
                        .rounded_full()
                        .flex_none()
                        .bg(accent)
                        .opacity(highlight)
                        .child(
                            div()
                                .absolute()
                                .inset(px(-3.5))
                                .rounded_full()
                                .bg(accent.opacity(if c.dark { 0.24 } else { 0.18 })),
                        ),
                )
            });
        let title_row = row()
            .gap(px(if compact { 6. } else { 8. }))
            .when(!all, |v| v.pr(px(if compact { 50. } else { 58. })))
            .child(title_text)
            .when(schedules > 0, |v| {
                v.child(
                    self.schedule_button(id, true, schedules, cx)
                        .flex_none()
                        .h(px(28.))
                        .my(px(-4.))
                        .when(compact, |v| v.px(px(2.)))
                        .when(!compact, |v| v.mx(px(-2.)))
                        .when(all && !show_progress, |v| v.mr(px(-6.))),
                )
            })
            .when(show_progress, |v| {
                v.child(heading::progress(&tasks, compact, c))
            })
            .when(!all && (show_progress || schedules > 0), |v| {
                v.child(div().flex_none().w(px(1.)).h(px(14.)).bg(c.seam))
            });
        let card = col()
            .id(id.to_owned())
            .w_full()
            .rounded(px(12.))
            .bg(if done && c.dark {
                c.bg.blend(c.card.opacity(0.58 + highlight * 0.42))
            } else if done {
                c.card.opacity(0.58 + highlight * 0.42)
            } else {
                c.card
            })
            .border_1()
            .border_color(if heading.contains_focused(w, cx) {
                c.seam
            } else if c.dark {
                gpui::white().opacity(if done { 0.03 } else { 0.04 })
            } else if done {
                c.seam.opacity(0.52)
            } else {
                c.line
            })
            .when(highlight > 0., |v| {
                let stroke = if heading.contains_focused(w, cx) {
                    0.55
                } else if c.dark {
                    0.42
                } else {
                    0.36
                };
                v.bg(c
                    .card
                    .blend(accent.opacity(highlight * if c.dark { 0.05 } else { 0.025 })))
                    .border_color(accent.opacity(stroke * highlight))
                    .shadow(vec![
                        glow(
                            accent.opacity(highlight * if c.dark { 0.14 } else { 0.10 }),
                            0.,
                            1.,
                        ),
                        glow(
                            accent.opacity(highlight * if c.dark { 0.22 } else { 0.16 }),
                            7.,
                            0.,
                        ),
                    ])
            })
            .when(!done && highlight == 0., |v| {
                v.shadow(vec![BoxShadow {
                    inset: false,
                    color: if c.dark {
                        gpui::black().opacity(0.14)
                    } else {
                        Hsla::from(rgb(0x1b2a38)).opacity(0.05)
                    },
                    offset: point(px(0.), px(1.)),
                    blur_radius: px(if c.dark { 2. } else { 3. }),
                    spread_radius: px(0.),
                }])
            });
        let card = panels::context_actions(card, Panel::Topic(id.into()), cx).child(
            head.child(title_row)
                .child(self.topic_buttons(id, compact, cx)),
        );
        if collapsed && fraction == 0. {
            return card;
        }
        let [top, foot] = self.render_extensions(topic, &tasks);
        let body = col()
            .flex_none()
            .when(!top.items.is_empty(), |v| {
                v.child(self.extension_row(&top, topic, &tasks, false, width, cx))
            })
            .child(
                self.session_tree(topic, tasks.len(), width, height, w, cx)
                    // The alert's top margin collapses into the preceding tag row.
                    .when(
                        shared
                            && top.items.is_empty()
                            && Attention::new(tasks[0], &self.board).is_some(),
                        |v| v.pt(px(2.)),
                    ),
            )
            .when(!foot.items.is_empty(), |v| {
                v.child(self.extension_row(&foot, topic, &tasks, true, width, cx))
            })
            .opacity(opacity);
        // Measure the live content at full height. Only the clip is animated,
        // so a long tree doesn't reflow or shrink its controls mid-transition.
        card.child(
            col()
                .flex_none()
                .relative()
                .when(fraction < 1., |v| {
                    v.h(motion.measured.get() * fraction).overflow_hidden()
                })
                .on_children_prepainted(move |bounds, _, _| {
                    motion.measured.set(bounds[0].size.height)
                })
                .child(body)
                .when(collapsed, |v| {
                    v.child(div().absolute().inset_0().block_mouse_except_scroll())
                }),
        )
    }
    pub(crate) fn toggle_expanded(&mut self, id: &str, topic: &str) {
        if !self.expanded.remove(id) {
            self.expanded.insert(id.into());
        }
        self.refresh_stacks();
        self.remeasure(topic)
    }
    pub(super) fn task_row(
        &self,
        t: &Value,
        display: TaskLabel,
        team: Option<Div>,
        width: f32,
        preview_line: Pixels,
        cx: &Cx,
    ) -> Div {
        let c = self.colors;
        let id = t.s("id");
        let key = id.to_owned();
        let attention = Attention::new(t, &self.board);
        let preview = Preview::new(t, attention.as_ref().map(|a| a.label.as_str()));
        let named = display != TaskLabel::Direct;
        // Entering a session moves the board to a cached layer. Only the
        // keyboard origin needs to keep its focus across both element trees.
        let card = col()
            .id(key.clone())
            .key_button(c.focus())
            .when_some(
                self.session_origin
                    .as_ref()
                    .filter(|(source, _)| source == id),
                |s, (_, focus)| s.track_focus(focus),
            )
            .cursor_pointer()
            .on_click(cx.listener(move |a, e: &ClickEvent, w, cx| {
                let origin = match e {
                    ClickEvent::Keyboard(_) => w.focused(cx).map(|handle| (key.clone(), handle)),
                    _ => None,
                };
                a.open_session(&key, a.prefs.clicked("fullscreen", &e.modifiers()), w, cx);
                a.session_origin = origin;
                cx.stop_propagation()
            }));
        if !named && let Some(alert) = &attention {
            let color = alert.color(c);
            let direct = card
                .aria_label(format!("{} · {}", title(t), alert.label))
                .px(px(10.))
                .py(px(8.))
                .gap(px(4.))
                .min_h(px(34.))
                .mb(px(8.))
                .rounded(px(8.))
                .bg(color.opacity(0.09))
                .border_1()
                .border_color(color.opacity(0.18))
                .hover(move |s| s.bg(color.opacity(0.16)))
                .child(alert.line(c, true, None))
                .children(
                    preview
                        .map(|p| p.render_line(c, !alert.issue, alert.issue, 0., px(12. * 1.42))),
                );
            return col().child(self.task_context(direct, t, cx));
        }
        let (sym, name, color) = task_style(t, c);
        let row_label = format!("{} · {}", title(t), name);
        let (sym, color) = attention
            .as_ref()
            .map_or((sym, color), |a| (a.icon, a.color(c)));
        let menu = id.to_owned();
        let topic_row = self.board.topic(t.s("topic_id"));
        let order = extensions::order(self.board.project(topic_row.s("project_id")));
        let show_agent = display == TaskLabel::Adopted || order.contains(&"agent");
        let multi = self.board.tasks(t.s("topic_id")).nth(1).is_some();
        let unseen = unread(t);
        let accent = unread_color(c);
        let selected = self.main_chat().is_some_and(|ch| ch.id == id);
        let child = display == TaskLabel::Child;
        let team_icon = attention.is_none() && team.is_some();
        let main = row()
            .flex_1()
            .min_w_0()
            .gap(px(8.))
            .child(icon(
                if team_icon { "users-round" } else { sym },
                if team_icon { 15. } else { 14. },
                color,
            ))
            .child(
                label(
                    if matches!(display, TaskLabel::Title | TaskLabel::Child) {
                        directory::session_heading(t, topic_row, None)
                    } else {
                        name
                    },
                    if !named {
                        ty::CONTROL_VALUE
                    } else if unseen {
                        ty::BODY_TITLE
                    } else if child {
                        ty::CHILD_SESSION
                    } else {
                        ty::BODY_VALUE
                    },
                    if named { c.text } else { color },
                )
                .min_w_0(),
            )
            .when(unseen && multi, |v| {
                v.child(
                    div()
                        .id("unread-task")
                        .role(gpui::Role::Label)
                        .aria_label(tr("unread"))
                        .size(px(6.5))
                        .flex_none()
                        .rounded_full()
                        .bg(accent),
                )
            })
            .when(show_agent, |v| {
                v.child(
                    agent_chip(
                        t,
                        c,
                        0.46,
                        named && compact_lane(width),
                        if named {
                            ty::INLINE_META
                        } else {
                            ty::CARD_META
                        },
                    )
                    .ml_auto(),
                )
            });
        let running = !c.dark && status(t) == "running";
        let in_progress = !c.dark && lane(topic_row) == 1 && status(t) == "completed";
        let radius = px(if child { 7. } else { 9. });
        let fill = if let Some(a) = &attention {
            c.card
                .blend(color.opacity(if a.issue { 0.06 } else { 0.09 }))
        } else if running {
            c.card
                .blend(c.work.opacity(if child { 0.015 } else { 0.055 }))
        } else if in_progress {
            c.card
                .blend(c.work.opacity(if child { 0.01 } else { 0.028 }))
        } else if child {
            c.text.opacity(if c.dark { 0.064 } else { 0.046 })
        } else if named || preview.is_some() {
            session_inset(c)
        } else {
            transparent_black()
        };
        let edge = if running {
            Some(c.work.opacity(if child { 0.20 } else { 0.13 }))
        } else if in_progress && child {
            Some(c.work.opacity(0.07))
        } else {
            team.as_ref().map(|_| c.seam.opacity(0.52))
        };
        // The inset follows the rounded edge and spans the team controls too.
        // The current session marker belongs only to the clickable heading.
        let panel = col()
            .rounded(radius)
            .when(team.is_some() && self.expanded.contains(id), |v| {
                v.rounded_b(px(0.))
            });
        let panel = if unseen {
            let (fill, edge, stripe) = unread_panel(c);
            let mut shadows = vec![glow(edge, 0., 1.).inset()];
            if named {
                shadows.push(stripe);
            }
            panel.bg(fill).shadow(shadows)
        } else {
            panel
                .bg(fill)
                .when_some(edge, |v, edge| v.shadow(vec![glow(edge, 0., 1.).inset()]))
        };
        let working = running || in_progress;
        let hover = if unseen {
            accent.opacity(if c.dark { 0.07 } else { 0.05 })
        } else if working {
            c.work.opacity(0.045)
        } else {
            c.text.opacity(0.05)
        };
        let row = self.task_context(
            card.aria_label(row_label)
                .rounded(radius)
                .when(team.is_some(), |v| v.rounded_b(px(0.)))
                .gap(px(4.))
                .min_h(px(if named { 34. } else { 36. }))
                .py(px(8.))
                .px(px(10.))
                .when(!selected, |v| v.hover(move |s| s.bg(hover)))
                .when(selected, |v| {
                    let tone = if unseen {
                        accent
                    } else if working {
                        c.work
                    } else {
                        c.focus()
                    };
                    v.bg(if unseen {
                        accent.opacity(if c.dark { 0.11 } else { 0.08 })
                    } else if working {
                        c.work.opacity(if named { 0.075 } else { 0.037 })
                    } else {
                        c.selected
                    })
                    .shadow(vec![BoxShadow::new(px(2.), px(0.), tone).inset()])
                })
                .child(
                    row()
                        .w_full()
                        .gap(px(8.))
                        .h(px(if named { 16. } else { 14. }))
                        .child(main)
                        .child(
                            trigger("more", cx, move |a, w, cx| {
                                a.show(Panel::Task(menu.clone()), w, cx)
                            })
                            .role(gpui::Role::Button)
                            .aria_label(format!(
                                "{} · {}",
                                tr("sessionActions"),
                                crate::model::title(t)
                            ))
                            .w(px(30.))
                            .h(px(28.))
                            .justify_center()
                            .flex_none()
                            .rounded(px(7.))
                            .mt(px(-5.))
                            .mb(px(-6.))
                            .mr(px(if named { 4. } else { -4. }))
                            .relative()
                            .bottom(px(1.))
                            .ml(px(if named { -7. } else { -2. }))
                            .hover(move |s| s.bg(c.selected))
                            .child(icon("ellipsis", 16., c.sub)),
                        ),
                )
                .children(
                    attention
                        .as_ref()
                        .map(|a| a.line(c, false, preview.as_ref())),
                )
                .children(
                    preview
                        .filter(|_| !attention.as_ref().is_some_and(|a| a.issue))
                        .map(|p| {
                            p.render_line(
                                c,
                                attention.is_some(),
                                false,
                                if named { 22. } else { 0. },
                                preview_line,
                            )
                        }),
                )
                .when(multi && named, |v| {
                    v.children(
                        extensions::task_metrics(t, &order, &self.prefs.completed_time_format, c)
                            .map(|m| m.pl(px(22.)).mt(px(2.))),
                    )
                }),
            t,
            cx,
        );
        panel
            .child(row)
            .children(team.map(|v| panels::context_actions(v, Panel::Task(id.into()), cx)))
    }
    pub(super) fn race_row(
        &self,
        topic: &Value,
        race: &Value,
        size: Size<f32>,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let width = size.width;
        let c = self.colors;
        let round = self.board.round(topic, race);
        let n = round.groups.len();
        let Some(first_group) = round.groups.first() else {
            return div();
        };
        let key = if round.decided {
            format!("{}:done", round.key)
        } else {
            round.key.clone()
        };
        let expanded = self.expanded.contains(&key) ^ (!round.decided && n <= 3);
        let done = round.groups.iter().filter(|g| g.complete()).count();
        let tid = topic.s("id").to_owned();
        let mut body = col().gap(px(6.)).pt(px(2.));
        let origin = first_group.root.s("fork_from");
        if !origin.is_empty() {
            let host = owner(&tid);
            let id = forms::qualified(&host, &forms::native_id(origin));
            let label_text = format!("{} · {}", tr("forkFrom"), title(self.board.task(&id)));
            body = body.child(
                action("fork", cx, move |a, w, cx| a.open_session(&id, true, w, cx))
                    .h(px(38.))
                    .px(px(8.))
                    .gap(px(4.))
                    .child(label(label_text, ty::CONTROL, c.sub).min_w_0())
                    .child(icon("chevron-right", 14., c.sub)),
            )
        }
        let cols = if width <= 1. {
            5.min(n)
        } else {
            (((width - 42.) / 44.) as usize).clamp(1, 5).min(n)
        };
        let fold = roster::Roster::new(self, &key, expanded, cols, cx);
        let detail_opacity = fold.detail_opacity();
        let mut role = match race.s("kind") {
            "worker" => tr("workerRace"),
            kind => format!(
                "{} · {}",
                tr("race"),
                tr(if kind == "team" {
                    "collaborate"
                } else {
                    "solo"
                })
            ),
        };
        if race.yes("automatic") {
            role.push_str(&format!(" · {}", tr("judgeCommander")))
        }
        let letters = !round.decided && n <= 3 && !expanded;
        let selected = if c.dark {
            Hsla::from(rgb(0xd4d4da)).opacity(0.10)
        } else {
            c.selected
        };
        let tally = if round.decided {
            race["roots"]
                .items()
                .iter()
                .position(|v| v == &race["decision"])
                .map(|i| format!("{} {}", tr("selected"), race::letter(i)))
                .unwrap_or_else(|| tr("noSelection"))
        } else if letters {
            (0..n).map(race::letter).collect::<Vec<_>>().join("  ")
        } else {
            format!("{done}/{n} {}", tr("progressDone"))
        };
        let arrow = w
            .use_keyed_state(format!("race-arrow-{key}"), cx, |_, _| {
                Rc::<TransitionState<f32>>::default()
            })
            .read(cx)
            .clone();
        let turn = arrow
            .sample(
                if expanded { 1. } else { 0. },
                Transition::new(Duration::from_millis(270)).ease(cubic_bezier(0.22, 1., 0.36, 1.)),
                w,
                cx,
            )
            .value;
        let header = body.child(
            action("race", cx, fold.toggle(key.clone(), tid.clone()))
                .aria_label(format!("{role} · {tally}"))
                .aria_expanded(expanded)
                .h(px(if letters { 35. } else { 34. }))
                .when(letters || expanded || round.continuation.is_some(), |v| {
                    v.mb(px(2.))
                })
                .gap(px(6.))
                .px(px(6.))
                .rounded(px(9.))
                .bg(c.accent.opacity(0.08))
                .hover(move |s| s.bg(c.info.opacity(0.13)))
                .child(icon("trophy", 14., c.accent))
                .child(model_label(role, ty::CONTROL_TITLE, c.accent).min_w_0())
                .child(spacer())
                .child(if round.decided {
                    label(tally, ty::CONTROL_VALUE, c.accent).flex_none()
                } else if letters {
                    row().gap(px(4.)).flex_none().children((0..n).map(|i| {
                        label(race::letter(i), ty::CONTROL_TITLE, c.accent)
                            .px(px(4.))
                            .py(px(2.))
                            .rounded(px(5.))
                            .bg(selected)
                    }))
                } else {
                    row()
                        .gap(px(2.))
                        .flex_none()
                        .child(RollingCount {
                            value: done,
                            color: c.info,
                            stage: None,
                        })
                        .child(label("/", ty::CONTROL, c.sub))
                        .child(
                            label(n.to_string(), ty::CONTROL, c.sub)
                                .font_features(tabular_numbers()),
                        )
                })
                .child(
                    icon("chevron-right", 15., c.accent)
                        .ml(px(2.))
                        .with_transformation(Transformation::rotate(radians(
                            turn * std::f32::consts::FRAC_PI_2,
                        ))),
                ),
        );
        let header = header.children(self.race_check_summary(race, &round, cx));
        let mut body = col().gap(px(6.));
        if expanded {
            let project = self.board.project(topic.s("project_id"));
            let order = extensions::order(project);
            let mut entries = col().gap(px(6.)).flex_none();
            for (i, group) in round.groups.iter().enumerate() {
                let t = group.root;
                let id = t.s("id").to_string();
                let menu = id.clone();
                let name = agent_info(t);
                let forked = !t.s("fork_from").is_empty();
                let heading = if forked {
                    directory::session_heading(t, topic, Some(i))
                } else {
                    name.clone()
                };
                let entry_label = if forked {
                    format!("{} · {heading} · {name}", race::letter(i))
                } else {
                    format!("{} · {name}", race::letter(i))
                };
                let (glyph, _, tone) = group.style(c);
                let (letter, fill) = match glyph {
                    "circle-check" | "circle-alert" => (tone, tone.opacity(0.11)),
                    _ => (c.accent, selected),
                };
                let history =
                    round.decided && forms::native_id(&id) != forms::native_id(race.s("decision"));
                let alert = Attention::new(t, &self.board);
                let detail = Preview::new(t, alert.as_ref().map(|a| a.label.as_str()));

                let mut title = row()
                    .h(px(20.))
                    .gap(px(8.))
                    .w_full()
                    .flex_none()
                    .child(
                        fold.badge(
                            i,
                            row()
                                .flex_none()
                                .gap(px(8.))
                                .child(race_letter(i, letter).bg(fill))
                                .child(icon(glyph, 14., tone)),
                        ),
                    )
                    .child(
                        model_label(heading, ty::BODY_VALUE, c.text)
                            .opacity(detail_opacity)
                            .flex_1(),
                    )
                    .when(forked, |v| {
                        v.child(
                            agent_chip(t, c, 0.4, compact_lane(width), ty::INLINE_META)
                                .flex_none()
                                .opacity(detail_opacity),
                        )
                    });
                if history || t.s("race_state") == "inactive" {
                    title = title.child(icon("chevron-right", 14., c.sub).opacity(detail_opacity));
                } else {
                    title = title.child(
                        trigger("entry-menu", cx, move |a, w, cx| {
                            a.show(Panel::Task(menu.clone()), w, cx)
                        })
                        .role(gpui::Role::Button)
                        .aria_label(format!(
                            "{} · {}",
                            tr("sessionActions"),
                            crate::model::title(t)
                        ))
                        .relative()
                        .bottom(px(2.))
                        .ml(px(-8.))
                        .w(px(30.))
                        .h(px(28.))
                        .flex_none()
                        .justify_center()
                        .rounded(px(7.))
                        .hover(move |v| v.bg(c.selected))
                        .opacity(detail_opacity)
                        .child(icon("ellipsis", 16., c.sub)),
                    );
                    if let Some(chooser) = self.race_choice(&round, i, false, cx) {
                        title = title.child(
                            row()
                                .flex_none()
                                .relative()
                                .bottom(px(1.))
                                .mr(px(-4.))
                                .ml(px(2.))
                                .opacity(detail_opacity)
                                .child(chooser),
                        );
                    }
                }
                let active = session::active(t) && !c.dark;
                let block = col()
                    .id(("contestant", i))
                    .when(i >= cols, |v| v.opacity(detail_opacity))
                    .flex_none()
                    .w_full()
                    .key_button(c.focus())
                    .aria_label(entry_label)
                    .cursor_pointer()
                    .on_click(cx.listener(move |a, e: &ClickEvent, w, cx| {
                        a.open_session(&id, a.prefs.clicked("fullscreen", &e.modifiers()), w, cx);
                        cx.stop_propagation();
                    }))
                    .py(px(7.))
                    .px(px(9.))
                    .rounded(px(9.))
                    .border_1()
                    .border_color(transparent_black())
                    .bg(if !c.dark && lane(topic) == 1 && status(t) == "completed" {
                        c.card.blend(c.work.opacity(0.028))
                    } else {
                        session_inset(c)
                    })
                    .when(active, |v| {
                        v.bg(c.work.opacity(0.055))
                            .border_color(c.work.opacity(0.13))
                    })
                    .when_some(alert.as_ref(), |v, a| {
                        v.bg(a.color(c).opacity(if a.issue { 0.06 } else { 0.09 }))
                    })
                    .hover(move |s| s.bg(c.selected))
                    .child(title)
                    .children(alert.as_ref().map(|a| {
                        a.line(c, false, detail.as_ref())
                            .pl(px(49.))
                            .mt(px(4.))
                            .opacity(detail_opacity)
                    }))
                    .children(
                        detail
                            .filter(|_| !alert.as_ref().is_some_and(|a| a.issue))
                            .map(|p| {
                                // Snap the two-line box as a whole. Rounding a
                                // single line twice skips half-pixel positions.
                                let line = 12. * 1.45;
                                let leading = if alert.is_some() {
                                    row_leading(w, line, i)
                                } else {
                                    px((line * w.scale_factor()).ceil() / w.scale_factor())
                                };
                                p.render_line(c, alert.is_some(), false, 49., leading)
                                    .pt(px(4.))
                                    .max_h(px(4.) + row_leading(w, 2. * line, i))
                                    .opacity(detail_opacity)
                            }),
                    )
                    .children(
                        extensions::task_metrics(t, &order, &self.prefs.completed_time_format, c)
                            .map(|v| v.opacity(detail_opacity)),
                    );
                entries = entries
                    .child(if history {
                        block
                    } else {
                        self.task_context(block, t, cx)
                    })
                    .children(self.switch_notice(&round, i, cx));
                for child in &group.others {
                    entries = entries.child(col().pl(px(16.)).child(self.task_row(
                        child,
                        TaskLabel::Child,
                        None,
                        width,
                        px(17.4),
                        cx,
                    )));
                }
            }
            body = if round
                .groups
                .iter()
                .flat_map(|g| g.members())
                .take(5)
                .count()
                == 5
            {
                // Five sessions enable nested scrolling, but they can still
                // fit. Reserve the scrollbar gutter only on actual overflow.
                let handle =
                    w.use_keyed_state(SharedString::from(format!("roster:{key}")), cx, |_, _| {
                        roster::RosterScroll::default()
                    });
                let scroll = &handle.read(cx).handle;
                let measured = scroll.clone();
                let end = scroll.max_offset().y;
                let pos = -scroll.offset().y;
                let overflows = end > px(0.);
                // Listen on the contents so the wheel step is resolved before
                // the scroll container or the board column changes its offset.
                #[cfg(target_os = "linux")]
                let entries = entries.when(overflows, |v| {
                    let state = handle.read(cx).clone();
                    let owner = cx.entity_id();
                    v.on_scroll(move |event, _, cx| state.wheel(event, owner, cx))
                });
                #[cfg(target_os = "linux")]
                let entries = col().flex_none().child(entries);
                let list = entries
                    .id("roster")
                    .track_scroll(scroll)
                    .max_h(px(size.height * 0.55))
                    .overflow_y_scroll()
                    .when(overflows, |v| v.pr(px(scrollbar_gutter(cx))));
                let viewport = col()
                    .relative()
                    .flex_none()
                    .overflow_hidden()
                    .on_children_prepainted(move |_, w, _| {
                        if (measured.max_offset().y > px(0.)) != overflows {
                            w.request_animation_frame()
                        }
                    })
                    // Chromium chains a new wheel step to the lane at the
                    // boundary. Consume the step that first reaches it here.
                    .when(overflows, |v| {
                        v.on_scroll(move |event, _, cx| {
                            let dy = event.delta.pixel_delta(px(1.)).y;
                            if (dy > px(0.) && pos > px(0.)) || (dy < px(0.) && pos < end) {
                                cx.stop_propagation();
                            }
                        })
                    })
                    .child(list);
                let bar = board::board_bar(Scrollbar::vertical(scroll).id("roster-scroll"));
                body.child(
                    Scrollbar::bind_scroll_parent(
                        viewport,
                        Rc::new(scroll.clone()),
                        ScrollbarAxis::Vertical,
                    )
                    .child(div().absolute().inset_0().child(bar)),
                )
            } else {
                body.child(entries)
            };
            return header.child(fold.panel(
                body.children(self.end_race(&round, cx).map(|v| v.opacity(detail_opacity))),
            ));
        }
        if round.decided {
            return header.child(fold.panel(body.children(round.continuation.map(|i| {
                self.task_row(
                    round.groups[i].root,
                    TaskLabel::Adopted,
                    None,
                    width,
                    px(17.4),
                    cx,
                )
            }))));
        }
        // Match the mouse preview when tabbing, including in a virtualized lane.
        // The window drops these handles when the grid leaves the viewport.
        let cells = (n > 3).then(|| {
            w.use_keyed_state(format!("race-cells-{key}"), cx, |_, cx| {
                std::array::from_fn::<_, 20, _>(|_| cx.focus_handle().tab_stop(true))
            })
        });
        let highlight = if w.last_input_was_keyboard() {
            cells
                .as_ref()
                .and_then(|cells| cells.read(cx).iter().position(|focus| focus.is_focused(w)))
        } else {
            self.selected_race.get(&key).copied()
        };
        let latest = round.preview(highlight);
        if let Some(cells) = cells {
            let capacity = cols * 4;
            let visible = n.min(capacity - usize::from(n > capacity));
            let mut grid = col().rounded(px(11.)).bg(c.weak).relative().child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(11.))
                    .border_1()
                    .border_color(c.line),
            );
            for start in (0..n.min(capacity)).step_by(cols) {
                let mut band = row().w_full().h(px(44.)).relative().when(start > 0, |b| {
                    b.opacity(detail_opacity).child(
                        div()
                            .absolute()
                            .left(px(8.))
                            .right(px(8.))
                            .top_0()
                            .h(px(1.))
                            .bg(c.line),
                    )
                });
                for i in start..start + cols {
                    if i == visible && n > visible {
                        band = band.child(
                            action("more-entries", cx, fold.toggle(key.clone(), tid.clone()))
                                .aria_label(if n - visible == 1 {
                                    tr("showOneRaceEntry")
                                } else {
                                    tr("showRaceEntries")
                                        .replace("{value}", &(n - visible).to_string())
                                })
                                .flex_1()
                                .justify_center()
                                .child(label(format!("+{}", n - visible), ty::BODY_TITLE, c.sub)),
                        );
                    } else if let Some(group) = round.groups[..visible].get(i) {
                        let (glyph, status, tone) = group.style(c);
                        let role = tr(match race.s("kind") {
                            "worker" => "workerRole",
                            "team" => "commanderRole",
                            _ => "agentLabel",
                        });
                        let name = race::describe(group.root);
                        let id = group.root.s("id").to_string();
                        let k = key.clone();
                        let selected = latest.is_some_and(|(j, _)| i == j);
                        band = band.child(
                            action(("contestant", i), cx, move |a, w, cx| {
                                a.open_session(&id, true, w, cx)
                            })
                            .track_focus(&cells.read(cx)[i])
                            .aria_label(format!("{} · {role} · {name} · {status}", race::letter(i)))
                            .on_hover(cx.listener(move |a, over: &bool, _, cx| {
                                if *over {
                                    a.selected_race.insert(k.clone(), i);
                                } else if a.selected_race.get(&k) == Some(&i) {
                                    a.selected_race.remove(&k);
                                }
                                cx.notify()
                            }))
                            .flex_1()
                            .h_full()
                            .px(px(3.))
                            .relative()
                            .when(i > start && !selected, |v| {
                                v.child(
                                    div()
                                        .absolute()
                                        .top(px(14.))
                                        .left_0()
                                        .h(px(16.))
                                        .w(px(1.))
                                        .bg(c.seam),
                                )
                            })
                            .child(
                                row()
                                    .w_full()
                                    .h(px(36.))
                                    .gap(px(7.))
                                    .justify_center()
                                    .rounded(px(8.))
                                    .when(selected, |v| v.bg(c.card).shadow_sm())
                                    .when(!selected && session::active(group.root), |v| {
                                        v.bg(c.info.opacity(0.055))
                                    })
                                    .child(
                                        fold.badge(
                                            i,
                                            row()
                                                .gap(px(7.))
                                                .flex_none()
                                                .child(icon(glyph, 14., tone))
                                                .child(label(
                                                    race::letter(i),
                                                    ty::BODY_TITLE,
                                                    c.text,
                                                )),
                                        ),
                                    ),
                            ),
                        )
                    } else {
                        band = band.child(spacer());
                    }
                }
                grid = grid.child(band)
            }
            body = body.child(grid)
        }
        if let Some((i, t)) = latest {
            let (glyph, state, tone) = race::mark(t, c);
            let id = t.s("id").to_owned();
            let summary = Preview::new(t, t["attention"]["title"].as_str());
            let mut name = agent_info(t);
            if t.s("id") != round.groups[i].root.s("id") && !t.s("title").is_empty() {
                name = format!("{} · {name}", t.s("title"));
            }
            let mut description = format!("{} · {name} · {state}", race::letter(i));
            if let Some(detail) = &summary {
                description.push_str(&format!(" · {}", detail.plain()));
            }
            body = body.child(
                action("candidate", cx, move |a, w, cx| {
                    a.open_session(&id, true, w, cx)
                })
                .aria_label(description)
                .flex_col()
                .items_start()
                .h(px(75.))
                .gap(px(4.))
                .px(px(10.))
                .py(px(8.))
                .bg(session_inset(c))
                .rounded(px(9.))
                .hover(move |s| s.bg(selected))
                .child(
                    row()
                        .w_full()
                        .gap(px(8.))
                        .child({
                            let mark = row()
                                .gap(px(8.))
                                .flex_none()
                                .child(icon(glyph, 14., tone))
                                .child(race_letter(i, c.accent).bg(selected));
                            if n <= 3 {
                                fold.badge(i, mark)
                            } else {
                                mark.into_any_element()
                            }
                        })
                        .child(
                            model_label(name, ty::BODY_VALUE, c.text)
                                .min_w_0()
                                .flex_1()
                                .relative()
                                .bottom(px(0.5))
                                .opacity(detail_opacity),
                        )
                        .child(icon("chevron-right", 14., c.muted)),
                )
                .child(match summary {
                    Some(p) => p.render(c, false, false, 22.).into_any_element(),
                    None => label(state, ty::CONTROL, c.sub)
                        .pl(px(22.))
                        .into_any_element(),
                }),
            )
        }
        if let Some((i, t)) = round.alert() {
            let id = t.s("id").to_owned();
            let (glyph, text, color) = race::mark(t, c);
            let detail = if matches!(status(t), "failed" | "interrupted") {
                first(t["preview"].s("text"), &text)
            } else {
                &text
            };
            body = body.child(
                action("attention", cx, move |a, w, cx| {
                    a.open_session(&id, true, w, cx)
                })
                .opacity(detail_opacity)
                .px(px(8.))
                .h(px(34.))
                .gap(px(6.))
                .rounded(px(8.))
                .bg(color.opacity(0.09))
                .child(icon(glyph, 14., color))
                .child(label(race::letter(i), ty::CONTROL_ACTION, color))
                .child(
                    label(
                        first(t["attention"].s("title"), detail).to_owned(),
                        ty::CONTROL,
                        color,
                    )
                    .flex_1(),
                )
                .child(icon("chevron-right", 14., color)),
            )
        }
        header.child(fold.panel(body))
    }
}
