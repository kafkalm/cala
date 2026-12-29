//! A pure Wayland connection cannot adopt another client's window. Reuse the
//! same WebKitGTK/Poppler widget as on X11. GTK signals damage on the UI thread
//! and GPUI composites its current pixels at the tab's actual layout bounds.
use super::*;
use std::{
    ffi::{CString, c_char, c_void},
    ops::Range,
    rc::Rc,
};

use crate::surface::Backing;
type Damage = extern "C" fn(*mut c_void, *mut c_void, *const c_void) -> i32;
unsafe extern "C" {
    fn cala_offscreen(view: *mut c_void) -> bool;
    fn cala_offscreen_watch(view: *mut c_void, context: *const c_void, notify: Damage) -> usize;
    fn cala_offscreen_unwatch(view: *mut c_void, token: usize);
    fn cala_offscreen_read(view: *mut c_void, pixels: *mut u8, width: i32, height: i32) -> bool;
    fn cala_offscreen_focus(view: *mut c_void, focus: bool);
    fn cala_offscreen_pointer(
        view: *mut c_void,
        kind: i32,
        button: u32,
        state: u32,
        x: f64,
        y: f64,
        dx: f64,
        dy: f64,
    );
    fn cala_offscreen_key(view: *mut c_void, name: *const c_char, state: u32, down: bool);
    fn cala_offscreen_clipboard(view: *mut c_void, paste: bool, text: *const c_char);
    fn cala_offscreen_insert(view: *mut c_void, text: *const c_char);
    fn cala_native_crop(
        view: *mut c_void,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        dx: f64,
        dy: f64,
        full_width: f64,
        full_height: f64,
    );
}

pub(crate) fn offscreen(view: &dyn Backing) -> bool {
    unsafe { cala_offscreen(view.raw()) }
}
pub(crate) fn panel(view: Rc<dyn Backing>, interactive: bool) -> Div {
    div().child(Embed { view, interactive })
}

#[derive(IntoElement)]
struct Embed {
    view: Rc<dyn Backing>,
    interactive: bool,
}
impl RenderOnce for Embed {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let frame = w.use_keyed_state(("gtk", self.view.raw() as usize), cx, |w, cx| {
            Frame::new(self.view, w, cx)
        });
        if self.interactive {
            return frame.into_any_element();
        }
        // An offscreen GTK widget never floats above GPUI. Keep its current
        // viewport alive, but detach focus and pointer handlers behind menus.
        canvas(
            |_, _, _| (),
            move |b, _, w, cx| frame.update(cx, |f, cx| f.paint(b, false, w, cx)),
        )
        .size_full()
        .into_any_element()
    }
}

struct Frame {
    view: Rc<dyn Backing>,
    _observer: Box<async_channel::Sender<()>>,
    watch: usize,
    focus: FocusHandle,
    bounds: Bounds<Pixels>,
    dirty: bool,
    texture: Option<Entity<std::sync::Arc<RenderImage>>>,
    pressed: u32,
    insertion: Point<Pixels>,
    marked: String,
    selection: Range<usize>,
}

extern "C" fn damage(_: *mut c_void, _: *mut c_void, context: *const c_void) -> i32 {
    // The signal is disconnected before Frame releases the boxed sender.
    let tx = unsafe { &*context.cast::<async_channel::Sender<()>>() };
    let _ = tx.try_send(());
    0
}

impl Drop for Frame {
    fn drop(&mut self) {
        unsafe { cala_offscreen_unwatch(self.view.raw(), self.watch) }
    }
}

