//! Native web content is constrained to the browser tab's content rectangle.
//! No JS bridge is exposed. Every tab has an isolated, non-persistent store.
use super::*;
use std::rc::Rc;
#[derive(Clone, Copy)]
pub(crate) enum FrameEvent {
    Title,
    Scroll { position: Point<Pixels>, lines: f32 },
}

#[cfg(any(target_os = "macos", cala_gtk))]
pub(crate) fn native_parent(w: &Window) -> Option<*mut std::ffi::c_void> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(w).ok()?.as_raw() {
        #[cfg(target_os = "macos")]
        RawWindowHandle::AppKit(handle) => Some(handle.ns_view.as_ptr()),
        #[cfg(cala_gtk)]
        RawWindowHandle::Xcb(handle) => Some(handle.window.get() as usize as *mut _),
        #[cfg(cala_gtk)]
        RawWindowHandle::Wayland(_) => Some(std::ptr::null_mut()),
        _ => None,
    }
}
#[cfg(any(target_os = "macos", cala_gtk))]
mod native {
    use super::*;
    use std::{
        ffi::{CStr, CString, c_char, c_void},
        ptr::NonNull,
    };
    unsafe extern "C" {
        fn cala_web_new(view: *mut c_void, width: f64, scale: f64) -> *mut c_void;
        fn cala_web_release(view: *mut c_void);
        fn cala_native_crop(
            view: *mut c_void,
            x: f64,
            y: f64,
            width: f64,
            height: f64,
            dx: f64,
            dy: f64,
            w: f64,
            h: f64,
        );
        fn cala_native_frame(view: *mut c_void, x: f64, y: f64, width: f64, height: f64);
        fn cala_web_command(view: *mut c_void, cmd: i32, value: *const c_char, path: *const c_char);
        fn cala_web_observe(
            view: *mut c_void,
            context: *const c_void,
            notify: extern "C" fn(*const c_void, f32, f32, f32),
        );
        fn cala_web_state(view: *mut c_void) -> *mut c_char;
        fn cala_release_string(value: *mut c_char);
    }
    // Owned on the UI thread. The native view is retained exactly once by
    // cala_web_new and released when its last GPUI element leaves the frame.
    pub(crate) struct Surface(
        NonNull<c_void>,
        Option<Box<async_channel::Sender<FrameEvent>>>,
    );
    extern "C" fn notify(context: *const c_void, x: f32, y: f32, lines: f32) {
        // Registered and removed synchronously on the UI thread. The Box stays
        // at this address until cala_web_release has removed the observers.
        let tx = unsafe { &*context.cast::<async_channel::Sender<FrameEvent>>() };
        let event = if lines == 0. {
            FrameEvent::Title
        } else {
            FrameEvent::Scroll {
                position: point(px(x), px(y)),
                lines,
            }
        };
        let _ = tx.try_send(event);
    }
    impl Surface {
        pub(crate) fn new(w: &Window, width: f32) -> Option<Self> {
            let parent = crate::browser::native_parent(w)?;
            NonNull::new(unsafe { cala_web_new(parent, width as f64, w.scale_factor() as f64) })
                .map(|v| Self(v, None))
        }
        pub(crate) fn observe(&mut self) -> async_channel::Receiver<FrameEvent> {
            let (tx, rx) = async_channel::bounded(32);
            let tx = self.1.insert(Box::new(tx));
            unsafe { cala_web_observe(self.0.as_ptr(), std::ptr::from_ref(&**tx).cast(), notify) }
            rx
        }
        pub(crate) fn frame(&self, b: Bounds<Pixels>) {
            unsafe {
                cala_native_frame(
                    self.0.as_ptr(),
                    f32::from(b.origin.x) as f64,
                    f32::from(b.origin.y) as f64,
                    f32::from(b.size.width) as f64,
                    f32::from(b.size.height) as f64,
                )
            }
        }
        pub(crate) fn crop(&self, full: Bounds<Pixels>, visible: Bounds<Pixels>) {
            let d = visible.origin - full.origin;
            let f = |n: Pixels| f32::from(n) as f64;
            unsafe {
                cala_native_crop(
                    self.0.as_ptr(),
                    f(visible.origin.x),
                    f(visible.origin.y),
                    f(visible.size.width),
                    f(visible.size.height),
                    f(d.x),
                    f(d.y),
                    f(full.size.width),
                    f(full.size.height),
                )
            }
        }
        pub(crate) fn command(&self, op: i32, text: &str, path: &str) {
            let (Ok(value), Ok(path)) = (CString::new(text), CString::new(path)) else {
                return;
            };
            unsafe { cala_web_command(self.0.as_ptr(), op, value.as_ptr(), path.as_ptr()) }
        }
        pub(crate) fn state(&self) -> Value {
            unsafe {
                let p = cala_web_state(self.0.as_ptr());
                if p.is_null() {
                    return Value::Null;
                }
                let json = serde_json::from_slice(CStr::from_ptr(p).to_bytes()).unwrap_or_default();
                cala_release_string(p);
                json
            }
        }
    }
    impl crate::surface::Backing for Surface {
        #[cfg(cala_gtk)]
        fn scrolls_parent(&self) -> bool {
            self.1.is_some()
        }
        fn raw(&self) -> *mut c_void {
            self.0.as_ptr()
        }
    }
    impl Drop for Surface {
        fn drop(&mut self) {
            unsafe { cala_web_release(self.0.as_ptr()) }
        }
    }
}
#[cfg(any(target_os = "macos", cala_gtk))]
pub(crate) use native::Surface;
#[cfg(not(any(target_os = "macos", cala_gtk)))]
pub(crate) struct Surface;
#[cfg(not(any(target_os = "macos", cala_gtk)))]
impl Surface {
    pub(crate) fn new(_: &Window, _: f32) -> Option<Self> {
        None
    }
    pub(crate) fn observe(&mut self) -> async_channel::Receiver<FrameEvent> {
        async_channel::bounded(1).1
    }
    pub(crate) fn command(&self, _: i32, _: &str, _: &str) {}
    pub(crate) fn state(&self) -> Value {
        Value::Null
    }
    pub(crate) fn frame(&self, _: Bounds<Pixels>) {}
    pub(crate) fn crop(&self, _: Bounds<Pixels>, _: Bounds<Pixels>) {}
}
pub struct Browser {
    pub address: Entity<InputState>,
    surface: Option<Rc<Surface>>,
    state: Value,
    pub task: String,
    pub(super) number: usize,
    preview: Option<Preview>,
    file: Option<(String, Option<i64>)>,
    local_hash: Option<u64>,
    refresh_pending: bool,
    revision: u64,
    error: String,
}
struct Preview {
    core: Core,
    route: String,
    origin: Option<url::Origin>,
}
impl Drop for Preview {
    fn drop(&mut self) {
        let api = self.core.clone();
        let route = self.route.clone();
        std::thread::spawn(move || {
            let _ = api.request("DELETE", &route, Value::Null);
        });
    }
}
fn normalize(value: &str) -> Option<url::Url> {
    let text = value.trim();
    if text.is_empty() {
        return None;
    }
    let value = if text.contains("://") {
        text.to_string()
    } else {
        let local = text
            .split(['/', ':'])
            .next()
            .is_some_and(|x| x.eq_ignore_ascii_case("localhost") || x == "127.0.0.1")
            || text.starts_with("[::1]");
        format!("{}://{text}", if local { "http" } else { "https" })
    };
    url::Url::parse(&value)
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https") && u.has_host())
}
impl Surface {
    pub(crate) fn panel(self: Rc<Self>, visible: bool, inline: bool) -> Div {
        #[cfg(cala_gtk)]
        if crate::wayland::offscreen(&*self) {
            return crate::wayland::panel(self, visible);
        }
        #[cfg(any(target_os = "macos", cala_gtk))]
        if !visible {
            self.frame(Bounds::default());
            return div().child(crate::surface::Still(self));
        }
        div().child(
            canvas(
                |_, _, _| (),
                move |bounds, _, w, _| {
                    if !inline {
                        self.frame(bounds);
                        return;
                    }
                    // WebKit needs the whole CSS viewport even when clipped.
                    let b = Bounds::new(bounds.origin, bounds.size.map(|n| n.round()));
                    let clip = w.content_mask().bounds;
                    if visible && b.intersects(&clip) {
                        self.crop(b, b.intersect(&clip))
                    } else {
                        self.frame(Bounds::default())
                    }
                },
            )
            .size_full(),
        )
    }
}

