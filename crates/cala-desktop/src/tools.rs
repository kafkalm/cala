//! Tool tabs shared by the workspace and task views.
use super::*;
use browser::Browser;
use document::Document;
use terminal::Panes;

#[derive(Default)]
pub(crate) struct Tools {
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub opening: Option<Task<()>>,
    next_terminal: usize,
    next_browser: usize,
    pub explorer: Option<explorer::Explorer>,
    pub files: bool,
    default_explorer: bool,
    dismissed: bool,
    stale: bool,
    pub chat_share: Option<f32>,
    pub width: Option<f32>,
    pub files_share: Option<f32>,
    scroll: ScrollHandle,
}
pub(crate) enum Tab {
    Terminal(usize, Entity<Panes>),
    Browser(Box<Browser>),
    File(Entity<Document>),
    Graph(Entity<git::graph::Graph>),
    Diff(execution::DiffTab),
    Side,
}

// Keep only the PTY owners while navigating one topic. File and side tabs
// already have their own restoration paths and the transcript can be dropped.
pub(super) struct ParkedTerminals {
    tabs: Vec<(usize, Tab)>,
    active: usize,
    next_terminal: usize,
    files: bool,
    pub(super) visible: bool,
}

// Transient tabs (e.g. a browser) can be missing on return. Keep the selected
// document unless a terminal had focus, even when its old index no longer fits.
fn restore_positions<T>(
    tabs: &mut Vec<T>,
    mut active: usize,
    parked: Vec<(usize, T)>,
    previous: usize,
) -> usize {
    for (position, tab) in parked {
        let to = position.min(tabs.len());
        if position == previous || tabs.is_empty() {
            active = to;
        } else if to <= active {
            active += 1;
        }
        tabs.insert(to, tab);
    }
    active
}

