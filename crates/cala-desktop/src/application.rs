//! Process-level commands survive closing the last macOS window. The window,
//! its Core client, terminal sessions and image resources are released.
use super::*;
use gpui_component::input;
#[cfg(any(target_os = "macos", test))]
pub(crate) mod display;
#[cfg(target_os = "linux")]
mod portal;

actions!(
    cala,
    [
        Quit,
        Hide,
        HideOthers,
        ShowAll,
        Minimize,
        Zoom,
        FullScreen,
        Configure,
        Feishu,
        Lark,
        ManageBindings
    ]
);
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Exit {
    Window,
    Quit,
}

#[derive(Clone, Copy)]
pub(crate) enum Command {
    Configure,
    Feishu,
    Lark,
    Bindings,
    Bot,
    Raise,
    Minimize,
    Zoom,
    FullScreen,
}
#[cfg(any(target_os = "macos", cala_gtk))]
mod native {
    use super::*;
    use std::{
        ffi::{CStr, CString, c_char},
        sync::OnceLock,
    };
    static EVENTS: OnceLock<async_channel::Sender<String>> = OnceLock::new();
    unsafe extern "C" {
        fn cala_app_keys(
            keys: *const c_char,
            callback: extern "C" fn(*const c_char),
            global: bool,
        ) -> bool;
        #[cfg(target_os = "macos")]
        fn cala_app_dock(bytes: *const u8, len: usize);
    }
    extern "C" fn dispatch(event: *const c_char) {
        // Carbon and WKWebView can call us while the GPUI App is already
        // borrowed. Let the main executor deliver after the native event.
        if let Some(tx) = EVENTS.get() {
            let value = unsafe { CStr::from_ptr(event) }.to_string_lossy();
            let _ = tx.try_send(value.into_owned());
        }
    }
    pub(super) fn listen(cx: &mut App) {
        let (tx, rx) = async_channel::unbounded();
        EVENTS.set(tx).unwrap();
        #[cfg(cala_gtk)]
        cx.spawn(async move |cx| {
            unsafe extern "C" {
                fn cala_linux_poll(copy: *mut *mut c_char) -> u64;
                fn cala_release_string(value: *mut c_char);
            }
            loop {
                let mut copy = std::ptr::null_mut();
                let delay = unsafe { cala_linux_poll(&mut copy) };
                if !copy.is_null() {
                    let text = unsafe { CStr::from_ptr(copy) }
                        .to_string_lossy()
                        .into_owned();
                    unsafe { cala_release_string(copy) };
                    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(text)));
                }
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;
            }
        })
        .detach();
        cx.spawn(async move |cx| {
            while let Ok(key) = rx.recv().await {
                cx.update(|cx| {
                    #[cfg(target_os = "macos")]
                    if key.starts_with("display:") {
                        super::display::change(&key, cx);
                        return;
                    }
                    #[cfg(target_os = "macos")]
                    if key == "terminate" {
                        quit(cx);
                        return;
                    }
                    if key == "bot" {
                        invoke(Command::Bot, cx)
                    } else if let Some(win) = main_window(cx) {
                        let _ = win.update(cx, |root, w, cx| {
                            if let Ok(app) = root.view().clone().downcast::<Cala>() {
                                app.update(cx, |a, cx| a.surface_key(&key, w, cx))
                            }
                        });
                    }
                })
            }
        })
        .detach();
    }
    pub(super) fn configure(prefs: &Preferences) -> bool {
        let keys = [
            "bot",
            "close",
            "terminal",
            "newTerminal",
            "newBrowserTab",
            "tools",
            "search",
            "settings",
        ]
        .map(|id| prefs.binding(id));
        let keys = CString::new(serde_json::to_string(&keys).unwrap()).unwrap();
        let register = std::env::var("CALA_GLOBAL_SHORTCUTS").as_deref() != Ok("0");
        let active = unsafe { cala_app_keys(keys.as_ptr(), dispatch, register) };
        register && !active && !prefs.binding("bot").is_empty()
    }
    #[cfg(target_os = "macos")]
    pub(super) fn dock(dark: bool) {
        let data: &[u8] = if dark {
            include_bytes!("../../../assets/desktop/cala.png")
        } else {
            include_bytes!("../../../assets/desktop/cala-light.png")
        };
        unsafe { cala_app_dock(data.as_ptr(), data.len()) }
    }
}
#[cfg(target_os = "macos")]
pub(super) fn watch_edits(dirty: bool) {
    unsafe extern "C" {
        fn cala_watch_edits(dirty: bool);
    }
    unsafe { cala_watch_edits(dirty) }
}

