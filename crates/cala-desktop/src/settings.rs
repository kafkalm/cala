use super::*;
use forms::Kind;
use gpui_component::scroll::Scrollbar;
mod accounts;
mod agents;
mod catalog;
mod connections;
mod host;
mod launch;
pub(crate) mod preferences;
mod setup;
mod sky;
mod software;
mod system_tools;
pub(crate) use connections::{brand_name, qr_image, setup_path};
pub(crate) use launch::field as settings_input;
mod access;
mod binding;
mod devices;
mod extensions;
mod projects;
mod radar;
mod space;
mod worktree;
pub(crate) use radar::source_icon;
mod feedback;
mod radar_source;

pub(crate) const SECTIONS: [(&str, &str); 7] = [
    ("general", "sliders-horizontal"),
    ("shortcuts", "keyboard"),
    ("connections", "link-2"),
    ("devices", "monitor"),
    ("agentLabel", "bot"),
    ("Space", "layers"),
    ("projects", "folder"),
];
#[derive(Default)]
pub(crate) struct Settings {
    pub tab: usize,
    pub detail: String,
    pub field: Option<Entity<InputState>>,
    pub name: Option<Entity<InputState>>,
    project: projects::Project,
    radar: radar::Radar,
    extensions: extensions::Editor,
    devices: devices::Devices,
    access: access::Access,
    worktree: worktree::Tree,
    keys: preferences::Keys,
    dock_error: bool,
    sky: Option<sky::Switch>,
    backdrop: Option<Entity<setup::Backdrop>>,
    background_theme: Option<bool>,
    software: software::Software,
    accounts: accounts::Accounts,
    confirmation: Option<(ConfirmTarget, FocusHandle)>,
    agents: agents::Agents,
    connections: connections::Connections,
}
pub(crate) fn box_view(c: Colors) -> Div {
    col()
        .flex_none()
        .rounded(px(13.))
        .bg(c.card)
        .border_1()
        .border_color(c.line)
        .overflow_hidden()
}
fn compact_action(control: Stateful<Div>, c: Colors) -> Stateful<Div> {
    control
        .h(px(32.))
        .flex_none()
        .justify_center()
        .px(px(10.))
        .gap(px(6.))
        .rounded(px(8.))
        .border_1()
        .border_color(c.seam)
        .bg(if c.dark { rgb(0x2c2c2f).into() } else { c.card })
        .shadow_sm()
        .hover(move |s| s.bg(c.selected))
        .active(|s| s.opacity(0.8))
}

