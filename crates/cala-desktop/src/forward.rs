//! A forward is staged independently of either conversation's composer.
//! Keep the chooser alive across the round trip through the ordinary new-topic form.
use super::*;
use std::path::PathBuf;

mod dialog;
mod messages;
mod references;
mod targets;

#[derive(Clone, Default)]
pub(crate) struct Draft {
    pub(crate) reference: Value,
    pub(crate) prompt: String,
    pub(crate) files: Vec<PathBuf>,
    pub(crate) uploads: Vec<Value>,
}

pub(super) struct Dialog {
    source: String,
    event: i64,
    reference: Value,
    quote: Entity<TextareaState>,
    editing: bool,
    pub(super) search: Entity<InputState>,
    pub(super) project: String,
    targets: targets::Targets,
    pub(super) note: Entity<TextareaState>,
    files: attachment::Selection,
    uploads: Vec<Value>,
    tray: ScrollHandle,
}

pub(super) struct Receipt {
    event: i64,
    task: String,
    text: String,
    _expiry: Task<()>,
}

pub(crate) enum Outcome {
    Draft,
    Queued,
    Sent,
}

impl Dialog {
    // Existing uploads are scoped to their Core. Keep them on the source
    // draft so switching back restores them, while local files travel.
    fn target_uploads(&self) -> &[Value] {
        match self.targets.selected() {
            Some(t) if owner(&t.id) != owner(&self.source) => &[],
            _ => &self.uploads,
        }
    }

    fn draft(&self, uploads: &[Value], cx: &App) -> Draft {
        let mut reference = self.reference.clone();
        let text = self.quote.read(cx).value();
        if text.trim() != reference.s("text").trim() {
            reference["excerpt"] = json!(true);
        }
        reference["text"] = json!(text.trim());
        Draft {
            reference,
            prompt: self.note.read(cx).value().to_string(),
            files: self.files.paths().to_vec(),
            uploads: uploads.to_vec(),
        }
    }
    fn ready(&self, cx: &App) -> bool {
        !self.quote.read(cx).value().trim().is_empty() && self.files.missing().is_empty()
    }
    fn composing(&self, cx: &App) -> bool {
        self.search.read(cx).is_composing()
            || self.note.read(cx).is_composing()
            || self.quote.read(cx).is_composing()
    }
}

impl Cala {
    fn open_forward(
        &mut self,
        source: String,
        event: i64,
        draft: Draft,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let search = ui::form::entry("", &tr("searchSessionsOrTopics"), false, w, cx);
        let quote = cx.new(|cx| {
            TextareaState::new(w, cx)
                .auto_grow(4, 9)
                .default_value(draft.reference.s("text").to_owned())
        });
        let note = cx.new(|cx| {
            TextareaState::new(w, cx)
                .auto_grow(2, 6)
                .placeholder(tr("forwardNotePlaceholder"))
                .default_value(draft.prompt)
        });
        ui::form::bind(
            &search,
            w,
            cx,
            |a, s, _, cx| {
                if a.popup.forward.as_ref().is_some_and(|d| d.search == *s) {
                    a.filter_forwards(cx);
                }
            },
            |a, _, w, cx| a.submit_forward(false, w, cx),
        );
        for input in [&note, &quote] {
            cx.subscribe_in(input, w, |a, input, event, w, cx| {
                if !matches!(event, InputEvent::Change) || a.panel != Some(Panel::Forward) {
                    return;
                }
                let Some(d) = a.popup.forward.as_ref() else {
                    return;
                };
                if *input == d.note {
                    a.composer_changed(w, cx);
                } else if *input != d.quote {
                    return;
                }
                // A late receipt only owns the exact submission, never new edits.
                a.outbox.forward_key = None;
                a.error.clear();
                cx.notify();
            })
            .detach();
        }
        self.completions.clear();
        self.popup.forward = Some(Box::new(Dialog {
            source,
            event,
            reference: draft.reference,
            quote,
            editing: false,
            search: search.clone(),
            project: String::new(),
            targets: Default::default(),
            note,
            files: attachment::Selection::restore(draft.files, false),
            uploads: draft.uploads,
            tray: ScrollHandle::new(),
        }));
        self.show(Panel::Forward, w, cx);
        self.update_forward_targets(true);
        search.update(cx, |s, cx| s.focus(w, cx));
    }