fn quit(cx: &mut App) {
    let Some(win) = main_window(cx) else {
        #[cfg(target_os = "macos")]
        watch_edits(false);
        return cx.quit();
    };
    let _ = win.update(cx, |root, w, cx| {
        if let Ok(view) = root.view().clone().downcast::<Cala>() {
            view.update(cx, |a, cx| a.request_exit(Exit::Quit, w, cx));
        }
    });
}
fn main_window(cx: &App) -> Option<WindowHandle<Root>> {
    cx.windows().into_iter().find_map(|w| w.downcast::<Root>())
}
fn background_test() -> bool {
    cfg!(target_os = "macos") && std::env::var("CALA_TEST_BACKGROUND").as_deref() == Ok("1")
}

fn prepare(cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(1440.), px(868.)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        #[cfg(target_os = "linux")]
        app_id: Some("cala.desktop".into()),
        #[cfg(target_os = "linux")]
        icon: image::load_from_memory(include_bytes!("../../../assets/desktop/cala.png"))
            .ok()
            .map(|v| std::sync::Arc::new(v.thumbnail(128, 128).to_rgba8())),
        titlebar: Some(TitlebarOptions {
            title: Some("Cala".into()),
            ..Default::default()
        }),
        ..Default::default()
    }
}
fn open(
    cx: &mut App,
    command: Command,
    ready: impl FnOnce(WindowHandle<Root>, &mut App) + 'static,
) {
    let prefs = match Preferences::load(&data_dir()) {
        Ok(prefs) => prefs,
        Err(error) => {
            eprintln!("Cala desktop settings: {error}");
            cx.quit();
            return;
        }
    };
    let mut options = prepare(cx);
    if background_test() {
        options.show = false;
        options.focus = false;
    }
    let handle = cx.open_window(options, move |w, cx| {
        let view = cx.new(|cx| Cala::new(prefs, w, cx));
        view.update(cx, |a, cx| a.native_command(command, w, cx));
        cx.new(|cx| Root::new(view, w, cx))
    });
    if !background_test() {
        cx.activate(true);
    }
    cx.spawn(async move |cx| {
        let window = handle.await.expect("open Cala");
        cx.update(|cx| ready(window, cx));
    })
    .detach();
}
fn invoke(command: Command, cx: &mut App) {
    if let Some(win) = main_window(cx) {
        let raise = !background_test()
            && !matches!(
                command,
                Command::Minimize | Command::Zoom | Command::FullScreen
            );
        if raise {
            cx.activate(true)
        }
        let _ = win.update(cx, |root, w, cx| {
            if raise {
                w.activate_window()
            }
            if let Ok(view) = root.view().clone().downcast::<Cala>() {
                view.update(cx, |a, cx| a.native_command(command, w, cx))
            }
        });
    } else {
        open(cx, command, |_, _| {})
    }
}
// An active window is borrowed during GPUI's global action dispatch. Wait
// for it to be returned before looking up the main window and updating it.
fn menu_action<A: Action>(cx: &mut App, command: Command) {
    cx.on_action(move |_: &A, cx| cx.defer(move |cx| invoke(command, cx)));
}

