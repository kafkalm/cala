//! The creation form owns the draft, upload receipt and reviewer request.
//! Opening the workspace changes only how the same fields are presented.
use super::*;

pub(crate) struct DiscussionView<'a> {
    pub agent: &'a Value,
    pub history: &'a [Value],
    pub input: &'a Entity<TextareaState>,
    pub scroll: &'a ScrollHandle,
    pub team: bool,
    pub thinking: bool,
    pub has_base: bool,
    pub available: bool,
    pub cancel: fn(&mut Cala, &mut Window, &mut Cx),
}

fn message(text: &str, user: bool, size: f32, c: Colors) -> Div {
    row()
        .flex_none()
        .w_full()
        .when(user, |v| v.justify_end())
        .child(
            div()
                .max_w(relative(if user { 0.87 } else { 1. }))
                .text_size(px(size))
                .line_height(px(size * 1.5))
                .when(user, |v| {
                    v.px(px(12.))
                        .py(px(8.))
                        .rounded(px(12.))
                        .rounded_br(px(4.))
                        .bg(c.selected)
                })
                .child(SelectableFragments(vec![text.to_owned().into()])),
        )
}

fn contestant(choice: &Value, c: Colors) -> Div {
    let agent = choice.s("agent");
    let full = cards::config_info(choice, "");
    row()
        .gap(px(6.))
        .items_start()
        .child(agent_mark(agent, 16., c))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(12.))
                .line_height(px(16.))
                .child(full),
        )
}

impl Cala {
    pub(crate) fn send_criteria(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.discussion_input().is_some_and(|field| {
            let input = field.read(cx);
            !input.is_composing() && !input.value().trim().is_empty()
        }) {
            self.submit_form(w, cx)
        }
    }

