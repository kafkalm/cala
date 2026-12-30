use super::*;
use conversation::{agent_line, message_actions, question_row};
use gpui_component::scroll::ScrollableElement;
use transcript::{Message, Role};

mod request;

// Keep the first two fields in order to read the old preference arrays.
#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Turn {
    question: String,
    answer: String,
    #[serde(default)]
    agent: String,
    #[serde(default)]
    sent_at: String,
    #[serde(default)]
    answered_at: String,
    #[serde(default, skip_serializing)]
    id: String,
}
impl Turn {
    fn restore(&self, draft: &str) -> String {
        if self.question.is_empty() {
            draft.to_owned()
        } else if draft.is_empty() {
            self.question.clone()
        } else {
            format!("{}\n\n{draft}", self.question)
        }
    }
    fn clock(at: &str) -> String {
        chrono::DateTime::parse_from_rfc3339(at)
            .map(|t| t.with_timezone(&chrono::Local).format("%-H:%M").to_string())
            .unwrap_or_default()
    }
}
use tools::Tab;
// The user may close the task or switch to another task while Core is
// answering. Keep only in-flight turns here, independent of the open tab.
pub(super) struct Pending {
    route: String,
    turn: Turn,
    draft: String,
    phase: Phase,
}
enum Phase {
    WaitingForHistory(Value),
    Busy,
    Poll,
    CheckingResult(String),
}
impl Pending {
    pub(crate) fn recover(&self, draft: &str) -> String {
        self.turn.restore(draft)
    }
}
impl Cala {
    pub(super) fn refresh_side(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = &self.chat else { return };
        self.load_side_history(ch.id.clone(), w, cx);
    }

    fn load_side_history(&mut self, id: String, w: &mut Window, cx: &mut Cx) {
        let key = format!("side:{id}");
        if self.queries.pending(&key) {
            return;
        }
        if let Some(ch) = self.chat_mut(&id).filter(|ch| ch.side_input.is_some()) {
            if !ch.side_ready {
                ch.side_error.clear();
            }
            ch.side_ready = false;
        } else if !self.side_questions.contains_key(&id) {
            return;
        }
        let staged = self.prefs.stage_legacy_side(&id);
        let file = preferences::history_path(&data_dir(), &id);
        let route = resource("tasks", &id, "session/side/history");
        cx.notify();
        self.latest_job(
            key,
            w,
            cx,
            move |core| {
                staged?;
                request::history(&core, &route, &file)
            },
            move |a, result, w, cx| {
                let turns = match result {
                    Ok(turns) => turns,
                    Err(error) => {
                        if a.side_questions.get(&id).is_some_and(|p| {
                            matches!(
                                p.phase,
                                Phase::WaitingForHistory(_) | Phase::CheckingResult(_)
                            )
                        }) {
                            a.stop_side(&id, error.to_string(), w, cx);
                        } else if let Some(ch) = a.chat_mut(&id) {
                            ch.side_error = error.to_string();
                        }
                        cx.notify();
                        return;
                    }
                };
                // A status poll may still be in flight when the tab reopens.
                // A completed Core row supersedes the matching placeholder.
                if let Some(p) = a.side_questions.get(&id) {
                    if turns.iter().any(|turn| turn.id == p.turn.id) {
                        a.finish_side(&id, cx);
                    } else if let Phase::CheckingResult(error) = &p.phase {
                        a.stop_side(&id, error.clone(), w, cx);
                    }
                }
                let pending = a.side_questions.contains_key(&id);
                if let Some(ch) = a.chat_mut(&id).filter(|ch| ch.side_input.is_some()) {
                    let pinned = ch.side_scroll.is_following_tail() || ch.side_history.is_empty();
                    let shared = ch
                        .side_history
                        .iter()
                        .zip(&turns)
                        .take_while(|(old, new)| old.id == new.id)
                        .count();
                    let rows = turns.len() + usize::from(pending);
                    let end = ch.side_scroll.item_count();
                    ch.side_history = turns;
                    ch.side_ready = true;
                    if shared < end || shared < rows {
                        ch.side_scroll.splice(shared..end, rows - shared);
                        if pinned {
                            ch.side_scroll.scroll_to_end();
                        }
                    }
                }
                // A submitted /side command still belongs to this task if
                // the user has switched panes or closed the tab meanwhile.
                a.send_side(&id, w, cx);
                cx.notify();
            },
        );
    }

