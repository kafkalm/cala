use super::*;

pub(super) struct Launch {
    args: Entity<InputState>,
    vars: Vec<Variable>,
    add: FocusHandle,
    local: Option<(Entity<InputState>, Entity<InputState>)>,
    pub(super) expanded: bool,
    pub(super) error: String,
}
struct Variable {
    key: Entity<InputState>,
    value: Entity<InputState>,
    saved: bool,
    touched: bool,
}
pub(crate) fn field(
    initial: &str,
    placeholder: &str,
    secret: bool,
    w: &mut Window,
    cx: &mut Cx,
) -> Entity<InputState> {
    let input = cx.new(|cx| {
        InputState::new(w, cx)
            .default_value(initial.to_owned())
            .placeholder(placeholder.to_owned())
            .masked(secret)
    });
    cx.subscribe_in(&input, w, move |a, entry, e, w, cx| {
        let target = a.preferences.agents.launch.iter_mut().find(|(_, edit)| {
            edit.args == *entry
                || edit
                    .local
                    .as_ref()
                    .is_some_and(|(name, cmd)| name == entry || cmd == entry)
                || edit
                    .vars
                    .iter()
                    .any(|row| row.key == *entry || row.value == *entry)
        });
        if matches!(e, InputEvent::PressEnter { .. }) && !a.busy && !entry.read(cx).is_composing() {
            if let Some((id, _)) = target {
                let id = id.clone();
                if a.preferences.agents.launch[&id].dirty(&a.installed_agent(&id)["launch"], cx) {
                    a.save_launch(&id, w, cx);
                }
            }
        } else if matches!(e, InputEvent::Change) {
            if let Some((_, edit)) = target {
                if let Some(row) = edit.vars.iter_mut().find(|row| row.value == *entry) {
                    row.touched = true;
                }
                edit.error.clear();
            } else {
                a.error.clear();
            }
            cx.notify()
        }
    })
    .detach();
    input
}
fn line(key: &str, narrow: bool, c: Colors) -> Div {
    let name = label(
        tr(key),
        if narrow {
            ty::BODY_VALUE
        } else {
            ty::LAUNCH_LABEL
        },
        c.text,
    );
    if narrow {
        col().gap(px(8.)).child(name)
    } else {
        row()
            .items_start()
            .gap(px(8.))
            .child(name.w(px(140.)).flex_none())
    }
    .flex_none()
    .border_t_1()
    .border_color(c.seam)
    .py(px(12.))
}
impl Variable {
    fn new(name: Option<&str>, w: &mut Window, cx: &mut Cx) -> Self {
        let placeholder = if name.is_some() {
            "••••••••".to_string()
        } else {
            tr("variableValue")
        };
        Self {
            saved: name.is_some(),
            touched: false,
            key: field(name.unwrap_or(""), &tr("variableName"), false, w, cx),
            value: field("", &placeholder, true, w, cx),
        }
    }
}
impl Launch {
    pub(super) fn dirty(&self, launch: &Value, cx: &App) -> bool {
        self.local.as_ref().is_some_and(|(name, cmd)| {
            !name.read(cx).value().is_empty() || !cmd.read(cx).value().is_empty()
        }) || self.args.read(cx).value().as_ref() != launch.s("arguments")
            || self.vars.len() != launch["environment"].items().len()
            || self.vars.iter().any(|v| !v.saved || v.touched)
    }
    fn body(&self, launch: &Value, cx: &App) -> Option<Value> {
        let mut env = serde_json::Map::new();
        for row in &self.vars {
            let key = row.key.read(cx).value().to_string();
            if key.is_empty()
                || !key.bytes().enumerate().all(|(i, c)| {
                    c == b'_' || c.is_ascii_alphabetic() || (i > 0 && c.is_ascii_digit())
                })
                || env.contains_key(&key)
            {
                return None;
            }
            // A stored value is never returned by Core. Null preserves it on edit.
            let value = if row.saved && !row.touched {
                Value::Null
            } else {
                json!(row.value.read(cx).value().as_ref())
            };
            env.insert(key, value);
        }
        let mut payload =
            json!({"arguments":self.args.read(cx).value().as_ref(),"environment":env});
        if let Some((name, cmd)) = &self.local {
            payload["name"] = json!(name.read(cx).value().trim());
            payload["command"] = json!(cmd.read(cx).value().trim());
            payload["source"] = json!("local")
        } else {
            payload["permission_mode"] = launch["permission_mode"].clone()
        }
        Some(payload)
    }
}
impl Cala {
    pub(crate) fn installed_agent(&self, id: &str) -> &Value {
        self.data("installed")["agents"]
            .items()
            .iter()
            .find(|a| a.s("id") == id)
            .unwrap_or(&Value::Null)
    }
    fn finish_launch(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        self.preferences.agents.launch.remove(id);
        if id.is_empty()
            && let Some(handle) = self.preferences.agents.local_trigger.get()
        {
            handle.focus(w, cx);
        } else {
            self.focus.focus(w, cx);
        }
    }
    pub(super) fn toggle_launch(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        if let Some(edit) = self.preferences.agents.launch.get_mut(id) {
            if !id.is_empty() {
                edit.expanded = !edit.expanded;
                return;
            }
            edit.local
                .as_ref()
                .unwrap()
                .0
                .update(cx, |s, cx| s.focus(w, cx));
            return;
        }
        let launch = &self.installed_agent(id)["launch"];
        let vars = launch["environment"]
            .items()
            .iter()
            .map(|v| Variable::new(v.as_str(), w, cx))
            .collect();
        let args = field(launch.s("arguments"), "", false, w, cx);
        let local = id.is_empty().then(|| {
            let name = field("", "", false, w, cx);
            name.update(cx, |s, cx| s.focus(w, cx));
            (name, field("", "", false, w, cx))
        });
        self.preferences.agents.launch.insert(
            id.into(),
            Launch {
                args,
                vars,
                add: cx.focus_handle().tab_stop(true),
                local,
                expanded: true,
                error: String::new(),
            },
        );
        self.error.clear()
    }
    fn save_launch(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let Some(edit) = self.preferences.agents.launch.get(id) else {
            return;
        };
        let body = edit.body(&self.installed_agent(id)["launch"], cx);
        let edit = self.preferences.agents.launch.get_mut(id).unwrap();
        edit.error.clear();
        let Some(body) = body else {
            edit.error = tr("invalidEnvironment");
            cx.notify();
            return;
        };
        if id.is_empty() && (body.s("name").is_empty() || body.s("command").is_empty()) {
            return;
        }
        let (method, path) = if id.is_empty() {
            ("POST", "agents/registrations".into())
        } else {
            ("PUT", format!("agents/{}/launch", enc(id)))
        };
        let id = id.to_owned();
        self.mutate_result(
            method,
            self.setting_path(&path),
            body,
            w,
            cx,
            move |a, result, w, cx| match result {
                Ok(_) => {
                    a.finish_launch(&id, w, cx);
                    a.refresh_agent_settings(w, cx)
                }
                Err(error) => {
                    if let Some(edit) = a.preferences.agents.launch.get_mut(&id) {
                        let msg = error.to_string();
                        edit.error = if msg.contains("Launch arguments conflict") {
                            tr("managedArguments")
                        } else if msg.contains("Invalid launch arguments") {
                            tr("invalidArguments")
                        } else {
                            msg
                        };
                    }
                }
            },
        )
    }
    pub(super) fn launch_fields(&self, id: &str, narrow: bool, cx: &Cx) -> Div {
        let c = self.colors;
        let input = |state: &Entity<InputState>| {
            let input = Input::new(state)
                .disabled(self.busy)
                .min_w_0()
                .font_family(MONO)
                .rounded(px(9.));
            if narrow {
                input
                    .w_full()
                    .flex_none()
                    .min_h(px(44.))
                    .text_size(ty::LARGE.size())
            } else {
                input.flex_1().min_h(px(36.))
            }
        };
        let edit = &self.preferences.agents.launch[id];
        let agent = self.installed_agent(id);
        let dirty = edit.dirty(&agent["launch"], cx);
        let mut body = col()
            .flex_none()
            .px(px(if narrow && !id.is_empty() { 10. } else { 20. }));
        let mut disabled = self.busy;
        let local = edit.local.is_some();
        if let Some((name, cmd)) = &edit.local {
            disabled |=
                name.read(cx).value().trim().is_empty() || cmd.read(cx).value().trim().is_empty();
            body = body
                .child(
                    line("agentName", narrow, c)
                        .pt(px(8.))
                        .border_t_0()
                        .child(input(name).aria_label(tr("agentName"))),
                )
                .child(
                    line("agentCommand", narrow, c)
                        .child(input(cmd).aria_label(tr("agentCommand"))),
                )
        }
        if edit.expanded && (local || agent["launch"].is_object()) {
            body = body.child(
                line("launchArguments", narrow, c)
                    .child(input(&edit.args).aria_label(tr("launchArguments"))),
            );
            let mut rows = col().gap(px(8.)).when(!narrow, |v| v.flex_1());
            for (i, v) in edit.vars.iter().enumerate() {
                let key = id.to_owned();
                let name = v.key.read(cx).value();
                let label = if name.is_empty() {
                    (i + 1).to_string()
                } else {
                    name.to_string()
                };
                let stored = v.saved && !v.touched;
                let value = v.value.clone();
                let masked = value.read(cx).presentation().is_masked();
                let value_field = input(&v.value)
                    .aria_label(format!("{} {label}", tr("variableValue")))
                    .when(!narrow, |v| v.flex_grow(1.15))
                    .when(!stored, |input| {
                        input.suffix(
                            tool(
                                ("show-value", i),
                                if masked { "eye" } else { "eye-off" },
                                c,
                                cx,
                                move |_, w, cx| {
                                    value.update(cx, |s, cx| s.toggle_masked(w, cx));
                                },
                            )
                            .mr(px(-8.))
                            .aria_label(tr(if masked {
                                "revealVariable"
                            } else {
                                "concealVariable"
                            }))
                            .when(self.busy, |v| v.tab_stop(false)),
                        )
                    });
                let entries = if narrow { col() } else { row() };
                let entries = entries
                    .flex_1()
                    .gap(px(8.))
                    .child(
                        input(&v.key)
                            .aria_label(format!("{} {}", tr("variableName"), i + 1))
                            .readonly(stored),
                    )
                    .child(value_field);
                rows = rows.child(
                    row().gap(px(8.)).flex_none().child(entries).child(
                        tool(
                            ("remove-variable", i),
                            "circle-minus",
                            c,
                            cx,
                            move |a, w, cx| {
                                if !a.busy
                                    && let Some(edit) = a.preferences.agents.launch.get_mut(&key)
                                {
                                    edit.vars.remove(i);
                                    edit.error.clear();
                                    edit.add.focus(w, cx);
                                }
                            },
                        )
                        .size(px(36.))
                        .when(narrow, |v| v.w(px(40.)))
                        .tool_label(tr("remove"))
                        .aria_label(format!("{} {label}", tr("remove")))
                        .when(self.busy, |v| v.tab_stop(false).opacity(0.5)),
                    ),
                )
            }
            let key = id.to_owned();
            rows = rows.child(
                action("add-variable", cx, move |a, w, cx| {
                    if !a.busy
                        && let Some(edit) = a.preferences.agents.launch.get_mut(&key)
                    {
                        edit.error.clear();
                        let v = Variable::new(None, w, cx);
                        v.key.update(cx, |s, cx| s.focus(w, cx));
                        edit.vars.push(v)
                    }
                })
                .track_focus(&edit.add)
                .aria_label(tr("addVariable"))
                .when(self.busy, |v| v.tab_stop(false).opacity(0.5))
                .gap(px(4.))
                .rounded(px(8.))
                .h(px(36.))
                .hover(move |v| v.bg(c.selected))
                .child(icon("plus", 15., c.accent))
                .child(label(tr("addVariable"), ty::FIELD_LABEL, c.accent)),
            );
            body = body.child(line("environmentVariables", narrow, c).child(rows));
        }
        if dirty || local || edit.expanded && agent.yes("custom") {
            let key = id.to_owned();
            let cancel = key.clone();
            let save = key.clone();
            body = body.child(
                row()
                    .gap(px(8.))
                    .pb(px(12.))
                    .when(agent.yes("custom") && edit.expanded, |v| {
                        v.child(self.remove_registration(&key, cx))
                    })
                    .child(spacer())
                    .when(local || dirty, |v| {
                        v.child(
                            button(
                                "cancel-agent",
                                tr("cancelEdit"),
                                false,
                                c,
                                cx,
                                move |a, w, cx| {
                                    a.finish_launch(&cancel, w, cx);
                                    a.error.clear();
                                },
                            )
                            .typography(ty::CONTROL_ACTION)
                            .bg(transparent_black())
                            .px(px(10.))
                            .border_color(transparent_black()),
                        )
                    })
                    .when(local || dirty, |v| {
                        v.child(
                            button(
                                "save-agent",
                                tr(if local { "checkAndAdd" } else { "save" }),
                                true,
                                c,
                                cx,
                                move |a, w, cx| {
                                    if !disabled {
                                        a.save_launch(&save, w, cx)
                                    }
                                },
                            )
                            .typography(ty::CONTROL_ACTION)
                            .min_w(px(78.))
                            .px(px(10.))
                            .when(disabled, |v| v.tab_stop(false).opacity(0.45)),
                        )
                    }),
            );
        }
        body.when(!edit.error.is_empty(), |body| {
            body.child(
                div()
                    .id("launch-error")
                    .role(gpui::Role::Alert)
                    .w_full()
                    .flex_none()
                    .pt(px(12.))
                    .pb(px(28.))
                    .text_color(c.red)
                    .typography(ty::FIELD)
                    .child(edit.error.clone()),
            )
        })
    }
}
