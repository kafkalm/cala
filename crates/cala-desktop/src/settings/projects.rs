use super::*;
mod channels;
mod groups;
use channels::Bots;
use groups::Groups;
pub(super) use groups::{checkmark, group_avatar};

pub(super) fn route_path(key: &str) -> String {
    let (host, id) = key.split_once('/').unwrap_or(("", key));
    routed(
        host,
        &format!("connectors/feishu/route?account={}", enc(id)),
    )
}
pub(super) fn route_ids(route: &Value) -> Vec<String> {
    if !route["project_ids"].is_array() && !route.s("project").is_empty() {
        return vec![route.s("project").to_owned()];
    }
    route["project_ids"]
        .items()
        .iter()
        .filter_map(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect()
}

use space::{SERVICES, account_caption, icon_control};

#[derive(Default)]
pub(super) struct Project {
    pub id: String,
    pub lead: Value,
    bots: Bots,
    groups: Groups,
    channels: HashMap<&'static str, Destination>,
    failures: String,
    saving: bool,
}
struct Destination {
    saved: [String; 2],
    account: String,
    target: Entity<InputState>,
}
impl Destination {
    fn changed(&self, cx: &App) -> bool {
        self.account != self.saved[0] || self.value(cx) != self.saved[1]
    }
    fn value(&self, cx: &App) -> String {
        if self.account.is_empty() {
            String::new()
        } else {
            self.target.read(cx).value().trim().to_owned()
        }
    }
}
fn parameter(v: &Value, key: &str) -> Value {
    if v.s(key).is_empty() {
        Value::Null
    } else {
        v[key].clone()
    }
}
fn wrap_project(value: &Value) -> Value {
    let mut v = json!({});
    for k in [
        "agent",
        "provider_id",
        "model",
        "reasoning_effort",
        "service_tier",
    ] {
        v[format!("default_{k}")] = parameter(value, k)
    }
    v
}
pub(super) fn heading_line(key: &str, c: Colors) -> Div {
    label(tr(key), ty::TITLE, c.text).flex_none()
}
pub(super) fn search_box(input: &Entity<InputState>, name: &str, c: Colors) -> Div {
    row()
        .flex_none()
        .h(px(38.))
        .border_1()
        .border_color(c.seam)
        .pl(px(12.))
        .rounded(px(9.))
        .bg(c.card)
        .child(icon("search", 16., c.sub))
        .child(
            div().flex_1().child(
                Input::new(input)
                    .aria_label(tr(name))
                    .appearance(false)
                    .bordered(false)
                    .text_size(ty::BODY.size())
                    .cleanable(true),
            ),
        )
}
pub(super) fn crumb(name: String, next: String, c: Colors, cx: &Cx) -> Stateful<Div> {
    action("breadcrumb", cx, Cala::back)
        .h(px(20.))
        .gap(px(10.))
        .flex_none()
        .child(label(name, ty::CAPTION, c.sub))
        .child(icon("chevron-right", 13., c.sub))
        .child(label(next, ty::CAPTION, c.text))
}
impl Cala {
    pub(super) fn project_settings_state(&self, state: &mut Value) {
        if matches!(self.page, Page::Settings(6 | 0)) {
            state["project_details"] = json!(self.preferences.detail == "project");
            state["project_tab"] = json!(self.preferences.tab);
            state["commander"] = json!(!self.data("project-commander").s("agent").is_empty());
            state["channel_picker"] = json!(matches!(self.panel, Some(Panel::Destination(_))));
            state["channels"] = json!(self.preferences.project.channels.len());
            self.extension_state(state)
        }
    }
    pub(crate) fn leave_project_settings(&mut self) {
        if self.preferences.project.id.is_empty() && self.preferences.detail != "cardExtensions" {
            return;
        }
        self.leave_radar();
        self.preferences.project = Project::default();
        self.preferences.extensions = Default::default();
        for k in [
            "project-account",
            "project-channels",
            "project-connections",
            "project-commander",
            "project-extensions",
            "default-extensions",
            "workspace-connections",
        ] {
            self.queries.remove(k);
        }
    }
    pub(crate) fn back_project_settings(&mut self, w: &mut Window, cx: &mut Cx) -> bool {
        match self.preferences.detail.as_str() {
            "project-defaults" => {
                self.preferences.detail = "project".into();
                self.load_project_extensions(w, cx);
            }
            "project" | "cardExtensions" => {
                self.leave_project_settings();
                self.preferences.detail.clear();
                self.preferences.tab = 0;
            }
            _ => return false,
        }
        self.focus.focus(w, cx);
        cx.notify();
        true
    }
    pub(super) fn projects_view(&self, cx: &Cx) -> Div {
        let c = self.colors;
        let mut view = col().gap(px(16.)).flex_none();
        let mut query = String::new();
        if let Some(input) = &self.preferences.field {
            view = view.child(
                search_box(input, "searchProjects", c)
                    .w(px(440.))
                    .max_w_full(),
            );
            query = input.read(cx).value().to_lowercase();
        }
        let mut list = box_view(c);
        let mut n = 0;
        for p in self.board.data["projects"].items() {
            let id = p.s("id").to_string();
            let name = self.project_label(p);
            if !query.is_empty() && !name.to_lowercase().contains(&query) {
                continue;
            }
            let workdir = p.s("workdir").to_owned();
            list = list.child(
                action(id.clone(), cx, move |a, w, cx| {
                    a.open_project_settings(&id, 0, w, cx)
                })
                .h(px(68.))
                .gap(px(10.))
                .flex_none()
                .px(px(16.))
                .when(n > 0, |v| v.border_t_1().border_color(c.seam))
                .hover(move |s| s.bg(c.weak))
                .child(icon("folder-open", 20., c.sub))
                .child(
                    col()
                        .flex_1()
                        .gap(px(6.))
                        .child(label(name, ty::FIELD_TITLE, c.text))
                        .when(!workdir.is_empty(), |v| {
                            v.child(label(workdir, ty::CAPTION, c.sub))
                        }),
                )
                .child(icon("chevron-right", 16., c.sub)),
            );
            n += 1;
        }
        if n == 0 {
            view.child(label(tr("noMatchingProjects"), ty::BODY, c.sub).p(px(20.)))
        } else {
            view.child(list)
        }
    }
    pub(crate) fn open_project_settings(
        &mut self,
        id: &str,
        tab: usize,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if self.busy || id.is_empty() {
            return;
        }
        if self.page != Page::Settings(6) {
            self.go(Page::Settings(6), w, cx)
        } else {
            self.leave_project_settings();
            self.dismiss(w, cx)
        }
        self.preferences.detail = "project".into();
        self.preferences.project.id = id.to_string();
        self.preferences.tab = tab;
        let host = owner(id);
        self.load_agents_for(host.clone(), w, cx);
        if !host.is_empty() {
            self.load("task-agents", &routed(&host, "agents"), w, cx)
        }
        self.project_execution_data(w, cx);
        self.project_channels_data(w, cx);
        self.load_project_extensions(w, cx);
        if tab == 1 {
            self.open_project_radar(id, w, cx)
        }
        cx.notify()
    }
    fn project_execution_data(&mut self, w: &mut Window, cx: &mut Cx) {
        let id = self.preferences.project.id.clone();
        self.load(
            "project-account",
            &resource("projects", &id, "account"),
            w,
            cx,
        );
        self.load(
            "project-commander",
            &resource("projects", &id, "orchestrator"),
            w,
            cx,
        );
    }
    fn project_tab(&mut self, tab: usize, w: &mut Window, cx: &mut Cx) {
        let id = self.preferences.project.id.clone();
        self.preferences.tab = tab;
        if tab == 1 {
            self.open_project_radar(&id, w, cx)
        }
        self.focus.focus(w, cx);
        cx.notify()
    }
    pub(super) fn project_detail(&self, w: &Window, cx: &Cx) -> Div {
        if self.preferences.detail == "project-defaults" {
            return self.default_extensions_view(cx);
        }
        let c = self.colors;
        let id = &self.preferences.project.id;
        let project = self.board.project(id);
        let name = self.project_label(project);
        let symbol = first(
            project.s("icon"),
            if id == self.space().s("inspiration_id") {
                "💡"
            } else {
                "📁"
            },
        )
        .to_owned();
        let top = row()
            .mt(px(19.))
            .gap(px(16.))
            .h(px(44.))
            .flex_none()
            .child(icon_control(
                &symbol.clone(),
                tr("chooseIcon").replace("{name}", &name),
                self.popup.emoji.is_some(),
                c,
                cx,
                move |a, w, cx| {
                    a.open_emoji(symbol.clone(), w, cx, |a, icon, w, cx| {
                        let path = resource("projects", &a.preferences.project.id, "");
                        a.mutate("PATCH", path, json!({"icon":icon}), w, cx, |_, _, _, _| {})
                    })
                },
            ))
            .child(label(name.clone(), ty::PAGE, c.text));
        let mut tabs = row()
            .h(px(40.))
            .flex_none()
            .mt(px(16.))
            .gap(px(12.))
            .border_b_1()
            .border_color(c.line);
        for (i, key) in ["general", "radarLabel", "execution", "channels"]
            .into_iter()
            .enumerate()
        {
            let selected = i == self.preferences.tab;
            tabs = tabs.child(
                action(key, cx, move |a, w, cx| a.project_tab(i, w, cx))
                    .h_full()
                    .justify_center()
                    .px(px(8.))
                    .relative()
                    .aria_label(tr(key))
                    .aria_selected(selected)
                    .rounded(px(6.))
                    .typography(ty::CONTROL)
                    .text_color(if selected { c.text } else { c.sub })
                    .hover(move |s| s.text_color(c.text))
                    .child(tr(key))
                    .when(selected, |v| {
                        v.child(
                            div()
                                .absolute()
                                .bottom(px(-1.))
                                .left_0()
                                .right_0()
                                .h(px(2.))
                                .rounded_full()
                                .bg(c.text),
                        )
                    }),
            )
        }
        let content = match self.preferences.tab {
            1 => self.project_radar(w, cx),
            2 => self.execution_view(project, cx),
            3 => self.channels_view(cx),
            _ => {
                let mut content = col().flex_none().gap(px(21.));
                {
                    let name = tr(if owner(id).is_empty() {
                        "thisMac"
                    } else {
                        "remoteDevice"
                    });
                    let directory =
                        first(project.s("workdir"), &tr("noRepositoryLinked")).to_owned();
                    content = content.child(
                        col()
                            .gap(px(10.))
                            .flex_none()
                            .child(heading_line("repository", c))
                            .child(
                                box_view(c).child(
                                    row()
                                        .id("repo")
                                        .gap(px(20.))
                                        .px(px(16.))
                                        .h(px(52.))
                                        .child(
                                            row()
                                                .gap(px(12.))
                                                .w(px(146.))
                                                .flex_none()
                                                .child(icon("laptop", 21., c.sub))
                                                .child(label(name, ty::ROW, c.text).flex_1()),
                                        )
                                        .child(divider(c).h(px(20.)))
                                        .child(
                                            label(directory.clone(), ty::FIELD, c.sub)
                                                .font_family(MONO)
                                                .flex_1(),
                                        )
                                        .tooltip(move |w, cx| {
                                            gpui_component::tooltip::Tooltip::new(directory.clone())
                                                .build(w, cx)
                                        }),
                                ),
                            ),
                    )
                }
                content.child(self.extension_editor(false, cx))
            }
        };
        col()
            .flex_none()
            .child(crumb(tr("projects"), name, c, cx))
            .child(top)
            .child(tabs)
            .child(Entrance::Project(self.preferences.tab).reveal(content.mt(px(24.)), cx))
    }
    fn enabled_commander(&self) -> Value {
        let lead = self.data("project-commander");
        if !lead.s("agent").is_empty() {
            return lead.clone();
        }
        if !self.preferences.project.lead.is_null() {
            return self.preferences.project.lead.clone();
        }
        let agents = self.data("installed-agents")["agents"].items();
        let installed = || agents.iter().filter(|v| v.yes("installed"));
        let id = installed()
            .find(|r| r.s("id") == "agy")
            .or_else(|| installed().next())
            .map_or("agy", |v| v.s("id"));
        json!({"agent":id})
    }
    fn set_commander(&mut self, choice: Value, w: &mut Window, cx: &mut Cx) {
        let id = self.preferences.project.id.clone();
        let config = if choice.is_null() {
            Value::Null
        } else {
            json!({"agent":choice["agent"],"model":parameter(&choice,"model"),"reasoning_effort":parameter(&choice,"reasoning_effort"),"service_tier":parameter(&choice,"service_tier")})
        };
        self.mutate(
            "PUT",
            resource("projects", &id, "orchestrator"),
            config,
            w,
            cx,
            move |a, config, w, cx| {
                if a.preferences.project.id != id {
                    return;
                }
                if !config.is_null() {
                    a.preferences.project.lead = config.clone()
                }
                a.queries.insert("project-commander".into(), config);
                if a.panel == Some(Panel::Form) && a.form.kind == Kind::EditProject {
                    a.dismiss(w, cx)
                }
            },
        )
    }
    fn edit_project_agent(&mut self, slot: usize, w: &mut Window, cx: &mut Cx) {
        if self.busy {
            return;
        }
        let id = self.preferences.project.id.clone();
        let mut form = forms::Form::default();
        form.kind = Kind::EditProject;
        form.host = owner(&id);
        form.project = id.clone();
        form.target = id.clone();
        form.choices = vec![
            forms::Form::project_choice(self.board.project(&id)),
            self.enabled_commander(),
        ];
        self.form = form;
        self.show(Panel::Form, w, cx);
        self.pick(forms::Pick::Agent(slot), w, cx)
    }
    pub(crate) fn apply_project_agent(&mut self, slot: usize, w: &mut Window, cx: &mut Cx) {
        let choice = &self.form.choices[slot];
        if slot == 1 {
            return self.set_commander(choice.clone(), w, cx);
        }
        let path = resource("projects", &self.preferences.project.id, "");
        self.mutate("PATCH", path, wrap_project(choice), w, cx, |a, _, w, cx| {
            a.dismiss(w, cx)
        })
    }
    fn project_agent_line(&self, slot: usize, key: &str, value: &Value, cx: &Cx) -> Div {
        let c = self.colors;
        let mut name = format!(
            "{} · {}",
            agent_name(value.s("agent")),
            first(
                value.s("model"),
                &tr(if slot == 1 { key } else { "default" })
            )
        );
        for k in ["reasoning_effort", "service_tier"] {
            if !value.s(k).is_empty() {
                name += &format!(
                    " · {}",
                    if k == "service_tier" {
                        speed_label(value.s(k))
                    } else {
                        forms::effort(value.s(k))
                    }
                )
            }
        }
        col()
            .gap(px(10.))
            .flex_none()
            .when(slot == 0, |v| v.child(heading_line(key, c)))
            .child(
                trigger(("project-agent", slot), cx, move |a, w, cx| {
                    a.edit_project_agent(slot, w, cx)
                })
                .h(px(42.))
                .px(px(12.))
                .gap(px(10.))
                .rounded(px(9.))
                .bg(c.card)
                .border_1()
                .aria_label(tr(key))
                .border_color(c.seam)
                .hover(move |s| s.border_color(c.accent))
                .when(
                    self.panel == Some(Panel::Form)
                        && self.form.kind == Kind::EditProject
                        && self.form.picker == Some(forms::Pick::Agent(slot)),
                    |v| v.border_color(c.accent),
                )
                .child(agent_mark(value.s("agent"), 20., c))
                .child(model_label(name, ty::FIELD, c.text).flex_1())
                .child(icon("chevron-down", 15., c.text)),
            )
    }
    fn execution_view(&self, project: &Value, cx: &Cx) -> Div {
        let c = self.colors;
        let choice = forms::Form::project_choice(project);
        let mut body = col()
            .flex_none()
            .gap(px(20.))
            .child(self.project_agent_line(0, "defaultAgent", &choice, cx));
        let provider = choice.s("provider_id");
        if choice.s("agent") == "codex"
            && (matches!(provider, "" | "native-codex") || provider.starts_with("account-"))
        {
            let account = self.data("project-account");
            let switch = account.yes("auto_switch");
            body = body.child(
                row()
                    .h(px(46.))
                    .child(label(tr("codexAccountFallback"), ty::BODY, c.text).flex_1())
                    .child(
                        action("fallback", cx, move |a, w, cx| {
                            let policy = a.data("project-account");
                            if !policy["auto_switch"].is_boolean() {
                                return;
                            }
                            let next = json!({"account":policy["account"],"auto_switch":!switch});
                            a.mutate(
                                "POST",
                                resource("projects", &a.preferences.project.id, "account"),
                                next,
                                w,
                                cx,
                                |a, _, w, cx| a.project_execution_data(w, cx),
                            )
                        })
                        .switch_label(tr("codexAccountFallback"), switch)
                        .child(toggle(switch, c)),
                    ),
            )
        }
        let config = self.data("project-commander");
        let on = !config.s("agent").is_empty();
        let mut commander = col().gap(px(12.)).flex_none().child(
            row()
                .h(px(42.))
                .child(label(tr("commanderRole"), ty::FIELD, c.text).flex_1())
                .child(
                    action("commander", cx, move |a, w, cx| {
                        if a.queries.loaded("project-commander") {
                            a.set_commander(
                                if on {
                                    Value::Null
                                } else {
                                    a.enabled_commander()
                                },
                                w,
                                cx,
                            )
                        }
                    })
                    .switch_label(tr("commanderRole"), on)
                    .child(toggle(on, c)),
                ),
        );
        if on {
            commander = commander.child(self.project_agent_line(1, "commanderAgent", config, cx))
        }
        body = body.child(commander);
        if !config.s("error").is_empty() {
            body = body.child(
                row()
                    .gap(px(6.))
                    .child(label(tr("commanderLoadError"), ty::BODY, c.red))
                    .child(
                        tool(
                            "retry-commander",
                            "refresh-cw",
                            c,
                            cx,
                            Self::project_execution_data,
                        )
                        .tool_label(tr("retry")),
                    ),
            )
        }
        body
    }
}

fn project_destinations(core: &Core, id: &str) -> anyhow::Result<(Value, Vec<Value>)> {
    let host = owner(id);
    let project = enc(&forms::native_id(id));
    if !host.is_empty() {
        let accounts = core.get("connection-catalog")?;
        let bindings = core.get(&format!(
            "connector-channels?host={}&project={project}",
            enc(&host)
        ))?;
        return Ok((accounts, bindings.items().to_vec()));
    }
    let accounts = core.get("workspace/connections")?;
    let mut bindings = core
        .get(&format!("external-channels?project={project}"))?
        .items()
        .to_vec();
    for binding in &mut bindings {
        binding["account"] = json!(format!("{}/{}", binding.s("owner"), binding.s("account")));
    }
    for kind in SERVICES {
        for item in core.get(&format!("connectors/{kind}/bindings"))?["bindings"].items() {
            let mut value = item.clone();
            value["platform"] = json!(kind);
            bindings.push(value);
        }
    }
    Ok((accounts, bindings))
}
impl Cala {
    fn project_channels_data(&mut self, w: &mut Window, cx: &mut Cx) {
        let p = &mut self.preferences.project;
        p.failures.clear();
        let project = p.id.clone();
        self.latest_job(
            "project-channels",
            w,
            cx,
            move |core| project_destinations(&core, &project),
            move |a, res, w, cx| {
                let p = &mut a.preferences.project;
                let (catalog, bindings) = match res {
                    Ok(v) => v,
                    Err(e) => {
                        p.failures = e.to_string();
                        cx.notify();
                        return;
                    }
                };
                a.queries.insert("project-connections".into(), catalog);
                let project = forms::native_id(&p.id);
                p.bots.bindings = bindings
                    .iter()
                    .filter(|b| {
                        b.s("project_id") == project
                            && b.s("platform") == "feishu"
                            && b.s("kind") == "chat"
                            && !b.s("target").is_empty()
                    })
                    .cloned()
                    .collect();
                if !p.channels.contains_key("slack") {
                    let service = "slack";
                    let binding = bindings
                        .iter()
                        .find(|b| {
                            b.s("project_id") == project
                                && b.s("platform") == service
                                && b.s("kind") == "chat"
                        })
                        .unwrap_or(&Value::Null);
                    let target = cx.new(|cx| {
                        InputState::new(w, cx)
                            .placeholder("C…")
                            .default_value(binding.s("target").to_owned())
                    });
                    cx.subscribe_in(&target, w, |a, _, ev: &InputEvent, w, cx| {
                        if matches!(ev, InputEvent::PressEnter { .. }) {
                            a.save_destinations(w, cx)
                        }
                        cx.notify()
                    })
                    .detach();
                    let account = binding.s("account").to_string();
                    p.channels.insert(
                        service,
                        Destination {
                            saved: [account.clone(), binding.s("target").to_owned()],
                            account,
                            target,
                        },
                    );
                }
                a.load_missing_routes(w, cx);
                cx.notify()
            },
        )
    }
    fn channels(&self, service: &str) -> Vec<(&str, String)> {
        let allowed = &self.space()[format!("{service}_connections")];
        self.data("project-connections")[service]
            .items()
            .iter()
            .filter_map(|item| {
                let key = first(item.s("key"), item.s("id"));
                (allowed.is_null() || allowed.items().iter().any(|v| v.as_str() == Some(key)))
                    .then(|| (key, account_caption(item)))
            })
            .collect()
    }
    fn save_destinations(&mut self, w: &mut Window, cx: &mut Cx) {
        let p = &mut self.preferences.project;
        if p.saving {
            return;
        }
        if self.busy {
            return;
        }
        let Some(row) = p.channels.get("slack") else {
            return;
        };
        if !row.changed(cx) {
            return;
        }
        let target = row.value(cx);
        if !row.account.is_empty() && target.is_empty() {
            self.error = tr("enterTheChatOrChannelID");
            return;
        }
        let fields = json!({"host":owner(&p.id),"project":forms::native_id(&p.id),"space":self.prefs.space,
"platform":"slack","account":first(&row.account,&row.saved[0]),"target":target});
        let saved = [row.account.clone(), target];
        let project = p.id.clone();
        p.saving = true;
        self.mutate_result(
            "POST",
            "connector-channels".into(),
            fields,
            w,
            cx,
            move |a, reply, _, _| {
                let p = &mut a.preferences.project;
                if p.id != project {
                    return;
                }
                p.saving = false;
                match reply {
                    Ok(_) => {
                        if let Some(row) = p.channels.get_mut("slack") {
                            row.saved = saved
                        }
                    }
                    Err(e) => a.error = e.to_string(),
                }
            },
        )
    }
    pub(crate) fn channel_picker(&self, service: &'static str, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        if service == "project-bots" {
            return self.project_bot_menu(cx);
        }
        if service.starts_with("bot-") {
            return self.feishu_menu(service, cx);
        }
        let mut list = popup("accounts", f32::from(self.popup.trigger.size.width), c)
            .max_w(px(818.))
            .max_h(px(295.))
            .overflow_y_scroll();
        let current = self.preferences.project.channels.get(service);
        for (i, (id, name)) in std::iter::once(("", tr("notConnected")))
            .chain(self.channels(service))
            .enumerate()
        {
            let selected = current.is_some_and(|row| row.account == id);
            let id = id.to_string();
            list = list.child(
                action(("channel-choice", i), cx, move |a, w, cx| {
                    if let Some(row) = a.preferences.project.channels.get_mut(service)
                        && !selected
                    {
                        row.account = id.clone();
                        row.target.update(cx, |s, cx| s.set_value("", w, cx))
                    }
                    a.dismiss(w, cx)
                })
                .px(px(10.))
                .flex_none()
                .h(px(36.))
                .rounded(px(6.))
                .hover(move |s| s.bg(c.weak))
                .when(selected, |v| v.bg(c.selected))
                .child(label(name, ty::ROW, c.text).flex_1())
                .when(selected, |v| v.child(icon("check", 15., c.accent))),
            )
        }
        list
    }
    fn channels_view(&self, cx: &Cx) -> Div {
        let c = self.colors;
        let p = &self.preferences.project;
        let mut view = col().flex_none().gap(px(12.));
        if !p.failures.is_empty() {
            return view.child(
                row()
                    .gap(px(12.))
                    .child(label(
                        tr("couldNotLoadMessageDestinations"),
                        ty::BODY,
                        c.red,
                    ))
                    .child(
                        tool(
                            "retry-channels",
                            "refresh-cw",
                            c,
                            cx,
                            Self::project_channels_data,
                        )
                        .tool_label(tr("retry")),
                    ),
            );
        }
        {
            let service = "slack";
            let Some(row_data) = p.channels.get(service) else {
                return view.child(label(tr("loading"), ty::ITEM, c.sub));
            };
            let accounts = self.channels(service);
            let current = accounts
                .iter()
                .find(|(id, _)| *id == row_data.account)
                .map(|(_, name)| name.clone())
                .unwrap_or_else(|| tr("notConnected"));
            view = view.child(self.project_bots_view(cx));
            let mut group = box_view(c)
                .p(px(20.))
                .gap(px(16.))
                .child(
                    row()
                        .h(px(30.))
                        .gap(px(10.))
                        .mb(px(4.))
                        .child(connections::brand_logo(service, 30., cx))
                        .child(label("Slack", ty::BRAND_TITLE, c.text)),
                )
                .child(
                    col()
                        .gap(px(8.))
                        .child(label(tr("connection"), ty::FIELD_TITLE, c.sub).h(px(19.5)))
                        .child(
                            trigger(service, cx, move |a, w, cx| {
                                if !a.preferences.project.saving {
                                    a.show(Panel::Destination(service), w, cx)
                                }
                            })
                            .h(px(42.))
                            .px(px(12.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(c.seam)
                            .bg(c.card)
                            .child(label(current, ty::CONTROL, c.text).flex_1())
                            .child(icon(
                                "chevrons-up-down",
                                14.,
                                c.sub,
                            )),
                        ),
                );
            if !row_data.account.is_empty() {
                group = group.child(
                    field(
                        "channelID",
                        Input::new(&row_data.target).readonly(p.saving),
                        c,
                    )
                    .flex_none(),
                )
            }
            if accounts.is_empty() {
                group = group.child(
                    label(tr("noConnectionEnabledInThisSpace"), ty::FIELD, c.sub).h(px(19.5)),
                )
            }
            view = view.child(group)
        }
        if p.channels.values().any(|row| row.changed(cx)) {
            view = view.child(row().justify_end().child(button(
                "save-channels",
                tr(if p.saving { "saving" } else { "save" }),
                true,
                c,
                cx,
                Self::save_destinations,
            )))
        }
        view
    }
}
