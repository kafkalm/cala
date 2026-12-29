use super::*;
use forms::Kind;
use std::{cell::Cell, rc::Rc};

#[derive(Default)]
pub(crate) struct Configuration {
    pub value: Value,
    pub error: String,
    pub bounds: Rc<Cell<Bounds<Pixels>>>,
    generation: u64,
    reading: bool,
    pub saving: bool,
    fallback: Option<bool>,
}
impl Configuration {
    pub fn shown(&self) -> &Value {
        if !self.value.yes("pending") && self.value["effective"].is_object() {
            &self.value["effective"]
        } else {
            &self.value["selected"]
        }
    }
    pub fn automatic(&self, t: &Value) -> Option<bool> {
        self.fallback
            .or_else(|| t["session"]["auto_switch"].as_bool())
    }
}
pub(crate) fn shield(mode: &str) -> &'static str {
    match mode {
        "full_access" => "shield-off",
        "approve_for_me" => "shield-check",
        _ => "shield",
    }
}
impl Cala {
    pub(super) fn configuration_state(&self, state: &mut Value) {
        let Some(ch) = &self.chat else { return };
        let v = &ch.config;
        state["config"] = json!(self.panel == Some(Panel::Form) && self.form.kind == Kind::Session);
        state["config_loaded"] = json!(!v.value.is_null());
        state["config_ready"] = json!(v.value.yes("can_update"));
        state["config_pending"] = json!(v.value.yes("pending"));
        state["config_saving"] = json!(v.saving);
        state["config_error"] = json!(!v.error.is_empty());
        state["config_fallback"] = json!(v.automatic(self.board.task(&ch.id)));
        state["config_window"] = v.value["selected"]["context_window"].clone();
        state["config_tier"] = json!(v.value["selected"].s("service_tier"));
        state["config_model"] = json!(v.value["selected"].s("model"));
        state["config_access"] = json!(v.value["selected"].s("permission_mode"));
        state["config_level"] = json!(v.value["selected"].s("reasoning_effort"))
    }
    pub(super) fn poll_configuration(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.full_bot() {
            return;
        }
        let Some(chat) = self.chat.as_mut() else {
            return;
        };
        let v = &mut chat.config;
        if v.reading || v.saving {
            return;
        }
        if v.fallback.is_some()
            && self.board.task(&chat.id)["session"]["auto_switch"].as_bool() == v.fallback
        {
            v.fallback = None
        }
        v.reading = true;
        let generation = v.generation;
        let entity = chat.input.entity_id();
        let id = chat.id.clone();
        let route = resource("tasks", &id, "session/config");
        self.job(
            w,
            cx,
            move |core| core.get(&route),
            move |a, result, _, cx| {
                let Some(ch) = a.chat_by_field(entity) else {
                    return;
                };
                let v = &mut ch.config;
                if v.generation != generation {
                    return;
                }
                v.reading = false;
                match result {
                    Ok(value) => {
                        if v.value == value && v.error.is_empty() {
                            return;
                        }
                        let old = std::mem::replace(&mut v.value, value);
                        v.error.clear();
                        let next = v.value["selected"].clone();
                        if a.form.kind == Kind::Session
                            && a.form.target == id
                            && a.form.choices.first() == Some(&old["selected"])
                        {
                            a.form.choices[0] = next
                        }
                    }
                    Err(e) => v.error = e.to_string(),
                }
                cx.notify()
            },
        )
    }
    pub(crate) fn apply_configuration(&mut self, auto: Option<bool>, w: &mut Window, cx: &mut Cx) {
        let id = self.form.target.clone();
        let Some(ch) = self.chat.as_ref().filter(|c| c.id == id) else {
            return;
        };
        let v = &ch.config;
        if v.saving || !v.value.yes("can_update") || self.outbox.sending.contains(&id) {
            self.form.choices[0] = v.value["selected"].clone();
            return;
        }
        let entity = ch.input.entity_id();
        let choice = &self.form.choices[0];
        let before = &v.value["selected"];
        let switch = before.s("agent") != choice.s("agent")
            || before.s("provider_id") != choice.s("provider_id");
        let (method, path, body) = if let Some(on) = auto {
            ("POST", "account", json!({"account":null,"auto_switch":on}))
        } else {
            let descriptor = self.data(if self.form.host.is_empty() {
                "agents"
            } else {
                "task-agents"
            })["agents"]
                .items()
                .iter()
                .find(|a| a.s("id") == choice.s("agent"));
            let default = descriptor.map_or("", |d| d["defaults"].s("permission_mode"));
            let mode = if before.s("agent") == choice.s("agent") {
                first(choice.s("permission_mode"), before.s("permission_mode"))
            } else {
                default
            };
            let model = choice["model"]
                .as_str()
                .filter(|s| !matches!(*s, "" | "default"));
            let mut payload = json!({
                "agent":choice["agent"],
                "model":model,
                "reasoning_effort":choice["reasoning_effort"],
                "service_tier":choice["service_tier"],
                "context_window":choice["context_window"]
            });
            if !mode.is_empty() {
                payload["permission_mode"] = json!(mode)
            }
            if !choice.s("provider_id").is_empty() {
                payload["provider_id"] = choice["provider_id"].clone()
            }
            ("PUT", "session/config", payload)
        };
        let v = &mut self.chat.as_mut().unwrap().config;
        v.generation += 1;
        v.saving = true;
        v.reading = false;
        self.error.clear();
        let route = resource("tasks", &id, path);
        self.job(
            w,
            cx,
            move |core| core.request(method, &route, body),
            move |a, result, w, cx| {
                let picker = a.form.kind == Kind::Session && a.form.target == id;
                let Some(ch) = a.chat_by_field(entity) else {
                    return;
                };
                let v = &mut ch.config;
                v.saving = false;
                match result {
                    Ok(config) => {
                        v.error.clear();
                        if let Some(on) = auto {
                            v.fallback = Some(on)
                        } else {
                            v.value = config
                        }
                        if picker {
                            a.form.choices[0] = v.value["selected"].clone();
                            if switch {
                                a.pick(forms::Pick::Agent(0), w, cx)
                            }
                        }
                        if a.chat.as_ref().is_some_and(|ch| ch.id == id) {
                            a.read_meter(false, w, cx);
                        }
                        a.poll_board(true, w, cx)
                    }
                    Err(e) => {
                        if picker {
                            a.form.choices[0] = v.value["selected"].clone()
                        }
                        a.error = e.to_string();
                    }
                }
                cx.notify()
            },
        );
        cx.notify()
    }
    pub(crate) fn config_control(
        &self,
        ch: &session::Chat,
        layout: session::ComposerWidth,
        cx: &Cx,
    ) -> Stateful<Div> {
        let c = self.colors;
        let cfg = &ch.config;
        let choice = cfg.shown();
        let selected = &cfg.value["selected"];
        use session::ComposerWidth::*;
        let wide = layout == Wide;
        let agent = choice.s("agent");
        let level = choice.s("reasoning_effort");
        let model = match choice.s("model") {
            "" | "default" if matches!(layout, Narrow | Tiny) => "",
            "" | "default" => agent_name(agent),
            other => other,
        };
        let text = model.to_owned();
        let mode = selected.s("permission_mode");
        let key = ch.id.clone();
        let pending = cfg.value.is_null();
        let enabled =
            cfg.value.yes("can_update") && !cfg.saving && !self.outbox.sending.contains(&ch.id);
        action("agent", cx, move |a, w, cx| {
            if enabled {
                a.form_for(Kind::Session, &key, w, cx)
            }
        })
        .h(px(32.))
        .gap(px(if wide { 8. } else { 4. }))
        .px(px(8.))
        .min_w_0()
        .max_w(px(280.))
        .rounded(px(7.))
        .when(enabled, |v| v.hover(move |s| s.bg(c.selected)))
        .when(!enabled, |v| {
            v.tab_stop(false).cursor_default().opacity(0.72)
        })
        .when(pending, |v| v.child(icon("loader-circle", 15., c.sub)))
        .when(!pending, |v| {
            v.child(if cfg.saving {
                icon("loader-circle", 20., c.sub).into_any_element()
            } else {
                agent_mark(agent, 20., c)
            })
            .when(!text.is_empty() || !level.is_empty(), |v| {
                v.child(
                    row()
                        .min_w_0()
                        .gap(px(3.5))
                        .when(!text.is_empty(), |v| v.child(label(text, 13., c.text)))
                        .when(!level.is_empty(), |v| {
                            v.child(label(forms::effort(level), 13., c.sub))
                        }),
                )
            })
            .children(speed_mark(choice.s("service_tier"), c.sub))
            .child(icon(
                shield(mode),
                16.,
                if mode == "full_access" { c.red } else { c.sub },
            ))
            .when(layout != Tiny, |v| {
                v.child(icon("chevron-down", 15., c.sub))
            })
        })
    }
}

