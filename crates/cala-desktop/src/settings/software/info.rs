//! Installation details and connector purposes share a nonmodal, selectable popover.
use super::*;
use std::{cell::Cell, rc::Rc};

#[derive(IntoElement)]
pub(in crate::settings) struct InstallInfo {
    id: String,
    label: String,
    heading: String,
    description: String,
    command: String,
    colors: Colors,
    setup: bool,
    owner: WeakEntity<Cala>,
}

impl InstallInfo {
    pub(in crate::settings) fn label(mut self, label: String) -> Self {
        self.label = label;
        self
    }
    pub(in crate::settings) fn heading(mut self, heading: String) -> Self {
        self.heading = heading;
        self
    }
}

impl Cala {
    pub(in crate::settings) fn software_info(
        &self,
        id: &str,
        description: String,
        command: String,
        cx: &Cx,
    ) -> InstallInfo {
        InstallInfo {
            id: id.to_owned(),
            label: tr("installationDetails"),
            heading: String::new(),
            description,
            command,
            colors: self.setup_or_workspace_colors(),
            setup: matches!(self.page, Page::Setup(_)),
            owner: cx.weak_entity(),
        }
    }

    pub(in crate::settings) fn install_info_open(&self, cx: &App) -> bool {
        self.preferences
            .software
            .details
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .is_some_and(|i| i.read(cx).open)
    }
    // Hovering must not move focus from the editor or close the underlying dialog.
    pub(crate) fn close_install_info(&mut self, cx: &mut Cx) -> bool {
        self.preferences
            .software
            .details
            .take()
            .and_then(|state| {
                state
                    .update(cx, |state, cx| {
                        let open = state.open;
                        state.close(cx);
                        open
                    })
                    .ok()
            })
            .unwrap_or(false)
    }
}

pub(super) struct InfoState {
    owner: WeakEntity<Cala>,
    focus: FocusHandle,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    open: bool,
    pinned: bool,
    over_trigger: bool,
    over_body: bool,
    delay: Option<Task<()>>,
}

impl InfoState {
    fn close(&mut self, cx: &mut Context<Self>) {
        self.delay = None;
        self.pinned = false;
        self.over_body = false;
        if self.open {
            self.open = false;
            cx.notify();
        }
    }
    fn show(&mut self, pinned: bool, cx: &mut Context<Self>) {
        self.delay = None;
        self.pinned = pinned;
        if self.open {
            return;
        }
        let current = cx.weak_entity();
        let ok = self.owner.update(cx, |a, cx| {
            let active = &mut a.preferences.software.details;
            if let Some(old) = active.as_ref().and_then(WeakEntity::upgrade)
                && old.entity_id() != current.entity_id()
                && old.read(cx).open
            {
                if !pinned && old.read(cx).pinned {
                    return false;
                }
                old.update(cx, Self::close);
            }
            *active = Some(current);
            true
        });
        if ok.unwrap_or(false) {
            self.open = true;
            cx.notify();
        }
    }
    fn hover(&mut self, cx: &mut Context<Self>) {
        let over = self.over_trigger || self.over_body;
        self.delay = None;
        if self.pinned || over == self.open {
            return;
        }
        // Leave time to cross the gap from the button to its selectable text.
        let duration = Duration::from_millis(if over { 300 } else { 140 });
        self.delay = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(duration).await;
            let _ = this.update(
                cx,
                |s, cx| if over { s.show(false, cx) } else { s.close(cx) },
            );
        }));
    }
}

