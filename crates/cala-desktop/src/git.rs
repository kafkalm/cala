use super::*;
mod deletion;
pub(super) use deletion::SessionDelete;

#[derive(Clone)]
enum Command {
    Reminder(Value),
    Fork,
    Delete,
    Changes(String),
    Git(String),
}
struct OptionRow {
    label: String,
    icon: &'static str,
    command: Command,
    enabled: bool,
}
struct Scope {
    task: String,
    title: String,
    running: usize,
    items: Vec<OptionRow>,
}
fn reminder(task: &Value) -> Option<Value> {
    let review = &task["attention"];
    if task.s("race_state") == "inactive" {
        return None;
    }
    let id = &review["id"];
    match (task.s("status"), review.s("kind")) {
        ("failed" | "interrupted", "issue") | ("completed", "reply" | "unknown")
            if !id.is_null() =>
        {
            Some(json!({"review":id,"dismissed":!review.yes("dismissed")}))
        }
        ("completed", "" | "checking") if task.n("completed_event") != 0 => {
            Some(json!({"completed_event":task["completed_event"]}))
        }
        _ => None,
    }
}
impl Scope {
    fn new(b: &Board, id: &str, whole: bool) -> Self {
        let topic = if whole {
            b.topic(id)
        } else {
            b.topic(b.task(id).s("topic_id"))
        };
        let git = &topic["git"];
        let shared = activity::shared_sessions(b, topic);
        let known = !matches!(git.s("state"), "" | "checking" | "unknown");
        let finished = || {
            shared
                .iter()
                .copied()
                .filter(|t| known && t.s("status") == "completed")
        };
        let receiver = if whole {
            finished()
                .max_by_key(|t| t["timing"].n("finished_at"))
                .unwrap_or(&Value::Null)
        } else {
            b.task(id)
        };
        let running = if whole {
            shared.iter().filter(|t| t.s("status") == "running").count()
        } else {
            0
        };
        let online = topic["device"].s("state") != "offline";
        let mut items = Vec::new();
        let mut add = |icon, label: String, command, enabled| {
            items.push(OptionRow {
                icon,
                label,
                command,
                enabled,
            })
        };
        let task = receiver.s("id").to_string();
        if !whole {
            if let Some(change) = reminder(receiver) {
                let key = if !change.yes("dismissed") {
                    "addNeedsYou"
                } else if receiver["attention"].s("kind") == "issue" {
                    "markAsHandled"
                } else {
                    "noReplyNeeded"
                };
                add("diamond", tr(key), Command::Reminder(change), true);
            }
            add(
                "git-fork",
                tr("forkSession"),
                Command::Fork,
                online
                    && receiver.s("status") == "completed"
                    && receiver.s("race_state") != "inactive",
            );
        }
        if whole
            || receiver.s("race_state") == "candidate"
            || !receiver.s("parent_task_id").is_empty() && !receiver.s("fork_from").is_empty()
        {
            add(
                "file-diff",
                tr(if whole {
                    "gitViewChanges"
                } else {
                    "gitViewWorkspaceChanges"
                }),
                Command::Changes(id.into()),
                true,
            )
        }
        if git.s("state") != "merged" && finished().any(|t| t.s("id") == task) {
            let dirty = git.s("state") == "dirty";
            let local = git.yes("local");
            let branch = tr("gitDefaultBranch");
            let branch = first(git.s("target"), &branch);
            let mut command = |icon, key, merge| {
                let label = tr(key).replace("{branch}", branch);
                let scope = tr(if whole {
                    "gitTopicScope"
                } else {
                    "gitSessionScope"
                });
                let mut prompt = format!("{scope}\n{label}");
                if whole && merge {
                    prompt.push('\n');
                    prompt.push_str(&tr("gitTopicIntegration"));
                }
                add(icon, label, Command::Git(prompt), online)
            };
            if dirty {
                command("git-commit-horizontal", "gitCommit", false)
            }
            if !local {
                command(
                    "arrow-up-from-line",
                    if dirty {
                        "gitCommitBranch"
                    } else {
                        "gitPushBranch"
                    },
                    false,
                )
            }
            command(
                "git-merge",
                if local {
                    "gitMergeLocal"
                } else if dirty {
                    "gitCommitTarget"
                } else {
                    "gitPushTarget"
                },
                true,
            );
        }
        if !whole && deletion::scope(b, receiver).is_some() {
            add("trash", tr("deleteSession"), Command::Delete, true);
        }
        Self {
            task,
            title: title(if receiver.is_null() { topic } else { receiver }).into(),
            running,
            items,
        }
    }
    fn next(&self, i: Option<usize>, back: bool) -> Option<usize> {
        let n = self.items.len();
        let start = i.unwrap_or(if back { 0 } else { n - 1 });
        (1..=n)
            .map(|d| {
                if back {
                    (start + n - d) % n
                } else {
                    (start + d) % n
                }
            })
            .find(|&ix| self.items[ix].enabled)
    }
}

