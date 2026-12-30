//! Forwards use the same outbox as the composer, but never own its contents.
use super::*;
use crate::forward::{Draft, Outcome};
use std::path::PathBuf;

pub(super) fn must_queue(task: &Value) -> bool {
    // A reply reminder changes the badge, but a completed turn can accept
    // a reply immediately. Only an actual blocking request holds the queue.
    matches!(
        task.s("status"),
        "waiting_for_approval" | "needs_input" | "queued" | "starting"
    )
}

impl Cala {
    pub(crate) fn forward_action(&self, task: &str) -> Delivery {
        let t = self.board.task(task);
        if must_queue(t) {
            return Delivery::Queue;
        }
        self.delivery_for(task, self.entry(task), t, false)
    }

    pub(crate) fn deliver_forward(
        &mut self,
        task: String,
        draft: Draft,
        save_draft: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if save_draft {
            self.outbox.forward_key = None;
            let result = self.append_forward(&task, draft, w, cx);
            self.forward_result(task, result, w, cx);
            return;
        }
        let error = if self.outbox.sending.contains(&task) {
            Some("sending")
        } else if self.prefs.unknown.contains_key(&task) {
            Some("previousDeliveryIsUnconfirmed")
        } else if draft.files.len() + draft.uploads.len() > attachment::MAX_FILES {
            Some("upTo8Attachments8MiBEach")
        } else if self.core.is_none() {
            Some("connectionFailed")
        } else {
            None
        };
        if let Some(key) = error {
            self.forward_result(task, Err(tr(key)), w, cx);
            return;
        }
        self.outbox.forward_key = None;
        let mode = self.forward_action(&task);
        let item = Queued {
            id: uuid::Uuid::new_v4().to_string(),
            task,
            text: draft.prompt,
            uploads: draft.uploads,
            references: vec![draft.reference],
            ..Default::default()
        };
        self.start_delivery(item, draft.files, mode, true, w, cx);
    }

    fn append_forward(
        &mut self,
        task: &str,
        draft: Draft,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Result<Outcome, String> {
        // A split or race pane can have edits newer than the debounced disk snapshot.
        let previous = ComposerDraft::saved(&self.prefs, task);
        let mut next = match self.entry(task) {
            Some(chat) => ComposerDraft {
                text: chat.input.read(cx).value().to_string(),
                files: chat.files.paths().to_vec(),
                uploads: chat.uploads.clone(),
                references: chat.references.clone(),
            },
            None => previous.clone(),
        };
        next.append(draft)?;
        next.write(&mut self.prefs, task);
        if self.prefs.try_save().is_err() {
            previous.write(&mut self.prefs, task);
            return Err(tr("draftSaveFailed"));
        }
        if let Some(chat) = self.chat_mut(task) {
            chat.files = attachment::Selection::restore(next.files, false);
            chat.uploads = next.uploads;
            chat.references = next.references;
            if &*chat.input.read(cx).value() != next.text.as_str() {
                chat.input.update(cx, |s, cx| s.set_value(next.text, w, cx));
            }
            self.chat_layer.update(cx, |_, cx| cx.notify());
        }
        Ok(Outcome::Draft)
    }
}

#[derive(Clone)]
struct ComposerDraft {
    text: String,
    files: Vec<PathBuf>,
    uploads: Vec<Value>,
    references: Vec<Value>,
}

impl ComposerDraft {
    fn saved(prefs: &Preferences, task: &str) -> Self {
        Self {
            text: prefs.drafts.get(task).cloned().unwrap_or_default(),
            files: prefs.draft_files.get(task).cloned().unwrap_or_default(),
            uploads: prefs.draft_uploads.get(task).cloned().unwrap_or_default(),
            references: prefs
                .draft_references
                .get(task)
                .cloned()
                .unwrap_or_default(),
        }
    }

    fn write(&self, prefs: &mut Preferences, task: &str) {
        prefs.set_draft(task.to_owned(), self.text.clone());
        prefs.set_draft_parts(task, &self.files, &self.uploads, &self.references);
    }

