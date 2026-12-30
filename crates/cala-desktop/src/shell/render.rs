//! Theme and root layout. Board and chat invalidate independently.
use super::*;

pub(super) fn is_dark(theme: &str, w: &Window) -> bool {
    match theme {
        "light" => false,
        "dark" => true,
        _ => matches!(
            w.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
    }
}
impl Cala {
    pub(crate) fn theme(&mut self, theme: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.prefs.theme = theme.into();
        let dark = is_dark(theme, w);
        if dark != self.colors.dark {
            self.begin_theme_change(cx);
        }
        self.colors = Colors::new(dark);
        apply_appearance(dark, w, cx);
        self.prefs.save();
        cx.notify()
    }
}
pub(super) fn apply_appearance(dark: bool, w: &mut Window, cx: &mut Cx) {
    Theme::change(
        if dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
        Some(w),
        cx,
    );
    // An indefinitely blinking caret submits two full frames per second
    // even when the user is reading. Focus, edits and movement restart it.
    let blink = if cx.reduce_motion() {
        gpui_base::input::CursorBlink::steady()
    } else {
        gpui_base::input::CursorBlink::default().with_idle_timeout(Duration::from_secs(6))
    };
    Theme::update(cx, |theme| {
        theme.cursor_blink = blink;
        theme.mono_font_family = MONO.into();
        let colors = Colors::new(dark);
        theme.foreground = colors.text;
        theme.ring = colors.focus();
        theme.input = colors.seam;
        #[cfg(target_os = "macos")]
        {
            unsafe extern "C" {
                fn cala_text_selection(dark: bool) -> u32;
            }
            theme.selection = rgb(unsafe { cala_text_selection(dark) }).into();
        }
        theme.link = rgb(if dark { 0x78b3ff } else { 0x0666d6 }).into();
        theme.link_hover = rgb(if dark { 0xabd1ff } else { 0x004da8 }).into();
        theme.highlight_theme = syntax_theme(dark, true);
    });
    syntax::install(dark, cx);
    style_scrollbars(dark, cx);
}

// Scrolling a session only invalidates its own view. Keep the board live
// (including lane scroll, hover and updates from Core) without laying out
// all the cards on every wheel event over the conversation.
pub(crate) struct BoardLayer(pub(crate) WeakEntity<Cala>);
impl Render for BoardLayer {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.0
            .update(cx, |app, cx| app.board_view(w, cx).w_full())
            .unwrap_or_else(|_| div())
    }
}
pub(crate) struct ChatLayer(pub(crate) WeakEntity<Cala>);
impl Render for ChatLayer {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.0
            .update(cx, |app, cx| app.session_view(w, cx))
            .unwrap_or_else(|_| div().id("session"))
    }
}
impl Render for Cala {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = self.colors;
        // AppKit may resolve its scroller after the window opens, and
        // GPUI can replace the initial theme after resolving system fonts.
        let scroller = if cx.should_auto_hide_scrollbars() {
            gpui_base::ScrollbarMode::Scrolling
        } else {
            gpui_base::ScrollbarMode::Always
        };
        if cx.global::<gpui_base::Theme>().scrollbar.mode() != scroller {
            style_scrollbars(c.dark, cx);
            w.refresh();
        }
        if self.bot && self.assistant.page_changed {
            self.rebuild_bot(cx);
        }
        if self.bot && self.assistant.forms.dirty {
            self.refresh_bot_requests(w, cx)
        }
        // Let the platform choose subpixel rendering on opaque, single-density
        // boards. Blended text and overlays need grayscale coverage.
        #[cfg(target_os = "linux")]
        cx.set_text_rendering_mode(
            if self.page == Page::Board
                && self.panel.is_none()
                && self.chat.is_none()
                && !self.bot
                && w.scale_factor() == 1.
            {
                TextRenderingMode::PlatformDefault
            } else {
                TextRenderingMode::Grayscale
            },
        );
        self.sync_frost(w, cx);
        self.sync_pair(w, cx);
        self.present_history(w, cx);
        self.present_race(w, cx);
        let comparing = self.comparing();
        if let Some(ch) = &mut self.chat {
            ch.sync_parent(&self.board, comparing)
        }
        if !self.global_tools {
            self.sync_session_rail(w, cx);
        }
        self.update_surfaces(cx);
        let owner = cx.weak_entity();
        let mut screen = row()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(c.bg)
            .text_size(px(13.))
            .line_height(px(16.))
            // desktop/src/materials.css applies tabular digits at :root.
            .font_features(tabular_numbers())
            .text_color(c.text)
            .track_focus(&self.focus)
            .capture_any_mouse_down(cx.listener(|a, e: &MouseDownEvent, _, _| {
                if e.button == MouseButton::Left {
                    a.popup.selection_origin = None;
                }
            }))
            .capture_action(cx.listener(|a, _: &gpui_component::input::Copy, w, cx| {
                if a.popup.selection_origin.is_some()
                    && gpui_base::TextSelection::has_selection(w, cx)
                {
                    let text = gpui_base::TextSelection::selected_text(w, cx);
                    if !text.is_empty()
                        && let Some(text) = a.selected_body(&text)
                    {
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                        cx.stop_propagation();
                    }
                }
            }))
            .capture_key_down(cx.listener(|a, e: &KeyDownEvent, w, cx| {
                let k = &e.keystroke;
                if a.repeated_tool_key(e) {
                    w.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                if k.key == "escape" && a.popup.link.as_ref().is_some_and(|p| p.visible) {
                    a.popup.link = None;
                    w.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if a.popup.selection.is_some() && matches!(k.key.as_str(), "escape" | "enter") {
                    if k.key == "enter" {
                        a.copy_selected(cx)
                    } else {
                        a.popup.selection = None
                    }
                    w.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if a.global_tools && a.panel.is_none() {
                    return;
                }
                if (a.bot || a.schedule_open()) && a.bot_choice_key(k, w, cx) {
                    w.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if a.schedule_open() {
                    if k.key == "escape" {
                        if !w.default_prevented() && !a.schedule_composing(w, cx) {
                            a.schedule_back(w, cx);
                        }
                        w.prevent_default();
                        cx.stop_propagation();
                    }
                    return;
                }
                if a.stat_key(k, w, cx) {
                    w.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if a.emoji_key(k, w, cx) {
                    w.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                if k.key == "escape"
                    && (a.cancel_tree_edit(w, cx)
                        || a.clear_explorer_search(w, cx)
                        || a.clear_rail_search(w, cx))
                {
                    w.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                if k.key == "d"
                    && a.prefs.matches_key("dictate", &shortcuts::chord(k))
                    && a.panel.is_none()
                    && (a.bot
                        || a.chat.as_ref().is_some_and(|ch| {
                            (!a.tools_visible() || ch.input.read(cx).focus_handle(cx).is_focused(w))
                                && !ch.input.read(cx).is_composing()
                        }))
                {
                    if !e.is_held {
                        a.voice_down(&k.key, w, cx)
                    }
                    w.prevent_default();
                    cx.stop_propagation();
                }
            }))
            // A session, a dialog and the board have separate occluding hitboxes.
            // Register just once below those layers. Image and file handlers get priority.
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, _, w, _| {
                        w.on_mouse_event(move |e: &MouseDownEvent, phase, w, cx| {
                            if e.button != MouseButton::Right || phase != DispatchPhase::Bubble {
                                return;
                            }
                            let text = gpui_base::TextSelection::selected_text(w, cx);
                            if text.trim().is_empty() {
                                return;
                            }
                            let _ = owner.update(cx, |a, cx| {
                                if matches!(a.panel, Some(Panel::FileMenu | Panel::FileReview)) {
                                    return;
                                }
                                let text = a
                                    .selected_body(&text)
                                    .unwrap_or_else(|| text.trim().to_owned());
                                a.popup.selection = Some((e.position, rich::Selection::Text(text)));
                                cx.stop_propagation();
                                cx.notify()
                            });
                        })
                    },
                )
                .absolute()
                .size(px(0.)),
            )
            .on_modifiers_changed(cx.listener(Self::record_modifier))
            .capture_key_up(cx.listener(|a, e: &KeyUpEvent, _, _| {
                a.held_actions.remove(&e.keystroke.key);
            }))
            .on_key_up(cx.listener(|a, e: &KeyUpEvent, _, cx| a.voice_up(&e.keystroke.key, cx)))
            .on_key_down(cx.listener(Self::shortcuts));
        if !self.sync.connected {
            return screen
                .justify_center()
                .bg(self.connection_backdrop())
                .child(self.connection_view(w, cx));
        }
        if let Page::Setup(step) = self.page {
            self.ensure_backdrop(w, cx);
            screen = screen.child(self.setup(step, w, cx))
        } else {
            self.release_backdrop();
            let side = self
                .sidebar(w, cx)
                .capture_any_mouse_down(cx.listener(|a, _, _, _| a.moved_workspace()));
            let dock = self.bot_space(w);
            let full_bot = self.full_bot();
            let body = if self.global_tools {
                row()
                    .flex_1()
                    .h_full()
                    .child(Entrance::Tools.reveal(self.tools_view(w, cx), cx))
            } else if full_bot {
                self.bot_view(w, cx)
            } else {
                match self.page {
                    Page::Board if self.empty_topic_visible() => self.empty_topic_view(cx),
                    Page::Board
                        if self.session_motion.is_none()
                            && self.main_chat().is_some_and(|ch| ch.full) =>
                    {
                        div().size_full()
                    }
                    Page::Board if self.chat.is_some() || self.panel == Some(Panel::Form) => {
                        div().size_full().child(
                            self.board_layer
                                .clone()
                                .cached(StyleRefinement::default().size_full()),
                        )
                    }
                    Page::Board => self.board_view(w, cx),
                    other => self.page_view(other, w, cx),
                }
            };
            let mut stage = row()
                .relative()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .mr(px(8.))
                .mb(px(8.))
                .rounded(px(18.))
                .bg(c.panel)
                .border_1()
                .border_color(c.line)
                .when(full_bot, |v| v.border_0())
                .when(!full_bot, |v| {
                    v.capture_any_mouse_down(cx.listener(|a, _, _, _| a.moved_workspace()))
                })
                .when(dock > 0., |v| v.mr_0().rounded_r_none().border_r_0())
                .child(body);
            if self.chat.is_some() && !full_bot && !self.global_tools {
                stage = stage.child(self.chat_layer.clone())
            }
            if !full_bot && !self.global_tools {
                if self.session_rail_width() > 0. {
                    stage = stage.child(self.session_rail(w, cx))
                }
                stage = stage.children(self.host_notice())
            }
            let content = col().flex_1().h_full().child(self.toolbar(w, cx)).child(
                row()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .child(stage)
                    .when(dock > 0., |v| {
                        v.child(
                            col()
                                .w(px(dock))
                                .flex_none()
                                .mr(px(8.))
                                .mb(px(8.))
                                .rounded_r(px(18.))
                                .border_l_1()
                                .border_color(c.seam)
                                .overflow_hidden()
                                .child(self.bot_view(w, cx)),
                        )
                    }),
            );
            screen = screen
                .child(side)
                .child(content)
                .children(self.project_peek(w, cx))
                .children(self.brief_panel());
        }
        if let Some(link) = self.link_preview(w, cx) {
            screen = screen.child(link)
        }
        if let Some(panel) = self.panel.clone() {
            use gpui_base::FocusTrapElement;
            let overlay = self.overlay(panel, w, cx);
            screen = screen.child(
                div()
                    .absolute()
                    .inset_0()
                    .child(overlay)
                    .focus_trap("panel-focus", &self.panel_focus),
            )
        }
        if let Some(help) = self.mesh_help(w, cx) {
            screen = screen.child(help);
        }
        if let Some(layer) = self.schedule_layer(w, cx) {
            screen = screen.child(layer)
        }
        if (self.bot || self.schedule_open())
            && let Some(menu) = self.bot_choice_layer(cx)
        {
            screen = screen.child(menu)
        }
        if let Some(menu) = self.goto_picker(w, cx) {
            screen = screen.child(menu)
        }
        if let Some(layer) = self.emoji_view(w, cx) {
            screen = screen.child(layer)
        }
        if !self.error.is_empty()
            && !matches!(
                self.panel,
                Some(
                    Panel::Form
                        | Panel::Forward
                        | Panel::Account
                        | Panel::Connector
                        | Panel::Task(_)
                        | Panel::Git(_)
                        | Panel::RemoveAgent(_)
                )
            )
        {
            screen = screen.child(
                action("alert", cx, |a, _, _| a.error.clear())
                    .absolute()
                    .bottom(px(20.))
                    .left(px(28.))
                    .max_w(px(650.))
                    .rounded(px(10.))
                    .p(px(12.))
                    .shadow_lg()
                    .bg(c.card)
                    .text_color(c.red)
                    .gap(px(10.))
                    .child(self.error.clone())
                    .child(icon("x", 16., c.red)),
            )
        }
        if let Some(drag) = self.resize {
            let cursor = if matches!(drag.axis, tools::Resize::Changes) {
                CursorStyle::ResizeUpDown
            } else {
                CursorStyle::ResizeLeftRight
            };
            screen = screen.child(
                div()
                    .id("drag-layout")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .cursor(cursor)
                    .on_mouse_move(cx.listener(|a, e: &MouseMoveEvent, w, cx| {
                        if e.pressed_button == Some(MouseButton::Left) {
                            a.drag_layout(e.position, w, cx)
                        } else {
                            a.finish_layout_drag();
                            cx.notify()
                        }
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|a, e: &MouseUpEvent, w, cx| {
                            a.drag_layout(e.position, w, cx);
                            a.finish_layout_drag();
                            cx.notify()
                        }),
                    ),
            )
        }
        screen
            .children(self.recording_glow(cx))
            .children(self.selection_menu(w, cx))
    }
}
