use super::*;
use transcript::NativeAgent;

#[derive(Default)]
pub(super) struct Group {
    open: Option<bool>,
    expanded: Option<usize>,
    prior: bool,
    prompt: bool,
    filter: &'static str,
}
enum Detail<'a> {
    Inline {
        width: f32,
        order: Option<&'a [usize]>,
    },
    Inspector {
        width: f32,
    },
}
pub(super) struct Inspector {
    event: i64,
    order: Vec<usize>,
    at: usize,
}
impl Related {
    pub(crate) fn inspecting(&self) -> bool {
        self.inspector.is_some()
    }
    pub(crate) fn close_inspector(&mut self) -> bool {
        self.inspector.take().is_some()
    }
}
fn remeasure(ch: &Chat, event: i64) {
    let index = ch
        .transcript
        .rows
        .iter()
        .position(|m| m.event == event)
        .map(|i| i + ch.prefix())
        .or_else(|| {
            if ch.prefix() <= 1 {
                return None;
            }
            ch.history_from(1)?
                .iter()
                .position(|m| m.event == event)
                .map(|i| i + 1)
        });
    if let Some(i) = index {
        ch.list.remeasure_items(i..i + 1);
    }
}
fn update(
    field: EntityId,
    event: i64,
    change: impl Fn(&mut Group) + 'static,
) -> impl Fn(&mut Cala, &mut Window, &mut Cx) {
    move |a, _, _| {
        if let Some(ch) = a.chat_by_field(field) {
            change(ch.related.native.entry(event).or_default());
            remeasure(ch, event);
        }
    }
}
fn tone(status: &str, c: Colors) -> (&'static str, &'static str, Hsla) {
    match status {
        "running" => ("loader-circle", "running", c.work),
        "failed" => ("circle-x", "taskFailed", c.red),
        "interrupted" => ("circle-minus", "botInterrupted", c.attention),
        "completed" => ("circle-check", "boardDone", c.done),
        _ => ("circle-help", "unknown", c.sub),
    }
}
fn title(r: &NativeAgent, index: usize) -> String {
    [&*r.name, &*r.role, &*r.prompt]
        .into_iter()
        .flat_map(str::lines)
        .map(str::trim)
        .find(|s| !s.is_empty())
        .map(|s| s.chars().take(180).collect())
        .unwrap_or_else(|| (index + 1).to_string())
}
fn detail(r: &NativeAgent) -> bool {
    !r.prompt.is_empty() || !r.message.is_empty() || r.previous.is_some()
}
fn elapsed(r: &NativeAgent, working: bool) -> Option<String> {
    let n = r.elapsed.or_else(|| {
        r.start
            .filter(|_| working && r.status == "running")
            .map(|start| chrono::Utc::now().timestamp_millis() - start)
    })?;
    Some(if n < 1000 {
        format!("<{}", duration(1000))
    } else {
        duration(n)
    })
}
fn native_rule(inset: f32, color: Hsla) -> Div {
    div()
        .absolute()
        .left_0()
        .top(px(inset))
        .bottom(px(inset))
        .w(px(2.))
        .rounded(px(2.))
        .bg(color)
}
fn disclosure(c: Colors) -> Div {
    col()
        .border_1()
        .border_color(c.seam)
        .bg(c.card.opacity(0.7))
        .rounded(px(8.))
        .overflow_hidden()
}
fn anomaly(r: &NativeAgent) -> bool {
    matches!(r.status, "failed" | "interrupted")
}
fn matches_query(r: &NativeAgent, q: &str) -> bool {
    q.is_empty()
        || [
            r.name.as_str(),
            &r.role,
            &r.model,
            &r.note,
            &r.prompt,
            &r.message,
        ]
        .iter()
        .any(|s| s.to_lowercase().contains(q))
}
impl Cala {
    pub(crate) fn native_agents(
        &self,
        ch: &Chat,
        m: &Message,
        width: f32,
        w: &mut Window,
        cx: &mut Cx,
        side: bool,
    ) -> Div {
        let c = self.colors;
        let event = m.event;
        let field = ch.input.entity_id();
        let rows = &m.subagents;
        let empty = Group::default();
        let state = ch.related.native.get(&event).unwrap_or(&empty);
        let count = |status: &str| {
            rows.iter()
                .filter(|r| status.is_empty() || r.status == status)
                .count()
        };
        let running = count("running");
        let single = rows.len() == 1;
        let large = rows.len() >= 8;
        let open = single || state.open.unwrap_or(running > 0 || m.status.is_empty());
        let mut card = col()
            .w_full()
            .border_1()
            .rounded(px(12.))
            .bg(c.card.opacity(0.58))
            .overflow_hidden()
            .border_color(c.seam);
        if !single {
            let mut header = action(
                ("native", event as usize),
                cx,
                update(field, event, move |s| s.open = Some(!open)),
            )
            .min_h(px(38.))
            .flex_wrap()
            .aria_expanded(open)
            .px(px(12.))
            .gap(px(8.))
            .rounded(px(8.))
            .hover(move |v| v.bg(c.selected))
            .child(icon(
                if open {
                    "chevron-down"
                } else {
                    "chevron-right"
                },
                14.,
                c.sub,
            ))
            .child(label(
                format!("{} · {}", tr("subagent"), rows.len()),
                ty::ACTION,
                c.text,
            ))
            .child(spacer());
            for status in [
                if running > 0 { "running" } else { "completed" },
                "failed",
                "interrupted",
            ] {
                let n = count(status);
                let (_, key, color) = tone(status, c);
                if n > 0 || status == "completed" {
                    let value = if status == "completed" {
                        format!("{n}/{}", rows.len())
                    } else {
                        n.to_string()
                    };
                    header = header.child(label(format!("{value} {}", tr(key)), ty::META, color));
                }
            }
            card = card.child(header);
        }
        let mut query = String::new();
        let filter = if count(state.filter) == 0 {
            ""
        } else {
            state.filter
        };
        let mut input = None;
        if large && open {
            let mut chips = row().flex_wrap().gap(px(4.));
            for status in ["", "running", "failed", "interrupted", "completed"] {
                let n = count(status);
                if n == 0 {
                    continue;
                }
                let (_, key, color) = tone(status, c);
                let key = if status.is_empty() { "all" } else { key };
                let active = filter == status;
                chips = chips.child(
                    action(
                        format!("native-filter-{event}-{status}"),
                        cx,
                        update(field, event, move |s| {
                            s.filter = if active { "" } else { status }
                        }),
                    )
                    .rounded(px(8.))
                    .px(px(8.))
                    .h(px(26.))
                    .hover(move |v| v.bg(c.selected))
                    .when(active, |v| v.bg(c.selected))
                    .child(label(
                        format!("{} {n}", tr(key)),
                        ty::CONTROL,
                        if status.is_empty() { c.text } else { color },
                    )),
                );
            }
            let mut created = false;
            let search =
                w.use_keyed_state(format!("native-search-{field}-{event}"), cx, |w, cx| {
                    created = true;
                    InputState::new(w, cx).placeholder(tr("subagentFilterPlaceholder"))
                });
            if created {
                cx.subscribe(&search, move |a, _, e, cx| {
                    if matches!(e, InputEvent::Change) {
                        if let Some(ch) = a.chat_by_field(field) {
                            remeasure(ch, event);
                        }
                        cx.notify();
                    }
                })
                .detach();
            }
            query = search.read(cx).value().trim().to_lowercase();
            card = card
                .child(chips)
                .child(div().p(px(4.)).child(Input::new(&search).cleanable(true)));
            input = Some(search);
        }
        let visible = rows
            .iter()
            .enumerate()
            .filter_map(|(j, r)| {
                (if !open {
                    anomaly(r)
                } else {
                    (filter.is_empty() || r.status == filter) && matches_query(r, &query)
                })
                .then_some(j)
            })
            .collect::<Vec<_>>();
        let order = visible
            .iter()
            .copied()
            .filter(|j| detail(&rows[*j]))
            .collect::<std::sync::Arc<[_]>>();
        let mut list = col()
            .id(("native-list", event as usize))
            .when(large && open, |v| {
                v.max_h(px(340.).min(w.viewport_size().height * 0.42))
                    .overflow_y_scroll()
            });
        for (index, &j) in visible
            .iter()
            .take(if open { usize::MAX } else { 2 })
            .enumerate()
        {
            let r = &rows[j];
            let (symbol, key, color) = tone(r.status, c);
            let expanded = !(large && side) && state.expanded == Some(j);
            let selected = ch
                .related
                .inspector
                .as_ref()
                .is_some_and(|s| s.event == event && s.order[s.at] == j);
            let name = title(r, j);
            let has_detail = detail(r);
            let accessible = format!("{} · {}", name, tr(key));
            let mut line = row()
                .gap(px(8.))
                .w_full()
                .h(px(32.))
                .child(icon(
                    if r.status == "running" && (ch.transcript.ended || cx.reduce_motion()) {
                        "clock"
                    } else {
                        symbol
                    },
                    15.,
                    color,
                ))
                .when(single, |v| {
                    v.child(label(tr("subagent"), ty::ACTION, c.text).flex_none())
                        .child(label("·", ty::BODY, c.muted).mx(px(-2.)).flex_none())
                })
                .child(
                    label(name, ty::BODY, c.text)
                        .when(!single, |v| v.font_weight(FontWeight::SEMIBOLD))
                        .flex_1()
                        .min_w_0(),
                )
                .when(r.round > 1, |v| {
                    v.child(
                        label(tr("subagentFollowup"), ty::META, c.sub)
                            .px(px(6.))
                            .py(px(1.))
                            .bg(c.selected)
                            .border_1()
                            .border_color(c.seam)
                            .rounded_full(),
                    )
                })
                .when(open && !r.model.is_empty() && width > 360., |v| {
                    v.child(
                        label(r.model.clone(), ty::META, c.sub)
                            .max_w(relative(0.35))
                            .truncate(),
                    )
                })
                .when(!open, |v| v.child(label(tr(key), ty::META, color)));
            if let Some(time) = elapsed(r, !ch.transcript.ended && !ch.later) {
                line = line.child(label(time, ty::META, c.sub));
            }
            if has_detail && !(large && side) {
                line = line.child(icon(
                    if expanded {
                        "chevron-up"
                    } else {
                        "chevron-down"
                    },
                    14.,
                    c.sub,
                ));
            }
            let mut contents = col()
                .relative()
                .w_full()
                .px(px(12.))
                .py(px(2.))
                .child(line)
                .when(selected, |v| {
                    v.bg(c.selected).child(native_rule(
                        4.,
                        if r.status == "failed" {
                            c.red
                        } else {
                            c.accent
                        },
                    ))
                });
            let preview = if r.status == "running" {
                r.note.as_str()
            } else if !open && anomaly(r) {
                r.message.as_str()
            } else {
                ""
            };
            if !expanded && !preview.is_empty() {
                contents = contents.child(
                    label(
                        preview
                            .lines()
                            .next()
                            .unwrap_or("")
                            .chars()
                            .take(160)
                            .collect::<String>(),
                        ty::CONTROL,
                        if anomaly(r) { color } else { c.sub },
                    )
                    .ml(px(23.))
                    .truncate(),
                );
            }
            let mut item = col()
                .id(format!("native-row-{event}-{j}"))
                .flex_none()
                .when(!single, |v| {
                    v.border_t_1().border_color(if index == 0 {
                        c.seam
                    } else {
                        c.seam.opacity(0.6)
                    })
                });
            if has_detail {
                let show_side = large && side;
                let sequence = order.clone();
                item = item.child(
                    action("native-toggle", cx, move |a, w, cx| {
                        if show_side {
                            a.inspect_native(field, event, j, &sequence);
                        } else {
                            update(field, event, move |s| {
                                s.expanded = (!expanded).then_some(j);
                                s.prior = false;
                                s.prompt = false;
                            })(a, w, cx);
                        }
                    })
                    .aria_label(accessible)
                    .aria_expanded(expanded)
                    .when(!selected, |v| v.hover(move |v| v.bg(c.selected)))
                    .child(contents),
                );
            } else {
                item = item.child(contents);
            }
            if expanded {
                item = item.child(self.native_detail(
                    ch,
                    m,
                    j,
                    Detail::Inline {
                        width: width - 2. - 35. - 12. - 14. - 12.,
                        order: side.then_some(order.as_ref()),
                    },
                    w,
                    cx,
                ));
            }
            list = list.child(item);
        }
        if !open && visible.len() > 2 {
            list = list.child(
                action(
                    "more-issues",
                    cx,
                    update(field, event, |s| s.open = Some(true)),
                )
                .p(px(8.))
                .child(label(
                    tr("subagentMoreAnomalies")
                        .replace("{count}", &(visible.len() - 2).to_string()),
                    ty::CONTROL,
                    c.red,
                )),
            );
        }
        if visible.is_empty()
            && let Some(search) = input
        {
            list = list.child(
                action("reset-native", cx, move |a, w, cx| {
                    search.update(cx, |s, cx| s.set_value("", w, cx));
                    update(field, event, |s| s.filter = "")(a, w, cx);
                })
                .p(px(8.))
                .gap(px(12.))
                .child(label(tr("noMatchingResults"), ty::CONTROL, c.sub))
                .child(label(tr("extensionReset"), ty::CONTROL, c.accent)),
            );
        }
        card.child(list)
    }
    fn inspect_native(&mut self, field: EntityId, event: i64, j: usize, order: &[usize]) {
        if let Some(ch) = self.chat_by_field(field)
            && let Some(at) = order.iter().position(|n| *n == j)
        {
            ch.show_tools = false;
            ch.related.inspector = Some(Inspector {
                event,
                at,
                order: order.to_vec(),
            });
            let s = ch.related.native.entry(event).or_default();
            s.expanded = None;
            s.prior = false;
            s.prompt = false;
            remeasure(ch, event);
        }
    }
    pub(crate) fn native_inspector(
        &self,
        ch: &Chat,
        width: f32,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Option<Div> {
        let Inspector { event, order, at } = ch.related.inspector.as_ref()?;
        let field = ch.input.entity_id();
        let event = *event;
        let m = ch
            .transcript
            .rows
            .iter()
            .find(|m| m.event == event)
            .or_else(|| ch.history_from(1)?.iter().find(|m| m.event == event))?;
        let j = order[*at];
        let r = m.subagents.get(j)?;
        let c = self.colors;
        let (symbol, _, color) = tone(r.status, c);
        let mut header = row()
            .gap(px(8.))
            .px(px(20.))
            .h(px(46.))
            .flex_none()
            .child(icon(
                if r.status == "running" && (ch.transcript.ended || cx.reduce_motion()) {
                    "clock"
                } else {
                    symbol
                },
                16.,
                color,
            ))
            .child(
                label(title(r, j), ty::ACTION, c.text)
                    .flex_1()
                    .min_w_0()
                    .truncate(),
            );
        if order.len() > 1 {
            header = header.child(label(
                format!("{}/{}", at + 1, order.len()),
                ty::META,
                c.sub,
            ));
            for (name, key, next) in [
                ("arrow-up", "subagentPrevious", at.checked_sub(1)),
                (
                    "arrow-down",
                    "subagentNext",
                    (*at + 1 < order.len()).then_some(*at + 1),
                ),
            ] {
                if let Some(next) = next {
                    header = header.child(
                        action(name, cx, move |a, _, _| {
                            if let Some(ch) = a.chat_by_field(field)
                                && let Some(selection) = ch.related.inspector.as_mut()
                            {
                                selection.at = next;
                                let s = ch.related.native.entry(event).or_default();
                                s.prior = false;
                                s.prompt = false;
                            }
                        })
                        .aria_label(tr(key))
                        .size(px(28.))
                        .justify_center()
                        .rounded(px(6.))
                        .hover(move |v| v.bg(c.selected))
                        .child(icon(name, 15., c.sub)),
                    );
                } else {
                    header = header.child(row().size(px(28.)).justify_center().child(icon(
                        name,
                        15.,
                        c.muted.opacity(0.5),
                    )));
                }
            }
        }
        header = header.child(
            action("close-native", cx, move |a, _, _| {
                if let Some(ch) = a.chat_by_field(field) {
                    ch.related.close_inspector();
                }
            })
            .aria_label(tr("closeDetail"))
            .size(px(26.))
            .justify_center()
            .rounded(px(6.))
            .hover(move |v| v.bg(c.selected))
            .child(icon("x", 16., c.sub)),
        );
        Some(
            col()
                .size_full()
                .min_h_0()
                .bg(c.bg.opacity(0.46))
                .child(header)
                .child(
                    col()
                        .id(format!("native-pane-{event}-{j}"))
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .child(self.native_detail(
                            ch,
                            m,
                            j,
                            Detail::Inspector { width: width - 41. },
                            w,
                            cx,
                        )),
                ),
        )
    }
    fn native_detail(
        &self,
        ch: &Chat,
        m: &Message,
        j: usize,
        placement: Detail<'_>,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let (width, side, pane) = match placement {
            Detail::Inline { width, order } => (width, order, false),
            Detail::Inspector { width } => (width, None, true),
        };
        let c = self.colors;
        let event = m.event;
        let field = ch.input.entity_id();
        let r = &m.subagents[j];
        let state = ch.related.native.get(&event);
        let prior = state.is_some_and(|s| s.prior);
        let prompt = state.is_some_and(|s| s.prompt);
        let (_, key, color) = tone(r.status, c);
        let section = |key: &str| label(tr(key), ty::RELATED_BADGE, c.sub);
        let mut actions = row().flex_none().gap(px(2.));
        let copy = if r.message.is_empty() {
            &r.prompt
        } else {
            &r.message
        };
        if !copy.is_empty() {
            actions = actions.child(
                conversation::copy_button(
                    (event as usize).wrapping_mul(4099).wrapping_add(j),
                    conversation::CopyKind::Answer,
                    copy.clone(),
                    c,
                    w,
                    cx,
                )
                .size(px(26.)),
            );
        }
        if let Some(order) = side {
            let order = order.to_vec();
            actions = actions.child(
                action("native-side", cx, move |a, _, _| {
                    a.inspect_native(field, event, j, &order)
                })
                .aria_label(tr("subagentOpenSide"))
                .size(px(26.))
                .rounded(px(6.))
                .justify_center()
                .hover(move |v| v.bg(c.selected))
                .child(icon("maximize-2", 14., c.sub)),
            );
        }
        let mut body = col().flex_none().typography(ty::FIELD);
        let long_prompt = r.prompt.contains('\n') || r.prompt.chars().nth(160).is_some();
        let prompt_text = || {
            div()
                .typography(if pane { ty::RELATED_TEXT } else { ty::CAPTION })
                .text_color(c.sub)
                .when(!pane && long_prompt && !prompt, |v| {
                    v.line_clamp(3).overflow_hidden()
                })
                .child(
                    gpui_base::SelectableText::new("agent-prompt", r.prompt.clone())
                        .in_paint_order(),
                )
        };
        let mut result = col().gap(px(8.));
        if pane {
            let mut meta = row().flex_wrap().gap(px(8.)).child(
                label(tr(key), ty::NOTE_ACTION, color)
                    .bg(color.opacity(0.14))
                    .rounded_full()
                    .px(px(8.))
                    .py(px(2.)),
            );
            for text in [
                Some(r.model.as_str()),
                (r.role != r.name).then_some(r.role.as_str()),
            ]
            .into_iter()
            .flatten()
            .filter(|t| !t.is_empty())
            {
                meta = meta.child(
                    label(text.to_owned(), ty::CONTROL, c.sub)
                        .min_w_0()
                        .max_w_full(),
                );
            }
            if let Some(time) = elapsed(r, !ch.transcript.ended && !ch.later) {
                meta = meta.child(label(time, ty::CONTROL, c.sub));
            }
            if r.round > 1 {
                meta = meta.child(label(
                    tr("subagentRound").replace("{count}", &r.round.to_string()),
                    ty::META,
                    c.info,
                ));
            }
            if r.message.is_empty() {
                if !copy.is_empty() {
                    meta = meta.child(spacer()).child(actions);
                }
            } else {
                result = result.child(
                    row()
                        .justify_between()
                        .child(section("results"))
                        .child(actions),
                );
            }
            body = body
                .w_full()
                .px(px(20.))
                .pt(px(16.))
                .pb(px(24.))
                .gap(px(14.))
                .child(meta);
            if !r.prompt.is_empty() {
                let summary = action(
                    "native-prompt",
                    cx,
                    update(field, event, move |s| s.prompt = !prompt),
                )
                .aria_expanded(prompt)
                .h(px(34.))
                .px(px(10.))
                .gap(px(6.))
                .hover(move |v| v.bg(c.selected))
                .child(icon(
                    if prompt {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    14.,
                    c.sub,
                ))
                .child(label(tr("subagentPrompt"), ty::CONTROL_ACTION, c.text).flex_none())
                .child(
                    label(
                        r.prompt
                            .chars()
                            .take(160)
                            .collect::<String>()
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" "),
                        ty::META,
                        c.sub,
                    )
                    .min_w_0()
                    .flex_1(),
                );
                body = body.child(disclosure(c).child(summary).when(prompt, |v| {
                    v.child(prompt_text().pl(px(30.)).pr(px(12.)).pb(px(10.)))
                }));
            }
        } else {
            let mut lead = col().flex_1().min_w_0().gap(px(4.));
            if r.prompt.is_empty() {
                lead = lead.child(section("results"));
            } else {
                lead = lead.child(section("subagentPrompt")).child(prompt_text());
                if long_prompt {
                    lead = lead.child(
                        action(
                            "native-prompt",
                            cx,
                            update(field, event, move |s| s.prompt = !prompt),
                        )
                        .aria_expanded(prompt)
                        .child(label(
                            tr(if prompt { "collapse" } else { "readMore" }),
                            ty::CONTROL,
                            c.accent,
                        )),
                    );
                }
            }
            body = body
                .relative()
                .ml(px(35.))
                .mr(px(12.))
                .mb(px(10.))
                .py(px(10.))
                .pl(px(14.))
                .pr(px(12.))
                .rounded(px(8.))
                .bg(c.panel.opacity(0.59))
                .gap(px(8.))
                .child(native_rule(
                    8.,
                    if r.status == "failed" { c.red } else { c.seam },
                ))
                .child(row().items_start().gap(px(8.)).child(lead).child(actions));
        }
        let render =
            |turn: &NativeAgent, part: &str, text: &SharedString, w: &mut Window, cx: &mut Cx| {
                let view = rich::search_view(
                    format!("agent-{field}-{event}-{j}-{}-{part}-{pane}", turn.round),
                    text,
                    None,
                    false,
                    w,
                    cx,
                );
                self.markdown(view, turn.source, width, cx)
            };
        if !r.message.is_empty() {
            result = result.child(render(r, "result", &r.message, w, cx));
        } else if !r.note.is_empty() {
            result = result.child(div().text_color(c.sub).child(r.note.clone()));
        }
        let mut result = (!r.message.is_empty() || !r.note.is_empty()).then_some(result);
        if !pane {
            body = body.children(result.take());
        }
        if r.previous.is_some() {
            let mut history_card = disclosure(c).child(
                action(
                    "native-history",
                    cx,
                    update(field, event, move |s| s.prior = !prior),
                )
                .aria_expanded(prior)
                .h(px(34.))
                .px(px(10.))
                .gap(px(6.))
                .hover(move |v| v.bg(c.selected))
                .child(icon(
                    if prior {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    14.,
                    c.sub,
                ))
                .child(label(
                    tr("subagentPreviousRounds").replace("{count}", &(r.round - 1).to_string()),
                    ty::CONTROL_ACTION,
                    c.text,
                )),
            );
            if prior {
                let mut rounds = col().px(px(12.)).pb(px(12.)).gap(px(10.));
                let history =
                    std::iter::successors(r.previous.as_deref(), |r| r.previous.as_deref())
                        .collect::<Vec<_>>();
                for old in history.into_iter().rev() {
                    let (_, key, color) = tone(old.status, c);
                    rounds = rounds.child(label(
                        format!(
                            "{} · {} {}",
                            tr("subagentRound").replace("{count}", &old.round.to_string()),
                            tr(key),
                            elapsed(old, false).unwrap_or_default()
                        ),
                        ty::CONTROL,
                        color,
                    ));
                    if !old.prompt.is_empty() {
                        rounds = rounds.child(render(old, "prompt", &old.prompt, w, cx));
                    }
                    if !old.message.is_empty() {
                        rounds = rounds.child(render(old, "result", &old.message, w, cx));
                    }
                }
                history_card = history_card.child(rounds);
            }
            body = body.child(history_card);
        }
        body.children(result)
    }
}
