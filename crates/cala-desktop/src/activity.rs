//! One notification per session, with a separate Git index per Topic. Keep only IDs in
//! the board index. Resolve the current title, device and request when drawing.
use super::*;
use std::cmp::Reverse;

const ATTENTION: usize = 0;
const UNREAD: usize = 1;
const UNMERGED: usize = 2;
const UNCERTAIN: usize = 3;
const MERGED: usize = 4;
struct Entry {
    task: String,
    key: &'static str,
    request: Option<usize>,
}
#[derive(Default)]
pub(crate) struct Activity {
    sections: [Vec<Entry>; 5],
    checking: bool,
    pub count: usize,
}
impl Activity {
    pub fn pending_tasks(&self) -> impl Iterator<Item = (&str, &str)> {
        self.sections[ATTENTION]
            .iter()
            .map(|e| (e.task.as_str(), e.key))
    }
    pub fn eligible(&self, id: &str) -> bool {
        self.sections[UNREAD].iter().any(|entry| entry.task == id)
    }
    pub(crate) fn from_board(board: &Board) -> Self {
        let mut result = Self::default();
        let mut seen = HashSet::new();
        let mut add = |group: usize, task: &Value, key: &'static str, request: Option<usize>| {
            let id = task.s("id");
            if id.is_empty()
                || task.s("race_state") == "inactive"
                || (group <= UNREAD && !seen.insert(id.to_owned()))
            {
                return;
            }
            result.sections[group].push(Entry {
                task: id.into(),
                key,
                request,
            })
        };
        for (i, r) in board.data["requests"].items().iter().enumerate() {
            if r.s("status") != "pending" || r["interaction"].is_null() {
                continue;
            }
            let task = board.task(r.s("task_id"));
            let topic = board.topic(task.s("topic_id"));
            if topic.is_null() || topic.s("status") == "archived" {
                continue;
            }
            add(
                ATTENTION,
                task,
                if r["interaction"].s("kind") == "approval" {
                    "pendingApproval"
                } else {
                    "pendingInput"
                },
                Some(i),
            )
        }
        let topics = || {
            board.data["topics"]
                .items()
                .iter()
                .filter(|t| t.s("status") != "archived")
        };
        let mut merges = vec![];
        let mut merged = vec![];
        let mut unread_rows = vec![];
        for topic in topics() {
            for task in board.tasks(topic.s("id")) {
                let kind = match status(task) {
                    "waiting_for_approval" => "pendingApproval",
                    "needs_input" if task["attention"].s("kind") == "unknown" => {
                        "pendingVerification"
                    }
                    "needs_input" => "pendingInput",
                    "failed" | "interrupted" => "pendingIssue",
                    _ if unread(task) => {
                        unread_rows.push(task);
                        continue;
                    }
                    _ => continue,
                };
                add(ATTENTION, task, kind, None)
            }
            if topic.s("status") != "done" || topic["git"].is_null() {
                continue;
            }
            let state = topic["git"].s("state");
            if state == "checking" {
                result.checking = true;
                continue;
            }
            if let Some(task) = git_session(board, topic) {
                if state == "merged" {
                    merged.push(task)
                } else if state == "unknown" || model::pending_git(topic) {
                    merges.push((state == "unknown", task))
                }
            }
        }
        for topic in topics().filter(|t| t.s("status") == "needs_you") {
            for race in topic["races"]
                .items()
                .iter()
                .filter(|r| r["decision"].is_null())
            {
                let round = board.round(topic, race);
                if race["needs_decision"]
                    .as_bool()
                    .unwrap_or(!round.pending && !race.yes("automatic"))
                    && let Some(group) = round
                        .groups
                        .iter()
                        .find(|g| g.complete())
                        .or_else(|| round.groups.first())
                {
                    add(ATTENTION, group.root, "pendingRace", None)
                }
            }
        }
        let newest = |task: &Value| Reverse(task["timing"].n("finished_at"));
        merges.sort_by_key(|(uncertain, task)| (*uncertain, newest(task)));
        unread_rows.sort_by_key(|task| newest(task));
        merged.sort_by_key(|task| newest(task));
        for (unknown, task) in merges {
            add(if unknown { UNCERTAIN } else { UNMERGED }, task, "", None)
        }
        for task in unread_rows {
            add(UNREAD, task, "", None)
        }
        for task in merged {
            add(MERGED, task, "", None)
        }
        result.count = result.sections[ATTENTION].len() + result.sections[UNREAD].len();
        result
    }
}