pub(crate) fn run(ready: impl FnOnce(WindowHandle<Root>, &mut App) + 'static) {
    #[cfg(cala_gtk)]
    let platform = if std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty()) {
        // WebKitGTK uses a child X window. Prefer XWayland where available.
        gpui_platform::linux(gpui::WindowingModes::X11)
    } else {
        gpui_platform::application()
    };
    #[cfg(not(cala_gtk))]
    let platform = gpui_platform::application();
    // On macOS the accessory policy keeps isolated tests out of the Dock.
    let platform = if background_test() {
        platform.with_windowing(WindowingRequest::Headless)
    } else {
        platform
    };
    let app = platform.with_assets(Assets);
    app.on_reopen(|cx| invoke(Command::Raise, cx));
    app.run(move |cx| {
        gpui_component::init(cx);
        #[cfg(target_os = "linux")]
        cx.bind_keys([KeyBinding::new("ctrl-shift-z", input::Redo, Some("Input"))]);
        #[cfg(any(target_os = "macos", cala_gtk))]
        native::listen(cx);
        cx.on_action(|_: &Quit, cx| cx.defer(quit));
        cx.on_action(|_: &Hide, cx| cx.hide());
        cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
        cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
        menu_action::<Configure>(cx, Command::Configure);
        menu_action::<Feishu>(cx, Command::Feishu);
        menu_action::<Lark>(cx, Command::Lark);
        menu_action::<ManageBindings>(cx, Command::Bindings);
        menu_action::<Minimize>(cx, Command::Minimize);
        menu_action::<Zoom>(cx, Command::Zoom);
        menu_action::<FullScreen>(cx, Command::FullScreen);
        if cfg!(target_os = "macos") {
            cx.bind_keys([
                KeyBinding::new("cmd-q", Quit, None),
                KeyBinding::new("cmd-h", Hide, None),
                KeyBinding::new("cmd-alt-h", HideOthers, None),
                KeyBinding::new("cmd-m", Minimize, None),
                KeyBinding::new("cmd-ctrl-f", FullScreen, None),
            ]);
        }
        // GPUI 0.3 X11 starts XIM asynchronously. Mapping the first window
        // during startup can send CreateIC with IM id 0 and permanently
        // disable composition. Let the event loop service the handshake
        // before the window manager gives us keyboard focus.
        #[cfg(target_os = "linux")]
        if std::env::var("XMODIFIERS")
            .is_ok_and(|s| s.starts_with("@im=") && s.len() > 4 && s != "@im=none")
            && std::env::var_os("DISPLAY").is_some()
        {
            cx.spawn(async move |cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                cx.update(|cx| open(cx, Command::Raise, ready))
            })
            .detach();
            return;
        }
        open(cx, Command::Raise, ready)
    })
}
pub(crate) fn menus(p: &Preferences, cx: &App) {
    let name =
        |cn: &'static str, en: &'static str| if p.locale.starts_with("zh") { cn } else { en };
    cx.set_menus([
        Menu::new("Cala").items([
            MenuItem::os_submenu(name("服务", "Services"), SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action(name("隐藏 Cala", "Hide Cala"), Hide),
            MenuItem::action(name("隐藏其他", "Hide Others"), HideOthers),
            MenuItem::action(name("全部显示", "Show All"), ShowAll),
            MenuItem::separator(),
            MenuItem::action(name("退出 Cala", "Quit Cala"), Quit),
        ]),
        Menu::new(tr("edit")).items([
            MenuItem::os_action(name("撤销", "Undo"), input::Undo, OsAction::Undo),
            MenuItem::os_action(name("重做", "Redo"), input::Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action(tr("cut"), input::Cut, OsAction::Cut),
            MenuItem::os_action(tr("copy"), input::Copy, OsAction::Copy),
            MenuItem::os_action(tr("paste"), input::Paste, OsAction::Paste),
            MenuItem::os_action(tr("selectAll"), input::SelectAll, OsAction::SelectAll),
        ]),
        Menu::new(name("窗口", "Window")).items([
            MenuItem::action(name("最小化", "Minimize"), Minimize),
            MenuItem::action(name("缩放", "Zoom"), Zoom),
            MenuItem::action(name("切换全屏", "Toggle Full Screen"), FullScreen),
        ]),
        Menu::new(tr("feishuAndLark")).items([
            MenuItem::action(
                tr("nativeFeishu").replace("{brand}", &tr("feishu")) + "…",
                Feishu,
            ),
            MenuItem::action(tr("nativeFeishu").replace("{brand}", "Lark") + "…", Lark),
            MenuItem::action(tr("manageBindings"), ManageBindings),
        ]),
        Menu::new(tr("setupMenu")).items([MenuItem::action(tr("openSetup"), Configure)]),
    ]);
}
impl Cala {
    // GPUI drops its windows before awaiting on_app_quit futures. Keep this
    // window alive until the last serial file save has been acknowledged.
    pub(super) fn request_exit(&mut self, exit: Exit, w: &mut Window, cx: &mut Cx) -> bool {
        self.pending_exit = None;
        let edits = self.flush_edits(w, cx);
        if !edits.is_empty() {
            if !self.show_failed_edit(&edits, w, cx) {
                self.pending_exit = Some(exit);
            }
            return false;
        }
        if !self.save_for_exit(exit, cx) {
            return false;
        }
        // Native termination is a fallback. This window has already flushed.
        self.exit_observer.take();
        #[cfg(target_os = "macos")]
        watch_edits(false);
        if exit == Exit::Quit {
            cx.quit();
            return false;
        }
        true
    }
    pub(crate) fn sync_dock(&self) {
        #[cfg(target_os = "macos")]
        native::dock(self.prefs.dock == "dark")
    }
    pub(crate) fn sync_bindings(&mut self, _cx: &mut Cx) {
        #[cfg(any(target_os = "macos", cala_gtk))]
        {
            let conflict = native::configure(&self.prefs);
            #[cfg(target_os = "linux")]
            if std::env::var_os("DISPLAY").is_none_or(|v| v.is_empty()) {
                self.bind_portal(_cx);
                return;
            }
            self.shortcut_conflict = conflict;
        }
        #[cfg(all(target_os = "linux", not(cala_gtk)))]
        self.bind_portal(_cx);
    }
    pub(crate) fn native_command(&mut self, command: Command, w: &mut Window, cx: &mut Cx) {
        match command {
            Command::Raise => return,
            Command::Zoom => return w.zoom_window(),
            Command::Minimize => return w.minimize_window(),
            Command::FullScreen => return w.toggle_fullscreen(),
            _ if !self.sync.connected => {
                self.deferred_command = Some(command);
                return;
            }
            Command::Bot => {
                if !self.record_bot_shortcut(w, cx) {
                    self.bot_shortcut(w, cx)
                }
            }
            _ if self.panel.is_some() => return,
            Command::Configure => self.go(Page::Setup(0), w, cx),
            Command::Bindings => self.open_binding_menu(w, cx),
            Command::Feishu | Command::Lark => self.start_connection(
                if matches!(command, Command::Lark) {
                    "lark"
                } else {
                    "feishu"
                },
                w,
                cx,
            ),
        }
        cx.notify()
    }
    pub(crate) fn bot_shortcut(&mut self, w: &mut Window, cx: &mut Cx) {
        if matches!(self.page, Page::Setup(_)) || self.busy {
            return;
        }
        if self.panel == Some(Panel::Search) {
            self.back(w, cx)
        }
        if self.panel.is_some() {
            return;
        }
        if self.tools_visible() {
            self.hide_tools(w, cx)
        }
        if self.prefs.bot_dictation {
            self.bot_dictate(w, cx)
        } else {
            self.show_bot_chat(w, cx)
        }
    }
}
