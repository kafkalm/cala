use super::*;

#[derive(Default)]
pub(super) struct Agents {
    pub(super) launch: HashMap<String, launch::Launch>,
    paths: HashMap<String, Entity<InputState>>,
    logs: HashSet<String>,
    pub(super) open: bool,
    pub(super) scroll: ScrollHandle,
    reveal: bool,
    pub(super) local_trigger: std::cell::OnceCell<FocusHandle>,
    pending: Option<String>,
    failed: Option<(String, String)>,
    subscription: bool,
    section: Option<std::rc::Rc<std::cell::Cell<bool>>>,
}
impl Cala {
    pub(crate) fn manage_subscriptions(&mut self, w: &mut Window, cx: &mut Cx) {
        let host = owner(&self.prefs.project);
        self.go(Page::Settings(4), w, cx);
        if !host.is_empty() {
            self.switch_host(&host, w, cx)
        }
        self.preferences.agents.subscription = true;
    }
    pub(super) fn select_subscriptions(&mut self, ids: &[String]) {
        if self.page == Page::Settings(4) && self.preferences.agents.subscription {
            let state = &mut self.preferences.agents;
            state.subscription = false;
            state.section = Some(std::rc::Rc::new(std::cell::Cell::new(true)));
            self.expanded
                .extend(ids.iter().map(|id| format!("subscription:false:{id}")));
        }
    }
    pub(super) fn refresh_agent_settings(&mut self, w: &mut Window, cx: &mut Cx) {
        self.load_installed(true, w, cx);
        self.load_providers(w, cx);
        self.load("agents", "agents", w, cx)
    }
    pub(super) fn agent_changed(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.page != Page::Settings(4) || self.preferences.agents.open {
            return;
        }
        self.preferences.agents.open = true;
        if !self.data("registry")["agents"].is_array() {
            self.queries.remove("registry");
            self.load("registry", &self.setting_path("agents/registry"), w, cx)
        }
        cx.notify()
    }
    fn toggle_path(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        if self.preferences.agents.paths.remove(id).is_none() {
            let input = launch::field(
                self.installed_agent(id).s("path"),
                &tr("executablePath"),
                false,
                w,
                cx,
            );
            input.update(cx, |s, cx| s.focus(w, cx));
            self.preferences.agents.paths.insert(id.into(), input);
        }
    }
    fn save_agent_path(&mut self, id: &str, path: &str, w: &mut Window, cx: &mut Cx) {
        let key = id.to_string();
        let url = self.setting_path(&format!("agents/{}/executable", enc(id)));
        self.mutate(
            "PUT",
            url,
            json!({"path":path}),
            w,
            cx,
            move |a, _, w, cx| {
                a.preferences.agents.paths.remove(&key);
                a.refresh_agent_settings(w, cx)
            },
        )
    }
    fn load_install_log(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        self.preferences.agents.logs.insert(id.to_string());
        self.load(
            &format!("install-log-{id}"),
            &self.setting_path(&format!("agents/{}/install/log", enc(id))),
            w,
            cx,
        )
    }
    fn install_registry_agent(&mut self, id: &str, version: &str, w: &mut Window, cx: &mut Cx) {
        if self.busy || self.preferences.agents.pending.is_some() {
            return;
        }
        self.preferences.agents.pending = Some(id.into());
        self.preferences.agents.failed = None;
        self.mutate_result(
            "POST",
            self.setting_path("agents/registrations"),
            json!({"source":"registry","id":id,"version":version}),
            w,
            cx,
            |a, result, w, cx| {
                let Some(id) = a.preferences.agents.pending.take() else {
                    return;
                };
                match result {
                    Ok(_) => a.refresh_agent_settings(w, cx),
                    Err(error) => a.preferences.agents.failed = Some((id, error.to_string())),
                }
            },
        );
    }
    pub(super) fn remove_registration(&self, id: &str, cx: &Cx) -> Stateful<Div> {
        let name = self.installed_agent(id).s("name");
        let key = id.to_owned();
        tool("remove-agent", "trash", self.colors, cx, move |a, w, cx| {
            a.show(Panel::RemoveAgent(key.clone()), w, cx)
        })
        .tool_label(format!("{} {name}", tr("remove")))
    }
    fn install_entry(&self, agent: &Value, registry: bool, width: f32, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let id = agent.s("id");
        let name = if id == "dsh" {
            "DSH"
        } else {
            first(agent.s("name"), agent_name(id))
        }
        .to_string();
        let mut view = col()
            .id(format!("installer-{registry}-{id}"))
            .flex_none()
            .px(px(12.));
        let key = id.to_owned();
        let narrow = width <= 720.;
        let expanded = self.preferences.agents.paths.contains_key(id);
        let brand = row()
            .min_w_0()
            .min_h(px(28.))
            .gap(px(10.))
            .child(agent_mark(if registry { "acp" } else { id }, 24., c))
            .child(label(name.clone(), ty::FIELD_TITLE, c.text));
        let custom = agent.yes("custom");
        let mut entry = if custom || registry {
            brand.id("name")
        } else {
            let key = key.clone();
            action("details", cx, move |a, w, cx| a.toggle_path(&key, w, cx))
                .aria_label(name.clone())
                .aria_expanded(expanded)
                .rounded(px(8.))
                .hover(move |v| v.bg(c.selected))
                .child(brand.w_full())
        };
        // The first two desktop grid tracks span 146 + 12 + (98 + 4 + 32).
        if !narrow {
            entry = entry.w(px(292.)).flex_none()
        }
        let mut line = row().min_h(px(52.)).gap(px(12.));
        if !registry && software::grouped(agent) {
            let group = self.component_group(agent, false, cx);
            line = if narrow {
                col().py(px(10.)).child(entry).child(group.ml(px(34.)))
            } else {
                line.child(entry).child(group)
            };
        } else {
            let mut actions = row().flex_none().justify_end().gap(px(4.));
            let desc = if registry {
                let version = agent.s("version").to_owned();
                let info = self
                    .software_info(
                        &format!("registry-{id}"),
                        agent.s("description").to_string(),
                        first(agent.s("package"), agent.s("repository")).to_owned(),
                        cx,
                    )
                    .heading(name.clone());
                let pending = self.preferences.agents.pending.as_deref();
                if pending == Some(id) {
                    actions = actions.child(
                        row()
                            .gap(px(5.))
                            .min_w(px(76.))
                            .justify_center()
                            .child(icon("loader-circle", 15., c.sub))
                            .child(label(tr("installing"), ty::BODY, c.sub)),
                    );
                } else {
                    let version = version.clone();
                    actions = actions.child(
                        button("register", tr("install"), false, c, cx, move |a, w, cx| {
                            a.install_registry_agent(&key, &version, w, cx)
                        })
                        .typography(ty::CONTROL_ACTION)
                        .min_w(px(76.))
                        .when(pending.is_some(), |v| {
                            v.tab_stop(false).cursor_default().opacity(0.45)
                        }),
                    );
                }
                actions = actions.child(info);
                version
            } else if custom {
                actions = actions.child(self.remove_registration(id, cx));
                tr("notInstalled")
            } else {
                if agent["operation"].is_object() {
                    actions = actions.child(button(
                        "view-log",
                        tr("viewLog"),
                        false,
                        c,
                        cx,
                        move |a, w, cx| a.load_install_log(&key, w, cx),
                    ));
                }
                actions = actions.child(self.version_action(id, agent, false, cx));
                if !agent.s("error").is_empty() {
                    tr("detectionFailed")
                } else if agent["operation"].s("status") == "failed" {
                    tr("installationFailed")
                } else if !agent.s("requirement").is_empty() {
                    tr("requires") + agent.s("requirement")
                } else if id == "pi" && agent.s("path").is_empty() {
                    if agent.s("version").is_empty() {
                        tr("installPiAndAdapter")
                    } else {
                        format!("Pi {} · {}", agent.s("version"), tr("installPiAdapter"))
                    }
                } else {
                    tr("notInstalled")
                }
            };
            let desc = label(desc, ty::CAPTION, c.sub);
            line = if narrow {
                line.py(px(10.))
                    .child(
                        col()
                            .min_w_0()
                            .flex_1()
                            .child(entry)
                            .child(desc.ml(px(34.))),
                    )
                    .child(actions)
            } else {
                line.child(entry).child(desc.flex_1()).child(actions)
            };
        }
        view = view.child(line);
        if registry {
            if let Some((failed, message)) = &self.preferences.agents.failed
                && failed == id
            {
                view = view.child(
                    div()
                        .id("registry-error")
                        .role(gpui::Role::Alert)
                        .pb(px(12.))
                        .child(label(message.clone(), ty::BODY, c.red)),
                );
            }
            return view;
        }
        if custom {
            return view;
        }
        view = view.children(self.software_error(id, agent));
        if let Some(path) = self.preferences.agents.paths.get(id) {
            let key = id.to_owned();
            let reset = key.clone();
            let field = path.clone();
            let empty = path.read(cx).value().trim().is_empty();
            view = view.child(
                row()
                    .id("agent-path")
                    .role(gpui::Role::Group)
                    .aria_label(tr("setExecutablePath"))
                    .gap(px(10.))
                    .pb(px(12.))
                    .child(label(tr("executablePath"), ty::BODY, c.sub))
                    .child(Input::new(path).flex_1().h(px(34.)))
                    .child(
                        button("executable", tr("detect"), false, c, cx, move |a, w, cx| {
                            let value = field.read(cx).value();
                            if !value.trim().is_empty() {
                                a.save_agent_path(&key, value.trim(), w, cx)
                            }
                        })
                        .when(empty, |v| v.opacity(0.5).cursor_default()),
                    )
                    .child(button(
                        "detect",
                        tr("useDetectedPath"),
                        false,
                        c,
                        cx,
                        move |a, w, cx| a.save_agent_path(&reset, "", w, cx),
                    )),
            );
        }
        if self.preferences.agents.logs.contains(id) {
            let data = self.data(&format!("install-log-{id}"));
            let refresh = id.to_owned();
            let close = id.to_owned();
            view = view
                .child(
                    row()
                        .gap(px(6.))
                        .child(label(name, ty::ACTION, c.text))
                        .child(spacer())
                        .child(
                            tool("reload", "refresh-cw", c, cx, move |a, w, cx| {
                                a.load_install_log(&refresh, w, cx)
                            })
                            .tool_label(tr("detectAgain")),
                        )
                        .child(
                            tool("close", "x", c, cx, move |a, _, _| {
                                a.preferences.agents.logs.remove(&close);
                            })
                            .tool_label(tr("collapsePanel")),
                        ),
                )
                .child(
                    div()
                        .id("log")
                        .max_h(px(200.))
                        .overflow_y_scroll()
                        .text_size(ty::CONTROL.size())
                        .font_family(MONO)
                        .p(px(12.))
                        .bg(c.weak)
                        .child(
                            gpui_base::SelectableText::new(
                                "install-output",
                                first(data.s("log"), data.s("error")).to_owned(),
                            )
                            .in_paint_order(),
                        ),
                )
        }
        view
    }
    fn available_agents(&self, width: f32, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let state = &self.preferences.agents;
        let expanded = state.open;
        let Some(input) = &self.preferences.field else {
            return col();
        };
        let term = input.read(cx).value().trim().to_lowercase();
        let compact = width <= 570.;
        let registry = self.data("registry");
        let agents = self.data("installed")["agents"].items();
        let available = agents
            .iter()
            .filter(|a| !a.yes("installed"))
            .map(|a| (a, false))
            .chain(
                registry["agents"]
                    .items()
                    .iter()
                    .filter(|entry| {
                        !agents
                            .iter()
                            .any(|a| a.s("id").strip_prefix("acp-") == Some(entry.s("id")))
                    })
                    .map(|a| (a, true)),
            );
        let disclosure = action("available", cx, move |a, w, cx| {
            if expanded {
                a.preferences.agents.open = false;
            } else {
                a.agent_changed(w, cx)
            }
        })
        .h(px(32.))
        .gap(px(8.))
        .px(px(4.))
        .rounded(px(7.))
        .aria_expanded(expanded)
        .aria_label(tr("availableToInstall"))
        .hover(move |s| s.bg(c.selected))
        .child(icon(
            if expanded {
                "chevron-down"
            } else {
                "chevron-right"
            },
            15.,
            c.text,
        ))
        .child(label(tr("availableToInstall"), ty::FIELD_BOLD, c.text))
        .when(registry["agents"].is_array(), |v| {
            v.child(
                label(
                    available.clone().count().to_string(),
                    ty::INLINE_META,
                    c.text,
                )
                .px(px(6.))
                .py(px(2.))
                .rounded(px(8.))
                .bg(c.selected),
            )
        });
        // The label, including the magnifier and padding, focuses the field.
        // A first click can arrive before the window becomes key.
        let field = input.clone();
        let search = row()
            .cursor_text()
            .capture_any_mouse_down(cx.listener(move |a, e: &MouseDownEvent, w, cx| {
                if e.button == MouseButton::Left {
                    field.update(cx, |s, cx| s.focus(w, cx));
                    a.agent_changed(w, cx);
                }
            }))
            .bg(c.card)
            .border_1()
            .border_color(if input.focus_handle(cx).is_focused(w) {
                c.accent
            } else {
                c.seam
            })
            .rounded(px(9.))
            .w(px(200.))
            .min_w(px(90.))
            .gap(px(8.))
            .h(px(32.))
            .px(px(10.))
            .child(icon("search", 15., c.sub))
            .child(
                Input::new(input)
                    .aria_label(tr("searchAgents"))
                    .appearance(false)
                    .bordered(false)
                    .text_size(ty::LARGE.size())
                    .p_0()
                    .flex_1(),
            );
        let local = button("local", tr("addLocalAgent"), false, c, cx, |a, w, cx| {
            a.toggle_launch("", w, cx);
            a.preferences.agents.reveal = true;
        })
        .typography(ty::CONTROL_ACTION)
        .track_focus(
            state
                .local_trigger
                .get_or_init(|| cx.focus_handle().tab_stop(true)),
        )
        .aria_expanded(state.launch.contains_key(""))
        .when(state.launch.contains_key(""), |v| v.bg(c.selected))
        .flex_row_reverse()
        .gap(px(6.))
        .px(px(10.))
        .child(icon("plus", 15., c.text));
        let tools = row().h(px(32.)).child(disclosure).child(spacer());
        let header = if compact {
            col()
                .px(px(10.))
                .py(px(8.))
                .gap(px(8.))
                .child(tools.child(local))
                .child(search.w_full())
        } else {
            tools
                .px(px(16.))
                .h(px(52.))
                .child(search.mr(px(12.)))
                .child(local)
        };
        let mut list = box_view(c)
            .border_color(c.seam)
            .rounded(px(14.))
            .child(header);
        if state.launch.contains_key("") {
            let mut local = col()
                .relative()
                .bg(c.weak)
                .when(expanded, |v| v.border_b_1().border_color(c.seam))
                .rounded(px(10.))
                .child(self.launch_fields("", width <= 580., cx));
            if state.reveal {
                let handle = state.scroll.clone();
                let entity = cx.weak_entity();
                local = local.child(
                    canvas(
                        move |bounds, w, cx| {
                            let bottom = handle.bounds().bottom();
                            // The last row has no divider. When the available list
                            // follows it, scroll the form's outside border into view.
                            let divider = px(if expanded { 1. } else { 0. });
                            let shift = (bounds.bottom() + divider - bottom).max(px(0.));
                            w.defer(cx, move |w, cx| {
                                w.refresh();
                                let _ = entity.update(cx, |a, cx| {
                                    if !a.preferences.agents.reveal {
                                        return;
                                    }
                                    a.preferences.agents.reveal = false;
                                    if shift > px(0.) {
                                        handle.set_offset(handle.offset() - point(px(0.), shift));
                                        cx.notify()
                                    }
                                });
                            });
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
            }
            list = list.child(local)
        }
        if !expanded {
            return list;
        }
        let mut count = 0;
        for (agent, remote) in available {
            let id = agent.s("id");
            let name = first(agent.s("name"), agent_name(id));
            if !term.is_empty() && ![id, name].iter().any(|s| s.to_lowercase().contains(&term)) {
                continue;
            }
            count += 1;
            list = list.child(self.install_entry(agent, remote, width, cx))
        }
        if !registry.s("error").is_empty() {
            list = list.child(
                row()
                    .gap(px(10.))
                    .p(px(12.))
                    .child(label(registry.s("error").to_string(), ty::CONTROL, c.red).flex_1())
                    .child(button("retry", tr("retry"), false, c, cx, |a, w, cx| {
                        a.load("registry", &a.setting_path("agents/registry"), w, cx)
                    })),
            )
        } else if registry.is_null() || count == 0 {
            list = list.child(
                label(
                    tr(if count == 0 && !registry.is_null() {
                        "noResults"
                    } else {
                        "loading"
                    }),
                    ty::BODY,
                    c.sub,
                )
                .p(px(14.)),
            )
        }
        list
    }
}

impl Cala {
    fn installed_version_view(&self, agent: &Value, cx: &Cx) -> Div {
        let c = self.colors;
        let id = agent.s("id");
        let version = self.data(&format!("version-{id}"));
        let components = version["components"].items();
        if software::grouped(agent) {
            return self.component_group(agent, false, cx);
        }
        let has_update = components.iter().any(|v| v.yes("available"));
        let mut info = row().h(px(22.)).gap(px(8.));
        let component = components.first().unwrap_or(&Value::Null);
        let mut title = first(
            component.s("current"),
            first(agent.s("version"), &tr("versionsInstallation")),
        )
        .to_owned();
        if has_update && !component.s("latest").is_empty() {
            title.push_str(&format!(" → {}", component.s("latest")))
        }
        info = info.child(label(title, ty::VERSION, c.sub));
        if self.preferences.software.running.contains(id)
            || agent["operation"].s("status") == "running"
        {
            info = info.child(label(tr("updating"), ty::VERSION, c.sub))
        } else if version.is_null() {
            info = info.child(label(tr("checking"), ty::VERSION, c.sub))
        } else if software::version_failed(version) {
            let key = id.to_owned();
            info = info.child(
                action("retry-version", cx, move |a, w, cx| {
                    a.check_version(&key, true, w, cx)
                })
                .aria_label(format!(
                    "{} · {}",
                    tr("retryCheck"),
                    first(agent.s("name"), agent_name(id))
                ))
                .px(px(8.))
                .h_full()
                .rounded(px(5.))
                .hover(move |v| v.bg(c.selected))
                .child(label(tr("retryCheck"), ty::VERSION_ACTION, c.accent)),
            );
        } else if has_update && agent.s("update_command").is_empty() {
            info = info.child(label(tr("systemManaged"), ty::VERSION, c.sub))
        } else if has_update {
            let id = id.to_owned();
            info = info.child(
                action("update", cx, move |a, w, cx| {
                    a.install_package(&id, true, None, w, cx)
                })
                .px(px(8.))
                .h_full()
                .rounded(px(5.))
                .hover(move |v| v.bg(c.selected))
                .child(label(tr("update"), ty::VERSION_ACTION, c.accent)),
            )
        }
        info
    }
    fn installed_entry(&self, agent: &Value, width: f32, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let id = agent.s("id");
        let name = if id == "claude" {
            "Claude Code"
        } else {
            first(agent.s("name"), agent_name(id))
        }
        .to_owned();
        let key = id.to_owned();
        let edit = self.preferences.agents.launch.get(id);
        let expanded = edit.is_some_and(|e| e.expanded);
        let compact = width <= 585.;
        let (model, route) = self.default_controls(id, &name, cx);
        let more = tool("more", "ellipsis", c, cx, move |a, w, cx| {
            a.toggle_launch(&key, w, cx)
        })
        .tool_label(tr("advanced"))
        .aria_label(format!("{name} · {}", tr("advanced")))
        .aria_expanded(expanded)
        .size(px(28.))
        .when(expanded, |v| v.bg(c.selected));
        let brand = row()
            .gap(px(if compact { 8. } else { 16. }))
            .child(agent_mark(id, 26., c))
            .child(
                col()
                    .flex_1()
                    .gap(px(2.))
                    .child(label(name, ty::ROW_TITLE, c.text))
                    .child(self.installed_version_view(agent, cx)),
            );
        let header = if compact {
            let brand_width = ((width - 22. - 36.) / 2.).max(115.);
            col()
                .gap(px(4.))
                .px(px(10.))
                .child(
                    row()
                        .gap(px(4.))
                        .child(brand.w(px(brand_width)).flex_none())
                        .child(model)
                        .child(more),
                )
                .children(route.map(|v| v.ml(px(brand_width + 4.))))
        } else {
            row()
                .gap(px(12.))
                .px(px(20.))
                .child(brand.flex_1().min_w(px(162.)))
                .child(row().flex_1().flex_grow(1.18).min_w_0().child(model))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .flex_grow(0.82)
                        .min_w(px(128.))
                        .children(route),
                )
                .child(more)
        };
        let mut card = col()
            .id(format!("agent-{id}"))
            .flex_none()
            .when(expanded, |v| v.bg(c.weak).rounded(px(10.)))
            .child(header.pt(px(8.)).pb(px(if expanded { 10. } else { 8. })));
        if edit.is_some() {
            card = card.child(self.launch_fields(id, width <= 580., cx))
        }
        card.children(self.software_error(id, agent))
    }
    pub(super) fn agents_view(&self, w: &mut Window, cx: &mut Cx) -> Div {
        let c = self.colors;
        let data = self.data("installed");
        let width = self.settings_content_width(w, cx);
        let mut installed = box_view(c).border_color(c.seam).rounded(px(14.));
        let mut found = false;
        for agent in data["agents"].items().iter().filter(|a| a.yes("installed")) {
            if found {
                installed = installed.child(separator(c).bg(c.seam))
            }
            installed = installed.child(self.installed_entry(agent, width, cx));
            found = true;
        }
        if !data.s("error").is_empty() && !self.preferences.software.loading {
            installed = installed.child(
                label(data.s("error").to_string(), ty::BODY, c.red)
                    .whitespace_normal()
                    .p(px(20.)),
            );
        } else if !found {
            installed = installed.child(
                label(
                    tr(if self.preferences.software.loading {
                        "detecting"
                    } else {
                        "noInstalledAgentsDetected"
                    }),
                    ty::BODY,
                    c.sub,
                )
                .p(px(20.)),
            )
        }
        let top = row()
            .h(px(30.))
            .px(px(4.))
            .child(label(tr("installed"), ty::SECTION, c.text))
            .child(spacer())
            .child(
                action("detect", cx, |a, w, cx| a.refresh_agent_settings(w, cx))
                    .gap(px(7.))
                    .h_full()
                    .child(icon("refresh-cw", 14., c.sub))
                    .child(label(
                        tr(if self.preferences.software.loading {
                            "detecting"
                        } else {
                            "detectAgain"
                        }),
                        ty::FIELD_ACTION,
                        c.sub,
                    )),
            );
        col()
            .flex_none()
            .child(top)
            .child(installed.mt(px(10.)))
            .child(self.available_agents(width, w, cx).mt(px(12.)))
            .child(
                col()
                    .flex_none()
                    .pt(px(20.))
                    .when_some(self.preferences.agents.section.clone(), |v, reveal| {
                        let scroll = self.preferences.agents.scroll.clone();
                        // 100cqh in #model-sources excludes the settings scrollport's
                        // 28px and 44px padding. This box includes the 20px gap.
                        let content = w.viewport_size().height - px(90. + 28. + 44.);
                        v.min_h(content + px(20.))
                            .relative()
                            .when(reveal.get(), |v| {
                                v.child(
                                    canvas(
                                        move |bounds, w, cx| {
                                            if reveal.replace(false) {
                                                let viewport = scroll.bounds();
                                                let y = scroll.offset().y + viewport.top()
                                                    - bounds.top()
                                                    + px(24. - 20.);
                                                scroll.set_offset(point(px(0.), y.min(px(0.))));
                                                w.defer(cx, |w, _| w.refresh());
                                            }
                                        },
                                        |_, _, _, _| {},
                                    )
                                    .absolute()
                                    .inset_0(),
                                )
                            })
                    })
                    .child(row().h(px(22.)).mb(px(10.)).px(px(4.)).child(label(
                        tr("subscription"),
                        ty::SECTION,
                        c.text,
                    )))
                    .child(self.account_list(false, self.settings_content_width(w, cx), w, cx)),
            )
    }
}
