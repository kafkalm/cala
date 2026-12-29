//! The active session owns one pending write for both composers. Pane switches
//! and application exit sample the live inputs, even if the timer has not run.
use super::*;

impl Cala {
    /// The owner keeps one timer. Replacing the task or closing its form cancels it.
    pub(crate) fn draft_timer(
        w: &mut Window,
        cx: &mut Cx,
        ms: u64,
        save: fn(&mut Self, &mut Cx),
    ) -> Task<()> {
        cx.spawn_in(w, async move |weak, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(ms))
                .await;
            let _ = weak.update(cx, save);
        })
    }

    pub(crate) fn schedule_draft_save(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = &mut self.chat else { return };
        self.pending_exit = None;
        ch.draft_save = Some(Self::draft_timer(w, cx, 350, Self::flush_draft_save));
    }

    pub(crate) fn flush_draft_save(&mut self, cx: &mut Cx) {
        if self.chat.as_ref().is_some_and(|ch| ch.draft_save.is_some()) {
            self.save_draft(cx)
        }
    }

    fn collect_draft(&mut self, cx: &App) {
        let Some(ch) = &mut self.chat else { return };
        ch.draft_save = None;
        let text = ch.input.read(cx).value();
        if let Some(pending) = self.prefs.unknown.get_mut(&ch.id) {
            pending.note_changes(&text, ch.files.paths(), &ch.uploads);
        }
        self.prefs.set_draft(ch.id.clone(), text.to_string());
        if let Some(side) = &ch.side_input {
            let value = side.read(cx).value();
            let draft = match self.side_questions.get(&ch.id) {
                Some(pending) => pending.recover(&value),
                None => value.to_string(),
            };
            self.prefs.set_draft(format!("side:{}", ch.id), draft);
        }
        if ch.files.paths().is_empty() {
            self.prefs.draft_files.remove(&ch.id);
        } else {
            self.prefs
                .draft_files
                .insert(ch.id.clone(), ch.files.paths().to_vec());
        }
        if ch.uploads.is_empty() {
            self.prefs.draft_uploads.remove(&ch.id);
        } else {
            self.prefs
                .draft_uploads
                .insert(ch.id.clone(), ch.uploads.clone());
        }
    }

    fn collect_reading(&mut self) {
        let Some(ch) = &self.chat else { return };
        if ch.transcript.last == 0 || ch.seeking.is_some() {
            return;
        }
        let position = ch.list.logical_scroll_top();
        if ch.list.is_following_tail() {
            self.prefs.reading.remove(&ch.id);
        } else if let Some(row) = ch
            .transcript
            .rows
            .get(position.item_ix.saturating_sub(ch.prefix()))
        {
            self.prefs
                .reading
                .insert(ch.id.clone(), (row.event, position.offset_in_item.into()));
        }
    }

    fn collect_session(&mut self, cx: &App) {
        self.collect_reading();
        self.collect_answers(cx);
        self.collect_tabs(cx);
        self.collect_draft(cx);
    }

    pub(crate) fn persist_drafts(&mut self, cx: &mut Cx) -> bool {
        let failed = self.prefs.try_save().is_err();
        if failed != self.outbox.draft_unsaved {
            self.outbox.draft_unsaved = failed;
            cx.notify()
        }
        !failed
    }

    pub(crate) fn save_draft(&mut self, cx: &mut Cx) {
        if self.chat.is_some() {
            self.collect_draft(cx);
            self.persist_drafts(cx);
        }
    }

    pub(crate) fn save_session_state(&mut self, cx: &mut Cx) {
        if self.chat.is_some() {
            self.collect_session(cx);
            self.persist_drafts(cx);
        }
    }

    pub(crate) fn save_for_exit(&mut self, exit: application::Exit, cx: &mut Cx) -> bool {
        self.collect_session(cx);
        let form = self.panel == Some(Panel::Form) && self.collect_creation(cx);
        // On macOS, reopening a closed window starts on All Projects. The
        // drafts above must still be captured under their original scope.
        let project = (cfg!(target_os = "macos") && exit == application::Exit::Window)
            .then(|| std::mem::take(&mut self.prefs.project));
        if self.persist_drafts(cx) {
            return true;
        }
        if let Some(project) = project {
            self.prefs.project = project;
        }
        if form {
            self.error = tr("draftSaveFailed");
            cx.notify();
        }
        !form && self.chat.is_none()
    }
}