    pub(crate) fn race_discussion(&self, d: DiscussionView, w: &Window, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let size = self.prefs.chat_size as f32;
        let prompt = self
            .form
            .prompt
            .as_ref()
            .map(|p| p.read(cx).value().to_string())
            .unwrap_or_default();
        let heading = forms::prompt_title(&prompt);
        let fallback = tr("race");
        let title = first(
            title(self.board.topic(&self.form.target)),
            first(&heading, &fallback),
        );
        let objective = prompt.trim();
        let agent = d.agent.s("agent");
        let criteria = d
            .history
            .last()
            .map_or(&[][..], |turn| turn["criteria"].items());
        let input = d.input.read(cx).value();
        let filled = !input.trim().is_empty();
        let busy = self.busy;
        let thinking = d.thinking;
        let ready = d.has_base && d.available && !filled && !criteria.is_empty();
        let header = row()
            .flex_none()
            .px(px(20.))
            .pt(px(8.))
            .gap(px(12.))
            .h(px(60.))
            .child(
                tool("close-discussion", "x", c, cx, |a, w, cx| {
                    a.close_race_discussion(w, cx);
                })
                .tool_label(tr("chatClose"))
                .when(busy, |v| v.opacity(0.45).tab_stop(false)),
            )
            .child(strong(title.to_owned(), 15., c.text).min_w_0())
            .child(label(tr("criteriaDiscuss"), 13., c.sub).flex_none());
        let mut transcript = col()
            .id("discussion-chat")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(d.scroll)
            .px(px(24.))
            .py(px(16.))
            .gap(px(16.));
        for turn in d.history {
            if !turn.s("user").is_empty() {
                transcript = transcript.child(message(turn.s("user"), true, size, c))
            }
            transcript = transcript.child(message(turn.s("message"), false, size, c));
        }
        if thinking {
            if filled {
                transcript = transcript.child(message(&input, true, size, c))
            }
            transcript = transcript.child(
                row()
                    .gap(px(8.))
                    .child(icon("loader-circle", 16., c.sub))
                    .child(label(tr("criteriaThinking"), 13., c.sub)),
            );
        }
        if !self.error.is_empty() {
            transcript = transcript.child(div().text_color(c.red).child(self.error.clone()));
        }
        if !busy && !d.has_base {
            transcript = transcript.child(row().child(button(
                "retry",
                tr("retry"),
                false,
                c,
                cx,
                Self::submit_form,
            )));
        }
        let composer = row()
            .flex_none()
            .p(px(16.))
            .gap(px(8.))
            .items_end()
            .child(
                row()
                    .flex_1()
                    .min_w_0()
                    .min_h(px(38.))
                    .px(px(10.))
                    .py(px(7.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(if d.input.focus_handle(cx).is_focused(w) {
                        c.focus()
                    } else {
                        c.seam
                    })
                    .when(thinking, |v| {
                        v.child(label(tr("chatMessage"), 13., c.muted))
                    })
                    .when(!thinking, |v| {
                        v.textarea(d.input, |area| {
                            area.aria_label(tr("chatMessage"))
                                .readonly(busy)
                                .appearance(false)
                                .bordered(false)
                                .p_0()
                                .flex_1()
                                .text_size(px(size))
                                .line_height(px(size * 1.5))
                        })
                    })
                    .capture_key_down(cx.listener(|a, e: &KeyDownEvent, w, cx| {
                        if e.keystroke.key != "enter" || e.keystroke.modifiers.shift {
                            return;
                        }
                        if a.discussion_input()
                            .is_some_and(|s| s.read(cx).is_composing())
                        {
                            return;
                        }
                        w.prevent_default();
                        cx.stop_propagation();
                        if !e.is_held {
                            a.send_criteria(w, cx);
                        }
                    })),
            )
            .when(!busy, |v| {
                v.child(self.voice_control(voice::Target::Discussion, None, cx))
            })
            .child(
                if thinking {
                    tool("cancel-criteria", "square", c, cx, d.cancel).tool_label(tr("chatStop"))
                } else {
                    tool("send-criteria", "arrow-up", c, cx, Self::send_criteria)
                        .tool_label(tr("chatSend"))
                        .when(!filled || !d.available, |v| {
                            v.tab_stop(false).cursor_default().opacity(0.4)
                        })
                }
                .size(px(34.))
                .rounded_full()
                .bg(c.selected),
            );
        let chat = col()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(c.card)
            .child(
                row()
                    .h(px(56.))
                    .border_b_1()
                    .border_color(c.seam)
                    .flex_none()
                    .px(px(24.))
                    .gap(px(8.))
                    .child(agent_mark(agent, 19., c))
                    .child(strong(agent_name(agent).to_owned(), 15., c.text))
                    .child(label(tr("acceptance"), 12., c.sub)),
            )
            .child(
                col()
                    .relative()
                    .min_h_0()
                    .flex_1()
                    .child(transcript)
                    .vertical_scrollbar(d.scroll),
            )
            .children(self.voice_error(voice::Target::Discussion))
            .child(composer);
        let mut aside = col().flex_1().min_h_0().child(
            row()
                .gap(px(8.))
                .px(px(20.))
                .h(px(56.))
                .flex_none()
                .border_b_1()
                .border_color(c.seam)
                .justify_between()
                .child(strong(tr("criteriaTitle"), 15., c.text))
                .when(!criteria.is_empty(), |v| {
                    v.child(label(
                        tr("criteriaCount").replace("{count}", &criteria.len().to_string()),
                        12.,
                        c.sub,
                    ))
                }),
        );
        let mut standards = col()
            .id("discussion-standards")
            .overflow_y_scroll()
            .max_h(relative(0.50))
            .p(px(20.))
            .gap(px(16.));
        for (i, item) in criteria.iter().enumerate() {
            standards = standards.child(
                row()
                    .flex_none()
                    .items_start()
                    .gap(px(8.))
                    .child(
                        strong((i + 1).to_string(), 12., c.info)
                            .w(px(20.))
                            .text_center(),
                    )
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(4.))
                            .text_size(px(size))
                            .line_height(px(size * 1.5))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(item.s("title").to_owned()),
                            )
                            .child(
                                div()
                                    .text_color(c.sub)
                                    .child(item.s("description").to_owned()),
                            ),
                    ),
            );
        }
        aside = aside
            .when(!criteria.is_empty(), |v| v.child(standards))
            .child(
                row()
                    .h(px(56.))
                    .flex_none()
                    .px(px(20.))
                    .border_t_1()
                    .border_color(c.seam)
                    .justify_between()
                    .child(strong(tr("criteriaEntries"), 15., c.text))
                    .child(
                        button("edit-entries", tr("edit"), false, c, cx, |a, w, cx| {
                            a.edit_race_discussion(w, cx);
                        })
                        .when(busy, |v| v.tab_stop(false).opacity(0.45)),
                    ),
            );
        let mut entries = col()
            .id("discussion-entries")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(20.))
            .gap(px(12.));
        for (i, pair) in self.form.choices.as_chunks::<2>().0.iter().enumerate() {
            entries = entries.child(
                row()
                    .flex_none()
                    .items_start()
                    .gap(px(8.))
                    .child(strong(letter(i), 12., c.info).min_w(px(20.)).text_center())
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(4.))
                            .when(d.team, |v| v.child(contestant(&pair[1], c)))
                            .child(contestant(&pair[0], c)),
                    ),
            );
        }
        let review = col()
            .h_full()
            .w(relative(1. / 2.85))
            .min_w(px(240.))
            .bg(c.card)
            .border_l_1()
            .border_color(c.seam)
            .child(aside.child(entries))
            .child(
                col().p(px(16.)).flex_none().child(
                    ui::form::submit_button(
                        tr(if busy && !thinking {
                            "startingRace"
                        } else {
                            "criteriaConfirm"
                        }),
                        ready,
                        c,
                        cx,
                        Self::submit_form,
                    )
                    .h(px(38.)),
                ),
            );
        col()
            .id("race-discussion")
            .role(gpui::Role::Dialog)
            .aria_label(tr("criteriaDiscuss"))
            .size_full()
            .occlude()
            .bg(c.surface)
            .overflow_hidden()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(header)
            .when(!objective.is_empty() && objective != title, |v| {
                v.child(
                    row()
                        .flex_none()
                        .gap(px(8.))
                        .px(px(24.))
                        .pb(px(12.))
                        .child(icon("message-square", 15., c.sub))
                        .child(selectable_label(
                            "discussion-objective",
                            objective.to_owned(),
                            13.,
                            c.sub,
                        )),
                )
            })
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .items_start()
                    .border_t_1()
                    .border_color(c.seam)
                    .child(chat)
                    .child(review),
            )
    }
}
