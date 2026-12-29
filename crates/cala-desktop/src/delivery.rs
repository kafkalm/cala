//! The outbox belongs to the workspace, not a mounted conversation. Preserve
//! ordering per host-qualified task. A lost receipt must never cause a replay.
use super::*;
use session::active;

#[derive(Clone, Serialize, Deserialize, Default, PartialEq, Eq, Debug)]
enum Stage {
    #[default]
    Waiting,
    Sending,
    Paused,
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub(crate) struct Queued {
    id: String,
    task: String,
    text: String,
    uploads: Vec<Value>,
    restore_from: Option<String>,
    stage: Stage,
    error: String,
}
#[derive(Default)]
pub(crate) struct Outbox {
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
fn between_turns(text: &str) -> bool {
    matches!(text.trim(), "/clear" | "/compact")
}
fn side(text: &str) -> Option<&str> {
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
        for item in &mut self.queue {
            if item.stage == Stage::Sending {
                item.stage = Stage::Paused;
                item.error = tr("deliveryUnknown");
            }
        }
    }
    pub(crate) fn queued(&self, id: &str) -> impl Iterator<Item = &Queued> {
        self.queue.iter().filter(move |it| it.task == id)
    }
}
impl Queued {
    fn submit(&self, core: &Core, steer: bool) -> anyhow::Result<Value> {
        let mut payload = json!({"prompt":self.text,"attachments":self.uploads});
        if steer {
            let task = core.get(&format!(
                "{}?metrics=true",
                resource("tasks", &self.task, "")
            ))?;
            let turn = task["session"].s("active_turn_id");
            if !turn.is_empty() {
                payload["expected_turn_id"] = json!(turn);
                match core.request(
                    "POST",
                    &resource("tasks", &self.task, "steer"),
                    payload.clone(),
                ) {
                    Err(e)
                        if conflict(
                            &e.to_string(),
                            &["No active turn", "No live session", "Active turn changed"],
                        ) =>
                    {
                        payload.as_object_mut().unwrap().remove("expected_turn_id");
                    }
                    result => return result,
                }
            }
        }
        payload["expected_idle"] = json!(true);
        core.send(
            "POST",
            &resource("tasks", &self.task, "reply"),
            payload,
            Some(&self.id),
        )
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
                    Err(err) => {
                        let message = err.to_string();
                        for it in a
                            .prefs
                            .queue
                            .iter_mut()
                            .filter(|it| it.task == key && it.stage == Stage::Waiting)
                        {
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
        let id = &chat.id;
        let mut pending = false;
        let mut command = chat.attachment_count() == 0 && between_turns(text);
        for m in self.prefs.queued(id).filter(|m| m.stage != Stage::Paused) {
            pending = true;
            command |= m.uploads.is_empty() && between_turns(&m.text)
        }
        if !active(t) {
            return if pending || self.outbox.restoring.contains_key(id) || chat.context.running() {
                Delivery::Queue
            } else {
                Delivery::Reply
            };
        }
        let agents = self.data(if owner(id).is_empty() {
            "agents"
        } else {
            "session-agents"
        });
        let can_steer = agents["agents"]
            .items()
            .iter()
            .find(|v| v.s("id") == t["session"].s("agent"))
            .is_some_and(|v| v["capabilities"].yes("steer"));
        if command || self.prefs.queue_default || !can_steer {
            Delivery::Queue
        } else {
            Delivery::Steer
        }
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
        if side(&text).is_some() {
            return ("git-branch", "sideChat");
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
        if ch.config.saving
            || self.outbox.sending.contains(&ch.id)
            || self.prefs.unknown.contains(&ch.id)
            || ch.input.read(cx).is_composing()
            || task.s("race_state") == "inactive"
            || task.s("status") == "queued"
        {
            return;
        }
        let draft = ch.input.read(cx).value().to_string();
        if draft.trim().is_empty() {
            return;
        }
        let id = ch.id.clone();
        self.outbox.failed.remove(&id);
        if let Some(question) = side(&draft) {
            if ch.attachment_count() > 0 {
                self.error = tr("sideAttachments");
                cx.notify();
                return;
            }
            if question.is_empty() || !self.side_questions.contains_key(&ch.id) {
                ch.input.update(cx, |s, cx| s.set_value("", w, cx));
                self.save_draft(cx)
            }
            self.open_side(question, w, cx);
            return;
        }
        let files = ch.files.paths().to_vec();
        let mode = self.delivery(ch, task, &draft);
        let topic_state = (self.outbox.restoring.contains_key(&id)
            && !active(task)
            && self.prefs.queued(&id).next().is_none())
        .then(|| task.s("status").to_string());
        let uploads = ch.uploads.clone();
        if files.len() + uploads.len() > attachment::MAX_FILES {
            self.error = tr("upTo8Attachments8MiBEach");
            cx.notify();
            return;
        }
        let mut item = Queued {
            id: uuid::Uuid::new_v4().to_string(),
            task: id.clone(),
            text: draft.clone(),
            uploads: uploads.clone(),
            restore_from: topic_state,
            ..Default::default()
        };
        self.outbox.sending.insert(id.clone());
        self.error.clear();
        self.save_draft(cx);
        cx.notify();
        let paths = files.clone();
        self.job(
            w,
            cx,
            move |api| {
                item.uploads
                    .extend(attachment::upload(&api, &owner(&item.task), &paths)?);
                Ok(item)
            },
            move |a, result, w, cx| {
                let item = match result {
                    Ok(item) => item,
                    Err(e) => {
                        a.outbox.sending.remove(&id);
                        // Retain the selected file on a transient read error. On
                        // reopening a draft, missing paths offer a new selection.
                        a.outbox.failed.insert(id, e.to_string());
                        cx.notify();
                        return;
                    }
                };
                let finish = move |a: &mut Self,
                                   result: anyhow::Result<Option<Value>>,
                                   item: Queued,
                                   w: &mut Window,
                                   cx: &mut Cx| {
                    a.outbox.sending.remove(&id);
                    let received = match result {
                        Ok(v) => v,
                        Err(e) if busy(&e.to_string()) => None,
                        Err(e) => {
                            let message = e.to_string();
                            if api::is_rejected(&e) {
                                a.prefs.unknown.remove(&id);
                            }
                            a.outbox.failed.insert(id, message);
                            a.prefs.save();
                            cx.notify();
                            return;
                        }
                    };
                    a.prefs.unknown.remove(&id);
                    if received.is_none() {
                        a.prefs.queue.push(item)
                    }
                    let current = a.chat.as_ref().is_some_and(|c| c.id == id);
                    if let Some(chat) = a.chat_mut(&id) {
                        let same = chat.input.read(cx).value().as_ref() == draft;
                        if same {
                            chat.input.update(cx, |s, cx| s.set_value("", w, cx));
                        }
                        chat.files.clear_sent(&files);
                        if chat.uploads.starts_with(&uploads) {
                            chat.uploads.drain(..uploads.len());
                        }
                    }
                    if current {
                        a.save_draft(cx)
                    } else {
                        if a.prefs.drafts.get(&id) == Some(&draft) {
                            a.prefs.drafts.remove(&id);
                        }
                        if a.prefs.draft_files.get(&id) == Some(&files) {
                            a.prefs.draft_files.remove(&id);
                        }
                        if a.prefs.draft_uploads.get(&id) == Some(&uploads) {
                            a.prefs.draft_uploads.remove(&id);
                        }
                        a.prefs.save();
                    }
                    if let Some(v) = received {
                        a.after_send(&id, &v, w, cx)
                    } else {
                        a.drain_queue(w, cx)
                    }
                    cx.notify()
                };
                if mode == Delivery::Queue {
                    finish(a, Ok(None), item, w, cx);
                } else {
                    a.prefs.unknown.insert(item.task.clone());
                    a.prefs.save();
                    let send = item.clone();
                    a.job(
                        w,
                        cx,
                        move |core| send.submit(&core, mode == Delivery::Steer),
                        move |a, r, w, cx| finish(a, r.map(Some), item, w, cx),
                    )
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
        if !self.sync.connected || self.prefs.queue.is_empty() {
            return;
        }
        let mut first = HashSet::new();
        for m in &self.prefs.queue {
            if !first.insert(&m.task)
                || m.stage != Stage::Waiting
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
                    if a.outbox.restoring.contains_key(&task) || a.outbox.sending.contains(&task) {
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
                            m.error = e.to_string();
                            cx.notify();
                            return;
                        }
                    };
                    if task_state.s("status") != "completed"
                        && m.restore_from.as_deref() != Some(task_state.s("status"))
                    {
                        if !m.error.is_empty() {
                            m.error.clear();
                            cx.notify()
                        }
                        return;
                    }
                    m.stage = Stage::Sending;
                    m.error.clear();
                    let message = m.clone();
                    a.prefs.save();
                    a.job(
                        w,
                        cx,
                        move |api| message.submit(&api, false),
                        move |a, result, w, cx| {
                            let Some(idx) = a.prefs.queue.iter().position(|m| m.id == id) else {
                                return;
                            };
                            match result {
                                Ok(v) => {
                                    a.prefs.queue.remove(idx);
                                    a.after_send(&task, &v, w, cx)
                                }
                                Err(e) => {
                                    let msg = e.to_string();
                                    let item = &mut a.prefs.queue[idx];
                                    if busy(&msg) {
                                        item.stage = Stage::Waiting;
                                        item.id = uuid::Uuid::new_v4().to_string()
                                    } else {
                                        item.stage = Stage::Paused;
                                        item.error = msg
                                    }
                                }
                            }
                            a.prefs.save();
                            cx.notify()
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
        let m = self.prefs.queue.remove(i);
        ch.uploads.extend(m.uploads);
        let text = ch.input.read(cx).value();
        let next = if text.is_empty() {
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
                    .child(label(tr("draftSaveFailed"), 12., c.red).flex_1())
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
        if self.prefs.unknown.contains(&ch.id) && !self.outbox.sending.contains(&ch.id) {
            show = true;
            let key = ch.id.clone();
            panel = panel.child(
                row()
                    .flex_none()
                    .gap(px(8.))
                    .child(label(tr("previousDeliveryIsUnconfirmed"), 12., c.attention).flex_1())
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
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .child(error.clone()),
            )
        }
        for item in self.prefs.queued(&ch.id) {
            show = true;
            let key = item.id.clone();
            let sending = item.stage == Stage::Sending;
            let disabled = sending
                || self.outbox.sending.contains(&ch.id)
                || ch.attachment_count() + item.uploads.len() > attachment::MAX_FILES;
            let mut entry = col()
                .flex_none()
                .text_size(px(11.))
                .line_height(px(16.5))
                .text_color(c.text)
                .child(
                    div()
                        .when(han_label(&item.text), |v| {
                            v.font_family(cjk_family())
                                .font_weight(FontWeight(365.))
                                .relative()
                                .top(han_baseline(w, 11., 16.5))
                        })
                        .child(item.text.clone()),
                );
            if sending {
                entry = entry.child(label(tr("sending"), 10., c.attention))
            }
            if !item.error.is_empty() {
                entry = entry.child(label(item.error.clone(), 10., c.attention).whitespace_normal())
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
            vec![Stage::Waiting, Stage::Paused, Stage::Paused]
        );
        assert_eq!(p.queued("b").count(), 0)
    }
    #[test]
    fn delivery_conflicts_have_distinct_meanings() {
        assert!(!busy("HTTP 409 · file_changed"));
        assert!(!busy("No active turn"));
        assert!(busy("HTTP 409 · Task is still active"));
        assert_eq!(side("/side 中英"), Some("中英"));
        assert_eq!(side("/sidebar"), None);
        assert!(!between_turns("/compact later"));
    }
}
