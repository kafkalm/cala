use super::*;
#[derive(Default)]
pub(crate) struct Popup {
    pub(super) return_focus: Option<WeakFocusHandle>,
    pub emoji: Option<emoji::Palette>,
    pub link: Option<links::LinkPreview>,
    pub anchor: Point<Pixels>,
    pub trigger: Bounds<Pixels>,
    pub option: Option<usize>,
    pub alerts: activity::Alerts,
    pub sources: sources::Sources,
    pub changes: changes::Changes,
    pub directory: Option<directory::Directory>,
    pub project_picker: Option<search::ProjectPicker>,
    pub forward: Option<Box<forward::Dialog>>,
    pub expanded_reference: Option<(EntityId, usize)>,
    frost_active: bool,
    pub(super) frost: Option<std::sync::Arc<RenderImage>>,
    pub image: Option<rich::Zoom>,
    pub selection: Option<(Point<Pixels>, rich::Selection)>,
    pub selection_origin: Option<(ElementId, SharedString)>,
}
// Rows and their nested controls share a menu. The innermost target wins.
pub(super) fn context_actions<E: InteractiveElement + ParentElement + Styled>(
    element: E,
    panel: Panel,
    cx: &Cx,
) -> E {
    let bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::default()));
    let capture = bounds.clone();
    let keyboard = panel.clone();
    element
        .relative()
        .child(
            canvas(move |b, _, _| capture.set(b), |_, _, _, _| {})
                .absolute()
                .inset_0(),
        )
        .on_key_down(cx.listener(move |a, e: &KeyDownEvent, w, cx| {
            if e.keystroke.key == "f10" && e.keystroke.modifiers.shift {
                cx.stop_propagation();
                w.prevent_default();
                a.popup.trigger = bounds.get();
                a.show(keyboard.clone(), w, cx)
            }
        }))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |a, e: &MouseDownEvent, w, cx| {
                if gpui_base::TextSelection::has_selection(w, cx)
                    && gpui_base::TextSelection::is_selectable_at(e.position, w, cx)
                {
                    return;
                }
                cx.stop_propagation();
                a.popup.trigger = Bounds::new(e.position, Size::default());
                a.show(panel.clone(), w, cx)
            }),
        )
}

