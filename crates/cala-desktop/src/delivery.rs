//! The outbox belongs to the workspace, not a mounted conversation. Preserve
//! ordering per host-qualified task. A lost receipt must never cause a replay.
use super::*;
use session::active;

mod forwarding;
mod local;
mod receipts;
const MAX_REFERENCES: usize = 8;
pub(crate) use receipts::{Pending, read_unknown};

#[derive(Clone, Serialize, Deserialize, Default, PartialEq, Eq, Debug)]
enum Stage {
    #[default]
    Waiting,
    Sending,
    Unconfirmed,
    Paused,
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub(crate) struct Queued {
    id: String,
    pub(crate) task: String,
    text: String,
    uploads: Vec<Value>,
    references: Vec<Value>,
    restore_from: Option<String>,
    stage: Stage,
    error: String,
}
#[derive(Default)]
pub(crate) struct Outbox {
    local: Vec<local::LocalPrompt>,
    // Keep the dialog associated with a lost receipt until dismissed or retargeted.
    pub(crate) forward_key: Option<String>,
    pub sending: HashSet<String>,
    checking: HashSet<String>,
    restoring: HashMap<String, std::time::Instant>,
    pub draft_unsaved: bool,
    pub failed: HashMap<String, String>,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Delivery {
    Steer,
    Reply,
    Queue,
}
fn between_turns(text: &str, references: &[Value]) -> bool {
    references.is_empty() && matches!(text.trim(), "/clear" | "/compact")
}
fn side<'a>(text: &'a str, references: &[Value]) -> Option<&'a str> {
    if !references.is_empty() {
        return None;
    }
    let rest = text.trim().strip_prefix("/side")?;
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then(|| rest.trim())
}
fn conflict(error: &str, choices: &[&str]) -> bool {
    error.starts_with("HTTP 409") && choices.iter().any(|phrase| error.contains(*phrase))
}
fn busy(error: &str) -> bool {
    conflict(
        error,
        &["Task is still active", "Session compaction in progress"],
    )
}
impl Preferences {
    pub(crate) fn recover_queue(&mut self) {
        self.recover_pending_drafts();
        for item in &mut self.queue {
            if item.stage == Stage::Sending {
                item.stage = Stage::Unconfirmed;
                item.error = tr("deliveryUnknown");
            }
        }
    }
    pub(crate) fn queued(&self, id: &str) -> impl Iterator<Item = &Queued> {
        self.queue.iter().filter(move |it| it.task == id)
    }
    fn queue_blocks_send(&self, id: &str, active: bool) -> bool {
        self.queued(id).any(|m| {
            !active
                || m.stage == Stage::Paused
                || (m.uploads.is_empty() && between_turns(&m.text, &m.references))
        })
    }
}
impl Queued {
    fn payload(&self, turn: Option<&str>) -> Value {
        let mut payload =
            json!({"prompt":self.text, "attachments":self.uploads, "expected_idle":true});
        if !self.references.is_empty() {
            payload["references"] = json!(self.references);
        }
        if let Some(turn) = turn {
            payload["expected_turn_id"] = json!(turn);
        }
        payload
    }

    fn preview(&self) -> &str {
        if self.text.trim().is_empty() {
            self.references.first().map_or(&self.text, |r| r.s("text"))
        } else {
            &self.text
        }
    }

    fn submit(&self, core: &Core, turn: Option<&str>) -> anyhow::Result<Value> {
        let op = if turn.is_some() { "steer" } else { "reply" };
        core.send(
            "POST",
            &resource("tasks", &self.task, op),
            self.payload(turn),
            Some(&self.id),
        )
    }