#[derive(Clone)]
pub(super) struct ReviewDrag {
    task: String,
    change: Value,
    title: String,
    colors: Colors,
}
impl Render for ReviewDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let c = self.colors;
        row()
            .bg(c.card)
            .border_1()
            .border_color(c.seam)
            .max_w(px(340.))
            .rounded(px(12.))
            .p(px(15.))
            .shadow_lg()
            .gap(px(9.))
            .child(icon(
                if self.change.yes("dismissed") {
                    "circle-check"
                } else {
                    "diamond"
                },
                15.,
                c.sub,
            ))
            .child(strong(self.title.clone(), 14., c.text))
    }
}
impl Cala {
    pub(super) fn task_context(&self, element: Stateful<Div>, t: &Value, cx: &Cx) -> Stateful<Div> {
        let id = t.s("id").to_owned();
        let bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::default()));
        let capture = bounds.clone();
        let element = element
            .relative()
            .child(
                canvas(move |b, _, _| capture.set(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |a, _, w, cx| {
                    cx.stop_propagation();
                    a.popup.trigger = bounds.get();
                    a.show(Panel::Task(id.clone()), w, cx)
                }),
            );
        if let Some(change) = reminder(t)
            && self.board.topic(t.s("topic_id"))["device"].s("state") != "offline"
        {
            let drag = ReviewDrag {
                task: t.s("id").to_owned(),
                change,
                title: title(t).to_string(),
                colors: self.colors,
            };
            element.on_drag(drag, |d, _, _, cx| cx.new(|_| d.clone()))
        } else {
            element
        }
    }
    pub(super) fn review_lane(&self, lane: Div, index: usize, cx: &Cx) -> Stateful<Div> {
        let lane = lane.id(("lane", index));
        if index == 1 {
            return lane;
        }
        let done = index == 2;
        let tone = self.colors.lane(index);
        lane.drag_over::<ReviewDrag>(move |s, d, _, _| {
            if d.change.yes("dismissed") == done {
                s.border_color(tone)
            } else {
                s
            }
        })
        .on_drop(cx.listener(move |a, d: &ReviewDrag, w, cx| {
            if d.change.yes("dismissed") == done
                && reminder(a.board.task(&d.task)).as_ref() == Some(&d.change)
            {
                a.review(&d.task, w, cx)
            }
        }))
    }
    fn choose_git(&mut self, task: &str, command: Command, w: &mut Window, cx: &mut Cx) {
        if self.busy {
            return;
        }
        match command {
            Command::Reminder(change) => self.task_action(task, "reply-review", change, w, cx),
            Command::Delete => self.begin_session_delete(task, w, cx),
            Command::Fork => {
                let topic = self.board.task(task).s("topic_id").to_owned();
                self.fork_task(&topic, task, w, cx)
            }
            Command::Changes(id) => self.show(Panel::Changes(id), w, cx),
            Command::Git(prompt) => self.task_action(
                task,
                "reply",
                json!({"prompt":prompt,"expected_idle":true}),
                w,
                cx,
            ),
        }
    }
    pub(super) fn git_key(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Cx) -> bool {
        let Some(Panel::Task(id) | Panel::Git(id)) = &self.panel else {
            return false;
        };
        let s = Scope::new(&self.board, id, matches!(self.panel, Some(Panel::Git(_))));
        let option = self.popup.option;
        self.popup.option = match k.key.as_str() {
            "up" | "down" => s.next(option, k.key == "up"),
            "home" | "end" => s.next(None, k.key == "end"),
            "enter" | "space" => {
                if let Some(row) = option.and_then(|i| s.items.get(i)).filter(|r| r.enabled) {
                    self.choose_git(&s.task, row.command.clone(), w, cx)
                }
                return true;
            }
            _ => return false,
        };
        true
    }
    pub(super) fn git_menu(&self, id: &str, whole: bool, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let s = Scope::new(&self.board, id, whole);
        let mut v = popup("git-options", 208., c)
            .max_w(px(208.))
            .rounded(px(10.))
            .p(px(4.))
            .gap_0()
            .child(
                row()
                    .gap(px(6.))
                    .h(px(26.))
                    .px(px(8.))
                    .flex_none()
                    .child(
                        label(
                            tr(if whole {
                                "gitWholeTopic"
                            } else {
                                "gitThisSession"
                            }),
                            11.,
                            c.text,
                        )
                        .font_weight(FontWeight::MEDIUM)
                        .flex_none(),
                    )
                    .when(whole, |v| v.child(icon("arrow-right", 12., c.sub)))
                    .child(label(s.title, 11., c.sub)),
            )
            .when(s.running > 0, |v| {
                v.child(
                    label(
                        tr("gitRunning").replace("{count}", &s.running.to_string()),
                        11.,
                        c.sub,
                    )
                    .px(px(8.))
                    .py(px(6.)),
                )
            });
        let mut rules = false;
        for (i, item) in s.items.into_iter().enumerate() {
            let destructive = matches!(item.command, Command::Delete);
            let tint = if destructive { c.red } else { c.text };
            if destructive || !rules && matches!(item.command, Command::Git(_)) {
                rules = true;
                v = v.child(separator(c).w_auto().mx(px(6.)).my(px(4.)))
            }
            let task = s.task.clone();
            let enabled = item.enabled && !self.busy;
            v = v.child(
                action(("command", i), cx, move |a, w, cx| {
                    if enabled {
                        a.choose_git(&task, item.command.clone(), w, cx)
                    }
                })
                .aria_label(item.label.clone())
                .h(px(36.))
                .rounded(px(6.))
                .px(px(10.))
                .flex_none()
                .gap(px(10.))
                .when(self.popup.option == Some(i), |v| v.bg(c.selected))
                .when(enabled, |v| v.hover(move |h| h.bg(c.selected)))
                .when(!enabled, |v| {
                    v.tab_stop(false).opacity(0.5).cursor_default()
                })
                .child(icon(item.icon, 15., tint))
                .child(label(item.label, 12., tint)),
            )
        }
        if !self.error.is_empty() {
            v = v.child(
                label(self.error.clone(), 11., c.red)
                    .whitespace_normal()
                    .p(px(8.)),
            )
        }
        v
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn no_reminder_for_real_approval_or_unselected_race() {
        assert!(
            reminder(&json!({"status":"waiting_for_approval","attention":{"kind":"approval"}}))
                .is_none()
        );
        assert!(
            reminder(&json!({"status":"completed","race_state":"inactive","completed_event":24}))
                .is_none()
        );
        assert_eq!(
            reminder(&json!({"status":"completed","completed_event":24})),
            Some(json!({"completed_event":24}))
        );
        assert_eq!(
            reminder(
                &json!({"status":"failed","attention":{"kind":"issue","id":"i","dismissed":false}})
            ),
            Some(json!({"review":"i","dismissed":true}))
        );
    }
    #[test]
    fn integration_guidance_is_only_sent_for_whole_topic_target_actions() {
        for (state, local, target) in [
            ("dirty", false, "gitCommitTarget"),
            ("unpushed", false, "gitPushTarget"),
            ("dirty", true, "gitMergeLocal"),
        ] {
            let board = Board::index(json!({
                "topics":[{"id":"t","git":{"state":state,"local":local,"target":"release/next"}}],
                "tasks":[{"id":"a","topic_id":"t","status":"completed","worktree":"A"}]
            }));
            for (whole, id, scope) in [
                (true, "t", "gitTopicScope"),
                (false, "a", "gitSessionScope"),
            ] {
                let menu = Scope::new(&board, id, whole);
                let prompts = menu
                    .items
                    .iter()
                    .filter_map(|item| match &item.command {
                        Command::Git(prompt) => Some(prompt.clone()),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                let line = |key| {
                    format!(
                        "{}\n{}",
                        tr(scope),
                        tr(key).replace("{branch}", "release/next")
                    )
                };
                let mut expected = Vec::new();
                if state == "dirty" {
                    expected.push(line("gitCommit"));
                }
                if !local {
                    expected.push(line(if state == "dirty" {
                        "gitCommitBranch"
                    } else {
                        "gitPushBranch"
                    }));
                }
                let mut merge = line(target);
                if whole {
                    merge = format!("{merge}\n{}", tr("gitTopicIntegration"));
                }
                expected.push(merge);
                assert_eq!(prompts, expected);
            }
        }
    }

    #[test]
    fn pending_work_and_isolated_forks_are_never_the_git_receiver() {
        let b = Board::index(
            json!({"topics":[{"id":"x","git":{"state":"dirty"}}],"tasks":[
                {"id":"a","topic_id":"x","status":"completed","worktree":"A"},
                {"id":"b","topic_id":"x","status":"running","worktree":"A"},
                {"id":"c","topic_id":"x","status":"completed","worktree":"C","parent_task_id":"a","fork_from":"a"},
                {"id":"d","topic_id":"x","status":"completed","race_state":"candidate","worktree":"D"}
            ]}),
        );
        let menu = Scope::new(&b, "x", true);
        assert_eq!((menu.task.as_str(), menu.running), ("a", 1));
        assert_eq!(menu.items.len(), 4);
        let fork = Scope::new(&b, "c", false);
        assert!(
            fork.items
                .iter()
                .any(|r| matches!(r.command, Command::Changes(_)))
        );
        assert!(
            !fork
                .items
                .iter()
                .any(|r| matches!(r.command, Command::Git(_)))
        );
    }
}