impl Browser {
    pub fn new(task: String, w: &mut Window, cx: &mut Cx) -> Self {
        let address = cx.new(|cx| InputState::new(w, cx).placeholder(tr("toolsAddress")));
        cx.subscribe_in(&address, w, |a, field, event, w, cx| {
            if matches!(event, InputEvent::PressEnter { .. })
                && a.current_browser().is_some_and(|p| p.address == *field)
            {
                a.browser_submit(w, cx)
            }
        })
        .detach();
        address.update(cx, |s, cx| s.focus(w, cx));
        Self {
            address,
            number: 0,
            task,
            state: Value::Null,
            preview: None,
            file: None,
            local_hash: None,
            refresh_pending: false,
            revision: 0,
            error: String::new(),
            surface: None,
        }
    }
    pub fn hide(&self) {
        if let Some(view) = &self.surface {
            view.frame(Bounds::default())
        }
    }
    fn is_file(&self) -> bool {
        self.file.is_some()
            && matches!(
                self.state.s("url").split('#').next(),
                Some("" | "about:blank")
            )
    }
    pub(crate) fn file_changed(&mut self, edit: bool) {
        self.refresh_pending |= self.is_file() || edit && self.preview.is_some()
    }
    pub(crate) fn path(&self) -> Option<&str> {
        self.file.as_ref().map(|p| p.0.as_str())
    }
    pub(crate) fn live_title(&self) -> &str {
        self.state.s("title")
    }
    pub fn title(&self) -> String {
        if self.is_file()
            && let Some((path, _)) = &self.file
        {
            return path.rsplit('/').next().unwrap_or(path).to_string();
        }
        let title = self.state.s("title");
        if !title.is_empty() {
            title.to_string()
        } else {
            normalize(self.state.s("url"))
                .and_then(|u| u.host_str().map(str::to_owned))
                .unwrap_or_else(|| match self.number {
                    0 => tr("newTab"),
                    1 => tr("toolsBrowser"),
                    n => format!("{} {n}", tr("toolsBrowser")),
                })
        }
    }
    fn load(&mut self, url: &str, path: &str, preview: Option<Preview>, w: &Window, cx: &mut Cx) {
        if self.preview.is_some() || preview.is_some() {
            self.hide();
            self.surface = None
        }
        self.preview = preview;
        self.error.clear();
        self.refresh_pending = false;
        self.file = None;
        self.local_hash = None;
        if self.surface.is_none() {
            self.surface = Surface::new(w, 760.).map(Rc::new)
        }
        if let Some(view) = &self.surface {
            view.command(0, url, path);
            self.state = json!({"loading":true});
        } else {
            cx.open_url(url)
        }
        cx.notify()
    }
    fn command(&self, op: i32) {
        if let Some(view) = &self.surface {
            view.command(op, "", "")
        }
    }
    pub(crate) fn details(&self) -> Value {
        json!({"web_title":self.live_title(),"page":self.title(),"web_error":!first(&self.error,self.state.s("error")).is_empty(),
            "web_loading":self.state.yes("loading"),"web_back":self.state.yes("back"),"web_forward":self.state.yes("forward")})
    }
    pub fn bar(&self, c: Colors, w: &Window, cx: &Cx) -> Div {
        let global = self.task.is_empty();
        let size = if global { 13. } else { 11. };
        let height = size * 1.5 + 18.;
        let mut top = row()
            .h(px(height + 21.))
            .px(px(12.))
            .gap(px(8.))
            .border_b_1()
            .border_color(c.line)
            .flex_none()
            .bg(c.surface.blend(c.card.opacity(0.72)));
        for (i, (name, hint, op)) in [
            ("arrow-left", "toolsBack", 1),
            ("arrow-right", "toolsForward", 2),
            if self.state.yes("loading") {
                ("square", "toolsStop", 4)
            } else {
                ("rotate-cw", "toolsReload", 3)
            },
            ("arrow-right", "toolsGo", 0),
        ]
        .into_iter()
        .enumerate()
        {
            if op == 0 {
                top = top.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .bg(c.card)
                        .rounded(px(8.))
                        .border_1()
                        .border_color(c.seam)
                        .h(px(height))
                        .when(self.address.focus_handle(cx).is_focused(w), |v| {
                            v.shadow(if global {
                                c.focus_ring(2., 1.)
                            } else {
                                c.focus_outline()
                            })
                        })
                        .pt(px(1.))
                        .child(
                            Input::new(&self.address)
                                .appearance(false)
                                .bordered(false)
                                .text_size(px(size))
                                .font_weight(FontWeight::NORMAL),
                        ),
                );
            }
            let enabled = match op {
                1 => self.state.yes("back"),
                2 => self.state.yes("forward"),
                _ => true,
            };
            let node = row()
                .id(("nav", i))
                .size(px(28.))
                .rounded(px(6.))
                .flex_none()
                .justify_center()
                .child(icon(
                    name,
                    match op {
                        0 => 15.,
                        4 => 12.,
                        _ => 14.,
                    },
                    c.sub,
                ));
            top = top.child(if enabled {
                node.key_button(c.focus())
                    .aria_label(tr(hint))
                    .cursor_pointer()
                    .hover(move |v| v.bg(c.selected))
                    .tooltip(move |w, cx| {
                        gpui_component::tooltip::Tooltip::new(tr(hint)).build(w, cx)
                    })
                    .on_click(cx.listener(move |a, _, w, cx| {
                        cx.stop_propagation();
                        if op == 0 {
                            a.browser_submit(w, cx)
                        } else if let Some(page) = a.current_browser_mut() {
                            page.error.clear();
                            if op == 3 && page.is_file() {
                                a.refresh_html(true, w, cx)
                            } else {
                                page.command(op)
                            }
                        }
                        cx.notify()
                    }))
            } else {
                node.opacity(0.35)
            })
        }
        top
    }
    pub fn content(&self, visible: bool, c: Colors) -> Div {
        let mut node = col().flex_1().min_h_0().w_full().bg(c.card);
        let error = first(&self.error, self.state.s("error"));
        if !error.is_empty() {
            node = node.child(
                div()
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(c.attention)
                    .px(px(12.))
                    .py(px(8.))
                    .flex_none()
                    .child(error.to_owned()),
            )
        }
        if let Some(web) = self.surface.clone() {
            node = node.child(web.panel(visible, false).w_full().flex_1().min_h_0());
        }
        node
    }
}
impl Cala {
    fn browser_submit(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(page) = self.current_browser() else {
            return;
        };
        let raw = page.address.read(cx).value().to_string();
        if page.is_file() && page.path() == Some(raw.as_str()) {
            self.refresh_html(true, w, cx)
        } else {
            self.navigate(raw, w, cx)
        }
    }
    pub(crate) fn navigate(&mut self, raw: String, w: &mut Window, cx: &mut Cx) {
        let Some(browser) = self.current_browser_mut() else {
            return;
        };
        browser.revision += 1;
        let revision = browser.revision;
        let Some(url) = normalize(&raw) else {
            browser.error = tr("toolsInvalidUrl");
            cx.notify();
            return;
        };
        browser.error.clear();
        browser.address.update(cx, |s, cx| s.set_value(raw, w, cx));
        if !browser.task.is_empty()
            && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
        {
            let port = url.port_or_known_default().unwrap_or(80);
            let task = browser.task.clone();
            let entity = browser.address.entity_id();
            let path = url[url::Position::BeforePath..].to_string();
            self.job(
                w,
                cx,
                move |api| {
                    let v = api.request(
                        "POST",
                        &resource("tasks", &task, "port-preview"),
                        json!({"port":port}),
                    )?;
                    let preview = Preview {
                        core: api,
                        origin: url::Url::parse(v.s("url")).ok().map(|u| u.origin()),
                        route: resource("port-previews", v.s("id"), ""),
                    };
                    Ok((preview, v.s("url").to_string()))
                },
                move |a, r, w, cx| {
                    let Some(page) = a.browser_by_id(entity).filter(|b| b.revision == revision)
                    else {
                        return;
                    };
                    match r {
                        Ok((preview, target)) => page.load(&target, &path, Some(preview), w, cx),
                        Err(e) => page.error = e.to_string(),
                    }
                    cx.notify()
                },
            )
        } else {
            browser.load(url.as_str(), "", None, w, cx)
        }
    }
    pub(crate) fn poll_browser(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(page) = self.current_browser_mut() else {
            return;
        };
        if page.refresh_pending && !page.state.yes("loading") {
            page.refresh_pending = false;
            if page.is_file() {
                self.refresh_html(false, w, cx);
                return;
            }
            if let Some(target) = &page.preview
                && let Ok(url) = url::Url::parse(page.state.s("url"))
                && Some(url.origin()) == target.origin
            {
                page.command(3)
            }
        }
        let Some(view) = &page.surface else { return };
        let v = view.state();
        if v == page.state {
            return;
        }
        let url = v.s("url");
        if !url.is_empty()
            && url != "about:blank"
            && !url.contains("/.cala/open/")
            && page.state.s("url") != url
        {
            page.address
                .update(cx, |s, cx| s.set_value(url.to_owned(), w, cx))
        }
        page.state = v;
        cx.notify()
    }
    pub(crate) fn surface_key(&mut self, key: &str, w: &mut Window, cx: &mut Cx) {
        if let Some(page) = self.current_browser_mut() {
            page.command(6);
            if matches!(key, "Meta+L" | "Control+L") {
                page.address.update(cx, |s, cx| {
                    s.focus(w, cx);
                    s.select_all(w, cx)
                });
                cx.notify();
                return;
            }
        }
        self.handle_binding(key, w, cx);
        cx.notify()
    }
}