    fn reject(&mut self, message: String) {
        if self.uploads.is_empty() && busy(&message) {
            self.id = uuid::Uuid::new_v4().to_string();
            self.stage = Stage::Waiting;
            self.error.clear();
        } else {
            self.stage = Stage::Paused;
            self.error = message;
        }
    }
}
const RESTORE_DELAY: Duration = Duration::from_millis(150);
impl Outbox {
    pub fn show_restore(&self, id: &str) -> bool {
        self.restoring
            .get(id)
            .is_some_and(|start| start.elapsed() >= RESTORE_DELAY)
    }
}
impl Cala {
    pub(crate) fn restore_session(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let task = self.board.task(id);
        let session = &task["session"];
        if active(task)
            || task.s("race_state") == "inactive"
            || session.s("native_session_id").is_empty()
            || !matches!(session.s("agent"), "codex" | "claude" | "pi")
            || self.outbox.restoring.contains_key(id)
        {
            return;
        }
        let started = std::time::Instant::now();
        self.outbox.restoring.insert(id.to_owned(), started);
        let waiting = id.to_owned();
        cx.spawn(async move |weak, cx| {
            cx.background_executor().timer(RESTORE_DELAY).await;
            let _ = weak.update(cx, |a, cx| {
                if a.outbox.restoring.get(&waiting) == Some(&started) {
                    cx.notify()
                }
            });
        })
        .detach();
        let key = id.to_owned();
        let route = resource("tasks", id, "session/restore");
        self.job(
            w,
            cx,
            move |api| api.request("POST", &route, Value::Null),
            move |a, result, w, cx| {
                a.outbox.restoring.remove(&key);
                match result {
                    Ok(v) if v == true => a.after_send(&key, &v, w, cx),
                    // Older peers can reply to a task without preloading it.
                    Err(err) if !owner(&key).is_empty() && api::unsupported_peer_route(&err) => (),
                    // Preloading hasn't attempted a send. The next successful task
                    // poll can resume the original FIFO without replaying a write.
                    Err(err) if api::transient(&err) => (),
                    Err(err) => {
                        let message = err.to_string();
                        for it in a
                            .prefs
                            .queue
                            .iter_mut()
                            .filter(|it| it.task == key && it.stage == Stage::Waiting)
                        {
                            a.outbox.remove_prompt(&it.id);
                            it.stage = Stage::Paused;
                            it.error = message.clone();
                        }
                        a.outbox.failed.insert(key, message);
                        a.prefs.save()
                    }
                    _ => (),
                }
                a.drain_queue(w, cx);
                cx.notify()
            },
        )
    }
    fn delivery(&self, chat: &session::Chat, t: &Value, text: &str) -> Delivery {
        self.delivery_for(
            &chat.id,
            Some(chat),
            t,
            chat.attachment_count() == 0 && between_turns(text, &chat.references),
        )
    }

    fn delivery_for(
        &self,
        id: &str,
        chat: Option<&session::Chat>,
        t: &Value,
        command: bool,
    ) -> Delivery {
        let active = active(t);
        if self.prefs.queue_blocks_send(id, active) {
            return Delivery::Queue;
        }
        if !active {
            return if self.outbox.restoring.contains_key(id)
                || chat.is_some_and(|ch| ch.context.running() || ch.compact_operation(t).is_some())
            {
                Delivery::Queue
            } else {
                Delivery::Reply
            };
        }
        // Forward targets need not have an open pane or a session-agents lookup.
        let agents = self.data(if owner(id).is_empty() || chat.is_none() {
            "agents"
        } else {
            "session-agents"
        });
        let can_steer = agents["agents"]
            .items()
            .iter()
            .find(|v| v.s("id") == t["session"].s("agent"))
            .is_some_and(|v| v["capabilities"].yes("steer"));
        if command || Self::scheduled_turn(t) || self.prefs.queue_default || !can_steer {
            Delivery::Queue
        } else {
            Delivery::Steer
        }
    }
    fn waits_for_restore(&self, id: &str, task: &Value) -> bool {
        self.outbox.restoring.contains_key(id)
            && !active(task)
            && self.prefs.queued(id).next().is_none()
    }