    fn create_from_forward(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(d) = &self.popup.forward else { return };
        if self.busy || !d.ready(cx) || d.composing(cx) {
            return;
        }
        let project = self
            .board
            .topic(self.board.task(&d.source).s("topic_id"))
            .s("project_id")
            .to_owned();
        let draft = d.draft(&d.uploads, cx);
        self.outbox.forward_key = None;
        self.completions.clear();
        self.forward_creation(&project, draft, w, cx);
    }

    pub(crate) fn back_to_forward(&mut self, draft: Draft, w: &mut Window, cx: &mut Cx) {
        let Some(d) = self.popup.forward.as_mut() else {
            return;
        };
        d.files = attachment::Selection::restore(draft.files, false);
        d.uploads = draft.uploads;
        d.note.update(cx, |s, cx| s.set_value(draft.prompt, w, cx));
        let search = d.search.clone();
        self.popup.expanded_reference = None;
        self.completions.clear();
        self.show(Panel::Forward, w, cx);
        self.refresh_forward_targets();
        search.update(cx, |s, cx| s.focus(w, cx));
    }

    fn submit_forward(&mut self, save: bool, w: &mut Window, cx: &mut Cx) {
        let Some(d) = self.popup.forward.as_ref() else {
            return;
        };
        let Some(target) = d.targets.selected() else {
            return;
        };
        if self.panel != Some(Panel::Forward)
            || self.busy
            || (!save && target.offline)
            || !d.ready(cx)
            || d.composing(cx)
        {
            return;
        }
        let draft = d.draft(d.target_uploads(), cx);
        self.busy = true;
        self.error.clear();
        self.completions.clear();
        self.deliver_forward(target.id.clone(), draft, save, w, cx);
        cx.notify();
    }