pub(crate) fn shared_sessions<'a>(board: &'a Board, topic: &Value) -> Vec<&'a Value> {
    let tasks = || board.tasks(topic.s("id"));
    let separate: HashSet<_> = tasks()
        .filter(|t| !t.s("fork_from").is_empty() && !t.s("parent_task_id").is_empty())
        .map(|t| t.s("worktree"))
        .collect();
    let eligible =
        || tasks().filter(|t| t.s("race_state").is_empty() && !separate.contains(t.s("worktree")));
    let current = eligible()
        .map(|t| t.s("worktree"))
        .filter(|p| !p.is_empty())
        .last();
    eligible()
        .filter(|t| current.is_none_or(|p| p == t.s("worktree")))
        .collect()
}
pub(crate) fn git_session<'a>(board: &'a Board, topic: &Value) -> Option<&'a Value> {
    shared_sessions(board, topic)
        .into_iter()
        .max_by_key(|t| t["timing"].n("finished_at"))
}
pub(crate) fn git_status(git: &Value) -> (&'static str, String) {
    let symbol = match git.s("state") {
        "dirty" => "pen-line",
        "pending" => "git-branch",
        "unpushed" => "arrow-up-from-line",
        "merged" => "git-merge",
        _ => "circle-help",
    };
    (symbol, navigation::git_detail(git))
}