impl RenderOnce for InstallInfo {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.colors;
        let purpose = matches!(self.id.as_str(), "slack" | "feishu");
        let key = format!("info-{}", self.id);
        let state = w.use_keyed_state(key.clone(), cx, |w, cx: &mut Context<InfoState>| {
            let focus = cx.focus_handle().tab_stop(true);
            if purpose {
                cx.on_focus(&focus, w, |s, w, cx| {
                    if w.last_input_was_keyboard() {
                        s.show(true, cx);
                    }
                })
                .detach();
            }
            cx.on_blur(&focus, w, |s, w, cx| {
                if w.last_input_was_keyboard() {
                    s.close(cx);
                }
            })
            .detach();
            InfoState {
                owner: self.owner,
                focus,
                bounds: Rc::default(),
                open: false,
                pinned: false,
                over_trigger: false,
                over_body: false,
                delay: None,
            }
        });
        let current = state.read(cx);
        let open = current.open;
        let bounds = current.bounds.clone();
        let anchor = bounds.clone();
        let label = if purpose {
            self.description.clone()
        } else {
            self.label
        };
        let size = if self.setup { 28. } else { 32. };
        let bg = c.text.opacity(0.08);
        let trigger = row()
            .id(format!("details-{}", self.id))
            .track_focus(&current.focus)
            .key_button(Theme::global(cx).ring)
            .aria_label(label.clone())
            .aria_expanded(open)
            .w(px(size))
            .h(px(if self.setup { 30. } else { size }))
            .justify_center()
            .cursor_pointer()
            .rounded(px(7.))
            .when(open, |v| v.bg(bg))
            .when(!open, |v| {
                v.opacity(0.72).hover(move |s| s.bg(bg).opacity(1.))
            })
            .on_click(w.listener_for(&state, |s, _, _, cx| {
                cx.stop_propagation();
                if s.pinned {
                    s.close(cx)
                } else {
                    s.show(true, cx)
                }
            }))
            .on_hover(w.listener_for(&state, |s, over: &bool, _, cx| {
                s.over_trigger = *over;
                s.hover(cx)
            }))
            .child(icon("info", if purpose { 16. } else { 15. }, c.text));
        let mut b = bounds.get();
        // The bottom rule leaves an odd content height. Round the centered
        // button towards the next pixel on 1x, including the popup anchor.
        let round = self.setup && self.id != "pending" && w.scale_factor() == 1.;
        let popup = div()
            .id(key)
            .relative()
            .when(round, |v| v.top(px(1.)))
            .flex_none()
            .child(trigger)
            .child(
                canvas(
                    move |rect, w, _| {
                        if anchor.replace(rect) != rect && open {
                            w.request_animation_frame();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            );
        if !open {
            return popup;
        }
        let inset = px(12.);
        let gap = px(if purpose { 6. } else { 5. });
        let room = b.top().max(w.viewport_size().height - b.bottom()) - inset - gap;
        let width = px(if purpose { 344. } else { 330. }).min(w.viewport_size().width - inset * 2.);
        if purpose {
            b.origin.x -= inset;
        }
        let mut body = col()
            .id("installation-details")
            .role(gpui::Role::Dialog)
            .aria_label(label)
            .cursor_default()
            .max_h(room)
            .overflow_y_scroll()
            .text_size(px(13.))
            .line_height(px(19.5))
            .max_w(width)
            .when(!purpose, |v| {
                v.bg(c.bg)
                    .text_color(c.text)
                    .px(px(16.))
                    .py(px(12.))
                    .rounded(px(10.))
            })
            .when(purpose, |v| {
                v.px(inset)
                    .py(px(8.))
                    .rounded(px(9.))
                    .shadow_sm()
                    .bg(rgb(if c.dark { 0xdfe9ed } else { 0x26313a }))
                    .text_color(rgb(if c.dark { 0x14232b } else { 0xffffff }))
            })
            .on_hover(w.listener_for(&state, |s, over: &bool, _, cx| {
                s.over_body = *over;
                s.hover(cx)
            }))
            .on_mouse_down_out(w.listener_for(&state, move |s, e: &MouseDownEvent, _, cx| {
                if !bounds.get().contains(&e.position) {
                    s.close(cx);
                }
            }));
        if !self.heading.is_empty() {
            body = body.child(div().font_weight(FontWeight::BOLD).child(self.heading))
        }
        if !self.description.is_empty() {
            let text: SharedString = self.description.into();
            body = body.child(
                div()
                    .when(purpose, |v| {
                        let limit = width - inset * 2.;
                        let balanced = balanced_width(&text, limit, w);
                        v.when(balanced < limit, |v| v.w(balanced).mr(limit - balanced))
                    })
                    .child(text),
            )
        }
        if !self.command.is_empty() {
            body = body.child(
                div()
                    .id("command")
                    .font_family(MONO)
                    .cursor(CursorStyle::IBeam)
                    .role(gpui::Role::Label)
                    .aria_value(self.command.clone())
                    .children(self.command.lines().enumerate().map(|(i, line)| {
                        // A single line fits more accurately than independently
                        // snapping each word to the device pixel grid.
                        let mut run = w.text_style().to_run(line.len());
                        run.font = font(MONO);
                        let text: SharedString = line.to_owned().into();
                        let full = w
                            .text_system()
                            .shape_line(text.clone(), px(13.), &[run], None);
                        let parts = if full.width <= width - px(32.) {
                            vec![text]
                        } else {
                            line.split_inclusive(' ')
                                .map(|part| part.to_owned().into())
                                .collect()
                        };
                        div()
                            .id(("command-line", i))
                            .child(SelectableFragments(parts))
                    })),
            )
        }
        let layer = gpui_base::Positioner::side(b)
            .placement(gpui_base::Placement::Bottom)
            .align(if purpose {
                gpui_base::Align::Start
            } else {
                gpui_base::Align::End
            })
            .offset(gap)
            .margin(inset)
            .occlude()
            .child(body);
        popup.child(
            deferred(layer).with_priority(gpui_base::layer_priority(gpui_base::POPUP_PRIORITY)),
        )
    }
}

// CSS text-wrap: balance keeps the line count at the available width.
fn balanced_width(text: &SharedString, limit: Pixels, w: &Window) -> Pixels {
    let runs = [w.text_style().to_run(text.len())];
    let breaks = |width| {
        w.text_system()
            .shape_text(text.clone(), px(13.), &runs, Some(width), None)
            .ok()
            .and_then(|lines| lines.first().map(|line| line.wrap_boundaries().len()))
            .unwrap_or(0)
    };
    let count = breaks(limit);
    if count == 0 {
        return limit;
    }
    let mut lo = px(1.);
    let mut hi = limit.ceil();
    while hi - lo > px(1.) {
        let mid = ((lo + hi) * 0.5).floor();
        if breaks(mid) > count {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hi.min(limit)
}
