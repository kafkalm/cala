//! Dispatch only the commands addressed to this window by Core. An agent's
//! answer, even if it contains the exact JSON of a command, is just text.
use super::*;
use std::time::Instant;

const VIEWS: [&str; 16] = [
    "kanban",
    "archived",
    "radar",
    "new_topic",
    "token_statistics",
    "general_settings",
    "voice_settings",
    "connections",
    "devices",
    "providers",
    "space_settings",
    "projects_settings",
    "project_settings",
    "project_agent",
    "project_radar",
    "card_extensions",
];
const PREFS: [(&str, &str); 5] = [
    ("chat_font_size", "chatFontSize"),
    ("locale", "language"),
    ("send_mode", "sendWhileRunning"),
    ("terminal_theme", "terminalTheme"),
    ("dock_icon", "dockIcon"),
];

#[derive(Default)]
pub(super) struct Client {
    id: String,
    origin: String,
    order: i64,
    latest: HashMap<String, i64>,
    polls: HashMap<String, bool>,
    queued: HashMap<String, Instant>,
    executing: HashSet<String>,
    // Keep the effect's result until Core acknowledges it. On a lost response
    // the next poll can resend the same receipt without applying it twice.
    replies: HashMap<String, Value>,
    pub links: HashMap<String, super::connect::Link>,
}
fn uid() -> String {
    uuid::Uuid::new_v4().to_string()
}
fn slot(e: &Value) -> &str {
    match e.s("action") {
        "navigate" | "reveal" => "window",
        "set" => e.s("key"),
        action => action,
    }
}
pub(super) fn failed(message: impl Into<String>) -> Value {
    json!({"status":"failed","error":message.into()})
}
pub(super) fn applied(value: Value) -> Value {
    json!({"status":"applied","actual":value})
}
fn destination(host: &str, e: &Value) -> Value {
    let mut v = e.clone();
    for key in ["project", "topic", "task", "request"] {
        if let Some(Value::String(id)) = v.get_mut(key)
            && !id.is_empty()
        {
            *id = qualified(host, id)
        }
    }
    v
}
impl Client {
    fn superseded(&self, item: &Value, occupied: bool) -> Option<Value> {
        let action = &item["effect"];
        let key = slot(action);
        let outdated =
            item.n("order") > 0 && self.latest.get(key).is_some_and(|n| *n > item.n("order"));
        if key == "window"
            && (occupied
                || outdated
                || (!item.s("origin").is_empty() && self.origin != item.s("origin")))
        {
            return Some(failed(
                "The user moved on. Leave a link to the destination in this reply.",
            ));
        }
        outdated.then(|| failed("A newer request changed this setting."))
    }
}
impl Cala {
    pub(crate) fn moved_workspace(&mut self) {
        if self.assistant.client.order > 0 {
            self.assistant.client.origin = uid()
        }
    }
    fn bot_view_name(&self) -> &'static str {
        if self.panel == Some(Panel::Form) && self.form.kind == forms::Kind::Topic {
            return "new_topic";
        }
        match self.page {
            Page::Stats => "token_statistics",
            Page::Archive => "archived",
            Page::Radar => "radar",
            Page::Settings(i) => match self.preferences.detail.as_str() {
                "voiceInput" => "voice_settings",
                "cardExtensions" | "project-defaults" => "card_extensions",
                "project" => match self.preferences.tab {
                    1 => "project_radar",
                    2 => "project_agent",
                    _ => "project_settings",
                },
                _ => match i {
                    1 => "shortcuts",
                    2 => "connections",
                    3 => "devices",
                    4 => "providers",
                    5 => "space_settings",
                    6 => "projects_settings",
                    _ => "general_settings",
                },
            },
            _ => "kanban",
        }
    }
    fn bot_mics(&self) -> impl Iterator<Item = (String, &str)> {
        std::iter::once(("system".to_string(), "")).chain(
            self.voice
                .devices
                .iter()
                .enumerate()
                .map(|(i, (id, name))| (format!("{} · {name}", i + 1), id.as_str())),
        )
    }
    fn bot_catalog(&self) -> Value {
        let mut catalog = json!({
            "theme":{"current":first(&self.prefs.theme,"system"),"options":["light","dark","system"]},
            "bot_dictation":{"current":self.prefs.bot_dictation,"options":[true,false]},
        });
        for (key, id) in PREFS {
            if id == "dockIcon" && !cfg!(target_os = "macos") {
                continue;
            }
            let value = self.choice_value(id);
            let current = first(&value, "auto");
            let options: Vec<_> = settings::preferences::options(id)
                .into_iter()
                .map(|s| first(s, "auto"))
                .collect();
            if options.contains(&current) {
                catalog[key] = json!({"current":current,"options":options})
            }
        }
        if let Some((current, _)) = self.bot_mics().find(|(_, id)| *id == self.prefs.speech.mic) {
            let choices: Vec<_> = self.bot_mics().map(|(name, _)| name).collect();
            catalog["microphone"] = json!({"current":current,"options":choices});
        }
        catalog
    }
    pub(super) fn bot_context(&mut self) -> Value {
        let c = &mut self.assistant.client;
        if c.id.is_empty() {
            c.id = uid();
            c.origin = uid()
        }
        c.order += 1;
        let mut v = json!({"id":c.id,"origin":c.origin,"order":c.order,"views":VIEWS,"reveal":true,
            "agent_selection":true,"connections":["feishu","lark","slack"]});
        v["view"] = self.bot_view_name().into();
        v["settings"] = self.bot_catalog();
        if let Some(chat) = &self.chat {
            v["topic"] = native_id(self.board.task(&chat.id).s("topic_id")).into();
            v["task"] = native_id(&chat.id).into()
        }
        v
    }
    fn apply_bot_setting(&mut self, e: &Value, w: &mut Window, cx: &mut Cx) -> Value {
        let key = e.s("key");
        let value = e.s("value");
        if !self.bot_catalog()[key]["options"]
            .items()
            .contains(&e["value"])
        {
            return failed("Unavailable setting");
        }
        match key {
            "theme" => self.theme(value, w, cx),
            "bot_dictation" => {
                self.prefs.bot_dictation = e.yes("value");
                self.prefs.save()
            }
            "microphone" => {
                let Some(id) = self
                    .bot_mics()
                    .find_map(|(name, id)| (name == value).then(|| id.to_owned()))
                else {
                    return failed("Microphone unavailable");
                };
                self.prefs.speech.mic = id;
                self.prefs.save()
            }
            _ => {
                let Some((_, id)) = PREFS.iter().find(|(k, _)| *k == key) else {
                    return failed("Unavailable setting");
                };
                self.apply_preference(
                    id,
                    if key == "terminal_theme" && value == "auto" {
                        ""
                    } else {
                        value
                    },
                    w,
                    cx,
                )
            }
        }
        let actual = self.bot_catalog()[key]["current"].clone();
        if actual == e["value"] {
            applied(actual)
        } else {
            failed("Setting did not take effect")
        }
    }
    fn bot_navigate(&mut self, e: &Value, w: &mut Window, cx: &mut Cx) -> bool {
        let project = e.s("project");
        if !project.is_empty() && self.board.project(project).is_null() {
            return false;
        }
        let view = e.s("view");
        if !self.bot {
            self.toggle_bot(w, cx)
        }
        self.dock_on_reveal();
        match view {
            "kanban" => self.project(project, w, cx),
            "archived" | "token_statistics" | "radar" => {
                if !project.is_empty() {
                    self.project(project, w, cx)
                }
                self.go(
                    match view {
                        "archived" => Page::Archive,
                        "radar" => Page::Radar,
                        _ => Page::Stats,
                    },
                    w,
                    cx,
                )
            }
            "new_topic" => {
                self.project(project, w, cx);
                self.new_topic(Some(project.to_string()), w, cx)
            }
            "project_settings" | "project_agent" | "project_radar" => self.open_project_settings(
                project,
                match view {
                    "project_agent" => 2,
                    "project_radar" => 1,
                    _ => 0,
                },
                w,
                cx,
            ),
            "voice_settings" => {
                self.go(Page::Settings(0), w, cx);
                self.open_voice(w, cx)
            }
            "card_extensions" => {
                self.go(Page::Settings(0), w, cx);
                self.open_extension_defaults(false, w, cx)
            }
            _ => {
                let page = match view {
                    "general_settings" => 0,
                    "connections" => 2,
                    "devices" => 3,
                    "providers" => 4,
                    "space_settings" => 5,
                    "projects_settings" => 6,
                    _ => return false,
                };
                self.go(Page::Settings(page), w, cx)
            }
        }
        self.bot_view_name() == view
    }
    fn bot_has_target(&self, target: &Value) -> bool {
        let (project, topic, task) = (target.s("project"), target.s("topic"), target.s("task"));
        (project.is_empty() || !self.board.project(project).is_null())
            && (topic.is_empty() || self.board.topic(topic).s("project_id") == project)
            && (task.is_empty() || self.board.task(task).s("topic_id") == topic)
    }
    fn bot_move(&mut self, host: &str, item: &Value, w: &mut Window, cx: &mut Cx) -> Option<Value> {
        let effect = &item["effect"];
        let target = destination(host, effect);
        let space = item.s("space");
        let change = !space.is_empty() && space != self.prefs.space;
        let unavailable = || failed("Destination unavailable");
        if change || !self.bot_has_target(&target) {
            let id = qualified(host, item.s("id"));
            let c = &mut self.assistant.client;
            if let Some(started) = c.queued.get(&id) {
                return (started.elapsed() >= Duration::from_secs(5)).then(unavailable);
            }
            c.queued.insert(id, Instant::now());
            if change {
                if !self.spaces.items().iter().any(|s| s.s("id") == space) {
                    return Some(unavailable());
                }
                self.change_space(space.to_owned(), w, cx)
            } else {
                self.poll_board(true, w, cx)
            }
            return None;
        }
        if effect.s("action") == "navigate" {
            return Some(if self.bot_navigate(&target, w, cx) {
                applied(json!({"view":self.bot_view_name(),"project":effect["project"]}))
            } else {
                unavailable()
            });
        }
        if !self.reveal_bot(&target, w, cx) {
            return Some(unavailable());
        }
        let arrived = if target.s("task").is_empty() {
            self.chat.is_none() && self.prefs.project == target.s("project")
        } else {
            self.chat.as_ref().is_some_and(|ch| {
                ch.id == target.s("task")
                    && ch.target_request.as_deref().unwrap_or_default() == target.s("request")
            })
        };
        Some(if arrived {
            applied(
                json!({"project":effect["project"],"topic":effect["topic"],"task":effect["task"],"request":effect["request"]}),
            )
        } else {
            unavailable()
        })
    }
    pub(super) fn finish_bot_effect(&mut self, id: String, reply: Value, cx: &mut Cx) {
        let c = &mut self.assistant.client;
        c.queued.remove(&id);
        c.executing.remove(&id);
        c.replies.insert(id, reply);
        cx.notify()
    }
    fn dispatch_bot_command(&mut self, host: &str, item: &Value, w: &mut Window, cx: &mut Cx) {
        let id = qualified(host, item.s("id"));
        let c = &mut self.assistant.client;
        if c.executing.contains(&id) || c.replies.contains_key(&id) {
            return;
        }
        if let Some(rejection) = c.superseded(item, self.panel.is_some()) {
            self.finish_bot_effect(id, rejection, cx);
            return;
        }
        let e = &item["effect"];
        if item.n("order") > 0 && e.s("action") != "connect" {
            c.latest.insert(slot(e).to_string(), item.n("order"));
        }
        let reply = match e.s("action") {
            "set" => Some(self.apply_bot_setting(e, w, cx)),
            "navigate" | "reveal" => self.bot_move(host, item, w, cx),
            "bot_agent" => {
                c.executing.insert(id.clone());
                let mut next = e.clone();
                next.as_object_mut().unwrap().remove("action");
                let path = routed(host, "bot/agent");
                let data = json!({"selection":next});
                self.job(
                    w,
                    cx,
                    move |api| api.request("PUT", &path, data),
                    move |a, result, _, cx| {
                        if !a.assistant.client.executing.contains(&id) {
                            return;
                        }
                        let receipt = match result {
                            Ok(saved) if saved["selection"] == next => {
                                if a.assistant.agent_host == owner(&id) {
                                    a.queries.insert("bot-agent".into(), saved);
                                }
                                applied(next)
                            }
                            Ok(_) => failed("Bot agent selection mismatch"),
                            Err(e) => failed(e.to_string()),
                        };
                        a.finish_bot_effect(id, receipt, cx)
                    },
                );
                return;
            }
            "connect" => {
                c.executing.insert(id.clone());
                self.bot_link(id, e, w, cx);
                return;
            }
            _ => Some(failed("Unknown client command")),
        };
        if let Some(value) = reply {
            self.finish_bot_effect(id, value, cx)
        }
    }
    pub(super) fn wake_bot_client(&mut self, host: String, w: &mut Window, cx: &mut Cx) {
        let c = &mut self.assistant.client;
        if let Some(again) = c.polls.get_mut(&host) {
            *again = true;
            return;
        }
        c.polls.insert(host.clone(), false);
        self.poll_bot_client(host, 0, w, cx)
    }
    fn poll_bot_client(&mut self, host: String, delay: u64, w: &mut Window, cx: &mut Cx) {
        let Some(core) = self.core.clone() else {
            return;
        };
        let client = &self.assistant.client;
        let pending: Vec<_> = client
            .replies
            .iter()
            .filter(|(k, _)| owner(k) == host)
            .map(|(id, data)| {
                let mut body = data.clone();
                body["client_id"] = client.id.clone().into();
                (resource("bot/client-actions", id, ""), body)
            })
            .collect();
        let path = routed(
            &host,
            &format!("bot/client-actions?client_id={}&wait=true", client.id),
        );
        cx.spawn_in(w, async move |this, cx| {
            if delay > 0 {
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await
            }
            let task = pty::io().spawn_blocking(move || {
                // Read back even when a reply POST failed. Core may already
                // have committed it or another tab may have stopped the turn.
                for (route, payload) in pending {
                    let _ = core.request("POST", &route, payload);
                }
                core.get(&path)
            });
            let answer = task.await;
            let _ = this.update_in(cx, |a, w, cx| {
                let Ok(Ok(page)) = answer else {
                    a.poll_bot_client(host, 3000, w, cx);
                    return;
                };
                let list = page["items"].items();
                let live: HashSet<_> = list.iter().map(|i| qualified(&host, i.s("id"))).collect();
                let c = &mut a.assistant.client;
                let keep = |id: &String| owner(id) != host || live.contains(id);
                c.executing.retain(keep);
                c.queued.retain(|id, _| keep(id));
                c.replies.retain(|id, _| keep(id));
                let again = c.polls.insert(host.clone(), false) == Some(true);
                a.clean_bot_links(&host, &live, w, cx);
                let mut occupied = HashSet::new();
                for item in list {
                    let e = &item["effect"];
                    if e.s("action") != "connect" && !occupied.insert(slot(e)) {
                        continue;
                    }
                    a.dispatch_bot_command(&host, item, w, cx)
                }
                if again || page.yes("active") || !list.is_empty() {
                    let slow = !list.is_empty()
                        && list.iter().all(|v| v["effect"].s("action") == "connect");
                    a.poll_bot_client(host, if slow { 500 } else { 80 }, w, cx)
                } else {
                    a.assistant.client.polls.remove(&host);
                    a.refresh_bot(w, cx);
                    a.poll_board(true, w, cx)
                }
            });
        })
        .detach()
    }
    pub(super) fn bot_client_state(&self, state: &mut Value) {
        state["bot_theme"] = self.prefs.theme.clone().into();
        state["bot_view"] = self.bot_view_name().into();
        state["bot_actions"] = self.assistant.client.executing.len().into();
        state["bot_links"] = self.assistant.client.links.len().into();
        state["bot_idle"] = self.assistant.client.polls.is_empty().into();
    }
}

