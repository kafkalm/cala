//! Sidebar scopes and local project organization. Group IDs (not names) own
//! membership, so two groups can share a title or icon.
use super::*;

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Group {
    Folder {
        id: String,
        name: String,
        icon: String,
    },
    Old(String),
}
impl Group {
    fn id(&self) -> &str {
        match self {
            Self::Folder { id, .. } | Self::Old(id) => id,
        }
    }
    fn name(&self) -> &str {
        match self {
            Self::Folder { name, .. } | Self::Old(name) => name,
        }
    }
    fn symbol(&self, collapsed: bool, c: Colors) -> Div {
        if let Self::Folder { icon, .. } = self
            && icon != "📁"
        {
            return label(icon.clone(), ty::LARGE, c.text);
        }
        div().size(px(16.)).child(icon(
            if collapsed {
                "folder@1.7"
            } else {
                "folder-open@1.7"
            },
            16.,
            c.accent,
        ))
    }
}

struct Move {
    project: String,
    previous: String,
    message: String,
    at: std::time::Instant,
}
#[derive(Default)]
pub(crate) struct Navigation {
    notice: Option<Move>,
    hover: Option<Peek>,
    more: bool,
    selected: Option<usize>,
    space_error: bool,
    scroll: ScrollHandle,
    menu_scroll: ScrollHandle,
    // Remember how the move was confirmed until the destination row receives focus.
    reveal: Option<(String, bool)>,
    pub(crate) position: Point<Pixels>,
}
#[derive(Clone)]
struct Drag {
    project: String,
    name: String,
    c: Colors,
}
impl Render for Drag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        row()
            .h(px(36.))
            .px(px(12.))
            .max_w(px(220.))
            .rounded(px(8.))
            .shadow_sm()
            .bg(self.c.card)
            .gap(px(8.))
            .child(icon("folder", 16., self.c.accent))
            .child(label(self.name.clone(), ty::BODY, self.c.text).truncate())
    }
}

