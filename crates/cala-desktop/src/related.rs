//! Team navigation and child-session events have distinct lifetimes. Returning
//! to an ancestor pops intermediate visits instead of growing a cycle.
use super::*;
use session::Chat;
use transcript::Message;
mod native;

#[derive(Default)]
pub(crate) struct Related {
    native: HashMap<i64, native::Group>,
    inspector: Option<native::Inspector>,
    pub(crate) path: Vec<String>,
    team_open: bool,
    children: HashMap<i64, bool>,
}
pub(super) fn task_state(task: &Value) -> String {
    let key = match task.s("status") {
        "queued" => "spaceQueued",
        "running" => "running",
        "completed" => "boardDone",
        "failed" => "taskFailed",
        "interrupted" => "interrupted",
        "waiting_for_approval" => "pendingApproval",
        "needs_input" => "pendingInput",
        "cancelled" => "cancelled",
        other => return other.into(),
    };
    tr(key)
}

impl Cala {
    pub(super) fn related_state(&self, state: &mut Value) {
        if let Some(ch) = &self.chat {
            let t = self.board.task(&ch.id);
            state["commander"] = json!(t.yes("orchestrate"));
            state["team_open"] = json!(ch.related.team_open);
            state["related"] = json!(ch.related.path.len());
            state["child_events"] = json!(
                ch.transcript
                    .rows
                    .iter()
                    .filter(|m| m.role == transcript::Role::Children)
                    .count()
            );
        }
    }
    pub(crate) fn open_relative(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = self.chat.as_mut() else { return };
        if id == ch.id {
            return;
        }
        let mut path = std::mem::take(&mut ch.related.path);
        if let Some(i) = path.iter().position(|p| p == id) {
            path.truncate(i)
        } else {
            path.push(ch.id.clone())
        }
        self.open_session(id, false, w, cx);
        if let Some(ch) = &mut self.chat {
            ch.related.path = path
        }
    }
    pub(crate) fn leave_session(&mut self, w: &mut Window, cx: &mut Cx) {
        if let Some(id) = self
            .chat
            .as_ref()
            .and_then(|ch| ch.related.path.last())
            .cloned()
        {
            self.open_relative(&id, w, cx)
        } else {
            self.slide_session(true, cx);
            self.session_origin
                .as_ref()
                .map_or(&self.focus, |(_, handle)| handle)
                .focus(w, cx)
        }
    }
    pub(super) fn delegations(&self, ch: &Chat, cx: &Cx) -> Option<Div> {
        let task = self.board.task(&ch.id);
        let team = task.s("orchestration_id");
        if team.is_empty() {
            return None;
        }
        let tasks = || {
            self.board
                .tasks(task.s("topic_id"))
                .filter(|t| t.s("orchestration_id") == team)
        };
        let workers = tasks().filter(|t| !t.yes("orchestrate")).count();
        if workers == 0 {
            return None;
        }
        let c = self.colors;
        let open = ch.related.team_open;
        let mut panel = col()
            .px(px(20.))
            .py(px(12.))
            .border_b_1()
            .border_color(c.seam)
            .flex_none()
            .child(
                action("team-toggle", cx, |a, _, _| {
                    if let Some(ch) = a.chat.as_mut() {
                        ch.related.team_open = !ch.related.team_open
                    }
                })
                .h(px(20.))
                .gap(px(8.))
                .child(icon("users-round", 15., c.text))
                .child(label(tr("teamTasks"), 12., c.text))
                .child(
                    label(workers.to_string(), 11., c.sub)
                        .line_height(px(20.))
                        .h(px(20.))
                        .px(px(8.))
                        .bg(c.weak)
                        .rounded_full(),
                )
                .child(spacer())
                .child(icon(
                    if open { "chevron-up" } else { "chevron-down" },
                    14.,
                    c.text,
                )),
            );
        if open {
            let mut rows = col().id("team-rows").overflow_y_scroll().max_h(px(232.));
            for t in tasks()
                .filter(|t| t.yes("orchestrate"))
                .chain(tasks().filter(|t| !t.yes("orchestrate")))
            {
                let id = t.s("id").to_owned();
                let current = id == ch.id;
                let commander = t.yes("orchestrate");
                rows = rows.child(
                    action(format!("member-{id}"), cx, move |a, w, cx| {
                        a.open_relative(&id, w, cx)
                    })
                    .flex_none()
                    .min_h(px(if commander { 39. } else { 38. }))
                    .py(px(10.))
                    .gap(px(6.))
                    .when(current, |b| b.tab_stop(false).cursor_default())
                    .when(!current, |b| b.rounded(px(6.)).hover(move |v| v.bg(c.weak)))
                    .when(commander, |v| {
                        v.child(
                            label(tr("commanderRole"), 10., c.sub)
                                .rounded(px(5.))
                                .px(px(4.))
                                .line_height(px(18.))
                                .bg(c.selected),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .text_color(c.text)
                            .when(current, |v| v.font_weight(FontWeight::BOLD))
                            .child(title(t).to_owned()),
                    )
                    .child(
                        label(task_state(t), 10., c.text)
                            .flex_none()
                            .when(current, |v| v.font_weight(FontWeight::BOLD)),
                    ),
                );
            }
            panel = panel.child(rows)
        }
        Some(panel)
    }
    pub(super) fn children_view(&self, ch: &Chat, m: &Message, i: usize, cx: &Cx) -> Div {
        let c = self.colors;
        let event = m.event;
        let tasks = m
            .attachments
            .iter()
            .map(|id| self.board.task(&forms::qualified(&owner(&ch.id), id)))
            .filter(|t| !t.is_null())
            .collect::<Vec<_>>();
        let total = m.attachments.len();
        let complete = tasks.iter().filter(|t| status(t) == "completed").count();
        let open = total == 1
            || ch
                .related
                .children
                .get(&event)
                .copied()
                .unwrap_or(complete != total);
        let mut body = col()
            .w_full()
            .border_t_1()
            .border_b_1()
            .border_color(c.seam);
        if total > 1 {
            body = body.child(
                action(("related", i), cx, move |a, _, _| {
                    if let Some(ch) = a.chat.as_mut() {
                        ch.related.children.insert(event, !open);
                        ch.list.remeasure_items(i..i + 1)
                    }
                })
                .h(px(44.))
                .px(px(8.))
                .gap(px(8.))
                .rounded(px(8.))
                .hover(move |v| v.bg(c.selected))
                .child(strong(tr("collaborate"), 13., c.text))
                .child(label(format!("{complete}/{total}"), 13., c.sub).flex_1())
                .child(icon(
                    if open {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    15.,
                    c.sub,
                )),
            )
        }
        if !open {
            return body;
        }
        let mut rows = col()
            .id(("children", i))
            .max_h(px(220.))
            .overflow_y_scroll();
        if tasks.is_empty() {
            rows = rows.child(label(format!("{}…", tr("collaborate")), 13., c.sub).p(px(8.)))
        }
        for t in tasks {
            let agent = t["session"].s("agent");
            let id = t.s("id").to_owned();
            let (_, _, tone) = cards::task_style(t, c);
            let selected = self.child_chat().is_some_and(|ch| ch.id == id);
            rows = rows.child(
                action(format!("child-{id}"), cx, move |a, w, cx| {
                    a.open_child(&id, w, cx)
                })
                .aria_label(format!("{} · {}", tr("collaborate"), title(t)))
                .when(selected, |v| v.bg(c.selected))
                .flex_none()
                .h(px(44.))
                .px(px(8.))
                .gap(px(8.))
                .rounded(px(8.))
                .hover(move |s| s.bg(c.selected))
                .child(agent_mark(agent, 16., c))
                .child(strong(agent_name(agent).to_owned(), 13., c.text).flex_none())
                .child(label(title(t).to_owned(), 13., c.sub).flex_1())
                .child(label(task_state(t), 11., tone))
                .child(icon("chevron-right", 14., c.sub)),
            );
        }
        body.child(rows)
    }
}
