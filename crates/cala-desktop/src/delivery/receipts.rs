//! Persist the exact operation before POST. Recovery only reads its receipt.
use super::*;
use std::path::PathBuf;

#[derive(Default, Clone, Serialize, Deserialize)]
pub(crate) struct Pending {
    item: Queued,
    turn: Option<String>,
    paths: Vec<PathBuf>,
    // Attachments already uploaded when the user pressed Send.
    existing: usize,
    pub(crate) edited: bool,
    files_edited: bool,
}

/// Older desktops saved just the set of task ids. Without a key those
/// entries still need the user's confirmation.
pub(crate) fn read_unknown<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<HashMap<String, Pending>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Messages(HashMap<String, Pending>),
        Tasks(Vec<String>),
    }
    Ok(match Saved::deserialize(d)? {
        Saved::Messages(messages) => messages,
        Saved::Tasks(tasks) => tasks
            .into_iter()
            .map(|task| (task, Pending::default()))
            .collect(),
    })
}

impl Pending {
    pub(super) fn prepare(
        mut item: Queued,
        paths: Vec<PathBuf>,
        mode: Delivery,
        core: &Core,
    ) -> anyhow::Result<(Self, bool)> {
        let existing = item.uploads.len();
        item.uploads
            .extend(attachment::upload(core, &owner(&item.task), &paths)?);
        let mut queue = mode == Delivery::Queue;
        let mut turn = None;
        if mode == Delivery::Steer {
            let current = core.get(&format!(
                "{}?metrics=true",
                resource("tasks", &item.task, "")
            ))?;
            queue = Cala::scheduled_turn(&current);
            let id = current["session"].s("active_turn_id");
            if !queue && !id.is_empty() {
                turn = Some(id.to_owned());
            }
        }
        Ok((
            Self {
                item,
                turn,
                paths,
                existing,
                ..Default::default()
            },
            queue,
        ))
    }

    pub(crate) fn note_changes(&mut self, text: &str, paths: &[PathBuf], uploads: &[Value]) {
        self.edited |= self.item.text != text;
        self.files_edited |=
            self.paths != paths || self.item.uploads.get(..self.existing) != Some(uploads);
    }

    fn refresh(&mut self, app: &Cala, cx: &App) {
        let id = &self.item.task;
        if let Some(chat) = app
            .chat
            .as_ref()
            .filter(|ch| ch.id == *id)
            .or_else(|| app.peer(id))
        {
            self.note_changes(
                &chat.input.read(cx).value(),
                chat.files.paths(),
                &chat.uploads,
            );
        } else {
            self.note_changes(
                app.prefs.drafts.get(id).map_or("", String::as_str),
                app.prefs.draft_files.get(id).map_or(&[], Vec::as_slice),
                app.prefs.draft_uploads.get(id).map_or(&[], Vec::as_slice),
            );
        }
    }
}

pub(super) fn accepted(
    result: anyhow::Result<Value>,
    task: &str,
    turn: Option<&str>,
) -> anyhow::Result<Value> {
    let result = result?;
    anyhow::ensure!(
        api::message_accepted(&result, task, turn),
        "{}",
        tr("deliveryUnknown")
    );
    Ok(result)
}

impl Cala {
    pub(super) fn issue_message(&mut self, mut pending: Pending, w: &mut Window, cx: &mut Cx) {
        pending.refresh(self, cx);
        let id = pending.item.task.clone();
        let send = pending.item.clone();
        let key = send.id.clone();
        let turn = pending.turn.clone();
        self.prefs.unknown.insert(id.clone(), pending);
        if !self.persist_drafts(cx) {
            self.prefs.unknown.remove(&id);
            self.outbox.sending.remove(&id);
            cx.notify();
            return;
        }
        self.job(
            w,
            cx,
            move |api| send.submit(&api, turn.as_deref()),
            move |a, result, w, cx| {
                a.outbox.sending.remove(&id);
                let Some(current) = a.prefs.unknown.get(&id).filter(|p| p.item.id == key) else {
                    return;
                };
                let result = accepted(result, &id, current.turn.as_deref());
                a.settle_message(&id, &key, result, true, w, cx);
            },
        );
    }

    pub(super) fn enqueue_message(&mut self, mut pending: Pending, w: &mut Window, cx: &mut Cx) {
        let id = &pending.item.task;
        self.outbox.sending.remove(id);
        self.prefs.queue.push(pending.item.clone());
        if !self.persist_drafts(cx) {
            self.prefs.queue.pop();
            cx.notify();
            return;
        }
        pending.refresh(self, cx);
        self.clear_delivered(&pending, w, cx);
        self.drain_queue(w, cx);
        cx.notify();
    }

    fn clear_delivered(&mut self, pending: &Pending, w: &mut Window, cx: &mut Cx) {
        let id = &pending.item.task;
        if let Some(chat) = self.chat_mut(id) {
            if !pending.edited {
                chat.input.update(cx, |s, cx| s.set_value("", w, cx));
            }
            if !pending.files_edited {
                chat.files.clear_sent(&pending.paths);
                chat.uploads.clear();
            }
        }
        if !pending.edited {
            self.prefs.drafts.remove(id);
        }
        if !pending.files_edited {
            self.prefs.draft_files.remove(id);
            self.prefs.draft_uploads.remove(id);
        }
        if self.chat.as_ref().is_some_and(|ch| ch.id == *id) {
            self.save_draft(cx);
        } else {
            self.persist_drafts(cx);
        }
    }

