use super::*;
mod rail;
use forms::native_id;
use gpui_base::Scrollbar;
use gpui_component::scroll::{ScrollableElement, ScrollbarAxis};
pub(crate) use rail::SessionRail;
use std::cmp::Reverse;

// Chromium stores line boxes in 1/64 px increments. Quantize 12px ×
// 1.45 once, then snap absolute row positions to avoid drift on long cards.
const PREVIEW_LINE: f32 = 17.390625;
const TASK_HEIGHT: f32 = 42. + PREVIEW_LINE;

pub(super) fn rank(t: &Value) -> i8 {
    if t.s("race_state") == "inactive" {
        return 5;
    }
    match status(t) {
        "waiting_for_approval" | "needs_input" => 0,
        "failed" | "interrupted" => 1,
        _ if unread(t) => 2,
        "running" if t.s("status") == "running" => 3,
        "queued" | "starting" | "running" => 4,
        _ => 5,
    }
}
pub(super) fn attention_order(t: &Value) -> (bool, i64) {
    let issue = rank(t) == 1;
    (
        issue,
        if issue {
            0
        } else {
            t["attention"]["since"].as_i64().unwrap_or(i64::MAX)
        },
    )
}

// Only turn boundaries affect recency. Streaming tokens and previews leave rows in place.
type SessionOrder = (i8, Reverse<i64>, i8);
fn session_order(t: &Value) -> SessionOrder {
    let timing = &t["timing"];
    let at = [
        &timing["finished_at"],
        &timing["waiting_since"],
        &t["attention"]["since"],
        &timing["last_response_at"],
        &timing["started_at"],
    ]
    .into_iter()
    .find_map(Value::as_i64)
    .unwrap_or_default();
    let rank = rank(t);
    (rank.min(2), Reverse(at), rank)
}

impl Board {
    pub(crate) fn topic_session(&self, topic: &Value) -> Option<&Value> {
        self.remaining_session(topic, &[])
    }
    fn remaining_session(&self, topic: &Value, removed: &[String]) -> Option<&Value> {
        let entry = topic.s("entry_task_id");
        self.tasks(topic.s("id"))
            .filter(|t| !removed.iter().any(|id| id == t.s("id")))
            .min_by_key(|t| {
                let rank = rank(t);
                let priority = match rank {
                    0 => t["attention"]["since"].as_i64().unwrap_or(i64::MAX),
                    5 => -t["timing"].n("finished_at"),
                    _ => -t["preview"].n("event_id"),
                };
                (
                    t.s("race_state") == "inactive",
                    rank,
                    rank == 5 && native_id(t.s("id")) != entry,
                    priority,
                )
            })
    }
}

// The comparison view closes on adoption. The entry badge still belongs
// to the task, including when reopened from the board or a search result.
pub(super) fn session_title(task: &Value, topic: &Value) -> (Option<usize>, String) {
    let entry = topic["races"].items().iter().find_map(|race| {
        let id = native_id(task.s("id"));
        race["roots"].items().iter().position(|root| {
            root.as_str()
                .is_some_and(|value| value == id || native_id(value) == id)
        })
    });
    (entry, session_heading(task, topic, entry))
}