impl Preferences {
    fn folders(&self) -> &[Group] {
        self.groups.get(&self.space).map_or(&[], Vec::as_slice)
    }
    fn group(&self, id: &str) -> &str {
        self.group_of.get(id).map_or("", String::as_str)
    }
}
impl Cala {
    pub(crate) fn navigation_state(&self, state: &mut Value) {
        let groups = self.prefs.folders();
        state["groups"] = json!(groups.len());
        state["collapsed"] = json!(
            groups
                .iter()
                .filter(|g| self.prefs.collapsed.contains(g.id()))
                .count()
        );
        state["grouped"] = json!(
            self.prefs
                .group_of
                .values()
                .filter(|id| groups.iter().any(|g| g.id() == *id))
                .count()
        );
        state["notice"] = json!(self.navigation.notice.is_some());
        state["move"] = json!(matches!(self.panel, Some(Panel::Project(_))));
        state["submenu"] =
            json!(self.navigation.more && matches!(self.panel, Some(Panel::Project(_))));
        state["peek"] =
            json!(self.navigation.hover.as_ref().is_some_and(|h| h.ready) && self.panel.is_none());
        state["rail"] = json!(self.prefs.compact);
        state["spaces"] = json!(self.spaces.items().len());
        state["switcher"] = json!(self.panel == Some(Panel::Spaces));
        state["projects"] = json!(self.board.data["projects"].items().len());
        state["personal"] = json!(self.prefs.space == "personal");
        state["scoped"] = json!(!self.prefs.project.is_empty())
    }
    pub(crate) fn create_group(
        &mut self,
        name: String,
        icon: String,
        project: &str,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let id = uuid::Uuid::new_v4().to_string();
        self.prefs
            .groups
            .entry(self.prefs.space.clone())
            .or_default()
            .push(Group::Folder {
                id: id.clone(),
                name,
                icon,
            });
        if project.is_empty() {
            self.prefs.save()
        } else {
            self.move_project(project, &id, false, w, cx)
        }
    }
    fn move_project(&mut self, project: &str, dest: &str, undo: bool, w: &mut Window, cx: &mut Cx) {
        if self.panel.is_some() {
            self.dismiss(w, cx)
        }
        let prev = self.prefs.group(project).to_owned();
        if dest == prev {
            return;
        }
        if dest.is_empty() {
            self.prefs.group_of.remove(project);
        } else {
            self.prefs.group_of.insert(project.into(), dest.into());
            self.prefs.collapsed.remove(dest);
        }
        self.prefs.save();
        self.navigation.reveal = Some((project.to_owned(), w.last_input_was_keyboard()));
        self.navigation.notice = None;
        self.focus.focus(w, cx);
        if !undo {
            let group = self.prefs.folders().iter().find(|g| g.id() == dest);
            let message = group.map_or_else(
                || tr("movedOut"),
                |g| tr("movedToGroup").replace("{name}", g.name()),
            );
            let at = std::time::Instant::now();
            self.navigation.notice = Some(Move {
                project: project.into(),
                previous: prev,
                message,
                at,
            });
            cx.spawn(async move |weak, cx| {
                cx.background_executor().timer(Duration::from_secs(8)).await;
                let _ = weak.update(cx, |a, cx| {
                    if a.navigation.notice.as_ref().is_some_and(|m| m.at == at) {
                        a.navigation.notice = None;
                        cx.notify()
                    }
                });
            })
            .detach()
        }
        cx.notify()
    }
    pub(crate) fn move_notice(&self, cx: &Cx) -> Option<Div> {
        let notice = self.navigation.notice.as_ref()?;
        let c = self.colors;
        let rail = self.prefs.compact;
        Some(
            row()
                .flex_none()
                .h(px(40.))
                .mt(px(8.))
                .mb(px(8.))
                .gap(px(4.))
                .rounded(px(10.))
                .border_1()
                .border_color(c.line)
                .bg(c.surface)
                .when(!rail, |v| {
                    v.pl(px(10.)).pr(px(4.)).child(
                        label(notice.message.clone(), ty::CONTROL, c.text)
                            .flex_1()
                            .truncate(),
                    )
                })
                .child(
                    action("undo-group", cx, |a, w, cx| {
                        if let Some(m) = a.navigation.notice.take() {
                            a.move_project(&m.project, &m.previous, true, w, cx)
                        }
                    })
                    .when(!rail, |v| v.px(px(8.)))
                    .when(rail, |v| v.flex_1())
                    .h(px(30.))
                    .justify_center()
                    .rounded(px(6.))
                    .hover(move |s| s.bg(c.selected))
                    .child(label(
                        tr("undoMove"),
                        ty::CONTROL_ACTION,
                        c.accent,
                    )),
                ),
        )
    }
    pub(crate) fn space_list(&self, w: &Window, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let width = f32::from(self.popup.trigger.size.width).max(if self.prefs.compact {
            138.
        } else {
            190.
        });
        let mut list = popup("space-list", width, c)
            .role(gpui::Role::Menu)
            .aria_label(tr("spaceLabel"))
            .max_w(px(width))
            .p(px(4.))
            .gap_0()
            .rounded(px(10.))
            .max_h((w.viewport_size().height - px(118.)).min(px(390.)))
            .overflow_y_scroll()
            .track_scroll(&self.navigation.menu_scroll);
        for (i, space) in self.spaces.items().iter().enumerate() {
            let id = space.s("id").to_owned();
            let current = id == self.prefs.space;
            list = list.child(
                action(("space", i), cx, move |a, w, cx| {
                    a.change_space(id.clone(), w, cx)
                })
                .role(gpui::Role::MenuItem)
                .aria_label(space.s("name").to_owned())
                .h(px(38.))
                .flex_none()
                .px(px(10.))
                .gap(px(10.))
                .rounded(px(6.))
                .when(current, |v| v.bg(c.selected))
                .when(self.navigation.selected == Some(i), |v| {
                    v.bg(c.selected).shadow(c.focus_ring(1., 1.))
                })
                .hover(move |s| s.bg(c.selected))
                .child(
                    div()
                        .min_w(px(18.))
                        .flex_none()
                        .typography(ty::SPACE_ICON)
                        .text_color(c.text)
                        .text_center()
                        .child(first(space.s("icon"), "🏝️").to_owned()),
                )
                .child(
                    label(space.s("name").to_string(), ty::MENU_OPTION, c.text)
                        .flex_1()
                        .truncate(),
                )
                .when(current, |v| v.child(icon("check", 15., c.text))),
            )
        }
        list.child(separator(c).mt(px(4.)))
            .child(
                action("new-space", cx, |a, w, cx| {
                    a.show_form(forms::Kind::Space, w, cx)
                })
                .role(gpui::Role::MenuItem)
                .aria_label(tr("newSpace"))
                .h(px(38.))
                .flex_none()
                .px(px(10.))
                .pt(px(2.))
                .gap(px(10.))
                .hover(move |s| s.bg(c.selected))
                .when(
                    self.navigation.selected == Some(self.spaces.items().len()),
                    |v| v.bg(c.selected).shadow(c.focus_ring(1., 1.)),
                )
                .child(icon("plus", 18., c.sub))
                .child(label(tr("newSpace"), ty::MENU_OPTION, c.sub).flex_1()),
            )
            .when(self.navigation.space_error, |v| {
                v.child(label(tr("connectionFailed"), ty::CONTROL, c.red).p(px(8.)))
            })
    }
    pub(crate) fn open_spaces(&mut self, w: &mut Window, cx: &mut Cx) {
        self.navigation.selected = None;
        self.navigation.menu_scroll = Default::default();
        if let Some(i) = self
            .spaces
            .items()
            .iter()
            .position(|s| s.s("id") == self.prefs.space)
        {
            self.navigation.menu_scroll.scroll_to_item(i)
        }
        self.navigation.space_error = false;
        self.show(Panel::Spaces, w, cx);
        self.latest_job(
            "space-list",
            w,
            cx,
            |core| core.spaces(),
            move |a, result, _, cx| {
                if a.panel != Some(Panel::Spaces) {
                    return;
                }
                if let Ok(items) = result {
                    // A new peer may insert rows above the keyboard highlight.
                    // Preserve the selected id, including the trailing create action.
                    if let Some(i) = a.navigation.selected {
                        a.navigation.selected = match a.spaces.items().get(i) {
                            Some(old) => {
                                items.items().iter().position(|s| s.s("id") == old.s("id"))
                            }
                            None => Some(items.items().len()),
                        };
                        if let Some(i) = a.navigation.selected {
                            a.navigation.menu_scroll.scroll_to_item(i);
                        }
                    }
                    a.spaces = items;
                } else {
                    a.navigation.space_error = true;
                }
                cx.notify()
            },
        );
    }
    pub(crate) fn project_menu(
        &mut self,
        id: &str,
        at: Point<Pixels>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        self.navigation.more = false;
        self.navigation.selected = None;
        self.navigation.hover = None;
        self.navigation.position = at;
        self.navigation.menu_scroll = Default::default();
        self.show(Panel::Project(id.into()), w, cx)
    }
    fn preview_focused_project(&mut self, id: &str, row: &ProjectTarget) {
        if self.prefs.compact || self.board.counts.get(id).is_some_and(|n| n.badges() > 0) {
            self.navigation.hover = Some(Peek {
                id: id.to_owned(),
                name: row.name.clone(),
                anchor: row.bounds.clone(),
                start: std::time::Instant::now(),
                ready: true,
                keyboard: true,
            });
        }
    }
    // An item can move between groups, so keep the focus handle and
    // anchor keyed by project, independently of its current container.
    pub(crate) fn project_target(
        &self,
        id: &str,
        name: &str,
        w: &mut Window,
        cx: &mut Cx,
    ) -> ProjectTarget {
        let parent = cx.weak_entity();
        let state = w.use_keyed_state(
            format!("sidebar-row-{id}"),
            cx,
            |w, cx: &mut Context<ProjectTarget>| {
                let handle = cx.focus_handle().tab_stop(true);
                let key = id.to_owned();
                let weak = parent.clone();
                cx.on_focus(&handle, w, move |row, w, cx| {
                    if key.is_empty() || !w.last_input_was_keyboard() {
                        return;
                    }
                    let _ = weak.update(cx, |a, cx| {
                        a.preview_focused_project(&key, row);
                        cx.notify()
                    });
                })
                .detach();
                let key = id.to_owned();
                cx.on_blur(&handle, w, move |_, _, cx| {
                    let _ = parent.update(cx, |a, cx| {
                        if a.navigation
                            .hover
                            .as_ref()
                            .is_some_and(|p| p.keyboard && p.id == key)
                        {
                            a.navigation.hover = None;
                        }
                        cx.notify()
                    });
                })
                .detach();
                ProjectTarget {
                    handle,
                    name: name.to_owned(),
                    bounds: Default::default(),
                }
            },
        );
        if state.read(cx).name != name {
            state.update(cx, |row, _| name.clone_into(&mut row.name))
        }
        state.read(cx).clone()
    }
    pub(crate) fn enable_project(
        &self,
        entry: Stateful<Div>,
        id: &str,
        name: &str,
        target: ProjectTarget,
        cx: &Cx,
    ) -> Stateful<Div> {
        if id.is_empty() {
            return entry;
        }
        let c = self.colors;
        let key = id.to_owned();
        let scroll = self.navigation.scroll.clone();
        let drag = Drag {
            project: key.clone(),
            name: name.to_owned(),
            c,
        };
        let reveal = self
            .navigation
            .reveal
            .as_ref()
            .filter(|(project, _)| project == id)
            .cloned();
        let anchor = target.bounds.clone();
        let shortcut = key.clone();
        let parent = cx.weak_entity();
        self.preview_on_hover(entry, id, name, target.bounds.clone(), cx)
            .child(
                canvas(
                    move |bounds, w, cx| {
                        target.bounds.set(bounds);
                        let Some((moved, keyboard)) = reveal else {
                            return;
                        };
                        // A group change remounts this row. Focus only after its
                        // new bounds are available, even if the window is inactive.
                        w.defer(cx, move |w, cx| {
                            let _ = parent.update(cx, |a, cx| {
                                if a.navigation
                                    .reveal
                                    .take_if(|(id, _)| *id == moved)
                                    .is_none()
                                {
                                    return;
                                }
                                let view = scroll.bounds();
                                let dy = if bounds.top() < view.top() {
                                    view.top() - bounds.top()
                                } else if bounds.bottom() > view.bottom() {
                                    view.bottom() - bounds.bottom()
                                } else {
                                    px(0.)
                                };
                                scroll.set_offset(scroll.offset() + point(px(0.), dy));
                                target.handle.focus(w, cx);
                                if keyboard {
                                    a.preview_focused_project(&moved, &target);
                                }
                                cx.notify();
                            });
                        });
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .on_key_down(cx.listener(move |a, e: &KeyDownEvent, w, cx| {
                if a.panel.is_none() && e.keystroke.key == "f10" && e.keystroke.modifiers.shift {
                    cx.stop_propagation();
                    w.prevent_default();
                    a.project_menu(&shortcut, anchor.get().bottom_left(), w, cx)
                }
            }))
            .on_drag(drag, |d, _, _, cx| cx.new(|_| d.clone()))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |a, e: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    a.project_menu(&key, e.position, w, cx)
                }),
            )
    }
    fn show_members(&mut self, on: bool, cx: &mut Cx) {
        self.navigation.more = on;
        self.navigation.selected = None;
        cx.notify()
    }
    pub(crate) fn move_menu(&self, id: &str, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let size = w.viewport_size();
        let x = self
            .navigation
            .position
            .x
            .min(size.width - px(216.))
            .max(px(8.));
        let y = self
            .navigation
            .position
            .y
            .min(size.height - px(82.))
            .max(px(8.));
        let item = |key: &'static str| {
            action(key, cx, move |a, w, cx| {
                a.choose_project(if key == "moveToGroup" { 0 } else { 1 }, w, cx)
            })
            .h(px(32.))
            .px(px(8.))
            .gap(px(8.))
            .rounded(px(7.))
            .hover(move |s| s.bg(c.selected))
            .child(label(tr(key), ty::BODY, c.text).flex_1())
        };
        let nav = &self.navigation;
        let mut layer = div().absolute().inset_0().child(
            popup("project-actions", 208., c)
                .absolute()
                .left(x)
                .top(y)
                .p(px(4.))
                .gap_0()
                .child(
                    item("moveToGroup")
                        .when(!nav.more && nav.selected == Some(0), |v| v.bg(c.selected))
                        .on_hover(cx.listener(|a, hover, _, cx| {
                            if *hover {
                                a.show_members(true, cx)
                            }
                        }))
                        .child(icon("chevron-right", 14., c.text)),
                )
                .child(
                    item("projectSettings")
                        .when(!nav.more && nav.selected == Some(1), |v| v.bg(c.selected))
                        .on_hover(cx.listener(|a, hover, _, cx| {
                            if *hover {
                                a.show_members(false, cx)
                            }
                        })),
                ),
        );
        if nav.more {
            let groups = self.prefs.folders();
            let current = self.prefs.group(id);
            let extra = 1 + usize::from(!current.is_empty());
            let h = (px(10. + 32. * (groups.len() + extra) as f32))
                .min(px(384.))
                .min(size.height - px(16.));
            let mut menu = popup("group-options", 208., c)
                .absolute()
                .left(if x + px(427.) > size.width {
                    (x - px(212.)).max(px(8.))
                } else {
                    x + px(208.)
                })
                .top((y + px(5.)).min(size.height - h - px(8.)).max(px(8.)))
                .p(px(4.))
                .gap_0()
                .max_h(h)
                .overflow_y_scroll()
                .track_scroll(&nav.menu_scroll);
            for i in 0..groups.len() + extra {
                let mut option = action(("group-option", i), cx, move |a, w, cx| {
                    a.choose_destination(i, w, cx)
                })
                .h(px(32.))
                .flex_none()
                .rounded(px(7.))
                .px(px(8.))
                .gap(px(8.))
                .hover(move |s| s.bg(c.selected))
                .when(nav.selected == Some(i), |v| {
                    v.bg(c.selected).border_1().border_color(c.text)
                });
                if let Some(group) = groups.get(i) {
                    option = option
                        .child(group.symbol(true, c))
                        .child(
                            label(group.name().to_owned(), ty::BODY, c.text)
                                .flex_1()
                                .truncate(),
                        )
                        .when(group.id() == current, |v| {
                            v.child(icon("check", 14., c.text))
                        });
                } else if i + 1 == groups.len() + extra {
                    option = option.child(icon("plus", 14., c.text)).child(label(
                        tr("newProjectGroup") + "…",
                        ty::BODY,
                        c.text,
                    ))
                } else {
                    option = option.child(label(tr("removeFromGroup"), ty::BODY, c.text))
                }
                menu = menu.child(option)
            }
            layer = layer.child(menu)
        }
        layer
    }
    fn choose_project(&mut self, i: usize, w: &mut Window, cx: &mut Cx) {
        let Some(Panel::Project(id)) = self.panel.clone() else {
            return;
        };
        if i == 0 {
            self.show_members(true, cx)
        } else {
            self.open_project_settings(&id, 0, w, cx)
        }
    }
    fn choose_destination(&mut self, i: usize, w: &mut Window, cx: &mut Cx) {
        let Some(Panel::Project(id)) = self.panel.clone() else {
            return;
        };
        let groups = self.prefs.folders();
        if let Some(group) = groups.get(i) {
            let destination = group.id().to_owned();
            self.move_project(&id, &destination, false, w, cx)
        } else if !self.prefs.group(&id).is_empty() && i == groups.len() {
            self.move_project(&id, "", false, w, cx)
        } else {
            self.form_for(forms::Kind::Group, &id, w, cx)
        }
    }
    pub(crate) fn project_key(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Cx) -> bool {
        if self.popup.emoji.is_some() {
            return false;
        }
        let key = k.key.as_str();
        if self.panel.is_none()
            && key == "escape"
            && self.navigation.hover.as_ref().is_some_and(|p| p.keyboard)
        {
            self.navigation.hover = None;
            return true;
        }
        let spaces = self.panel == Some(Panel::Spaces);
        if !spaces && !matches!(self.panel, Some(Panel::Project(_))) {
            return false;
        }
        let child = !spaces && self.navigation.more;
        let len = if spaces {
            self.spaces.items().len() + 1
        } else if let Some(Panel::Project(id)) = &self.panel
            && child
        {
            self.prefs.folders().len() + 1 + usize::from(!self.prefs.group(id).is_empty())
        } else {
            2
        };
        match key {
            "escape" | "left" if child => {
                self.show_members(false, cx);
                self.navigation.selected = Some(0)
            }
            "right" if !spaces && !child && self.navigation.selected.unwrap_or(0) == 0 => {
                self.show_members(true, cx);
                self.navigation.selected = Some(0)
            }
            "up" | "down" | "home" | "end" => {
                let current = self.navigation.selected;
                let i = match key {
                    "home" => 0,
                    "end" => len - 1,
                    "up" => (current.unwrap_or(0) + len - 1) % len,
                    _ => current.map_or(0, |i| (i + 1) % len),
                };
                self.navigation.selected = Some(i);
                self.navigation.menu_scroll.scroll_to_item(i)
            }
            "enter" | "space" => {
                let i = self.navigation.selected.unwrap_or(0);
                if spaces {
                    if let Some(space) = self.spaces.items().get(i) {
                        self.change_space(space.s("id").to_owned(), w, cx)
                    } else {
                        self.show_form(forms::Kind::Space, w, cx)
                    }
                } else if child {
                    self.choose_destination(i, w, cx)
                } else {
                    self.choose_project(i, w, cx)
                }
            }
            _ => return false,
        }
        true
    }
}