impl Cala {
    pub(crate) fn open_html(
        &mut self,
        path: String,
        event: Option<i64>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        self.reveal_tools(w, cx);
        let existing=self.desk().tabs.iter().position(|tab|matches!(tab,tools::Tab::Browser(b) if b.file.as_ref().is_some_and(|(name,_)|*name==path)));
        if let Some(i) = existing {
            self.select_tool(i, w, cx)
        } else {
            let task = self.chat.as_ref().unwrap().id.clone();
            let page = Browser::new(task, w, cx);
            self.desk_mut()
                .push(tools::Tab::Browser(Box::new(page)), cx)
        }
        let page = self.current_browser_mut().unwrap();
        page.address
            .update(cx, |s, cx| s.set_value(path.clone(), w, cx));
        page.file = Some((path, event));
        let force = page.local_hash.is_none() || !page.is_file();
        self.refresh_html(force, w, cx)
    }
    fn refresh_html(&mut self, force: bool, w: &mut Window, cx: &mut Cx) {
        let Some(page) = self.current_browser_mut() else {
            return;
        };
        let Some((path, event)) = &page.file else {
            return;
        };
        let route = rich::file_route(&page.task, path, *event);
        page.revision += 1;
        page.refresh_pending = false;
        let revision = page.revision;
        let address = page.address.entity_id();
        if force {
            page.error.clear();
            page.state["loading"] = json!(true);
            cx.notify()
        }
        self.job(
            w,
            cx,
            move |api| {
                use std::hash::{Hash, Hasher};
                let html = String::from_utf8(api.content(&route)?.1)?;
                let mut hash = std::hash::DefaultHasher::new();
                html.hash(&mut hash);
                Ok((hash.finish(), format!("{}{html}", rich::FRAME_POLICY)))
            },
            move |app, result, w, cx| {
                let Some(page) = app
                    .browser_by_id(address)
                    .filter(|p| p.revision == revision)
                else {
                    return;
                };
                match result {
                    Ok((hash, html)) => {
                        if !force && page.local_hash == Some(hash) {
                            return;
                        }
                        page.error.clear();
                        if page.surface.is_none() {
                            page.surface = Surface::new(w, 760.).map(Rc::new)
                        }
                        if let Some(view) = &page.surface {
                            page.local_hash = Some(hash);
                            page.state = json!({"loading":true});
                            view.command(10, &html, "");
                        } else {
                            page.error = tr("unavailable");
                            page.state = Value::Null
                        }
                    }
                    Err(error) if force => {
                        page.error = error.to_string();
                        page.state = Value::Null
                    }
                    _ => (),
                }
                cx.notify()
            },
        )
    }
    pub(crate) fn open_picture(
        &mut self,
        path: String,
        event: Option<i64>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(ch) = self.chat.as_ref() else { return };
        let target = ch.input.entity_id();
        let route = rich::file_route(&ch.id, &path, event);
        let renderer = cx.svg_renderer();
        let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
        self.job(
            w,
            cx,
            move |api| {
                let (kind, bytes) = api.content(&route)?;
                let format = document::raster(&path, &kind, &bytes)
                    .ok_or_else(|| anyhow::anyhow!("image"))?;
                rich::Photo::decode(format, bytes, renderer)
            },
            move |app, result, w, cx| {
                if app.panel.is_some()
                    || app
                        .chat
                        .as_ref()
                        .is_none_or(|ch| ch.input.entity_id() != target)
                {
                    return;
                }
                match result {
                    Ok(image) => app.zoom_image(image.view(cx), name, w, cx),
                    Err(error) => app.error = error.to_string(),
                }
                cx.notify()
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::normalize;
    #[test]
    fn browser_addresses() {
        assert_eq!(normalize("localhost:4321/path").unwrap().scheme(), "http");
        assert_eq!(normalize("[::1]:80").unwrap().scheme(), "http");
        assert_eq!(normalize("example.com").unwrap().scheme(), "https");
        assert_eq!(
            normalize("LOCALHOST:4321/hello world").unwrap().as_str(),
            "http://localhost:4321/hello%20world"
        );
        assert!(normalize("not valid").is_none());
        assert!(normalize("file:///etc").is_none());
        assert!(normalize("javascript:alert(1)").is_none());
    }
}
