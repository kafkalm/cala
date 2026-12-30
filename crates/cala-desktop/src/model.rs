use super::api::*;
use serde_json::Value;
use std::collections::HashMap;
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub total: usize,
    pub active: usize,
    pub attention: usize,
    pub merge: usize,
    pub unread: usize,
}
impl Counts {
    pub fn badges(self) -> usize {
        self.active + self.attention + self.merge + self.unread
    }
}

#[derive(Default)]
pub struct Board {
    pub data: Value,
    pub counts: HashMap<String, Counts>,
    pub total: Counts,
    running: bool,
    reviewing: bool,
    pub(crate) activity: super::activity::Activity,
    topics: HashMap<String, usize>,
    tasks: HashMap<String, usize>,
    projects: HashMap<String, usize>,
    by_topic: HashMap<String, Vec<usize>>,
}
pub fn lane(topic: &Value) -> usize {
    match topic.s("status") {
        "needs_you" => 0,
        "done" => 2,
        _ => 1,
    }
}
pub fn pending_git(t: &Value) -> bool {
    t.s("status") == "done" && matches!(t["git"].s("state"), "dirty" | "pending" | "unpushed")
}
pub fn unread(t: &Value) -> bool {
    t.n("unread_event") != 0
        && status(t) == "completed"
        && t.s("race_state").is_empty()
        && t.s("parent_task_id").is_empty()
        && (t.s("orchestration_id").is_empty() || t.yes("orchestrate"))
}
pub fn status(t: &Value) -> &str {
    let a = &t["attention"];
    match t.s("status") {
        "failed" | "interrupted" if a.s("kind") == "issue" && a.yes("dismissed") => "completed",
        "completed" if !a.yes("dismissed") && t.s("race_state") != "inactive" => {
            match a.s("kind") {
                "checking" => "running",
                "reply" | "unknown" => "needs_input",
                _ => "completed",
            }
        }
        s => s,
    }
}
pub fn title(t: &Value) -> &str {
    for key in ["title", "prompt_heading", "prompt", "name"] {
        let s = t.s(key).trim();
        if !s.is_empty() {
            return s;
        }
    }
    ""
}
pub fn shared_title(topic: &Value, tasks: &[&Value]) -> bool {
    matches!(tasks, [task] if !task.yes("orchestrate") && title(task) == title(topic))
        && topic["races"].items().is_empty()
}
pub fn agent_name(id: &str) -> &str {
    match id {
        "codex" => "Codex",
        "claude" => "Claude Code",
        "gemini" => "Gemini CLI",
        "pi" => "Pi",
        "dsh" => "DeepSeek Harness",
        "copilot" => "GitHub Copilot",
        "kimi" => "Kimi Code",
        "qwen" => "Qwen Code",
        "cline" => "Cline",
        "kilo" => "Kilo Code",
        "kiro" => "Kiro",
        "traecli" => "TRAE CLI",
        "codebuddy" => "WorkBuddy Code",
        "qoder" => "Qoder",
        "grok" => "Grok Build",
        "muse" => "Muse Code",
        "mimo" => "MiMo Code",
        "minimax" => "MiniMax Code",
        "zcode" => "ZCode",
        "hermes" => "Hermes Agent",
        "opencode" => "OpenCode",
        "antigravity" | "agy" => "Antigravity",
        _ => id,
    }
}
impl Board {
    pub fn index(data: Value) -> Self {
        let mut b = Self::default();
        for (i, p) in data["projects"].items().iter().enumerate() {
            b.projects.insert(p.s("id").into(), i);
        }
        for (i, t) in data["tasks"].items().iter().enumerate() {
            b.running |= t.s("status") == "running";
            b.reviewing |= t.s("status") == "completed" && status(t) == "running";
            b.tasks.insert(t.s("id").into(), i);
            b.by_topic
                .entry(t.s("topic_id").into())
                .or_default()
                .push(i);
        }
        for (i, t) in data["topics"].items().iter().enumerate() {
            let id = t.s("id");
            b.topics.insert(id.into(), i);
            if t.s("status") == "archived" {
                continue;
            }
            let unseen = b
                .by_topic
                .get(id)
                .into_iter()
                .flatten()
                .filter(|j| unread(&data["tasks"][**j]))
                .count();
            for c in [
                &mut b.total,
                b.counts.entry(t.s("project_id").into()).or_default(),
            ] {
                c.total += 1;
                c.attention += usize::from(lane(t) == 0);
                c.active += usize::from(lane(t) == 1);
                c.merge += usize::from(pending_git(t));
                c.unread += unseen;
            }
        }
        b.data = data;
        b.activity = super::activity::Activity::from_board(&b);
        b
    }
    // Share the 700 ms workspace timer. The Electron board uses a 1200 ms
    // live cursor and a 3500 ms idle cursor. A visible but unfocused window
    // still needs progress. Keep hidden windows quiet between reply bursts.
    pub(super) fn poll_ticks(&self, visible: bool, receiving: bool) -> u32 {
        // The process has exited, but Core may still change the card's lane
        // after it finishes checking the reply, without more streamed output.
        if self.reviewing {
            1
        } else if !visible && !receiving {
            12
        } else if (self.running || receiving) && !self.data.s("progress_key").is_empty() {
            2
        } else {
            5
        }
    }
    pub fn progress(&mut self, patch: &Value) {
        self.data["snapshot_at"] = patch["snapshot_at"].clone();
        for (kind, index) in [("topics", &self.topics), ("tasks", &self.tasks)] {
            if let Some(rows) = patch[kind].as_object() {
                for (id, update) in rows {
                    if let Some(&i) = index.get(id) {
                        let row = &mut self.data[kind][i];
                        for field in ["timing", "usage", "preview"] {
                            if let Some(v) = update.get(field) {
                                row[field] = v.clone()
                            }
                        }
                    }
                }
            }
        }
    }
    pub fn lanes(&self, project: &str) -> [Vec<usize>; 3] {
        let mut lists: [Vec<usize>; 3] = Default::default();
        let topics = self.data["topics"].items();
        for (i, t) in topics.iter().enumerate() {
            if (project.is_empty() || t.s("project_id") == project) && t.s("status") != "archived" {
                lists[lane(t)].push(i)
            }
        }
        lists[2].sort_by_key(|i| std::cmp::Reverse(topics[*i]["timing"].n("finished_at")));
        lists
    }
    pub fn tasks<'a>(&'a self, id: &str) -> impl Iterator<Item = &'a Value> + use<'a> {
        self.by_topic
            .get(id)
            .into_iter()
            .flatten()
            .map(|&i| &self.data["tasks"][i])
    }
    pub fn task(&self, id: &str) -> &Value {
        self.tasks
            .get(id)
            .map(|i| &self.data["tasks"][*i])
            .unwrap_or(&Value::Null)
    }
    pub fn topic(&self, id: &str) -> &Value {
        self.topics
            .get(id)
            .map(|i| &self.data["topics"][*i])
            .unwrap_or(&Value::Null)
    }
    pub fn project(&self, id: &str) -> &Value {
        self.projects
            .get(id)
            .map(|i| &self.data["projects"][*i])
            .unwrap_or(&Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::{Board, status};
    use serde_json::json;
    #[test]
    fn board_polling_tracks_live_previews_and_slows_down_when_idle() {
        let live = Board::index(json!({"progress_key":"live","tasks":[{"status":"running"}]}));
        assert_eq!(live.poll_ticks(true, false), 2);
        assert_eq!(live.poll_ticks(false, true), 2);
        assert_eq!(live.poll_ticks(false, false), 12);
        let waiting =
            Board::index(json!({"progress_key":"waiting","tasks":[{"status":"needs_input"}]}));
        assert_eq!(waiting.poll_ticks(true, false), 5);
        let checking =
            Board::index(json!({"tasks":[{"status":"completed","attention":{"kind":"checking"}}]}));
        assert_eq!(checking.poll_ticks(false, false), 1);
        assert_eq!(checking.poll_ticks(true, false), 1);
        let dismissed = Board::index(
            json!({"tasks":[{"status":"completed","attention":{"kind":"checking","dismissed":true}}]}),
        );
        assert_eq!(dismissed.poll_ticks(true, false), 5);
        let idle = Board::index(json!({"revision":"rev"}));
        assert_eq!(idle.poll_ticks(true, false), 5);
        assert_eq!(idle.poll_ticks(false, false), 12);
    }
    #[test]
    fn projects_share_one_board_and_archive_is_excluded() {
        let board = Board::index(json!({
           "projects":[{"id":"p"},{"id":"q"}],
           "topics":[{"id":"a","project_id":"p","status":"working"},{"id":"b","project_id":"q","status":"done"},{"id":"c","project_id":"p","status":"archived"}],
           "tasks":[{"id":"s","topic_id":"b","status":"completed","unread_event":24}]
        }));
        assert_eq!(board.total.total, 2);
        assert_eq!(board.total.unread, 1);
        assert_eq!(board.lanes("p")[1], vec![0]);
        assert!(board.lanes("q")[1].is_empty());
        assert_eq!(board.lanes("q")[2], vec![1]);
    }
    #[test]
    fn attention_uses_live_request_state() {
        assert_eq!(
            status(&json!({"status":"completed","attention":{"kind":"reply"}})),
            "needs_input"
        );
        assert_eq!(
            status(&json!({"status":"completed","attention":{"kind":"reply","dismissed":true}})),
            "completed"
        );
    }
    #[test]
    fn host_qualified_task_routes_do_not_use_the_local_executor() {
        let id = crate::forms::qualified("remote", "task-2");
        assert_eq!(
            crate::api::resource("tasks", &id, "reply"),
            "hosts/remote/tasks/task-2/reply"
        );
        assert_eq!(
            crate::api::resource("tasks", "local", "reply"),
            "tasks/local/reply"
        );
    }

    #[test]
    fn git_and_unread_counts_are_independent() {
        let topics = [
            "dirty", "pending", "unpushed", "merged", "unknown", "checking",
        ]
        .map(|state| json!({"id":state,"project_id":"p","status":"done","git":{"state":state}}));
        let board = Board::index(json!({"topics":topics,"tasks":[
            {"id":"a","topic_id":"pending","status":"completed","unread_event":8},
            {"id":"b","topic_id":"pending","status":"completed","unread_event":10},
            {"id":"c","topic_id":"pending","status":"completed","parent_task_id":"a","unread_event":12}
        ]}));
        assert_eq!(board.counts["p"].merge, 3);
        assert_eq!(board.counts["p"].unread, 2);
        assert!(!super::pending_git(
            &json!({"status":"working","git":{"state":"dirty"}})
        ));
    }

    #[test]
    fn progress_uses_core_totals_without_readding_descendants() {
        let mut board = Board::index(json!({"topics":[{"id":"t"}],"tasks":[
            {"id":"root","topic_id":"t"},{"id":"child","topic_id":"t","parent_task_id":"root"}
        ]}));
        board.progress(
            &json!({"snapshot_at":3,"topics":{"t":{"usage":{"total_tokens":135}}},
            "tasks":{"root":{"usage":{"total_tokens":110}},"child":{"usage":{"total_tokens":25}}}}),
        );
        assert_eq!(board.topic("t")["usage"]["total_tokens"], 135);
        assert_eq!(board.task("root")["usage"]["total_tokens"], 110);
    }
}