    pub(crate) fn send_control(
        &self,
        ch: &session::Chat,
        t: &Value,
        cx: &App,
    ) -> (&'static str, &'static str) {
        let text = ch.input.read(cx).value();
        if self.outbox.sending.contains(&ch.id) {
            return ("loader-circle", "sending");
        }
        if side(&text, &ch.references).is_some() {
            return ("git-branch", "sideChat");
        }
        if self.waits_for_restore(&ch.id, t) {
            return ("arrow-up", "chatSend");
        }
        match self.delivery(ch, t, &text) {
            Delivery::Queue => ("list-plus", "queue"),
            Delivery::Steer => ("corner-down-left", "steerAction"),
            Delivery::Reply => ("arrow-up", "chatSend"),
        }
    }
    pub(crate) fn send_chat(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = self.chat.as_ref() else { return };
        let task = self.board.task(&ch.id);
        if self.core.is_none()
            || ch.config.saving
            || self.outbox.sending.contains(&ch.id)
            || self.prefs.unknown.contains_key(&ch.id)
            || ch.input.read(cx).is_composing()
            || !ch.files.missing().is_empty()
            || task.s("race_state") == "inactive"
            || task.s("status") == "queued"
        {
            return;
        }
        let draft = ch.input.read(cx).value().to_string();
        if draft.trim().is_empty() && ch.attachment_count() == 0 && ch.references.is_empty() {
            return;
        }
        let id = ch.id.clone();
        self.outbox.failed.remove(&id);
        if let Some(question) = side(&draft, &ch.references) {
            if ch.attachment_count() > 0 {
                self.error = tr("sideAttachments");
                cx.notify();
                return;
            }
            self.open_side(Some(question), w, cx);
            return;
        }
        let files = ch.files.paths().to_vec();
        let mode = self.delivery(ch, task, &draft);
        let uploads = ch.uploads.clone();
        if files.len() + uploads.len() > attachment::MAX_FILES {
            self.error = tr("upTo8Attachments8MiBEach");
            cx.notify();
            return;
        }
        let item = Queued {
            id: uuid::Uuid::new_v4().to_string(),
            task: id.clone(),
            text: draft,
            references: ch.references.clone(),
            uploads,
            ..Default::default()
        };
        self.error.clear();
        self.collect_draft(cx);
        self.start_delivery(item, files, mode, false, w, cx);
    }