pub(crate) fn badge(count: usize) -> String {
    if count > 99 {
        "99+".into()
    } else {
        count.to_string()
    }
}
pub(crate) fn badges(counts: Counts, c: Colors) -> Div {
    let unread_ink = rgb(if c.dark { 0x7ab3ff } else { 0x375fa1 }).into();
    let flags = [
        (
            counts.attention,
            Some("diamond"),
            c.attention,
            c.attention.opacity(0.12),
        ),
        (
            counts.active,
            Some("project-working"),
            c.info,
            c.info.opacity(0.11),
        ),
        (
            counts.unread,
            None,
            unread_ink,
            c.unread_dot().opacity(if c.dark { 0.16 } else { 0.12 }),
        ),
        (counts.merge, Some("git-branch"), c.sub, c.selected),
    ]
    .into_iter()
    .filter(|x| x.0 > 0)
    .map(|(n, symbol, color, background)| {
        row()
            .flex_none()
            .w(px(38.))
            .h(px(19.))
            .rounded(px(6.))
            .justify_center()
            .gap(px(3.))
            .bg(background)
            .child(match symbol {
                Some(name) => icon(name, 11., color).into_any_element(),
                None => row()
                    .w(px(11.))
                    .justify_center()
                    .child(unread_dot(c, 6.))
                    .into_any_element(),
            })
            .child(label(badge(n), ty::PROJECT_COUNT, color).font_features(tabular_numbers()))
    });
    // In a narrow group, shrink the title indent before the four badges.
    row()
        .w_full()
        .child(div().w(px(26.)))
        .child(row().flex_none().gap(px(3.)).children(flags))
}
pub(crate) fn indicator(counts: Counts, c: Colors) -> Div {
    div()
        .absolute()
        .right(px(5.))
        .top(px(4.))
        .size(px(7.))
        .rounded_full()
        .bg(if counts.attention > 0 {
            c.attention
        } else if counts.unread > 0 {
            c.unread_dot()
        } else if counts.active > 0 {
            c.work
        } else {
            transparent_black()
        })
}
impl Cala {
    pub(crate) fn select_project_row(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        self.navigation.hover = None;
        if matches!(self.page, Page::Archive | Page::Stats) {
            self.prefs.project = id.into();
            self.prefs.save_in_background(cx);
            self.go(self.page, w, cx);
            self.filter_project()
        } else {
            self.project(id, w, cx)
        }
    }
    fn project_entry(&self, id: &str, w: &mut Window, cx: &mut Cx) -> Stateful<Div> {
        let project = self.board.project(id);
        let inspiration = id == self.space().s("inspiration_id");
        let name = if inspiration {
            tr("inspiration")
        } else if !project.s("hostId").is_empty() && !project.s("deviceName").is_empty() {
            format!("{} · {}", project.s("name"), project.s("deviceName"))
        } else {
            project.s("name").to_owned()
        };
        let symbol = if inspiration && matches!(project.s("icon"), "" | "💡") {
            "lightbulb"
        } else {
            first(project.s("icon"), "📁")
        };
        self.project_item(
            id,
            &name,
            symbol,
            self.board.counts.get(id).copied().unwrap_or_default(),
            w,
            cx,
        )
    }
    pub(crate) fn project_tree(&self, w: &mut Window, cx: &mut Cx) -> Stateful<Div> {
        let c = self.colors;
        let rail = self.prefs.compact;
        let mut tree = col()
            .id("project-list")
            .flex_1()
            .track_scroll(&self.navigation.scroll)
            .min_h_0()
            .overflow_y_scroll()
            .gap(px(if rail { 0. } else { 2. }))
            .child(self.project_item(
                "",
                &tr("allProjects"),
                "layout-grid",
                self.board.total,
                w,
                cx,
            ));
        let inspiration = self.space().s("inspiration_id");
        let mut by_group: HashMap<&str, Vec<&str>> = HashMap::new();
        if !inspiration.is_empty() {
            let group = self.prefs.group(inspiration);
            if group.is_empty() {
                tree = tree.child(self.project_entry(inspiration, w, cx))
            } else {
                by_group.entry(group).or_default().push(inspiration)
            }
        }
        for project in self.board.data["projects"].items() {
            let id = project.s("id");
            if id != inspiration {
                by_group.entry(self.prefs.group(id)).or_default().push(id)
            }
        }
        for group in self.prefs.folders() {
            let members = by_group.remove(group.id()).unwrap_or_default();
            let collapsed = self.prefs.collapsed.contains(group.id());
            let selected = collapsed
                && matches!(self.page, Page::Board | Page::Archive | Page::Stats)
                && self.prefs.group(&self.prefs.project) == group.id();
            let mut counts = Counts::default();
            if collapsed {
                for id in &members {
                    if let Some(n) = self.board.counts.get(*id) {
                        counts.attention += n.attention;
                        counts.active += n.active;
                        counts.merge += n.merge;
                        counts.unread += n.unread;
                    }
                }
            }
            let target = group.id().to_owned();
            let key = target.clone();
            let active = counts.badges() > 0;
            let heading = action(format!("group-{target}"), cx, move |a, _, _| {
                if !a.prefs.collapsed.remove(&key) {
                    a.prefs.collapsed.insert(key.clone());
                }
                a.prefs.save()
            })
            .relative()
            .rounded(px(8.))
            .flex_col()
            .items_start()
            .justify_center()
            .flex_none()
            .h(px(if !rail && active { 61. } else { 38. }))
            .gap(px(4.))
            .px(px(if rail { 0. } else { 6. }))
            .when(selected, |v| v.bg(c.selected))
            .hover(move |s| s.bg(c.selected))
            .drag_over::<Drag>(move |s, _, _, _| {
                s.bg(c.accent.opacity(0.18))
                    .border_1()
                    .border_color(c.accent)
            })
            .on_drop(cx.listener(move |a, drag: &Drag, w, cx| {
                a.move_project(&drag.project, &target, false, w, cx)
            }))
            .child(
                row()
                    .w_full()
                    .h(px(22.))
                    .gap(px(8.))
                    .when(rail, |v| v.justify_center())
                    .child(group.symbol(collapsed, c))
                    .when(!rail, |v| {
                        v.child(
                            label(group.name().to_owned(), ty::BODY_VALUE, c.text)
                                .flex_1()
                                .truncate(),
                        )
                        .child(icon(
                            if collapsed {
                                "chevron-right"
                            } else {
                                "chevron-down"
                            },
                            14.,
                            c.sub,
                        ))
                    }),
            )
            .when(!rail && active, |v| v.child(badges(counts, c)))
            .when(rail && active, |v| v.child(indicator(counts, c)));
            let mut area = col()
                .flex_none()
                .rounded(px(11.))
                .bg(c.text.opacity(0.038))
                .p(px(4.))
                .my(px(6.))
                .child(heading);
            if !collapsed {
                area = area.children(members.into_iter().map(|id| {
                    self.project_entry(id, w, cx)
                        .when(!rail, |v| v.pl(px(20.)).pr(px(6.)))
                }))
            }
            tree = tree.child(area)
        }
        if !rail {
            tree = tree
                .child(
                    action("new-group", cx, |a, w, cx| {
                        a.show_form(forms::Kind::Group, w, cx)
                    })
                    .aria_label(tr("newProjectGroup"))
                    .h(px(36.))
                    .flex_none()
                    .px(px(10.))
                    .gap(px(8.))
                    .rounded(px(8.))
                    .hover(move |s| s.bg(c.selected))
                    .child(icon("plus@1.7", 16., c.sub))
                    .child(label(tr("newProjectGroup"), ty::INLINE, c.sub)),
                )
                .child(
                    row()
                        .flex_none()
                        .mt(px(13.))
                        .h(px(30.))
                        .pl(px(10.))
                        .pr(px(4.))
                        .child(label(tr("projects"), ty::BADGE, c.muted).flex_1())
                        .child(
                            tool("new-project", "plus", c, cx, |a, w, cx| {
                                a.show_form(forms::Kind::Project, w, cx)
                            })
                            .tool_label(tr("newProject"))
                            .size(px(30.)),
                        ),
                )
        }
        tree.children(
            by_group
                .remove("")
                .unwrap_or_default()
                .into_iter()
                .map(|key| self.project_entry(key, w, cx)),
        )
    }
}