impl Cala {
    pub(crate) fn config_permissions(
        &self,
        permissions: &[String],
        current: &str,
        retry: Option<Stateful<Div>>,
        cx: &Cx,
    ) -> Div {
        let c = self.colors;
        let mut panel = col().gap(px(8.)).flex_none();
        if retry.is_some() || !permissions.is_empty() {
            let mut rows = col().border_t_1().border_color(c.seam).gap(px(2.)).child(
                label(tr("permissions"), 11., c.sub)
                    .px(px(10.))
                    .line_height(px(40.))
                    .h(px(32.)),
            );
            for (i, permission) in permissions.iter().enumerate() {
                let mode = permission.clone();
                let selected = mode == current;
                let tone = if mode == "full_access" {
                    c.red
                } else if selected {
                    c.text
                } else {
                    c.sub
                };
                rows = rows.child(
                    action(("config-access", i), cx, move |a, w, cx| {
                        a.form.cascade = None;
                        a.form.choices[0]["permission_mode"] = json!(mode);
                        a.apply_configuration(None, w, cx)
                    })
                    .aria_label(forms::permission_text(permission))
                    .aria_selected(selected)
                    .h(px(36.))
                    .px(px(10.))
                    .gap(px(10.))
                    .rounded(px(6.))
                    .when(selected, |v| v.bg(c.selected))
                    .hover(move |s| s.bg(c.selected))
                    .child(icon(shield(permission), 16., tone))
                    .child(label(forms::permission_text(permission), 12., tone).flex_1())
                    .when(selected, |v| v.child(icon("check", 16., c.text))),
                );
            }
            panel = panel.child(rows.children(retry))
        }
        if let Some(ch) = self
            .chat
            .as_ref()
            .filter(|ch| ch.config.value.yes("account_fallback"))
        {
            let auto = ch.config.automatic(self.board.task(&ch.id));
            panel = panel.child(
                action("fallback", cx, move |a, w, cx| {
                    if let Some(on) = auto {
                        a.form.cascade = None;
                        a.apply_configuration(Some(!on), w, cx)
                    }
                })
                .gap(px(5.))
                .border_t_1()
                .border_color(c.seam)
                .pt(px(8.))
                .h(px(37.))
                .px(px(10.))
                .child(label(tr("accountFallback"), 12., c.text).flex_1())
                .switch_label(tr("accountFallback"), auto.unwrap_or(false))
                .child(toggle(auto.unwrap_or(false), c))
                .when(auto.is_none(), |v| {
                    v.tab_stop(false).opacity(0.5).cursor_default()
                }),
            )
        }
        panel.when(!self.error.is_empty(), |v| {
            v.child(label(self.error.clone(), 12., c.red))
        })
    }
}
