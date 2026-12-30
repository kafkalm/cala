use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use gpui_component::menu::{PopupMenu, PopupMenuItem};

pub(super) struct Naming {
    pub field: Entity<InputState>,
    pub action: &'static str,
    pub dir: String,
    pub original: String,
    pub folder: bool,
}

#[derive(Clone)]
pub(crate) struct FileDrag {
    pub task: String,
    pub entries: std::rc::Rc<Vec<(String, bool)>>,
    pub(super) colors: Colors,
}
impl Render for FileDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let c = self.colors;
        let mut title = base(&self.entries[0].0).to_owned();
        if self.entries.len() > 1 {
            title += &format!(" +{}", self.entries.len() - 1)
        }
        row()
            .bg(c.card)
            .rounded(px(7.))
            .shadow_md()
            .px(px(9.))
            .py(px(5.))
            .child(label(title, ty::BODY, c.text))
    }
}
fn base(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}
fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |v| v.0)
}
fn child(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.into()
    } else {
        format!("{dir}/{name}")
    }
}
fn top(paths: &[String]) -> Vec<&str> {
    let selected: HashSet<_> = paths.iter().map(String::as_str).collect();
    let mut seen = HashSet::new();
    paths
        .iter()
        .map(String::as_str)
        .filter(|p| {
            if !seen.insert(*p) {
                return false;
            }
            let mut dir = parent(p);
            while !dir.is_empty() {
                if selected.contains(dir) {
                    return false;
                }
                dir = parent(dir)
            }
            true
        })
        .collect()
}
fn transfer(paths: &[String], dir: &str, copy: bool) -> Vec<Value> {
    top(paths)
        .into_iter()
        .filter_map(|path| {
            let to = child(dir, base(path));
            (copy || to != path)
                .then(|| json!({"action":if copy{"copy"}else{"move"},"path":path,"to":to}))
        })
        .collect()
}
fn remap(path: &str, edits: &[Value]) -> Option<String> {
    for edit in edits {
        let Some(rest) = path.strip_prefix(edit.s("path")) else {
            continue;
        };
        if !rest.is_empty() && !rest.starts_with('/') {
            continue;
        }
        match edit.s("action") {
            "trash" => return None,
            "move" => return Some(format!("{}{rest}", edit.s("to"))),
            _ => (),
        }
    }
    Some(path.into())
}
// save_pane captured these paths before the background operation committed.
fn remap_saved_tabs(prefs: &mut Preferences, task: &str, done: &[Value]) {
    if let Some(paths) = prefs.tabs.get_mut(task) {
        *paths = paths.iter().filter_map(|p| remap(p, done)).collect();
        if paths.is_empty() {
            prefs.tabs.remove(task);
        }
    }
    if let Some(path) = prefs.active_file.remove(task).and_then(|p| remap(&p, done)) {
        prefs.active_file.insert(task.into(), path);
    }
}
fn destination(change: &Value) -> &str {
    first(change.s("to"), change.s("path"))
}
fn inverse(edits: &[Value], changes: &[Value]) -> Vec<Value> {
    edits
        .iter()
        .zip(changes)
        .rev()
        .map(|(e, c)| {
            if !c.s("ticket").is_empty() {
                json!({"action":"restore","ticket":c["ticket"],"path":c["path"]})
            } else if e.s("action") == "move" {
                json!({"action":"move","path":c["to"],"to":c["path"]})
            } else {
                json!({"action":"trash","path":destination(c)})
            }
        })
        .collect()
}
impl Explorer {
    pub(super) fn selection(&self, path: &str) -> Vec<String> {
        if self.picked.iter().any(|p| p == path) {
            self.picked.clone()
        } else {
            vec![path.into()]
        }
    }
    pub(super) fn dir(&self, path: &str) -> String {
        if self.directory(path) {
            path.into()
        } else {
            parent(path).into()
        }
    }
    pub(super) fn directory(&self, path: &str) -> bool {
        path.is_empty()
            || self
                .rows
                .iter()
                .any(|(_, v)| v.s("path") == path && v.yes("directory"))
    }
    fn expand_to(&mut self, path: &str) {
        let mut dir = parent(path);
        while !dir.is_empty() {
            self.expanded.insert(dir.into());
            dir = parent(dir)
        }
        self.locate = Some(path.into())
    }
    pub(super) fn pick(&mut self, i: usize, m: Modifiers) -> bool {
        self.cursor = i;
        let path = self.rows[i].1.s("path").to_owned();
        if m.shift
            && let Some(start) = self
                .rows
                .iter()
                .position(|(_, v)| v.s("path") == self.anchor)
        {
            self.picked.clear();
            let mut seen = HashSet::new();
            for (_, v) in &self.rows[start.min(i)..=start.max(i)] {
                if seen.insert(v.s("path")) {
                    self.picked.push(v.s("path").into())
                }
            }
            return true;
        }
        self.anchor = path.clone();
        if m.platform || m.control {
            if let Some(at) = self.picked.iter().position(|p| p == &path) {
                self.picked.remove(at);
            } else {
                self.picked.push(path)
            }
            return true;
        }
        self.picked = vec![path];
        false
    }
}

