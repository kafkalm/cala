//! Keep one native viewer per open PDF. The tab owns the PDFView, and
//! mounts it only when the tool panel is in front of the GPUI scene.
use super::*;
use std::rc::Rc;

// Chromium localizes these controls internally. PDFKit and Poppler expose
// actions instead, in the same order as cala_pdf_action on both platforms.
pub(super) fn controls() -> [&'static str; 6] {
    match &*gpui_component::locale() {
        "zh-CN" => ["缩小", "放大", "上一页", "下一页", "适合窗口", "打印"],
        "zh-TW" => ["縮小", "放大", "上一頁", "下一頁", "符合視窗大小", "列印"],
        "fr" => [
            "Zoom arrière",
            "Zoom avant",
            "Page précédente",
            "Page suivante",
            "Ajuster à la fenêtre",
            "Imprimer",
        ],
        "es" => [
            "Reducir",
            "Ampliar",
            "Página anterior",
            "Página siguiente",
            "Ajustar a la ventana",
            "Imprimir",
        ],
        "ko" => [
            "축소",
            "확대",
            "이전 페이지",
            "다음 페이지",
            "창에 맞추기",
            "인쇄",
        ],
        "ja" => [
            "縮小",
            "拡大",
            "前のページ",
            "次のページ",
            "ウインドウに合わせる",
            "プリント",
        ],
        _ => [
            "Zoom out",
            "Zoom in",
            "Previous page",
            "Next page",
            "Fit to window",
            "Print",
        ],
    }
}
#[cfg(any(target_os = "macos", cala_gtk))]
use std::{ffi::c_void, ptr::NonNull};

#[cfg(any(target_os = "macos", cala_gtk))]
pub struct Pdf(NonNull<c_void>, #[allow(dead_code)] asset::File);

impl Pdf {
    pub(crate) fn panel(self: Rc<Self>, visible: bool) -> Div {
        #[cfg(cala_gtk)]
        if crate::wayland::offscreen(&*self) {
            return crate::wayland::panel(self, visible);
        }
        #[cfg(any(target_os = "macos", cala_gtk))]
        if !visible {
            return div().child(crate::surface::Still(self));
        }
        div().child(canvas(|_, _, _| (), move |bounds, _, _, _| self.frame(bounds)).size_full())
    }
}
#[cfg(any(target_os = "macos", cala_gtk))]
impl crate::surface::Backing for Pdf {
    fn raw(&self) -> *mut c_void {
        self.0.as_ptr()
    }
}
#[cfg(any(target_os = "macos", cala_gtk))]
unsafe extern "C" {
    fn cala_pdf_new(parent: *mut c_void, path: *const std::ffi::c_char, scale: f64) -> *mut c_void;
    fn cala_pdf_release(view: *mut c_void);
    fn cala_pdf_action(view: *mut c_void, action: i32);
    fn cala_pdf_status(view: *mut c_void, key: i32) -> usize;
    fn cala_native_frame(view: *mut c_void, x: f64, y: f64, width: f64, height: f64);
}
#[cfg(any(target_os = "macos", cala_gtk))]
impl Pdf {
    pub fn new(w: &Window, file: asset::File) -> Option<Rc<Self>> {
        let parent = crate::browser::native_parent(w)?;
        let path = std::ffi::CString::new(file.path().as_os_str().as_encoded_bytes()).ok()?;
        NonNull::new(unsafe { cala_pdf_new(parent, path.as_ptr(), w.scale_factor() as f64) })
            .map(|ptr| Rc::new(Self(ptr, file)))
    }
    pub fn frame(&self, b: Bounds<Pixels>) {
        let num = |p: Pixels| f32::from(p) as f64;
        unsafe {
            cala_native_frame(
                self.0.as_ptr(),
                num(b.origin.x),
                num(b.origin.y),
                num(b.size.width),
                num(b.size.height),
            )
        }
    }
    pub fn command(&self, action: i32) {
        unsafe { cala_pdf_action(self.0.as_ptr(), action) }
    }
    pub fn status(&self, key: i32) -> usize {
        unsafe { cala_pdf_status(self.0.as_ptr(), key) }
    }
}
#[cfg(any(target_os = "macos", cala_gtk))]
impl Drop for Pdf {
    fn drop(&mut self) {
        unsafe { cala_pdf_release(self.0.as_ptr()) }
    }
}
#[cfg(not(any(target_os = "macos", cala_gtk)))]
pub enum Pdf {}
#[cfg(not(any(target_os = "macos", cala_gtk)))]
impl Pdf {
    pub fn new(_: &Window, _: asset::File) -> Option<Rc<Self>> {
        None
    }
    pub fn frame(&self, _: Bounds<Pixels>) {}
    pub fn command(&self, _: i32) {}
    pub fn status(&self, _: i32) -> usize {
        0
    }
}
