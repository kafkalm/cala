//! Native Bot messages share the session request controls.
use super::*;
use gpui_component::label::Label;
use requests::{Request, Slot};

#[derive(Default)]
pub(crate) struct Forms {
    pub(crate) dirty: bool,
    pub(crate) items: Vec<Request>,
}
impl Cala {
    pub(crate) fn refresh_bot_requests(&mut self, w: &mut Window, cx: &mut Cx) {
        let b = &mut self.assistant;
        b.forms.dirty = false;
        let mut old = std::mem::take(&mut b.forms.items);
        for e in b.feed.entries.values().filter(|e| e.yes("pending")) {
            let mut question = e["data"].clone();
            if question["interaction"].is_null() {
                continue;
            }
            let id = e.s("id");
            let req = if let Some(i) = old.iter().position(|v| v.id == id) {
                old.swap_remove(i)
            } else {
                question["id"] = json!(id);
                Request::new(&question, Default::default(), w, cx)
            };
            b.forms.items.push(req);
        }
    }
    pub(crate) fn measure_bot_request(&self, i: usize) {
        let bot = &self.assistant;
        if let Some(req) = bot.forms.items.get(i)
            && let Some(ix) = bot.position(&req.id)
            && let Some(list) = &bot.list
        {
            list.remeasure_items(ix..ix + 1)
        }
    }
    pub(crate) fn bot_respond(
        &mut self,
        i: usize,
        decision: Option<&str>,
        cancel: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let b = &self.assistant;
        let Some(req) = b.forms.items.get(i).filter(|r| r.submitted.is_none()) else {
            return;
        };
        let id = req.id.clone();
        let mut body = json!({"id":native_id(&id)});
        if cancel {
            body["cancel"] = json!(true);
        } else {
            let reply = if let Some(key) = decision {
                json!({"kind":"approval","action_id":key})
            } else if let Some(reply) = req.answers(cx) {
                reply
            } else {
                return;
            };
            body["reply"] = reply;
        }
        body["client"] = self.bot_context();
        let route = routed(&owner(&id), "bot/actions");
        self.assistant.forms.items[i].submitted = Some(decision.unwrap_or("submit").to_owned());
        self.assistant.error.clear();
        self.job(
            w,
            cx,
            move |api| api.request("POST", &route, body),
            move |a, res, w, cx| {
                match res {
                    Ok(_) => {
                        a.wake_bot_client(owner(&id), w, cx);
                        a.refresh_bot(w, cx)
                    }
                    Err(e) => {
                        if let Some(q) = a.assistant.forms.items.iter_mut().find(|r| r.id == id) {
                            q.submitted = None
                        }
                        a.assistant.error = e.to_string()
                    }
                }
                cx.notify()
            },
        );
        cx.notify()
    }
    pub(super) fn reveal_bot_task(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let req = self.board.data["requests"]
            .items()
            .iter()
            .find(|v| v.s("task_id") == id && v.s("status") == "pending")
            .map(|v| v.s("id").to_owned());
        if self.board.task(id).is_null() {
            self.assistant.error = tr("botMissing");
            return;
        }
        self.visit_bot_session(id, req, w, cx)
    }
    fn visit_bot_session(
        &mut self,
        task: &str,
        request: Option<String>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        self.dock_on_reveal();
        let topic = self.board.topic(self.board.task(task).s("topic_id"));
        let project = topic.s("project_id").to_owned();
        if self.prefs.project != project {
            self.project(&project, w, cx)
        }
        self.view_activity(task, request, true, w, cx)
    }
    pub(super) fn reveal_bot(&mut self, target: &Value, w: &mut Window, cx: &mut Cx) -> bool {
        let task = first(target.s("taskId"), target.s("task"));
        let topic = first(target.s("topicId"), target.s("topic"));
        let project = first(target.s("projectId"), target.s("project"));
        let request = first(
            target.s("requestId"),
            first(
                target.s("request"),
                if target.s("kind").starts_with("request.") {
                    target["data"].s("id")
                } else {
                    target["data"].s("request")
                },
            ),
        );
        if !task.is_empty() && !self.board.task(task).is_null() {
            self.visit_bot_session(
                task,
                (!request.is_empty()).then(|| request.to_string()),
                w,
                cx,
            );
        } else if !topic.is_empty() && !self.board.topic(topic).is_null() {
            if self.bot {
                self.dock_on_reveal()
            }
            self.reveal_topic(topic, w, cx);
        } else if !project.is_empty() && !self.board.project(project).is_null() {
            if self.bot {
                self.dock_on_reveal()
            }
            self.project(project, w, cx)
        } else {
            self.assistant.error = tr("botMissing");
            return false;
        }
        true
    }
    fn bot_query_for(&self, e: &Value) -> Option<&str> {
        let history = &self.assistant.history;
        (e.s("id") == history.target && !history.query.is_empty()).then_some(history.query.as_str())
    }
    pub(super) fn bot_label(&self, e: &Value, text: &str) -> Label {
        let mut label = Label::new(text.to_owned()).selectable(true);
        if let Some(query) = self.bot_query_for(e) {
            label = label.highlights(query)
        }
        label
    }
    pub(super) fn bot_result(&self, e: &Value, w: &mut Window, cx: &mut Cx) -> Div {
        let c = self.colors;
        let text = e.s("text").to_owned();
        let id = e.s("id").to_owned();
        let mut body = col().w_full().items_start().gap(px(8.));
        // Only painted message bodies count. A timestamp, source chip or
        // another child of the same virtual row can be visible on its own.
        if self.assistant.feed.is_unread(&id) {
            let visible = self.assistant.feed.visible.clone();
            let key = id.clone();
            body = body.relative().child(
                canvas(
                    |_, _, _| (),
                    move |b, _, w, _| {
                        let clip = w.content_mask().bounds;
                        let height = b.bottom().min(clip.bottom()) - b.top().max(clip.top());
                        if b.size.height > px(0.)
                            && height >= b.size.height.min(px(20.))
                            && w.is_window_active()
                        {
                            visible.borrow_mut().insert(key);
                        }
                    },
                )
                .absolute()
                .inset_0(),
            );
        }
        match e.s("kind") {
            "file" => {
                return self.bot_links(
                    body.child(self.bot_file_card(&e["data"], e.s("projectName"), cx)),
                    e,
                    cx,
                );
            }
            "client" => return body.child(self.bot_receipt(e, cx)),
            "notice" => {
                let status = tr(if e["data"].s("status") == "done" {
                    "boardDone"
                } else {
                    "boardNeedsYou"
                });
                return body.child(
                    action("notice", cx, move |a, w, cx| a.inspect_message(&id, w, cx))
                        .gap(px(8.))
                        .py(px(8.))
                        .px(px(12.))
                        .rounded(px(9.))
                        .bg(tint(c))
                        .child(label(
                            format!("{} · {text} · {status}", e.s("projectName")),
                            ty::ACTION,
                            c.accent,
                        ))
                        .child(icon("chevron-right", 15., c.accent)),
                );
            }
            "error" => {
                body = body.child(
                    row()
                        .items_start()
                        .gap(px(8.))
                        .text_color(c.red)
                        .child(icon("circle-alert", 16., c.red))
                        .child(Label::new(text).selectable(true)),
                );
                body = self.bot_links(body, e, cx);
                if let Some(job) = self
                    .assistant
                    .feed
                    .jobs
                    .get(e.s("flow"))
                    .filter(|j| j.s("state") == "error" && j.s("result") == id)
                {
                    body = body.child(self.bot_job_retry(job, cx))
                }
                return body;
            }
            _ => (),
        }
        let data = &e["data"];
        if e.yes("decision") && !e["answer"].is_null() {
            let leading = ty::bot_response_leading(self.assistant.nav.side);
            let name = decision_text(e);
            body = body.child(
                action("decision", cx, {
                    let id = id.clone();
                    move |a, w, cx| a.inspect_message(&id, w, cx)
                })
                .gap(px(12.))
                .px(px(16.))
                .py(px(12.))
                .bg(c.card)
                .rounded(px(14.))
                .border_1()
                .border_color(c.seam)
                .max_w_full()
                .child(icon("circle-check", 17., c.done).flex_none())
                .child(
                    col()
                        .gap(px(4.))
                        .child(
                            div()
                                .text_size(ty::ITEM.size())
                                .line_height(px(
                                    (self.prefs.chat_size.max(14) as f32 * leading).floor()
                                ))
                                .text_color(c.text)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(decision_title(e)),
                        )
                        .child(
                            div()
                                .text_size(ty::CONTROL.size())
                                .line_height(ty::CONTROL.size() * leading)
                                .text_color(c.sub)
                                .font_weight(ty::AUTHOR_WEIGHT)
                                .child(name),
                        ),
                )
                .child(icon("chevron-right", 15., c.sub).flex_none()),
            );
        } else {
            let prose = data["prompt"]
                .as_str()
                .unwrap_or(if interaction(e).is_null() { &text } else { "" });
            if !prose.is_empty() {
                body = body.child(
                    rich::copyable_message(div(), id.clone(), prose.to_owned().into(), cx)
                        .max_w_full()
                        .when(cfg!(target_os = "macos") && contains_han(prose), |v| {
                            v.font(prose_font())
                        })
                        .child(markup::message(
                            format!("bot-text-{id}"),
                            prose,
                            self.bot_query_for(e),
                            c,
                            w,
                            cx,
                        )),
                );
            }
            body = self.bot_links(body, e, cx);
            if !interaction(e).is_null() {
                body = body.child(self.bot_form(e, w, cx));
            }
            return body;
        }
        self.bot_links(body, e, cx)
    }
    fn inspect_message(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        if let Some(e) = self.assistant.feed.entries.get(id) {
            self.inspect_bot(Detail::Entry(e.clone()), w, cx)
        }
    }
    fn bot_links(&self, mut body: Div, entry: &Value, cx: &Cx) -> Div {
        let links = entry["data"]["links"].items();
        if links.is_empty() {
            return body;
        }
        let bot = &self.assistant;
        let job = bot.feed.jobs.get(entry.s("flow")).filter(|job| {
            job.s("result") == entry.s("id")
                && job.n("seq") < entry.n("seq")
                && bot.job_visible(job)
        });
        for (i, link) in links.iter().enumerate() {
            let target = &link["target"];
            if job.is_some_and(|j| duplicate_target(j, target)) {
                continue;
            }
            body = body.child(self.bot_message_link(link, format!("bot-link-{i}"), cx));
        }
        body
    }
    fn bot_message_link(&self, link: &Value, key: String, cx: &Cx) -> AnyElement {
        let c = self.colors;
        let target = &link["target"];
        let pending = self.board.data["requests"].items().iter().find(|q| {
            q.s("task_id") == target.s("taskId")
                && q.s("id") == target.s("requestId")
                && q.s("status") == "pending"
        });
        let caption = if let Some(req) = pending {
            tr(if req["interaction"].s("kind") == "approval" {
                "botApprove"
            } else {
                "botOpen"
            })
        } else if target.s("requestId").is_empty() {
            link.s("label").to_string()
        } else {
            tr("botOpen")
        };
        let mut dest = target.clone();
        if pending.is_none() {
            dest["requestId"] = Value::Null;
        }
        let link = destination_button(
            action(key, cx, move |a, w, cx| {
                a.reveal_bot(&dest, w, cx);
            }),
            caption,
            c,
            pending.is_some(),
        );
        if pending.is_none() {
            return link.into_any_element();
        }
        let task = self.board.task(target.s("taskId"));
        let topic = self.board.topic(task.s("topic_id"));
        let name = title(self.board.project(topic.s("project_id")));
        row()
            .w_full()
            .max_w(px(486.))
            .flex_wrap()
            .gap(px(12.))
            .px(px(16.))
            .py(px(12.))
            .rounded(px(14.))
            .bg(c.attention.opacity(0.08))
            .child(
                col()
                    .flex_1()
                    .gap(px(4.))
                    .child(label(
                        format!("{} / {}", name, title(topic)),
                        ty::CONTROL_ACTION,
                        c.attention,
                    ))
                    .child(label(title(task).to_owned(), ty::ITEM_ACTION, c.text)),
            )
            .child(link)
            .into_any_element()
    }
    fn bot_form(&self, entry: &Value, w: &Window, cx: &Cx) -> AnyElement {
        let c = self.colors;
        if !entry.yes("pending") {
            if entry["answer"].is_null() {
                return label(tr("botCancelled"), ty::CONTROL, c.sub).into_any_element();
            }
            return row()
                .gap(px(8.))
                .child(icon("circle-check", 16., c.done))
                .child(label(decision_text(entry), ty::BODY, c.done))
                .into_any_element();
        }
        let Some(i) = self
            .assistant
            .forms
            .items
            .iter()
            .position(|v| v.id == entry.s("id"))
        else {
            return div().into_any_element();
        };
        let q = &self.assistant.forms.items[i];
        col()
            .w_full()
            .max_w(px(486.))
            .gap(px(8.))
            .child(self.request_body(Slot::Bot(i), q, entry["data"].s("submit"), 486., w, cx))
            .child(
                action("cancel-question", cx, move |a, w, cx| {
                    a.bot_respond(i, None, true, w, cx)
                })
                .aria_label(tr("botCancel"))
                .when(q.submitted.is_some(), |v| v.opacity(0.5).tab_stop(false))
                .h(px(22.))
                .child(label(tr("botCancel"), ty::CONTROL, c.sub)),
            )
            .into_any_element()
    }
}
fn duplicate_target(job: &Value, target: &Value) -> bool {
    target.s("requestId").is_empty()
        && job["tasks"].items().iter().any(|task| {
            if !target.s("taskId").is_empty() {
                task.s("id") == target.s("taskId")
            } else {
                !target.s("topicId").is_empty() && task.s("topic") == target.s("topicId")
            }
        })
}
pub(super) fn interaction(e: &Value) -> &Value {
    &e["data"]["interaction"]
}
pub(super) fn decision_title(e: &Value) -> String {
    let parts = interaction(e)["questions"]
        .items()
        .iter()
        .map(|q| q.s("text"))
        .collect::<Vec<_>>()
        .join(" · ");
    first(&parts, e.s("text")).to_string()
}
pub(super) fn decision_text(e: &Value) -> String {
    let q = interaction(e);
    let (name, text) = requests::receipt(q, &e["answer"]);
    if text.is_empty() { tr(name) } else { text }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn session_shortcuts_never_hide_a_request_or_a_different_task() {
        let job = json!({"tasks":[{"id":"a","topic":"topic"}]});
        assert!(duplicate_target(&job, &json!({"taskId":"a"})));
        assert!(duplicate_target(&job, &json!({"topicId":"topic"})));
        assert!(!duplicate_target(
            &job,
            &json!({"taskId":"a","requestId":"r"})
        ));
        assert!(!duplicate_target(
            &job,
            &json!({"taskId":"b","topicId":"topic"})
        ));
    }
    #[test]
    fn native_questions_use_structured_labels_for_receipts() {
        let e = json!({"data":{"prompt":"Choose","interaction":{"kind":"question","questions":[
            {"id":"q","text":"Where?","options":[{"id":"a","label":"Here"}]}]}},
            "answer":{"kind":"question","answers":[{"question_id":"q","option_ids":["a"]}]}});
        assert_eq!(decision_title(&e), "Where?");
        assert_eq!(decision_text(&e), "Here");
    }
}