impl Cala {
    pub(super) fn bot_receipt(&self, e: &Value, cx: &Cx) -> Div {
        let c = self.colors;
        let effect = &e["data"];
        let id = e.s("id");
        if e.yes("pending")
            && let Some(link) = self.assistant.client.links.get(id)
        {
            return self.bot_link_card(id, link, cx);
        }
        let status = e["answer"].s("status");
        let ok = status == "applied";
        let label_text = match effect.s("action") {
            "connect" => {
                let service = match effect.s("service") {
                    "slack" => "Slack".into(),
                    "lark" => "Lark".into(),
                    _ => tr("feishu"),
                };
                if ok {
                    format!("{service} · {}", tr("connected"))
                } else {
                    service
                }
            }
            "set" if effect.s("key") == "theme" => format!(
                "{} · {}",
                tr("theme"),
                tr(if effect.s("value") == "system" {
                    "followSystem"
                } else {
                    effect.s("value")
                })
            ),
            "reveal" => [e.s("projectName"), e.s("topicTitle")]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" · "),
            "navigate" if effect.s("view") == "radar" => e.s("projectName").to_owned(),
            _ => String::new(),
        };
        let mut view = row()
            .flex_wrap()
            .gap(px(8.))
            .line_height(px(21.))
            .text_color(c.sub)
            .text_size(px(13.))
            .child(icon(
                if e.yes("pending") {
                    "loader-circle"
                } else if ok {
                    "circle-check"
                } else {
                    "circle-alert"
                },
                16.,
                if ok { c.done } else { c.sub },
            ))
            .child(
                gpui_component::label::Label::new(first(&label_text, e.s("text")).to_owned())
                    .selectable(true),
            );
        if !status.is_empty() && !ok {
            view = view.child(label(
                tr(match status {
                    "interrupted" => "botInterrupted",
                    "cancelled" => "botCancelled",
                    _ => "botFailed",
                }),
                11.,
                c.sub,
            ));
            if effect.s("action") == "connect" && !e["answer"].s("error").is_empty() {
                view = view.child(label(e["answer"].s("error").to_string(), 11., c.sub))
            }
        }
        if !e.yes("pending") && slot(effect) == "window" {
            let target = destination(&owner(id), effect);
            let key = if effect.s("view") == "radar" {
                "openRadar"
            } else if !effect.s("task").is_empty() {
                "openSession"
            } else {
                "botOpen"
            };
            view = view.child(destination_button(
                action("open-receipt", cx, move |a, w, cx| {
                    if target.s("action") == "reveal" {
                        a.reveal_bot(&target, w, cx);
                    } else if !a.bot_navigate(&target, w, cx) {
                        a.assistant.error = tr("botMissing")
                    }
                }),
                tr(key),
                c,
                ok,
            ))
        }
        view
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn a_new_destination_cancels_an_old_move_but_not_an_independent_setting() {
        let mut client = Client {
            origin: "first".into(),
            ..Client::default()
        };
        let cmd =
            |action, key| json!({"origin":"first","order":1,"effect":{"action":action,"key":key}});
        let open = cmd("reveal", "");
        assert!(client.superseded(&open, false).is_none());
        assert!(client.superseded(&open, true).is_some());
        client.origin = "second".into();
        assert!(client.superseded(&open, false).is_some());
        assert!(client.superseded(&cmd("set", "theme"), false).is_none());
        client.latest.insert("theme".into(), 2);
        assert!(client.superseded(&cmd("set", "theme"), false).is_some());
        assert!(client.superseded(&cmd("set", "locale"), false).is_none());
    }
}
