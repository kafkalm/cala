use super::*;
use pty::{Link, Output};
use std::collections::BTreeMap;
use std::ops::Range;
mod graphics;
mod links;
mod screen;
mod suggestions;
use alacritty_terminal::{
    term::{TermMode, cell::Flags},
    vte::ansi::{Color as Ansi, NamedColor, Rgb as AnsiRgb},
};
use screen::{Emulator, Screen, append_cell, parser};

#[derive(Clone, Serialize, Deserialize)]
pub(crate) enum Layout {
    Leaf(usize),
    Split {
        right: bool,
        fraction: f32,
        left: Box<Layout>,
        other: Box<Layout>,
    },
}
impl Layout {
    fn ids(&self, out: &mut Vec<usize>) {
        match self {
            Self::Leaf(i) => out.push(*i),
            Self::Split { left, other, .. } => {
                left.ids(out);
                other.ids(out)
            }
        }
    }
    fn replace(&mut self, i: usize, with: Option<Self>) -> bool {
        match self {
            Self::Leaf(n) if *n == i => {
                if let Some(next) = with {
                    *self = next
                } else {
                    return true;
                }
            }
            Self::Leaf(_) => (),
            Self::Split { left, other, .. } => {
                if left.replace(i, with.clone()) {
                    *self = (**other).clone()
                } else if other.replace(i, with) {
                    *self = (**left).clone()
                }
            }
        }
        false
    }
    fn change(&mut self, id: usize, new: f32) {
        if let Self::Split {
            fraction,
            left,
            other,
            ..
        } = self
        {
            if other.first() == id {
                *fraction = new
            } else {
                left.change(id, new);
                other.change(id, new)
            }
        }
    }
    fn first(&self) -> usize {
        match self {
            Self::Leaf(n) => *n,
            Self::Split { left, .. } => left.first(),
        }
    }
}

#[derive(Clone, Copy)]
enum Op {
    Right,
    Down,
    Next,
    Zoom,
    Close,
}
fn pane_op(prefs: &Preferences, key: &str, multiple: bool) -> Option<Op> {
    [
        ("splitRight", Op::Right),
        ("splitDown", Op::Down),
        ("nextPane", Op::Next),
        ("zoomPane", Op::Zoom),
    ]
    .into_iter()
    .find_map(|(name, op)| {
        ((multiple || matches!(op, Op::Right | Op::Down)) && prefs.matches_key(name, key))
            .then_some(op)
    })
}
mod layout;
use layout::Drag;
pub(crate) struct Panes {
    parent: WeakEntity<Cala>,
    layout: Layout,
    shells: BTreeMap<usize, Entity<Shell>>,
    selected: usize,
    zoom: bool,
    key: String,
    core: Core,
    task: String,
    drag: Option<Drag>,
    viewport: Size<Pixels>,
    scroll: ScrollHandle,
    follow: bool,
}
impl Panes {
    pub fn new(
        parent: WeakEntity<Cala>,
        core: Core,
        (task, number): (String, usize),
        layout: Option<Layout>,
        directory: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let key = format!("{task}/{number}");
        let layout = layout.unwrap_or(Layout::Leaf(0));
        let selected = layout.first();
        let mut this = Self {
            parent,
            key,
            core,
            task,
            layout,
            selected,
            shells: BTreeMap::new(),
            zoom: false,
            drag: None,
            viewport: Size::default(),
            scroll: ScrollHandle::new(),
            follow: true,
        };
        let mut ids = vec![];
        this.layout.ids(&mut ids);
        for id in ids {
            this.add(id, directory.clone(), w, cx)
        }
        this.focus(w, cx);
        this
    }
    fn add(
        &mut self,
        id: usize,
        directory: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let owner = cx.weak_entity();
        let shell = cx.new(|cx| {
            Shell::new(
                owner,
                id,
                self.core.clone(),
                self.task.clone(),
                directory,
                w,
                cx,
            )
        });
        self.shells.insert(id, shell);
    }
    pub fn focus(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(s) = self.shells.get(&self.selected) {
            s.read(cx).focus.clone().focus(w, cx)
        }
    }
    pub(crate) fn count(&self) -> usize {
        if self.zoom { 1 } else { self.shells.len() }
    }
    fn persist(&self, cx: &mut Context<Self>) {
        let key = self.key.clone();
        let value = self.layout.clone();
        let parent = self.parent.clone();
        cx.defer(move |cx| {
            let _ = parent.update(cx, |a, _| {
                if matches!(value, Layout::Leaf(_)) {
                    a.prefs.pane_layouts.remove(&key);
                } else {
                    a.prefs.pane_layouts.insert(key, value);
                }
                a.prefs.save()
            });
        });
    }
    pub(crate) fn close_split(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.shells.len() < 2 {
            return false;
        }
        self.command(self.selected, Op::Close, w, cx);
        true
    }
    fn command(&mut self, id: usize, op: Op, w: &mut Window, cx: &mut Context<Self>) {
        if !self.shells.contains_key(&id) {
            return;
        }
        self.selected = id;
        match op {
            Op::Right | Op::Down => {
                let next = self.shells.keys().last().copied().unwrap_or(0) + 1;
                self.add(next, None, w, cx);
                self.layout.replace(
                    id,
                    Some(Layout::Split {
                        right: matches!(op, Op::Right),
                        fraction: 0.5,
                        left: Box::new(Layout::Leaf(id)),
                        other: Box::new(Layout::Leaf(next)),
                    }),
                );
                self.selected = next;
                self.zoom = false;
                self.persist(cx);
            }
            Op::Next => {
                let mut ids = vec![];
                self.layout.ids(&mut ids);
                let n = ids.iter().position(|x| *x == id).unwrap_or_default();
                self.selected = ids[(n + 1) % ids.len()]
            }
            Op::Zoom => self.zoom = !self.zoom && self.shells.len() > 1,
            Op::Close if self.shells.len() == 1 => return,
            Op::Close => {
                let mut ids = Vec::new();
                self.layout.ids(&mut ids);
                let index = ids.iter().position(|n| *n == id).unwrap();
                self.shells.remove(&id);
                self.layout.replace(id, None);
                self.selected = ids
                    .get(index + 1)
                    .copied()
                    .unwrap_or_else(|| ids[index - 1]);
                self.zoom = false;
                self.persist(cx);
            }
        }
        self.follow = true;
        self.focus(w, cx);
        cx.notify()
    }
}

#[derive(PartialEq, Eq)]
enum Phase {
    Connecting,
    Ready,
    Offline,
    Ended,
}

type Pos = (u16, u16);

fn terminal_hello((rows, cols): Pos, after: u32, session: &str, directory: Option<&str>) -> Value {
    let mut hello = json!({"cols":cols,"rows":rows,"after":after});
    if !session.is_empty() {
        hello["resume"] = json!(session);
    } else if let Some(directory) = directory {
        hello["directory"] = json!(directory);
    }
    hello
}
type ShellCx<'a> = Context<'a, Shell>;
struct Shell {
    suggestions: suggestions::Suggestions,
    hover_cell: Option<Pos>,
    last_motion: Option<(Pos, u16)>,
    hover_link: Option<Range<Pos>>,
    pending_link: Option<gpui::Task<()>>,
    graphics: graphics::Layer,
    _key_listener: Subscription,
    owner: WeakEntity<Panes>,
    id: usize,
    core: Core,
    task: String,
    directory: Option<String>,
    focus: FocusHandle,
    pty: Link,
    received: u32,
    phase: Phase,
    status: String,
    session: Value,
    parser: Emulator,
    bounds: Bounds<Pixels>,
    marked: String,
    marked_selection: Range<usize>,
    history_wheel: f32,
    application_wheel: f32,
    history_seek: std::rc::Rc<std::cell::Cell<Option<usize>>>,
    advance: f32,
    generation: u64,
    caret: bool,
}
const H: f32 = 18.;
// GPUI reports three lines per Linux wheel notch. xterm scrolls 50 px,
// retains the fractional row and rounds the viewport to the nearest cell.
// A terminal application reading mouse reports handles its own scrolling.
fn wheel_rows(event: &ScrollEvent, remainder: &mut f32, history: bool) -> i32 {
    let step = if history && cfg!(target_os = "linux") {
        50. / 3.
    } else {
        H
    };
    let mut delta = f32::from(event.delta.pixel_delta(px(step)).y);
    // xterm MouseService uses a separate accumulator for applications.
    // A touchpad flick should not fling a full-screen editor many pages.
    if !history {
        if event.modifiers.shift {
            return 0;
        }
        if event.delta.precise() && delta.abs() < 50. {
            delta *= 0.3;
        }
    }
    if event.modifiers.alt || !history && event.modifiers.control {
        delta *= 5.;
    }
    *remainder += delta;
    let rows = *remainder / H;
    let count = if history { rows.round() } else { rows.trunc() } as i32;
    *remainder -= count as f32 * H;
    if history { count } else { count.signum() }
}

