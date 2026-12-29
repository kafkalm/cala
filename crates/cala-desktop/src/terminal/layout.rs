//! Same geometry as desktop/src/shared/session/terminalLayout.ts. Keep the PTY
//! entities stable while measuring, moving, zooming and reparenting splits.
use super::*;
use gpui_component::scroll::{ScrollableElement, ScrollbarAxis};
type Rect = Bounds<Pixels>;

// The VT scrollback offset counts rows up from the bottom. GPUI measures
// from the top, including when output arrives while the thumb is dragged.
#[derive(Clone)]
struct HistoryBar {
    bounds: Rect,
    limit: usize,
    back: usize,
    seek: std::rc::Rc<std::cell::Cell<Option<usize>>>,
}
impl gpui_base::ScrollbarHandle for HistoryBar {
    fn viewport_bounds(&self) -> Rect {
        self.bounds
    }
    fn content_size(&self) -> Size<Pixels> {
        let mut size = self.bounds.size;
        size.height += px(self.limit as f32 * H);
        size
    }
    fn offset(&self) -> Point<Pixels> {
        point(
            px(0.),
            px(-(self.limit.saturating_sub(self.back) as f32) * H),
        )
    }
    fn set_offset(&self, offset: Point<Pixels>) {
        let rows = (-f32::from(offset.y) / H).round() as usize;
        self.seek.set(Some(self.limit.saturating_sub(rows)));
    }
}
impl Shell {
    pub(super) fn history_bar(&self, pal: Palette) -> Option<Div> {
        let screen = &self.parser.screen;
        let limit = self.parser.screen.available();
        if limit == 0 || screen.alternate_screen() {
            return None;
        }
        let handle = HistoryBar {
            bounds: self.bounds,
            limit,
            back: screen.scrollback(),
            seek: self.history_seek.clone(),
        };
        let ink: Hsla = rgb(pal.0[1]).into();
        let bar = gpui_base::Scrollbar::vertical(&handle)
            .id("terminal-history")
            .mode(gpui_base::ScrollbarMode::Hover)
            .styles(|s| {
                s.track(|t| {
                    t.width(px(TRACK))
                        .bg(transparent_black())
                        .border_color(transparent_black())
                })
                .thumb(|t| {
                    t.width(px(TRACK))
                        .inset(px(0.))
                        .radius(px(0.))
                        .bg(ink.opacity(0.2))
                })
                .thumb_hover(|t| t.width(px(TRACK)).bg(ink.opacity(0.4)))
                .thumb_active(|t| t.width(px(TRACK)).bg(ink.opacity(0.5)))
            });
        Some(div().absolute().inset_0().child(bar))
    }
}

#[derive(Clone, Copy)]
struct Divider {
    id: usize,
    right: bool,
    size: Pixels,
    at: Pixels,
    min: Pixels,
    max: Pixels,
    bounds: Rect,
}
#[derive(Clone, Copy)]
pub(super) struct Drag {
    at: Point<Pixels>,
    split: Divider,
}
#[derive(Default)]
struct Surface {
    size: Size<Pixels>,
    panes: Vec<(usize, Rect)>,
    dividers: Vec<Divider>,
}
impl Layout {
    fn minimum(&self, right: bool) -> Pixels {
        match self {
            Self::Leaf(_) => px(if right { 220. } else { 116. }),
            Self::Split {
                left,
                other,
                right: axis,
                ..
            } => {
                let a = left.minimum(right);
                let b = other.minimum(right);
                if *axis == right {
                    a + px(1.) + b
                } else {
                    a.max(b)
                }
            }
        }
    }
    fn client(&self, outer: Size<Pixels>, gutter: Pixels) -> Size<Pixels> {
        // A permanent scrollbar can force overflow on the other axis.
        let mut viewport = outer;
        let minimum = size(self.minimum(true), self.minimum(false));
        for _ in 0..2 {
            if minimum.width > viewport.width {
                viewport.height = (outer.height - gutter).max(px(0.));
            }
            if minimum.height > viewport.height {
                viewport.width = (outer.width - gutter).max(px(0.));
            }
        }
        viewport
    }
    fn arrange(&self, viewport: Size<Pixels>) -> Surface {
        let size = size(
            viewport.width.max(self.minimum(true)),
            viewport.height.max(self.minimum(false)),
        );
        let mut surface = Surface {
            size,
            ..Default::default()
        };
        self.fit(Bounds::new(Point::default(), size), &mut surface);
        surface
    }
    fn fit(&self, bounds: Rect, s: &mut Surface) {
        match self {
            Self::Leaf(id) => s.panes.push((*id, bounds)),
            Self::Split {
                right,
                fraction,
                left,
                other,
            } => {
                let right = *right;
                let min = left.minimum(right);
                let size = if right {
                    bounds.size.width
                } else {
                    bounds.size.height
                } - px(1.);
                let max = size - other.minimum(right);
                let at = (size * *fraction).round().clamp(min, max);
                let mut a = bounds;
                let mut b = bounds;
                let mut rule = bounds;
                if right {
                    a.size.width = at;
                    b.origin.x += at + px(1.);
                    b.size.width = size - at;
                    rule.origin.x += at - px(3.);
                    rule.size.width = px(7.)
                } else {
                    a.size.height = at;
                    b.origin.y += at + px(1.);
                    b.size.height = size - at;
                    rule.origin.y += at - px(3.);
                    rule.size.height = px(7.)
                }
                s.dividers.push(Divider {
                    id: other.first(),
                    right,
                    at,
                    min,
                    max,
                    size,
                    bounds: rule,
                });
                left.fit(a, s);
                other.fit(b, s)
            }
        }
    }
}

