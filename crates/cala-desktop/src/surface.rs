//! GPUI menus must paint above child windows. Keep the visible contents
//! only for the lifetime of the overlay. Closing it releases the texture.
use super::*;
use std::{ffi::c_void, rc::Rc, sync::Arc};

pub(crate) trait Backing: 'static {
    fn raw(&self) -> *mut c_void;
    #[cfg(cala_gtk)]
    fn scrolls_parent(&self) -> bool {
        false
    }
}

#[derive(IntoElement)]
pub(crate) struct Still(pub Rc<dyn Backing>);

type PixelsReady = unsafe extern "C" fn(*mut c_void, *const u8, u32, u32);
unsafe extern "C" {
    fn cala_surface_still(view: *mut c_void, context: *mut c_void, ready: PixelsReady);
    #[cfg(target_os = "macos")]
    fn cala_focus_parent(parent: *mut c_void);
}

#[cfg(target_os = "macos")]
pub(crate) fn focus_parent(w: &Window) {
    if let Some(parent) = browser::native_parent(w) {
        unsafe { cala_focus_parent(parent) }
    }
}

type Frame = Arc<RenderImage>;
type Sender = async_channel::Sender<Frame>;

// Both platforms return one borrowed, premultiplied BGRA frame. The
// callback owns only the sender, even when WebKit finishes after dismissal.
unsafe extern "C" fn received(context: *mut c_void, data: *const u8, width: u32, height: u32) {
    let tx = unsafe { Box::from_raw(context.cast::<Sender>()) };
    if data.is_null() {
        return;
    }
    let bytes = unsafe { std::slice::from_raw_parts(data, width as usize * height as usize * 4) };
    if let Some(pixels) = image::RgbaImage::from_raw(width, height, bytes.to_vec()) {
        let _ = tx.try_send(Arc::new(RenderImage::new([image::Frame::new(pixels)])));
    }
}

impl RenderOnce for Still {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let raw = self.0.raw();
        let frame = w.use_keyed_state(("surface-still", raw as usize), cx, |_, cx| {
            let (tx, rx) = async_channel::bounded(1);
            unsafe { cala_surface_still(raw, Box::into_raw(Box::new(tx)).cast(), received) };
            if let Ok(image) = rx.try_recv() {
                return Some(rich::frame_view(image, cx));
            }
            cx.spawn(async move |weak, cx| {
                if let Ok(image) = rx.recv().await {
                    let _ = weak.update(cx, |slot, cx| {
                        *slot = Some(rich::frame_view(image, cx));
                        cx.notify()
                    });
                }
            })
            .detach();
            None
        });
        div()
            .size_full()
            .overflow_hidden()
            .when_some(frame.read(cx).as_ref(), |v, image| {
                v.child(
                    img(image.read(cx).clone())
                        .object_fit(ObjectFit::Fill)
                        .size_full(),
                )
            })
    }
}
