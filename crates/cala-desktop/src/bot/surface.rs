//! Cala's Core supplies a bounded A2UI catalog. Render its fields through the
//! same request controls as an open session, including IME and multi-select.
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
            let surface = &e["data"]["createSurface"];
            let mut question = surface["dataModel"]["question"].clone();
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
        let Some(e) = b.feed.entries.get(&id) else {
            return;
        };
        let surface = e["data"]["createSurface"].clone();
        let Some(node) = surface["components"]
            .items()
            .iter()
            .find(|n| n["action"]["event"].s("name") == "answer")
        else {
            return;
        };
        let mut context = json!({"questionId":node["action"]["event"]["context"]["questionId"]});
        if !cancel {
            let reply = if let Some(key) = decision {
                json!({"kind":"approval","action_id":key})
            } else if let Some(reply) = req.answers(cx) {
                reply
            } else {
                return;
            };
            context["reply"] = reply;
        }
        let client = self.bot_context();
        let body = json!({"version":"1.0","client":client,"action":{
            "surfaceId":native_id(surface.s("surfaceId")),"sourceComponentId":node["id"],
            "name":if cancel{"cancel"}else{"answer"},"timestamp":chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis,true),
            "context":context
        }});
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
            first(target.s("request"), target["data"].s("request")),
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
        match e.s("kind") {
            "file" => return body.child(self.bot_file_card(&e["data"], e.s("projectName"), cx)),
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
                        .child(strong(
                            format!("{} · {text} · {status}", e.s("projectName")),
                            13.,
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
        let surface = &e["data"]["createSurface"];
        if e.yes("decision") && !e["answer"].is_null() {
            let leading = if self.assistant.nav.side { 1.62 } else { 1.72 };
            let name = decision_text(e);
            return body.child(
                action("decision", cx, move |a, w, cx| {
                    a.inspect_message(&id, w, cx)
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
                                .text_size(px(14.))
                                .line_height(px(
                                    (self.prefs.chat_size.max(14) as f32 * leading).floor()
                                ))
                                .text_color(c.text)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(decision_title(e)),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .line_height(px(12. * leading))
                                .text_color(c.sub)
                                .font_weight(FontWeight(560.))
                                .child(name),
                        ),
                )
                .child(icon("chevron-right", 15., c.sub).flex_none()),
            );
        }
        if surface.s("catalogId") == "urn:cala:workspace:v1" {
            let root = self.surface_node(e, "root", 0, w, cx);
            return body.pt(px(4.)).child(root);
        }
        body.child(self.bot_label(e, &text))
    }
    fn inspect_message(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        if let Some(e) = self.assistant.feed.entries.get(id) {
            self.inspect_bot(Detail::Entry(e.clone()), w, cx)
        }
    }
    fn surface_node(
        &self,
        entry: &Value,
        id: &str,
        depth: usize,
        w: &mut Window,
        cx: &mut Cx,
    ) -> AnyElement {
        let c = self.colors;
        let surface = &entry["data"]["createSurface"];
        let nodes = surface["components"].items();
        let Some(node) = nodes
            .iter()
            .find(|n| n.s("id") == id && depth < nodes.len())
        else {
            return div().into_any_element();
        };
        let interaction = &node["action"]["event"];
        let target = &interaction["context"];
        let key = format!("surface-{id}");
        match node.s("component") {
            "Column" | "Row" => {
                let container = if node.s("component") == "Row" {
                    row().flex_wrap()
                } else {
                    col().items_start()
                };
                container
                    .id(key)
                    .gap(px(8.))
                    .w_full()
                    .children(
                        node["children"]
                            .items()
                            .iter()
                            .filter_map(Value::as_str)
                            .map(|id| self.surface_node(entry, id, depth + 1, w, cx)),
                    )
                    .into_any_element()
            }
            "Text" => {
                let text = node.s("text").to_owned();
                if node.s("variant").is_empty() {
                    return div()
                        .max_w_full()
                        .when(cfg!(target_os = "macos") && contains_han(&text), |v| {
                            v.font(prose_font())
                        })
                        .child(markup::message(
                            key,
                            &text,
                            self.bot_query_for(entry),
                            c,
                            w,
                            cx,
                        ))
                        .into_any_element();
                }
                div()
                    .when(node.s("variant") == "heading", |v| {
                        v.text_size(px(16.)).font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(self.bot_label(entry, &text))
                    .into_any_element()
            }
            "Button" if interaction.s("name") == "reveal" => {
                let pending = self.board.data["requests"].items().iter().find(|q| {
                    q.s("task_id") == target.s("taskId")
                        && q.s("id") == target.s("requestId")
                        && q.s("status") == "pending"
                });
                let label = if let Some(req) = pending {
                    tr(if req["interaction"].s("kind") == "approval" {
                        "botApprove"
                    } else {
                        "botOpen"
                    })
                } else if target.s("requestId").is_empty() {
                    node.s("label").to_string()
                } else {
                    tr("botOpen")
                };
                let dest = target.clone();
                let link = destination_button(
                    action(key, cx, move |a, w, cx| {
                        a.reveal_bot(&dest, w, cx);
                    }),
                    label,
                    c,
                    false,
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
                            .child(strong(
                                format!("{} / {}", name, title(topic)),
                                12.,
                                c.attention,
                            ))
                            .child(strong(title(task).to_owned(), 14., c.text)),
                    )
                    .child(link)
                    .into_any_element()
            }
            "RequestForm" => {
                if !entry.yes("pending") {
                    if entry["answer"].is_null() {
                        return label(tr("botCancelled"), 12., c.sub).into_any_element();
                    }
                    return row()
                        .gap(px(8.))
                        .child(icon("circle-check", 16., c.done))
                        .child(label(decision_text(entry), 13., c.done))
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
                    .child(self.request_body(
                        Slot::Bot(i),
                        q,
                        surface["dataModel"].s("submit"),
                        486.,
                        w,
                        cx,
                    ))
                    .child(
                        action("cancel-question", cx, move |a, w, cx| {
                            a.bot_respond(i, None, true, w, cx)
                        })
                        .h(px(22.))
                        .child(label(tr("botCancel"), 12., c.sub)),
                    )
                    .into_any_element()
            }
            _ => div().into_any_element(),
        }
    }
}
pub(super) fn interaction(e: &Value) -> &Value {
    let q = &e["data"]["createSurface"]["dataModel"]["question"]["interaction"];
    if q.is_null() {
        &e["data"]["interaction"]
    } else {
        q
    }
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