// xterm FitAddon reserves its own 14px track, independent of the OS.
// Its WebGL glyph atlas snaps the horizontal advance down to a device pixel.
const TRACK: f32 = 14.;
const SCROLLBACK: usize = 5000;
fn cell_width(advance: f32, scale: f32) -> f32 {
    if cfg!(target_os = "macos") {
        (advance * scale).floor() / scale
    } else {
        advance
    }
}

fn grid_size(bounds: Size<Pixels>, cell: f32) -> Option<Pos> {
    // During mount and splits the pane can collapse for a frame. Keep the live
    // PTY size until it fits. Allow enough space for a full-width glyph.
    let rows = ((f32::from(bounds.height) / H) as u16).min(500);
    let cols = (((f32::from(bounds.width).floor() - TRACK) / cell) as u16).min(1000);
    (rows >= 2 && cols >= 2).then_some((rows, cols))
}
impl Shell {
    fn new(
        owner: WeakEntity<Panes>,
        id: usize,
        core: Core,
        task: String,
        directory: Option<String>,
        w: &mut Window,
        cx: &mut ShellCx,
    ) -> Self {
        let focus = cx.focus_handle();
        let weak = cx.weak_entity();
        let watch = focus.clone();
        let listener = cx.intercept_keystrokes(move |e, w, cx| {
            if watch.is_focused(w) {
                let _ = weak.update(cx, |s, cx| s.key(e, w, cx));
            }
        });
        cx.on_blur(&focus, w, |s, _, cx| {
            s.suggestions.close();
            cx.notify()
        })
        .detach();
        cx.on_release(|s: &mut Shell, cx| s.graphics.release(cx))
            .detach();
        let font = w.text_system().resolve_font(&font(MONO));
        let advance = f32::from(w.text_system().layout_width(font, px(13.), 'W'));
        let s = Self {
            advance,
            graphics: Default::default(),
            suggestions: Default::default(),
            hover_cell: None,
            last_motion: None,
            hover_link: None,
            pending_link: None,
            _key_listener: listener,
            owner,
            id,
            core,
            task,
            directory,
            focus,
            pty: Link::default(),
            received: 0,
            phase: Phase::Connecting,
            status: String::new(),
            session: Value::Null,
            parser: parser((24, 80)),
            bounds: Bounds::default(),
            marked: String::new(),
            marked_selection: 0..0,
            history_wheel: 0.,
            application_wheel: 0.,
            history_seek: Default::default(),
            generation: 0,
            caret: true,
        };

        cx.spawn_in(w, async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(570))
                    .await;
                if weak
                    .update_in(cx, |s, w, cx| {
                        if w.is_window_active()
                            && !cx.reduce_motion()
                            && s.focus.is_focused(w)
                            && s.phase == Phase::Ready
                            && s.parser.screen.mode(TermMode::SHOW_CURSOR)
                        {
                            s.caret = !s.caret;
                            cx.notify()
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        s
    }
    fn connect(&mut self, w: &mut Window, cx: &mut ShellCx) {
        let (rows, cols) = self.parser.screen.size();
        self.phase = Phase::Connecting;
        self.pending_link = None;
        self.status.clear();
        let session = self.session.s("id");
        let hello = terminal_hello(
            (rows, cols),
            self.received,
            session,
            self.directory.as_deref(),
        );
        if session.is_empty() {
            self.graphics.release(cx);
            self.parser = parser((rows, cols))
        }
        let (pty, rx) = pty::connect(self.core.clone(), self.task.clone(), hello);
        self.pty = pty;
        self.generation += 1;
        let generation = self.generation;
        let scale = w.scale_factor();
        let cell = self.graphics.cell;
        cx.spawn_in(w, async move |weak, cx| {
            let mut decoder = graphics::Decoder::default();
            decoder.scale = scale;
            decoder.cell = cell;
            while let Ok(part) = rx.recv().await {
                let mut batch = Vec::new();
                let mut part = part;
                loop {
                    let commands = if let Output::Data(_, ref data) = part
                        && decoder.relevant(data)
                    {
                        let bytes = data.clone();
                        let (next, commands) = cx
                            .background_executor()
                            .spawn(async move {
                                let parsed = decoder.parse(&bytes);
                                (decoder, parsed)
                            })
                            .await;
                        decoder = next;
                        Some(commands)
                    } else {
                        None
                    };
                    // Deliver images immediately; don't queue multiple decoded
                    // bitmaps while waiting for the next frame.
                    let stop = commands.as_ref().is_some_and(|v| {
                        v.iter().any(|c| !matches!(c, graphics::Command::Text(_)))
                    });
                    batch.push((part, commands));
                    if stop || batch.len() == 16 {
                        break;
                    }
                    let Ok(next) = rx.try_recv() else { break };
                    part = next
                }
                if weak
                    .update(cx, |s, cx| {
                        if generation != s.generation {
                            return false;
                        }
                        for (part, commands) in batch {
                            s.receive(part, commands, cx)
                        }
                        if let Some(rows) = s.parser.menu.take() {
                            s.next_suggestions(rows, cx)
                        }
                        cx.notify();
                        true
                    })
                    .ok()
                    != Some(true)
                {
                    return;
                }
            }
            let _ = weak.update(cx, |s, cx| {
                if generation == s.generation && s.phase != Phase::Ended {
                    s.phase = Phase::Offline;
                    cx.notify()
                }
            });
        })
        .detach();
    }
    fn receive(
        &mut self,
        part: Output,
        commands: Option<Vec<graphics::Command>>,
        cx: &mut ShellCx,
    ) {
        match part {
            Output::State(v) if !v.s("id").is_empty() => {
                self.parser.history.start(v.s("cwd"));
                self.session = v;
                self.phase = Phase::Ready;
                self.caret = true;
            }
            Output::State(v) if !v.s("error").is_empty() => {
                self.phase = Phase::Offline;
                self.status = v.s("error").to_owned()
            }
            Output::State(v) => {
                self.phase = Phase::Ended;
                self.status = tr("terminalExited");
                if let Some(code) = v["exit"].as_i64() {
                    self.status.push_str(&format!(" ({code})"))
                }
                self.received = 0;
                self.session["id"] = Value::Null
            }
            Output::Data(seq, bytes) => {
                self.received = seq;
                self.hover_cell = None;
                self.hover_link = None;
                if let Some(commands) = commands {
                    self.graphics.consume(commands, &mut self.parser, cx)
                } else {
                    self.parser.process(&bytes);
                    self.graphics.trim(&self.parser, cx)
                }
                if let Some(cwd) = self.parser.cwd.take() {
                    self.session["cwd"] = Value::String(cwd)
                }
                if !self
                    .parser
                    .screen
                    .mode(TermMode::MOUSE_MOTION | TermMode::MOUSE_DRAG)
                {
                    self.last_motion = None;
                }
                self.pty.write(&self.parser.response);
                self.parser.response.clear();
                self.pty.ack(seq);
            }
            Output::Failed(msg) => {
                self.status = msg;
                self.phase = Phase::Offline
            }
        }
    }
    fn measure(&mut self, b: Bounds<Pixels>, w: &mut Window, cx: &mut ShellCx) {
        self.bounds = b;
        let Some((rows, cols)) = grid_size(b.size, self.graphics.cell) else {
            return;
        };
        // Send the first real grid to the shell. Starting at 80x24 and then
        // immediately shrinking a split changes the first zsh prompt and wraps.
        if self.generation == 0 {
            self.parser.screen.set_size(rows, cols);
            self.connect(w, cx);
        } else if (rows, cols) != self.parser.screen.size() {
            self.parser.resize(rows, cols, &mut self.graphics);
            self.graphics.trim(&self.parser, cx);
            self.scroll_history(self.parser.screen.scrollback());
            self.pty.resize(cols, rows)
        }
    }
    fn send(&mut self, data: &[u8], cx: &mut ShellCx) {
        self.clear_link(cx);
        // Each connection owns a fresh queue. Preserve keystrokes while the
        // shell opens and discard them with that connection on failure.
        if matches!(self.phase, Phase::Connecting | Phase::Ready) {
            self.input_suggestions(data, cx);
            self.parser.screen.set_scrollback(0);
            self.pty.write(data);
            self.caret = true;
            self.parser.clear_selection();
            cx.notify()
        }
    }
    fn paste_text(&mut self, value: &str, cx: &mut ShellCx) {
        let value = value.replace("\r\n", "\r").replace('\n', "\r");
        if self.parser.screen.mode(TermMode::BRACKETED_PASTE) {
            self.send(
                format!("\x1b[200~{}\x1b[201~", value.replace("\x1b[201~", "")).as_bytes(),
                cx,
            );
        } else {
            self.send(value.as_bytes(), cx)
        }
    }
    fn command(&mut self, op: Op, w: &mut Window, cx: &mut ShellCx) {
        let id = self.id;
        let owner = self.owner.clone();
        w.defer(cx, move |w, cx| {
            let _ = owner.update(cx, |p, cx| p.command(id, op, w, cx));
        });
    }
    fn select(&mut self, w: &mut Window, cx: &mut ShellCx) {
        let _ = self.owner.update(cx, |p, cx| {
            p.follow = p.selected != self.id;
            p.selected = self.id;
            cx.notify()
        });
        self.focus.focus(w, cx);
        self.caret = true;
        cx.notify()
    }
}

fn cursor_key(code: &str, app: bool, modifier: u8) -> String {
    if modifier != 1 {
        format!("\x1b[1;{modifier}{code}")
    } else if app {
        format!("\x1bO{code}")
    } else {
        format!("\x1b[{code}")
    }
}

fn page_scroll(k: &Keystroke, screen: &Screen) -> Option<usize> {
    if !k.modifiers.shift {
        return None;
    }
    let page = usize::from(screen.size().0 - 1);
    let back = screen.scrollback();
    match k.key.as_str() {
        "pageup" => Some((back + page).min(screen.available())),
        "pagedown" => Some(back.saturating_sub(page)),
        _ => None,
    }
}

fn sequence(k: &Keystroke, app: bool, alternate: bool) -> Option<String> {
    let m = k.modifiers;
    let key = k.key.as_str();
    // xterm's evaluateKeyboardEvent uses the modifier bit mask plus one.
    let f =
        1 + (m.shift as u8) + 2 * (m.alt as u8) + 4 * (m.control as u8) + 8 * (m.platform as u8);
    let tilde = |code| {
        if f == 1 {
            format!("\x1b[{code}~")
        } else {
            format!("\x1b[{code};{f}~")
        }
    };
    // SessionTerminal's custom Command bindings only apply to the normal buffer.
    let command = m.platform && !m.alt && !m.shift && !m.control && !alternate;
    let s = match key {
        "backspace" if command => "\x15",
        "left" if command => "\x01",
        "right" if command => "\x05",
        "enter" if m.alt => "\x1b\r",
        "enter" => "\r",
        "escape" if m.alt => "\x1b\x1b",
        "escape" => "\x1b",
        "tab" if m.shift => "\x1b[Z",
        "tab" => "\t",
        "backspace" if m.alt && m.control => "\x1b\x08",
        "backspace" if m.control => "\x08",
        "backspace" if m.alt => "\x1b\x7f",
        "backspace" => "\x7f",
        "delete" => return Some(tilde(3)),
        "insert" if m.shift || m.control => return None,
        "insert" => "\x1b[2~",
        "pageup" if m.control => return Some(tilde(5)),
        "pagedown" if m.control => return Some(tilde(6)),
        "pageup" => "\x1b[5~",
        "pagedown" => "\x1b[6~",
        "up" | "down" | "left" | "right" if m.platform => return None,
        "up" => return Some(cursor_key("A", app, f)),
        "down" => return Some(cursor_key("B", app, f)),
        "right" => return Some(cursor_key("C", app, f)),
        "left" => return Some(cursor_key("D", app, f)),
        "home" => return Some(cursor_key("H", app, f)),
        "end" => return Some(cursor_key("F", app, f)),
        "f1" => return Some(cursor_key("P", true, f)),
        "f2" => return Some(cursor_key("Q", true, f)),
        "f3" => return Some(cursor_key("R", true, f)),
        "f4" => return Some(cursor_key("S", true, f)),
        "f5" => return Some(tilde(15)),
        "f6" => return Some(tilde(17)),
        "f7" => return Some(tilde(18)),
        "f8" => return Some(tilde(19)),
        "f9" => return Some(tilde(20)),
        "f10" => return Some(tilde(21)),
        "f11" => return Some(tilde(23)),
        "f12" => return Some(tilde(24)),
        _ if m.platform => return None,
        "space" if m.alt && m.control => "\x1b\0",
        "space" if m.alt => "\x1b ",
        _ if m.alt && key.len() == 1 => {
            let mut c = key.as_bytes()[0];
            if c.is_ascii_alphabetic() {
                c = if m.control {
                    c & 31
                } else if m.shift {
                    c.to_ascii_uppercase()
                } else {
                    c
                };
            }
            return Some(format!("\x1b{}", char::from(c)));
        }
        _ if !m.control => return None,
        // GPUI macOS folds Shift into punctuation, e.g. Ctrl+Shift+2 becomes Ctrl+@.
        "2" if m.shift => "\0",
        "6" if m.shift => "\x1e",
        "-" if m.shift => "\x1f",
        "@" => "\0",
        "^" => "\x1e",
        "_" => "\x1f",
        _ if m.shift => return None,
        "space" => "\0",
        "3" => "\x1b",
        "4" => "\x1c",
        "5" => "\x1d",
        "6" => "\x1e",
        "7" | "/" => "\x1f",
        "8" => "\x7f",
        _ if key.len() == 1 => {
            let key = key.as_bytes()[0].to_ascii_uppercase();
            if (b'A'..=b']').contains(&key) {
                return Some(char::from(key & 31).to_string());
            }
            return None;
        }
        _ => return None,
    };
    Some(s.into())
}

impl Shell {
    fn key(&mut self, ev: &KeystrokeEvent, w: &mut Window, cx: &mut ShellCx) {
        self.clear_link(cx);
        let k = &ev.keystroke;
        let m = k.modifiers;
        if !self.marked.is_empty() {
            return;
        }
        if k.key == "c"
            && (m.platform || m.control)
            && gpui_base::TextSelection::has_selection(w, cx)
        {
            // A drag in the path or message history must not interrupt the PTY.
            return;
        }
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let Some(parent) = owner.read(cx).parent.upgrade() else {
            return;
        };
        // Let the copy menu consume Enter and Escape before they reach the PTY.
        if w.default_prevented()
            || parent.read(cx).popup.selection.is_some()
            || parent.read(cx).held_actions.contains(&k.key)
        {
            return;
        }
        if self.suggest_key(k, cx) {
            cx.stop_propagation();
            w.prevent_default();
            return;
        }
        let app = self.parser.screen.mode(TermMode::APP_CURSOR);
        let alt = self.parser.screen.alternate_screen();
        let key = shortcuts::chord(k);
        let owner = owner.read(cx);
        let prefs = &parent.read(cx).prefs;
        match k.key.as_str() {
            // The key-down handler below suppresses repeated pane actions.
            _ if pane_op(prefs, &key, owner.shells.len() > 1).is_some() => return,
            _ if [
                "close",
                "terminal",
                "tools",
                "newTerminal",
                "newBrowserTab",
                "bot",
            ]
            .into_iter()
            .any(|id| prefs.binding(id) == key) =>
            {
                return;
            }
            _ if k.key == "c" && (m.platform || m.control && m.shift)
                || k.key == "insert" && m.control =>
            {
                if let Some(text) = self.parser.selection_text() {
                    copy_string(text, cx)
                }
            }
            "v" if m.platform || m.control && m.shift => {
                if let Some(i) = cx.read_from_clipboard() {
                    self.paste(i, w, cx)
                }
            }
            "a" if cfg!(target_os = "macos") && m.platform && !m.shift && !m.control && !m.alt => {
                self.parser.select_all();
                cx.notify()
            }
            "k" if m.platform && !alt && !m.shift && !m.control && !m.alt => {
                self.graphics.release(cx);
                self.parser
                    .erase(graphics::Clear::Visible, &mut self.graphics);
                self.parser
                    .erase(graphics::Clear::History, &mut self.graphics);
                self.parser.process(b"\x1b[H");
                self.send(b"\x0c", cx)
            }
            _ => {
                if let Some(back) = page_scroll(k, &self.parser.screen) {
                    self.scroll_history(back);
                    cx.notify()
                } else if let Some(data) = sequence(k, app, alt) {
                    self.send(data.as_bytes(), cx)
                } else {
                    return;
                }
            }
        }
        cx.stop_propagation();
        w.prevent_default()
    }
    fn pos(&self, p: Point<Pixels>) -> Pos {
        let delta = p - self.bounds.origin;
        let (rows, cols) = self.parser.screen.size();
        (
            ((f32::from(delta.y) / H) as u16).min(rows - 1),
            ((f32::from(delta.x) / self.graphics.cell).round() as u16).min(cols),
        )
    }
    fn mouse_event(
        &mut self,
        code: u16,
        position: Point<Pixels>,
        up: bool,
        mods: Modifiers,
    ) -> bool {
        let screen = &self.parser.screen;
        if !screen.mode(TermMode::MOUSE_MODE) {
            return false;
        }
        // Selection rounds to the nearest caret boundary. Mouse reports
        // address the cell under the pointer, including its right half.
        let (rows, cols) = screen.size();
        let (y, x) = self.point_cell(position);
        let (y, x) = (y.min(rows - 1), x.min(cols - 1));
        let code = code
            | (u16::from(mods.shift) * 4)
            | (u16::from(mods.alt) * 8)
            | (u16::from(mods.control) * 16);
        // xterm only forwards motion when the button, modifiers or cell
        // change. Do not send a PTY message for every pixel of a pointer move.
        if code & 32 != 0 {
            let motion = ((y, x), code);
            if self.last_motion.replace(motion) == Some(motion) {
                return true;
            }
        } else {
            self.last_motion = None;
        }
        let seq = if screen.mode(TermMode::SGR_MOUSE) {
            format!(
                "\x1b[<{code};{};{}{}",
                x + 1,
                y + 1,
                if up { "m" } else { "M" }
            )
            .into_bytes()
        } else {
            if x > 222 || y > 222 {
                return true;
            }
            vec![
                27,
                91,
                77,
                32 + (if up { code | 3 } else { code }) as u8,
                33 + x as u8,
                33 + y as u8,
            ]
        };
        self.pty.write(&seq);
        true
    }
    fn down(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut ShellCx) {
        self.suggestions.close();
        self.select(w, cx);
        let force_selection = !cfg!(target_os = "macos") && e.modifiers.shift;
        if !force_selection && self.mouse_event(0, e.position, false, e.modifiers) {
            self.parser.clear_selection();
            return;
        }
        let (y, x) = self.pos(e.position);
        let screen = &self.parser.screen;
        // xterm extends from the existing anchor only in local selection
        // mode. A forced selection in a mouse-reporting TUI starts afresh.
        if e.modifiers.shift && !screen.mode(TermMode::MOUSE_MODE) {
            self.parser.extend((y, x));
            return;
        }
        let cols = screen.size().1;
        let cell = |i: u16| {
            screen
                .cell(y, i)
                .is_some_and(|c| !c.c.is_whitespace() || c.flags.contains(Flags::WIDE_CHAR_SPACER))
        };
        let mut a = x;
        let mut b = x;
        while a > 0 && cell(a - 1) {
            a -= 1
        }
        while b < cols && cell(b) {
            b += 1
        }
        if e.click_count > 2 {
            self.parser.select((y, 0)..(y, cols))
        } else if e.click_count == 2 {
            self.parser.select((y, a)..(y, b))
        } else {
            self.parser.select((y, x)..(y, x))
        }
    }
    fn wheel(&mut self, e: &ScrollEvent, _: &mut Window, cx: &mut ShellCx) {
        self.suggestions.close();
        self.hover_cell = None;
        self.hover_link = None;
        let screen = &self.parser.screen;
        let history = !screen.alternate_screen() && !screen.mode(TermMode::MOUSE_MODE);
        let remainder = if history {
            &mut self.history_wheel
        } else {
            &mut self.application_wheel
        };
        let by = wheel_rows(e, remainder, history);
        if by == 0 {
            return;
        }
        if self.mouse_event(if by > 0 { 64 } else { 65 }, e.position, false, e.modifiers) {
            return;
        }
        if self.parser.screen.alternate_screen() {
            let dir = if by > 0 { "A" } else { "B" };
            let key = cursor_key(dir, self.parser.screen.mode(TermMode::APP_CURSOR), 1);
            self.send(key.as_bytes(), cx);
        } else {
            let back = (self.parser.screen.scrollback() as i32 + by).max(0) as usize;
            self.scroll_history(back);
            cx.notify()
        }
    }
    fn scroll_history(&mut self, back: usize) {
        self.parser.screen.set_scrollback(back);
        self.suggestions.close();
        self.hover_cell = None;
        self.hover_link = None;
    }
    fn cursor_point(&self) -> Point<Pixels> {
        let (y, x) = self.parser.screen.cursor_position();
        self.bounds.origin + point(px(x as f32 * self.graphics.cell), px(y as f32 * H))
    }

    // Composition text is painted as a shaped line, not as terminal cells.
    // Share its geometry with the input method for CJK, emoji and combining marks.
    fn preedit(&self, color: Hsla, w: &Window) -> (Point<Pixels>, ShapedLine) {
        let run = text_run(self.marked.len(), color, false, false, true, false);
        let line = w
            .text_system()
            .shape_line(self.marked.clone().into(), px(13.), &[run], None);
        let mut origin = self.cursor_point();
        origin.x = origin
            .x
            .min(self.bounds.right() - line.width)
            .max(self.bounds.left());
        (origin, line)
    }
}

fn marked_byte(text: &str, utf16: usize) -> usize {
    let mut end = 0;
    for (byte, ch) in text.char_indices() {
        end += ch.len_utf16();
        if end > utf16 {
            return byte;
        }
    }
    text.len()
}

impl EntityInputHandler for Shell {
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut ShellCx,
    ) -> Option<String> {
        String::from_utf16(self.marked.encode_utf16().collect::<Vec<_>>().get(r)?).ok()
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut ShellCx,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.marked_selection.clone(),
            reversed: false,
        })
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut ShellCx) -> Option<Range<usize>> {
        (!self.marked.is_empty()).then(|| 0..self.marked.encode_utf16().count())
    }
    fn unmark_text(&mut self, _: &mut Window, cx: &mut ShellCx) {
        self.marked.clear();
        self.marked_selection = 0..0;
        cx.notify()
    }
    fn paste(&mut self, item: ClipboardItem, _: &mut Window, cx: &mut ShellCx) {
        if let Some(text) = item.text() {
            self.paste_text(&text, cx)
        } else if let Ok(paths) = completion::paste_files(&item) {
            let quoted = paths
                .iter()
                .map(|p| format!("'{}'", p.to_string_lossy().replace('\'', "'\\''")))
                .collect::<Vec<_>>()
                .join(" ");
            self.paste_text(&quoted, cx)
        }
    }
    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        w: &mut Window,
        cx: &mut ShellCx,
    ) {
        self.unmark_text(w, cx);
        self.send(text.as_bytes(), cx)
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        r: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut ShellCx,
    ) {
        self.marked = text.to_owned();
        let end = text.encode_utf16().count();
        self.marked_selection = r.unwrap_or(end..end);
        cx.notify()
    }
    fn bounds_for_range(
        &mut self,
        r: Range<usize>,
        _: Bounds<Pixels>,
        w: &mut Window,
        _: &mut ShellCx,
    ) -> Option<Bounds<Pixels>> {
        if self.marked.is_empty() {
            return Some(Bounds::new(
                self.cursor_point(),
                size(px(self.graphics.cell), px(H)),
            ));
        }
        let (origin, line) = self.preedit(gpui::black(), w);
        let start = line.x_for_index(marked_byte(&self.marked, r.start));
        let end = line.x_for_index(marked_byte(&self.marked, r.end));
        Some(Bounds::new(
            origin + point(start, px(0.)),
            size((end - start).max(px(1.)), px(H)),
        ))
    }
    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        w: &mut Window,
        _: &mut ShellCx,
    ) -> Option<usize> {
        if self.marked.is_empty() {
            return Some(0);
        }
        let (origin, line) = self.preedit(gpui::black(), w);
        let byte = line.closest_index_for_x(p.x - origin.x);
        Some(self.marked[..byte].encode_utf16().count())
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Palette(pub [u32; 20]);
impl Palette {
    pub(crate) fn settings(name: &str, dark: bool) -> Self {
        static COLORS: std::sync::OnceLock<HashMap<String, Palette>> = std::sync::OnceLock::new();
        let set = COLORS.get_or_init(|| {
            // Read the same ordered ANSI tables as the Electron terminal.
            let source = include_str!("../../../desktop/src/shared/session/terminalThemes.ts");
            source
                .match_indices("palette('#")
                .filter_map(|(idx, _)| {
                    let prefix = source[..idx].rsplit('\n').next()?.trim();
                    let name = prefix
                        .trim_start_matches("const ")
                        .trim_end_matches(['=', ':'])
                        .trim_matches('\'');
                    let block = source[idx..].split_once(')')?.0;
                    let colors = block
                        .split("'#")
                        .skip(1)
                        .filter_map(|v| u32::from_str_radix(v.get(..6)?, 16).ok())
                        .collect::<Vec<_>>();
                    Some((name.to_owned(), Self(colors.try_into().ok()?)))
                })
                .collect()
        });
        *set.get(name)
            .unwrap_or(&set[if dark { "dark" } else { "light" }])
    }
    fn color(self, code: Ansi, fg: bool, bold: bool) -> Hsla {
        let value = match code {
            Ansi::Named(c) if (c as usize) < 16 => {
                self.0[4 + c as usize + if bold && (c as usize) < 8 { 8 } else { 0 }]
            }
            Ansi::Named(_) => self.0[fg as usize],
            Ansi::Indexed(i) if i < 16 => {
                self.0[4 + i as usize + if bold && i < 8 { 8 } else { 0 }]
            }
            Ansi::Indexed(i) if i >= 232 => (8 + 10 * (i - 232) as u32) * 0x010101,
            Ansi::Indexed(index) => {
                let i = index - 16;
                let v = |x: u8| if x == 0 { 0 } else { 55 + 40 * x as u32 };
                (v(i / 36) << 16) | (v((i / 6) % 6) << 8) | v(i % 6)
            }
            Ansi::Spec(AnsiRgb { r, g, b }) => ((r as u32) << 16) | ((g as u32) << 8) | b as u32,
        };
        rgb(value).into()
    }
}
fn luminance(color: Rgba) -> f32 {
    let c = |x: f32| {
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    c(color.r) * 0.2126 + c(color.g) * 0.7152 + c(color.b) * 0.0722
}
fn legible(fg: Hsla, bg: Hsla) -> Hsla {
    let mut ink = fg.to_rgb();
    let background = luminance(bg.to_rgb()) + 0.05;
    let target = if background < 0.229 { 1. } else { 0. };
    for _ in 0..32 {
        let light = luminance(ink) + 0.05;
        if light.max(background) >= 4.5 * light.min(background) {
            break;
        }
        let adjust = |v: f32| v + (target - v) * 0.12;
        ink.r = adjust(ink.r);
        ink.g = adjust(ink.g);
        ink.b = adjust(ink.b);
    }
    ink.into()
}
// Powerline uses private-use code points that the system mono fonts
// often don't cover. Draw the separators exactly to the cell boundaries.
fn powerline(ch: char, b: Bounds<Pixels>, fg: Hsla, bg: Hsla, w: &mut Window) -> bool {
    let p = |x: f32, y: f32| b.origin + point(b.size.width * x, b.size.height * y);
    let mut path = match ch {
        '\u{e0b0}' | '\u{e0b2}' | '\u{e0b4}' | '\u{e0b6}' => PathBuilder::fill(),
        '\u{e0b1}' | '\u{e0b3}' | '\u{e0b5}' | '\u{e0b7}' => PathBuilder::stroke(px(0.95)),
        '\u{e0a0}' => {
            let mut branch = PathBuilder::stroke(px(1.4));
            branch.move_to(p(0.3, 0.08));
            branch.line_to(p(0.3, 0.92));
            branch.move_to(p(0.3, 0.8));
            branch.curve_to(p(0.56, 0.58), p(0.3, 0.62));
            branch.curve_to(p(0.78, 0.27), p(0.78, 0.54));
            branch.line_to(p(0.78, 0.12));
            if let Ok(branch) = branch.build() {
                w.paint_path(branch, legible(fg, bg))
            }
            return true;
        }
        _ => return false,
    };
    let x = if matches!(ch, '\u{e0b2}' | '\u{e0b3}' | '\u{e0b6}' | '\u{e0b7}') {
        1.
    } else {
        0.
    };
    path.move_to(p(x, 0.));
    if matches!(ch, '\u{e0b4}' | '\u{e0b5}' | '\u{e0b6}' | '\u{e0b7}') {
        path.cubic_bezier_to(p(1. - x, 0.5), p(0.55, 0.), p(1. - x, 0.22));
        path.cubic_bezier_to(p(x, 1.), p(1. - x, 0.78), p(0.55, 1.));
    } else {
        path.line_to(p(1. - x, 0.5));
        path.line_to(p(x, 1.));
    }
    if let Ok(shape) = path.build() {
        w.paint_path(shape, fg)
    }
    true
}
fn text_run(
    len: usize,
    color: Hsla,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
) -> TextRun {
    let mut typeface = font(MONO);
    if bold {
        typeface = typeface.bold()
    }
    if italic {
        typeface = typeface.italic()
    }
    TextRun {
        len,
        font: typeface,
        color,
        background_color: None,
        strikethrough: strike.then_some(StrikethroughStyle {
            thickness: px(1.),
            color: Some(color),
        }),
        underline: underline.then_some(UnderlineStyle {
            thickness: px(1.),
            color: Some(color),
            wavy: false,
        }),
    }
}
impl Shell {
    fn paint(&mut self, pal: Palette, w: &mut Window, cx: &mut ShellCx) {
        let bounds = self.bounds;
        let screen = &self.parser.screen;
        let (rows, cols) = screen.size();
        let focus = self.focus.is_focused(w);
        let range = self.parser.visible_selection();
        let at = screen.cursor_position();
        let cursor = screen.scrollback() == 0
            && screen.mode(TermMode::SHOW_CURSOR)
            && self.phase == Phase::Ready;
        let normal_bg: Hsla = rgb(pal.0[0]).into();
        let caret: Hsla = rgb(pal.0[2]).into();
        let selected: Hsla = rgb(pal.0[3]).into();
        let mut pair = None;
        let mut adjusted = normal_bg;
        let preedit = (!self.marked.is_empty()).then(|| {
            self.preedit(
                pal.color(Ansi::Named(NamedColor::Foreground), true, false),
                w,
            )
        });
        w.with_content_mask(Some(ContentMask { bounds }), |w| {
            self.graphics.paint(true, &self.parser, bounds, w, cx);
            for y in 0..rows {
                let origin = bounds.origin + point(px(0.), px(y as f32 * H));
                let mut text = String::with_capacity(cols as usize);
                let mut runs = Vec::<TextRun>::new();
                let mut style = None;
                let mut last = 0;
                for x in 0..cols {
                    let Some(cell) = screen.cell(y, x) else { break };
                    if cell
                        .flags
                        .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                    {
                        continue;
                    }
                    let mut fg = pal.color(cell.fg, true, cell.flags.intersects(Flags::BOLD));
                    let mut bg = pal.color(cell.bg, false, false);
                    if cell.flags.intersects(Flags::DIM) {
                        fg = fg.opacity(0.65)
                    }
                    if cell.flags.intersects(Flags::INVERSE) {
                        std::mem::swap(&mut fg, &mut bg)
                    }
                    if range.as_ref().is_some_and(|r| r.contains(&(y, x))) {
                        bg = selected
                    }
                    let rect = Bounds::new(
                        origin + point(px(x as f32 * self.graphics.cell), px(0.)),
                        size(
                            px(if cell.flags.intersects(Flags::WIDE_CHAR) {
                                self.graphics.cell * 2.
                            } else {
                                self.graphics.cell
                            }),
                            px(H),
                        ),
                    );
                    if cursor && at == (y, x) {
                        if focus && self.caret {
                            bg = caret;
                            fg = normal_bg
                        }
                        if !focus {
                            w.paint_quad(outline(rect, caret, BorderStyle::Solid))
                        }
                    }
                    if bg != normal_bg {
                        w.paint_quad(fill(rect, bg))
                    }
                    if cell.flags.contains(Flags::HIDDEN)
                        || cell.c == ' '
                            && !cell
                                .flags
                                .intersects(Flags::ALL_UNDERLINES | Flags::STRIKEOUT)
                            && cell.zerowidth().is_none()
                    {
                        continue;
                    }
                    if powerline(cell.c, rect, fg, bg, w) {
                        continue;
                    }
                    if pair != Some((fg, bg)) {
                        pair = Some((fg, bg));
                        adjusted = legible(fg, bg);
                    }
                    fg = adjusted;
                    let start = text.len();
                    text.extend(std::iter::repeat_n(' ', (x - last) as usize));
                    append_cell(&mut text, cell);
                    let underline = cell.flags.intersects(Flags::ALL_UNDERLINES)
                        || self
                            .hover_link
                            .as_ref()
                            .is_some_and(|r| r.contains(&(y, x)));
                    let next = (
                        fg,
                        cell.flags.intersects(Flags::BOLD),
                        cell.flags.intersects(Flags::ITALIC),
                        underline,
                        cell.flags.contains(Flags::STRIKEOUT),
                    );
                    let len = text.len() - start;
                    if style == Some(next)
                        && let Some(run) = runs.last_mut()
                    {
                        run.len += len
                    } else {
                        runs.push(text_run(
                            len,
                            fg,
                            cell.flags.intersects(Flags::BOLD),
                            cell.flags.intersects(Flags::ITALIC),
                            underline,
                            cell.flags.contains(Flags::STRIKEOUT),
                        ));
                        style = Some(next)
                    }
                    // GPUI's forced advance counts glyphs, not terminal cells.
                    // Leave a space for the spacer cell after a wide glyph.
                    last = x + 1;
                }
                if !text.is_empty() {
                    let line = w.text_system().shape_line(
                        text.into(),
                        px(13.),
                        &runs,
                        Some(px(self.graphics.cell)),
                    );
                    let _ = line.paint(origin, px(H), TextAlign::Left, None, w, cx);
                }
            }
            self.graphics.paint(false, &self.parser, bounds, w, cx);
            if let Some((origin, line)) = preedit {
                w.paint_quad(fill(
                    Bounds::new(origin, size(line.width, px(H))),
                    normal_bg,
                ));
                let _ = line.paint(origin, px(H), TextAlign::Left, None, w, cx);
            }
        });
    }
}
// Keep the full path in the selection layout. GPUI's ellipsis shortens the
// shaped text and would invalidate byte offsets in the unclipped path.
fn cwd_label(path: &str, c: Colors, background: Hsla) -> Stateful<Div> {
    let full: SharedString = path.to_owned().into();
    let name = full.clone();
    let content = div()
        .flex_none()
        .min_w_full()
        .whitespace_nowrap()
        .child(gpui_base::SelectableText::new("path", full.clone()).in_paint_order());
    row()
        .relative()
        .flex_1()
        .h(px(19.))
        .justify_end()
        .typography(ty::INLINE)
        .text_color(c.sub)
        .overflow_hidden()
        .cursor(CursorStyle::IBeam)
        .child(content)
        .child(
            canvas(
                |_, _, _| (),
                move |b, _, w, cx| {
                    let style = w.text_style();
                    let line = w.text_system().shape_line(
                        name.clone(),
                        px(12.),
                        &[style.to_run(name.len())],
                        None,
                    );
                    let hidden = line.width.ceil() - b.size.width;
                    if hidden <= Pixels::ZERO {
                        return;
                    }
                    let run = style.to_run("…".len());
                    let ellipsis = w
                        .text_system()
                        .shape_line("…".into(), px(12.), &[run], None);
                    // Cover through the next whole glyph, never half a character.
                    let mask = line
                        .runs
                        .iter()
                        .flat_map(|run| run.glyphs.iter())
                        .map(|glyph| glyph.position.x - hidden)
                        .find(|&x| x >= ellipsis.width)
                        .unwrap_or(b.size.width);
                    w.paint_quad(fill(
                        Bounds::new(b.origin, size(mask, b.size.height)),
                        background,
                    ));
                    let _ = ellipsis.paint(b.origin, b.size.height, TextAlign::Left, None, w, cx);
                },
            )
            .absolute()
            .size_full(),
        )
        .id("cwd")
        .role(gpui::Role::Label)
        .aria_value(full.clone())
        .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(full.clone()).build(w, cx))
}

impl Render for Shell {
    fn render(&mut self, w: &mut Window, cx: &mut ShellCx) -> impl IntoElement {
        self.graphics.cell = cell_width(self.advance, w.scale_factor());
        if let Some(back) = self.history_seek.take() {
            self.scroll_history(back);
        }
        let Some(owner) = self.owner.upgrade() else {
            return col();
        };
        let p = owner.read(cx);
        let Some(parent) = p.parent.upgrade() else {
            return col();
        };
        let app = parent.read(cx);
        let c = app.colors;
        let pal = Palette::settings(&app.prefs.terminal_theme, c.dark);
        let multi = p.shells.len() > 1;
        let mut bar = row()
            .bg(c.surface)
            .h(px(35.))
            .flex_none()
            .pl(px(12.))
            .pr(px(6.))
            .gap(px(6.))
            .when(multi && p.selected == self.id, |v| {
                v.pl(px(10.))
                    .border_l_2()
                    .border_color(c.focus())
                    .bg(c.surface.blend(c.focus().opacity(0.08)))
            });
        let info = &self.session;
        if !info.s("shell").is_empty() {
            if self.bounds.size.width == px(0.) || f32::from(self.bounds.size.width) > 398. {
                bar = bar.child(icon("monitor", 14., c.sub)).child(
                    label(
                        format!("{} · {}", info.s("device"), info.s("shell")),
                        ty::CONTROL,
                        c.sub,
                    )
                    .max_w(relative(0.4)),
                )
            }
            let bg = if multi && p.selected == self.id {
                c.surface.blend(c.focus().opacity(0.08))
            } else {
                c.surface
            };
            bar = bar
                .child(icon("folder", 14., c.sub).ml(px(4.)))
                .child(cwd_label(info.s("cwd"), c, bg))
        } else {
            bar = bar.child(spacer())
        }
        let mut actions = row();
        for (i, (op, icon)) in [
            (Op::Right, "columns-2"),
            (Op::Down, "rows-2"),
            (Op::Zoom, if p.zoom { "minimize-2" } else { "maximize-2" }),
            (Op::Close, "x"),
        ]
        .into_iter()
        .enumerate()
        {
            if i > 1 && !multi || i < 2 && p.zoom {
                continue;
            }
            let key = ["splitRight", "splitDown", "zoomPane", "closePane"][i];
            let mut title = tr(if i == 2 && p.zoom { "restore" } else { key });
            if i < 3 && !app.prefs.binding(key).is_empty() {
                title.push_str(&format!(" ({})", app.prefs.hint(key)))
            }
            actions = actions.child(
                tool_sized(
                    ("pane", i),
                    icon,
                    if i == 2 { 14. } else { 15. },
                    c,
                    cx,
                    move |s, w, cx| s.command(op, w, cx),
                )
                .aria_label(title.clone())
                .size(px(27.))
                .tooltip(move |w, cx| {
                    gpui_component::tooltip::Tooltip::new(title.clone()).build(w, cx)
                }),
            )
        }
        let e = cx.entity();
        let surface = canvas(
            move |b, w, cx| {
                e.update(cx, |s, cx| s.measure(b, w, cx));
                e
            },
            move |b, e, w, cx| {
                let focus = e.read(cx).focus.clone();
                w.handle_input(&focus, ElementInputHandler::new(b, e.clone()), cx);
                e.update(cx, |s, cx| s.paint(pal, w, cx))
            },
        )
        .size_full();
        let menu_owner = parent.downgrade();
        let mut pane = col()
            .size_full()
            .bg(rgb(pal.0[0]))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(move |s, event: &KeyDownEvent, w, cx| {
                if !s.marked.is_empty() {
                    return;
                }
                let key = shortcuts::chord(&event.keystroke);
                let op = pane_op(&parent.read(cx).prefs, &key, multi);
                if let Some(op) = op {
                    if parent.update(cx, |app, _| app.first_press(event)) {
                        s.command(op, w, cx)
                    }
                    w.prevent_default();
                    cx.stop_propagation()
                }
            }))
            .child(bar.child(actions))
            .child(
                col()
                    .id("terminal-area")
                    .relative()
                    .flex_1()
                    .mt(px(10.))
                    .mr(px(6.))
                    .mb(px(8.))
                    .ml(px(16.))
                    .overflow_hidden()
                    .cursor(if self.hover_link.is_some() {
                        CursorStyle::PointingHand
                    } else {
                        CursorStyle::IBeam
                    })
                    .on_hover(cx.listener(|s, over: &bool, _, cx| {
                        if !over && s.hover_link.take().is_some() {
                            s.hover_cell = None;
                            cx.notify()
                        }
                    }))
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::down))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                            if let Some(text) = s.parser.selection_text() {
                                let _ =
                                    menu_owner.update(cx, |a, cx| a.copy_text_menu(text, e, cx));
                            }
                        }),
                    )
                    .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, cx| {
                        if e.pressed_button == Some(MouseButton::Left) {
                            if s.parser.has_anchor() {
                                s.parser.extend(s.pos(e.position));
                                cx.notify()
                            } else if s
                                .parser
                                .screen
                                .mode(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION)
                            {
                                s.mouse_event(32, e.position, false, e.modifiers);
                            }
                        } else if e.pressed_button.is_none()
                            && s.parser.screen.mode(TermMode::MOUSE_MOTION)
                        {
                            s.mouse_event(35, e.position, false, e.modifiers);
                        } else {
                            s.hover_link(e, cx)
                        }
                    }))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::up))
                    .on_scroll(cx.listener(Self::wheel))
                    .child(surface)
                    .children(self.history_bar(pal))
                    .children(self.suggest_view(pal, w, cx)),
            );
        if self.phase == Phase::Ready && !self.status.is_empty() {
            pane = pane.child(
                row()
                    .bg(c.surface)
                    .px(px(16.))
                    .py(px(5.))
                    .gap(px(8.))
                    .min_h(px(34.))
                    .justify_center()
                    .child(label(self.status.clone(), ty::CONTROL, c.sub).whitespace_normal())
                    .child(
                        tool("dismiss-link", "x", c, cx, |s, w, cx| {
                            s.clear_link(cx);
                            s.select(w, cx)
                        })
                        .tool_label(tr("close"))
                        .size(px(25.)),
                    ),
            )
        } else if self.phase != Phase::Ready {
            let starting = self.phase == Phase::Connecting;
            let status = if starting {
                tr("connecting")
            } else if self.status.is_empty() {
                tr("disconnected")
            } else {
                self.status.clone()
            };
            let line = row()
                .p(px(8.))
                .justify_center()
                .gap(px(8.))
                .bg(c.surface)
                .child(label(status, ty::CONTROL, c.sub))
                .when(!starting, |v| {
                    v.child(button(
                        "reconnect",
                        tr(if self.phase == Phase::Ended {
                            "newTerminal"
                        } else {
                            "reconnect"
                        }),
                        false,
                        c,
                        cx,
                        |s, w, cx| {
                            s.select(w, cx);
                            s.connect(w, cx)
                        },
                    ))
                });
            pane = pane.child(line)
        }
        pane
    }
}
#[cfg(test)]
mod tests {
    use super::{Ansi, Keystroke, Layout, Palette, marked_byte, sequence};
    #[test]
    fn directory_applies_only_when_starting_a_terminal() {
        let start = super::terminal_hello((24, 80), 0, "", Some("src/测试 目录"));
        assert_eq!(
            start,
            serde_json::json!({"cols":80,"rows":24,"after":0,"directory":"src/测试 目录"})
        );
        let resume = super::terminal_hello((32, 113), 9, "pty", Some("src/测试 目录"));
        assert_eq!(
            resume,
            serde_json::json!({"cols":113,"rows":32,"after":9,"resume":"pty"})
        );
        assert!(
            super::terminal_hello((24, 80), 0, "", None)
                .get("directory")
                .is_none()
        );
    }