    fn settle_message(
        &mut self,
        id: &str,
        key: &str,
        result: anyhow::Result<Value>,
        live: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if !self.prefs.unknown.get(id).is_some_and(|p| p.item.id == key) {
            return;
        }
        if let Err(e) = &result
            && !api::is_rejected(e)
        {
            if live {
                self.outbox.failed.insert(id.to_owned(), e.to_string());
                cx.notify();
            }
            return;
        }
        let mut pending = self.prefs.unknown.remove(id).unwrap();
        pending.refresh(self, cx);
        self.outbox.failed.remove(id);
        match result {
            Ok(v) => {
                self.clear_delivered(&pending, w, cx);
                if live {
                    self.after_send(id, &v, w, cx);
                } else {
                    self.poll_board(true, w, cx);
                }
            }
            Err(e) => {
                let error = e.to_string();
                // A refused steer may become a reply only in the original
                // send flow. A background receipt never initiates a new send.
                if live
                    && pending.turn.is_some()
                    && conflict(
                        &error,
                        &["No active turn", "No live session", "Active turn changed"],
                    )
                {
                    pending.item.id = uuid::Uuid::new_v4().to_string();
                    pending.turn = None;
                    self.outbox.sending.insert(id.to_owned());
                    self.issue_message(pending, w, cx);
                } else if live && busy(&error) {
                    pending.item.id = uuid::Uuid::new_v4().to_string();
                    self.enqueue_message(pending, w, cx);
                } else if pending.edited || pending.files_edited {
                    // Keep the rejected original available without replacing any new draft.
                    pending.item.stage = Stage::Paused;
                    pending.item.error = error;
                    self.prefs.queue.push(pending.item.clone());
                    self.clear_delivered(&pending, w, cx);
                } else {
                    self.outbox.failed.insert(id.to_owned(), error);
                    self.persist_drafts(cx);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn settle_queued(
        &mut self,
        key: &str,
        result: anyhow::Result<Value>,
        live: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(idx) = self.prefs.queue.iter().position(|m| m.id == key) else {
            return;
        };
        match result {
            Ok(v) => {
                let item = self.prefs.queue.remove(idx);
                if live {
                    self.after_send(&item.task, &v, w, cx);
                } else {
                    self.poll_board(true, w, cx);
                }
            }
            Err(e) => self.prefs.queue[idx].settle_failure(&e),
        }
        self.persist_drafts(cx);
        cx.notify()
    }

    pub(super) fn reconcile_deliveries(&mut self, w: &mut Window, cx: &mut Cx) {
        let drafts = self
            .prefs
            .unknown
            .iter()
            .map(|(task, p)| (task, &p.item.id, &p.turn, true));
        let queued = self
            .prefs
            .queue
            .iter()
            .filter(|m| m.stage == Stage::Unconfirmed)
            .map(|m| (&m.task, &m.id, &None, false));
        for (task, key, turn, draft) in drafts.chain(queued) {
            if key.is_empty()
                || self.outbox.sending.contains(task)
                || !self.outbox.checking.insert(task.clone())
            {
                continue;
            }
            let task = task.clone();
            let key = key.clone();
            let turn = turn.clone();
            let (id, query) = (task.clone(), key.clone());
            self.job(
                w,
                cx,
                move |core| core.session_receipt(&id, &query, turn.as_deref()),
                move |a, result, w, cx| {
                    a.outbox.checking.remove(&task);
                    let result = match result {
                        Ok(Some(v)) => Ok(v),
                        Err(e) if api::is_rejected(&e) => Err(e),
                        _ => return,
                    };
                    if draft {
                        a.settle_message(&task, &key, result, false, w, cx);
                    } else {
                        a.settle_queued(&key, result, false, w, cx);
                    }
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Pending, Preferences, Queued};
    use serde_json::json;
    #[test]
    fn legacy_unconfirmed_ids_block_replay_without_issuing_lookups() {
        let prefs: Preferences =
            serde_json::from_value(json!({"unknown":["host:task"], "drafts":{"host:task":"原稿"}}))
                .unwrap();
        assert!(prefs.unknown["host:task"].item.id.is_empty());
        assert_eq!(prefs.drafts["host:task"], "原稿");
    }
    #[test]
    fn receipt_retains_task_turn_and_independent_edits_after_restart() {
        let mut prefs = Preferences::default();
        let mut pending = Pending {
            item: Queued {
                task: "remote@task".into(),
                id: "op".into(),
                text: "hello".into(),
                uploads: vec![json!({"id":"held"}), json!({"id":"upload"})],
                ..Default::default()
            },
            paths: vec!["图片.png".into()],
            existing: 1,
            turn: Some("turn".to_owned()),
            ..Default::default()
        };
        pending.note_changes("hello", &["图片.png".into()], &[json!({"id":"held"})]);
        assert!(!pending.edited && !pending.files_edited);
        pending.note_changes("新草稿", &["图片.png".into()], &[json!({"id":"held"})]);
        pending.note_changes("hello", &["图片.png".into()], &[json!({"id":"held"})]);
        assert!(pending.edited && !pending.files_edited);
        prefs.unknown.insert(pending.item.task.clone(), pending);
        let mut prefs: Preferences =
            serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        let saved = prefs.unknown.get_mut("remote@task").unwrap();
        assert_eq!(saved.item.id, "op");
        assert_eq!(saved.turn.as_deref(), Some("turn"));
        saved.note_changes("hello", &[], &[]);
        assert!(saved.edited && saved.files_edited);
    }
}