impl Tools {
    pub(super) fn auto_explorer(&self) -> bool {
        self.default_explorer && !self.dismissed
    }
    pub(super) fn changed(&mut self, edited: bool, cx: &mut App) {
        self.stale = true;
        for tab in &mut self.tabs {
            match tab {
                Tab::File(doc) => doc.update(cx, |d, _| d.refresh_pending = true),
                Tab::Browser(page) => page.file_changed(edited),
                _ => (),
            }
        }
    }
    pub(super) fn take_tab(&mut self, i: usize) -> Tab {
        let tab = self.tabs.remove(i);
        if i < self.active {
            self.active -= 1
        }
        self.active = self.active.min(self.tabs.len().saturating_sub(1));
        if self.tabs.is_empty() {
            self.files = true;
        } else {
            self.scroll.scroll_to_item(self.active);
        }
        tab
    }
    pub fn selected(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }
    pub fn terminal(&self) -> Option<&Entity<Panes>> {
        match self.selected()? {
            Tab::Terminal(_, v) => Some(v),
            _ => None,
        }
    }
    pub(crate) fn hide(&self, cx: &App) {
        for tab in &self.tabs {
            if let Tab::Browser(page) = tab {
                page.hide()
            }
            if let Tab::File(document) = tab {
                document.read(cx).hide()
            }
        }
    }
    pub fn push(&mut self, tab: Tab, cx: &App) {
        self.hide(cx);
        self.active = self.tabs.len();
        self.tabs.push(tab);
        self.scroll.scroll_to_item(self.active);
    }
    // With no tool tabs there is only one sibling, the conversation.
    // An open document or terminal shares the space left by the explorer.
    fn explorer_limits(&self, width: f32) -> (f32, f32) {
        if self.tabs.is_empty() {
            (220., (width - 360.).max(220.))
        } else {
            (208., (width - 521.).max(208.))
        }
    }
    pub fn file_width(&self, width: f32) -> f32 {
        if !self.files {
            return 0.;
        }
        let (min, max) = self.explorer_limits(width);
        let initial = if self.tabs.is_empty() {
            (width * 0.24).clamp(240., 320.)
        } else {
            (width * 0.22).min(320.)
        };
        self.width.unwrap_or(initial).clamp(min, max)
    }
}
#[derive(Clone, Copy)]
pub(crate) enum Resize {
    Rail,
    Chat,
    Explorer,
    Changes,
    Child,
}
#[derive(Clone, Copy)]
pub(crate) struct DragLayout {
    pub axis: Resize,
    origin: Point<Pixels>,
    value: f32,
}
impl Cala {
    pub(super) fn retain_session_tools(&mut self, chat: session::Chat, cx: &App) {
        self.retain_edits(&chat.tools, cx);
        let tabs: Vec<_> = chat
            .tools
            .tabs
            .into_iter()
            .enumerate()
            .filter(|(_, tab)| matches!(tab, Tab::Terminal(..)))
            .collect();
        if !tabs.is_empty() && !self.board.task(&chat.id).is_null() {
            self.parked_terminals.insert(
                chat.id,
                ParkedTerminals {
                    tabs,
                    active: chat.tools.active,
                    next_terminal: chat.tools.next_terminal,
                    files: chat.tools.files,
                    visible: chat.show_tools,
                },
            );
        }
    }
    fn restore_tools(&mut self, w: &mut Window, cx: &mut Cx) {
        self.init_explorer(w, cx);
        self.restore_side(w, cx);
        self.restore_tabs(w, cx);
        if let Some(ch) = &mut self.chat
            && let Some(terminals) = self.parked_terminals.remove(&ch.id)
        {
            let tools = &mut ch.tools;
            tools.files = terminals.files;
            tools.next_terminal = terminals.next_terminal;
            let active = restore_positions(
                &mut tools.tabs,
                tools.active,
                terminals.tabs,
                terminals.active,
            );
            self.select_tool(active, w, cx);
        }
    }
    // The toolbar opens a workspace above the current page. Session shortcuts
    // still target the local tabs when the conversation is in front.
    pub(super) fn global_shortcuts(&self) -> bool {
        self.global_tools || self.full_bot() || self.chat.is_none()
    }
    fn tool_chat(&self) -> Option<&session::Chat> {
        self.chat.as_ref().filter(|_| !self.global_tools)
    }
    pub(crate) fn desk(&self) -> &Tools {
        self.tool_chat().map(|ch| &ch.tools).unwrap_or(&self.tools)
    }
    pub(crate) fn desk_mut(&mut self) -> &mut Tools {
        self.chat
            .as_mut()
            .filter(|_| !self.global_tools)
            .map(|ch| &mut ch.tools)
            .unwrap_or(&mut self.tools)
    }
    pub(crate) fn current_browser(&self) -> Option<&Browser> {
        if let Some(Tab::Browser(b)) = self.desk().selected() {
            Some(b)
        } else {
            None
        }
    }
    pub(crate) fn current_browser_mut(&mut self) -> Option<&mut Browser> {
        let desk = self.desk_mut();
        if let Some(Tab::Browser(b)) = desk.tabs.get_mut(desk.active) {
            Some(b)
        } else {
            None
        }
    }
    pub(crate) fn browser_by_id(&mut self, id: EntityId) -> Option<&mut Browser> {
        self.desk_mut().tabs.iter_mut().find_map(|tab| match tab {
            Tab::Browser(b) if b.address.entity_id() == id => Some(&mut **b),
            _ => None,
        })
    }
    pub(crate) fn poll_tools(&mut self, w: &mut Window, cx: &mut Cx) {
        if !self.tools_visible() || self.full_bot() || (!self.global_tools && self.comparing()) {
            return;
        }
        if std::mem::take(&mut self.desk_mut().stale) {
            self.refresh_explorer(w, cx)
        }
        if let Some(Tab::File(file)) = self.desk().selected()
            && file.read(cx).refresh_pending
            && self.panel.is_none()
        {
            file.update(cx, |d, cx| d.refresh(w, cx))
        }
        self.poll_browser(w, cx)
    }
    pub(crate) fn refresh_files(&mut self, w: &mut Window, cx: &mut Cx) {
        self.desk_mut().changed(false, cx);
        self.poll_tools(w, cx)
    }
    pub(crate) fn tools_visible(&self) -> bool {
        self.global_tools
            || self
                .chat
                .as_ref()
                .is_some_and(|ch| ch.full && ch.show_tools)
    }
    pub(crate) fn update_surfaces(&self, cx: &App) {
        if !self.global_tools || self.panel.is_some() || self.resize.is_some() {
            self.tools.hide(cx)
        }
        if let Some(ch) = &self.chat
            && (self.global_tools
                || self.full_bot()
                || !self.tools_visible()
                || self.panel.is_some()
                || self.comparing()
                || self.resize.is_some())
        {
            ch.tools.hide(cx)
        }
    }
    pub(super) fn toggle_global_tools(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.global_tools {
            self.hide_tools(w, cx);
            return;
        }
        self.dismiss(w, cx);
        self.desk_mut().opening = None;
        self.global_tools = true;
        if self.tools.tabs.is_empty() {
            self.add_terminal(w, cx)
        } else {
            self.focus_tool(w, cx)
        }
        cx.notify()
    }
    pub(crate) fn reveal_tools(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.global_shortcuts() {
            self.global_tools = true;
            return;
        }
        if self
            .split
            .as_ref()
            .is_some_and(|p| self.chat.as_ref().is_some_and(|ch| p.main == ch.id))
        {
            self.release_child(cx)
        }
        self.dismiss(w, cx);
        if self.chat.as_ref().is_some_and(|ch| !ch.show_tools) {
            self.resize_session(w, cx);
        }
        if let Some(ch) = self.chat.as_mut() {
            ch.tools.dismissed = false;
            ch.show_tools = true;
            ch.related.close_inspector();
            ch.full = true;
            if let Some(r) = self.race.as_mut() {
                r.comparing = false
            }
            ch.list.remeasure();
            if ch.tools.explorer.is_none() {
                self.restore_tools(w, cx)
            } else {
                self.sync_change_scope(w, cx)
            }
        }
        cx.notify()
    }
    pub(crate) fn hide_tools(&mut self, w: &mut Window, cx: &mut Cx) {
        self.desk_mut().opening = None;
        self.desk().hide(cx);
        if self.global_tools {
            self.global_tools = false;
            if self.full_bot() {
                self.focus_bot(w, cx)
            } else if let Some(ch) = &self.chat {
                ch.input.update(cx, |s, cx| s.focus(w, cx))
            } else {
                self.focus.focus(w, cx)
            }
            cx.notify();
            return;
        }
        self.resize_session(w, cx);
        if let Some(ch) = self.chat.as_mut() {
            ch.show_tools = false;
            ch.list.remeasure();
            ch.input.update(cx, |s, cx| s.focus(w, cx));
            self.restore_bot_after_tools(w, cx);
        }
        cx.notify()
    }
    // Called when the fullscreen rail or available workspace width changes.
    pub(crate) fn sync_default_explorer(&mut self, enabled: bool, w: &mut Window, cx: &mut Cx) {
        let comparing = self.comparing() || self.full_bot();
        let Some(ch) = self.chat.as_mut() else { return };
        let enabled = enabled && ch.full && self.split.is_none() && !comparing;
        if ch.tools.default_explorer == enabled {
            return;
        }
        let was_auto = ch.tools.default_explorer && !ch.tools.dismissed;
        ch.tools.default_explorer = enabled;
        if enabled && !ch.tools.dismissed && !ch.show_tools {
            ch.show_tools = true;
            if ch.tools.explorer.is_none() {
                self.restore_tools(w, cx)
            } else {
                self.sync_change_scope(w, cx)
            }
            cx.notify();
        } else if !enabled && was_auto && ch.show_tools && ch.tools.tabs.is_empty() {
            ch.show_tools = false;
            cx.notify()
        }
    }
    pub(crate) fn toggle_tools(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.global_shortcuts() {
            return self.toggle_global_tools(w, cx);
        }
        if self.session_closing() {
            return;
        }
        let open = self.tools_visible();
        if self.chat.as_ref().is_some_and(|ch| ch.full) {
            self.desk_mut().dismissed = open;
            if !open || self.desk().tabs.is_empty() {
                self.prefs.topic_explorer_open = Some(!open);
                self.prefs.save();
            }
        }
        if open {
            self.hide_tools(w, cx);
            return;
        }
        self.reveal_tools(w, cx);
        self.focus_tool(w, cx)
    }
    pub(crate) fn focus_tool(&mut self, w: &mut Window, cx: &mut Cx) {
        match self.desk().selected() {
            Some(Tab::Browser(b)) => b.address.update(cx, |s, cx| s.focus(w, cx)),
            Some(Tab::Terminal(_, pane)) => pane.update(cx, |s, cx| s.focus(w, cx)),
            Some(Tab::Side) => {
                if let Some(input) = self.chat.as_ref().and_then(|c| c.side_input.as_ref()) {
                    input.update(cx, |s, cx| s.focus(w, cx))
                }
                self.refresh_side(w, cx);
            }
            Some(Tab::File(doc)) => doc.update(cx, |d, cx| d.focus(w, cx)),
            Some(Tab::Graph(graph)) => graph.read(cx).focus.clone().focus(w, cx),
            Some(Tab::Diff(_)) | None => self.focus.focus(w, cx),
        }
    }
    pub(crate) fn cycle_tool(&mut self, key: &Keystroke, w: &mut Window, cx: &mut Cx) -> bool {
        if key.key != "tab"
            || !key.modifiers.control
            || key.modifiers.platform
            || key.modifiers.alt
            || self.panel.is_some()
            || !self.tools_visible()
            || self.bot_has_focus(w, cx)
        {
            return false;
        }
        let t = self.desk();
        let count = t.tabs.len();
        if count < 2 {
            return false;
        }
        self.select_tool(
            (t.active + if key.modifiers.shift { count - 1 } else { 1 }) % count,
            w,
            cx,
        );
        true
    }
    pub(crate) fn select_tool(&mut self, i: usize, w: &mut Window, cx: &mut Cx) {
        let tools = self.desk_mut();
        tools.opening = None;
        tools.hide(cx);
        tools.active = i;
        tools.scroll.scroll_to_item(i);
        self.focus_tool(w, cx);
        cx.notify()
    }
    pub(crate) fn close_tool(&mut self, w: &mut Window, cx: &mut Cx) {
        // Close the selected pane even if focus has moved to the tab strip.
        if let Some(Tab::Terminal(_, panes)) = self.desk().selected()
            && panes.update(cx, |p, cx| p.close_split(w, cx))
        {
            return;
        }
        self.remove_tool(self.desk().active, w, cx)
    }
    pub(crate) fn remove_tool(&mut self, i: usize, w: &mut Window, cx: &mut Cx) {
        if let Some(Tab::File(doc)) = self.desk().tabs.get(i)
            && doc.read(cx).dirty(cx)
        {
            let doc = doc.clone();
            doc.update(cx, |d, cx| d.flush(true, w, cx));
            return;
        }
        self.finish_close(i, w, cx)
    }
    pub(crate) fn finish_close(&mut self, i: usize, w: &mut Window, cx: &mut Cx) {
        let tools = self.desk_mut();
        if i >= tools.tabs.len() {
            return;
        }
        if let Tab::Browser(page) = &tools.tabs[i] {
            page.hide()
        }
        let closed = tools.take_tab(i);
        let closed_side = matches!(closed, Tab::Side);
        match closed {
            Tab::File(doc) => self.forget_document(&doc, cx),
            Tab::Terminal(n, _) => {
                let task = self.tool_chat().map_or("", |ch| ch.id.as_str());
                self.prefs.pane_layouts.remove(&format!("{task}/{n}"));
                self.prefs.save()
            }
            _ => (),
        }
        if self.global_tools && self.tools.tabs.is_empty() {
            self.tools = Tools::default();
        }
        self.focus_after_close(w, cx);
        if closed_side {
            // An inactive window may not receive a blur when removing the input.
            // Commit both changes together, before the draft timer fires.
            self.collect_tabs(cx);
            self.save_draft(cx);
        } else {
            self.save_tabs(cx);
        }
        cx.notify()
    }
    pub(super) fn focus_after_close(&mut self, w: &mut Window, cx: &mut Cx) {
        let tools = self.desk();
        if tools.tabs.is_empty() {
            if tools.auto_explorer() {
                if let Some(ch) = &self.chat {
                    ch.list.remeasure();
                    ch.input.update(cx, |s, cx| s.focus(w, cx))
                }
            } else {
                self.hide_tools(w, cx)
            }
        } else {
            self.focus_tool(w, cx)
        }
    }
    pub(crate) fn toggle_terminal(&mut self, w: &mut Window, cx: &mut Cx) {
        if !self.full_bot() && self.tools_visible() && self.desk().terminal().is_some() {
            self.hide_tools(w, cx);
            return;
        }
        self.reveal_tools(w, cx);
        if let Some(last) = self
            .desk()
            .tabs
            .iter()
            .rposition(|t| matches!(t, Tab::Terminal(..)))
        {
            self.select_tool(last, w, cx)
        } else {
            self.add_terminal(w, cx)
        }
    }
    pub(crate) fn add_terminal(&mut self, w: &mut Window, cx: &mut Cx) {
        self.add_terminal_in(None, w, cx)
    }
    pub(crate) fn add_terminal_in(
        &mut self,
        directory: Option<String>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(core) = self.core.clone() else {
            return;
        };
        self.reveal_tools(w, cx);
        let task = self.tool_chat().map(|ch| ch.id.clone()).unwrap_or_default();
        let number = self.desk().next_terminal + 1;
        let parent = cx.weak_entity();
        let layout = self
            .prefs
            .pane_layouts
            .get(&format!("{task}/{number}"))
            .cloned();
        let pane = cx.new(|cx| Panes::new(parent, core, (task, number), layout, directory, w, cx));
        self.desk_mut().next_terminal = number;
        self.desk_mut().push(Tab::Terminal(number, pane), cx);
        cx.notify()
    }
    pub(crate) fn add_browser(&mut self, url: &str, w: &mut Window, cx: &mut Cx) {
        self.reveal_tools(w, cx);
        let task = self.tool_chat().map(|ch| ch.id.clone()).unwrap_or_default();
        let mut page = Browser::new(task, w, cx);
        if page.task.is_empty() {
            self.tools.next_browser += 1;
            page.number = self.tools.next_browser;
        }
        self.desk_mut().push(Tab::Browser(Box::new(page)), cx);
        if !url.is_empty() {
            self.navigate(url.to_owned(), w, cx)
        }
        cx.notify()
    }
    pub(crate) fn tool_menu(&self, cx: &Cx) -> Div {
        let c = self.colors;
        let mut menu = col().gap(px(2.));
        if let Some(ch) = self.tool_chat()
            && ch.full
        {
            let open = ch.show_tools;
            let title = match (ch.tools.tabs.is_empty(), open) {
                (true, true) => "hideExplorer",
                (true, false) => "showExplorer",
                (false, true) => "hideTools",
                (false, false) => "showTools",
            };
            menu = menu
                .child(
                    menu_item(
                        "toggle-tool-panel",
                        if open {
                            "panel-right-close"
                        } else {
                            "panel-right-open"
                        },
                        tr(title),
                        c,
                        cx,
                        |a, w, cx| {
                            a.dismiss(w, cx);
                            a.toggle_tools(w, cx)
                        },
                    )
                    .when(!self.prefs.binding("tools").is_empty(), |v| {
                        v.child(hint_key(&self.prefs.hint("tools"), c))
                    }),
                )
                .child(separator(c));
        }
        for (i, (symbol, title, key)) in [
            ("terminal", "terminal", "newTerminal"),
            (
                "globe",
                if self.tool_chat().is_some() {
                    "newBrowserTab"
                } else {
                    "toolsBrowser"
                },
                "newBrowserTab",
            ),
            ("git-branch", "sideChat", ""),
            ("folder-open", "toolsOpenFile", ""),
        ]
        .into_iter()
        .enumerate()
        {
            if i > 1 && self.tool_chat().is_none() {
                continue;
            }
            menu = menu.child(
                menu_item(("new", i), symbol, tr(title), c, cx, move |a, w, cx| {
                    a.dismiss(w, cx);
                    a.desk_mut().dismissed = false;
                    match i {
                        0 => a.add_terminal(w, cx),
                        1 => a.add_browser("", w, cx),
                        2 => a.open_side(None, w, cx),
                        _ => a.choose_paths(PathChoice::Files, w, cx, |a, paths, w, cx| {
                            for path in paths {
                                a.local_document(path, w, cx)
                            }
                        }),
                    }
                })
                .when(!self.prefs.binding(key).is_empty(), |v| {
                    v.child(hint_key(&self.prefs.hint(key), c))
                }),
            );
        }
        menu
    }
    pub(crate) fn workspace_width(&self, w: &Window) -> f32 {
        f32::from(w.viewport_size().width) - self.sidebar_width(w) - 10. - self.bot_space(w)
    }
    pub(crate) fn stage_width(&self, w: &Window) -> f32 {
        (self.workspace_width(w) - self.session_rail_width()).max(1.)
    }
    pub(crate) fn main_chat_width(&self, w: &Window) -> Option<f32> {
        let main = self.main_chat()?;
        if self.split.is_none() && !(main.full && main.related.inspecting()) {
            return None;
        }
        let width = self.stage_width(w);
        Some(
            (width * main.side_share)
                .round()
                .min(width - 261.)
                .max(300.),
        )
    }
    pub(crate) fn file_pane_width(&self, w: &Window) -> f32 {
        let stage = self.stage_width(w);
        let tools = if let Some(chat) = self.main_chat_width(w) {
            stage - chat - 1.
        } else if self.chat.is_some() {
            self.session_tool_width(w) - 1.
        } else {
            stage
        };
        let files = self.desk().file_width(stage);
        // Explorer already includes its 1px divider in file_width.
        tools - files
    }
    pub(crate) fn session_tool_width(&self, w: &Window) -> f32 {
        let width = self.stage_width(w);
        let desk = self.desk();
        let files = desk.file_width(width);
        if desk.tabs.is_empty() && desk.files {
            return files + 1.;
        }
        let available = (width - files - 1.).max(520.);
        (available * (1. - desk.chat_share.unwrap_or(0.5))).clamp(260., available - 260.)
            + files
            + 1.
    }
    // Percentages describe the pane before the divider. Only the file tree
    // has a fixed width, measured from the right in logical pixels.
    fn resize_pane(&mut self, axis: Resize, value: Option<f32>, w: &Window, cx: &mut Cx) {
        match axis {
            Resize::Rail => {
                self.prefs.topic_rail_width = value.map(directory::SessionRail::clamp_width);
                if self.resize.is_none() {
                    self.prefs.save();
                }
            }
            Resize::Child => {
                if let Some(main) = self.main_chat_mut() {
                    main.side_share = value.unwrap_or(56.).clamp(30., 65.) / 100.;
                }
            }
            Resize::Chat => self.desk_mut().chat_share = value.map(|v| v.clamp(30., 65.) / 100.),
            Resize::Changes => {
                self.desk_mut().files_share = value.map(|v| v.clamp(20., 88.) / 100.)
            }
            Resize::Explorer => {
                let (min, max) = self.desk().explorer_limits(self.stage_width(w));
                self.desk_mut().width = value.map(|v| v.round().clamp(min, max));
            }
        }
        cx.notify()
    }
    pub(crate) fn finish_layout_drag(&mut self) {
        if self
            .resize
            .take()
            .is_some_and(|drag| matches!(drag.axis, Resize::Rail))
        {
            self.prefs.save();
        }
    }
    pub(crate) fn drag_layout(&mut self, pos: Point<Pixels>, w: &Window, cx: &mut Cx) {
        let Some(drag) = self.resize else { return };
        let width = self.stage_width(w);
        let dx = f32::from(pos.x - drag.origin.x);
        let delta = match drag.axis {
            Resize::Child | Resize::Chat => {
                let files = if matches!(drag.axis, Resize::Chat) {
                    self.desk().file_width(width)
                } else {
                    0.
                };
                dx * 100. / (width - files).max(1.)
            }
            Resize::Rail => dx,
            Resize::Explorer => -dx,
            Resize::Changes => {
                let height = (f32::from(w.viewport_size().height) - 157.).max(1.);
                f32::from(pos.y - drag.origin.y) * 100. / height
            }
        };
        self.resize_pane(drag.axis, Some(drag.value + delta), w, cx)
    }
    pub(crate) fn splitter(&self, axis: Resize, w: &mut Window, cx: &mut Cx) -> Div {
        let c = self.colors;
        let horizontal = matches!(axis, Resize::Changes);
        let desk = self.desk();
        let width = self.stage_width(w);
        let (id, label, value, min, max, step) = match axis {
            Resize::Rail => (
                "topic-rail-size",
                "resizeTopicSidebar",
                self.session_rail_width(),
                directory::SessionRail::MIN,
                directory::SessionRail::MAX,
                12.,
            ),
            Resize::Child => (
                "child-size",
                "toolsResize",
                self.main_chat().map_or(56., |ch| ch.side_share * 100.),
                30.,
                65.,
                2.,
            ),
            Resize::Chat => (
                "chat-size",
                "toolsResize",
                desk.chat_share.unwrap_or(0.5) * 100.,
                30.,
                65.,
                2.,
            ),
            Resize::Explorer => {
                let (min, max) = desk.explorer_limits(width);
                ("tree-size", "folder", desk.file_width(width), min, max, 16.)
            }
            Resize::Changes => (
                "changes-size",
                "changedFiles",
                desk.files_share.unwrap_or(2. / 3.) * 100.,
                20.,
                88.,
                5.,
            ),
        };
        // Moving the pointer after an arrow key must not hide the keyboard
        // target. GPUI's default focus-visible style resets on MouseMove.
        let state = w.use_keyed_state(("splitter-focus", axis as usize), cx, |_, cx| {
            (cx.focus_handle().tab_stop(true), false)
        });
        let (focus, keyboard) = state.read(cx);
        let outlined = focus.is_focused(w) && (*keyboard || w.last_input_was_keyboard());
        let keys = state.clone();
        let reach = px(if matches!(axis, Resize::Explorer) {
            5.
        } else {
            4.
        });
        div()
            .flex_none()
            .relative()
            .when(horizontal, |v| v.h(px(0.)).w_full())
            .when(!horizontal, |v| v.w(px(1.)).h_full().bg(c.seam))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .when(horizontal, |v| v.top(px(-6.)).bottom(px(-6.)))
                    .when(!horizontal, |v| v.left(-reach).right(-reach))
                    .id(id)
                    .flex()
                    .items_center()
                    .justify_center()
                    .occlude()
                    .role(gpui::Role::Splitter)
                    .aria_label(tr(label))
                    .aria_orientation(if horizontal {
                        Orientation::Horizontal
                    } else {
                        Orientation::Vertical
                    })
                    .aria_numeric_value(value.round() as f64)
                    .aria_min_numeric_value(min as f64)
                    .aria_max_numeric_value(max as f64)
                    .aria_numeric_value_step(step as f64)
                    .track_focus(focus)
                    .cursor(if horizontal {
                        CursorStyle::ResizeUpDown
                    } else {
                        CursorStyle::ResizeLeftRight
                    })
                    .on_key_down(cx.listener(move |a, e: &KeyDownEvent, w, cx| {
                        let update = match e.keystroke.key.as_str() {
                            "home" => min,
                            "end" => max,
                            "up" if horizontal => value - step,
                            "down" if horizontal => value + step,
                            "left" if !horizontal => {
                                if matches!(axis, Resize::Explorer) {
                                    value + step
                                } else {
                                    value - step
                                }
                            }
                            "right" if !horizontal => {
                                if matches!(axis, Resize::Explorer) {
                                    value - step
                                } else {
                                    value + step
                                }
                            }
                            _ => return,
                        };
                        keys.update(cx, |s, _| s.1 = true);
                        a.resize_pane(axis, Some(update), w, cx);
                        w.prevent_default();
                        cx.stop_propagation()
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |a, e: &MouseDownEvent, w, cx| {
                            state.update(cx, |s, _| s.1 = false);
                            if e.click_count == 2 {
                                a.resize_pane(axis, None, w, cx);
                            } else {
                                a.resize = Some(DragLayout {
                                    axis,
                                    origin: e.position,
                                    value,
                                });
                                cx.notify();
                            }
                        }),
                    )
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|a, _, _, cx| {
                            if a.resize.is_some() {
                                a.finish_layout_drag();
                                cx.notify()
                            }
                        }),
                    )
                    .map(|handle| splitter_mark(handle, horizontal, outlined, c)),
            )
    }
    pub(crate) fn tools_view(&self, w: &mut Window, cx: &mut Cx) -> Div {
        let c = self.colors;
        let t = self.desk();
        let global = self.global_tools || self.split.is_some();
        let wheel = t.scroll.clone();
        let mut tabs = row()
            .id("tab-row")
            .role(gpui::Role::TabList)
            .h_full()
            .flex_1()
            .gap(px(6.))
            .overflow_x_scroll()
            .track_scroll(&t.scroll)
            .on_scroll(move |e, w, cx| {
                let delta = e.delta.pixel_delta(px(24.));
                if delta.x == px(0.) && wheel.max_offset().x > px(0.) {
                    let offset = (wheel.offset().x + delta.y).clamp(-wheel.max_offset().x, px(0.));
                    wheel.set_offset(point(offset, px(0.)));
                    cx.stop_propagation();
                    w.refresh()
                }
            });
        for (i, item) in t.tabs.iter().enumerate() {
            let (symbol, name) = match item {
                Tab::Terminal(n, _) => (
                    "terminal",
                    if *n == 1 {
                        tr("terminal")
                    } else {
                        format!("{} {n}", tr("terminal"))
                    },
                ),
                Tab::Browser(page) => ("globe", page.title()),
                Tab::Diff(_) => ("file-text", tr("changes")),
                Tab::Graph(_) => ("git-fork", "Git Graph".into()),
                Tab::Side => ("git-branch", tr("sideChat")),
                Tab::File(doc) => doc.read(cx).tab(cx),
            };
            let selected = t.active == i;
            tabs = tabs.child(
                action(("tab", i), cx, move |a, w, cx| a.select_tool(i, w, cx))
                    .group("tool-tab")
                    .role(gpui::Role::Tab)
                    .aria_label(name.clone())
                    .aria_selected(selected)
                    .h(px(32.))
                    .gap(px(8.))
                    .pl(px(10.))
                    .pr(px(4.))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(if selected { c.seam } else { c.line.opacity(0.) })
                    .when(selected, |v| v.bg(c.card))
                    .when(!selected, |v| v.hover(move |s| s.bg(c.selected)))
                    .flex_none()
                    .min_w(px(80.))
                    .max_w(px(220.))
                    .child(icon(symbol, 15., if selected { c.text } else { c.sub }))
                    .child(
                        label(
                            name.clone(),
                            ty::MENU_OPTION,
                            if selected { c.text } else { c.sub },
                        )
                        .flex_1()
                        .font_weight(if selected {
                            ty::ACTION_WEIGHT
                        } else {
                            FontWeight::NORMAL
                        }),
                    )
                    .child(
                        tool_sized(("close-tab", i), "x", 13., c, cx, move |a, w, cx| {
                            a.remove_tool(i, w, cx)
                        })
                        .tool_label(tr("closeNamed").replace("{name}", &name))
                        .size(px(28.))
                        .when(!selected, |v| {
                            v.opacity(0.)
                                .group_hover("tool-tab", |v| v.opacity(1.))
                                .focus(|s| s.opacity(1.))
                        }),
                    ),
            );
        }
        let mut strip = row()
            .h(px(if global { 46. } else { 40. }))
            .flex_none()
            .gap(px(8.))
            .px(px(if global { 10. } else { 8. }))
            .border_b_1()
            .border_color(c.seam)
            .child(tabs)
            .child(
                tool("new-tab", "plus", c, cx, |a, w, cx| {
                    a.show(Panel::NewTool, w, cx)
                })
                .tool_label(tr("newToolTab"))
                .size(px(32.)),
            );
        if global {
            strip = strip.child(
                tool("hide", "minimize-2", c, cx, Self::hide_tools)
                    .size(px(32.))
                    .tool_label(tr("hideTools")),
            )
        } else if !t.files {
            strip = strip.child(
                tool_sized("files", "panel-right-open", 15., c, cx, |a, w, cx| {
                    a.set_explorer(true, w, cx)
                })
                .tool_label(tr("showExplorer")),
            )
        }
        let mut center = col().flex_1().h_full().overflow_hidden().child(strip);
        match t.selected() {
            Some(Tab::Terminal(_, term)) => center = center.child(term.clone()),
            Some(Tab::Browser(page)) => {
                center = center
                    .child(page.bar(c, w, cx))
                    .child(page.content(self.panel.is_none() && self.resize.is_none(), c))
            }
            Some(Tab::File(doc)) => center = center.child(doc.clone()),
            Some(Tab::Diff(tab)) => center = center.child(self.full_diff(tab, cx)),
            Some(Tab::Graph(graph)) => center = center.child(graph.clone()),
            Some(Tab::Side) => {
                center = center.child(Entrance::Side.reveal(self.side_view(w, cx), cx))
            }
            None => (),
        }
        // Paint each divider after the panes it overlaps. Otherwise a click
        // on the document side of its hit area starts a drag but focuses the editor.
        row()
            .relative()
            .h_full()
            .bg(c.surface)
            .when(global, |v| v.flex_1())
            .when(!global, |v| {
                v.flex_none().w(px(self.session_tool_width(w))).pl(px(1.))
            })
            .when(global || !t.tabs.is_empty(), |v| v.child(center))
            .when(t.files, |v| {
                v.child(
                    self.explorer_view(w, cx).ml(px(1.)).relative().child(
                        self.splitter(Resize::Explorer, w, cx)
                            .absolute()
                            .top_0()
                            .left(px(-1.)),
                    ),
                )
            })
            .when(!global && !t.tabs.is_empty(), |v| {
                v.child(
                    self.splitter(Resize::Chat, w, cx)
                        .absolute()
                        .top_0()
                        .left_0(),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::restore_positions;

    #[test]
    fn restoring_terminals_preserves_order_and_selection() {
        let mut tabs = vec!["main.rs", "lib.rs"];
        let active = restore_positions(&mut tabs, 1, vec![(0, "shell"), (2, "watch")], 3);
        assert_eq!(tabs, ["shell", "main.rs", "watch", "lib.rs"]);
        assert_eq!(tabs[active], "lib.rs");

        let mut tabs = vec!["main.rs"];
        let active = restore_positions(&mut tabs, 0, vec![(0, "shell"), (3, "watch")], 3);
        assert_eq!(tabs, ["shell", "main.rs", "watch"]);
        assert_eq!(tabs[active], "watch");

        let mut tabs = vec![];
        let active = restore_positions(&mut tabs, 0, vec![(0, "shell"), (1, "watch")], 0);
        assert_eq!(tabs[active], "shell");
    }
}