    #[test]
    fn history_wheel_keeps_fractional_rows_and_reverses() {
        use gpui::{ScrollDelta, ScrollEvent, point, px};
        let mut tail = 0.;
        let mut event = ScrollEvent {
            delta: ScrollDelta::Pixels(point(px(0.), px(50.))),
            ..Default::default()
        };
        #[cfg(target_os = "linux")]
        {
            event.delta = ScrollDelta::Lines(point(0., 3.));
        }
        let mut wheel = |e: &ScrollEvent| super::wheel_rows(e, &mut tail, true);
        assert_eq!(wheel(&event), 3);
        assert_eq!((0..17).map(|_| wheel(&event)).sum::<i32>(), 47);
        event.delta = ScrollDelta::Pixels(point(px(0.), px(-50.)));
        assert_eq!((0..18).map(|_| wheel(&event)).sum::<i32>(), -50);
        event.modifiers.alt = true;
        assert_eq!(wheel(&event), -14);
        event.delta = ScrollDelta::Pixels(point(px(0.), px(6.)));
        assert_eq!(super::wheel_rows(&event, &mut 0., false), 0);
    }

    #[test]
    fn application_wheel_counts_a_flick_once_and_preserves_small_deltas() {
        use gpui::{ScrollDelta, ScrollEvent, point, px};
        let mut event = ScrollEvent {
            delta: ScrollDelta::Pixels(point(px(0.), px(20.))),
            ..Default::default()
        };
        let mut tail = 0.;
        let mut wheel = |e: &ScrollEvent| super::wheel_rows(e, &mut tail, false);
        assert_eq!([wheel(&event), wheel(&event), wheel(&event)], [0, 0, 1]);
        event.delta = ScrollDelta::Pixels(point(px(0.), px(-144.)));
        assert_eq!(wheel(&event), -1);
        event.delta = ScrollDelta::Lines(point(0., 3.));
        assert_eq!(wheel(&event), 1);
        event.modifiers.shift = true;
        assert_eq!(wheel(&event), 0);
        assert_eq!(super::cursor_key("A", true, 1), "\x1bOA");
        assert_eq!(super::cursor_key("B", false, 1), "\x1b[B");
    }