impl Cala {
    pub(crate) fn show(&mut self, panel: Panel, w: &mut Window, cx: &mut Cx) {
        self.error.clear();
        self.popup.link = None;
        if self.panel.is_none() {
            self.popup.return_focus = w.focused(cx).map(|handle| handle.downgrade());
        }
        self.panel = Some(panel.clone());
        self.popup.anchor = w.mouse_position();
        self.panel_focus.focus(w, cx);
        match panel {
            Panel::Topic(_) | Panel::Task(_) | Panel::Git(_) => self.popup.option = None,
            Panel::Notifications => self.popup.alerts = Default::default(),
            Panel::Search => self.open_search(w, cx),
            Panel::Directory(id) => self.open_directory(id, w, cx),
            Panel::Context => self.load_context(w, cx),
            Panel::Resources => self.sample_usage(w, cx),
            Panel::Changes(id) => self.load_changes(&id, w, cx),
            Panel::Sources(id) | Panel::SourceMenu(id) => {
                self.open_sources(id, String::new(), w, cx)
            }
            _ => (),
        }
        cx.notify()
    }
    pub(crate) fn overlay(&self, panel: Panel, w: &mut Window, cx: &mut Cx) -> Stateful<Div> {
        let c = self.colors;
        let shade = click_area("dismiss", cx, Self::back)
            .absolute()
            .inset_0()
            .occlude()
            .justify_center()
            .cursor_default();
        let modal = |v: Stateful<Div>| {
            let tint = if c.dark {
                gpui::black().opacity(0.38)
            } else {
                Hsla::from(rgb(0x222530)).opacity(0.2)
            };
            v.when_some(self.popup.frost.clone(), |v, image| {
                v.child(
                    img(image)
                        .absolute()
                        .inset_0()
                        .size_full()
                        .object_fit(ObjectFit::Cover),
                )
            })
            .child(div().absolute().inset_0().bg(tint))
        };
        match panel {
            Panel::FileMenu => shade.children(self.file_menu(w, cx)),
            Panel::RaceEntries => modal(shade).children(self.race_sheet(w, cx)),
            Panel::FileReview => modal(shade).children(self.file_review(w, cx)),
            Panel::Preference(id) if !id.starts_with("voice:") => {
                shade.child(self.choice_popup(&id, w, cx))
            }
            Panel::Spaces => shade.child(
                anchored()
                    .attach(self.popup.trigger, Anchor::BottomLeft)
                    .anchor(Anchor::TopLeft)
                    .offset(point(px(0.), px(6.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(self.space_list(w, cx)),
            ),
            Panel::Metrics => shade.child(
                anchored()
                    .attach(self.popup.trigger, Anchor::BottomRight)
                    .anchor(Anchor::TopRight)
                    .offset(point(px(0.), px(8.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(self.meter_menu(w, cx)),
            ),
            Panel::Task(ref id) | Panel::Git(ref id) => {
                let whole = matches!(panel, Panel::Git(_));
                let left = whole || self.popup.trigger.size.width == px(0.);
                shade.child(
                    anchored()
                        .attach(
                            self.popup.trigger,
                            if left {
                                Anchor::BottomLeft
                            } else {
                                Anchor::BottomRight
                            },
                        )
                        .anchor(if left {
                            Anchor::TopLeft
                        } else {
                            Anchor::TopRight
                        })
                        .offset(point(px(if whole { -1. } else { 0. }), px(5.)))
                        .snap_to_window_with_margin(px(8.))
                        .child(self.git_menu(id, whole, cx)),
                )
            }
            Panel::Topic(id) => {
                let pointer = self.popup.trigger.size.width == px(0.);
                shade.child(
                    anchored()
                        .attach(
                            self.popup.trigger,
                            if pointer {
                                Anchor::BottomLeft
                            } else {
                                Anchor::BottomRight
                            },
                        )
                        .anchor(if pointer {
                            Anchor::TopLeft
                        } else {
                            Anchor::TopRight
                        })
                        .offset(point(px(0.), px(if pointer { 2. } else { 6. })))
                        .snap_to_window_with_margin(px(8.))
                        .child(self.topic_menu(&id, cx)),
                )
            }
            Panel::BoardMenu => shade.child(
                anchored()
                    .attach(self.popup.trigger, Anchor::BottomRight)
                    .anchor(Anchor::TopRight)
                    .offset(point(px(0.), px(6.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(self.board_menu(cx)),
            ),
            Panel::Project(id) => shade.child(self.move_menu(&id, w, cx)),
            Panel::RadarDialog | Panel::RadarChoice(_) => {
                self.radar_overlay(modal(shade), panel, w, cx)
            }
            Panel::RadarSource(id) => shade.child(
                anchored()
                    .attach(self.popup.trigger, Anchor::BottomRight)
                    .anchor(Anchor::TopRight)
                    .offset(point(px(0.), px(5.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(self.radar_actions(&id, cx)),
            ),
            Panel::RadarHint => shade.child(
                anchored()
                    .attach(self.popup.trigger, Anchor::BottomRight)
                    .anchor(Anchor::TopRight)
                    .offset(point(px(0.), px(5.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(self.radar_popover(cx)),
            ),
            Panel::ExtensionFilters => shade.child(
                anchored()
                    .attach(self.popup.trigger, Anchor::BottomRight)
                    .anchor(Anchor::TopRight)
                    .offset(point(px(0.), px(6.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(self.extension_filters(cx)),
            ),
            Panel::ExtensionInstall => modal(shade).child(self.install_extension_view(w, cx)),
            Panel::Destination(name) => shade.child(
                anchored()
                    .attach(self.popup.trigger, Anchor::BottomLeft)
                    .anchor(Anchor::TopLeft)
                    .offset(point(px(0.), px(5.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(self.channel_picker(name, cx)),
            ),
            Panel::SettingsHosts => shade.child(
                anchored()
                    .attach(self.popup.trigger, Anchor::BottomLeft)
                    .anchor(Anchor::TopLeft)
                    .offset(point(px(0.), px(6.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(self.hosts_view(cx)),
            ),
            Panel::SwitchHost(host) => shade
                .bg(gpui::black().opacity(4. / 15.))
                .child(self.switch_host_view(host, cx)),
            Panel::Access | Panel::Pair | Panel::Invite => {
                modal(shade).child(self.access_view(w, cx))
            }
            Panel::Connector => modal(shade).child(self.connector_dialog(w, cx)),
            Panel::Account => modal(shade).children(self.account_editor(w, cx)),
            Panel::Brand => shade.child(
                anchored()
                    .attach(self.popup.trigger, Anchor::BottomRight)
                    .anchor(Anchor::TopRight)
                    .offset(point(px(0.), px(6.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(self.brand_menu(cx)),
            ),
            Panel::Route(id) => shade.child(
                anchored()
                    .attach(self.popup.trigger, Anchor::BottomRight)
                    .anchor(Anchor::TopRight)
                    .offset(point(px(0.), px(6.)))
                    .snap_to_window_with_margin(px(10.))
                    .child(self.route_view(&id, cx)),
            ),
            Panel::ProjectHistory => {
                modal(shade).child(self.project_history_dialog(w.viewport_size(), cx))
            }
            Panel::SessionDelete => modal(shade).child(self.session_delete_dialog(cx)),
            Panel::Forward => modal(shade).children(
                self.forward_dialog(w, cx)
                    .map(|dialog| Entrance::SessionDialog.reveal(dialog, cx)),
            ),
            Panel::Form if self.form.kind.picker_only() => {
                shade.when_some(self.picker_layer(w, cx), |v, layer| v.child(layer))
            }
            Panel::Form => {
                let dialog = self.form_view(w, cx);
                let dialog = if self.form.kind == forms::Kind::Task {
                    Entrance::SessionDialog.reveal(dialog, cx)
                } else {
                    dialog.into_any_element()
                };
                modal(shade)
                    .child(dialog)
                    .when_some(self.picker_layer(w, cx), |v, layer| v.child(layer))
            }
            Panel::Lightbox => shade
                .when_some(self.popup.frost.clone(), |v, image| {
                    v.child(
                        img(image)
                            .absolute()
                            .inset_0()
                            .size_full()
                            .object_fit(ObjectFit::Fill),
                    )
                })
                .child(self.lightbox(w, cx)),
            Panel::Context => shade.children(
                self.chat
                    .as_ref()
                    .map(|ch| self.context_view(&ch.context, w, cx)),
            ),
            Panel::NewTool => {
                let x = (self.popup.anchor.x - px(191.))
                    .max(px(6.))
                    .min(w.viewport_size().width - px(218.));
                shade.child(
                    popup("open-tool", 208., c)
                        .absolute()
                        .left(x)
                        .top(self.popup.anchor.y + px(23.))
                        .p(px(5.))
                        .rounded(px(9.))
                        .child(self.tool_menu(cx)),
                )
            }
            Panel::RemoveAgent(id) => shade
                .bg(gpui::black().opacity(4. / 15.))
                .child(self.remove_agent_view(id, cx)),
            Panel::Uninstall(service) => shade.child(
                anchored()
                    .attach(self.popup.trigger, Anchor::BottomRight)
                    .anchor(Anchor::TopRight)
                    .offset(point(px(0.), px(6.)))
                    .snap_to_window_with_margin(px(10.))
                    .child(self.uninstall_view(service, cx)),
            ),
            Panel::Discard(document) => {
                let control = |id: &'static str, title: String, color, commit: bool| {
                    action(id, cx, move |a, w, cx| {
                        a.dismiss(w, cx);
                        if commit && let Some(i) = a.document_index(document) {
                            a.finish_close(i, w, cx)
                        } else {
                            a.focus_tool(w, cx)
                        }
                    })
                    .h(px(32.))
                    .px(px(10.))
                    .rounded(px(7.))
                    .hover(move |s| s.bg(c.selected))
                    .aria_label(title.clone())
                    .child(label(title, ty::BODY, color))
                };
                modal(shade).child(
                    dialog("discard-edits", 440., c)
                        .role(gpui::Role::Dialog)
                        .p(px(16.))
                        .rounded(px(16.))
                        .bg(c.card)
                        .child(
                            label(tr("discardUnsavedChanges"), ty::MODAL_TITLE, c.text).m(px(4.)),
                        )
                        .child(
                            row()
                                .mt(px(12.))
                                .gap(px(8.))
                                .justify_end()
                                .child(control("keep", tr("keepEditing"), c.text, false))
                                .child(control("discard", tr("discardEdits"), c.red, true)),
                        ),
                )
            }
            Panel::Directory(_) => modal(shade).child(self.directory_view(w, cx)),
            Panel::Search => shade.child(Entrance::Search.reveal(self.search_view(w, cx), cx)),
            Panel::Changes(id) => modal(shade).child(self.changes_view(&id, w, cx)),
            Panel::Sources(_) => modal(shade).child(self.sources_view(w, cx)),
            Panel::SourceMenu(_) => shade.child(
                anchored()
                    .attach(self.popup.trigger, Anchor::BottomRight)
                    .anchor(Anchor::TopRight)
                    .offset(point(px(0.), px(8.)))
                    .snap_to_window_with_margin(px(12.))
                    .child(self.sources_view(w, cx)),
            ),
            Panel::Notifications => shade.child(self.notifications(w, cx)),
            Panel::StatRange | Panel::StatProjects => shade.child(
                anchored()
                    .attach(self.popup.trigger, Anchor::BottomLeft)
                    .anchor(Anchor::TopLeft)
                    .offset(point(px(0.), px(8.)))
                    .snap_to_window_with_margin(px(12.))
                    .child(self.stat_picker(w, cx)),
            ),
            Panel::Quota => shade.child(
                anchored()
                    .attach(self.popup.trigger, Anchor::TopLeft)
                    .anchor(Anchor::BottomLeft)
                    .offset(point(px(0.), px(-8.)))
                    .snap_to_window_with_margin(px(12.))
                    .child(self.quota_panel(w, cx)),
            ),
            Panel::Resources => shade.child(self.resources(w, cx)),
            Panel::Preference(key) => {
                let anchor = self.popup.anchor;
                let x = (f32::from(anchor.x) - 40.)
                    .min(f32::from(w.viewport_size().width) - 276.)
                    .max(12.);
                let y = f32::from(anchor.y);
                let below = y < f32::from(w.viewport_size().height) * 0.57;
                let mut menu = popup("options", 260., c).absolute().overflow_y_scroll();
                if below {
                    menu = menu
                        .left(px(x))
                        .top(px(y + 10.))
                        .max_h((w.viewport_size().height - px(y + 16.)).max(px(130.)))
                } else {
                    menu = menu
                        .left(px(x))
                        .bottom(w.viewport_size().height - px(y) + px(8.))
                        .max_h(px(y - 16.))
                }
                shade.child(menu.child(self.voice_menu(key.trim_start_matches("voice:"), cx)))
            }
        }
    }
}

// Capture only our last presented GPUI scene, once per modal. The full-size
// buffer dies here. A 1440 x 868 modal retains a 720 x 434 blurred texture.
fn frosted_scene(w: &Window) -> Option<std::sync::Arc<RenderImage>> {
    #[cfg(target_os = "macos")]
    unsafe extern "C" {
        fn cala_transparency() -> bool;
        fn cala_frost(src: *mut u8, width: u32, height: u32, dst: *mut u8, w: u32, h: u32) -> bool;
    }
    #[cfg(target_os = "macos")]
    if !unsafe { cala_transparency() } {
        return None;
    }
    let width = (f32::from(w.viewport_size().width) * 0.5).round() as u32;
    let height = (f32::from(w.viewport_size().height) * 0.5).round() as u32;
    if width < 5 || height < 5 {
        return None;
    }
    #[cfg(not(cala_gtk))]
    let source = w.render_to_image().ok()?;
    #[cfg(target_os = "macos")]
    let target = {
        let mut source = source;
        let mut target = image::RgbaImage::new(width, height);
        if !unsafe {
            cala_frost(
                source.as_mut_ptr(),
                source.width(),
                source.height(),
                target.as_mut_ptr(),
                width,
                height,
            )
        } {
            return None;
        }
        target
    };
    #[cfg(cala_gtk)]
    let target = {
        unsafe extern "C" {
            fn cala_linux_frost(
                parent: *mut std::ffi::c_void,
                dst: *mut u8,
                width: i32,
                height: i32,
            ) -> bool;
        }
        let parent = browser::native_parent(w)?;
        let mut small = image::RgbaImage::new(width, height);
        if !unsafe { cala_linux_frost(parent, small.as_mut_ptr(), width as i32, height as i32) } {
            return None;
        }
        image::imageops::fast_blur(&small, 2.)
    };
    #[cfg(not(any(target_os = "macos", cala_gtk)))]
    let target = {
        let mut small = image::imageops::thumbnail(&source, width, height);
        for p in small.pixels_mut() {
            p.0.swap(0, 2)
        }
        image::imageops::fast_blur(&small, 2.)
    };
    Some(std::sync::Arc::new(RenderImage::new([image::Frame::new(
        target,
    )])))
}
impl Cala {
    pub(crate) fn sync_frost(&mut self, w: &Window, cx: &mut Cx) {
        let active = match self.panel {
            Some(Panel::Form) => !self.form.kind.picker_only(),
            Some(
                Panel::FileReview
                | Panel::Forward
                | Panel::SessionDelete
                | Panel::ProjectHistory
                | Panel::RaceEntries
                | Panel::Account
                | Panel::Lightbox
                | Panel::Access
                | Panel::Invite
                | Panel::Pair
                | Panel::Connector
                | Panel::ExtensionInstall
                | Panel::Changes(_)
                | Panel::Sources(_)
                | Panel::RadarDialog
                | Panel::RadarChoice(_)
                | Panel::Directory(_)
                | Panel::Discard(_),
            ) => true,
            _ => false,
        };
        if active != self.popup.frost_active {
            self.popup.frost_active = active;
            if let Some(old) = self.popup.frost.take() {
                cx.drop_image(old, None)
            }
            if active {
                self.popup.frost = frosted_scene(w)
            }
        }
    }
}