    pub(super) fn restore_side(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = &self.chat else { return };
        if self.side_questions.contains_key(&ch.id)
            || self.prefs.side_tabs.contains(&ch.id)
            || self.prefs.has_legacy_side(&ch.id)
            || self.prefs.drafts.contains_key(&format!("side:{}", ch.id))
        {
            self.show_side(w, cx)
        }
    }
    pub(crate) fn open_side(&mut self, command: Option<&str>, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = &self.chat else { return };
        // Hand the command and any existing draft over in one save.
        if let Some(prompt) = command
            && (prompt.is_empty() || !self.side_questions.contains_key(&ch.id))
        {
            ch.input.update(cx, |s, cx| s.set_value("", w, cx));
        }
        self.reveal_tools(w, cx);
        self.show_side(w, cx);
        if let Some(prompt) = command.filter(|p| !p.is_empty()) {
            self.ask_side(prompt, w, cx)
        } else if command.is_some() {
            self.save_draft(cx);
        }
        cx.notify()
    }
    fn show_side(&mut self, w: &mut Window, cx: &mut Cx) {
        let ch = self.chat.as_mut().unwrap();
        ch.tools.files = false;
        if ch.side_input.is_none() {
            let key = format!("side:{}", ch.id);
            let id = ch.id.clone();
            let pending = self.side_questions.get(&id);
            let draft = pending
                .map(|p| &p.draft)
                .or_else(|| self.prefs.drafts.get(&key))
                .cloned()
                .unwrap_or_default();
            let input = cx.new(|cx| {
                TextareaState::new(w, cx)
                    .auto_grow(1, 11)
                    .default_value(draft)
                    .placeholder(tr("chatMessage"))
            });
            cx.subscribe_in(&input, w, move |a, s, event, w, cx| match event {
                InputEvent::Change => {
                    // Only a pending response needs the next draft before the
                    // timer. Unrelated preference writes must not persist partial edits.
                    if let Some(p) = a.side_questions.get_mut(&id) {
                        p.draft = s.read(cx).value().to_string();
                    }
                    a.schedule_draft_save(w, cx);
                    a.chat_layer.update(cx, |_, cx| cx.notify());
                }
                InputEvent::Blur => a.flush_draft_save(cx),
                _ => (),
            })
            .detach();
            ch.side_input = Some(input);
            let rows = ch.side_history.len();
            ch.side_scroll.reset(rows + usize::from(pending.is_some()));
            ch.side_scroll.set_follow_mode(FollowMode::Tail);
            ch.side_scroll.scroll_to_end();
        }
        if let Some(i) = ch
            .tools
            .tabs
            .iter()
            .position(|tab| matches!(tab, Tab::Side))
        {
            self.select_tool(i, w, cx)
        } else {
            ch.tools.push(Tab::Side, cx);
            self.focus_tool(w, cx)
        }
    }
    pub(crate) fn ask_side(&mut self, prompt: &str, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = self.chat.as_mut() else { return };
        let Some(input) = &ch.side_input else { return };
        let from_main = !prompt.is_empty();
        let question = if from_main {
            prompt.into()
        } else {
            input.read(cx).value().to_string()
        };
        if question.trim().is_empty() {
            return;
        }
        if self.side_questions.contains_key(&ch.id) {
            return;
        }
        let id = ch.id.clone();
        let turn = Turn {
            id: uuid::Uuid::new_v4().to_string(),
            question,
            agent: self.board.task(&id)["session"].s("agent").to_owned(),
            sent_at: chrono::Utc::now().to_rfc3339(),
            ..Default::default()
        };
        let draft = if from_main {
            input.read(cx).value().to_string()
        } else {
            String::new()
        };
        let Some(body) = request::body(&turn.question) else {
            ch.side_error = tr("sideQuestionTooLong");
            if from_main {
                // The main composer has already handed its /side command over.
                input.update(cx, |s, cx| s.set_value(turn.restore(&draft), w, cx));
                self.save_draft(cx);
            }
            cx.notify();
            return;
        };
        let route = resource("tasks", &id, &format!("session/side/{}", turn.id));
        ch.side_error.clear();
        let ready = ch.side_ready;
        let count = ch.side_history.len();
        ch.side_scroll.splice(count..count, 1);
        ch.side_scroll.scroll_to_end();
        self.side_questions.insert(
            id.clone(),
            Pending {
                turn,
                route,
                draft,
                phase: Phase::WaitingForHistory(body),
            },
        );
        if !from_main {
            input.update(cx, |s, cx| s.set_value("", w, cx));
        }
        self.save_draft(cx);
        if ready {
            self.send_side(&id, w, cx);
        } else {
            self.load_side_history(id, w, cx);
        }
        cx.notify()
    }