#[derive(Default)]
pub(crate) struct Alerts {
    pub reading: bool,
    expanded: bool,
    selected: Option<usize>,
    scroll: ScrollHandle,
}
fn pending_label(key: &str) -> &'static str {
    match key {
        "pendingInput" => "message-square",
        "pendingApproval" => "shield-alert",
        "pendingRace" => "trophy",
        "pendingVerification" => "circle-help",
        _ => "circle-alert",
    }
}
impl Cala {
    pub(super) fn activity_state(&self, state: &mut Value) {
        let inbox = &self.board.activity;
        state["alerts"] = json!(self.panel == Some(Panel::Notifications));
        state["alert_count"] = json!(inbox.count);
        state["awaiting"] = json!(inbox.sections[ATTENTION].len());
        state["merges"] = json!(inbox.sections[UNMERGED].len());
        state["unread"] = json!(inbox.sections[UNREAD].len());
        state["uncertain"] = json!(inbox.sections[UNCERTAIN].len());
        state["merged"] = json!(inbox.sections[MERGED].len());
        state["reading_all"] = json!(self.popup.alerts.reading);
        if let Some(ch) = &self.chat {
            state["full_chat"] = json!(ch.full)
        }
    }
    pub(crate) fn view_activity(
        &mut self,
        task: &str,
        request: Option<String>,
        attention: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if attention {
            self.close_chat(cx);
            self.prefs.reading.remove(task);
        }
        self.open_session(task, false, w, cx);
        if let Some(ch) = &mut self.chat {
            ch.target_request = request
        }
    }
    pub(super) fn activity_key(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Cx) -> bool {
        if self.panel != Some(Panel::Notifications) {
            return false;
        }
        let groups = &self.board.activity.sections;
        let last = if self.popup.alerts.expanded {
            groups.len()
        } else {
            MERGED
        };
        let total = groups[..last].iter().map(Vec::len).sum::<usize>();
        let current = self.popup.alerts.selected;
        let active = match k.key.as_str() {
            "right" | "left" if !groups[MERGED].is_empty() => {
                self.popup.alerts.expanded = k.key == "right";
                self.popup.alerts.selected = None;
                return true;
            }
            "up" => current.map_or(total.saturating_sub(1), |i| (i + total - 1) % total.max(1)),
            "tab" if k.modifiers.shift => {
                current.map_or(total.saturating_sub(1), |i| (i + total - 1) % total.max(1))
            }
            "down" | "tab" => current.map_or(0, |i| (i + 1) % total.max(1)),
            "home" => 0,
            "end" => total.saturating_sub(1),
            "enter" | "space" => {
                if let Some(entry) = groups[..last]
                    .iter()
                    .flatten()
                    .nth(current.unwrap_or_default())
                {
                    let request = entry
                        .request
                        .map(|i| self.board.data["requests"][i].s("id").to_owned());
                    self.view_activity(&entry.task.clone(), request, !entry.key.is_empty(), w, cx)
                }
                return true;
            }
            _ => return false,
        };
        if total == 0 {
            return true;
        }
        self.popup.alerts.selected = Some(active);
        let mut index = active;
        let mut n = 0;
        for (i, group) in groups.iter().enumerate() {
            if !group.is_empty() {
                index += 1
            }
            n += group.len();
            if active < n {
                break;
            }
            if i == UNCERTAIN && self.board.activity.checking {
                index += 1
            }
        }
        self.popup.alerts.scroll.scroll_to_item(index);
        true
    }
    fn activity_row(&self, entry: &Entry, section: usize, index: usize, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let task = self.board.task(&entry.task);
        let topic = self.board.topic(task.s("topic_id"));
        let project = self.project_label(self.board.project(topic.s("project_id")));
        let device = &topic["device"];
        let request = entry.request.map(|i| &self.board.data["requests"][i]);
        let title = if let Some(request) = request {
            if task["attention"].s("request_id") == request.s("id")
                && !task["attention"].s("title").is_empty()
            {
                task["attention"].s("title").to_owned()
            } else {
                cards::request_title(request)
            }
        } else if section == ATTENTION {
            first(task["attention"].s("title"), model::title(task)).into()
        } else {
            model::title(task).to_owned()
        };
        let (symbol, label_text) = match section {
            ATTENTION => (pending_label(entry.key), tr(entry.key)),
            UNREAD => ("dot", String::new()),
            UNMERGED => ("git-branch", navigation::git_detail(&topic["git"])),
            _ => git_status(&topic["git"]),
        };
        let tone = match section {
            ATTENTION => c.attention,
            UNREAD => c.info,
            MERGED => c.done,
            _ => c.sub,
        };
        let task_id = entry.task.clone();
        let q = request.map(|r| r.s("id").to_owned());
        let item = action(format!("alert-{index}-{task_id}"), cx, move |a, w, cx| {
            a.view_activity(&task_id, q.clone(), section == ATTENTION, w, cx)
        })
        .role(gpui::Role::Button)
        .aria_label(title.clone())
        .flex_none()
        .min_h(px(52.))
        .items_start()
        .px(px(8.))
        .py(px(8.))
        .gap(px(8.))
        .rounded(px(8.))
        .when(self.popup.alerts.selected == Some(index), |v| {
            v.bg(c.selected)
        })
        .hover(move |s| s.bg(c.selected))
        .child(
            row()
                .w(px(18.))
                .h(px(17.))
                .justify_center()
                .relative()
                .flex_none()
                .child(icon(symbol, 16., tone))
                .when(task.n("unread_event") > 0, |v| {
                    v.child(
                        div()
                            .absolute()
                            .size(px(6.))
                            .top(px(-1.))
                            .right_0()
                            .rounded_full()
                            .bg(c.info),
                    )
                }),
        );
        let mut context = row().flex_1().gap(px(10.)).overflow_hidden();
        let device_icon = match device.s("kind") {
            "laptop" => "laptop",
            "phone" => "smartphone",
            "mini" => "hard-drive",
            "server" => "server",
            "ipad" => "tablet",
            _ => "monitor",
        };
        for (glyph, text) in [
            ("folder", project.as_str()),
            ("layers", model::title(topic)),
            (device_icon, device.s("name")),
        ] {
            if text.is_empty() || glyph == "layers" && text == title {
                continue;
            }
            context = context.child(
                row()
                    .gap(px(4.))
                    .child(icon(
                        glyph,
                        if glyph == device_icon {
                            13.
                        } else if glyph == "folder" {
                            12.5
                        } else {
                            12.
                        },
                        c.sub,
                    ))
                    .child(
                        label(text.to_owned(), 11., c.sub).font_weight(if glyph == "folder" {
                            FontWeight(450.)
                        } else {
                            FontWeight(365.)
                        }),
                    ),
            )
        }
        if device.yes("stale") {
            context = context.child(label(tr("cached"), 11., c.muted))
        }
        item.child(
            col()
                .flex_1()
                .min_w_0()
                .gap(px(5.))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(c.text)
                        .line_height(px(16.))
                        .line_clamp(2)
                        .text_ellipsis()
                        .when(cfg!(target_os = "linux") && contains_han(&title), |v| {
                            v.relative().bottom(px(2.))
                        })
                        .font_weight(if cfg!(target_os = "macos") {
                            FontWeight::BOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .when(cfg!(target_os = "macos"), |v| v.pl(px(0.5)))
                        .child(title),
                )
                .child(
                    row()
                        .h(px(14.))
                        .gap(px(10.))
                        .when(cfg!(target_os = "linux"), |v| v.relative().bottom(px(1.)))
                        .child(context)
                        .when(!label_text.is_empty(), |v| {
                            v.child(
                                label(label_text, 11., tone)
                                    .font_weight(FontWeight::MEDIUM)
                                    .max_w(relative(0.49)),
                            )
                        }),
                ),
        )
    }
    pub(super) fn notifications(&self, w: &Window, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let inbox = &self.board.activity;
        let alerts = &self.popup.alerts;
        let mut list = col()
            .id("notifications-list")
            .max_h(
                (w.viewport_size().height - px(141.))
                    .max(px(88.))
                    .min(px(590.)),
            )
            .overflow_y_scroll()
            .track_scroll(&alerts.scroll);
        let mut index = 0;
        let mut any = false;
        for (section, key) in [
            "boardNeedsYou",
            "unread",
            "gitUnmerged",
            "gitUnknown",
            "gitMerged",
        ]
        .into_iter()
        .enumerate()
        {
            let rows = &inbox.sections[section];
            if section == MERGED && inbox.checking {
                list = list.child(label(tr("gitChecking"), 12., c.muted).p(px(10.)));
                any = true;
            }
            if rows.is_empty() {
                continue;
            }
            let mut heading = tr(key);
            if !rows.is_empty() {
                heading.push_str(&format!(" · {}", rows.len()))
            }
            list = list.child(
                row()
                    .flex_none()
                    .mt(px(6.))
                    .when(any, |v| v.border_t_1().border_color(c.seam).pt(px(6.)))
                    .child(
                        row()
                            .flex_1()
                            .px(px(8.))
                            .h(px(36.))
                            .when(section == MERGED, |v| {
                                v.cursor_pointer().on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|a, _, _, cx| {
                                        a.popup.alerts.expanded = !a.popup.alerts.expanded;
                                        cx.notify()
                                    }),
                                )
                            })
                            .child(
                                label(heading, 12., c.sub)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .flex_1(),
                            )
                            .when(section == UNREAD, |v| {
                                v.child(
                                    action("mark-activity", cx, |a, w, cx| {
                                        a.mark_read(None, w, cx)
                                    })
                                    .h(px(32.))
                                    .child(label(
                                        tr(if alerts.reading {
                                            "loading"
                                        } else {
                                            "markAllRead"
                                        }),
                                        12.,
                                        c.accent,
                                    )),
                                )
                            })
                            .when(section == MERGED, |v| {
                                v.child(icon(
                                    if alerts.expanded {
                                        "chevron-up"
                                    } else {
                                        "chevron-down"
                                    },
                                    15.,
                                    c.sub,
                                ))
                            }),
                    ),
            );
            any = true;
            if section == MERGED && !alerts.expanded {
                continue;
            }
            for entry in rows {
                list = list.child(self.activity_row(entry, section, index, cx));
                index += 1
            }
        }
        if !any {
            list = list.child(
                row()
                    .h(px(100.))
                    .justify_center()
                    .gap(px(8.))
                    .child(icon("circle-check", 20., c.done))
                    .child(label(tr("youReAllCaughtUp"), 13., c.sub)),
            )
        }
        popup("activity", 396., c)
            .border_color(c.seam)
            .absolute()
            .right(px(125.))
            .top(px(56.))
            .gap_0()
            .p(px(10.))
            .rounded(px(16.))
            .child(
                row()
                    .h(px(33.))
                    .flex_none()
                    .px(px(8.))
                    .pb(px(8.))
                    .gap(px(8.))
                    .border_b_1()
                    .border_color(c.seam)
                    .child(icon("bell", 16., c.attention))
                    .child(label(tr("activity"), 13., c.text).font_weight(FontWeight::SEMIBOLD))
                    .child(spacer())
                    .child(
                        row()
                            .gap(px(4.5))
                            .child(icon("layout-grid", 13., c.sub))
                            .child(label(tr("allProjects"), 12., c.sub)),
                    ),
            )
            .child(list)
    }
}