    #[test]
    fn shift_page_keeps_one_row_and_clamps_at_both_ends() {
        let mut shell = super::parser((36, 56));
        shell.process(&b"line\r\n".repeat(120));
        let screen = &mut shell.screen;
        let up = Keystroke::parse("shift-pageup").unwrap();
        let down = Keystroke::parse("shift-pagedown").unwrap();
        for (key, expected) in [(&up, 35), (&up, 70), (&down, 35), (&down, 0), (&down, 0)] {
            let at = super::page_scroll(key, screen).unwrap();
            screen.set_scrollback(at);
            assert_eq!(screen.scrollback(), expected);
        }
        screen.set_scrollback(screen.available() - 1);
        assert_eq!(super::page_scroll(&up, screen), Some(screen.available()));
        assert_eq!(
            super::page_scroll(&Keystroke::parse("pageup").unwrap(), screen),
            None
        );
        shell.process(b"\x1b[?1049h");
        assert_eq!(super::page_scroll(&up, &shell.screen), Some(0));
    }

    #[test]
    fn terminal_selection_follows_scroll_and_wide_wrapped_rows() {
        let mut p = super::parser((2, 5));
        p.process("abcd界e\u{301}\r\n\r\n末".as_bytes());
        assert_eq!(p.screen.available(), 2);
        p.select_all();
        let expected = "abcd界e\u{301}\n\n末";
        assert_eq!(p.selection_text().as_deref(), Some(expected));
        p.screen.set_scrollback(2);
        assert_eq!(p.visible_selection(), Some((0, 0)..(1, 5)));
        assert_eq!(p.selection_text().as_deref(), Some(expected));

        p.select((0, 0)..(1, 3));
        p.screen.set_scrollback(0);
        assert_eq!(p.visible_selection(), None);
        assert_eq!(p.selection_text().as_deref(), Some("abcd界e\u{301}"));
        p.extend((1, 2));
        assert_eq!(p.selection_text().as_deref(), Some(expected));
        p.select((1, 2)..(1, 2));
        p.screen.set_scrollback(2);
        p.extend((0, 0));
        assert_eq!(p.selection_text().as_deref(), Some(expected));
        p.screen.set_scrollback(1);
        p.select((0, 5)..(1, 0));
        assert_eq!(p.selection_text().as_deref(), Some("\n"));
    }
    #[test]
    fn terminal_selection_extends_from_click_and_tracks_new_output() {
        let mut p = super::parser((3, 10));
        p.process("a  b\r\n\r\n界e".as_bytes());
        p.extend((0, 4));
        assert_eq!(p.selection_text(), None);
        p.select((0, 0)..(0, 0));
        p.extend((1, 1));
        assert_eq!(p.selection_text().as_deref(), Some("a  b\n"));
        p.extend((2, 1));
        assert_eq!(p.visible_selection(), Some((0, 0)..(2, 2)));
        assert_eq!(p.selection_text().as_deref(), Some("a  b\n\n界"));
        p.select((2, 1)..(2, 3));
        assert_eq!(p.selection_text().as_deref(), Some("e"));
        p.select_all();
        p.process("\r\nnext\u{a0}row".as_bytes());
        assert_eq!(p.selection_text().as_deref(), Some("a  b\n\n界e\nnext row"));
    }
    #[test]
    fn terminal_selection_clips_evicted_history_and_resets_on_buffer_change() {
        let mut p = super::parser((3, 8));
        p.process(b"0000\r\n0001");
        p.select((0, 0)..(1, 4));
        let lines: Vec<_> = (2..super::SCROLLBACK + 10)
            .map(|n| format!("{n:04}"))
            .collect();
        p.process(format!("\r\n{}", lines.join("\r\n")).as_bytes());
        assert_eq!(p.screen.available(), super::SCROLLBACK);
        assert_eq!(p.selection_text(), None);
        p.select_all();
        assert_eq!(p.selection_text(), Some(lines[5..].join("\n")));
        p.erase(
            super::graphics::Clear::Enter,
            &mut super::graphics::Layer::default(),
        );
        assert_eq!(p.selection_text(), None);
    }
    #[test]
    fn pane_bindings_follow_layout_and_reassignment() {
        use super::{Op, Preferences, pane_op};
        let mut prefs = Preferences::default();
        assert!(matches!(
            pane_op(&prefs, prefs.binding("splitRight"), false),
            Some(Op::Right)
        ));
        assert!(pane_op(&prefs, prefs.binding("nextPane"), false).is_none());
        assert!(matches!(
            pane_op(&prefs, prefs.binding("nextPane"), true),
            Some(Op::Next)
        ));
        prefs
            .bindings
            .insert("splitDown".into(), "Control+Alt+B".into());
        assert!(matches!(
            pane_op(&prefs, "Control+Alt+B", false),
            Some(Op::Down)
        ));
        assert!(pane_op(&prefs, "Control+D", true).is_none());
    }

