//! Display-only rows. The durable outbox still owns the write and any retry.
//! A reply can reach the event feed before or after its HTTP receipt.
use super::*;
use transcript::{EventPage, Message, Role};

pub(super) struct LocalPrompt {
    task: String,
    key: String,
    message: Message,
    after: i64,
    start: Option<i64>,
}

impl Outbox {
    pub(crate) fn outgoing<'a>(&'a self, task: &'a str) -> impl Iterator<Item = &'a Message> {
        self.local
            .iter()
            .filter(move |p| p.task == task)
            .map(|p| &p.message)
    }

    pub(super) fn show_prompt(&mut self, item: &Queued, files: &[std::path::PathBuf], after: i64) {
        // Local IDs live outside the Core event range. Keep equal text distinct.
        let event = self.local.last().map_or(-1, |p| p.message.event - 1);
        let mut message = Message::local(event, Role::User, &item.text, "");
        message.status = "running".into();
        message.references.clone_from(&item.references);
        message.attachments = item
            .uploads
            .iter()
            .map(|v| v.s("name").to_owned())
            .chain(files.iter().map(|p| p.to_string_lossy().into_owned()))
            .collect();
        self.local.push(LocalPrompt {
            task: item.task.clone(),
            key: item.id.clone(),
            message,
            after,
            start: None,
        });
    }

    pub(crate) fn leave_transcript(&mut self) {
        // On reopen, accepted prompts come from the authoritative tail page.
        self.local.retain(|p| p.start.is_none());
    }

    pub(super) fn has_prompt(&self, key: &str) -> bool {
        self.local.iter().any(|p| p.key == key)
    }

    pub(super) fn remove_prompt(&mut self, key: &str) {
        self.local.retain(|p| p.key != key);
    }

    pub(super) fn accepted_prompt(&mut self, key: &str, result: &Value, open: bool) {
        if !open {
            self.remove_prompt(key);
        } else if let Some(p) = self.local.iter_mut().find(|p| p.key == key) {
            // Steer receipts only have a turn ID, not an event cursor.
            p.start = Some(result.n("start"));
        }
    }

    pub(crate) fn received_prompts(&mut self, task: &str, page: &EventPage, last: i64) {
        self.local.retain(|p| {
            p.task != task
                || !(p.start.is_some_and(|start| start > 0 && last >= start)
                    || page.includes_prompt(&p.key, p.after, &p.message))
        });
    }
}

impl Cala {
    pub(crate) fn outgoing_actions(&self, ch: &session::Chat, m: &Message, cx: &mut Cx) -> Div {
        let c = self.colors;
        let mut actions = row().h(px(28.)).gap(px(4.)).items_center();
        // A reply waiting for session restoration can still be recalled.
        if let Some(local) = self
            .outbox
            .local
            .iter()
            .find(|p| p.message.event == m.event)
            && self
                .prefs
                .queued(&ch.id)
                .any(|q| q.id == local.key && q.stage == Stage::Waiting)
        {
            let key = local.key.clone();
            actions = actions.child(
                tool_sized("recall", "corner-up-right", 14., c, cx, move |a, w, cx| {
                    a.recall(&key, w, cx)
                })
                .size(px(22.))
                .tool_label(tr("restoreQueuedMessage")),
            );
        }
        actions.child(
            div()
                .id("local-sending")
                .aria_label(tr("sending"))
                .child(icon("loader-circle", 14., c.sub)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{EventPage, Outbox, Queued};
    use serde_json::json;

    #[test]
    fn equal_prompts_reconcile_by_operation_and_session_in_either_order() {
        let mut outbox = Outbox::default();
        for (task, key) in [("a", "first"), ("a", "second"), ("b", "third")] {
            outbox.show_prompt(
                &Queued {
                    task: task.into(),
                    id: key.into(),
                    text: "继续".into(),
                    ..Default::default()
                },
                &[],
                7,
            );
        }
        let event = |key: &str| {
            EventPage::from(json!({"events":[
                {"id":8, "kind":"message.steered", "payload":{"prompt":"继续","operation_id":key}}
            ]}))
        };
        outbox.received_prompts("a", &event("another-device"), 8);
        assert_eq!(outbox.outgoing("a").count(), 2);
        outbox.received_prompts("a", &event("first"), 8);
        outbox.accepted_prompt("first", &json!({"turnId":"turn"}), true);
        assert_eq!(outbox.outgoing("a").count(), 1);
        outbox.accepted_prompt("second", &json!({"start":10}), true);
        outbox.received_prompts("a", &event("first"), 8);
        assert!(outbox.has_prompt("second"));
        outbox.received_prompts("a", &EventPage::from(json!({"events":[]})), 10);
        assert_eq!(outbox.outgoing("a").count(), 0);
        assert_eq!(outbox.outgoing("b").count(), 1);
    }
}