#[cfg(test)]
mod tests {
    use super::{Board, json};
    #[test]
    fn activity_counts_unique_sessions_and_routes_to_the_latest_shared_tree() {
        let b = Board::index(json!({
            "projects":[{"id":"p"}],
            "topics":[
                {"id":"r","status":"needs_you","project_id":"p"},
                {"id":"g","status":"done","project_id":"p","git":{"state":"unknown"}},
                {"id":"m","status":"done","project_id":"p","git":{"state":"merged"}},
                {"id":"d","status":"archived","project_id":"p"}
            ],
            "tasks":[
                {"id":"a","topic_id":"r","status":"needs_input"},
                {"id":"b","topic_id":"r","status":"failed"},
                {"id":"i","topic_id":"r","status":"needs_input","race_state":"inactive"},
                {"id":"old","topic_id":"g","worktree":"A","status":"completed","timing":{"finished_at":20}},
                {"id":"last","topic_id":"g","worktree":"B","status":"completed","unread_event":8,"timing":{"finished_at":8}},
                {"id":"fork","topic_id":"g","worktree":"C","fork_from":"old","parent_task_id":"old","status":"completed","timing":{"finished_at":40}},
                {"id":"unread","topic_id":"m","status":"completed","unread_event":19},
                {"id":"archived","topic_id":"d","status":"needs_input"}
            ],
            "requests":[
                {"task_id":"a","id":"x","status":"pending","interaction":{"kind":"question"}},
                {"task_id":"a","id":"y","status":"pending","interaction":{"kind":"question"}},
                {"task_id":"archived","id":"z","status":"pending","interaction":{"kind":"approval"}}
            ]
        }));
        let [needs, unread, merge, uncertain, merged] = &b.activity.sections;
        assert_eq!(b.activity.count, 4);
        assert_eq!(needs.len(), 2);
        assert_eq!(needs[0].request, Some(0));
        assert!(merge.is_empty());
        assert_eq!(uncertain[0].task, "last");
        assert_eq!(unread.len(), 2);
        assert_eq!(merged[0].task, "unread");
        assert!(b.activity.eligible("last"));
        assert!(b.activity.eligible("unread"));
    }
}
