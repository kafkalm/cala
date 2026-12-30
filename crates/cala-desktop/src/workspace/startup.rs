//! Read-only headings for the first paint. Only a live snapshot enables actions.
use super::*;
use sha2::{Digest, Sha256};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Preview {
    last: Option<Arc<[u8]>>,
    writer: Option<Task<()>>,
}

fn path() -> std::path::PathBuf {
    let host = Sha256::digest(Core::endpoint());
    data_dir().join(format!("desktop-board-{host:x}.json"))
}

// Only persist local display fields. Prompts, replies and approval payloads stay in Core.
pub(super) fn headings(space: &Value, board: &Board) -> Vec<u8> {
    let rows = |key: &str, fields: &[&str]| {
        board.data[key]
            .items()
            .iter()
            .filter(|row| owner(row.s("id")).is_empty())
            .map(|row| {
                let mut item = json!({});
                for &name in fields {
                    if let Some(v) = row.get(name) {
                        item[name] = v.clone();
                    }
                }
                if key == "topics" {
                    item["timing"] = json!({"finished_at":row["timing"]["finished_at"]});
                } else if key == "tasks" {
                    item["session"] = json!({"agent":row["session"]["agent"]});
                }
                item
            })
            .collect::<Vec<_>>()
    };
    serde_json::to_vec(&json!({
        "space":{"id":space["id"], "name":space["name"], "icon":space["icon"], "inspiration_id":space["inspiration_id"]},
        "projects":rows("projects", &["id","name","icon"]),
        "topics":rows("topics", &["id","project_id","title","status","entry_task_id"]),
        "tasks":rows("tasks", &["id","topic_id","title","status","parent_task_id","race_state"])
    })).unwrap()
}

impl Cala {
    pub(crate) fn restore_board(&mut self) {
        if !self.prefs.installed || !owner(&self.prefs.project).is_empty() {
            return;
        }
        let Ok(bytes) = fs::read(path()) else { return };
        let Ok(mut data) = serde_json::from_slice::<Value>(&bytes) else {
            return;
        };
        if data["space"].s("id") != self.prefs.space {
            return;
        }
        self.sync.preview.last = Some(bytes.into());
        self.spaces = Value::Array(vec![data["space"].take()]);
        self.board = Board::index(data);
        self.reindex_from(None);
    }

    pub(super) fn remember_board(&mut self, bytes: Vec<u8>, cx: &mut Cx) {
        if !self.core.as_ref().is_some_and(Core::is_local) {
            return;
        }
        let preview = &mut self.sync.preview;
        if preview.last.as_deref() == Some(bytes.as_slice()) {
            return;
        }
        let bytes: Arc<[u8]> = bytes.into();
        preview.last = Some(bytes.clone());
        let previous = preview.writer.take();
        preview.writer = Some(cx.background_spawn(async move {
            if let Some(previous) = previous {
                previous.await;
            }
            let file = path();
            let tmp = file.with_extension("tmp");
            if fs::write(&tmp, bytes).is_ok() {
                let _ = fs::rename(tmp, file);
            }
        }));
    }

    pub(super) fn start_local_workspace(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.board.data.is_null() && self.prefs.installed {
            let route = format!(
                "spaces/{}/snapshot?projects_only=true",
                enc(&self.prefs.space)
            );
            self.latest_job(
                "startup-projects",
                w,
                cx,
                move |core| core.get(&route),
                |app, result, _, cx| {
                    if !app.sync.connected
                        && let Ok(projects) = result
                    {
                        app.board = Board::index(projects);
                        cx.notify();
                    }
                },
            );
        }
        // Discover relay routes concurrently. Direct peers are already included
        // in the first board. Only a newly discovered hop needs another read.
        let spaces = self.spaces.clone();
        self.latest_job(
            "space-list",
            w,
            cx,
            move |core| {
                let directory = core.directory()?;
                let relay = directory["targets"]
                    .items()
                    .iter()
                    .any(|t| !t.s("via").is_empty());
                Ok((core.complete_spaces(spaces)?, relay))
            },
            |app, result, w, cx| {
                let Ok((spaces, relay)) = result else { return };
                if spaces != app.spaces {
                    app.spaces = spaces;
                    cx.notify();
                }
                if relay && app.sync.connected {
                    app.poll_board(true, w, cx);
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{Board, Value, headings, json};

    #[test]
    fn startup_preview_only_contains_local_headings() {
        let board = Board::index(json!({
            "projects":[{"id":"p","name":"Checkout","path":"private"},{"id":json!(["peer","p"]).to_string()}],
            "topics":[{"id":"t","project_id":"p","title":"Topic","preview":"private"}],
            "tasks":[{"id":"s","topic_id":"t","title":"Task","prompt":"private",
                "session":{"agent":"codex","instructions":"private"},"approval":"private"}]
        }));
        let bytes = headings(
            &json!({"id":"personal","name":"Home","extra":"private"}),
            &board,
        );
        let data: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(data["projects"], json!([{"id":"p","name":"Checkout"}]));
        assert_eq!(data["tasks"][0]["session"], json!({"agent":"codex"}));
        assert!(!data.to_string().contains("private"));
    }
}