    fn start_delivery(
        &mut self,
        mut item: Queued,
        files: Vec<std::path::PathBuf>,
        mode: Delivery,
        forwarded: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let id = item.task.clone();
        let task = self.board.task(&id);
        if self.waits_for_restore(&id, task) {
            item.restore_from = Some(task.s("status").to_owned());
        }
        let preview = !forwarded
            && (mode != Delivery::Queue || item.restore_from.is_some())
            && !(item.uploads.is_empty()
                && files.is_empty()
                && between_turns(&item.text, &item.references));
        if preview && let Some(ch) = self.chat.as_mut().filter(|ch| ch.id == id) {
            let after = ch.transcript.last.max(task.n("completed_event"));
            self.outbox.show_prompt(&item, &files, after);
            ch.suggestion.clear();
            ch.dismissed = true;
            self.latest(w, cx);
        }
        self.outbox.sending.insert(id.clone());
        cx.notify();
        // Plain replies need no background work before the durable outbox write.
        let direct = files.is_empty() && mode != Delivery::Steer;
        let mut pending = Pending::new(item, files, forwarded);
        if direct {
            return if mode == Delivery::Queue {
                self.enqueue_message(pending, w, cx)
            } else {
                self.issue_message(pending, w, cx)
            };
        }
        if !forwarded {
            self.prefs.save_in_background(cx);
        }
        if preview {
            self.clear_preparing_text(&mut pending, w, cx);
        }
        let prepare = pending.clone();
        self.job(
            w,
            cx,
            move |api| prepare.prepare(mode, &api),
            move |a, result, w, cx| match result {
                Ok((pending, true)) => a.enqueue_message(pending, w, cx),
                Ok((pending, false)) => a.issue_message(pending, w, cx),
                Err(e) => {
                    a.outbox.sending.remove(&id);
                    a.cancel_preparation(pending, w, cx);
                    if forwarded {
                        a.forward_result(id, Err(e.to_string()), w, cx);
                    } else {
                        a.outbox.failed.insert(id, e.to_string());
                    }
                    cx.notify();
                }
            },
        );
    }
    fn after_send(&mut self, id: &str, result: &Value, w: &mut Window, cx: &mut Cx) {
        if let Some(ch) = self.chat.as_mut().filter(|c| c.id == id) {
            ch.transcript.ended = false;
            ch.list.scroll_to_end();
            ch.suggestion.clear();
            ch.dismissed = true;
            if result.s("status") == "compacting" {
                ch.context.status = json!({"can_compact":false,"reason":"compacting","operation":result["operation"]});
            }
            self.latest(w, cx)
        } else if let Some(ch) = self.peer_mut(id) {
            ch.transcript.ended = false;
            ch.list.scroll_to_end();
            ch.suggestion.clear();
            ch.dismissed = true;
        }
        self.poll_board(true, w, cx);
        cx.notify()
    }
    pub(crate) fn drain_queue(&mut self, w: &mut Window, cx: &mut Cx) {
        if !self.sync.connected {
            return;
        }
        self.reconcile_deliveries(w, cx);
        let mut first = HashSet::new();
        for m in &self.prefs.queue {
            if !first.insert(&m.task)
                || m.stage != Stage::Waiting
                || self.prefs.unknown.contains_key(&m.task)
                || self.outbox.restoring.contains_key(&m.task)
                || self.outbox.sending.contains(&m.task)
                || !self.outbox.checking.insert(m.task.clone())
            {
                continue;
            }
            let id = m.id.clone();
            let task = m.task.clone();
            let route = resource("tasks", &task, "");
            self.job(
                w,
                cx,
                move |api| api.get(&route),
                move |a, result, w, cx| {
                    a.outbox.checking.remove(&task);
                    if a.outbox.restoring.contains_key(&task)
                        || a.outbox.sending.contains(&task)
                        || a.prefs.unknown.contains_key(&task)
                    {
                        return;
                    }
                    let Some(m) = a
                        .prefs
                        .queue
                        .iter_mut()
                        .find(|m| m.id == id && m.stage == Stage::Waiting)
                    else {
                        return;
                    };
                    let task_state = match result {
                        Ok(v) => v,
                        Err(e) => {
                            a.outbox.remove_prompt(&id);
                            m.error = e.to_string();
                            cx.notify();
                            return;
                        }
                    };
                    if forwarding::must_queue(&task_state)
                        || (task_state.s("status") != "completed"
                            && m.restore_from.as_deref() != Some(task_state.s("status")))
                    {
                        if a.outbox.has_prompt(&id) || !m.error.is_empty() {
                            a.outbox.remove_prompt(&id);
                            m.error.clear();
                            cx.notify()
                        }
                        return;
                    }
                    m.stage = Stage::Sending;
                    m.error.clear();
                    let message = m.clone();
                    if !a.persist_drafts(cx) {
                        let item = a.prefs.queue.iter_mut().find(|m| m.id == id).unwrap();
                        a.outbox.remove_prompt(&id);
                        item.stage = Stage::Paused;
                        item.error = tr("draftSaveFailed");
                        cx.notify();
                        return;
                    }
                    a.job(
                        w,
                        cx,
                        move |api| message.submit(&api, None),
                        move |a, result, w, cx| {
                            let result = receipts::accepted(result, &task, None);
                            a.settle_queued(&id, result, true, w, cx);
                        },
                    );
                    cx.notify()
                },
            )
        }
    }
    fn recall(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = self.chat.as_mut() else { return };
        let Some(i) = self
            .prefs
            .queue
            .iter()
            .position(|m| m.task == ch.id && m.id == id && m.stage != Stage::Sending)
        else {
            return;
        };
        if ch.attachment_count() + self.prefs.queue[i].uploads.len() > attachment::MAX_FILES {
            self.error = tr("upTo8Attachments8MiBEach");
            cx.notify();
            return;
        }
        if ch.references.len() + self.prefs.queue[i].references.len() > MAX_REFERENCES {
            self.error = tr("upTo8References");
            cx.notify();
            return;
        }
        let m = self.prefs.queue.remove(i);
        self.outbox.remove_prompt(&m.id);
        ch.references.extend(m.references);
        ch.uploads.extend(m.uploads);
        let text = ch.input.read(cx).value();
        let next = if m.text.is_empty() {
            text.to_string()
        } else if text.is_empty() {
            m.text
        } else {
            format!("{text}\n{}", m.text)
        };
        ch.input.update(cx, |s, cx| {
            s.set_value(next, w, cx);
            s.focus(w, cx)
        });
        self.save_draft(cx);
        self.drain_queue(w, cx)
    }
    pub(crate) fn queue_view(
        &self,
        ch: &session::Chat,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Option<Stateful<Div>> {
        let c = self.colors;
        let mut panel = col().flex_none().gap(px(6.));
        let mut show = self.outbox.draft_unsaved;
        if show {
            panel = panel.child(
                row()
                    .gap(px(8.))
                    .child(label(tr("draftSaveFailed"), ty::CONTROL, c.red).flex_1())
                    .child(button(
                        "retry-draft",
                        tr("retry"),
                        false,
                        c,
                        cx,
                        |a, _, cx| a.save_draft(cx),
                    )),
            )
        }
        if self.prefs.unknown.contains_key(&ch.id) && !self.outbox.sending.contains(&ch.id) {
            show = true;
            let key = ch.id.clone();
            panel = panel.child(
                row()
                    .flex_none()
                    .gap(px(8.))
                    .child(
                        label(
                            tr("previousDeliveryIsUnconfirmed"),
                            ty::CONTROL,
                            c.attention,
                        )
                        .flex_1(),
                    )
                    .child(button(
                        "confirm-last",
                        tr("iCheckedTheConversation"),
                        false,
                        c,
                        cx,
                        move |a, _, _| {
                            a.prefs.unknown.remove(&key);
                            a.outbox.failed.remove(&key);
                            a.prefs.save()
                        },
                    )),
            )
        }
        if let Some(error) = self.outbox.failed.get(&ch.id) {
            show = true;
            panel = panel.child(
                div()
                    .text_color(c.attention)
                    .typography(ty::CAPTION)
                    .child(error.clone()),
            )
        }
        for item in self.prefs.queued(&ch.id) {
            if self.outbox.has_prompt(&item.id)
                || (item.restore_from.is_some() && item.stage == Stage::Sending)
            {
                continue;
            }
            show = true;
            let key = item.id.clone();
            let sending = item.stage == Stage::Sending;
            let disabled = sending
                || self.outbox.sending.contains(&ch.id)
                || ch.references.len() + item.references.len() > MAX_REFERENCES
                || ch.attachment_count() + item.uploads.len() > attachment::MAX_FILES;
            let mut entry = col()
                .flex_none()
                .typography(ty::NOTE)
                .text_color(c.text)
                .child(
                    div()
                        .when(han_label(item.preview()), |v| {
                            v.font_family(cjk_family())
                                .font_weight(FontWeight::NORMAL)
                                .relative()
                                .top(han_baseline(w, 11., 16.5))
                        })
                        .child(item.preview().to_owned()),
                );
            if sending {
                entry = entry.child(label(tr("sending"), ty::FINE_PRINT, c.attention))
            }
            if !item.error.is_empty() {
                entry = entry.child(
                    label(item.error.clone(), ty::FINE_PRINT, c.attention).whitespace_normal(),
                )
            }
            let contents = queue_scroll(format!("queued-{}", item.id), entry, 100., w, cx);
            let restore = if disabled {
                row()
                    .size(px(22.))
                    .justify_center()
                    .child(icon("corner-up-right", 14., c.sub))
                    .into_any_element()
            } else {
                tool_sized(
                    item.id.clone(),
                    "corner-up-right",
                    14.,
                    c,
                    cx,
                    move |a, w, cx| a.recall(&key, w, cx),
                )
                .size(px(22.))
                .rounded(px(6.))
                .tool_label(tr("restoreQueuedMessage"))
                .into_any_element()
            };
            panel = panel.child(
                row()
                    .flex_none()
                    .gap(px(8.))
                    .py(px(8.))
                    .px(px(10.))
                    .rounded(px(9.))
                    .border_1()
                    .border_color(c.seam)
                    .bg(c.card)
                    .child(icon("list-plus", 14., c.text))
                    .child(contents.flex_1().min_w_0())
                    .child(restore),
            )
        }
        show.then(|| {
            queue_scroll(format!("outbox-{}", ch.id), panel, 180., w, cx)
                .flex_none()
                .mb(px(2.))
                .id("outbox")
                .aria_label(tr("queue"))
        })
    }
}

// A long message and the list of queued messages scroll independently.
// While the height fits, leave the complete width to the prompt.
fn queue_scroll(id: String, body: Div, limit: f32, w: &mut Window, cx: &mut Cx) -> Div {
    use gpui_component::scroll::ScrollableElement;
    let handle = w
        .use_keyed_state(id.clone(), cx, |_, _| ScrollHandle::new())
        .read(cx)
        .clone();
    // Unlike the transcript, the outbox uses a regular-width scrollbar.
    let gutter = if handle.max_offset().y > px(0.) && !cx.should_auto_hide_scrollbars() {
        15.
    } else {
        0.
    };
    col()
        .min_w_0()
        .relative()
        .child(
            body.id(id)
                .pr(px(gutter))
                .max_h(px(limit))
                .overflow_y_scroll()
                .track_scroll(&handle),
        )
        .vertical_scrollbar(&handle)
}
#[cfg(test)]
mod tests {
    use super::{Preferences, Queued, Stage, between_turns, busy, side};
    #[test]
    fn queue_restart_pauses_missing_receipt() {
        let mut p = Preferences::default();
        for stage in [Stage::Waiting, Stage::Sending, Stage::Paused] {
            p.queue.push(Queued {
                stage,
                task: "a".into(),
                ..Default::default()
            })
        }
        let mut p: Preferences = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        p.recover_queue();
        assert_eq!(
            p.queued("a").map(|m| m.stage.clone()).collect::<Vec<_>>(),
            vec![Stage::Waiting, Stage::Unconfirmed, Stage::Paused]
        );
        assert_eq!(p.queued("b").count(), 0)
    }
    #[test]
    fn paused_message_blocks_replies_and_steering_only_for_its_task() {
        let mut p = Preferences::default();
        p.queue.push(Queued {
            task: "a".into(),
            stage: Stage::Paused,
            ..Default::default()
        });
        for active in [true, false] {
            assert!(p.queue_blocks_send("a", active));
            assert!(!p.queue_blocks_send("b", active));
        }
        p.queue.clear();
        assert!(!p.queue_blocks_send("a", false));
        assert!(!p.queue_blocks_send("a", true));
    }

    #[test]
    fn busy_attachment_stays_paused_until_recalled() {
        let mut item = Queued {
            id: "key".into(),
            uploads: vec![serde_json::json!({"id":"original","name":"report.pdf"})],
            stage: Stage::Sending,
            ..Default::default()
        };
        let error = "HTTP 409 · Task is still active";
        item.reject(error.into());
        assert_eq!(item.stage, Stage::Paused);
        assert_eq!(item.id, "key");
        assert_eq!(item.uploads[0]["id"], "original");
        assert_eq!(item.error, error);
        item.uploads.clear();
        item.reject(error.into());
        assert_eq!(item.stage, Stage::Waiting);
        assert_ne!(item.id, "key");
    }
    #[test]
    fn delivery_conflicts_have_distinct_meanings() {
        assert!(!busy("HTTP 409 · file_changed"));
        assert!(!busy("No active turn"));
        assert!(busy("HTTP 409 · Task is still active"));
        assert_eq!(side("/side 中英", &[]), Some("中英"));
        assert_eq!(side("/sidebar", &[]), None);
        assert!(!between_turns("/compact later", &[]));
    }
}