impl Cala {
    pub(super) fn tree_key(
        &mut self,
        index: usize,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(t) = self
            .explorer_mut()
            .filter(|t| !t.pending && t.naming.is_none())
        else {
            return;
        };
        let Some((depth, v)) = t.rows.get(index) else {
            return;
        };
        let path = v.s("path").to_owned();
        let key = &event.keystroke;
        let command = key.modifiers.platform || key.modifiers.control;
        let open = t.expanded.contains(&path);
        let action = match (command, key.key.as_str()) {
            (true, "x") => "cut",
            (true, "c") => "copy",
            (true, "v") => "paste",
            (true, "d") => "duplicateFile",
            (true, "z") if !key.modifiers.shift => "undoMove",
            (true, "backspace") | (false, "delete") => "moveToTrash",
            (false, "f2") => "rename",
            (false, "enter") if cfg!(target_os = "macos") => "rename",
            (true, "a") => {
                let mut seen = HashSet::new();
                t.picked = t
                    .rows
                    .iter()
                    .map(|(_, v)| v.s("path"))
                    .filter(|path| seen.insert(*path))
                    .map(str::to_string)
                    .collect();
                ""
            }
            (_, "escape") => {
                t.clip = None;
                t.picked.clear();
                ""
            }
            (_, "enter" | "space") | (true, "down") => "open",
            (false, "left") if open => "open",
            (false, "right") if v.yes("directory") && !open => "open",
            _ => {
                let next = match key.key.as_str() {
                    "up" => index.saturating_sub(1),
                    "down" => (index + 1).min(t.rows.len() - 1),
                    "home" => 0,
                    "end" => t.rows.len() - 1,
                    "left" => t
                        .rows
                        .iter()
                        .position(|(_, v)| v.s("path") == parent(&path))
                        .unwrap_or(index),
                    "right" if t.rows.get(index + 1).is_some_and(|(d, _)| d > depth) => index + 1,
                    _ => return,
                };
                t.pick(
                    next,
                    Modifiers {
                        shift: key.modifiers.shift,
                        ..Default::default()
                    },
                );
                if let Some(scroll) = t.scroll.get() {
                    scroll.scroll_to_reveal_item(next)
                }
                t.keyboard.as_ref().unwrap().focus(w, cx);
                ""
            }
        };
        match action {
            "" => cx.notify(),
            "open" => self.select_entry(index, w, cx),
            _ => self.tree_action(action, &path, w, cx),
        }
        cx.stop_propagation()
    }
    pub(super) fn writable_tree(&self) -> bool {
        self.chat
            .as_ref()
            .is_some_and(|ch| self.board.task(&ch.id).s("race_state") != "inactive")
    }
    pub(super) fn local_tree(&self) -> bool {
        self.core.as_ref().is_some_and(Core::is_local)
            && self
                .chat
                .as_ref()
                .is_some_and(|ch| owner(&ch.id).is_empty())
    }
    pub(super) fn tree_menu(
        &self,
        path: String,
        options: bool,
        cx: &Cx,
    ) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + use<> {
        let app = cx.weak_entity();
        let tree = self.explorer().unwrap();
        let owner = tree.id();
        let root = path.is_empty();
        let multi = tree.picked.len() > 1 && tree.picked.contains(&path);
        let edit = self.writable_tree() && !tree.pending;
        let local = self.local_tree();
        let paste = tree.clip.is_some();
        let undo = !tree.undo.is_empty();
        let hidden = !tree.hide_hidden;
        let ignored = !self.prefs.hide_ignored;
        let locate = matches!(self.desk().selected(), Some(Tab::File(_)));
        move |mut menu, _, _| {
            let item = |key: &'static str| {
                let app = app.clone();
                let p = path.clone();
                let mut item = PopupMenuItem::new(tr(key))
                    .disabled(key == "paste" && !paste)
                    .checked(match key {
                        "showHidden" => hidden,
                        "showIgnored" => ignored,
                        _ => false,
                    })
                    .on_click(move |_, w, cx| {
                        let p = p.clone();
                        let app = app.clone();
                        w.defer(cx, move |w, cx| {
                            let _ = app.update(cx, |a, cx| {
                                if a.explorer().is_some_and(|t| t.id() == owner) {
                                    a.tree_action(key, &p, w, cx)
                                }
                            });
                        });
                    });
                let glyph = match key {
                    "newFile" => "file-plus",
                    "newFolder" => "folder-plus",
                    "showInFinder" => "folder-open",
                    "openInTerminal" => "terminal",
                    "findInFolder" => "folder-search",
                    "cut" => "scissors",
                    "copy" | "copyRelativePath" => "copy",
                    "copyFullPath" => "link",
                    "paste" => "clipboard",
                    "duplicateFile" => "copy-plus",
                    "moveToTrash" => "trash",
                    "undoMove" => "undo-2",
                    "rename" => "pencil",
                    "locateFile" => "search",
                    _ => "",
                };
                if !glyph.is_empty() {
                    item = item
                        .icon(gpui_component::Icon::default().path(format!("icons/{glyph}.svg")))
                }
                if key == "moveToTrash" {
                    item = item.danger()
                }
                item
            };
            if edit && (!multi || options) {
                menu = menu
                    .item(item("newFile"))
                    .item(item("newFolder"))
                    .separator()
            }
            if options {
                if locate {
                    menu = menu.item(item("locateFile"))
                }
                return menu.item(item("showHidden")).item(item("showIgnored"));
            }
            if !multi {
                if local {
                    menu = menu.item(item("showInFinder"))
                }
                menu = menu
                    .item(item("openInTerminal"))
                    .item(item("findInFolder"))
                    .separator()
            }
            if edit {
                if !root {
                    menu = menu.item(item("cut")).item(item("copy"))
                }
                if !multi {
                    menu = menu.item(item("paste"))
                }
                if !root {
                    menu = menu.item(item("duplicateFile"))
                }
                menu = menu.separator()
            }
            menu = menu.item(item("copyFullPath"));
            if !root {
                menu = menu.item(item("copyRelativePath"))
            }
            if edit && (!root || undo) {
                menu = menu.separator();
                if !root && !multi {
                    menu = menu.item(item("rename"))
                }
                if !root {
                    menu = menu.item(item("moveToTrash"))
                }
                if undo {
                    menu = menu.item(item("undoMove"))
                }
            }
            menu
        }
    }
    pub(super) fn tree_action(
        &mut self,
        key: &'static str,
        path: &str,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(tree) = self.explorer() else { return };
        let paths = tree.selection(path);
        let dir = tree.dir(path);
        let edits = match key {
            "copyFullPath" | "copyRelativePath" => {
                let lines = paths
                    .iter()
                    .map(|p| {
                        if key == "copyFullPath" {
                            tree.absolute(p)
                        } else {
                            p.clone()
                        }
                    })
                    .collect::<Vec<_>>();
                cx.write_to_clipboard(ClipboardItem::new_string(lines.join("\n")));
                return;
            }
            "showInFinder" => {
                cx.reveal_path(std::path::Path::new(&tree.absolute(path)));
                return;
            }
            "openInTerminal" => {
                return self.add_terminal_in((!dir.is_empty()).then_some(dir), w, cx);
            }
            "findInFolder" => {
                let t = self.explorer_mut().unwrap();
                t.scope = dir;
                t.by_name = false;
                t.picked.clear();
                t.query.as_ref().unwrap().update(cx, |s, cx| {
                    s.set_placeholder(tr("searchFileContents"), w, cx)
                });
                return self.reset_explorer_query(w, cx);
            }
            "showHidden" | "showIgnored" => {
                if key == "showHidden" {
                    let hidden = !self.prefs.hide_hidden;
                    self.prefs.hide_hidden = hidden;
                    let t = self.explorer_mut().unwrap();
                    t.hide_hidden = hidden;
                    t.flatten();
                    cx.notify();
                } else {
                    self.prefs.hide_ignored = !self.prefs.hide_ignored;
                    self.refresh_explorer(w, cx)
                }
                self.prefs.save();
                return;
            }
            "locateFile" => {
                let Some(Tab::File(doc)) = self.desk().selected() else {
                    return;
                };
                let p = doc.read(cx).path.clone();
                self.reset_explorer_query(w, cx);
                let t = self.explorer_mut().unwrap();
                t.scope.clear();
                t.expand_to(&p);
                t.picked = vec![p];
                return self.refresh_explorer(w, cx);
            }
            _ if !self.writable_tree() || tree.pending => return,
            "newFile" | "newFolder" | "rename" => {
                let rename = key == "rename";
                let value = if rename { base(path) } else { "" };
                let end = if rename && !tree.directory(path) {
                    value.rfind('.').filter(|i| *i > 0).unwrap_or(value.len())
                } else {
                    value.len()
                };
                let field = cx.new(|cx| InputState::new(w, cx).default_value(value.to_string()));
                cx.subscribe_in(&field, w, |a, field, event, w, cx| {
                    if !a
                        .explorer()
                        .and_then(|t| t.naming.as_ref())
                        .is_some_and(|n| n.field == *field)
                    {
                        return;
                    }
                    match event {
                        InputEvent::PressEnter { .. } => a.commit_name(w, cx),
                        InputEvent::Change => {
                            a.explorer_mut().unwrap().action_error.clear();
                            cx.notify()
                        }
                        _ => (),
                    }
                })
                .detach();
                if tree.searching {
                    self.reset_explorer_query(w, cx)
                }
                let t = self.explorer_mut().unwrap();
                t.scope.clear();
                t.action_error.clear();
                let dir = if rename { parent(path).to_owned() } else { dir };
                t.expand_to(&child(&dir, value));
                let folder = key == "newFolder" || rename && t.directory(path);
                t.naming = Some(Naming {
                    folder,
                    action: key,
                    field: field.clone(),
                    dir,
                    original: path.into(),
                });
                t.flatten();
                if !t.reveal_row() {
                    self.refresh_explorer(w, cx)
                }
                field.update(cx, |s, cx| {
                    s.focus(w, cx);
                    s.set_selected_range(0..end, cx)
                });
                cx.notify();
                return;
            }
            "copy" | "cut" => {
                self.explorer_mut().unwrap().clip = Some((paths, key == "cut"));
                cx.notify();
                return;
            }
            "paste" => {
                let Some((clip, cut)) = &tree.clip else {
                    return;
                };
                transfer(clip, &dir, !cut)
            }
            "duplicateFile" => top(&paths)
                .into_iter()
                .map(|p| json!({"action":"copy","path":p,"to":p}))
                .collect(),
            "moveToTrash" => top(&paths)
                .into_iter()
                .map(|p| json!({"action":"trash","path":p}))
                .collect(),
            "undoMove" => tree.undo.last().cloned().unwrap_or_default(),
            _ => return,
        };
        self.apply_edits(edits, key == "undoMove", w, cx)
    }
    pub(super) fn cancel_name(&mut self, cx: &mut Cx) {
        if let Some(t) = self.explorer_mut().filter(|t| !t.pending) {
            t.naming = None;
            t.flatten();
            t.action_error.clear();
            cx.notify()
        }
    }
    pub(super) fn commit_name(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(t) = self.explorer_mut().filter(|t| !t.pending) else {
            return;
        };
        let Some(n) = &t.naming else { return };
        let value = n.field.read(cx).value();
        if value.trim().is_empty() || value.contains('/') || matches!(value.as_ref(), "." | "..") {
            t.action_error = tr("invalidFileName");
            cx.notify();
            return;
        }
        let path = child(&n.dir, &value);
        let edit = match n.action {
            "rename" if path == n.original => return self.cancel_name(cx),
            "rename" => json!({"action":"move","path":n.original,"to":path}),
            "newFolder" => json!({"action":"folder","path":path}),
            _ => json!({"action":"file","path":path}),
        };
        self.apply_edits(vec![edit], false, w, cx)
    }
    pub(super) fn move_files(&mut self, drag: &FileDrag, dir: &str, w: &mut Window, cx: &mut Cx) {
        if !self.chat.as_ref().is_some_and(|ch| ch.id == drag.task) {
            return;
        }
        let paths = drag
            .entries
            .iter()
            .map(|(p, _)| p.clone())
            .collect::<Vec<_>>();
        self.apply_edits(transfer(&paths, dir, w.modifiers().alt), false, w, cx)
    }
    pub(super) fn import_files(
        &mut self,
        paths: &ExternalPaths,
        dir: &str,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if !self.local_tree() || !self.writable_tree() {
            return;
        }
        let Some(t) = self.explorer_mut().filter(|t| !t.pending) else {
            return;
        };
        let token = t.id();
        let files = paths.0.clone();
        let dir = dir.to_string();
        let too_large = tr("fileTooLarge");
        t.pending = true;
        let task = self.chat.as_ref().unwrap().id.clone();
        cx.notify();
        self.job(
            w,
            cx,
            move |_| {
                let mut edits = vec![];
                for file in files {
                    if !file.is_file() {
                        continue;
                    }
                    anyhow::ensure!(file.metadata()?.len() <= 16 * 1024 * 1024, "{too_large}");
                    let Some(name) = file.file_name().and_then(|s| s.to_str()) else {
                        continue;
                    };
                    let data = STANDARD.encode(std::fs::read(&file)?);
                    edits.push(json!({"action":"file","path":child(&dir,name),"data":data}));
                }
                Ok(edits)
            },
            move |a, r, w, cx| {
                let Some(t) = a.original_tree(&task, token) else {
                    return;
                };
                t.pending = false;
                match r {
                    Ok(edits) => a.apply_tree_edits(task, edits, false, w, cx),
                    Err(e) => t.action_error = e.to_string(),
                }
                cx.notify()
            },
        )
    }
    fn apply_edits(&mut self, edits: Vec<Value>, undo: bool, w: &mut Window, cx: &mut Cx) {
        if let Some(ch) = &self.chat {
            self.apply_tree_edits(ch.id.clone(), edits, undo, w, cx)
        }
    }
    fn apply_tree_edits(
        &mut self,
        task: String,
        edits: Vec<Value>,
        undo: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if edits.is_empty() || self.board.task(&task).s("race_state") == "inactive" {
            return;
        }
        let Some(ch) = self.chat_mut(&task) else {
            return;
        };
        let Some(tree) = ch.tools.explorer.as_mut().filter(|t| !t.pending) else {
            return;
        };
        tree.pending = true;
        tree.action_error.clear();
        tree.notice.clear();
        let token = tree.id();
        let affected = ch
            .tools
            .tabs
            .iter()
            .filter_map(|tab| {
                let Tab::File(doc) = tab else { return None };
                let path = &doc.read(cx).path;
                (remap(path, &edits).as_ref() != Some(path)).then(|| doc.clone())
            })
            .collect::<Vec<_>>();
        for doc in &affected {
            doc.update(cx, |d, cx| {
                d.moving = true;
                if d.dirty(cx) && !d.conflict() {
                    d.flush(false, w, cx)
                }
                cx.notify()
            })
        }
        cx.notify();
        let focus = w.focused(cx);
        cx.spawn_in(w, async move |weak, cx| {
            // An edit can already be saving on blur. Wait for that same save,
            // then verify its result before moving its path.
            loop {
                let state = weak
                    .update(cx, |a, cx| {
                        a.original_tree(&task, token)?;
                        Some((
                            affected.iter().any(|e| e.read(cx).saving),
                            affected.iter().any(|e| e.read(cx).dirty(cx)),
                            a.core.clone(),
                        ))
                    })
                    .ok()
                    .flatten();
                match state {
                    Some((true, _, _)) => {
                        cx.background_executor()
                            .timer(Duration::from_millis(30))
                            .await
                    }
                    Some((false, false, Some(core))) => {
                        let route = resource("tasks", &task, "files");
                        let result = cx
                            .background_spawn(async move {
                                let mut changes = vec![];
                                let mut error = String::new();
                                let mut start = 0;
                                while start < edits.len() {
                                    let mut end = start;
                                    let mut size = 0;
                                    while end < edits.len() {
                                        size += edits[end].s("data").len();
                                        if end > start && size > 22 * 1024 * 1024 {
                                            break;
                                        }
                                        end += 1;
                                    }
                                    match core.request("PUT", &route, json!(&edits[start..end])) {
                                        Ok(result) => {
                                            changes.extend_from_slice(result["changes"].items());
                                            if !result.s("error").is_empty() {
                                                error = result.s("error").into();
                                                break;
                                            }
                                        }
                                        Err(e) => {
                                            error = e.to_string();
                                            break;
                                        }
                                    }
                                    start = end;
                                }
                                (edits, changes, error)
                            })
                            .await;
                        let _ = weak.update_in(cx, |a, w, cx| {
                            for e in affected {
                                e.update(cx, |d, cx| {
                                    d.moving = false;
                                    cx.notify()
                                })
                            }
                            if a.original_tree(&task, token).is_some() {
                                a.edited_files(task, undo, result, w.focused(cx) == focus, w, cx)
                            }
                        });
                        return;
                    }
                    _ => break,
                }
            }
            let _ = weak.update(cx, |a, cx| {
                for e in affected {
                    e.update(cx, |d, cx| {
                        d.moving = false;
                        cx.notify()
                    })
                }
                if let Some(t) = a.original_tree(&task, token) {
                    t.pending = false;
                    t.action_error = tr("fileUnsaved");
                    cx.notify()
                }
            });
        })
        .detach()
    }
    fn edited_files(
        &mut self,
        task: String,
        undo: bool,
        (edits, changes, error): (Vec<Value>, Vec<Value>, String),
        same_focus: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let current = self.chat.as_ref().is_some_and(|ch| ch.id == task);
        let foreground = current
            && same_focus
            && self.tools_visible()
            && self.panel.is_none()
            && !self.full_bot();
        let tools = &mut self.chat_mut(&task).unwrap().tools;
        let t = tools.explorer.as_mut().unwrap();
        t.pending = false;
        t.action_error = error;
        cx.notify();
        if changes.is_empty() {
            return;
        }
        let done = &edits[..changes.len()];
        let removed = done[0].s("action") == "trash";
        if undo {
            t.undo.pop();
            if changes.len() < edits.len() {
                t.undo.push(edits[changes.len()..].to_vec())
            }
        } else {
            if t.undo.len() == 50 {
                t.undo.remove(0);
            }
            t.undo.push(inverse(done, &changes));
            if removed {
                t.notice = changes
                    .iter()
                    .map(|c| base(c.s("path")))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        }
        if let Some((paths, cut)) = t.clip.take() {
            let paths = paths
                .iter()
                .filter_map(|p| remap(p, done))
                .collect::<Vec<_>>();
            if !paths.is_empty() && !(cut && done.iter().any(|e| e.s("action") == "move")) {
                t.clip = Some((paths, cut))
            }
        }
        t.naming = None;
        t.flatten();
        t.expanded = t.expanded.iter().filter_map(|p| remap(p, done)).collect();
        t.picked.clear();
        let path = destination(&changes[0]);
        if !removed {
            t.picked = changes.iter().map(|c| destination(c).to_string()).collect();
            t.anchor = path.into();
            t.expand_to(path);
            t.scope.clear();
        }
        let clear_search = !removed && t.searching && foreground;
        let mut close = vec![];
        let mut reload = false;
        for (i, tab) in tools.tabs.iter().enumerate() {
            let Tab::File(doc) = tab else { continue };
            let current = &doc.read(cx).path;
            let Some(next) = remap(current, done) else {
                close.push(i);
                continue;
            };
            if next != *current {
                let address = t.absolute(&next);
                doc.update(cx, |d, cx| d.relocate(next, address, cx));
                reload |= i == tools.active;
            }
        }
        let mut forgotten = vec![];
        for i in close.into_iter().rev() {
            if let Tab::File(doc) = tools.take_tab(i) {
                forgotten.push(doc)
            }
        }
        let closed = !forgotten.is_empty();
        if !foreground
            && (reload || closed)
            && let Some(Tab::File(doc)) = tools.selected()
        {
            doc.update(cx, |d, _| d.refresh_pending = true);
        }
        for doc in forgotten {
            self.forget_document(&doc, cx)
        }
        if current {
            self.save_tabs(cx);
            if clear_search {
                self.reset_explorer_query(w, cx)
            }
            if closed && foreground {
                self.focus_after_close(w, cx)
            } else if closed
                && let Some(ch) = &mut self.chat
                && ch.tools.tabs.is_empty()
            {
                ch.show_tools &= ch.tools.auto_explorer();
                ch.list.remeasure();
            } else if foreground && reload {
                self.focus_tool(w, cx)
            }
        } else if done
            .iter()
            .any(|e| matches!(e.s("action"), "move" | "trash"))
        {
            remap_saved_tabs(&mut self.prefs, &task, done);
            self.prefs.save()
        }
        self.refresh_tree(task, w, cx);
        if foreground && !undo && done[0].s("action") == "file" && done[0]["data"].is_null() {
            self.load_document(path, 0, None, w, cx)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn move_only_ancestors_and_remap_whole_segments() {
        let edits = transfer(
            &[
                "src".into(),
                "src/sub/a".into(),
                "src".into(),
                "out/index.ts".into(),
            ],
            "out",
            false,
        );
        assert_eq!(
            edits,
            vec![json!({"action":"move","path":"src","to":"out/src"})]
        );
        assert_eq!(remap("src/sub/a", &edits).as_deref(), Some("out/src/sub/a"));
        assert_eq!(remap("src2/sub/a", &edits).as_deref(), Some("src2/sub/a"));
        assert_eq!(
            remap("src/sub/a", &[json!({"action":"trash","path":"src"})]),
            None
        );
    }
    #[test]
    fn background_move_and_trash_only_update_the_owning_session() {
        let mut prefs = Preferences::default();
        for id in ["parent", "child"] {
            prefs.tabs.insert(id.into(), vec!["src/a".into()]);
            prefs.active_file.insert(id.into(), "src/a".into());
        }
        remap_saved_tabs(
            &mut prefs,
            "parent",
            &[json!({"action":"move","path":"src","to":"lib"})],
        );
        assert_eq!(prefs.tabs["parent"], ["lib/a"]);
        assert_eq!(prefs.active_file["parent"], "lib/a");
        remap_saved_tabs(
            &mut prefs,
            "parent",
            &[json!({"action":"trash","path":"lib"})],
        );
        assert!(!prefs.tabs.contains_key("parent"));
        assert!(!prefs.active_file.contains_key("parent"));
        assert_eq!(prefs.tabs["child"], ["src/a"]);
        assert_eq!(prefs.active_file["child"], "src/a");
    }
    #[test]
    fn reverse_only_committed_changes() {
        let edits = [
            json!({"action":"move","path":"a","to":"b"}),
            json!({"action":"copy","path":"b","to":"b"}),
            json!({"action":"trash","path":"c"}),
            json!({"action":"file","path":"d"}),
        ];
        let changes = [
            json!({"path":"a","to":"b"}),
            json!({"path":"b","to":"b copy"}),
            json!({"path":"c","ticket":"restore"}),
        ];
        assert_eq!(
            inverse(&edits, &changes),
            vec![
                json!({"action":"restore","path":"c","ticket":"restore"}),
                json!({"action":"trash","path":"b copy"}),
                json!({"action":"move","path":"b","to":"a"})
            ]
        )
    }
}