fn compact_button(
    id: &'static str,
    text: String,
    c: Colors,
    cx: &Cx,
    click: impl Fn(&mut Cala, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    compact_action(action(id, cx, click), c)
        .aria_label(text.clone())
        .child(label(text, ty::CONTROL_ACTION, c.text))
}

fn setting_row(c: Colors) -> Div {
    row()
        .h(px(60.))
        .flex_none()
        .gap(px(12.))
        .px(px(16.))
        .bg(c.card)
}
fn language(code: &str) -> String {
    LANGS
        .iter()
        .find(|(key, _)| *key == code)
        .map_or("English", |(_, n)| n)
        .to_owned()
}
fn flag(code: &str) -> Div {
    div()
        .w(px(20.))
        .h(px(15.))
        .flex_none()
        .when(code != "zh-TW", |v| {
            v.child(img(SharedString::from(format!("{code}.svg"))).size_full())
        })
}
pub(super) fn preferences_state(a: &Cala, state: &mut Value, cx: &App) {
    state["setup"] = if let Page::Setup(i) = a.page {
        json!(i)
    } else {
        json!(-1)
    };
    if let Page::Settings(i) = a.page {
        state["settings"] = json!(i)
    }
    if a.page == Page::Settings(5) {
        state["space_icon"] = json!(a.space().s("icon"));
        state["inherit"] = json!(
            a.space()["feishu_connections"].is_null() && a.space()["slack_connections"].is_null()
        )
    }
    state["emoji"] = json!(a.popup.emoji.is_some());
    if let Some(e) = &a.popup.emoji {
        state["emojis"] = json!(e.matches.len());
        let offset = -e.scroll.offset().y;
        let end = e.scroll.max_offset().y;
        state["emoji_end"] = json!(end > px(0.) && offset >= end - px(0.5));
        state["emoji_scroll"] = json!([
            f32::from(offset),
            f32::from(end),
            f32::from(e.scroll.bounds().size.height)
        ]);
    }
    state["theme"] = json!(a.colors.dark);
    state["by_key"] = json!(a.preferences.keys.by_key);
    state["recorded"] = json!(a.preferences.keys.recorded);
    state["bindings"] = json!(a.prefs.bindings.len());
    state["chat_size"] = json!(a.prefs.chat_size);
    state["dock"] = json!(a.choice_value("dockIcon"));
    state["dock_error"] = json!(a.preferences.dock_error);
    state["locale"] = json!(a.prefs.locale);
    state["preference"] = json!(matches!(a.panel, Some(Panel::Preference(_))));
    let keys = &a.preferences.keys;
    let scroll = &keys.choices;
    state["choice_visible"] = json!(
        keys.active
            .and_then(|i| scroll.bounds_for_item(i))
            .is_some_and(|row| {
                let y = scroll.offset().y;
                row.top() + y >= scroll.bounds().top()
                    && row.bottom() + y <= scroll.bounds().bottom()
            })
    );
    state["modal"] = json!(a.panel == Some(Panel::Form));
    state["section"] = json!(a.preferences.tab);
    state["install_info"] = json!(a.install_info_open(cx));
    state["selected"] = json!(a.preferences.software.selected.len());
    state["launch_error"] = json!(
        a.preferences
            .agents
            .launch
            .values()
            .any(|edit| !edit.error.is_empty())
    );
    state["advanced"] = json!(
        a.preferences
            .agents
            .launch
            .values()
            .filter(|e| e.expanded)
            .count()
    );
    state["available"] = json!(a.preferences.agents.open);
    if a.page == Page::Settings(4) {
        state["agents_loaded"] = json!(a.data("installed")["agents"].is_array());
        state["settings_extent"] =
            json!(f32::from(a.preferences.agents.scroll.max_offset().y) as i32);
        state["subscriptions"] = json!(
            a.expanded
                .iter()
                .filter(|s| s.starts_with("subscription:false:"))
                .count()
        );
        state["settings_top"] = json!(f32::from(a.preferences.agents.scroll.offset().y) as i32)
    }
    if a.page == Page::Settings(3) {
        a.devices_state(state, cx);
    }
    state["remote"] = json!(!a.preferences_host().is_empty());
    state["online"] = json!(a.host_online());
    state["hosts"] = json!(a.panel == Some(Panel::SettingsHosts));
    state["switch"] = json!(matches!(a.panel, Some(Panel::SwitchHost(_))));
    state["route"] = json!(matches!(a.panel, Some(Panel::Route(_))));
    state["brands"] = json!(a.panel == Some(Panel::Brand));
    state["connector"] = json!(a.panel == Some(Panel::Connector));
    state["uninstall"] = json!(matches!(a.panel, Some(Panel::Uninstall(_))));
    state["removal"] = json!(matches!(a.panel, Some(Panel::RemoveAgent(_))));
    a.project_settings_state(state);
    a.radar_state(state);
    state["account"] = json!(a.preferences.accounts.edit.is_some());
    state["remove_account"] = json!(a.account_removing());
    state["remove_provider"] = json!(matches!(
        a.preferences.confirmation,
        Some((ConfirmTarget::Provider(_), _))
    ));
}
impl Cala {
    pub(crate) fn page_data(&mut self, w: &mut Window, cx: &mut Cx) {
        let project = self.prefs.project.clone();
        match self.page {
            Page::Board => self.refresh_meter(w, cx),
            Page::Schedules => self.start_planner(w, cx),
            Page::Settings(i) => {
                let input = cx.new(|cx| {
                    InputState::new(w, cx).placeholder(tr(match i {
                        1 => "searchShortcuts",
                        4 => "searchAgents",
                        _ => "searchProjectsPlaceholder",
                    }))
                });
                cx.subscribe_in(&input, w, |a, entry, e: &InputEvent, w, cx| {
                    if a.preferences.field.as_ref() == Some(entry)
                        && matches!(e, InputEvent::Focus | InputEvent::Change)
                    {
                        a.agent_changed(w, cx)
                    }
                    cx.notify()
                })
                .detach();
                self.preferences.keys = Default::default();
                self.preferences.field = Some(input);
                if matches!(i, 2 | 4) {
                    self.load("peers", "peers", w, cx);
                    if !self.host_online() {
                        return;
                    }
                }
                match i {
                    2 => self.connections_data(w, cx),
                    3 => self.devices_data(w, cx),
                    4 => self.agent_data(w, cx),
                    5 => self.space_data(w, cx),
                    _ => (),
                }
            }
            Page::Stats => self.start_stats(w, cx),
            Page::Archive => self.open_archive(w, cx),
            Page::Radar => self.open_project_radar(&project, w, cx),
            Page::Setup(_) => self.setup_data(w, cx),
        }
    }
    fn agent_data(&mut self, w: &mut Window, cx: &mut Cx) {
        self.load_installed(false, w, cx);
        self.load_providers(w, cx);
    }
    pub(crate) fn load_providers(&mut self, w: &mut Window, cx: &mut Cx) {
        self.load("presets", &self.setting_path("provider-presets"), w, cx);
        let path = self.setting_path("providers");
        let host = self.preferences.software.host.clone();
        self.job(
            w,
            cx,
            move |core| core.get(&path),
            move |a, result, w, cx| {
                if a.preferences.software.host != host {
                    return;
                }
                a.queries.insert(
                    "providers".into(),
                    result.unwrap_or_else(|e| json!({"error":e.to_string()})),
                );
                if matches!(a.page, Page::Setup(1) | Page::Settings(4)) {
                    a.account_data(w, cx)
                }
                cx.notify()
            },
        )
    }
    pub(super) fn editing_account(&self) -> bool {
        self.preferences.accounts.edit.is_some()
    }
    pub(crate) fn page_view(&self, page: Page, w: &mut Window, cx: &mut Cx) -> Div {
        match page {
            Page::Settings(active) => self.settings_view(active, w, cx),
            Page::Archive => self.archive_view(cx),
            Page::Stats => self.stats_view(w, cx),
            Page::Radar => self.radar_view(w, cx),
            Page::Schedules => self.planner_view(w, cx),
            _ => self.board_view(w, cx),
        }
    }
    fn settings_padding(w: &Window) -> f32 {
        (f32::from(w.viewport_size().width) * 0.035).clamp(24., 52.)
    }
    fn settings_content_width(&self, w: &Window, cx: &App) -> f32 {
        (self.stage_width(w) - 210. - Self::settings_padding(w) * 2. - scrollbar_gutter(cx))
            .clamp(80., 860.)
    }
    fn settings_view(&self, active: usize, w: &mut Window, cx: &mut Cx) -> Div {
        let c = self.colors;
        let navigation = w
            .use_keyed_state("settings-navigation", cx, |_, _| ScrollHandle::new())
            .read(cx)
            .clone();
        let mut nav = col()
            .id("settings-navigation")
            .role(gpui::Role::Navigation)
            .aria_label(tr("settingsNavigation"))
            .track_scroll(&navigation)
            .overflow_y_scroll()
            .restrict_scroll_to_axis()
            .h_full()
            .w_full()
            .flex_none()
            .pl(px(12.))
            .pr(px(12.
                + if navigation.max_offset().y > px(0.) {
                    scrollbar_gutter(cx)
                } else {
                    0.
                }))
            .py(px(12.))
            .gap(px(4.))
            .child(
                action("back", cx, |a, w, cx| a.go(Page::Board, w, cx))
                    .aria_label(tr("close"))
                    .gap(px(10.))
                    .h(px(36.))
                    .flex_none()
                    .px(px(10.))
                    .mb(px(10.))
                    .child(icon("x", 16., c.sub))
                    .child(label(tr("close"), ty::BODY, c.sub)),
            )
            .child(
                label(tr("settings"), ty::SECTION, c.text)
                    .px(px(10.))
                    .flex_none()
                    .pt(px(8.))
                    .pb(px(12.)),
            );
        for (i, (key, symbol)) in SECTIONS.into_iter().enumerate() {
            if i == 2 || i == 5 {
                nav = nav.child(
                    label(
                        tr(if i == 2 { "resources" } else { "workspace" }),
                        ty::NOTE,
                        c.muted,
                    )
                    .px(px(10.))
                    .flex_none()
                    .mt(px(20.))
                    .mb(px(6.))
                    .h(px(16.5)),
                )
            }
            nav = nav.child(
                action(("settings", i), cx, move |a, w, cx| {
                    a.go(Page::Settings(i), w, cx)
                })
                .aria_label(tr(key))
                .h(px(36.))
                .flex_none()
                .rounded(px(8.))
                .gap(px(10.))
                .px(px(10.))
                .hover(move |s| s.bg(c.weak))
                .when(active == i, |v| v.bg(c.selected))
                .child(icon(symbol, 16., if active == i { c.text } else { c.sub }))
                .child(label(
                    tr(key),
                    if active == i {
                        ty::SETTINGS_HEADING
                    } else {
                        ty::BODY
                    },
                    c.text,
                )),
            )
        }
        let nav = col()
            .relative()
            .flex_none()
            .h_full()
            .w(px(190.))
            .border_r_1()
            .border_color(c.line)
            .child(nav)
            .child(Scrollbar::vertical(&navigation));
        let title = if self.preferences.detail.is_empty() || self.preferences.detail == "available"
        {
            tr(if active == 5 {
                "spaceSettings"
            } else {
                SECTIONS[active].0
            })
        } else {
            tr(&self.preferences.detail)
        };
        let mut head = row()
            .h(px(if active == 5 { 26. } else { 34. }))
            .flex_none()
            .mb(px(if matches!(active, 2..=5) {
                12.
            } else if active <= 1 && self.preferences.detail.is_empty() {
                6.
            } else {
                8.
            }))
            .gap(px(10.))
            .when(!self.preferences.detail.is_empty(), |v| {
                v.child(
                    tool("return", "arrow-left", c, cx, |a, _, _| {
                        a.preferences.detail.clear()
                    })
                    .tool_label(tr("back")),
                )
            })
            .child(label(title, ty::PAGE, c.text))
            .child(spacer());
        if matches!(active, 2 | 4) {
            head = head.child(self.host_control(cx));
            if active == 2 {
                head = head.h(px(36.)).gap(px(8.)).child(
                    compact_action(action("refresh", cx, Self::connections_data), c)
                        .tool_label(tr("refreshConnections"))
                        .w(px(32.))
                        .h(px(36.))
                        .px_0()
                        .child(icon("refresh-cw", 16., c.text)),
                )
            }
        }
        if active == 1 {
            head = head.child(
                button(
                    "restore",
                    tr("restoreShortcuts"),
                    false,
                    c,
                    cx,
                    Self::restore_shortcuts,
                )
                .w(px(70.))
                .px(px(0.))
                .when(self.prefs.bindings.is_empty(), |v| {
                    v.opacity(0.43).cursor_default()
                }),
            )
        }
        if active == 3 {
            head = head.child(self.device_actions(cx))
        }
        let mut body = col()
            .w_full()
            .max_w(px(if self.preferences.detail.is_empty() && active <= 1 {
                720.
            } else {
                860.
            }))
            .flex_none()
            .gap(px(12.))
            .pt(px(
                if self.preferences.detail == "voiceInput" || active == 4 {
                    30.
                } else if matches!(active, 2 | 5) {
                    28.
                } else if active == 6 {
                    24.
                } else {
                    26.
                },
            ))
            .pb(px(if active == 3 {
                68.
            } else if active == 1 || active == 0 && self.preferences.detail.is_empty() {
                66.
            } else if active == 4 {
                44.
            } else {
                36.
            }));
        let project_detail = matches!(
            self.preferences.detail.as_str(),
            "project" | "project-defaults" | "cardExtensions"
        );
        if project_detail {
            body = body
                .pt(px(31.5))
                .pb(px(if self.preferences.tab == 0 { 92. } else { 36. }))
        } else if self.preferences.detail == "voiceInput" {
            body = body
                .pr(px((self.stage_width(w) - (270. + 760.)).clamp(0., 100.)))
                .child(
                    action("voice-back", cx, |a, w, cx| a.back(w, cx))
                        .gap(px(6.))
                        .h(px(18.))
                        .child(icon("arrow-left", 15., c.sub))
                        .child(label(tr("back"), ty::CAPTION, c.sub)),
                )
                .child(
                    row()
                        .h(px(26.))
                        .mt(px(5.))
                        .mb(px(13.))
                        .child(label(tr("voiceInput"), ty::PAGE, c.text))
                        .child(spacer())
                        .child(
                            label(tr("thisDevice"), ty::CAPTION, c.sub)
                                .h(px(28.))
                                .flex()
                                .items_center()
                                .px(px(12.))
                                .border_1()
                                .border_color(c.line)
                                .rounded_full(),
                        ),
                );
        } else {
            body = body.child(head)
        }
        let section = match active {
            2 | 4 if !self.host_online() => {
                col().child(label(tr("deviceOffline"), ty::PROMPT, c.sub).p(px(22.)))
            }
            1 => self.shortcuts_view(w, cx),
            2 => self.connections(self.settings_content_width(w, cx), cx),
            3 => self.devices_view(w, cx),
            4 => self.agents_view(w, cx),
            5 => self.space_view(cx),
            6 if project_detail => self.project_detail(w, cx),
            6 => self.projects_view(cx),
            _ => self.general_view(w, cx),
        };
        body = body.child(section);
        let id = format!(
            "settings-body:{active}:{}:{}",
            self.preferences.detail,
            if active == 6 { self.preferences.tab } else { 0 }
        );
        // Keep a single scroll position for the wheel, draggable thumb and
        // focus reveal. Switching sections shouldn't scroll the next page.
        let scroll = if project_detail && self.preferences.tab == 0 {
            self.preferences.extensions.scroll.clone()
        } else if active == 3 {
            self.preferences.devices.scroll.clone()
        } else if active == 4 {
            self.preferences.agents.scroll.clone()
        } else {
            w.use_keyed_state(format!("scroll:{id}"), cx, |_, _| ScrollHandle::new())
                .read(cx)
                .clone()
        };
        let pad = Self::settings_padding(w);
        let reserved = matches!(active, 1 | 3 | 4);
        let gutter = if reserved || scroll.max_offset().y > px(0.) {
            scrollbar_gutter(cx)
        } else {
            0.
        };
        let measured = scroll.clone();
        row().flex_1().h_full().p(px(10.)).child(nav).child(
            col()
                .relative()
                .on_children_prepainted(move |_, w, cx| {
                    // A preference can expand the content beyond the viewport.
                    // Recenter when its vertical scrollbar appears or goes away.
                    if !reserved
                        && scrollbar_gutter(cx) > 0.
                        && (measured.max_offset().y > px(0.)) != (gutter > 0.)
                    {
                        w.request_animation_frame();
                    }
                })
                .h_full()
                .flex_1()
                .min_w_0()
                .child(
                    col()
                        .id(id)
                        .size_full()
                        .pl(px(pad))
                        .pr(px(pad + gutter))
                        .track_scroll(&scroll)
                        .overflow_y_scroll()
                        .items_center()
                        .child(body),
                )
                .child(Scrollbar::vertical(&scroll).styles(|styles| {
                    styles
                        .track(|t| t.width(px(11.)))
                        .thumb(|t| t.width(px(6.)).bg(c.sub.opacity(0.34)))
                })),
        )
    }
    pub(crate) fn preference_menu(&self, key: &str, cx: &Cx) -> Div {
        if key == "cleanup" {
            return self.cleanup_menu(cx);
        }
        if let Some(key) = key.strip_prefix("voice:") {
            return self.voice_menu(key, cx);
        }
        col()
    }
    fn general_view(&self, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let follow = !matches!(self.prefs.theme.as_str(), "light" | "dark");
        let mut v = col().gap(px(12.)).flex_none();
        if self.preferences.detail == "cardExtensions" {
            return self.default_extensions_view(cx);
        }
        if self.preferences.detail == "voiceInput" {
            return self.voice_settings(w, cx);
        }
        for (name, symbol) in [("voiceInput", "mic"), ("cardExtensions", "puzzle")] {
            v = v.child(
                action(name, cx, move |a, w, cx| {
                    if name == "voiceInput" {
                        a.open_voice(w, cx)
                    } else {
                        a.open_extension_defaults(false, w, cx)
                    }
                })
                .h(px(50.))
                .flex_none()
                .gap(px(12.))
                .bg(c.card)
                .border_1()
                .border_color(c.line)
                .rounded(px(12.))
                .px(px(16.))
                .hover(move |s| s.bg(c.weak))
                .child(icon(symbol, 17., c.sub))
                .child(label(tr(name), ty::FIELD, c.text))
                .child(spacer())
                .child(icon("chevron-right", 14., c.sub)),
            )
        }
        v = v.child(
            box_view(c)
                .child(
                    setting_row(c)
                        .h(px(74.))
                        .child(
                            col()
                                .gap(px(6.))
                                .child(label(tr("theme"), ty::SETTINGS_HEADING, c.text))
                                .child(label(
                                    tr(if c.dark { "dark" } else { "light" }),
                                    ty::CAPTION,
                                    c.muted,
                                )),
                        )
                        .child(spacer())
                        .child(self.sky(w, cx)),
                )
                .child(separator(c).mx(px(16.)))
                .child(
                    action("follow", cx, |a, w, cx| {
                        a.theme(
                            if matches!(a.prefs.theme.as_str(), "light" | "dark") {
                                "system"
                            } else if a.colors.dark {
                                "dark"
                            } else {
                                "light"
                            },
                            w,
                            cx,
                        )
                    })
                    .px(px(16.))
                    .h(px(48.))
                    .child(label(tr("followSystem"), ty::FIELD, c.text))
                    .child(spacer())
                    .switch_label(tr("followSystem"), follow)
                    .child(toggle(follow, c)),
                ),
        );
        v.child(
            col()
                .mt(px(-6.))
                .children(
                    [
                        "chatFontSize",
                        "terminalTheme",
                        "language",
                        "sendWhileRunning",
                        #[cfg(target_os = "macos")]
                        "dockIcon",
                    ]
                    .map(|name| self.choice_row(name, cx)),
                )
                .when(self.preferences.dock_error, |view| {
                    view.child(
                        label(tr("couldNotUpdateTheDockIconTry"), ty::CONTROL, c.red).ml(px(16.)),
                    )
                }),
        )
    }
}

// Confirm in place. Keeping the trigger's focus handle on Cancel makes
// Escape, Enter and Tab behave the same after mouse and keyboard activation.
#[derive(PartialEq)]
enum ConfirmTarget {
    Account(String),
    Provider(String),
    Access(bool),
}
impl Cala {
    pub(crate) fn has_pending_removal(&self) -> bool {
        self.preferences.confirmation.is_some()
    }
    fn ask_remove(&mut self, target: ConfirmTarget, w: &mut Window, cx: &mut Cx) {
        if self.busy {
            return;
        }
        let trigger = w.focused(cx).unwrap_or_else(|| cx.focus_handle());
        self.error.clear();
        self.preferences.confirmation = Some((target, trigger));
    }
    pub(crate) fn cancel_removal(&mut self, w: &mut Window, cx: &mut Cx) {
        if !self.busy
            && let Some((_, trigger)) = self.preferences.confirmation.take()
        {
            trigger.focus(w, cx)
        }
    }
    fn confirmation(&self, target: &ConfirmTarget) -> Option<&FocusHandle> {
        self.preferences
            .confirmation
            .as_ref()
            .filter(|(r, _)| r == target)
            .map(|(_, trigger)| trigger)
    }
    fn confirm_actions(
        &self,
        id: &'static str,
        trigger: &FocusHandle,
        caption: String,
        cx: &Cx,
        submit: impl Fn(&mut Self, &mut Window, &mut Cx) + 'static,
    ) -> Div {
        let c = self.setup_or_workspace_colors();
        let busy = self.busy;
        row()
            .gap(px(8.))
            .justify_end()
            .flex_none()
            .child(
                button(id, tr("cancelEdit"), false, c, cx, Self::cancel_removal)
                    .track_focus(&trigger.clone().tab_stop(!busy))
                    .when(busy, |v| v.cursor_default().opacity(0.48))
                    .when(self.account_removing(), |v| {
                        v.border_color(transparent_black())
                    }),
            )
            .child(
                action("confirm-remove", cx, submit)
                    .when(busy, |v| v.tab_stop(false).cursor_default().opacity(0.48))
                    .aria_label(caption.clone())
                    .h(px(32.))
                    .px(px(10.))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(c.red.opacity(0.45))
                    .hover(move |v| v.bg(c.red.opacity(0.08)))
                    .child(label(caption, ty::CONTROL_ACTION, c.red)),
            )
    }
}
impl Cala {
    pub(crate) fn switch_host_view(&self, host: String, cx: &Cx) -> Stateful<Div> {
        self.agent_confirmation(
            tr("discardUnsavedChanges"),
            "keepEditing",
            "discardSwitch",
            action("discard", cx, move |a, w, cx| a.switch_host(&host, w, cx)),
            cx,
        )
    }
    pub(crate) fn remove_agent_view(&self, id: String, cx: &Cx) -> Stateful<Div> {
        let name = self.installed_agent(&id).s("name");
        self.agent_confirmation(
            format!("{} {name}", tr("remove")),
            "cancelEdit",
            "remove",
            action("delete", cx, move |a, w, cx| {
                let id = id.clone();
                a.mutate(
                    "DELETE",
                    a.setting_path(&format!("agents/registrations/{}", enc(&id))),
                    Value::Null,
                    w,
                    cx,
                    move |a, _, w, cx| {
                        a.dismiss(w, cx);
                        a.preferences.agents.launch.remove(&id);
                        a.refresh_agent_settings(w, cx)
                    },
                );
            }),
            cx,
        )
    }
    fn agent_confirmation(
        &self,
        title: String,
        cancel: &str,
        confirm: &str,
        submit: Stateful<Div>,
        cx: &Cx,
    ) -> Stateful<Div> {
        let c = self.colors;
        let busy = self.busy;
        let Colors {
            accent: fill, ink, ..
        } = c.neutral_action();
        dialog("agent-confirmation", 300., c)
            .rounded(px(16.))
            .p(px(24.))
            .bg(c.card)
            .border_color(c.seam)
            .gap(px(24.))
            .shadow(vec![BoxShadow {
                inset: false,
                color: gpui::black().opacity(0.2),
                offset: point(px(0.), px(20.)),
                blur_radius: px(60.),
                spread_radius: px(0.),
            }])
            .child(label(title, ty::DIALOG_TEXT, c.text).whitespace_normal())
            .when(!self.error.is_empty(), |v| {
                v.child(label(self.error.clone(), ty::BODY, c.red).whitespace_normal())
            })
            .child(
                row()
                    .gap(px(12.))
                    .flex_wrap()
                    .child(
                        action("cancel", cx, Self::back)
                            .aria_label(tr(cancel))
                            .h(px(38.))
                            .px(px(16.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(c.seam)
                            .hover(move |v| v.bg(c.weak))
                            .when(busy, |v| v.cursor_default().opacity(0.45).tab_stop(false))
                            .child(label(tr(cancel), ty::CONTROL, c.text)),
                    )
                    .child(
                        submit
                            .aria_label(tr(confirm))
                            .h(px(38.))
                            .border_1()
                            .border_color(transparent_black())
                            .min_w(px(60.))
                            .px(px(16.))
                            .justify_center()
                            .rounded(px(8.))
                            .bg(fill)
                            .hover(move |v| v.bg(c.selected))
                            .when(busy, |v| {
                                v.tab_stop(false).cursor_default().opacity(0.45).child(icon(
                                    "loader-circle",
                                    16.,
                                    ink,
                                ))
                            })
                            .when(!busy, |v| v.child(label(tr(confirm), ty::ACTION, ink))),
                    ),
            )
    }
}