pub(super) fn session_heading(task: &Value, topic: &Value, entry: Option<usize>) -> String {
    let name = title(task);
    if entry.is_none()
        && (name != topic.s("title") || native_id(task.s("id")) != topic.s("entry_task_id"))
    {
        return name.into();
    }
    let prompt = first(
        task.s("prompt_heading"),
        task.s("prompt").trim().lines().next().unwrap_or("").trim(),
    );
    if !prompt.is_empty() && !prompt.starts_with("Cala attachment: ") {
        return prompt.chars().take(64).collect();
    }
    let prefix = entry
        .map(|i| format!("{} · ", race::letter(i)))
        .unwrap_or_default();
    name.strip_prefix(&prefix).unwrap_or(name).to_owned()
}
fn parent(t: &Value) -> String {
    native_id(first(
        t.s("parent_task_id"),
        if t.yes("orchestrate") {
            ""
        } else {
            t.s("orchestration_id")
        },
    ))
}
/// The flat viewport stores only ids and depth. The board keeps the single
/// authoritative task, so a busy topic does not copy transcripts on scroll.
#[derive(Debug, PartialEq)]
pub(super) struct Row {
    key: String,
    round: Option<usize>,
    depth: usize,
    root: usize,
    count: usize,
    done: usize,
    closing: usize,
    pending: Option<String>,
    working: bool,
    has_children: bool,
}
#[derive(Default)]
struct Plan {
    rows: Vec<Row>,
    large: bool,
}
struct Node<'a> {
    key: String,
    round: Option<usize>,
    order: SessionOrder,
    parent: String,
    members: Vec<&'a Value>,
}
impl Plan {
    fn make(board: &Board, topic: &Value, expanded: &HashSet<String>, held: &[Row]) -> Self {
        let topic_id = topic.s("id");
        let races = topic["races"].items();
        let mut entries = HashMap::new();
        let mut rounds = HashSet::new();
        for (i, race) in races.iter().enumerate() {
            for root in race["roots"].items().iter().filter_map(Value::as_str) {
                entries.insert(native_id(root), i);
            }
        }
        let mut nodes = Vec::new();
        for t in board.tasks(topic_id) {
            let id = t.s("id");
            if let Some(&i) = entries.get(&native_id(id)) {
                if !rounds.insert(i) {
                    continue;
                }
                let race = &races[i];
                let round = board.round(topic, race);
                let winner = round
                    .groups
                    .iter()
                    .find(|g| native_id(g.root.s("id")) == race.s("decision"));
                let members = if round.decided {
                    Vec::new()
                } else {
                    round
                        .groups
                        .iter()
                        .flat_map(|g| g.members())
                        .collect::<Vec<_>>()
                };
                let mut order = if round.decided {
                    winner.map_or((2, Reverse(0), 5), |g| session_order(g.root))
                } else {
                    members
                        .iter()
                        .map(|t| session_order(t))
                        .fold((2, Reverse(0), 3), std::cmp::min)
                };
                if !round.decided
                    && race["needs_decision"]
                        .as_bool()
                        .unwrap_or(!round.pending && !race.yes("automatic"))
                {
                    order = (-1, order.1, -1);
                }
                nodes.push(Node {
                    key: round.key,
                    round: Some(i),
                    parent: native_id(race.s("commander")),
                    order,
                    members,
                });
            } else if t.s("race_state").is_empty() {
                nodes.push(Node {
                    key: id.into(),
                    round: None,
                    parent: parent(t),
                    order: session_order(t),
                    members: vec![t],
                });
            }
        }
        let parents = nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.round.is_none())
            .map(|(i, n)| (native_id(&n.key), i))
            .collect::<HashMap<_, _>>();
        let mut children = vec![Vec::new(); nodes.len()];
        let mut roots = Vec::new();
        for (i, n) in nodes.iter().enumerate() {
            if let Some(&p) = parents.get(&n.parent) {
                children[p].push(i)
            } else {
                roots.push(i)
            }
        }
        let large = roots.len() > 4 || children.iter().any(|v| v.len() > 4);
        // Propagate the highest priority descendant once, even for collapsed teams.
        let mut traversal = roots.clone();
        let mut cursor = 0;
        while cursor < traversal.len() {
            traversal.extend_from_slice(&children[traversal[cursor]]);
            cursor += 1;
        }
        for i in traversal.into_iter().rev() {
            for &child in &children[i] {
                nodes[i].order = nodes[i].order.min(nodes[child].order);
            }
            children[i].sort_by_key(|&j| nodes[j].order);
        }
        let order = held
            .iter()
            .enumerate()
            .map(|(i, row)| (&row.key, i))
            .collect::<HashMap<_, _>>();
        roots.sort_by_key(|&i| {
            (
                order.get(&nodes[i].key).copied().unwrap_or(usize::MAX),
                nodes[i].order,
            )
        });
        let mut rows = Vec::new();
        let mut pending = roots.into_iter().rev().map(|i| (i, 0)).collect::<Vec<_>>();
        let mut root = 0;
        while let Some((i, depth)) = pending.pop() {
            if depth == 0 {
                root = rows.len();
            }
            let n = &nodes[i];
            let sub = &children[i];
            let workers = sub.iter().flat_map(|&j| nodes[j].members.iter().copied());
            let attention = workers
                .clone()
                .filter(|t| rank(t) < 2)
                .min_by_key(|t| attention_order(t))
                .map(|t| t.s("id").to_owned());
            rows.push(Row {
                key: n.key.clone(),
                round: n.round,
                depth,
                root,
                closing: 0,
                pending: attention,
                has_children: !sub.is_empty(),
                working: workers
                    .clone()
                    .any(|t| matches!(status(t), "running" | "queued")),
                count: workers.clone().count(),
                done: workers.filter(|t| t.s("status") == "completed").count(),
            });
            if expanded.contains(&n.key) {
                pending.extend(sub.iter().rev().map(|&j| (j, depth + 1)))
            }
        }
        for i in 0..rows.len() {
            rows[i].closing = rows[i]
                .depth
                .saturating_sub(rows.get(i + 1).map_or(0, |r| r.depth))
        }
        Self { rows, large }
    }
}
pub(super) struct Stack {
    list: ListState,
    rows: Vec<Row>,
    hovered: bool,
}
impl Stack {
    fn held(&self) -> bool {
        let top = self.list.logical_scroll_top();
        self.hovered || top.item_ix > 0 || top.offset_in_item > px(0.)
    }
}
impl Cala {
    pub(crate) fn topic_rail_shows_device(&self) -> bool {
        self.session_rail_width() > 0.
            && self.main_chat().is_some_and(|chat| {
                let topic = self.board.topic(self.board.task(&chat.id).s("topic_id"));
                !topic["device"].s("name").is_empty()
            })
    }