    #[test]
    fn shell_prompt_wraps_during_initial_layout() {
        use gpui::{px, size};
        let mut p = super::parser((24, 80));
        for (width, height, expected) in [
            (0., 0., (24, 80)),
            (9., 18., (24, 80)),
            (67., 34., (24, 80)),
            (434., 648., (36, 56)),
            (205., 648., (36, 25)),
            (213., 648., (36, 26)),
            (198., 633., (35, 24)),
        ] {
            if let Some((rows, cols)) = super::grid_size(size(px(width), px(height)), 7.5) {
                p.screen.set_size(rows, cols);
            }
            p.process("中文 prompt > ".as_bytes());
            assert_eq!(p.screen.size(), expected);
        }
        assert!(p.screen.contents().contains("prompt >"));
        let smallest = super::grid_size(size(px(29.), px(36.)), 7.5).unwrap();
        assert_eq!(smallest, (2, 2));
        let mut tiny = super::parser(smallest);
        tiny.process("中文 prompt > ".as_bytes());
        assert!(tiny.screen.contents().contains('>'));
    }
    #[test]
    fn shell_erasing_a_whole_row_breaks_the_wrap_before_it() {
        use super::graphics::{Decoder, Layer};
        for sequence in [b"\r\x1b[K".as_slice(), b"\r\x1b[0K", b"\x1b[2K\r"] {
            let mut p = super::parser((8, 8));
            let mut decoder = Decoder::default();
            p.feed(&mut decoder, b"12345678 ");
            assert!(p.screen.row_wrapped(0));
            for byte in sequence {
                p.feed(&mut decoder, &[*byte]);
            }
            assert!(!p.screen.row_wrapped(0));
            p.feed(&mut decoder, b"\r\nsent\r\n$ ");
            let mut layer = Layer::default();
            p.resize(8, 5, &mut layer);
            assert_eq!(p.screen.contents_between(0, 0, 3, 5), "12345678\n\nsent");
            p.resize(8, 8, &mut layer);
            assert_eq!(p.screen.cursor_position(), (3, 2));
        }
        let mut p = super::parser((8, 8));
        p.feed(&mut Decoder::default(), b"12345678more\x1b[K");
        assert!(p.screen.row_wrapped(0));
    }

