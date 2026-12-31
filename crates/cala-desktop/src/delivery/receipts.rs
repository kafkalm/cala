//! Persist the exact operation before POST. Recovery only reads its receipt.
use super::*;
use std::path::PathBuf;

#[derive(Default, Clone, Serialize, Deserialize)]
pub(crate) struct Pending {
    item: Queued,
    turn: Option<String>,
    paths: Vec<PathBuf>,
    // Prefix of item.uploads represented as IDs in the composer.
    existing: usize,
    edited: bool,
    #[serde(default)]
    cleared: bool,
    files_edited: bool,
    #[serde(default)]
    references_edited: bool,
    #[serde(default)]
    forwarded: bool,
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
    pub(super) fn new(item: Queued, paths: Vec<PathBuf>, forwarded: bool) -> Self {
        Self {
            existing: item.uploads.len(),
            item,
            paths,
            forwarded,
            ..Default::default()
        }
    }

    pub(super) fn prepare(mut self, mode: Delivery, core: &Core) -> anyhow::Result<(Self, bool)> {
        self.item.uploads.extend(attachment::upload(
            core,
            &owner(&self.item.task),
            &self.paths,
        )?);
        let mut queue = mode == Delivery::Queue;
        if mode == Delivery::Steer {
            // A forward can become blocked by an approval during upload.
            // The metrics-only response omits the task's blocking status.
            let mut route = resource("tasks", &self.item.task, "");
            if !self.forwarded {
                route.push_str("?metrics=true");
            }
            let current = core.get(&route)?;
            queue = Cala::scheduled_turn(&current)
                || (self.forwarded && super::forwarding::must_queue(&current));
            let id = current["session"].s("active_turn_id");
            if !queue && !id.is_empty() {
                self.turn = Some(id.to_owned());
            }
        }
        Ok((self, queue))
    }

    pub(crate) fn note_text(&mut self, text: &str) {
        if !self.forwarded {
            let expected = if self.cleared { "" } else { &self.item.text };
            self.edited |= text != expected;
        }
    }

    // The pending operation owns the original until Core confirms it.
    fn restore_text(&mut self, prefs: &mut Preferences) -> bool {
        if !self.cleared || self.edited {
            return false;
        }
        self.cleared = false;
        prefs.set_draft(self.item.task.clone(), self.item.text.clone());
        true
    }

    pub(crate) fn note_changes(
        &mut self,
        text: &str,
        paths: &[PathBuf],
        uploads: &[Value],
        references: &[Value],
    ) {
        if self.forwarded {
            return;
        }
        self.references_edited |= self.item.references != references;
        self.note_text(text);
        self.files_edited |=
            self.paths != paths || self.item.uploads.get(..self.existing) != Some(uploads);
    }

    // Once uploaded, a path is no longer the identity of the attachment.
    // Move the comparison baseline with the draft so this isn't seen as an edit.
    fn pin_uploads(&mut self, prefs: &mut Preferences) -> bool {
        if self.forwarded || self.files_edited || self.paths.is_empty() {
            return false;
        }
        let id = &self.item.task;
        prefs.draft_files.remove(id);
        prefs
            .draft_uploads
            .insert(id.clone(), self.item.uploads.clone());
        self.paths.clear();
        self.existing = self.item.uploads.len();
        true
    }

    fn refresh_saved(&mut self, prefs: &Preferences) {
        let id = &self.item.task;
        self.note_changes(
            prefs.drafts.get(id).map_or("", String::as_str),
            prefs.draft_files.get(id).map_or(&[], Vec::as_slice),
            prefs.draft_uploads.get(id).map_or(&[], Vec::as_slice),
            prefs.draft_references.get(id).map_or(&[], Vec::as_slice),
        );
    }

    fn retry_after_rejection(&self, live: bool, error: &str) -> Option<Delivery> {
        if !live || (!self.forwarded && !self.item.uploads.is_empty()) {
            return None;
        }
        if self.turn.is_some()
            && conflict(
                error,
                &["No active turn", "No live session", "Active turn changed"],
            )
        {
            return Some(Delivery::Reply);
        }
        busy(error).then_some(Delivery::Queue)
    }