fn modifiers(m: Modifiers) -> u32 {
    (m.shift as u32) | (m.control as u32) << 2 | (m.alt as u32) << 3
}
fn num(p: Pixels) -> f64 {
    f64::from(f32::from(p))
}
type FrameCx<'a> = Context<'a, Frame>;
impl Frame {
    fn new(view: Rc<dyn Backing>, w: &mut Window, cx: &mut FrameCx) -> Self {
        let (tx, rx) = async_channel::bounded(1);
        let tx = Box::new(tx);
        let watch =
            unsafe { cala_offscreen_watch(view.raw(), std::ptr::from_ref(&*tx).cast(), damage) };
        cx.spawn(async move |weak, cx| {
            while rx.recv().await.is_ok() {
                if weak
                    .update(cx, |v, cx| {
                        v.dirty = true;
                        cx.notify()
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let focus = cx.focus_handle();
        cx.on_focus(&focus, w, |s, _, _| unsafe {
            cala_offscreen_focus(s.view.raw(), true)
        })
        .detach();
        cx.on_blur(&focus, w, |s, _, _| {
            s.pressed = 0;
            unsafe { cala_offscreen_focus(s.view.raw(), false) }
        })
        .detach();
        Self {
            view,
            watch,
            _observer: tx,
            focus,
            bounds: Bounds::default(),
            dirty: true,
            texture: None,
            pressed: 0,
            insertion: Point::default(),
            marked: String::new(),
            selection: 0..0,
        }
    }

    fn paint(&mut self, b: Bounds<Pixels>, interactive: bool, w: &mut Window, cx: &mut FrameCx) {
        let clip = b.intersect(&w.content_mask().bounds);
        let offset = clip.origin - b.origin;
        unsafe {
            cala_native_crop(
                self.view.raw(),
                num(clip.origin.x),
                num(clip.origin.y),
                num(clip.size.width),
                num(clip.size.height),
                num(offset.x),
                num(offset.y),
                num(b.size.width),
                num(b.size.height),
            )
        }
        if clip.is_empty() {
            return;
        }
        self.dirty |= self.bounds.size != b.size;
        self.bounds = b;
        if self.dirty {
            let pixels = b
                .size
                .map(|n| f32::from(n * w.scale_factor()).round() as u32);
            let mut buf = image::RgbaImage::new(pixels.width, pixels.height);
            if unsafe {
                cala_offscreen_read(
                    self.view.raw(),
                    buf.as_mut_ptr(),
                    pixels.width as i32,
                    pixels.height as i32,
                )
            } {
                let image = RenderImage::new([image::Frame::new(buf)]);
                self.texture = Some(rich::frame_view(std::sync::Arc::new(image), cx));
                self.dirty = false;
            }
        }
        if let Some(image) = &self.texture {
            let _ = w.paint_image(b, b, Corners::default(), image.read(cx).clone(), 0, false);
        }
        if !interactive {
            return;
        }
        w.handle_input(&self.focus, ElementInputHandler::new(b, cx.entity()), cx);
        if !self.marked.is_empty() && self.focus.is_focused(w) {
            let run = w.text_style().to_run(self.marked.len());
            let line =
                w.text_system()
                    .shape_line(self.marked.clone().into(), px(14.), &[run], None);
            let point = self.insertion + self.bounds.origin;
            w.paint_quad(fill(
                Bounds::new(point, size(line.width, px(20.))),
                gpui::white(),
            ));
            let _ = line.paint(point, px(20.), TextAlign::Left, None, w, cx);
        }
    }
    fn pointer(
        &self,
        kind: i32,
        button: u32,
        point: Point<Pixels>,
        m: Modifiers,
        delta: Point<Pixels>,
    ) {
        let relative = point - self.bounds.origin;
        let state = modifiers(m) | self.pressed;
        unsafe {
            cala_offscreen_pointer(
                self.view.raw(),
                kind,
                button,
                state,
                num(relative.x),
                num(relative.y),
                -num(delta.x) / 40.,
                -num(delta.y) / 40.,
            )
        }
    }

    fn key(&self, k: &Keystroke, down: bool, w: &mut Window, cx: &mut FrameCx) {
        let m = k.modifiers;
        if m.platform
            || m.control
                && !matches!(
                    k.key.as_str(),
                    "a" | "c"
                        | "v"
                        | "x"
                        | "y"
                        | "z"
                        | "left"
                        | "right"
                        | "home"
                        | "end"
                        | "backspace"
                        | "delete"
                )
        {
            return;
        }
        if down && m.control && !m.alt && matches!(k.key.as_str(), "c" | "x" | "v") {
            let paste = k.key == "v";
            let text = paste
                .then(|| cx.read_from_clipboard())
                .flatten()
                .and_then(|v| v.text())
                .and_then(|text| CString::new(text).ok());
            unsafe {
                cala_offscreen_clipboard(
                    self.view.raw(),
                    paste,
                    text.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
                );
            }
        }
        let key = match k.key.as_str() {
            "backspace" => "BackSpace",
            "delete" => "Delete",
            "enter" => "Return",
            "escape" => "Escape",
            "up" => "Up",
            "down" => "Down",
            "left" => "Left",
            "right" => "Right",
            "space" => "space",
            "tab" => "Tab",
            "home" => "Home",
            "end" => "End",
            "pageup" => "Page_Up",
            "pagedown" => "Page_Down",
            value => k.key_char.as_deref().unwrap_or(value),
        };
        if let Ok(key) = CString::new(key) {
            unsafe { cala_offscreen_key(self.view.raw(), key.as_ptr(), modifiers(m), down) }
            cx.stop_propagation();
            w.prevent_default();
        }
    }
}

impl Render for Frame {
    fn render(&mut self, _: &mut Window, cx: &mut FrameCx) -> impl IntoElement {
        let frame = cx.entity();
        let mut v = div()
            .size_full()
            .id("gtk-widget")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| s.key(&e.keystroke, true, w, cx)))
            .on_key_up(cx.listener(|s, e: &KeyUpEvent, w, cx| s.key(&e.keystroke, false, w, cx)))
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, _| {
                s.pointer(2, 0, e.position, e.modifiers, Point::default());
            }))
            .on_scroll(cx.listener(|s, e: &ScrollEvent, _, cx| {
                // Inline charts already live inside GPUI's message scroller.
                // Sending this through WebKit would dispatch it a second time.
                if s.view.scrolls_parent() {
                    return;
                }
                s.pointer(3, 0, e.position, e.modifiers, e.delta.pixel_delta(px(40.)));
                cx.stop_propagation()
            }));
        for (button, n) in [
            (MouseButton::Left, 1),
            (MouseButton::Middle, 2),
            (MouseButton::Right, 3),
        ] {
            let release =
                move |s: &mut Self, e: &MouseUpEvent, _: &mut Window, cx: &mut FrameCx| {
                    let mask = 1 << (7 + n);
                    if s.pressed & mask != 0 {
                        s.pointer(1, n, e.position, e.modifiers, Point::default());
                        s.pressed &= !mask;
                        cx.stop_propagation();
                    }
                };
            v = v
                .on_mouse_down(
                    button,
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        s.focus.focus(w, cx);
                        s.insertion = e.position - s.bounds.origin;
                        s.pointer(0, n, e.position, e.modifiers, Point::default());
                        s.pressed |= 1 << (7 + n);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_up(button, cx.listener(release))
                .on_mouse_up_out(button, cx.listener(release));
        }
        v.child(
            canvas(
                |_, _, _| (),
                move |b, _, w, cx| frame.update(cx, |s, cx| s.paint(b, true, w, cx)),
            )
            .size_full(),
        )
    }
}
impl EntityInputHandler for Frame {
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut FrameCx,
    ) -> Option<String> {
        String::from_utf16(self.marked.encode_utf16().collect::<Vec<_>>().get(r)?).ok()
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut FrameCx,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.selection.clone(),
            reversed: false,
        })
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut FrameCx) -> Option<Range<usize>> {
        (!self.marked.is_empty()).then(|| 0..self.marked.encode_utf16().count())
    }
    fn unmark_text(&mut self, _: &mut Window, cx: &mut FrameCx) {
        self.marked.clear();
        self.selection = 0..0;
        cx.notify();
    }
    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        w: &mut Window,
        cx: &mut FrameCx,
    ) {
        self.unmark_text(w, cx);
        if let Ok(text) = CString::new(text) {
            unsafe { cala_offscreen_insert(self.view.raw(), text.as_ptr()) }
        }
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        r: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut FrameCx,
    ) {
        self.marked = text.to_owned();
        let n = text.encode_utf16().count();
        self.selection = r.unwrap_or(n..n);
        cx.notify()
    }
    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut FrameCx,
    ) -> Option<Bounds<Pixels>> {
        Some(Bounds::new(
            self.bounds.origin + self.insertion,
            size(px(2.), px(20.)),
        ))
    }
    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut FrameCx,
    ) -> Option<usize> {
        None
    }
}
