use super::*;
use conversation::{agent_line, message_actions, question_row};
use gpui_component::scroll::ScrollableElement;
use transcript::{Message, Role};

mod request;

// The original two-element preference arrays deserialize as the first
// two fields of Turn. Core still accepts exactly those two strings.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Turn {
    question: String,
    answer: String,
    agent: String,
    sent_at: String,
    answered_at: String,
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
    polling: bool,
}
impl Pending {
    pub(crate) fn recover(&self, draft: &str) -> String {
        self.turn.restore(draft)
    }
}
impl Cala {
    fn load_side_history(&mut self, cx: &mut Cx) -> bool {
        let Some(ch) = &self.chat else { return false };
        if let Err(error) = self.prefs.load_history(&ch.id) {
            self.error = error.to_string();
            cx.notify();
            return false;
        }
        true
    }
    pub(super) fn restore_side(&mut self, w: &mut Window, cx: &mut Cx) {
        if !self.load_side_history(cx) {
            return;
        }
        let Some(ch) = &self.chat else { return };
        if self.side_questions.contains_key(&ch.id)
            || !self.prefs.history(&ch.id).is_empty()
            || self.prefs.drafts.contains_key(&format!("side:{}", ch.id))
        {
            self.show_side(w, cx)
        }
    }
    pub(crate) fn open_side(&mut self, command: Option<&str>, w: &mut Window, cx: &mut Cx) {
        if !self.load_side_history(cx) {
            return;
        }
        // Drop a /side command only once its destination is readable. Opening
        // the tab from the menu must leave the main composer untouched.
        if let Some(prompt) = command
            && let Some(ch) = &self.chat
            && (prompt.is_empty() || !self.side_questions.contains_key(&ch.id))
        {
            ch.input.update(cx, |s, cx| s.set_value("", w, cx));
            self.save_draft(cx);
        }
        self.reveal_tools(w, cx);
        self.show_side(w, cx);
        if let Some(prompt) = command.filter(|p| !p.is_empty()) {
            self.ask_side(prompt, w, cx)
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
            let rows = self.prefs.history(&ch.id).len();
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
        let history = self.prefs.history(&id);
        let Some(body) = request::body(&turn.question, history) else {
            ch.side_error = tr("sideQuestionTooLong");
            if from_main {
                // The main composer has already handed its /side command over.
                input.update(cx, |s, cx| s.set_value(turn.restore(&draft), w, cx));
                self.save_draft(cx);
            }
            cx.notify();
            return;
        };
        let route = resource(
            "tasks",
            &id,
            &format!("session/side/{}", uuid::Uuid::new_v4()),
        );
        ch.side_error.clear();
        let count = history.len();
        ch.side_scroll.splice(count..count, 1);
        ch.side_scroll.scroll_to_end();
        self.side_questions.insert(
            id.clone(),
            Pending {
                turn,
                route: route.clone(),
                draft,
                polling: true,
            },
        );
        if !from_main {
            input.update(cx, |s, cx| s.set_value("", w, cx));
        }
        self.save_draft(cx);
        let key = route.clone();
        self.job(
            w,
            cx,
            move |core| core.request("POST", &route, body),
            move |a, result, w, cx| {
                let Some(p) = a.side_questions.get_mut(&id).filter(|p| p.route == key) else {
                    return;
                };
                p.polling = false;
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
        self.prefs.save();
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
        self.job(
            w,
            cx,
            move |api| api.request("DELETE", &p.route, Value::Null),
            |_, _, _, _| (),
        );
        cx.notify()
    }
    pub(crate) fn poll_side(&mut self, w: &mut Window, cx: &mut Cx) {
        let work: Vec<_> = self
            .side_questions
            .iter_mut()
            .filter(|(_, p)| !p.polling)
            .map(|(id, p)| {
                p.polling = true;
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
                    p.polling = false;
                    let v = r.unwrap_or_else(|e| json!({"error":e.to_string()}));
                    if v.yes("running") {
                        return;
                    }
                    if !v.s("error").is_empty() {
                        a.stop_side(&id, v.s("error").into(), w, cx);
                        return;
                    }
                    let Pending {
                        mut turn, draft, ..
                    } = a.side_questions.remove(&id).unwrap();
                    turn.answer = v.s("text").into();
                    turn.answered_at = chrono::Utc::now().to_rfc3339();
                    let n = a.prefs.append_turn(&id, turn);
                    a.prefs.set_draft(format!("side:{id}"), draft);
                    a.persist_drafts(cx);
                    if let Some(ch) = a.chat_mut(&id)
                        && ch.side_input.is_some()
                    {
                        let pinned = ch.side_scroll.is_following_tail();
                        ch.side_scroll.splice(n..n + 1, 1);
                        if pinned {
                            ch.side_scroll.scroll_to_end();
                        }
                    }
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
        let turn = self.prefs.history(&ch.id).get(i);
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
                    div()
                        .mx(px(16.))
                        .pt(px(20.))
                        .pb(px(8.))
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .text_color(c.attention)
                        .child(ch.side_error.clone()),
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