    #[test]
    fn resize_preserves_command_output() {
        let mut p = super::parser((6, 56));
        let receipt = "核对 checkout/137 号的退款记录 · 中文 Rust 完成";
        p.process(format!("\x1b[32m{receipt}\x1b[0m\r\n$ ").as_bytes());
        let before = (p.screen.contents(), p.screen.cursor_position());
        assert_eq!(before.1, (1, 2));
        p.screen.set_size(6, 25);
        assert!(
            p.screen.contents().contains(receipt),
            "{}",
            p.screen.contents()
        );
        p.screen.set_size(6, 56);
        assert_eq!((p.screen.contents(), p.screen.cursor_position()), before);
    }
    #[test]
    fn zsh_redraw_at_one_cell_beyond_the_margin_does_not_erase_output() {
        let mut p = super::parser((36, 53));
        let mut layer = super::graphics::Layer::default();
        let text = "核对 checkout/137 号的退款记录 · 中文 Rust 完成";
        p.process(format!("{text}\r\ncala@desktop workspace % \x1b[K\x1b[?2004h").as_bytes());
        p.resize(36, 24, &mut layer);
        p.process(b"\r\r\x1b[0m\x1b[27m\x1b[24m\x1b[Jcala@desktop workspace % ");
        assert_eq!(p.screen.contents_between(0, 0, 1, 24), text);
        p.select((0, 0)..(1, 24));
        p.resize(36, 53, &mut layer);
        let range = p.visible_selection().unwrap();
        assert_eq!(range, (0, 0)..(0, 47));
        p.process(b"\r\r\x1b[A\x1b[0m\x1b[27m\x1b[24m\x1b[Jcala@desktop workspace % ");
        assert_eq!(p.screen.contents_between(0, 0, 0, 53), text);
        assert_eq!(p.screen.cursor_position(), (1, 25));
    }