type ProjectBounds = std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>;
#[derive(Clone)]
pub(crate) struct ProjectTarget {
    pub handle: FocusHandle,
    name: String,
    bounds: ProjectBounds,
}
struct Peek {
    id: String,
    name: String,
    anchor: ProjectBounds,
    keyboard: bool,
    start: std::time::Instant,
    ready: bool,
}

pub(crate) fn git_branch(git: &Value) -> String {
    let mut branch = git.s("target").to_owned();
    if git.yes("local") {
        branch = tr("localBranch").replace("{branch}", &branch)
    }
    branch
}
pub(crate) fn git_detail(git: &Value) -> String {
    let mut label = tr(match git.s("state") {
        "dirty" => "gitDirty",
        "pending" => "gitUnmerged",
        "unpushed" => "gitUnpushed",
        "unknown" => "gitUnknown",
        "merged" => "gitMergedInto",
        _ => "gitUnknown",
    })
    .replace("{branch}", &git_branch(git));
    if git.yes("stale") {
        label.push_str(" · ");
        label.push_str(&tr("cached"));
    }
    label
}
fn preview_row<'a>(board: &'a Board, t: &'a Value) -> Option<(usize, &'a str, String)> {
    let tasks = || {
        board
            .tasks(t.s("id"))
            .filter(|t| t.s("race_state") != "inactive")
    };
    let main = title(t);
    match t.s("status") {
        "needs_you" => {
            let detail = tasks()
                .find(|t| {
                    matches!(
                        status(t),
                        "waiting_for_approval" | "needs_input" | "failed" | "interrupted"
                    )
                })
                .map(|task| {
                    let attention = &task["attention"];
                    if !attention.s("title").is_empty() {
                        return attention.s("title").into();
                    }
                    tr(match status(task) {
                        "failed" => "viewFailure",
                        "interrupted" => "viewInterruption",
                        _ if attention.s("kind") == "unknown" => "pendingVerification",
                        "waiting_for_approval" => "reviewRequest",
                        _ => "answerQuestion",
                    })
                })
                .unwrap_or_default();
            Some((0, main, detail))
        }
        "working" => {
            let detail = tasks()
                .find(|task| status(task) == "running")
                .or_else(|| tasks().next())
                .map(cards::task_summary)
                .unwrap_or_default();
            Some((2, main, detail))
        }
        "done" => {
            let detail = model::pending_git(t).then(|| git_detail(&t["git"]));
            if let Some(task) = tasks().find(|task| unread(task)) {
                Some((
                    1,
                    first(title(task), main),
                    detail.unwrap_or_else(|| tr("unread")),
                ))
            } else {
                detail.map(|text| (3, main, text))
            }
        }
        _ => None,
    }
}
impl Cala {
    fn preview_on_hover(
        &self,
        entry: Stateful<Div>,
        id: &str,
        name: &str,
        anchor: ProjectBounds,
        cx: &Cx,
    ) -> Stateful<Div> {
        let name = name.to_owned();
        if !self.prefs.compact && !self.board.counts.get(id).is_some_and(|n| n.badges() > 0) {
            return entry.tooltip(move |w, cx| {
                gpui_component::tooltip::Tooltip::new(name.clone()).build(w, cx)
            });
        }
        let key = id.to_owned();
        entry.on_hover(cx.listener(move |a, over: &bool, _, cx| {
            if !over || a.panel.is_some() || cx.has_active_drag() {
                if a.navigation
                    .hover
                    .as_ref()
                    .is_some_and(|h| !h.keyboard && h.id == key)
                {
                    a.navigation.hover = None;
                    cx.notify()
                }
                return;
            }
            let start = std::time::Instant::now();
            a.navigation.hover = Some(Peek {
                id: key.clone(),
                name: name.clone(),
                anchor: anchor.clone(),
                keyboard: false,
                start,
                ready: false,
            });
            cx.spawn(async move |weak, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(460))
                    .await;
                let _ = weak.update(cx, |a, cx| {
                    if let Some(h) = &mut a.navigation.hover
                        && h.start == start
                    {
                        h.ready = true;
                        cx.notify()
                    }
                });
            })
            .detach();
        }))
    }
    pub(crate) fn project_peek(&self, w: &Window, cx: &Cx) -> Option<impl IntoElement + 'static> {
        let hover = self.navigation.hover.as_ref()?;
        let at = w.mouse_position();
        let b = hover.anchor.get();
        if !hover.ready
            || self.panel.is_some()
            || cx.has_active_drag()
            || !self.navigation.scroll.bounds().intersects(&b)
            || (!hover.keyboard
                && (!b.contains(&at)
                    || !self.navigation.scroll.bounds().contains(&at)
                    || (!self.prefs.compact
                        && at.x > b.right() - px(64.)
                        && at.y < b.top() + px(36.))))
        {
            return None;
        }
        let c = self.colors;
        let id = hover.id.as_str();
        let counts = self.board.counts.get(id).copied().unwrap_or_default();
        let mut summary = [
            ("boardNeedsYou", counts.attention),
            ("unread", counts.unread),
            ("boardWorking", counts.active),
            ("gitUnmerged", counts.merge),
        ]
        .into_iter()
        .filter(|(_, n)| *n > 0)
        .take(2)
        .map(|(key, n)| format!("{} {n}", tr(key)))
        .collect::<Vec<_>>()
        .join(" · ");
        if summary.is_empty() {
            summary = counts.total.to_string()
        }
        let mut items = Vec::with_capacity(5);
        let mut overflow = 0;
        for t in self.board.data["topics"]
            .items()
            .iter()
            .filter(|t| t.s("project_id") == id)
        {
            if let Some(item) = preview_row(&self.board, t) {
                let n = items.partition_point(|(rank, _, _)| *rank <= item.0);
                items.insert(n, item);
                if items.len() > 4 {
                    items.pop();
                    overflow += 1
                }
            }
        }
        let symbol = first(self.board.project(id).s("icon"), "📁");
        let header = row()
            .h(px(39.))
            .px(px(12.))
            .gap(px(8.))
            .when(!items.is_empty(), |v| v.border_b_1().border_color(c.line))
            .child(label(symbol.to_owned(), ty::ITEM, c.text).flex_none())
            .child(
                label(hover.name.clone(), ty::BODY_TITLE, c.text)
                    .flex_1()
                    .min_w_0(),
            )
            .child(label(summary, ty::META, c.sub).flex_none());
        let card = col()
            .w(px(276.))
            .rounded(px(14.))
            .bg(c.card)
            .border_1()
            .border_color(c.line)
            .shadow_lg()
            .child(header)
            .when(!items.is_empty(), |v| {
                v.child(
                    col()
                        .pt(px(10.))
                        .pb(px(12.))
                        .px(px(12.))
                        .gap(px(8.))
                        .children(items.into_iter().map(|(rank, name, detail)| {
                            let mark = match rank {
                                0 => icon("diamond", 12., c.attention).into_any_element(),
                                1 => unread_dot(c, 6.).into_any_element(),
                                2 => icon("project-working", 12., c.work).into_any_element(),
                                _ => icon("git-branch", 12., c.sub).into_any_element(),
                            };
                            row()
                                .items_start()
                                .gap(px(8.))
                                .child(row().h(px(17.)).w(px(14.)).justify_center().child(mark))
                                .child(
                                    col()
                                        .flex_1()
                                        .gap(px(2.))
                                        .child(label(name.to_owned(), ty::LIST_VALUE, c.text))
                                        .when(!detail.is_empty(), |v| {
                                            v.child(label(detail, ty::LIST_META, c.sub))
                                        }),
                                )
                        })),
                )
            })
            .when(overflow > 0, |v| {
                v.child(
                    label(format!("+{overflow}"), ty::META, c.muted)
                        .pl(px(36.))
                        .pb(px(8.)),
                )
            });
        Some(
            anchored()
                .attach(b, Anchor::TopRight)
                .anchor(Anchor::TopLeft)
                .offset(point(px(10.), px(0.)))
                .snap_to_window_with_margin(px(12.))
                .child(card),
        )
    }
}