    fn append(&mut self, draft: Draft) -> Result<(), String> {
        if self.references.len() >= MAX_REFERENCES {
            return Err(tr("upTo8References"));
        }
        if self.files.len() + self.uploads.len() + draft.files.len() + draft.uploads.len()
            > attachment::MAX_FILES
        {
            return Err(tr("upTo8Attachments8MiBEach"));
        }
        let note = draft.prompt.trim();
        if !note.is_empty() {
            let end = self.text.trim_end().len();
            self.text.truncate(end);
            if !self.text.is_empty() {
                self.text.push_str("\n\n");
            }
            self.text.push_str(note);
        }
        self.references.push(draft.reference);
        self.files.extend(draft.files);
        self.uploads.extend(draft.uploads);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;

    fn quote() -> Value {
        json!({"source_task_id":"source", "source_event_id":19, "text":"原文"})
    }

    #[test]
    fn quote_only_queue_round_trip_and_commands_as_notes() {
        let mut prefs = Preferences::default();
        prefs.queue.push(Queued {
            task: "remote@task".into(),
            references: vec![quote()],
            ..Default::default()
        });
        let mut prefs: Preferences = serde_json::from_value(json!(prefs)).unwrap();
        prefs.recover_queue();
        let item = prefs.queued("remote@task").next().unwrap();
        assert_eq!(item.preview(), "原文");
        assert_eq!(item.payload(None)["prompt"], "");
        assert_eq!(item.payload(None)["references"], json!([quote()]));
        let steer = item.payload(Some("turn"));
        assert_eq!(steer["expected_turn_id"], "turn");
        assert_eq!(steer["references"], json!([quote()]));
        assert_eq!(side("/side check", &item.references), None);
        for cmd in ["/clear", "/compact"] {
            assert!(between_turns(cmd, &[]));
            assert!(!between_turns(cmd, &item.references));
        }
    }

    #[test]
    fn pending_requests_always_queue() {
        for state in ["waiting_for_approval", "needs_input", "starting", "queued"] {
            assert!(must_queue(&json!({"status":state})));
        }
        for state in ["completed", "failed", "interrupted", "running"] {
            assert!(!must_queue(&json!({"status":state})));
        }
    }

    #[test]
    fn reply_reminders_do_not_block_follow_up_messages() {
        for kind in ["reply", "unknown", "checking"] {
            let task = json!({"status":"completed", "attention":{"kind":kind}});
            assert!(!must_queue(&task));
        }
    }

    #[test]
    fn append_preserves_scoped_drafts_and_rejects_overflow_atomically() {
        let mut prefs: Preferences = serde_json::from_value(json!({
            "drafts":{"t":"local","remote@t":"原稿  "},
            "draft_files":{"remote@t":["a.txt"]},
            "draft_uploads":{"remote@t":[{"id":"a"}]}
        }))
        .unwrap();
        let id = "remote@t";
        let mut draft = ComposerDraft::saved(&prefs, id);
        draft
            .append(Draft {
                prompt: " 附言 ".into(),
                reference: quote(),
                files: vec!["b.txt".into()],
                uploads: vec![json!({"id":"b"})],
            })
            .unwrap();
        draft.write(&mut prefs, id);
        let prefs: Preferences = serde_json::from_value(json!(prefs)).unwrap();
        assert_eq!(prefs.drafts["t"], "local");
        assert_eq!(prefs.drafts[id], "原稿\n\n附言");
        assert_eq!(prefs.draft_references[id], vec![quote()]);
        assert_eq!(
            prefs.draft_uploads[id],
            vec![json!({"id":"a"}), json!({"id":"b"})]
        );
        assert_eq!(
            prefs.draft_files[id],
            vec![PathBuf::from("a.txt"), PathBuf::from("b.txt")]
        );
        let mut next = ComposerDraft::saved(&prefs, id);
        let extra = Draft {
            reference: quote(),
            prompt: "extra".into(),
            ..Default::default()
        };
        next.files.resize(7, "x".into());
        assert!(next.append(extra.clone()).is_err());
        assert_eq!(next.references.len(), 1);
        next.files.clear();
        next.references.resize(MAX_REFERENCES, quote());
        assert!(next.append(extra).is_err());
        assert_eq!(next.text, prefs.drafts[id]);
        assert_eq!(next.uploads, prefs.draft_uploads[id]);
    }
}
