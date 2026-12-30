use super::*;
mod components;
mod info;
pub(super) use components::grouped;

#[derive(Default)]
pub(super) struct Software {
    pub(super) host: String,
    pub(super) selected: HashSet<String>,
    pub(super) running: HashSet<String>,
    details: Option<WeakEntity<info::InfoState>>,
    generation: u64,
    pub(super) loading: bool,
    git_pending: bool,
    pub(super) git_notice: bool,
    pub(super) failures: HashMap<String, String>,
}
impl Software {
    pub(super) fn reset(&mut self, host: &str) {
        *self = Self {
            generation: self.generation + 1,
            host: host.into(),
            ..Self::default()
        }
    }
}
fn installed_version(text: &str) -> &str {
    text.split_whitespace()
        .find(|s| {
            s.as_bytes().first().is_some_and(u8::is_ascii_digit) && s.matches('.').count() >= 2
        })
        .unwrap_or_default()
}
fn git_guide(platform: &str) -> String {
    let suffix = match platform {
        "macos" => "mac",
        "windows" => "windows",
        "linux" => "linux",
        _ => "",
    };
    format!("https://git-scm.com/install/{suffix}")
}
// Only probing inputs should restart a check. Launch/default edits and
// unrelated installation polling can arrive while a version read is pending.
fn probe_changed(previous: &Value, current: &Value) -> bool {
    ["installed", "path", "version", "components"]
        .iter()
        .any(|k| previous[*k] != current[*k])
        || previous["operation"]["status"] != current["operation"]["status"]
}

pub(super) fn version_failed(data: &Value) -> bool {
    let failed = |v: &Value| v.yes("error") || !v.s("error").is_empty();
    failed(data) || data["components"].items().first().is_some_and(failed)
}