    pub(super) fn refresh_stacks(&mut self) {
        self.stacks.retain(|k, _| !self.board.topic(k).is_null());
        for topic in self.board.data["topics"].items() {
            let id = topic.s("id");
            if self.board.tasks(id).nth(4).is_none() {
                self.stacks.remove(id);
                continue;
            }
            let held = self
                .stacks
                .get(id)
                .filter(|s| s.held())
                .map_or(&[][..], |s| s.rows.as_slice());
            let plan = Plan::make(&self.board, topic, &self.expanded, held);
            if !plan.large {
                self.stacks.remove(id);
                continue;
            }
            let s = self.stacks.entry(id.into()).or_insert_with(|| Stack {
                rows: Vec::new(),
                hovered: false,
                list: ListState::new(0, ListAlignment::Top, px(90.)),
            });
            let prefix = s
                .rows
                .iter()
                .zip(&plan.rows)
                .take_while(|(a, b)| a == b)
                .count();
            if prefix < s.rows.len() || prefix < plan.rows.len() {
                // Seed unseen rows too. The scrollbar must represent all
                // sessions before the first scroll, not just measured rows.
                if prefix == 0 && s.rows.is_empty() {
                    s.list
                        .reset_with_uniform_height(plan.rows.len(), px(TASK_HEIGHT));
                } else {
                    s.list
                        .splice(prefix..s.rows.len(), plan.rows.len() - prefix);
                    s.list.clone().with_uniform_item_height(px(TASK_HEIGHT));
                }
                s.rows = plan.rows;
            } else {
                s.list.remeasure()
            }
        }
    }
    fn subtree_toggle(&self, r: &Row, t: &Value, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let id = r.key.clone();
        let topic = t.s("topic_id").to_owned();
        let open = self.expanded.contains(&id);
        let tone = if let Some(task) = &r.pending {
            if rank(self.board.task(task)) == 1 {
                c.red
            } else {
                c.attention
            }
        } else if r.working {
            c.work
        } else if r.count > 0 && r.done == r.count {
            c.done
        } else {
            c.sub
        };
        let divider = open || r.pending.is_some();
        let working = !c.dark
            && (status(t) == "running"
                || (status(t) == "completed" && lane(self.board.topic(t.s("topic_id"))) == 1));
        action(format!("toggle-{id}"), cx, move |a, _, _| {
            a.toggle_expanded(&id, &topic)
        })
        .aria_expanded(open)
        .aria_label(format!("{} · {}", tr("subSessions"), title(t)))
        .w_full()
        .h(px(if divider { 34. } else { 33. }))
        .flex_none()
        .gap(px(6.))
        .pl(px(10.))
        .pr(px(12.))
        .border_t_1()
        .border_color(if working {
            c.work.opacity(0.12)
        } else {
            c.seam.opacity(0.52)
        })
        .when(divider, |v| v.border_b_1())
        .when(!divider, |v| {
            v.rounded_b(px(if r.depth > 0 { 7. } else { 9. }))
        })
        .bg(if working {
            c.work.opacity(0.045)
        } else {
            c.text.opacity(0.037)
        })
        .hover(move |v| {
            v.bg(if working {
                c.work.opacity(0.085)
            } else {
                c.text.opacity(0.07)
            })
        })
        .child(icon(
            "list-tree",
            13.,
            if r.working || r.pending.is_some() {
                tone
            } else {
                c.sub
            },
        ))
        .child(label(tr("subSessions"), ty::CONTROL_VALUE, c.text))
        .when(r.count > 0, |v| {
            v.child(
                row()
                    .gap(px(5.))
                    .h(px(20.))
                    .px(px(7.))
                    .rounded_full()
                    .bg(tone.opacity(0.14))
                    .child(div().size(px(5.)).rounded_full().bg(tone))
                    .child(
                        label(format!("{}/{}", r.done, r.count), ty::SESSION_COUNT, tone)
                            .font_features(tabular_numbers()),
                    ),
            )
        })
        .child(spacer())
        .child(icon(
            if open { "chevron-up" } else { "chevron-down" },
            15.,
            c.sub,
        ))
    }
    fn team_footer(&self, r: &Row, t: &Value, cx: &Cx) -> Div {
        let footer = col().child(self.subtree_toggle(r, t, cx));
        let Some(id) = r
            .pending
            .as_ref()
            .filter(|_| !self.expanded.contains(&r.key))
        else {
            return footer;
        };
        let task = self.board.task(id);
        let text = first(task["attention"].s("title"), title(task)).to_owned();
        let request = task["attention"]
            .get("request_id")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let id = id.clone();
        let c = self.colors;
        let tone = if rank(task) == 1 { c.red } else { c.attention };
        footer.child(
            action(format!("pending-{id}"), cx, move |a, w, cx| {
                a.view_activity(&id, request.clone(), true, w, cx)
            })
            .m(px(6.))
            .px(px(10.))
            .gap(px(8.))
            .h(px(34.))
            .rounded(px(7.))
            .border_1()
            .border_color(tone.opacity(0.18))
            .bg(c.card.blend(tone.opacity(0.09)))
            .hover(move |v| v.bg(c.card.blend(tone.opacity(0.16))))
            .child(icon("diamond", 14., tone))
            .child(label(text, ty::CONTROL_TITLE, tone).flex_1())
            .child(icon("arrow-right", 14., tone)),
        )
    }
    fn group_row(
        &self,
        topic: &Value,
        (index, rows): (usize, &[Row]),
        size: Size<f32>,
        multi: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let r = &rows[index];
        // Keep spacing inside the branch background, including in the virtual list.
        let gap = if index == 0 {
            0.
        } else if r.depth > rows[index - 1].depth {
            8.
        } else {
            6.
        };
        let mut container = col().flex_none().pt(px(gap));
        let c = self.colors;
        let depth = r.depth.min(4) as f32;
        if r.depth > 0 {
            // The parent can be offscreen. Continue its unread mark down the whole group.
            let parent = self.board.task(&rows[r.root].key);
            let (fill, edge, stripe) = if unread(parent) {
                let (fill, edge, stripe) = cards::unread_panel(c);
                (fill, edge, Some(stripe))
            } else {
                (c.weak, c.seam.opacity(0.52), None)
            };
            container = container
                .relative()
                .pl(px(depth * 26.))
                .pr(px(depth * 8.))
                .pb(px((r.closing.min(4) * 8) as f32))
                .bg(fill)
                .when_some(stripe, |v, stripe| v.shadow(vec![stripe]))
                .when(r.closing == r.depth, |v| v.rounded_b(px(9.)))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .border_l_1()
                        .border_r_1()
                        .when(r.closing == r.depth, |v| v.rounded_b(px(9.)).border_b_1())
                        .border_color(edge),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(depth * 26. - 10.))
                        .top_0()
                        .h(px(17. + gap))
                        .w(px(10.))
                        .border_l_1()
                        .border_b_1()
                        .rounded_bl(px(4.))
                        .border_color(c.seam),
                )
                .when(r.closing == 0, |v| {
                    v.child(
                        div()
                            .absolute()
                            .left(px(depth * 26. - 10.))
                            .top_0()
                            .bottom_0()
                            .w(px(1.))
                            .bg(c.seam),
                    )
                })
        }
        if let Some(i) = r.round {
            let race = &topic["races"][i];
            container.child(self.race_row(topic, race, size, w, cx).id(r.key.clone()))
        } else {
            let t = self.board.task(&r.key);
            container.child(self.task_row(
                t,
                if r.depth > 0 {
                    cards::TaskLabel::Child
                } else if multi
                    || r.has_children
                    || t.yes("orchestrate")
                    || title(t) != title(topic)
                {
                    cards::TaskLabel::Title
                } else {
                    cards::TaskLabel::Direct
                },
                r.has_children.then(|| self.team_footer(r, t, cx)),
                size.width,
                row_leading(w, PREVIEW_LINE, index),
                cx,
            ))
        }
    }
    pub(super) fn session_tree(
        &self,
        topic: &Value,
        total: usize,
        width: f32,
        height: f32,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let id = topic.s("id");
        if total == 0 && topic["races"].items().is_empty() {
            return col();
        }
        let c = self.colors;
        let Some(s) = self.stacks.get(id) else {
            // Small cards sort too. Hold their visible roots while a user is choosing a row.
            let state = (total > 1).then(|| {
                w.use_keyed_state(format!("session-order-{id}"), cx, |_, cx| {
                    (Vec::<Row>::new(), false, cx.focus_handle())
                })
            });
            let held = state
                .as_ref()
                .and_then(|s| {
                    let (rows, hovered, focus) = s.read(cx);
                    (*hovered || focus.contains_focused(w, cx)).then_some(rows.as_slice())
                })
                .unwrap_or_default();
            let plan = Plan::make(&self.board, topic, &self.expanded, held);
            let tree = col()
                .px(px(10.))
                .pb(px(8.))
                .children((0..plan.rows.len()).map(|i| {
                    self.group_row(
                        topic,
                        (i, &plan.rows),
                        size(width, height),
                        total > 1,
                        w,
                        cx,
                    )
                }));
            let Some(state) = state else { return tree };
            if state.read(cx).0 != plan.rows {
                state.update(cx, |s, _| s.0 = plan.rows);
            }
            let focus = state.read(cx).2.clone();
            return col().child(
                tree.id("session-tree")
                    .track_focus(&focus)
                    .on_hover(cx.listener(move |_, on: &bool, _, cx| {
                        state.update(cx, |s, _| s.1 = *on);
                        if !*on {
                            cx.notify()
                        }
                    })),
            );
        };
        let key = id.to_string();
        let focus = id.to_string();
        let target = id.to_string();
        let limit = (height * 0.4).min(320.);
        let mut cap = 0.;
        for row in &s.rows {
            cap += if row.round.is_some() {
                limit
            } else {
                let t = self.board.task(&row.key);
                let preview = if cards::task_summary(t).is_empty() {
                    40.
                } else {
                    TASK_HEIGHT
                };
                let metrics = if t["usage"]["total_tokens"].is_number()
                    || t["timing"]["elapsed_ms"].is_number()
                {
                    20.
                } else {
                    0.
                };
                let footer = if !row.has_children {
                    0.
                } else if self.expanded.contains(&row.key) {
                    34.
                } else if row.pending.is_some() {
                    34. + 46.
                } else {
                    33.
                };
                preview + metrics + footer
            };
            if cap >= limit {
                break;
            }
        }
        let pane = list(
            s.list.clone(),
            cx.processor(move |a, i: usize, w, cx| {
                let Some(s) = a.stacks.get(&key).filter(|s| i < s.rows.len()) else {
                    return div().into_any_element();
                };
                let topic = a.board.topic(&key);
                let tile = a.group_row(topic, (i, &s.rows), size(width, height), true, w, cx);
                // Keep the gutter outside the nested branch's own right/bottom insets.
                col()
                    .w_full()
                    .pr(px(scrollbar_gutter(cx)))
                    .child(tile)
                    .into_any_element()
            }),
        )
        .w_full()
        .h_full();
        let sessions = s.list.clone();
        let viewport =
            col()
                .id("stack")
                .relative()
                .mx(px(10.))
                .h(px(limit.min(cap + 2.)))
                .overflow_hidden()
                // GPUI lists handle the wheel without consuming it. Keep vertical
                // scrolling inside a long card, including momentum at either end.
                .on_scroll(move |event, _, cx| {
                    if event.delta.pixel_delta(px(1.)).y != px(0.)
                        && sessions.max_offset_for_scrollbar().y > px(0.)
                    {
                        cx.stop_propagation();
                    }
                })
                .on_hover(cx.listener(move |a, on: &bool, _, cx| {
                    if let Some(s) = a.stacks.get_mut(&focus) {
                        s.hovered = *on;
                        if !s.held() {
                            a.refresh_stacks();
                            cx.notify()
                        }
                    }
                }))
                .child(list_height_hint(&s.list, px(TASK_HEIGHT)))
                .child(pane)
                .when(s.list.logical_scroll_top().item_ix > 0, |v| {
                    v.child(div().absolute().top_0().left_0().right_0().h(px(14.)).bg(
                        linear_gradient(
                            180.,
                            linear_color_stop(c.card, 0.),
                            linear_color_stop(c.card.opacity(0.), 1.),
                        ),
                    ))
                })
                .when(s.list.is_scrolled_to_end() != Some(true), |v| {
                    v.child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .right_0()
                            .h(px(12.))
                            .bg(linear_gradient(
                                180.,
                                linear_color_stop(c.card.opacity(0.), 0.),
                                linear_color_stop(c.card, 1.),
                            )),
                    )
                });
        let bar = board::board_bar(Scrollbar::vertical(&s.list).id("session-scroll"))
            .styles(|style| style.thumb(|thumb| thumb.bg(c.seam)));
        col()
            .flex_none()
            .child(
                Scrollbar::bind_scroll_parent(
                    viewport,
                    std::rc::Rc::new(s.list.clone()),
                    ScrollbarAxis::Vertical,
                )
                .child(div().absolute().inset_0().child(bar)),
            )
            .child(
                action("directory", cx, move |a, w, cx| {
                    a.show(Panel::Directory(target.clone()), w, cx)
                })
                .aria_label(format!("{} {total}", tr("allSessions")))
                .h(px(34.))
                .mt(px(4.))
                .mb(px(10.))
                .mx(px(12.))
                .gap(px(8.))
                .px(px(8.))
                .rounded(px(9.))
                .bg(c.accent.opacity(0.08))
                .hover(move |s| s.bg(c.accent.opacity(0.14)))
                .child(icon("list", 15., c.accent))
                .font_weight(FontWeight::SEMIBOLD)
                .child(label(tr("allSessions"), ty::CONTROL, c.accent))
                .child(label(total.to_string(), ty::CONTROL, c.accent))
                .child(spacer())
                .child(icon("chevron-right", 15., c.accent)),
            )
    }
}

