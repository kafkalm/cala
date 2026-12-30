use super::*;

#[derive(Clone, Default, Serialize, Deserialize)]
pub(in crate::forms) struct Discussion {
    pub(in crate::forms) agent: Value,
    context: Value,
    pub(super) base: String,
    history: Vec<Value>,
    feedback: String,
    // The editor exists only while the discussion is visible.
    #[serde(skip)]
    editor: Option<Entity<TextareaState>>,
}
impl Discussion {
    pub(super) fn snapshot(&self, cx: &App) -> Self {
        let mut draft = self.clone();
        if let Some(field) = draft.editor.take() {
            draft.feedback = field.read(cx).value().to_string();
        }
        draft
    }
    fn open(&mut self, w: &mut Window, cx: &mut Cx) -> Entity<TextareaState> {
        if let Some(editor) = &self.editor {
            return editor.clone();
        }
        let input = cx.new(|cx| {
            TextareaState::new(w, cx)
                .auto_grow(1, 8)
                .submit_on_enter(true)
                .placeholder(tr("chatMessage"))
                .default_value(std::mem::take(&mut self.feedback))
        });
        cx.subscribe_in(&input, w, |a, field, event, w, cx| {
            if matches!(event, InputEvent::Change) && a.discussion_input() == Some(field) {
                a.creation_changed(w, cx)
            }
        })
        .detach();
        self.editor = Some(input.clone());
        input
    }
    pub(super) fn criteria(&self) -> &[Value] {
        self.history.last().map_or(&[], |v| v["criteria"].items())
    }
    pub(super) fn plan(&self) -> Option<Value> {
        (!self.base.is_empty() && !self.criteria().is_empty() && self.feedback.trim().is_empty())
            .then(|| json!({"agent":self.agent,"base":self.base,"criteria":self.criteria()}))
    }
}
impl Form {
    pub(in crate::forms) fn reviewing(&self, slot: usize) -> bool {
        self.race && self.choices.len() % 2 == 1 && slot + 1 == self.choices.len()
    }
    pub(in crate::forms) fn criteria_caption(&self) -> &'static str {
        if self.discussion.agent.is_null() {
            "startRace"
        } else if self.discussion.history.is_empty()
            || self.discussion.context["agent"] != self.discussion.agent
        {
            "draftCriteria"
        } else {
            "criteriaContinue"
        }
    }
}
impl Cala {
    pub(crate) fn discussion_input(&self) -> Option<&Entity<TextareaState>> {
        self.form.discussion.editor.as_ref()
    }
    pub(crate) fn race_discussion_open(&self) -> bool {
        self.discussion_input().is_some()
    }
    pub(crate) fn close_race_discussion(&mut self, w: &mut Window, cx: &mut Cx) -> bool {
        if !self.race_discussion_open() {
            return false;
        }
        if !self.busy {
            self.voice.cancel_discussion();
            self.dismiss(w, cx);
        }
        true
    }
    pub(crate) fn edit_race_discussion(&mut self, w: &mut Window, cx: &mut Cx) -> bool {
        if !self.race_discussion_open() {
            return false;
        }
        if !self.busy {
            self.voice.cancel_discussion();
            let d = &mut self.form.discussion;
            if let Some(field) = d.editor.take() {
                d.feedback = field.read(cx).value().to_string();
            }
            self.error.clear();
            if let Some(prompt) = &self.form.prompt {
                prompt.update(cx, |s, cx| s.focus(w, cx));
            }
            cx.notify();
        }
        true
    }
    pub(in crate::forms) fn criteria_page(&self, w: &Window, cx: &Cx) -> Option<Stateful<Div>> {
        let f = &self.form;
        if !f.race {
            return None;
        }
        Some(self.race_discussion(
            crate::race::DiscussionView {
                agent: &f.discussion.agent,
                history: &f.discussion.history,
                input: self.discussion_input()?,
                scroll: &f.discussion_scroll,
                team: f.collab,
                thinking: f.drafting.is_some(),
                has_base: !f.discussion.base.is_empty(),
                available: self.available_choices(cx),
                cancel: Self::cancel_discussion,
            },
            w,
            cx,
        ))
    }
    fn start_discussion(&mut self, w: &mut Window, cx: &mut Cx) {
        if !self.available_choices(cx) {
            return;
        }
        self.form.discussion = Discussion {
            agent: json!({"agent":"codex"}),
            ..Default::default()
        };
        self.submit_creation(w, cx)
    }
    fn cancel_discussion(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(id) = self.form.drafting.take() else {
            return;
        };
        let route = routed(&self.form.host, &format!("race-criteria/{id}"));
        self.busy = false;
        if let Some(field) = self.discussion_input() {
            field.update(cx, |s, cx| s.focus(w, cx));
        }
        cx.notify();
        self.job(
            w,
            cx,
            move |core| core.request("DELETE", &route, Value::Null),
            |a, result, _, cx| {
                if let Err(e) = result
                    && a.race_discussion_open()
                    && a.form.drafting.is_none()
                {
                    a.error = e.to_string();
                    cx.notify()
                }
            },
        );
    }
    pub(super) fn discuss_or_start(&mut self, submission: Submission, w: &mut Window, cx: &mut Cx) {
        let f = &self.form;
        if !f.race || f.discussion.agent.is_null() {
            return self.issue_creation(submission, w, cx);
        }
        self.voice.cancel_discussion();
        let was_open = self.race_discussion_open();
        let body = submission.receipt.payload();
        let race = &body["race"];
        let branches: Vec<String> = if f.fork.is_empty() {
            vec![]
        } else {
            f.prompts
                .iter()
                .map(|p| p.read(cx).value().to_string())
                .collect()
        };
        let mut context = json!({
            "project_id":native_id(&f.project),
            "topic_id":(f.kind==Kind::Task).then(||native_id(&f.target)),
            "base_branch":race["base_branch"],
            "commander":race["commander"],
            "fork_from":race["fork_from"],
            "fork_at":race["fork_at"],
            "prompt":body["prompt"],
            "references":body["references"].items(),
            "branches":branches,
            "agent":f.discussion.agent,
            "attachments":body["attachments"].items()
        });
        let route = routed(&f.host, "race-criteria");
        let d = &mut self.form.discussion;
        if context != d.context {
            d.history.clear();
            d.base.clear();
            d.feedback.clear();
            d.context = context.clone();
        }
        let editor = d.open(w, cx);
        if !was_open && !d.base.is_empty() {
            self.busy = false;
            editor.update(cx, |s, cx| s.focus(w, cx));
            self.form.discussion_scroll.scroll_to_bottom();
            cx.notify();
            return;
        }
        if was_open && race["acceptance"].is_object() && !d.base.is_empty() {
            return self.issue_creation(submission, w, cx);
        }
        let feedback = editor.read(cx).value().trim().to_owned();
        let id = uuid::Uuid::new_v4().to_string();
        self.form.drafting = Some(id.clone());
        context["request_id"] = json!(id);
        context["history"] = json!(d.history);
        context["feedback"] = json!(feedback);
        self.save_creation(cx);
        self.form.discussion_scroll.scroll_to_bottom();
        self.job(
            w,
            cx,
            move |core| core.request("POST", &route, context),
            move |a, result, w, cx| {
                if a.form.drafting.as_ref() != Some(&id) {
                    return;
                }
                a.form.drafting = None;
                a.busy = false;
                match result {
                    Ok(answer) => {
                        let d = &mut a.form.discussion;
                        d.base = answer.s("base").into();
                        d.history.push(json!({
                            "user":feedback,
                            "message":answer["message"],
                            "criteria":answer["criteria"]
                        }));
                        editor.update(cx, |s, cx| s.set_value("", w, cx));
                        a.save_creation(cx);
                    }
                    Err(e) => a.error = e.to_string(),
                }
                editor.update(cx, |s, cx| s.focus(w, cx));
                a.form.discussion_scroll.scroll_to_bottom();
                cx.notify()
            },
        );
        cx.notify()
    }
    pub(super) fn criteria_fields(&self, cx: &Cx) -> Option<Div> {
        let f = &self.form;
        let c = self.colors;
        let d = &f.discussion;
        if d.agent.is_null() {
            let installed = self.data("installed-agents")["agents"]
                .items()
                .iter()
                .any(|a| a.s("id") == "codex" && a.yes("installed"));
            let supported = self.data(if f.host.is_empty() {
                "agents"
            } else {
                "task-agents"
            })["agents"]
                .items()
                .iter()
                .any(|a| a.s("id") == "codex" && a["capabilities"].yes("race_acceptance"));
            return (installed && supported).then(|| {
                row().child(
                    action("draft-criteria", cx, Self::start_discussion)
                        .aria_label(tr("draftCriteria"))
                        .h(px(32.))
                        .px(px(8.))
                        .rounded(px(7.))
                        .gap(px(6.))
                        .hover(move |s| s.bg(c.selected))
                        .when(!self.available_choices(cx), |v| {
                            v.opacity(0.5).cursor_default()
                        })
                        .child(icon("plus", 15., c.sub))
                        .child(label(tr("draftCriteria"), ty::BODY, c.sub)),
                )
            });
        }
        // The temporary reviewer slot follows the last complete pair. Only
        // contestants are serialized in choices or rendered in the roster.
        let slot = f.choices.len() & !1;
        let panel = col().gap(px(10.)).flex_none().child(
            row()
                .gap(px(8.))
                .child(label(tr("criteriaTitle"), ty::ACTION, c.text))
                .child(spacer())
                .child(
                    action("criteria-agent", cx, move |a, w, cx| {
                        if a.busy {
                            return;
                        }
                        a.form.choices.push(a.form.discussion.agent.clone());
                        a.pick(Pick::Agent(slot), w, cx)
                    })
                    .aria_label(tr("acceptance"))
                    .relative()
                    .h(px(32.))
                    .gap(px(6.))
                    .px(px(8.))
                    .rounded(px(7.))
                    .hover(move |s| s.bg(c.selected))
                    .child(label(tr("acceptance"), ty::CONTROL, c.sub))
                    .child(agent_mark(d.agent.s("agent"), 16., c))
                    .child(
                        label(
                            first(d.agent.s("model"), agent_name(d.agent.s("agent"))).to_owned(),
                            ty::CONTROL,
                            c.text,
                        )
                        .max_w(px(190.)),
                    )
                    .child(icon("chevron-down", 14., c.sub))
                    .child(f.target_view(Pick::Agent(slot))),
                )
                .child(
                    tool("disable-criteria", "x", c, cx, |a, w, cx| {
                        if !a.busy {
                            a.form.discussion = Default::default();
                            a.creation_changed(w, cx)
                        }
                    })
                    .tool_label(tr("criteriaRemove")),
                ),
        );
        Some(panel)
    }
}

#[cfg(test)]
mod tests {
    use super::Discussion;
    use serde_json::json;

    #[test]
    fn confirm_uses_only_the_latest_agreed_criteria() {
        let mut discussion = Discussion {
            agent: json!({"agent":"codex"}),
            base: "tree".into(),
            history: vec![json!({"criteria":[{"title":"A"}]}), json!({"criteria":[]})],
            ..Default::default()
        };
        assert!(discussion.plan().is_none());
        let latest = json!([{"title":"B","description":"Check every page"}]);
        discussion.history.push(json!({"criteria":latest}));
        discussion.feedback = "  \n 增加空列表检查".into();
        assert!(discussion.plan().is_none());
        discussion.feedback = "  \n ".into();
        assert_eq!(discussion.plan().unwrap()["criteria"], latest);
        discussion.base.clear();
        assert!(discussion.plan().is_none());
    }
}