fn still_running(items: &Value) -> bool {
    items["agents"]
        .items()
        .iter()
        .any(|v| v["operation"].s("status") == "running")
}
impl Cala {
    pub(crate) fn preferences_host(&self) -> &str {
        &self.preferences.software.host
    }
    pub(crate) fn setting_path(&self, path: &str) -> String {
        routed(&self.preferences.software.host, path)
    }
    pub(super) fn inspect_software(&mut self, refresh: bool, w: &mut Window, cx: &mut Cx) {
        if refresh {
            self.preferences.software.git_notice = false
        }
        self.load_installed(refresh, w, cx);
        self.load_providers(w, cx);
        self.load("extensions", &self.setting_path("extensions"), w, cx);
        self.load("git", &self.setting_path("git"), w, cx);
        self.load("git-versions", &self.setting_path("git/versions"), w, cx);
        self.driver_data(w, cx)
    }
    pub(super) fn load_installed(&mut self, refresh: bool, w: &mut Window, cx: &mut Cx) {
        self.preferences.software.generation += 1;
        self.preferences.software.loading = true;
        cx.notify();
        let gen_id = self.preferences.software.generation;
        let path = self.setting_path(if refresh {
            "agents/installations?refresh=true"
        } else {
            "agents/installations"
        });
        self.job(
            w,
            cx,
            move |core| core.get(&path),
            move |a, answer, w, cx| {
                if a.preferences.software.generation != gen_id {
                    return;
                }
                a.preferences.software.loading = false;
                let mut data = match answer {
                    Ok(data) => data,
                    Err(e) => {
                        if a.data("installed").is_null()
                            || !a.data("installed").s("error").is_empty()
                        {
                            a.queries
                                .insert("installed".into(), json!({"error":e.to_string()}));
                        } else {
                            a.error = e.to_string();
                        }
                        cx.notify();
                        return;
                    }
                };
                let mut check = vec![];
                if let Some(rows) = data["agents"].as_array_mut() {
                    for row in rows {
                        let id = row.s("id");
                        let old = a.data("installed")["agents"]
                            .items()
                            .iter()
                            .find(|r| r.s("id") == id);
                        if row["operation"].s("status") == "running" {
                            if let Some(previous) = old {
                                let operation = row["operation"].take();
                                *row = previous.clone();
                                row["operation"] = operation
                            }
                            continue;
                        }
                        let installed = row.yes("installed");
                        if installed
                            || row["components"]
                                .as_object()
                                .is_some_and(|parts| parts.values().any(|v| v.yes("installed")))
                        {
                            if refresh
                                || old.is_none_or(|prior| probe_changed(prior, row))
                                || !a.queries.loaded(&format!("version-{id}"))
                            {
                                check.push(id.to_owned())
                            }
                            if installed {
                                a.preferences.software.selected.remove(id);
                            }
                        } else {
                            a.queries.remove(&format!("version-{id}"));
                        }
                    }
                }
                a.queries.insert("installed".into(), data);
                if matches!(a.page, Page::Settings(4) | Page::Setup(1)) {
                    a.account_data(w, cx)
                }
                for id in check {
                    a.check_version(&id, refresh, w, cx)
                }
                cx.notify()
            },
        )
    }
    pub(super) fn check_version(&mut self, id: &str, refresh: bool, w: &mut Window, cx: &mut Cx) {
        let key = format!("version-{id}");
        // A loaded null marks an in-flight check, distinct from an unseen agent.
        self.queries.insert(key.clone(), Value::Null);
        cx.notify();
        self.load(
            &key,
            &self.setting_path(&format!("agents/{}/versions?refresh={refresh}", enc(id))),
            w,
            cx,
        )
    }
    pub(crate) fn poll_software(&mut self, w: &mut Window, cx: &mut Cx) {
        let sw = &self.preferences.software;
        if !sw.loading && still_running(self.data("installed")) {
            self.load_installed(false, w, cx)
        }
        if self.preferences.software.git_pending {
            let data = self.data("git-versions");
            if data["operation"].s("status") == "running" || data.is_null() {
                self.load("git-versions", &self.setting_path("git/versions"), w, cx)
            } else {
                self.preferences.software.git_pending = false;
                self.load("git", &self.setting_path("git"), w, cx)
            }
        }
        self.poll_accounts(w, cx);
    }
    pub(super) fn pending_installs(&self) -> Vec<&Value> {
        let sw = &self.preferences.software;
        self.data("installed")["agents"]
            .items()
            .iter()
            .filter(|a| {
                sw.selected.contains(a.s("id"))
                    && a.yes("installable")
                    && !a.yes("installed")
                    && !sw.running.contains(a.s("id"))
                    && a["operation"].s("status") != "running"
            })
            .collect()
    }
    pub(super) fn install_selected(&mut self, w: &mut Window, cx: &mut Cx) {
        let ids: Vec<_> = self
            .pending_installs()
            .into_iter()
            .map(|a| a.s("id").to_owned())
            .collect();
        self.preferences.software.selected.clear();
        for id in ids {
            self.install_package(&id, false, None, w, cx)
        }
    }
    pub(super) fn install_package(
        &mut self,
        id: &str,
        update: bool,
        component: Option<String>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if id == "git" && !update || id == "driver" {
            self.system_action(if id == "driver" { "driver" } else { "git" }, w, cx);
            return;
        }
        let id = id.to_string();
        let sw = &mut self.preferences.software;
        if !sw.running.insert(id.clone()) {
            return;
        }
        sw.failures.remove(&id);
        let url = if id == "git" {
            "git/update".to_string()
        } else {
            format!(
                "agents/{}/{}",
                enc(&id),
                if update { "update" } else { "install" }
            )
        };
        let host = sw.host.clone();
        let path = routed(&host, &url);
        self.job(
            w,
            cx,
            move |core| {
                core.request(
                    "POST",
                    &path,
                    component.map_or(json!({}), |key| json!({"component":key})),
                )
            },
            move |a, answer, w, cx| {
                if a.preferences.software.host != host {
                    return;
                }
                a.preferences.software.running.remove(&id);
                match answer {
                    Ok(_) if id == "git" => {
                        a.preferences.software.git_pending = true;
                        a.queries.remove("git-versions");
                        a.load("git-versions", &a.setting_path("git/versions"), w, cx)
                    }
                    Ok(op) => {
                        if let Some(row) = a
                            .queries
                            .get_mut("installed")
                            .and_then(|v| v["agents"].as_array_mut())
                            .and_then(|rows| rows.iter_mut().find(|v| v.s("id") == id))
                        {
                            row["operation"] = op;
                        }
                        a.load_installed(false, w, cx);
                    }
                    Err(e) => {
                        a.preferences.software.failures.insert(id, e.to_string());
                    }
                }
                cx.notify()
            },
        );
        cx.notify()
    }
    pub(crate) fn uninstalling_connector(&self) -> bool {
        matches!(self.panel,Some(Panel::Uninstall(name)) if self.preferences.software.running.contains(name))
    }
    pub(super) fn uninstall_label(service: &str) -> String {
        tr(if service == "feishu" {
            "uninstallFeishuConnector"
        } else {
            "uninstallSlackConnector"
        })
    }
    pub(crate) fn uninstall_view(&self, service: &'static str, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let busy = self.uninstalling_connector();
        dialog("uninstall-connector", 210., c)
            .w_auto()
            .min_w(px(210.))
            .max_w(px(310.))
            .p(px(16.))
            .rounded(px(14.))
            .bg(c.bg)
            .border_color(c.seam)
            .shadow(vec![BoxShadow {
                inset: false,
                color: Hsla::from(rgb(0x142633)).opacity(0.133),
                offset: point(px(0.), px(8.)),
                blur_radius: px(28.),
                spread_radius: px(0.),
            }])
            .child(
                label(Self::uninstall_label(service), ty::DETAIL_TITLE, c.text).whitespace_normal(),
            )
            .when_some(self.preferences.software.failures.get(service), |v, e| {
                v.child(
                    label(e.clone(), ty::CONTROL, c.red)
                        .mt(px(8.))
                        .whitespace_normal(),
                )
            })
            .child(
                row()
                    .mt(px(16.))
                    .justify_end()
                    .gap(px(8.))
                    .flex_wrap()
                    .child(
                        action("cancel", cx, Self::back)
                            .aria_label(tr("cancelEdit"))
                            .h(px(38.))
                            .px(px(16.))
                            .rounded(px(8.))
                            .hover(move |v| v.bg(c.selected))
                            .child(label(tr("cancelEdit"), ty::CONTROL, c.sub))
                            .when(busy, |v| v.tab_stop(false).cursor_default().opacity(0.45)),
                    )
                    .child(
                        action("confirm-uninstall", cx, move |a, w, cx| {
                            a.change_connector(service, false, w, cx)
                        })
                        .aria_label(tr("uninstall"))
                        .h(px(38.))
                        .px(px(16.))
                        .gap(px(6.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(c.red.opacity(0.4))
                        .hover(move |v| v.bg(c.red.opacity(0.08)))
                        .when(busy, |v| {
                            v.tab_stop(false).cursor_default().opacity(0.45).child(icon(
                                "loader-circle",
                                14.,
                                c.red,
                            ))
                        })
                        .child(label(tr("uninstall"), ty::CONTROL, c.red)),
                    ),
            )
    }
    pub(super) fn change_connector(
        &mut self,
        service: &str,
        install: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let id = service.to_string();
        let sw = &mut self.preferences.software;
        if !sw.running.insert(id.clone()) {
            return;
        }
        sw.failures.remove(&id);
        let host = self.preferences_host().to_owned();
        let path = self.setting_path(&format!(
            "extensions/{service}{}",
            if install { "/install" } else { "" }
        ));
        self.job(
            w,
            cx,
            move |core| {
                core.request(
                    if install { "POST" } else { "DELETE" },
                    &path,
                    if install { json!({}) } else { Value::Null },
                )
            },
            move |a, res, w, cx| {
                if host != a.preferences_host() {
                    return;
                }
                a.preferences.software.running.remove(&id);
                match res {
                    Ok(mut result) => {
                        // Core upgrades installed workers on startup. A change
                        // returns all services, but only this one belongs to us.
                        let mut current = a.data("extensions").clone();
                        if !current.is_object() || !current.s("error").is_empty() {
                            current = result;
                        } else {
                            current[&id] = result[&id].take();
                        }
                        if install && !current[&id].yes("ready") {
                            a.preferences
                                .software
                                .failures
                                .insert(id.clone(), tr("installationFailedRetry"));
                        }
                        a.queries.insert("extensions".into(), current);
                        if !install
                            && matches!(a.panel,Some(Panel::Uninstall(service)) if service==id)
                        {
                            a.dismiss(w, cx);
                        }
                    }
                    Err(e) => {
                        a.preferences.software.failures.insert(id, e.to_string());
                        a.load("extensions", &a.setting_path("extensions"), w, cx)
                    }
                }
                cx.notify()
            },
        );
        cx.notify()
    }
    pub(super) fn software_error(&self, id: &str, state: &Value) -> Option<Div> {
        let source = if id == "git" {
            first(
                state.s("error"),
                self.data("git-versions")["operation"].s("error"),
            )
        } else {
            state["operation"].s("error")
        };
        let error = self
            .preferences
            .software
            .failures
            .get(id)
            .map(String::as_str)
            .unwrap_or(source);
        (!error.is_empty()).then(|| {
            div()
                .flex_none()
                .px(px(8.))
                .py(px(5.))
                .text_color(self.colors.red)
                .text_size(ty::CONTROL.size())
                .child(error.to_string())
        })
    }
    pub(super) fn software_connectors(&self, setup: bool, cx: &Cx) -> Div {
        let c = self.setup_or_workspace_colors();
        let mut rows = col().flex_none();
        let extensions = self.data("extensions");
        if !extensions.s("error").is_empty() {
            return rows.child(button(
                "check",
                tr("retryCheck"),
                false,
                c,
                cx,
                |a, w, cx| a.load("extensions", &a.setting_path("extensions"), w, cx),
            ));
        }
        for (service, key) in [("feishu", "feishuAndLark"), ("slack", "Slack")] {
            let ext = &extensions[service];
            let mut line = row()
                .h(px(58.))
                .gap(px(12.))
                .border_b_1()
                .border_color(c.seam)
                .flex_none()
                .child(
                    row()
                        .size(px(26.))
                        .justify_center()
                        .child(connections::brand_logo(service, 24., cx)),
                )
                .child(
                    row()
                        .gap(px(2.))
                        .child(label(tr(key), ty::ROW_ACTION, c.text))
                        .child(self.software_info(
                            service,
                            tr(if service == "slack" {
                                "slackPurpose"
                            } else {
                                "feishuPurpose"
                            }),
                            String::new(),
                            cx,
                        )),
                )
                .child(spacer());
            let pending = self.preferences.software.running.contains(service);
            if pending || ext.is_null() || ext.yes("external") || ext.yes("ready") && setup {
                let state = if pending {
                    "installing"
                } else if ext.is_null() {
                    "checking"
                } else if ext.yes("external") {
                    "systemManaged"
                } else {
                    "installed"
                };
                line = line.child(label(tr(state), ty::CONTROL, c.sub).mr(px(23.)))
            } else {
                let install = !ext.yes("ready") || setup;
                line = line.child(
                    action(format!("connector-{service}"), cx, move |a, w, cx| {
                        a.change_connector(service, install, w, cx)
                    })
                    .mr(px(50.))
                    .gap(px(6.))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(c.seam)
                    .bg(c.card.opacity(0.38))
                    .h(px(30.))
                    .px(px(10.))
                    .hover(move |v| v.bg(c.selected))
                    .child(icon(
                        if install { "download" } else { "trash" },
                        14.,
                        c.text,
                    ))
                    .child(label(
                        tr(if install { "install" } else { "uninstall" }),
                        ty::NOTE,
                        c.text,
                    )),
                );
            }
            rows = rows.child(line).children(self.software_error(service, ext))
        }
        rows
    }
}

fn install_description(id: &str, state: &Value) -> String {
    if state.yes("installed") {
        String::new()
    } else if !state.s("requirement").is_empty() {
        tr("requires") + state.s("requirement")
    } else if id == "pi" && state.s("path").is_empty() {
        tr(if state.s("version").is_empty() {
            "installPiAndAdapter"
        } else {
            "installPiAdapter"
        })
    } else {
        String::new()
    }
}
fn source(id: &str) -> &str {
    match id {
        "codex" => "OpenAI",
        "claude" => "Anthropic",
        "agy" => "Google",
        "dsh" => "DeepSeek",
        _ => id,
    }
}
fn primary(id: &str, state: &Value) -> String {
    if !state.s("name").is_empty() {
        return state.s("name").into();
    }
    match id {
        "git" => "Git",
        "driver" => "cua-driver",
        _ => agent_name(id),
    }
    .into()
}
fn component_versions<'a>(id: &str, versions: &'a Value) -> &'a [Value] {
    if matches!(id, "driver" | "git") {
        std::slice::from_ref(versions)
    } else {
        versions["components"].items()
    }
}
impl Cala {
    fn version_data(&self, id: &str) -> &Value {
        match id {
            "git" => self.data("git-versions"),
            "driver" => self.data("driver"),
            _ => self.data(&format!("version-{id}")),
        }
    }
    pub(super) fn version_action(&self, id: &str, state: &Value, setup: bool, cx: &Cx) -> Div {
        let c = self.setup_or_workspace_colors();
        let data = self.version_data(id);
        let versions = component_versions(id, data);
        let installed = state.yes("installed");
        let version = versions.first().unwrap_or(&Value::Null);
        let current = first(version.s("current"), installed_version(state.s("version")));
        let latest = first(version.s("latest"), version.s("target"));
        let available = if id == "git" {
            !latest.is_empty() && current != latest && version.yes("supported")
        } else {
            version.yes("available")
        };
        let mut text = current.to_string();
        if installed && available && !latest.is_empty() {
            text.push_str(&format!(" → {latest}"))
        }
        let devices = self.page == Page::Settings(3);
        let version_style = if setup {
            ty::SETUP_VERSION
        } else if devices {
            ty::CAPTION
        } else {
            ty::VERSION
        };
        let mut actions = row().when(setup, |v| v.w(px(132.))).gap(px(4.)).flex_none();
        let mut slot = row()
            .justify_center()
            .when(!devices, |v| v.w(px(if setup { 100. } else { 76. })));
        let running = self.preferences.software.running.contains(id)
            || state["operation"].s("status") == "running"
            || version["operation"].s("status") == "running";
        let command = match id {
            "driver" => format!(
                "{}cua-driver {}",
                tr("runTheOfficialInstallerFor"),
                version.s("target")
            ),
            "git" if !installed => self.git_install_info(setup),
            "git" => version.s("command").to_owned(),
            _ => state
                .s(if installed {
                    "update_command"
                } else {
                    "install_command"
                })
                .to_owned(),
        };
        if id == "git" && !state.s("error").is_empty() {
            return row();
        }
        if id == "git" && installed && version["supported"] == false {
            return row().child(label(state.s("version").to_owned(), version_style, c.sub));
        }
        if running || installed && data.is_null() {
            slot = slot.child(label(
                tr(if !running {
                    "checking"
                } else if state["operation"].s("stage") == "installing" || !installed {
                    "installing"
                } else {
                    "updating"
                }),
                if setup {
                    ty::SETUP_STATUS
                } else if devices {
                    ty::INSTALL_STATUS
                } else {
                    ty::NOTE
                },
                c.sub,
            ));
        } else if installed && version_failed(data)
            || !installed
                && (state.yes("custom")
                    || !state.s("path").is_empty() && !state.s("error").is_empty())
        {
            let name = id.to_string();
            slot = slot.child(
                button(
                    format!("check-{id}"),
                    tr("retryCheck"),
                    false,
                    c,
                    cx,
                    move |a, w, cx| {
                        if name == "git" || name == "driver" || !installed {
                            a.inspect_software(true, w, cx)
                        } else {
                            a.check_version(&name, true, w, cx)
                        }
                    },
                )
                .bg(c.card.opacity(0.36)),
            );
        } else if installed && !available {
            slot = slot
                .gap(px(5.))
                .child(icon("check", 13., c.done))
                .child(label(tr("upToDate"), ty::NOTE, c.sub))
        } else if installed && command.is_empty() {
            slot = slot.child(label(tr("systemManaged"), ty::META, c.sub))
        } else {
            let name = id.to_string();
            let git_link = id == "git"
                && !installed
                && (!setup || !self.core.as_ref().is_some_and(Core::is_local));
            let guide = if git_link {
                git_guide(state.s("platform"))
            } else {
                state.s("guide_url").to_owned()
            };
            let manual = git_link
                || !installed
                    && !matches!(id, "driver" | "git")
                    && !state.yes("installable")
                    && !guide.is_empty();
            let caption = tr(if manual && !(git_link && setup) {
                "installGuide"
            } else if state["operation"].s("status") == "failed" {
                "retry"
            } else if installed {
                "update"
            } else {
                "install"
            });
            slot = slot.child(
                action(format!("install-{id}"), cx, move |a, w, cx| {
                    if manual {
                        cx.open_url(&guide)
                    } else {
                        a.install_package(&name, installed, None, w, cx)
                    }
                })
                .role(gpui::Role::Button)
                .aria_label(format!("{caption} · {}", primary(id, state)))
                .justify_center()
                .gap(px(5.))
                .min_w(px(if setup {
                    56.
                } else if devices {
                    46.
                } else {
                    76.
                }))
                .px(px(10.))
                .h(px(if setup { 30. } else { 32. }))
                .rounded(px(7.))
                .bg(c.card.opacity(0.38))
                .border_1()
                .border_color(c.seam)
                .hover(move |s| s.bg(c.selected))
                .child(if setup {
                    label(caption, ty::NOTE, c.text)
                } else {
                    label(
                        caption,
                        if devices {
                            ty::BUTTON
                        } else {
                            ty::CONTROL_ACTION
                        },
                        c.text,
                    )
                })
                .when(id == "git" && !installed, |v| {
                    v.child(icon("external-link", 13., c.text))
                }),
            );
            if !command.is_empty() || manual {
                let (description, command) = match id {
                    "git" if !installed => {
                        let (plain, cmd) = command.split_once('\n').unwrap_or((&command, ""));
                        (plain.to_owned(), cmd.to_owned())
                    }
                    "driver" => (command, String::new()),
                    _ if manual => (tr("openTheOfficialInstallationGuide"), String::new()),
                    _ => (install_description(id, state), command),
                };
                let info =
                    self.software_info(id, description, command, cx)
                        .label(tr(if id == "driver" {
                            "cuaDriverDetails"
                        } else if installed {
                            "updateDetails"
                        } else {
                            "installationDetails"
                        }));
                actions = actions.child(slot).child(info);
                return row()
                    .gap(px(12.))
                    .child(label(
                        text,
                        version_style,
                        if devices { c.sub } else { c.text },
                    ))
                    .child(actions);
            }
        }
        row()
            .gap(px(12.))
            .child(label(text, version_style, c.text))
            .child(actions.child(slot))
    }
    fn git_install_info(&self, setup: bool) -> String {
        if !setup {
            tr("deviceGitInstallGuide")
        } else if self.supports_driver() {
            format!(
                "{}\nxcode-select --install",
                tr("installGitThroughAppleCommandLineTools")
            )
        } else {
            tr("openTheOfficialGitInstallationGuide")
        }
    }
    fn install_row(&self, id: &str, state: &Value, setup: bool, cx: &Cx) -> Div {
        let c = self.setup_or_workspace_colors();
        let installed = state.yes("installed");
        let devices = self.page == Page::Settings(3);
        let name = primary(id, state);
        let desc = match id {
            "driver" => tr("desktopControl"),
            "git" if devices => tr(if installed {
                "installedWorktreesForNewTasks"
            } else if !state.s("error").is_empty() {
                "checkFailed"
            } else {
                "notInstalledTasksUseTheProjectDirectory"
            }),
            "git" => tr("versionControl"),
            _ if state.yes("custom") => state.s("path").to_owned(),
            _ => source(id).to_string(),
        };
        let guide = state.s("guide_url").to_owned();
        let mut row_view = row()
            .flex_none()
            .gap(px(12.))
            .h(px(if setup {
                58.
            } else if devices {
                68.
            } else {
                62.
            }))
            .when(!devices, |v| v.border_b_1().border_color(c.seam))
            .when(devices, |v| {
                v.px(px(4.))
                    .when(id != "git", |v| v.border_t_1().border_color(c.line))
            });
        if setup {
            let checked = self.preferences.software.selected.contains(id);
            let key = id.to_string();
            let check = div()
                .size(px(14.))
                .flex_none()
                .when(grouped(state), |v| v.mt(px(22.)));
            row_view = row_view.child(check.when(!installed && state.yes("installable"), |v| {
                v.child(
                    action(format!("select-{id}"), cx, move |a, _, _| {
                        if checked {
                            a.preferences.software.selected.remove(&key);
                        } else {
                            a.preferences.software.selected.insert(key.clone());
                        }
                    })
                    .role(gpui::Role::CheckBox)
                    .aria_label(name.clone())
                    .aria_toggled(if checked {
                        gpui::Toggled::True
                    } else {
                        gpui::Toggled::False
                    })
                    .size(px(14.))
                    .justify_center()
                    .rounded(px(3.))
                    .border_1()
                    .border_color(c.muted.opacity(0.52))
                    .when(checked, |v| v.bg(c.accent).child(icon("check", 12., c.ink))),
                )
            }));
        }
        if grouped(state) {
            return col()
                .flex_none()
                .child(
                    row_view
                        .id(format!("package-{id}"))
                        .h_auto()
                        .min_h(px(58.))
                        .items_start()
                        .child(self.component_group(state, setup, cx)),
                )
                .children(self.software_error(id, state));
        }
        let image = match id {
            "driver" => icon("layers", 22., c.text).into_any_element(),
            "git" => icon("git-branch", 22., c.text).into_any_element(),
            _ => agent_mark(id, 20., c),
        };
        row_view = row_view.child(
            row()
                .flex_none()
                .size(px(32.))
                .justify_center()
                .child(image),
        );
        let mut desc_line = row().h(px(15.));
        if !guide.is_empty() && !state.yes("custom") {
            desc_line = desc_line.child(
                action(format!("guide-{id}"), cx, move |_, _, cx| {
                    cx.open_url(&guide)
                })
                .gap(px(4.))
                .child(label(desc, ty::FINE_NOTE, c.sub))
                .child(icon("external-link", 12., c.sub)),
            )
        } else {
            desc_line = desc_line.child(label(
                desc,
                if setup { ty::FINE_NOTE } else { ty::CAPTION },
                c.sub,
            ))
        }
        row_view = row_view.child(
            col()
                .flex_1()
                .gap(px(4.))
                .child(label(
                    name,
                    if devices {
                        ty::ROW_ACTION
                    } else {
                        ty::FIELD_ACTION
                    },
                    c.text,
                ))
                .child(desc_line),
        );

        let package = col().id(format!("package-{id}")).flex_none().child(
            row_view
                .child(self.version_action(id, state, setup, cx))
                .when(devices && id == "git", |v| {
                    v.child(
                        action("git-refresh", cx, Self::device_tools)
                            .gap(px(6.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(c.seam)
                            .px(px(10.))
                            .h(px(32.))
                            .child(icon("refresh-cw", 14., c.text))
                            .child(label(tr("checkAgain"), ty::BUTTON, c.text)),
                    )
                }),
        );
        col()
            .flex_none()
            .child(package)
            .children(self.software_error(id, state))
    }
    pub(super) fn software_tools(&self, setup: bool, cx: &Cx) -> Div {
        let git = self.data("git");
        let mut list = col().flex_none();
        if !git.is_null() {
            list = list.child(self.install_row("git", git, setup, cx))
        }
        if self.supports_driver() && !self.data("driver").is_null() {
            list = list.child(self.install_row("driver", self.data("driver"), setup, cx))
        }
        list
    }
    pub(super) fn software_list(&self, setup: bool, cx: &Cx) -> Div {
        let installed = self.data("installed");
        if !installed.s("error").is_empty() {
            return col()
                .gap(px(8.))
                .child(
                    label(
                        installed.s("error").to_string(),
                        ty::BODY,
                        self.setup_or_workspace_colors().red,
                    )
                    .whitespace_normal(),
                )
                .child(button(
                    "retry-installed",
                    tr("retryCheck"),
                    false,
                    self.setup_or_workspace_colors(),
                    cx,
                    |a, w, cx| a.load_installed(true, w, cx),
                ));
        }
        if installed.is_null() {
            return col()
                .child(label(tr("checkingLocalTools"), ty::BODY, self.colors.sub).py(px(16.)));
        }
        col().flex_none().children(
            installed["agents"]
                .items()
                .iter()
                .map(|state| self.install_row(state.s("id"), state, setup, cx)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn probe_follows_installation_but_ignores_launch_changes() {
        let old = json!({"installed":true,"version":"1.0.0","operation":{"status":"running"}});
        let mut row = old.clone();
        row["launch"] = json!({"arguments":"--test"});
        assert!(!probe_changed(&old, &row));
        row["operation"]["status"] = json!("complete");
        assert!(probe_changed(&old, &row));
        assert!(version_failed(&json!({"error":"timeout"})));
        assert!(version_failed(&json!({"components":[{"error":true}]})));
        assert!(!version_failed(&json!({"components":[]})));
    }
    #[test]
    fn installation_link_uses_the_selected_device_platform() {
        assert_eq!(git_guide("macos"), "https://git-scm.com/install/mac");
        assert_eq!(git_guide("linux"), "https://git-scm.com/install/linux");
        assert_eq!(git_guide("windows"), "https://git-scm.com/install/windows");
        assert_eq!(git_guide(""), "https://git-scm.com/install/");
    }
}