    fn send_side(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let Some(p) = self.side_questions.get_mut(id) else {
            return;
        };
        let Phase::WaitingForHistory(body) = &mut p.phase else {
            return;
        };
        let body = body.take();
        p.phase = Phase::Busy;
        let id = id.to_owned();
        let route = p.route.clone();
        let key = route.clone();
        self.job(
            w,
            cx,
            move |core| core.request("POST", &route, body),
            move |a, result, w, cx| {
                let Some(p) = a.side_questions.get_mut(&id).filter(|p| p.route == key) else {
                    // Stop can reach Core before the original POST. Release only
                    // that UUID once the late acknowledgement arrives.
                    if result.is_ok() {
                        a.release_side(key, w, cx);
                    }
                    return;
                };
                p.phase = Phase::Poll;
                match result {
                    Ok(_) => a.poll_side(w, cx),
                    Err(e) => a.stop_side(&id, e.to_string(), w, cx),
                }
            },
        );
        cx.notify()
    }
    fn stop_side(&mut self, id: &str, error: String, w: &mut Window, cx: &mut Cx) {
        let Some(p) = self.side_questions.remove(id) else {
            return;
        };
        let draft = p.recover(&p.draft);
        self.prefs.set_draft(format!("side:{id}"), draft.clone());
        self.persist_drafts(cx);
        if let Some(ch) = self.chat_mut(id)
            && let Some(input) = &ch.side_input
        {
            let end = ch.side_scroll.item_count();
            ch.side_scroll.splice(end - 1..end, 0);
            let focus = error.is_empty();
            ch.side_error = error;
            input.update(cx, |s, cx| {
                s.set_value(draft, w, cx);
                if focus {
                    s.focus(w, cx)
                }
            });
        }
        if !matches!(p.phase, Phase::WaitingForHistory(_)) {
            self.release_side(p.route, w, cx);
        }
        cx.notify()
    }

    fn release_side(&self, route: String, w: &mut Window, cx: &mut Cx) {
        self.job(
            w,
            cx,
            move |api| api.request("DELETE", &route, Value::Null),
            |_, _, _, _| (),
        );
    }

    fn finish_side(&mut self, id: &str, cx: &mut Cx) -> Turn {
        let Pending { turn, draft, .. } = self.side_questions.remove(id).unwrap();
        self.prefs.set_draft(format!("side:{id}"), draft);
        self.persist_drafts(cx);
        turn
    }