const FILTERS: [&str; 4] = ["all", "sessionsAttention", "boardWorking", "boardDone"];

// Unread completions sort ahead of running sessions, but remain in Done.
fn session_filter(rank: i8) -> usize {
    match rank {
        0 | 1 => 1,
        3 | 4 => 2,
        _ => 3,
    }
}

struct ResultRow {
    id: String,
    name: String,
    context: String,
    agent: String,
    filter: usize,
    order: SessionOrder,
    search: String,
}
impl ResultRow {
    fn style(&self, task: &Value, c: Colors) -> (&'static str, Hsla) {
        match self.filter {
            1 => ("diamond", c.attention),
            _ if status(task) == "running" => ("circle-dashed", c.work),
            _ if status(task) == "completed" => ("circle-check", c.done),
            _ => ("circle", c.sub),
        }
    }

    fn subtitle(&self, task: &Value) -> String {
        if self.context.is_empty() {
            cards::agent_info(task)
        } else if self.context.contains(&self.agent) {
            self.context.clone()
        } else {
            format!("{} · {}", self.agent, self.context)
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum DirectoryHost {
    Rail,
    Dialog,
}

impl DirectoryHost {
    fn directory(self, app: &mut Cala) -> Option<&mut Directory> {
        match self {
            Self::Rail => app.rail.directory.as_mut(),
            Self::Dialog => app.popup.directory.as_mut(),
        }
    }
}

pub(super) struct Directory {
    host: DirectoryHost,
    topic: String,
    field: Entity<InputState>,
    filter: usize,
    counts: [usize; FILTERS.len()],
    rows: Vec<ResultRow>,
    shown: Vec<usize>,
    active: usize,
    list: ListState,
}
impl Directory {
    fn new(host: DirectoryHost, topic: String, board: &Board, w: &mut Window, cx: &mut Cx) -> Self {
        let field = cx.new(|cx| InputState::new(w, cx).placeholder(tr("searchSessions")));
        cx.subscribe_in(&field, w, move |a, input, event, _, cx| {
            if matches!(event, InputEvent::Change)
                && let Some(d) = host.directory(a).filter(|d| d.field == *input)
            {
                d.filter(&input.read(cx).value(), None);
                cx.notify()
            }
        })
        .detach();
        let mut dir = Self {
            host,
            topic,
            field,
            filter: 0,
            counts: [0; FILTERS.len()],
            rows: Vec::new(),
            shown: Vec::new(),
            active: 0,
            list: ListState::new(0, ListAlignment::Top, px(216.)),
        };
        dir.index(board);
        dir.filter("", None);
        dir
    }

    fn current(&self) -> Option<&ResultRow> {
        self.shown.get(self.active).and_then(|&i| self.rows.get(i))
    }
    fn filter(&mut self, term: &str, focus: Option<&str>) {
        let term = term.trim().to_lowercase();
        self.shown.clear();
        self.active = 0;
        self.counts = [0; FILTERS.len()];
        for (i, r) in self.rows.iter().enumerate() {
            if !term.is_empty() && !r.search.contains(&term) {
                continue;
            }
            self.counts[0] += 1;
            self.counts[r.filter] += 1;
            if self.filter != 0 && self.filter != r.filter {
                continue;
            }
            if focus == Some(r.id.as_str()) {
                self.active = self.shown.len()
            }
            self.shown.push(i)
        }
        let height = match self.host {
            DirectoryHost::Rail => rail::ROW_HEIGHT + rail::ROW_GAP,
            DirectoryHost::Dialog => 54.,
        };
        self.list
            .reset_with_uniform_height(self.shown.len(), px(height));
        if focus.is_none() {
            self.list.scroll_to(ListOffset {
                item_ix: 0,
                offset_in_item: px(0.),
            })
        }
    }
    fn filters(&self, app: &Cala, w: &Window, cx: &Cx) -> Stateful<Div> {
        let c = app.colors;
        let host = self.host;
        let rail = host == DirectoryHost::Rail;
        let style = if rail { ty::META } else { ty::CONTROL };
        let names = FILTERS.map(|key| SharedString::from(tr(key)));
        let counts = self.counts.map(|n| SharedString::from(n.to_string()));
        let compact = rail && {
            let size = style.size();
            let mut style = w.text_style();
            style.font_weight = FontWeight::MEDIUM;
            style.font_features = tabular_numbers();
            let text_width: f32 = names
                .iter()
                .chain(&counts)
                .map(|s| {
                    let line =
                        w.text_system()
                            .shape_line(s.clone(), size, &[style.to_run(s.len())], None);
                    f32::from(line.width).ceil()
                })
                .sum();
            // Rail insets, three gaps, then padding and label/count gap per button.
            text_width + 16. + 3. * 4. + 4. * (12. + 4.) > app.session_rail_width()
        };
        let button = |i: usize| {
            let name = FILTERS[i];
            let active = i == self.filter;
            let tone = if !active {
                c.sub
            } else if rail {
                c.text
            } else {
                c.accent
            };
            action(name, cx, move |a, w, cx| {
                if let Some(d) = host.directory(a) {
                    d.filter = i;
                    d.filter(&d.field.read(cx).value(), None);
                    if !rail {
                        d.field.update(cx, |s, cx| s.focus(w, cx));
                    }
                }
            })
            .aria_selected(active)
            .gap(px(4.))
            .font_weight(FontWeight::MEDIUM)
            .when(rail, |v| {
                v.h(px(24.))
                    .flex_auto()
                    .justify_center()
                    .rounded(px(6.))
                    .when(active, |v| v.bg(c.selected))
                    .hover(move |s| s.bg(c.selected))
            })
            .when(!rail, |v| {
                v.h(px(44.))
                    .flex_none()
                    .px(px(8.))
                    .border_b_2()
                    .border_color(if active { tone } else { transparent_black() })
            })
            .when(compact, |v| {
                let (glyph, color) = [
                    ("list", tone),
                    ("diamond", c.attention),
                    ("circle-dashed", c.work),
                    ("circle-check", c.done),
                ][i];
                v.tool_label(names[i].clone())
                    .child(icon(glyph, 14., color))
            })
            .when(!compact, |v| {
                v.aria_label(names[i].clone())
                    .child(label(names[i].clone(), style, tone))
            })
            .child(
                label(counts[i].clone(), style, tone)
                    .font_features(tabular_numbers())
                    .when(rail && !compact, |v| v.opacity(0.72)),
            )
        };
        if rail {
            row()
                .id("rail-filters")
                .flex_none()
                .gap(px(4.))
                .children((0..FILTERS.len()).map(button))
        } else {
            row()
                .id("directory-filters")
                .flex_none()
                .h(px(45.))
                .mx(px(20.))
                .overflow_x_scroll()
                .gap(px(12.))
                .border_b_1()
                .border_color(c.line)
                .children((0..FILTERS.len()).map(button))
        }
    }

    fn index(&mut self, board: &Board) {
        let topic = board.topic(&self.topic);
        let mut entries = HashMap::new();
        for race in topic["races"].items() {
            let label = match race.s("kind") {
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
            let round = board.round(topic, race);
            for (i, group) in round.groups.iter().enumerate() {
                let path = format!("{label} / {}", race::letter(i));
                for (j, t) in group.members().enumerate() {
                    entries.insert(t.s("id"), (path.clone(), (j == 0).then_some(i)));
                }
            }
        }
        let host = owner(&self.topic);
        self.rows = board
            .tasks(&self.topic)
            .map(|t| {
                let s = &t["session"];
                let config = &s["effective_config"];
                let agent = agent_name(first(config.s("agent"), s.s("agent"))).to_string();
                let order = session_order(t);
                let filter = session_filter(order.2);
                let entry = entries.get(t.s("id"));
                let name = session_heading(t, topic, entry.and_then(|e| e.1));
                let mut context = Vec::new();
                if let Some((path, _)) = entry {
                    context.push(path.clone())
                }
                let parent = parent(t);
                if !parent.is_empty() {
                    context.push(title(board.task(&forms::qualified(&host, &parent))).into())
                } else if entry.is_none() && t.yes("orchestrate") {
                    context.push(tr("collaborate"))
                }
                let model = cards::model_effort(t);
                if !model.is_empty() {
                    context.push(model)
                }
                let context = context.join(" · ");
                let search = format!("{name} {context} {} {}", cards::agent_info(t), title(t))
                    .to_lowercase();
                ResultRow {
                    id: t.s("id").into(),
                    name,
                    context,
                    agent,
                    order,
                    filter,
                    search,
                }
            })
            .collect();
        self.rows.sort_by_key(|r| r.order)
    }
}
impl Cala {
    pub(super) fn directory_state(&self, state: &mut Value) {
        if let Some(d) = &self.rail.directory {
            state["rail_filter"] = json!(d.filter);
            state["rail_results"] = json!(d.shown.len());
            state["rail_done"] = json!(d.counts[3]);
        }
        state["directory"] = json!(self.popup.directory.is_some());
        if let Some(v) = &self.popup.directory {
            state["directory_rows"] = json!(v.shown.len());
            state["directory_selected"] = json!(v.active);
            state["directory_filter"] = json!(v.filter);
            state["directory_top"] = json!(v.list.logical_scroll_top().item_ix);
        }
        state["stack_offset"] = json!(
            self.stacks
                .values()
                .map(|s| s.list.logical_scroll_top().item_ix)
                .max()
                .unwrap_or(0)
        )
    }
    pub(super) fn open_directory(&mut self, topic: String, w: &mut Window, cx: &mut Cx) {
        let dir = Directory::new(DirectoryHost::Dialog, topic, &self.board, w, cx);
        dir.field.update(cx, |s, cx| s.focus(w, cx));
        self.popup.directory = Some(dir);
    }
    pub(super) fn refresh_directory(&mut self, w: &mut Window, cx: &mut Cx) {
        self.refresh_topic_rail(w, cx);
        if let Some(v) = &mut self.popup.directory {
            if self.board.topic(&v.topic).is_null() {
                self.dismiss(w, cx);
                return;
            }
            let id = v.current().map(|r| r.id.clone());
            v.index(&self.board);
            v.filter(&v.field.read(cx).value(), id.as_deref())
        }
    }
    fn choose_directory(&mut self, i: usize, full: bool, w: &mut Window, cx: &mut Cx) {
        let Some(d) = &self.popup.directory else {
            return;
        };
        let Some(&r) = d.shown.get(i) else { return };
        let task = d.rows[r].id.clone();
        self.open_session(&task, full, w, cx)
    }
    pub(super) fn directory_key(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Cx) -> bool {
        let Some(v) = &mut self.popup.directory else {
            return false;
        };
        if v.field.read(cx).is_composing() {
            return false;
        }
        let count = v.shown.len();
        if count == 0 {
            return false;
        }
        match k.key.as_str() {
            "up" => v.active = (v.active + count - 1) % count,
            "down" => v.active = (v.active + 1) % count,
            "enter" => {
                let i = v.active;
                self.choose_directory(i, false, w, cx);
                return true;
            }
            _ => return false,
        }
        v.list.scroll_to_reveal_item(v.active);
        true
    }
    fn directory_row(&self, i: usize, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let v = self.popup.directory.as_ref().unwrap();
        let r = &v.rows[v.shown[i]];
        let task = self.board.task(&r.id);
        let (glyph, tone) = r.style(task, c);
        let caption = if r.filter == 1 {
            if task["attention"].s("kind") == "unknown" {
                tr("pendingVerification")
            } else {
                related::task_state(task)
            }
        } else {
            r.agent.clone()
        };
        row()
            .id(("session", i))
            .role(gpui::Role::ListBoxOption)
            .aria_label(format!("{} · {}", r.name, caption))
            .aria_selected(i == v.active)
            .when(i == v.active, |s| s.aria_active_descendant())
            .cursor_pointer()
            .w_full()
            .h(px(54.))
            .gap(px(10.))
            .px(px(8.))
            .rounded(px(10.))
            .on_click(cx.listener(move |a, event: &ClickEvent, w, cx| {
                a.choose_directory(i, a.prefs.clicked("fullscreen", &event.modifiers()), w, cx);
                cx.stop_propagation()
            }))
            .when(i == v.active, |x| x.bg(c.selected))
            .hover(move |x| x.bg(c.selected))
            .child(icon(glyph, 15., tone))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .child(label(r.name.clone(), ty::LIST_NAME, c.text))
                    .when(!r.context.is_empty(), |v| {
                        v.child(label(r.context.clone(), ty::LIST_DETAIL, c.sub))
                    }),
            )
            .child(
                label(
                    caption,
                    ty::CONTROL,
                    if r.filter == 1 { tone } else { c.sub },
                )
                .max_w(relative(0.35)),
            )
    }
    pub(super) fn directory_view(&self, w: &Window, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let v = self.popup.directory.as_ref().unwrap();
        let active = v.field.focus_handle(cx).is_focused(w);
        let head = row()
            .h(px(52.))
            .flex_none()
            .mx(px(20.))
            .pt(px(4.))
            .gap(px(12.))
            .child(
                label(
                    title(self.board.topic(&v.topic)).to_owned(),
                    ty::SECTION,
                    c.text,
                )
                .flex_1(),
            )
            .child(
                tool("dismiss", "x", c, cx, Self::back)
                    .tool_label(tr("close"))
                    .mr(px(-6.))
                    .size(px(32.)),
            );
        let search = row()
            .h(px(38.))
            .mx(px(20.))
            .pl(px(11.))
            .pr(px(4.))
            .bg(c.weak)
            .flex_none()
            .rounded(px(10.))
            .border_1()
            .border_color(if active { c.accent } else { c.seam })
            .child(icon("search", 16., c.sub))
            .child(
                Input::new(&v.field)
                    .aria_label(tr("searchSessions"))
                    .flex_1()
                    .text_size(ty::BODY.size())
                    .appearance(false)
                    .focus_bordered(false)
                    .bordered(false)
                    .cleanable(true),
            );
        let tabs = v.filters(self, w, cx);
        let results = col()
            .id("session-results")
            .role(gpui::Role::ListBox)
            .aria_label(tr("allSessions"))
            .flex_1()
            .relative()
            .pt(px(6.))
            .pl(px(12.))
            .pr(px(23.))
            .pb(px(10.))
            .when(!v.shown.is_empty(), |x| {
                x.child(
                    list(
                        v.list.clone(),
                        cx.processor(|a, i: usize, _, cx| {
                            a.directory_row(i, cx).into_any_element()
                        }),
                    )
                    .flex_1()
                    .w_full(),
                )
                .vertical_scrollbar(&v.list)
            })
            .when(v.shown.is_empty(), |x| {
                x.items_center()
                    .pt(px(41.))
                    .child(label(tr("noResults"), ty::BODY, c.sub))
            });
        dialog("session-directory", 470., c)
            .h((w.viewport_size().height * 0.85).min(px(520.)))
            .bg(c.card)
            .child(head)
            .child(search)
            .child(tabs)
            .child(results)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn a_chosen_entry_keeps_its_badge_without_repeating_the_prefix() {
        let topic = json!({"title":"Topic","races":[{"roots":["one","two"],"decision":"two"}]});
        let mut t = json!({"id":"[\"host\",\"two\"]","title":"B · Check the diff"});
        assert_eq!(
            session_title(&t, &topic),
            (Some(1), "Check the diff".to_owned())
        );
        t["prompt_heading"] = json!("核对金额");
        assert_eq!(session_title(&t, &topic), (Some(1), "核对金额".to_owned()));
        t["id"] = json!("child");
        assert_eq!(
            session_title(&t, &topic),
            (None, "B · Check the diff".to_owned())
        );
    }

    #[test]
    fn the_highest_priority_child_lifts_its_team_but_preserves_a_held_order() {
        let mut tasks = (0..6)
            .map(|i| json!({"id":format!("t{i}"),"topic_id":"topic","status":"completed"}))
            .collect::<Vec<_>>();
        tasks.push(
            json!({"id":"urgent","parent_task_id":"t4","topic_id":"topic","status":"needs_input"}),
        );
        let board = Board::index(json!({"topics":[{"id":"topic"}],"tasks":tasks}));
        let open = HashSet::from(["t4".into()]);
        let mut p = Plan::make(&board, board.topic("topic"), &open, &[]);
        assert!(p.large);
        assert_eq!(p.rows[0].key, "t4");
        assert_eq!(p.rows[1].key, "urgent");
        assert_eq!(p.rows[1].root, 0);
        assert_eq!(p.rows[2].root, 2);
        p.rows.swap(0, 5);
        let held = Plan::make(&board, board.topic("topic"), &open, &p.rows);
        assert_eq!(held.rows[0].key, p.rows[0].key);
    }

    #[test]
    fn recency_orders_small_trees_without_reordering_on_tool_progress() {
        let board = Board::index(json!({"topics":[{"id":"t"}],"tasks":[
            {"id":"peer","topic_id":"t","status":"completed","timing":{"finished_at":300},"unread_event":5},
            {"id":"parent","topic_id":"t","status":"completed","timing":{"finished_at":100}},
            {"id":"old","topic_id":"t","parent_task_id":"parent","status":"running","timing":{"last_response_at":200},"preview":{"event_id":999}},
            {"id":"new","topic_id":"t","parent_task_id":"parent","status":"completed","timing":{"finished_at":400}},
            {"id":"question","topic_id":"t","status":"needs_input"}
        ]}));
        let plan = Plan::make(
            &board,
            board.topic("t"),
            &HashSet::from(["parent".into()]),
            &[],
        );
        assert!(!plan.large);
        assert_eq!(
            plan.rows.iter().map(|r| r.key.as_str()).collect::<Vec<_>>(),
            ["question", "parent", "new", "old", "peer"]
        );
        let parent = &plan.rows[1];
        assert!(parent.working && parent.has_children);
        assert_eq!((parent.done, parent.count), (1, 2));
        assert!(!plan.rows[2].has_children);
    }

    #[test]
    fn session_filters_follow_effective_state_even_when_unread_or_inactive() {
        for (task, expected) in [
            (json!({"status":"completed","unread_event":1}), "boardDone"),
            (
                json!({"status":"failed","attention":{"kind":"issue","dismissed":true}}),
                "boardDone",
            ),
            (
                json!({"status":"needs_input","race_state":"inactive"}),
                "boardDone",
            ),
            (json!({"status":"running"}), "boardWorking"),
            (json!({"status":"queued"}), "boardWorking"),
            (
                json!({"status":"completed","attention":{"kind":"checking"}}),
                "boardWorking",
            ),
            (
                json!({"status":"completed","attention":{"kind":"reply"}}),
                "sessionsAttention",
            ),
            (json!({"status":"interrupted"}), "sessionsAttention"),
        ] {
            assert_eq!(
                FILTERS[session_filter(session_order(&task).2)],
                expected,
                "{task}"
            );
        }
    }

    #[test]
    fn fullscreen_ignores_inactive_entries_and_opens_oldest_request_first() {
        let board = Board::index(
            json!({"topics":[{"id":"t"},{"id":"done","entry_task_id":"entry"}],"tasks":[
                {"id":"inactive","topic_id":"t","race_state":"inactive","status":"waiting_for_approval"},
                {"id":"late","topic_id":"t","status":"needs_input","attention":{"since":40}},
                {"id":"early","topic_id":"t","status":"waiting_for_approval","attention":{"since":10}},
                {"id":"recent","topic_id":"done","status":"completed","timing":{"finished_at":90}},
                {"id":"entry","topic_id":"done","status":"completed","timing":{"finished_at":50}}
            ]}),
        );
        assert_eq!(
            board.topic_session(board.topic("t")).unwrap().s("id"),
            "early"
        );
        assert_eq!(
            board.topic_session(board.topic("done")).unwrap().s("id"),
            "entry"
        );
    }
}
