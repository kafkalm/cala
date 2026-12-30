//! Live connection setup stays local to the originating window. Only Core's
//! final authorization receipt appears in history.
use super::*;
use client::{applied, failed};
use settings::{brand_name, qr_image, settings_input, setup_path};

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Check,
    Install,
    Start,
    Configure,
    Poll,
}
pub(super) struct Link {
    service: String,
    path: String,
    draft: bool,
    fields: Vec<Entity<InputState>>,
    phase: &'static str,
    step: Option<Step>,
    status: Value,
    retry: Option<Step>,
    started: bool,
}
impl Link {
    fn slack(&self) -> bool {
        self.service == "slack"
    }
    fn worker(&self) -> &'static str {
        if self.slack() { "slack" } else { "feishu" }
    }
}
impl Cala {
    pub(super) fn bot_link(&mut self, id: String, e: &Value, w: &mut Window, cx: &mut Cx) {
        let service = e.s("service");
        let slack = service == "slack";
        let draft = !e.s("draft").is_empty();
        let account = first(e.s("account"), e.s("draft"));
        let path = routed(
            &owner(&id),
            &setup_path(
                if slack { "slack" } else { "feishu" },
                account,
                draft && !slack,
            ),
        );
        let fields = if slack && draft {
            (0..3)
                .map(|i| settings_input("", "", i < 2, w, cx))
                .collect()
        } else {
            Vec::new()
        };
        let link = Link {
            service: service.into(),
            path,
            draft,
            fields,
            phase: "checking",
            step: None,
            status: Value::Null,
            retry: None,
            started: false,
        };
        self.assistant.client.links.insert(id.clone(), link);
        self.link_step(id, Step::Check, w, cx)
    }
    pub(super) fn clean_bot_links(
        &mut self,
        host: &str,
        live: &HashSet<String>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let gone: Vec<_> = self
            .assistant
            .client
            .links
            .keys()
            .filter(|id| owner(id) == host && !live.contains(*id))
            .cloned()
            .collect();
        for id in gone {
            self.remove_link(&id, w, cx)
        }
    }
    fn remove_link(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        if let Some(link) = self.assistant.client.links.remove(id)
            && link.draft
            && link.started
            && link.step != Some(Step::Start)
        {
            self.job(
                w,
                cx,
                move |api| api.request("DELETE", &link.path, Value::Null),
                |_, _, _, _| {},
            )
        }
        self.remeasure_bot_line(id, cx)
    }
    fn remeasure_bot_line(&self, id: &str, cx: &mut Cx) {
        if let Some(i) = self.assistant.position(id)
            && let Some(list) = &self.assistant.list
        {
            list.remeasure_items(i..i + 1)
        }
        cx.notify()
    }
    fn link_step(&mut self, id: String, step: Step, w: &mut Window, cx: &mut Cx) {
        let Some(link) = self.assistant.client.links.get_mut(&id) else {
            return;
        };
        if link.step.is_some() {
            return;
        }
        let worker = link.worker();
        let host = owner(&id);
        let (method, path, body) = match step {
            Step::Check => ("GET", routed(&host, "extensions"), Value::Null),
            Step::Install => (
                "POST",
                routed(&host, &format!("extensions/{worker}/install")),
                json!({}),
            ),
            Step::Start => {
                link.started = true;
                ("POST", link.path.clone(), json!({}))
            }
            Step::Configure => {
                let values: Vec<_> = link
                    .fields
                    .iter()
                    .map(|v| v.read(cx).value().trim().to_owned())
                    .collect();
                if values.len() != 3 || values.iter().any(String::is_empty) {
                    return;
                }
                (
                    "PUT",
                    link.path.clone(),
                    json!({"app_token":values[0],"bot_token":values[1],"owner_id":values[2]}),
                )
            }
            Step::Poll => ("GET", link.path.clone(), Value::Null),
        };
        let cleanup = (step == Step::Start && link.draft).then(|| path.clone());
        link.step = Some(step);
        link.retry = None;
        if step != Step::Poll {
            link.phase = match step {
                Step::Check => "checking",
                Step::Install => "installing",
                _ => "connectingLabel",
            }
        }
        self.remeasure_bot_line(&id, cx);
        self.job(
            w,
            cx,
            move |api| api.request(method, &path, body),
            move |a, result, w, cx| {
                let Some(link) = a.assistant.client.links.get_mut(&id) else {
                    if let Some(path) = cleanup {
                        a.job(
                            w,
                            cx,
                            move |api| api.request("DELETE", &path, Value::Null),
                            |_, _, _, _| {},
                        )
                    }
                    return;
                };
                link.step = None;
                let success = result.is_ok();
                link.status = result.unwrap_or_else(|e| json!({"message":e.to_string()}));
                let status = &link.status;
                let mut finish = None;
                let mut next = None;
                let retry = if link.fields.is_empty() {
                    Step::Start
                } else {
                    Step::Configure
                };
                if !success {
                    link.retry = Some(if step == Step::Poll { retry } else { step })
                } else if matches!(step, Step::Check | Step::Install) {
                    if status[worker].yes("external") {
                        finish = Some(failed(tr("feishuExternal")))
                    } else if !status[worker].yes("ready") {
                        link.phase = "install";
                        if step == Step::Install {
                            link.status = json!({"message":tr("installationFailedRetry")});
                            link.retry = Some(Step::Install)
                        }
                    } else if link.fields.is_empty() {
                        next = Some(Step::Start)
                    } else {
                        link.phase = "input"
                    }
                } else if step == Step::Configure {
                    next = Some(Step::Start)
                } else if status.yes("ready") || status.s("phase") == "connected" {
                    finish = Some(applied(json!("connected")))
                } else if link.slack() && !status.yes("running")
                    || matches!(status.s("phase"), "error" | "external" | "idle")
                {
                    link.retry = Some(retry)
                } else {
                    link.phase = match status.s("phase") {
                        "scan" => "feishuScan",
                        "starting" => "feishuStarting",
                        "configure" => "feishuConfigure",
                        "connecting" => "feishuConnecting",
                        _ => "connectingLabel",
                    };
                    let key = id.clone();
                    cx.spawn_in(w, async move |this, cx| {
                        cx.background_executor()
                            .timer(Duration::from_millis(900))
                            .await;
                        let _ = this.update_in(cx, |a, w, cx| a.link_step(key, Step::Poll, w, cx));
                    })
                    .detach()
                }
                a.remeasure_bot_line(&id, cx);
                if let Some(receipt) = finish {
                    a.assistant.client.links.remove(&id);
                    a.finish_bot_effect(id, receipt, cx);
                    if a.page == Page::Settings(2) {
                        a.page_data(w, cx)
                    }
                } else if let Some(next) = next {
                    a.link_step(id, next, w, cx)
                }
            },
        )
    }
    pub(super) fn bot_link_card(&self, id: &str, link: &Link, cx: &Cx) -> Div {
        let c = self.colors;
        let mut body = col()
            .items_center()
            .gap(px(12.))
            .px(px(16.))
            .pt(px(16.))
            .border_1()
            .border_color(c.seam)
            .rounded(px(14.))
            .bg(c.card)
            .w_full()
            .max_w(px(if link.slack() { 340. } else { 268. }));
        let name = brand_name(&link.service);
        let input = link.phase == "input" || link.retry == Some(Step::Configure);
        if input {
            for (s, key) in link.fields.iter().zip(["appToken", "botToken", "memberID"]) {
                body = body.child(
                    col()
                        .w_full()
                        .gap(px(4.))
                        .child(label(tr(key), ty::ACTION, c.text))
                        .child(Input::new(s).h(px(36.))),
                )
            }
        }
        let go = id.to_owned();
        if let Some(step) = link.retry {
            body = body
                .child(label(
                    first(link.status.s("message"), &tr("connectionFailed")).to_owned(),
                    ty::BODY,
                    c.red,
                ))
                .child(button(
                    "retry",
                    tr("retry"),
                    false,
                    c,
                    cx,
                    move |a, w, cx| a.link_step(go.clone(), step, w, cx),
                ))
        } else if input {
            let can_submit = link
                .fields
                .iter()
                .all(|f| !f.read(cx).value().trim().is_empty());
            body = body.child(
                button("connect", tr("connect"), true, c, cx, move |a, w, cx| {
                    a.link_step(go.clone(), Step::Configure, w, cx)
                })
                .when(!can_submit, |v| v.tab_stop(false).opacity(0.45)),
            )
        } else if link.phase == "install" {
            body = body.child(button(
                "install",
                format!("{} · {name}", tr("install")),
                true,
                c,
                cx,
                move |a, w, cx| a.link_step(go.clone(), Step::Install, w, cx),
            ))
        } else {
            let scan = link.phase == "feishuScan";
            if scan {
                body = body.child(qr_image(
                    link.status.n("size") as usize,
                    link.status.s("qr").bytes().map(|b| b == b'1').collect(),
                    202,
                ))
            }
            let text = tr(link.phase).replace("{brand}", &name);
            body = body.child(
                row()
                    .gap(px(8.))
                    .when(!scan, |v| v.child(icon("loader-circle", 16., c.sub)))
                    .child(label(
                        if link.phase.starts_with("feishu") {
                            text
                        } else {
                            format!("{text} · {name}")
                        },
                        ty::BODY,
                        c.sub,
                    )),
            )
        }
        let close = id.to_owned();
        body.child(
            action("cancel", cx, move |a, w, cx| {
                a.remove_link(&close, w, cx);
                a.finish_bot_effect(close.clone(), json!({"status":"cancelled"}), cx)
            })
            .w_full()
            .h(px(38.))
            .justify_center()
            .border_t_1()
            .border_color(c.seam)
            .child(label(tr("cancelEdit"), ty::BODY, c.sub)),
        )
    }
}