    pub(crate) fn poll_side(&mut self, w: &mut Window, cx: &mut Cx) {
        let work: Vec<_> = self
            .side_questions
            .iter_mut()
            .filter(|(_, p)| matches!(p.phase, Phase::Poll))
            .map(|(id, p)| {
                p.phase = Phase::Busy;
                (id.clone(), p.route.clone())
            })
            .collect();
        for (id, key) in work {
            let route = key.clone();
            self.job(
                w,
                cx,
                move |api| {
                    let v = api.get(&route)?;
                    if !v.yes("running") && v.s("error").is_empty() {
                        let _ = api.request("DELETE", &route, Value::Null);
                    }
                    Ok(v)
                },
                move |a, r, w, cx| {
                    let Some(p) = a.side_questions.get_mut(&id).filter(|p| p.route == key) else {
                        return;
                    };
                    let v = match r {
                        Ok(v) => v,
                        Err(error) => {
                            // The window may have slept through the five-minute
                            // polling lifetime. Check the durable row before
                            // returning an already answered question as a draft.
                            p.phase = Phase::CheckingResult(error.to_string());
                            a.queries.remove(&format!("side:{id}"));
                            a.load_side_history(id, w, cx);
                            return;
                        }
                    };
                    if v.yes("running") {
                        p.phase = Phase::Poll;
                        return;
                    }
                    if !v.s("error").is_empty() {
                        a.stop_side(&id, v.s("error").into(), w, cx);
                        return;
                    }
                    let mut turn = a.finish_side(&id, cx);
                    turn.answer = v.s("text").into();
                    turn.answered_at = chrono::Utc::now().to_rfc3339();
                    if let Some(ch) = a.chat_mut(&id)
                        && ch.side_input.is_some()
                    {
                        let n = ch.side_history.len();
                        let pinned = ch.side_scroll.is_following_tail();
                        ch.side_history.push(turn);
                        ch.side_scroll.splice(n..n + 1, 1);
                        if pinned {
                            ch.side_scroll.scroll_to_end();
                        }
                    }
                    a.queries.remove(&format!("side:{id}"));
                    a.load_side_history(id, w, cx);
                    cx.notify()
                },
            )
        }
    }
    fn side_turn(
        &self,
        ch: &session::Chat,
        i: usize,
        width: f32,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let c = self.colors;
        let turn = ch.side_history.get(i);
        let pending = turn.is_none();
        let Some(turn) = turn.or_else(|| self.side_questions.get(&ch.id).map(|p| &p.turn)) else {
            return col();
        };
        let ask = Message::side(
            i * 2,
            Role::User,
            &turn.question,
            &Turn::clock(&turn.sent_at),
        );
        let bubble = self.question_bubble(&ask, None, width, c, w, cx);
        let mut row = col()
            .w_full()
            .when(i == 0, |v| v.pt(px(if ch.full { 24. } else { 20. })))
            .pb(px(24.))
            .child(
                self.message_body(&ask)
                    .id("side-question")
                    .items_end()
                    .child(question_row(&ask, bubble, false, c, w, cx)),
            );
        if pending {
            row = row.child(div().mt(px(2.)).child(icon("loader-circle", 16., c.sub)));
        } else if !turn.answer.is_empty() {
            let agent = first(&turn.agent, self.board.task(&ch.id)["session"].s("agent"));
            let answer = Message::side(
                i * 2 + 1,
                Role::Agent,
                &turn.answer,
                &Turn::clock(&turn.answered_at),
            );
            row = row.child(
                self.message_body(&answer)
                    .id("side-answer")
                    .mt(px(2.))
                    .child(agent_line(agent, i, c, w))
                    .child(self.rich_answer(ch, &answer, width, None, w, cx))
                    .child(message_actions(&answer, c, w, cx)),
            );
        }
        row
    }
    pub(crate) fn side_view(&self, w: &mut Window, cx: &mut Cx) -> Div {
        let ch = self.chat.as_ref().unwrap();
        let input = ch.side_input.as_ref().unwrap();
        let c = self.colors;
        let running = self.side_questions.contains_key(&ch.id);
        let empty = input.read(cx).value().trim().is_empty();
        let id = ch.id.clone();
        let loading = self.queries.pending(&format!("side:{id}"));
        let inset = if ch.full {
            16. + scrollbar_gutter(cx)
        } else {
            20.
        };
        let limit = if ch.full { 736. } else { 680. };
        let width = (self.file_pane_width(w) - inset * 2.).min(limit);
        let feed = list(
            ch.side_scroll.clone(),
            cx.processor(move |a, i: usize, w, cx| {
                let Some(ch) = a.entry(&id) else {
                    return div().into_any_element();
                };
                row()
                    .w_full()
                    .justify_center()
                    .child(
                        a.side_turn(ch, i, width, w, cx)
                            .id(("side-turn", i))
                            .max_w(px(limit)),
                    )
                    .into_any_element()
            }),
        )
        .size_full();
        let body = col()
            .relative()
            .flex_1()
            .min_h_0()
            .px(px(inset))
            .child(feed)
            .when(loading && !running && ch.side_history.is_empty(), |v| {
                v.child(row().absolute().inset_0().justify_center().child(icon(
                    "loader-circle",
                    16.,
                    c.sub,
                )))
            })
            .vertical_scrollbar(&ch.side_scroll)
            .id("side-list");
        let task = ch.id.clone();
        let button = action("ask-side", cx, move |a, w, cx| {
            if running {
                a.stop_side(&task, String::new(), w, cx)
            } else {
                a.ask_side("", w, cx)
            }
        })
        .aria_label(tr(if running { "chatStop" } else { "chatSend" }))
        .size(px(32.))
        .rounded_full()
        .bg(if running || empty {
            c.selected
        } else {
            c.accent
        })
        .justify_center()
        .child(session::send_icon(
            if running { "square" } else { "arrow-up" },
            empty,
            c,
        ));
        let (style, _) = self.composer_style(input.read(cx), false, w);
        col()
            .size_full()
            .child(body)
            .when(!ch.side_error.is_empty(), |v| {
                v.child(
                    row()
                        .mx(px(16.))
                        .pt(px(20.))
                        .pb(px(8.))
                        .gap(px(8.))
                        .child(
                            label(ch.side_error.clone(), 12., c.attention)
                                .line_height(px(18.))
                                .whitespace_normal()
                                .flex_1(),
                        )
                        .when(!ch.side_ready && !loading, |v| {
                            v.child(
                                tool("side-retry", "refresh-cw", c, cx, Self::refresh_side)
                                    .tool_label(tr("retry")),
                            )
                        }),
                )
            })
            .child(
                col()
                    .mx(px(16.))
                    .mb(px(16.))
                    .when(ch.side_error.is_empty(), |v| v.mt(px(12.)))
                    .gap(px(6.))
                    .min_h(px(102.))
                    .p(px(8.))
                    .flex_none()
                    .rounded(px(21.))
                    .border_1()
                    .border_color(c.seam)
                    .shadow_md()
                    .bg(c.card)
                    .child(col().min_h(px(46.)).flex_none().textarea(input, style))
                    .child(row().justify_end().child(button)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::Turn;
    #[test]
    fn restores_old_history_and_interrupted_turn() {
        let turns: Vec<Turn> = serde_json::from_str(r#"[["旧问题","旧答案"]]"#).unwrap();
        assert_eq!(turns[0].answer, "旧答案");
        assert_eq!(turns[0].restore("草稿"), "旧问题\n\n草稿");
        assert_eq!(Turn::default().restore("草稿"), "草稿");
        assert!(Turn::clock(&turns[0].sent_at).is_empty());
    }
}
