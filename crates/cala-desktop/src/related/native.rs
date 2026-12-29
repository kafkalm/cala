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
            .border_color(c.seam)
            .py(px(4.))
            .gap(px(2.));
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
            .child(strong(
                format!("{} · {}", tr("subagent"), rows.len()),
                13.,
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
                    header = header.child(label(format!("{value} {}", tr(key)), 11., color));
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
                        12.,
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
        for &j in visible.iter().take(if open { usize::MAX } else { 2 }) {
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
                    v.child(strong(format!("{} ·", tr("subagent")), 13., c.text))
                })
                .child(strong(name, 13., c.text).flex_1().min_w_0().truncate())
                .when(r.round > 1, |v| {
                    v.child(
                        label(tr("subagentFollowup"), 11., c.sub)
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
                        label(r.model.clone(), 11., c.sub)
                            .max_w(relative(0.35))
                            .truncate(),
                    )
                })
                .when(!open, |v| v.child(label(tr(key), 11., color)));
            if let Some(time) = elapsed(r, !ch.transcript.ended && !ch.later) {
                line = line.child(label(time, 11., c.sub));
            }
            if has_detail && !(large && side) {
                line = line.child(icon(
                    if expanded {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    13.,
                    c.sub,
                ));
            }
            let mut contents = col().w_full().px(px(12.)).py(px(2.)).child(line);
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
                        12.,
                        if anomaly(r) { color } else { c.sub },
                    )
                    .ml(px(23.))
                    .truncate(),
                );
            }
            let mut item = col()
                .id(format!("native-row-{event}-{j}"))
                .flex_none()
                .rounded(px(8.))
                .when(selected || expanded, |v| v.bg(c.selected));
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
                    .rounded(px(8.))
                    .hover(move |v| v.bg(c.selected))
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
                        width: width - 24.,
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
                    12.,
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
                .child(label(tr("noMatchingResults"), 12., c.sub))
                .child(label(tr("extensionReset"), 12., c.accent)),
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
            .gap(px(6.))
            .px(px(12.))
            .h(px(44.))
            .flex_none()
            .border_b_1()
            .border_color(c.seam)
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
                strong(title(r, j), 14., c.text)
                    .flex_1()
                    .min_w_0()
                    .truncate(),
            );
        if order.len() > 1 {
            header = header.child(label(format!("{}/{}", at + 1, order.len()), 11., c.sub));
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
            .size(px(28.))
            .justify_center()
            .rounded(px(6.))
            .hover(move |v| v.bg(c.selected))
            .child(icon("x", 16., c.sub)),
        );
        Some(
            col().size_full().min_h_0().bg(c.panel).child(header).child(
                col()
                    .id(format!("native-pane-{event}-{j}"))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(self.native_detail(
                        ch,
                        m,
                        j,
                        Detail::Inspector { width: width - 24. },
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
        let mut meta = row().gap(px(8.)).child(label(tr(key), 12., color));
        if pane && let Some(time) = elapsed(r, !ch.transcript.ended && !ch.later) {
            meta = meta.child(label(time, 11., c.sub));
        }
        if r.round > 1 {
            meta = meta.child(label(
                tr("subagentRound").replace("{count}", &r.round.to_string()),
                11.,
                c.info,
            ));
        }
        meta = meta.child(
            label(
                [r.role.as_str(), r.model.as_str()]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · "),
                11.,
                c.sub,
            )
            .min_w_0()
            .flex_1()
            .truncate(),
        );
        let copy = if r.message.is_empty() {
            &r.prompt
        } else {
            &r.message
        };
        if !copy.is_empty() {
            meta = meta.child(conversation::copy_button(
                (event as usize).wrapping_mul(4099).wrapping_add(j),
                conversation::CopyKind::Answer,
                copy.clone(),
                c,
                w,
                cx,
            ));
        }
        if let Some(order) = side {
            let order = order.to_vec();
            meta = meta.child(
                action("native-side", cx, move |a, _, _| {
                    a.inspect_native(field, event, j, &order)
                })
                .aria_label(tr("subagentOpenSide"))
                .size(px(28.))
                .rounded(px(6.))
                .justify_center()
                .hover(move |v| v.bg(c.selected))
                .child(icon("maximize-2", 14., c.sub)),
            );
        }
        let mut body = col()
            .flex_none()
            .w_full()
            .gap(px(8.))
            .p(px(12.))
            .text_size(px(13.))
            .line_height(px(20.))
            .child(meta);
        let render =
            |turn: &NativeAgent, part: &str, text: &SharedString, w: &mut Window, cx: &mut Cx| {
                let view = rich::search_view(
                    format!("agent-{field}-{event}-{j}-{}-{part}-{pane}", turn.round),
                    text,
                    None,
                    w,
                    cx,
                );
                self.markdown(view, turn.source, width, cx)
            };
        if !r.prompt.is_empty() {
            let long = pane || r.prompt.contains('\n') || r.prompt.chars().nth(160).is_some();
            if long {
                body = body.child(
                    action(
                        "native-prompt",
                        cx,
                        update(field, event, move |s| s.prompt = !prompt),
                    )
                    .gap(px(6.))
                    .child(icon(
                        if prompt {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        },
                        13.,
                        c.sub,
                    ))
                    .child(label(tr("subagentPrompt"), 12., c.sub))
                    .when(!prompt, |v| {
                        v.child(
                            label(
                                r.prompt
                                    .lines()
                                    .next()
                                    .unwrap_or("")
                                    .chars()
                                    .take(160)
                                    .collect::<String>(),
                                12.,
                                c.sub,
                            )
                            .min_w_0()
                            .flex_1()
                            .truncate(),
                        )
                    }),
                );
            } else {
                body = body.child(label(tr("subagentPrompt"), 12., c.sub));
            }
            if !long || prompt {
                body = body.child(render(r, "prompt", &r.prompt, w, cx));
            }
        }
        if r.previous.is_some() {
            body = body.child(
                action(
                    "native-history",
                    cx,
                    update(field, event, move |s| s.prior = !prior),
                )
                .gap(px(6.))
                .child(icon(
                    if prior {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    13.,
                    c.sub,
                ))
                .child(label(
                    tr("subagentPreviousRounds").replace("{count}", &(r.round - 1).to_string()),
                    12.,
                    c.sub,
                )),
            );
            if prior {
                let history =
                    std::iter::successors(r.previous.as_deref(), |r| r.previous.as_deref())
                        .collect::<Vec<_>>();
                for old in history.into_iter().rev() {
                    let (_, key, color) = tone(old.status, c);
                    body = body.child(label(
                        format!(
                            "{} · {} {}",
                            tr("subagentRound").replace("{count}", &old.round.to_string()),
                            tr(key),
                            elapsed(old, false).unwrap_or_default()
                        ),
                        12.,
                        color,
                    ));
                    if !old.prompt.is_empty() {
                        body = body.child(render(old, "prompt", &old.prompt, w, cx));
                    }
                    if !old.message.is_empty() {
                        body = body.child(render(old, "result", &old.message, w, cx));
                    }
                }
            }
        }
        if !r.message.is_empty() {
            body = body
                .child(label(tr("results"), 12., c.sub))
                .child(render(r, "result", &r.message, w, cx));
        } else if !r.note.is_empty() {
            body = body.child(div().text_color(c.sub).child(r.note.clone()));
        }
        body
    }
}