    fn refresh(&mut self, app: &Cala, cx: &App) {
        let id = &self.item.task;
        if let Some(chat) = app.entry(id) {
            self.edited |= chat.input.read(cx).is_composing();
            self.note_changes(
                &chat.input.read(cx).value(),
                chat.files.paths(),
                &chat.uploads,
                &chat.references,
            );
        } else {
            self.refresh_saved(&app.prefs);
        }
    }
}

impl Preferences {
    // After an interrupted POST, make the original available while the
    // receipt is unknown. Older saved operations may still have local paths.
    pub(super) fn recover_pending_drafts(&mut self) {
        let mut pending = std::mem::take(&mut self.unknown);
        for message in pending
            .values_mut()
            .filter(|p| p.cleared || !p.paths.is_empty())
        {
            message.refresh_saved(self);
            message.restore_text(self);
            message.pin_uploads(self);
        }
        self.unknown = pending;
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
    // Uploads and the active-turn lookup can take longer than the POST itself.
    // The original draft was snapshotted before starting this job.
    pub(super) fn clear_preparing_text(
        &mut self,
        pending: &mut Pending,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if !pending.item.text.is_empty()
            && let Some(chat) = self.chat_mut(&pending.item.task)
        {
            pending.cleared = true;
            chat.input.update(cx, |s, cx| s.set_value("", w, cx));
            self.prefs.drafts.remove(&pending.item.task);
        }
    }

    pub(super) fn cancel_preparation(&mut self, mut pending: Pending, w: &mut Window, cx: &mut Cx) {
        self.outbox.remove_prompt(&pending.item.id);
        if pending.cleared {
            pending.refresh(self, cx);
            if pending.edited {
                pending.item.stage = Stage::Paused;
                self.prefs.queue.push(pending.item);
            } else {
                self.restore_pending_text(&mut pending, w, cx);
            }
            self.prefs.save_in_background(cx);
        }
    }

    fn restore_pending_text(&mut self, pending: &mut Pending, w: &mut Window, cx: &mut Cx) {
        if pending.restore_text(&mut self.prefs)
            && let Some(chat) = self.chat_mut(&pending.item.task)
        {
            chat.input
                .update(cx, |s, cx| s.set_value(pending.item.text.clone(), w, cx));
        }
    }

    pub(super) fn issue_message(&mut self, mut pending: Pending, w: &mut Window, cx: &mut Cx) {
        pending.refresh(self, cx);
        let id = pending.item.task.clone();
        if pending.pin_uploads(&mut self.prefs)
            && let Some(chat) = self.chat_mut(&id)
        {
            chat.files = attachment::Selection::default();
            chat.uploads.clone_from(&pending.item.uploads);
        }
        let send = pending.item.clone();
        let key = send.id.clone();
        let turn = pending.turn.clone();
        let forwarded = pending.forwarded;
        let clear = !forwarded && !pending.edited && !pending.cleared && !send.text.is_empty();
        if clear {
            pending.cleared = true;
            self.prefs.drafts.remove(&id);
        }
        self.prefs.unknown.insert(id.clone(), pending);
        if !self.persist_drafts(cx) {
            let mut pending = self.prefs.unknown.remove(&id).unwrap();
            self.outbox.remove_prompt(&key);
            if clear {
                pending.restore_text(&mut self.prefs);
            } else {
                self.cancel_preparation(pending, w, cx);
            }
            self.outbox.sending.remove(&id);
            if forwarded {
                self.forward_result(id, Err(tr("draftSaveFailed")), w, cx);
            }
            cx.notify();
            return;
        }
        if forwarded {
            self.outbox.forward_key = Some(key.clone());
        } else if clear && let Some(chat) = self.chat_mut(&id) {
            chat.input.update(cx, |s, cx| s.set_value("", w, cx));
            cx.notify();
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
        if pending.item.restore_from.is_none() {
            self.outbox.remove_prompt(&pending.item.id);
        }
        self.outbox.sending.remove(id);
        self.prefs.queue.push(pending.item.clone());
        if !self.persist_drafts(cx) {
            self.prefs.queue.pop();
            if pending.forwarded {
                self.forward_result(id.clone(), Err(tr("draftSaveFailed")), w, cx);
            }
            self.cancel_preparation(pending, w, cx);
            cx.notify();
            return;
        }
        if pending.forwarded {
            self.forward_result(id.clone(), Ok(crate::forward::Outcome::Queued), w, cx);
        } else {
            pending.refresh(self, cx);
            self.clear_delivered(&pending, w, cx);
        }
        self.drain_queue(w, cx);
        cx.notify();
    }

    fn clear_delivered(&mut self, pending: &Pending, w: &mut Window, cx: &mut Cx) {
        let id = &pending.item.task;
        if pending.forwarded {
            self.persist_drafts(cx);
            return;
        }
        if let Some(chat) = self.chat_mut(id) {
            if !pending.references_edited {
                chat.references.clear();
            }
            if !pending.cleared && !pending.edited {
                chat.input.update(cx, |s, cx| s.set_value("", w, cx));
            }
            if !pending.files_edited {
                chat.files.clear_sent(&pending.paths);
                chat.uploads.clear();
            }
        }
        if !pending.references_edited {
            self.prefs.draft_references.remove(id);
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
        let dialog = self.outbox.forward_key.as_deref() == Some(key);
        let mut pending = self.prefs.unknown.remove(id).unwrap();
        pending.refresh(self, cx);
        if result.is_err() {
            self.restore_pending_text(&mut pending, w, cx);
        }
        if let Err(e) = &result
            && !api::is_rejected(e)
        {
            self.outbox.remove_prompt(key);
            self.prefs.unknown.insert(id.to_owned(), pending);
            self.prefs.save_in_background(cx);
            if live && dialog {
                self.forward_result(id.to_owned(), Err(tr("deliveryUnknown")), w, cx);
            } else if live {
                self.outbox.failed.insert(id.to_owned(), e.to_string());
                cx.notify();
            }
            return;
        }
        if dialog {
            self.outbox.forward_key = None;
        }
        self.outbox.failed.remove(id);
        match result {
            Ok(v) => {
                self.outbox
                    .accepted_prompt(key, &v, self.entry(id).is_some());
                self.clear_delivered(&pending, w, cx);
                if dialog {
                    self.forward_result(id.to_owned(), Ok(crate::forward::Outcome::Sent), w, cx);
                }
                if live {
                    self.after_send(id, &v, w, cx);
                } else {
                    self.poll_board(true, w, cx);
                }
            }
            Err(e) => {
                let error = e.to_string();
                self.outbox.remove_prompt(key);
                if let Some(mode) = pending.retry_after_rejection(live, &error) {
                    pending.item.id = uuid::Uuid::new_v4().to_string();
                    if mode == Delivery::Reply {
                        pending.turn = None;
                        self.outbox.sending.insert(id.to_owned());
                        if !pending.forwarded
                            && let Some(ch) = self.entry(id)
                        {
                            let after = ch.transcript.last;
                            self.outbox.show_prompt(&pending.item, &[], after);
                        }
                        self.issue_message(pending, w, cx);
                    } else {
                        self.enqueue_message(pending, w, cx);
                    }
                } else if dialog {
                    self.persist_drafts(cx);
                    self.forward_result(id.to_owned(), Err(error), w, cx);
                } else if pending.forwarded
                    || pending.edited
                    || pending.files_edited
                    || pending.references_edited
                {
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
        if result.is_err() {
            self.outbox.remove_prompt(key);
        }
        match result {
            Ok(v) => {
                let item = self.prefs.queue.remove(idx);
                self.outbox
                    .accepted_prompt(key, &v, self.entry(&item.task).is_some());
                if live {
                    self.after_send(&item.task, &v, w, cx);
                } else {
                    self.poll_board(true, w, cx);
                }
            }
            Err(e) if api::is_rejected(&e) => self.prefs.queue[idx].reject(e.to_string()),
            Err(e) => {
                let item = &mut self.prefs.queue[idx];
                item.stage = Stage::Unconfirmed;
                item.error = e.to_string();
            }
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
    use super::{Delivery, Pending, Preferences, Queued, attachment};
    use serde_json::json;

    fn uploaded() -> (Preferences, Pending) {
        let pending = Pending {
            item: Queued {
                task: "host@task".into(),
                id: "operation".into(),
                uploads: vec![
                    json!({"id":"recalled","name":"one.png"}),
                    json!({"id":"original","name":"two.png"}),
                ],
                ..Default::default()
            },
            existing: 1,
            paths: vec!["missing/two.png".into()],
            ..Default::default()
        };
        let mut prefs = Preferences::default();
        let id = pending.item.task.clone();
        prefs.draft_files.insert(id.clone(), pending.paths.clone());
        prefs
            .draft_uploads
            .insert(id, pending.item.uploads[..1].to_vec());
        (prefs, pending)
    }

    #[test]
    fn interrupted_send_restores_only_an_untouched_composer() {
        for draft in ["", "下一条", "原文"] {
            let mut prefs = Preferences::default();
            let id = "session";
            let item = Queued {
                task: id.into(),
                text: "原文".into(),
                ..Default::default()
            };
            let mut pending = Pending::new(item, vec![], false);
            pending.note_text("原文"); // delayed notification, value unchanged
            assert!(!pending.edited);
            pending.cleared = true;
            pending.note_text("");
            assert!(!pending.edited);
            prefs.set_draft(id.into(), draft.into());
            prefs.unknown.insert(id.into(), pending);
            let mut restored: Preferences = serde_json::from_value(json!(prefs)).unwrap();
            restored.recover_queue();
            assert_eq!(
                restored.drafts[id],
                if draft.is_empty() { "原文" } else { draft }
            );
            assert_eq!(restored.unknown[id].edited, !draft.is_empty());
            restored.recover_queue();
            assert_eq!(restored.unknown[id].edited, !draft.is_empty());
        }
    }

    #[test]
    fn live_upload_replaces_paths_without_changing_the_edit_baseline() {
        let (mut prefs, mut pending) = uploaded();
        pending.refresh_saved(&prefs);
        assert!(pending.pin_uploads(&mut prefs));
        pending.refresh_saved(&prefs);
        assert!(!pending.edited && !pending.files_edited);
        assert!(pending.paths.is_empty());
        assert_eq!(prefs.draft_uploads["host@task"], pending.item.uploads);
        assert!(!pending.pin_uploads(&mut prefs));
        assert_eq!(prefs.draft_uploads["host@task"].len(), 2);
    }

    #[test]
    fn restart_uses_uploaded_ids_even_if_the_original_path_disappeared() {
        let (mut prefs, pending) = uploaded();
        let id = "host@task";
        prefs.unknown.insert(id.into(), pending);
        for _ in 0..2 {
            prefs = serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
            prefs.recover_queue();
            let files = attachment::Selection::restore(
                prefs.draft_files.get(id).cloned().unwrap_or_default(),
                false,
            );
            assert!(files.paths().is_empty() && files.missing().is_empty());
            assert_eq!(prefs.draft_uploads[id], prefs.unknown[id].item.uploads);
            assert!(!prefs.unknown[id].files_edited);
            assert!(prefs.queue.is_empty());
        }
        prefs.unknown.remove(id);
        assert_eq!(prefs.draft_uploads[id][1]["id"], "original");
    }

    #[test]
    fn restored_draft_does_not_read_a_replacement_at_the_same_path() {
        let (mut prefs, mut pending) = uploaded();
        let id = "host@task";
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("two.png");
        std::fs::write(&file, b"original").unwrap();
        pending.paths = vec![file.clone()];
        prefs.draft_files.insert(id.into(), pending.paths.clone());
        prefs.unknown.insert(id.into(), pending);
        std::fs::write(&file, b"replacement").unwrap();
        prefs.recover_queue();
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(dir).unwrap();
        assert!(!prefs.draft_files.contains_key(id));
        assert_eq!(prefs.draft_uploads[id][1]["id"], "original");
        assert_eq!(prefs.unknown[id].existing, 2);
    }

    #[test]
    fn recovery_preserves_edits_and_keeps_original_uploads_separate() {
        let (mut prefs, pending) = uploaded();
        let id = "host@task";
        prefs.unknown.insert(id.into(), pending);
        prefs.drafts.insert(id.into(), "new text".into());
        prefs.draft_files.insert(id.into(), vec!["new.png".into()]);
        prefs.draft_uploads.remove(id);
        prefs.recover_queue();
        let pending = &prefs.unknown[id];
        assert!(pending.edited && pending.files_edited);
        assert_eq!(pending.item.uploads[1]["id"], "original");
        assert_eq!(prefs.drafts[id], "new text");
        assert_eq!(prefs.draft_files[id][0], std::path::Path::new("new.png"));
        assert!(!prefs.draft_uploads.contains_key(id));
    }

    #[test]
    fn attachment_conflicts_never_fall_back_to_another_write() {
        let (_, mut pending) = uploaded();
        pending.turn = Some("turn".into());
        for (reason, mode) in [
            ("Task is still active", Delivery::Queue),
            ("Session compaction in progress", Delivery::Queue),
            ("Active turn changed", Delivery::Reply),
            ("No live session", Delivery::Reply),
        ] {
            let error = format!("HTTP 409 · {reason}");
            for live in [true, false] {
                assert_eq!(pending.retry_after_rejection(live, &error), None);
            }
            let mut text = pending.clone();
            text.item.uploads.clear();
            assert_eq!(text.retry_after_rejection(true, &error), Some(mode));
            assert_eq!(text.retry_after_rejection(false, &error), None);
        }
    }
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
        pending.note_changes("hello", &["图片.png".into()], &[json!({"id":"held"})], &[]);
        assert!(!pending.edited && !pending.files_edited);
        pending.note_changes("新草稿", &["图片.png".into()], &[json!({"id":"held"})], &[]);
        pending.note_changes("hello", &["图片.png".into()], &[json!({"id":"held"})], &[]);
        assert!(pending.edited && !pending.files_edited);
        prefs.unknown.insert(pending.item.task.clone(), pending);
        let mut prefs: Preferences =
            serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        let saved = prefs.unknown.get_mut("remote@task").unwrap();
        assert_eq!(saved.item.id, "op");
        assert_eq!(saved.turn.as_deref(), Some("turn"));
        saved.note_changes("hello", &[], &[], &[]);
        assert!(saved.edited && saved.files_edited);
    }

    #[test]
    fn forward_restart_does_not_pin_files_into_identical_target_draft() {
        let (mut prefs, mut pending) = uploaded();
        let id = "host@task";
        pending.forwarded = true;
        pending.item.references = vec![json!({"source_task_id":"from","text":"quote"})];
        prefs
            .draft_references
            .insert(id.into(), pending.item.references.clone());
        prefs.unknown.insert(id.into(), pending);
        let mut prefs: Preferences = serde_json::from_value(json!(prefs)).unwrap();
        prefs.recover_queue();
        let pending = &prefs.unknown[id];
        assert!(pending.forwarded);
        assert_eq!(prefs.draft_files[id], pending.paths);
        assert_eq!(prefs.draft_uploads[id], pending.item.uploads[..1]);
        assert_eq!(prefs.draft_references[id], pending.item.references);
        let busy = "HTTP 409 · Task is still active";
        assert_eq!(
            pending.retry_after_rejection(true, busy),
            Some(Delivery::Queue)
        );
        assert_eq!(pending.retry_after_rejection(false, busy), None);
    }

    #[test]
    fn reference_edits_are_independent_of_text_and_files() {
        let mut pending = Pending::default();
        let original = [json!({"source_task_id":"from","text":"quote"})];
        pending.item.references = original.to_vec();
        pending.note_changes("", &[], &[], &original);
        assert!(!pending.references_edited);
        pending.note_changes("", &[], &[], &[]);
        pending.note_changes("", &[], &[], &original);
        assert!(pending.references_edited && !pending.edited && !pending.files_edited);
    }
}