    #[test]
    fn preedit_offsets_follow_utf16_character_boundaries() {
        let text = "中🦀e\u{301}";
        assert_eq!(
            (0..=6).map(|i| marked_byte(text, i)).collect::<Vec<_>>(),
            [0, 3, 3, 7, 8, 10, 10]
        );
    }
    #[test]
    fn term_colors_match_desktop() {
        let p = Palette::settings("auto", false);
        assert_eq!(p.0[0], 0xfcfdfe);
        assert_eq!(Palette::settings("One Dark", false).0[0], 0x282c34);
        assert_eq!(Palette::settings("auto", true).0[4 + 1], 0xff928d);
        for i in 0..=255 {
            p.color(Ansi::Indexed(i), true, true);
        }
    }
    #[test]
    fn dim_text_on_colored_panel() {
        let bg = gpui::rgb(0x265cad).into();
        let ink = super::legible(gpui::rgb(0x1e3041).into(), bg);
        assert!(
            (super::luminance(ink.to_rgb()) + 0.05) / (super::luminance(bg.to_rgb()) + 0.05) >= 4.5
        );
    }
    #[test]
    fn keyboard_sequences() {
        for (k, app, seq) in [
            ("up", true, "\x1bOA"),
            ("shift-tab", false, "\x1b[Z"),
            ("ctrl-c", false, "\x03"),
            ("ctrl-left", false, "\x1b[1;5D"),
            ("alt-left", true, "\x1b[1;3D"),
            ("shift-alt-right", false, "\x1b[1;4C"),
            ("pageup", false, "\x1b[5~"),
            ("ctrl-pageup", false, "\x1b[5;5~"),
            ("ctrl-pagedown", true, "\x1b[6;5~"),
            ("backspace", false, "\x7f"),
            ("ctrl-backspace", false, "\x08"),
            ("alt-backspace", false, "\x1b\x7f"),
            ("ctrl-alt-backspace", false, "\x1b\x08"),
            ("alt-escape", false, "\x1b\x1b"),
            ("delete", false, "\x1b[3~"),
            ("ctrl-delete", true, "\x1b[3;5~"),
            ("shift-alt-delete", false, "\x1b[3;4~"),
            ("f1", false, "\x1bOP"),
            ("ctrl-f4", false, "\x1b[1;5S"),
            ("f5", false, "\x1b[15~"),
            ("shift-f6", true, "\x1b[17;2~"),
            ("ctrl-alt-f12", false, "\x1b[24;7~"),
            ("ctrl-3", false, "\x1b"),
            ("ctrl-4", false, "\x1c"),
            ("ctrl-5", false, "\x1d"),
            ("ctrl-6", false, "\x1e"),
            ("ctrl-7", false, "\x1f"),
            ("ctrl-8", false, "\x7f"),
            ("ctrl-/", false, "\x1f"),
            ("ctrl-shift-2", false, "\0"),
            ("ctrl-@", false, "\0"),
            ("ctrl-shift-6", false, "\x1e"),
            ("ctrl-^", false, "\x1e"),
            ("ctrl-shift--", false, "\x1f"),
            ("ctrl-_", false, "\x1f"),
            ("alt-shift-d", false, "\x1bD"),
            ("ctrl-alt-a", false, "\x1b\x01"),
            ("alt-space", false, "\x1b "),
            ("ctrl-alt-space", false, "\x1b\0"),
            ("cmd-left", true, "\x01"),
            ("cmd-right", false, "\x05"),
            ("cmd-backspace", false, "\x15"),
            ("cmd-shift-backspace", false, "\x7f"),
        ] {
            assert_eq!(
                sequence(&Keystroke::parse(k).unwrap(), app, false).as_deref(),
                Some(seq),
                "{k}"
            )
        }
        for k in [
            "ctrl-insert",
            "shift-insert",
            "ctrl-shift-r",
            "cmd-shift-left",
            "ctrl-2",
        ] {
            assert_eq!(
                sequence(&Keystroke::parse(k).unwrap(), false, false),
                None,
                "{k}"
            );
        }
        for (key, expected) in [
            ("cmd-left", None),
            ("cmd-right", None),
            ("cmd-backspace", Some("\x7f")),
        ] {
            assert_eq!(
                sequence(&Keystroke::parse(key).unwrap(), false, true).as_deref(),
                expected,
                "{key} in alternate buffer"
            );
        }
    }
    #[test]
    fn layout_preserves_neighbor() {
        let mut l = Layout::Leaf(0);
        l.replace(
            0,
            Some(Layout::Split {
                right: true,
                fraction: 0.4,
                left: Box::new(Layout::Leaf(0)),
                other: Box::new(Layout::Leaf(1)),
            }),
        );
        l.replace(0, None);
        assert_eq!(l.first(), 1)
    }
}