    pub(crate) fn forward_result(
        &mut self,
        task: String,
        result: Result<Outcome, String>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        self.busy = false;
        let Some(d) = &self.popup.forward else { return };
        let mode = match result {
            Ok(mode) => mode,
            Err(e) => {
                self.error = e;
                cx.notify();
                return;
            }
        };
        let (source, event) = (d.source.clone(), d.event);
        let to = self.board.task(&task);
        let name = directory::session_heading(to, self.board.topic(to.s("topic_id")), None);
        let text = tr(match mode {
            Outcome::Draft => "draftedTo",
            Outcome::Queued => "queuedTo",
            Outcome::Sent => "forwardedTo",
        })
        .replace("{target}", &name);
        self.dismiss(w, cx);
        let Some(ch) = self.chat_mut(&source) else {
            return;
        };
        let expiry = cx.spawn_in(w, async move |weak, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(10))
                .await;
            let _ = weak.update(cx, |a, cx| {
                if let Some(ch) = a.chat_mut(&source) {
                    ch.forward_receipt = None;
                    a.chat_layer.update(cx, |_, cx| cx.notify());
                }
            });
        });
        ch.forward_receipt = Some(Receipt {
            event,
            task,
            text,
            _expiry: expiry,
        });
        self.chat_layer.update(cx, |_, cx| cx.notify());
    }

    pub(crate) fn forward_receipt(
        &self,
        task: &str,
        event: i64,
        _w: &mut Window,
        cx: &mut Cx,
    ) -> Option<Div> {
        let r = self
            .entry(task)?
            .forward_receipt
            .as_ref()
            .filter(|r| r.event == event)?;
        let c = self.colors;
        let target = r.task.clone();
        Some(
            row()
                .mx(px(2.))
                .px(px(8.))
                .gap(px(5.))
                .h(px(24.))
                .min_w_0()
                .rounded_full()
                .bg(c.done.opacity(0.11))
                .child(icon("check", 13., c.done))
                .child(label(r.text.clone(), ty::META, c.done).max_w(px(228.)))
                .child(
                    action("go-forward-target", cx, move |a, w, cx| {
                        a.follow_reference(&target, 0, w, cx)
                    })
                    .aria_label(tr("goToTarget"))
                    .gap(px(2.))
                    .px(px(5.))
                    .h(px(20.))
                    .flex_none()
                    .rounded(px(6.))
                    .hover(move |s| s.bg(c.selected))
                    .child(label(tr("goToTarget"), ty::META_ACTION, c.accent))
                    .child(icon("arrow-up-right", 12., c.accent)),
                ),
        )
    }

    fn follow_reference(&mut self, id: &str, event: i64, w: &mut Window, cx: &mut Cx) {
        let task = self.board.task(id);
        let topic = self.board.topic(task.s("topic_id"));
        if topic.is_null() || topic.s("status") == "archived" {
            return;
        }
        let project = topic.s("project_id").to_owned();
        if self.prefs.project != project {
            self.project(&project, w, cx)
        }
        self.open_session(id, false, w, cx);
        if event > 0 {
            self.open_match(event, "", w, cx)
        }
    }

    pub(super) fn forward_key(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Cx) -> bool {
        if self.panel != Some(Panel::Forward) {
            return false;
        }
        let Some(d) = &self.popup.forward else {
            return false;
        };
        if self.busy {
            return matches!(k.key.as_str(), "escape" | "enter" | "up" | "down" | "tab");
        }
        if d.composing(cx) {
            return false;
        }
        let key = k.key.as_str();
        let search = d.search.focus_handle(cx).is_focused(w);
        let note = d.note.focus_handle(cx).is_focused(w);
        if note && self.has_completion() && !k.modifiers.modified() {
            return false;
        }
        match key {
            "escape" => self.back(w, cx),
            "enter"
                if k.modifiers == Modifiers::secondary_key(cx)
                    || (note && self.prefs.matches_key("send", &shortcuts::chord(k))) =>
            {
                self.submit_forward(false, w, cx)
            }
            "up" | "down" if search && !k.modifiers.modified() => {
                let d = self.popup.forward.as_mut().unwrap();
                d.targets.step(key);
                self.outbox.forward_key = None;
                self.completions.clear();
                self.error.clear();
            }
            "tab" if search && !k.modifiers.shift => d.note.update(cx, |s, cx| s.focus(w, cx)),
            "tab" if note && k.modifiers.shift => d.search.update(cx, |s, cx| s.focus(w, cx)),
            _ => return false,
        }
        true
    }
}

pub(super) fn state(a: &Cala, state: &mut Value, cx: &App) {
    state["forward"] = json!(a.panel == Some(Panel::Forward));
    if let Some(d) = &a.popup.forward {
        state["forward_count"] = json!(d.targets.count());
        state["forward_visible"] = json!(d.targets.selected_visible());
        state["forward_target"] = json!(d.targets.selected().map(|item| &item.id));
        state["forward_editing"] = json!(d.editing);
        state["forward_note"] = json!(d.note.read(cx).value().chars().count());
        state["forward_files"] = json!(d.files.paths().len() + d.target_uploads().len());
        state["forward_filter"] = json!(a.popup.project_picker.is_some());
    }
    if let Some(ch) = &a.chat {
        state["draft_quotes"] = json!(ch.references.len());
        state["sent_quotes"] = json!(
            ch.transcript
                .rows
                .iter()
                .map(|m| m.references.len())
                .sum::<usize>()
        );
        state["forward_receipt"] = json!(ch.forward_receipt.is_some());
        state["expanded_quotes"] = json!(ch.expanded_quotes.len());
    }
}