fn region(b: Rect) -> Div {
    col()
        .absolute()
        .left(b.origin.x)
        .top(b.origin.y)
        .w(b.size.width)
        .h(b.size.height)
}
impl Panes {
    fn resize(&mut self, d: Divider, to: Pixels, cx: &mut Context<Self>) {
        self.layout.change(d.id, to.clamp(d.min, d.max) / d.size);
        cx.notify()
    }
    fn divider(
        &self,
        d: Divider,
        c: Colors,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let state = w.use_keyed_state(("pane-splitter-focus", d.id), cx, |_, cx| {
            (cx.focus_handle().tab_stop(true), false)
        });
        let (focus, keyboard) = state.read(cx);
        let outlined = focus.is_focused(w) && (*keyboard || w.last_input_was_keyboard());
        let keys = state.clone();
        region(d.bounds)
            .id(("pane-splitter", d.id))
            .track_focus(focus)
            .occlude()
            .items_center()
            .justify_center()
            .role(gpui::Role::Splitter)
            .aria_label(tr("resizePane"))
            .aria_orientation(if d.right {
                Orientation::Vertical
            } else {
                Orientation::Horizontal
            })
            .aria_numeric_value(f64::from(f32::from(d.at)))
            .aria_min_numeric_value(f64::from(f32::from(d.min)))
            .aria_max_numeric_value(f64::from(f32::from(d.max)))
            .aria_numeric_value_step(16.)
            .map(|handle| splitter_mark(handle, !d.right, outlined, c))
            .cursor(if d.right {
                CursorStyle::ResizeLeftRight
            } else {
                CursorStyle::ResizeUpDown
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                    state.update(cx, |s, _| s.1 = false);
                    if e.click_count > 1 {
                        v.resize(d, d.size * 0.5, cx);
                        v.persist(cx)
                    } else {
                        v.drag = Some(Drag {
                            at: e.position,
                            split: d,
                        });
                        cx.notify()
                    }
                }),
            )
            .on_key_down(cx.listener(move |v, e: &KeyDownEvent, w, cx| {
                let amount = match (d.right, e.keystroke.key.as_str()) {
                    (true, "left") | (false, "up") => -16.,
                    (true, "right") | (false, "down") => 16.,
                    _ => return,
                };
                keys.update(cx, |s, _| s.1 = true);
                v.resize(d, d.at + px(amount), cx);
                v.persist(cx);
                w.prevent_default();
                cx.stop_propagation()
            }))
    }
    fn end_drag(&mut self, cx: &mut Context<Self>) {
        if self.drag.take().is_some() {
            self.persist(cx);
            cx.notify()
        }
    }
    fn reveal(&self, b: Rect, viewport: Size<Pixels>) {
        let p = self.scroll.offset();
        let shift = |offset: Pixels, at: Pixels, extent: Pixels, view: Pixels| {
            if at + offset < px(0.) {
                -at
            } else if at + offset + extent > view {
                view - at - extent
            } else {
                offset
            }
        };
        self.scroll.set_offset(point(
            shift(p.x, b.origin.x, b.size.width, viewport.width),
            shift(p.y, b.origin.y, b.size.height, viewport.height),
        ));
    }
}
impl Render for Panes {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(p) = self.parent.upgrade() else {
            return col().id("released");
        };
        let c = p.read(cx).colors;
        let weak = cx.weak_entity();
        let measure = canvas(
            move |b, _, cx| {
                let _ = weak.update(cx, |v, cx| {
                    if b.size != v.viewport {
                        v.viewport = b.size;
                        v.follow = true;
                        cx.notify()
                    }
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();
        let layout = if self.zoom {
            Layout::Leaf(self.selected)
        } else {
            self.layout.clone()
        };
        // Unlike text editors, the desktop terminal uses the full system gutter.
        let gutter = if cx.should_auto_hide_scrollbars() {
            px(0.)
        } else {
            px(15.)
        };
        let client = layout.client(self.viewport, gutter);
        let surface = layout.arrange(client);
        if self.follow {
            if let Some((_, bounds)) = surface.panes.iter().find(|(id, _)| *id == self.selected) {
                self.reveal(*bounds, client)
            }
            self.follow = false
        }
        let mut content = col()
            .relative()
            .flex_none()
            .w(surface.size.width)
            .h(surface.size.height);
        for (id, b) in surface.panes {
            content = content.child(region(b).overflow_hidden().child(self.shells[&id].clone()))
        }
        for divider in surface.dividers {
            content = content.child(self.divider(divider, c, w, cx))
        }
        let area = col()
            .id("panes")
            .size_full()
            .overflow_scroll()
            .track_scroll(&self.scroll)
            .child(content);
        col()
            .id("terminal-viewport")
            .relative()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .bg(c.seam)
            .child(measure)
            .pr(self.viewport.width - client.width)
            .pb(self.viewport.height - client.height)
            .child(area)
            .when(gutter == px(0.), |v| {
                v.scrollbar(&self.scroll, ScrollbarAxis::Both)
            })
            .when(gutter > px(0.) && client != self.viewport, |v| {
                // The ordinary system track is wider than the thin ones used
                // by file lists. Keep the entire 15px hit target draggable.
                let bar = gpui_base::Scrollbar::new(&self.scroll)
                    .viewport_from_layout()
                    .styles(|s| {
                        s.track(|t| t.width(gutter))
                            .thumb(|t| t.width(px(8.)).inset(px(3.)).radius(px(4.)))
                    });
                v.child(div().absolute().inset_0().child(bar))
            })
            .when(self.drag.is_some(), |v| {
                v.on_mouse_move(cx.listener(|v, e: &MouseMoveEvent, _, cx| {
                    if let Some(d) = v.drag {
                        if e.pressed_button != Some(MouseButton::Left) {
                            v.end_drag(cx);
                            return;
                        }
                        let delta = e.position - d.at;
                        let by = if d.split.right { delta.x } else { delta.y };
                        v.resize(d.split, d.split.at + by, cx)
                    }
                }))
                .on_mouse_up(MouseButton::Left, cx.listener(|v, _, _, cx| v.end_drag(cx)))
                .on_mouse_up_out(MouseButton::Left, cx.listener(|v, _, _, cx| v.end_drag(cx)))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    fn split(right: bool, fraction: f32, a: Layout, b: Layout) -> Layout {
        Layout::Split {
            right,
            fraction,
            left: Box::new(a),
            other: Box::new(b),
        }
    }
    #[test]
    fn permanent_scrollbar_reduces_the_pty_but_overlay_does_not() {
        let l = split(true, 0.5, Layout::Leaf(0), Layout::Leaf(1));
        let outer = size(px(432.), px(700.));
        assert_eq!(l.client(outer, px(15.)), size(px(432.), px(685.)));
        assert_eq!(l.client(outer, px(0.)), outer);
        let exact = size(px(441.), px(116.));
        assert_eq!(l.client(exact, px(15.)), exact);
        for (w, h) in [(430., 120.), (450., 110.)] {
            assert_eq!(
                l.client(size(px(w), px(h)), px(15.)),
                size(px(w - 15.), px(h - 15.))
            );
        }
    }
    #[test]
    fn restore_nested_splits_and_limit_twenty_panes() {
        let tree = split(
            true,
            0.6,
            Layout::Leaf(0),
            split(false, 0.5, Layout::Leaf(1), Layout::Leaf(2)),
        );
        let surface = tree.arrange(size(px(1001.), px(601.)));
        assert_eq!(
            surface.panes[2].1,
            Bounds::new(point(px(601.), px(301.)), size(px(400.), px(300.)))
        );
        let mut tree = Layout::Leaf(0);
        for i in 1..20 {
            tree = split(i % 2 == 1, 0.95, tree, Layout::Leaf(i))
        }
        let surface = tree.arrange(size(px(500.), px(280.)));
        assert_eq!(surface.panes.len(), 20);
        assert_eq!(surface.dividers.len(), 19);
        for (_, b) in surface.panes {
            assert!(b.size.width >= px(220.) && b.size.height >= px(116.));
            assert!(b.right() <= surface.size.width && b.bottom() <= surface.size.height)
        }
        for d in surface.dividers {
            assert!(d.min <= d.at && d.at <= d.max)
        }
    }
}
