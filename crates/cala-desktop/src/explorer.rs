use super::*;
use gpui_component::{
    button::{Button, ButtonVariants},
    menu::{ContextMenuExt, DropdownMenu},
};
mod actions;
pub(crate) use actions::FileDrag;
use gpui_component::scroll::ScrollableElement;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tools::{Resize, Tab};

#[derive(Default)]
pub struct Explorer {
    pub root: Value,
    expanded: HashSet<String>,
    folders: HashMap<String, Vec<Value>>,
    statuses: HashMap<String, char>,
    rows: Vec<(usize, Value)>,
    query: Option<Entity<InputState>>,
    scroll: std::cell::OnceCell<ListState>,
    by_name: bool,
    scope: String,
    hide_hidden: bool,
    picked: Vec<String>,
    keyboard: Option<FocusHandle>,
    cursor: usize,
    anchor: String,
    locate: Option<String>,
    clip: Option<(Vec<String>, bool)>,
    naming: Option<actions::Naming>,
    undo: Vec<Vec<Value>>,
    pending: bool,
    action_error: String,
    notice: String,
    passive: bool,
    searching: bool,
    limited: bool,
    generation: u64,
    cancel: Arc<AtomicBool>,
    pub(super) changes: changes::Tree,
    busy: bool,
    error: String,
}
impl Drop for Explorer {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
}
impl Explorer {
    fn id(&self) -> EntityId {
        self.query.as_ref().unwrap().entity_id()
    }
    fn flatten(&mut self) {
        fn visit(
            parent: &str,
            dirs: &HashMap<String, Vec<Value>>,
            open: &HashSet<String>,
            rows: &mut Vec<(usize, Value)>,
            depth: usize,
            hide_hidden: bool,
        ) {
            if let Some(entries) = dirs.get(parent) {
                for item in entries {
                    if hide_hidden
                        && item
                            .s("path")
                            .rsplit('/')
                            .next()
                            .is_some_and(|s| s.starts_with('.'))
                    {
                        continue;
                    }
                    rows.push((depth, item.clone()));
                    let name = item.s("path");
                    if item.yes("directory") && open.contains(name) {
                        visit(name, dirs, open, rows, depth + 1, hide_hidden)
                    }
                }
            }
        }
        if !self.searching {
            self.rows.clear();
            visit(
                "",
                &self.folders,
                &self.expanded,
                &mut self.rows,
                0,
                self.hide_hidden,
            );
            // The draft occupies a virtual row immediately below its parent.
            if let Some(n) = &self.naming
                && n.action != "rename"
            {
                let (i, depth, path) = if n.dir.is_empty() {
                    (0, 0, String::new())
                } else if let Some((i, (depth, _))) = self
                    .rows
                    .iter()
                    .enumerate()
                    .find(|(_, (_, v))| v.s("path") == n.dir)
                {
                    (i + 1, depth + 1, format!("{}/", n.dir))
                } else {
                    return;
                };
                self.rows.insert(
                    i,
                    (
                        depth,
                        json!({"path":path,"directory":n.folder,"naming":true}),
                    ),
                );
            }
        }
    }
    fn reveal_row(&mut self) -> bool {
        let Some(path) = &self.locate else {
            return false;
        };
        let Some(i) = self.rows.iter().position(|(_, v)| v.s("path") == path) else {
            return false;
        };
        self.locate = None;
        self.cursor = i;
        let scroll = self.scroll.get_or_init(|| {
            ListState::new(self.rows.len(), ListAlignment::Top, px(0.))
                .with_uniform_item_height(px(24.))
        });
        let n = scroll.item_count();
        if n < self.rows.len() {
            scroll.splice(n..n, self.rows.len() - n)
        }
        scroll.scroll_to_reveal_item(i);
        true
    }
    pub(crate) fn absolute(&self, path: &str) -> String {
        let root = self.root.s("path");
        let sep = first(self.root.s("separator"), "/");
        if path.is_empty() {
            return root.into();
        }
        format!("{root}{sep}{}", path.replace('/', sep))
    }
}
impl Cala {
    pub(crate) fn explorer_state(&self, state: &mut Value) {
        if let Some(tree) = self.explorer() {
            state["tree_count"] = json!(tree.rows.len());
            state["tree_searching"] = json!(tree.searching);
            state["tree_busy"] = json!(tree.busy || tree.pending);
            state["tree_error"] = json!(!tree.error.is_empty() || !tree.action_error.is_empty());
            state["tree_clip"] =
                json!(
                    tree.clip
                        .as_ref()
                        .map(|(_, cut)| if *cut { "cut" } else { "copy" })
                );
            state["tree_limit"] = json!(tree.limited);
        }
    }
    pub(super) fn explorer(&self) -> Option<&Explorer> {
        self.chat.as_ref()?.tools.explorer.as_ref()
    }
    pub(super) fn explorer_mut(&mut self) -> Option<&mut Explorer> {
        self.chat.as_mut()?.tools.explorer.as_mut()
    }
    // A split keeps the inactive chat alive. Reopening the same task, however,
    // creates a different tree and must not inherit an old request.
    fn original_tree(&mut self, task: &str, query: EntityId) -> Option<&mut Explorer> {
        self.chat_mut(task)?
            .tools
            .explorer
            .as_mut()
            .filter(|tree| tree.id() == query)
    }
    pub(crate) fn init_explorer(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = self.chat.as_mut() else { return };
        let query = cx.new(|cx| InputState::new(w, cx).placeholder(tr("searchFileContents")));
        cx.subscribe_in(&query, w, |a, field, event, w, cx| {
            if a.explorer().and_then(|e| e.query.as_ref()) != Some(field) {
                return;
            }
            match event {
                InputEvent::Change => a.search_files(w, cx),
                InputEvent::PressEnter { .. }
                    if a.explorer()
                        .is_some_and(|tree| tree.searching && !tree.busy) =>
                {
                    a.select_entry(0, w, cx)
                }
                _ => (),
            }
        })
        .detach();
        ch.tools.files = true;
        let mut tree = Explorer::default();
        tree.query = Some(query);
        tree.keyboard = Some(cx.focus_handle().tab_stop(true));
        tree.hide_hidden = self.prefs.hide_hidden;
        tree.passive = ch.tools.auto_explorer();
        ch.tools.explorer = Some(tree);
        self.refresh_explorer(w, cx)
    }
    pub fn set_explorer(&mut self, on: bool, w: &mut Window, cx: &mut Cx) {
        if !on && self.desk().tabs.is_empty() {
            return self.toggle_tools(w, cx);
        }
        if let Some(ch) = &mut self.chat {
            ch.tools.files = on;
            ch.list.remeasure();
            if on {
                self.refresh_explorer(w, cx)
            } else if let Some(t) = &ch.tools.explorer {
                t.cancel.store(true, Ordering::Relaxed)
            }
        }
        cx.notify()
    }
    pub(crate) fn refresh_explorer(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = self.chat.as_ref() else { return };
        self.refresh_tree(ch.id.clone(), w, cx)
    }
    fn refresh_tree(&mut self, task: String, w: &mut Window, cx: &mut Cx) {
        let id = task.clone();
        let ignored = self.prefs.hide_ignored;
        let Some(tree) = self
            .chat_mut(&task)
            .and_then(|ch| ch.tools.explorer.as_mut())
        else {
            return;
        };
        tree.generation += 1;
        let generation = tree.generation;
        let entity = tree.id();
        let passive = std::mem::take(&mut tree.passive);
        let mut dirs = tree.expanded.iter().cloned().collect::<Vec<_>>();
        dirs.push(String::new());
        tree.busy = true;
        tree.error.clear();
        self.job(
            w,
            cx,
            move |api| {
                let mut folders = HashMap::new();
                let mut root = Value::Null;
                for path in dirs {
                    let page = api.get(&resource(
                        "tasks",
                        &id,
                        &format!(
                            "files?hide_ignored={ignored}&existing_only={passive}&path={}",
                            enc(&path)
                        ),
                    ));
                    if !path.is_empty() && page.is_err() {
                        continue;
                    }
                    let mut page = page?;
                    if path.is_empty() {
                        root = page["root"].take()
                    }
                    folders.insert(path, page["entries"].items().to_vec());
                }
                Ok((root, folders))
            },
            move |a, r, w, cx| {
                let Some(tree) = a
                    .original_tree(&task, entity)
                    .filter(|t| t.generation == generation)
                else {
                    return;
                };
                tree.busy = false;
                match r {
                    Ok((root, folders)) => {
                        tree.root = root;
                        tree.folders = folders;
                        tree.flatten();
                        tree.reveal_row();
                        if tree.searching {
                            a.search_tree(task.clone(), w, cx)
                        }
                        // A slow Git scan must not delay browsing the files.
                        let route = resource("tasks", &task, "changes?scope=both");
                        a.job(
                            w,
                            cx,
                            move |api| api.get(&route),
                            move |a, result, w, cx| {
                                let current = a.chat.as_ref().is_some_and(|ch| ch.id == task);
                                let Some(tree) = a
                                    .original_tree(&task, entity)
                                    .filter(|t| t.generation == generation)
                                else {
                                    return;
                                };
                                let changes =
                                    result.unwrap_or_else(|e| json!({"error":e.to_string()}));
                                let scope_was_uncommitted = tree.changes.uncommitted;
                                tree.statuses.clear();
                                for file in changes["entries"].items() {
                                    let mut path = file.s("path");
                                    if let Some(code) = file.s("status").chars().next() {
                                        tree.statuses.insert(path.into(), code);
                                    }
                                    while let Some((dir, _)) = path.rsplit_once('/') {
                                        tree.statuses.insert(dir.into(), 'M');
                                        path = dir;
                                    }
                                }
                                tree.changes.install(changes);
                                let scope_changed =
                                    scope_was_uncommitted != tree.changes.uncommitted;
                                if scope_changed && current {
                                    a.sync_change_scope(w, cx)
                                }
                                cx.notify()
                            },
                        );
                    }
                    Err(e) => tree.error = e.to_string(),
                }
                cx.notify()
            },
        )
    }
    fn search_files(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = self.chat.as_ref() else { return };
        self.search_tree(ch.id.clone(), w, cx)
    }
    fn search_tree(&mut self, id: String, w: &mut Window, cx: &mut Cx) {
        let Some(tree) = self.chat_mut(&id).and_then(|ch| ch.tools.explorer.as_mut()) else {
            return;
        };
        tree.cancel.store(true, Ordering::Relaxed);
        tree.cancel = Default::default();
        let cancelled = tree.cancel.clone();
        let needle = tree
            .query
            .as_ref()
            .unwrap()
            .read(cx)
            .value()
            .trim()
            .to_owned();
        let scope = enc(&tree.scope);
        let mode = if tree.by_name { "name" } else { "content" };
        tree.searching = !needle.is_empty();
        tree.limited = false;
        tree.scroll = Default::default();
        tree.rows.clear();
        tree.picked.clear();
        tree.busy = tree.searching;
        tree.error.clear();
        cx.notify();
        if !tree.searching {
            tree.flatten();
            return;
        }
        let Some(core) = self.core.clone() else {
            return;
        };
        cx.spawn_in(w, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(150))
                .await;
            if cancelled.load(Ordering::Relaxed) {
                return;
            }
            let route = resource("tasks", &id, "files");
            let mut query = format!("mode={mode}&path={scope}&q={}", enc(&needle));
            let mut cursor = String::new();
            loop {
                let api = core.clone();
                let path = format!("{route}?{query}");
                let page = cx.background_spawn(async move { api.get(&path) }).await;
                if let Ok(page) = &page {
                    cursor = page.s("cursor").to_owned()
                }
                if cancelled.load(Ordering::Relaxed) {
                    break;
                }
                let more = this
                    .update(cx, |a, cx| {
                        let Some(tree) = a
                            .chat_mut(&id)
                            .and_then(|ch| ch.tools.explorer.as_mut())
                            .filter(|t| Arc::ptr_eq(&t.cancel, &cancelled))
                        else {
                            return false;
                        };
                        match page {
                            Ok(mut page) => {
                                // Core returns at most 48 rows per page and a 201st hit as the overflow signal.
                                if let Some(entries) = page["entries"].as_array_mut() {
                                    tree.limited = tree.rows.len() + entries.len() > 200;
                                    tree.rows.extend(
                                        entries
                                            .drain(..)
                                            .take(200 - tree.rows.len())
                                            .map(|v| (0, v)),
                                    );
                                }
                                tree.busy = !tree.limited && !cursor.is_empty();
                            }
                            Err(e) => {
                                tree.busy = false;
                                tree.error = e.to_string()
                            }
                        }
                        cx.notify();
                        tree.busy
                    })
                    .unwrap_or(false);
                if !more {
                    break;
                }
                query = format!("cursor={}", enc(&cursor));
            }
            if !cursor.is_empty() {
                let cancel = format!("{route}?cursor={}&cancel=true", enc(&cursor));
                cx.background_spawn(async move {
                    let _ = core.get(&cancel);
                })
                .detach()
            }
        })
        .detach()
    }
    pub(super) fn clear_explorer_search(&mut self, w: &mut Window, cx: &mut Cx) -> bool {
        let Some(field) = self.explorer().and_then(|tree| tree.query.clone()) else {
            return false;
        };
        if !field.focus_handle(cx).is_focused(w)
            || field.read(cx).is_composing()
            || field.read(cx).value().is_empty()
        {
            return false;
        }
        self.reset_explorer_query(w, cx);
        true
    }
    fn reset_explorer_query(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(field) = self.explorer().and_then(|t| t.query.clone()) else {
            return;
        };
        // Programmatic set_value does not emit InputEvent::Change.
        field.update(cx, |s, cx| {
            s.set_value("", w, cx);
            s.focus(w, cx)
        });
        self.search_files(w, cx)
    }
    fn select_entry(&mut self, i: usize, w: &mut Window, cx: &mut Cx) {
        let Some(tree) = self.explorer_mut() else {
            return;
        };
        let Some((_, item)) = tree.rows.get(i) else {
            return;
        };
        let path = item.s("path").to_string();
        let line = item["hit"].n("line");
        if !item.yes("directory") {
            self.load_document(&path, line.max(0) as usize, None, w, cx);
            return;
        }
        if tree.searching {
            tree.expanded.insert(path.clone());
            let mut parent = path.as_str();
            while let Some((part, _)) = parent.rsplit_once('/') {
                tree.expanded.insert(part.into());
                parent = part;
            }
            self.reset_explorer_query(w, cx);
            self.refresh_explorer(w, cx);
            return;
        } else if tree.expanded.remove(&path) {
            tree.flatten();
            cx.notify();
            return;
        } else {
            tree.expanded.insert(path.clone());
        }
        if tree.folders.contains_key(&path) {
            tree.flatten();
            cx.notify()
        } else {
            self.refresh_explorer(w, cx)
        }
    }
    fn entry_row(
        &self,
        index: usize,
        group: &std::rc::Rc<Vec<(String, bool)>>,
        cx: &Cx,
    ) -> AnyElement {
        let c = self.colors;
        let tree = self.explorer().unwrap();
        let (depth, item) = &tree.rows[index];
        let path = item.s("path");
        if let Some(n) = &tree.naming
            && (item.yes("naming") || n.action == "rename" && n.original == path)
        {
            return row()
                .h(px(24.))
                .w_full()
                .pl(px(10.
                    + *depth as f32 * 14.
                    + if n.folder { 0. } else { 18. }))
                .gap(px(4.))
                .on_key_down(cx.listener(|a, e: &KeyDownEvent, _, cx| {
                    if e.keystroke.key == "escape" {
                        a.cancel_name(cx);
                        cx.stop_propagation()
                    }
                }))
                .child(icon(
                    if n.folder { "folder" } else { "file-text" },
                    15.,
                    c.text,
                ))
                .child(
                    Input::new(&n.field)
                        .aria_label(tr("fileName"))
                        .readonly(tree.pending)
                        .flex_1()
                        .min_w_0()
                        .h(px(23.))
                        .py_0()
                        .text_size(ty::BODY.size()),
                )
                // reveal_row already positioned this virtual row. The input's
                // extra 8px margin can otherwise ask List to prepaint the first
                // row twice, registering the same accessibility node twice.
                .child(
                    canvas(
                        |_, w, _| {
                            w.take_autoscroll();
                        },
                        |_, _, _, _| {},
                    )
                    .absolute(),
                )
                .child(
                    tool("confirm-name", "check", c, cx, Self::commit_name)
                        .tool_label(tr(n.action))
                        .size(px(22.)),
                )
                .child(
                    tool("cancel-name", "x", c, cx, |a, _, cx| a.cancel_name(cx))
                        .tool_label(tr("cancelEdit"))
                        .size(px(22.)),
                )
                .into_any_element();
        }
        let name = path.rsplit('/').next().unwrap_or(path);
        let abs = tree.absolute(path);
        let dir = item.yes("directory");
        let open = tree.expanded.contains(path);
        let hit = &item["hit"];
        let selected = tree.picked.iter().any(|p| p == path)
            || tree.picked.is_empty()
                && (matches!(self.desk().selected(),Some(Tab::File(doc)) if doc.read(cx).path==path)
                    || self.current_browser().and_then(|b| b.path()) == Some(path));
        let title = if !hit.is_null() {
            format!("{path}:{}", hit.n("line"))
        } else {
            name.to_owned()
        };
        let tone = match tree.statuses.get(path) {
            Some('A') => c.done,
            Some('M') => c.attention,
            _ => c.text,
        };
        let mut text = col().flex_1().child(label(title.clone(), ty::FIELD, tone));
        if !hit.is_null() {
            let (start, matched) = (hit.s("before"), hit.s("matched"));
            let snippet = StyledText::new(format!("{start}{matched}{}", hit.s("after")))
                .with_highlights([(
                    start.len()..start.len() + matched.len(),
                    HighlightStyle {
                        background_color: Some(rgba(0xffc44073).into()),
                        ..Default::default()
                    },
                )]);
            text = text.child(
                div()
                    .truncate()
                    .typography(ty::META)
                    .text_color(c.sub)
                    .child(snippet),
            )
        } else if tree.searching {
            text = text.child(label(path.to_owned(), ty::META, c.sub))
        }
        let tip = abs;
        let drag = FileDrag {
            task: self.chat.as_ref().unwrap().id.clone(),
            colors: c,
            entries: if selected && !group.is_empty() {
                group.clone()
            } else {
                std::rc::Rc::new(vec![(path.into(), dir)])
            },
        };
        let target = if dir {
            path.to_string()
        } else {
            path.rsplit_once('/').map_or("", |(dir, _)| dir).to_string()
        };
        let import = target.clone();
        let cut = tree
            .clip
            .as_ref()
            .is_some_and(|(paths, cut)| *cut && paths.iter().any(|p| p == path));

        action(("entry", index), cx, move |a, w, cx| {
            if let Some(t) = a.explorer_mut()
                && index < t.rows.len()
                && !t.pick(index, w.modifiers())
            {
                a.select_entry(index, w, cx)
            }
        })
        .role(gpui::Role::Button)
        .aria_label(title)
        .aria_selected(selected)
        .when(cut, |v| v.opacity(0.5))
        .on_drag(drag, |d, _, _, cx| cx.new(|_| d.clone()))
        .on_key_down(cx.listener(move |a, e: &KeyDownEvent, w, cx| a.tree_key(index, e, w, cx)))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |a, _, _, cx| {
                if let Some(t) = a.explorer_mut()
                    && let Some((_, v)) = t.rows.get(index)
                    && !t.picked.iter().any(|p| p == v.s("path"))
                {
                    t.pick(index, Modifiers::default());
                    cx.notify()
                }
            }),
        )
        .when(self.writable_tree(), |v| {
            v.drag_over::<FileDrag>(move |style, _, _, _| style.bg(c.selected))
                .on_drop(cx.listener(move |a, d: &FileDrag, w, cx| {
                    a.move_files(d, &target, w, cx);
                    cx.stop_propagation()
                }))
                .when(self.local_tree(), |v| {
                    v.drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(c.selected))
                        .on_drop(cx.listener(move |a, d: &ExternalPaths, w, cx| {
                            a.import_files(d, &import, w, cx);
                            cx.stop_propagation()
                        }))
                })
        })
        .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(tip.clone()).build(w, cx))
        .flex_none()
        .w_full()
        .gap(px(4.))
        .pl(px(10. + *depth as f32 * 14.))
        .rounded(px(6.))
        .pr(px(8.))
        .h(px(if tree.searching { 40. } else { 24. }))
        .font_weight(FontWeight::NORMAL)
        .when(selected, |v| v.bg(c.selected))
        .hover(move |v| v.bg(c.selected))
        .when(dir, |v| {
            v.child(icon(
                if open {
                    "chevron-down"
                } else {
                    "chevron-right"
                },
                13.,
                c.text,
            ))
        })
        .child(
            icon(
                if open {
                    "folder-open"
                } else if dir {
                    "folder"
                } else {
                    "file-text"
                },
                15.,
                tone,
            )
            .when(!tree.searching && !dir, |v| v.ml(px(18.))),
        )
        .child(text)
        .context_menu(self.tree_menu(path.into(), false, cx))
        .into_any_element()
    }
    pub(crate) fn explorer_view(&self, w: &mut Window, cx: &mut Cx) -> Div {
        let Some(tree) = self.explorer() else {
            return col();
        };
        let c = self.colors;
        let query = tree.query.as_ref().unwrap();
        let tools = self.desk();
        let width = tools.file_width(self.stage_width(w));
        let heading = first(tree.root.s("project"), tree.root.s("name")).to_owned();
        let tip = tree.absolute("");
        let title = row()
            .h(px(40.))
            .flex_none()
            .pl(px(12.))
            .pr(px(8.))
            .gap(px(2.))
            .border_b_1()
            .border_color(c.seam)
            .child(
                row()
                    .id("folder")
                    .min_w_0()
                    .flex_1()
                    .gap(px(6.))
                    .role(gpui::Role::Button)
                    .aria_label(heading.clone())
                    .drag_over::<FileDrag>(move |style, _, _, _| style.bg(c.selected))
                    .on_drop(cx.listener(|a, d: &FileDrag, w, cx| a.move_files(d, "", w, cx)))
                    .on_drop(
                        cx.listener(|a, d: &ExternalPaths, w, cx| a.import_files(d, "", w, cx)),
                    )
                    .tooltip(move |w, cx| {
                        gpui_component::tooltip::Tooltip::new(tip.clone()).build(w, cx)
                    })
                    .child(icon("folder-open", 15., c.text))
                    .child(label(heading, ty::FIELD_BOLD, c.text).flex_1())
                    .context_menu(self.tree_menu(String::new(), false, cx)),
            )
            .child(
                tool(
                    "collapse-all",
                    if tree.pending {
                        "loader-circle"
                    } else {
                        "list-collapse"
                    },
                    c,
                    cx,
                    |a, w, cx| {
                        let Some(t) = a.explorer_mut().filter(|t| !t.pending) else {
                            return;
                        };
                        t.expanded.clear();
                        t.scope.clear();
                        t.picked.clear();
                        t.naming = None;
                        a.reset_explorer_query(w, cx)
                    },
                )
                .tool_label(tr("collapseAll"))
                .size(px(25.)),
            )
            .child(
                Button::new("file-options")
                    .ghost()
                    .icon(gpui_component::Icon::default().path("icons/ellipsis.svg"))
                    .tooltip(tr("fileOptions"))
                    .accessibility_label(tr("fileOptions"))
                    .size(px(25.))
                    .dropdown_menu_with_anchor(
                        Anchor::TopRight,
                        self.tree_menu(tree.picked.first().cloned().unwrap_or_default(), true, cx),
                    ),
            )
            .child(
                tool("hide", "chevrons-right", c, cx, |a, w, cx| {
                    a.set_explorer(false, w, cx)
                })
                .tool_label(tr("hideExplorer"))
                .size(px(26.)),
            );
        let controls = row()
            .h(px(38.))
            .px(px(8.))
            .gap(px(4.))
            .flex_none()
            .border_b_1()
            .border_color(c.seam)
            .child(
                files_field(query, 15., "searchWorkspace", c, w, cx)
                    .flex_1()
                    .h(px(29.))
                    .pl(px(12.))
                    .pr(px(6.))
                    .gap(px(6.))
                    .when(!query.read(cx).value().is_empty(), |v| {
                        v.child(
                            tool("clear", "circle-x", c, cx, Self::reset_explorer_query)
                                .tool_label(tr("clearSearch"))
                                .w(px(24.))
                                .h(px(26.)),
                        )
                    }),
            )
            .child(
                tool("by-name", "file-search", c, cx, |a, w, cx| {
                    let tree = a.explorer_mut().unwrap();
                    tree.by_name = !tree.by_name;
                    tree.query.as_ref().unwrap().update(cx, |s, cx| {
                        s.set_placeholder(
                            tr(if tree.by_name {
                                "searchNamesOrPaths"
                            } else {
                                "searchFileContents"
                            }),
                            w,
                            cx,
                        );
                        s.focus(w, cx)
                    });
                    a.search_files(w, cx)
                })
                .tool_label(tr("searchByName"))
                .size(px(26.))
                .when(tree.by_name, |v| v.bg(c.selected)),
            )
            .child(
                tool(
                    "refresh",
                    if tree.busy {
                        "loader-circle"
                    } else {
                        "refresh-cw"
                    },
                    c,
                    cx,
                    Self::refresh_files,
                )
                .tool_label(tr("refreshFiles"))
                .size(px(26.)),
            );
        let mut tree_view = col().flex_1().child(title).child(controls);
        if !tree.scope.is_empty() {
            tree_view = tree_view.child(
                row()
                    .px(px(8.))
                    .gap(px(4.))
                    .child(icon("folder", 14., c.sub))
                    .child(label(tree.scope.clone(), ty::CONTROL, c.sub).flex_1())
                    .child(
                        tool("clear-scope", "x", c, cx, |a, w, cx| {
                            a.explorer_mut().unwrap().scope.clear();
                            a.search_files(w, cx)
                        })
                        .tool_label(tr("clearSearch"))
                        .size(px(24.)),
                    ),
            )
        }
        if !tree.notice.is_empty() {
            tree_view = tree_view.child(
                row()
                    .px(px(8.))
                    .gap(px(6.))
                    .child(label(tree.notice.clone(), ty::CONTROL, c.sub).flex_1())
                    .child(
                        action("undo-trash", cx, |a, w, cx| {
                            a.tree_action("undoMove", "", w, cx)
                        })
                        .child(label(tr("undoMove"), ty::CONTROL, c.info))
                        .h(px(28.)),
                    ),
            )
        }
        if !tree.action_error.is_empty() {
            tree_view = tree_view.child(
                label(tree.action_error.clone(), ty::CONTROL, c.red)
                    .p(px(8.))
                    .id("edit-error")
                    .role(gpui::Role::Alert),
            )
        }
        if !tree.error.is_empty() {
            tree_view = tree_view.child(
                label(tree.error.clone(), ty::CONTROL, c.red)
                    .p(px(8.))
                    .id("files-error")
                    .role(gpui::Role::Alert),
            )
        }
        if !tree.rows.is_empty() {
            // Results are 40px, folders 24px. Only the final limit message
            // has its own height. Preserve the viewport as more hits arrive.
            let n = tree.rows.len() + usize::from(tree.limited);
            let height = px(if tree.searching { 40. } else { 24. });
            let scroll = tree.scroll.get_or_init(|| {
                ListState::new(n, ListAlignment::Top, px(0.)).with_uniform_item_height(height)
            });
            let old = scroll.item_count();
            if old != n {
                scroll.splice(old.min(n)..old, n.saturating_sub(old));
                scroll.clone().with_uniform_item_height(height);
            }
            // Share the selection across visible drag sources, even on Select All.
            let group = std::rc::Rc::new(if tree.picked.len() > 1 {
                let dirs: HashSet<_> = tree
                    .rows
                    .iter()
                    .filter(|(_, v)| v.yes("directory"))
                    .map(|(_, v)| v.s("path"))
                    .collect();
                tree.picked
                    .iter()
                    .map(|p| (p.clone(), dirs.contains(p.as_str())))
                    .collect()
            } else {
                Vec::new()
            });
            let feed = list(
                scroll.clone(),
                cx.processor(move |a, i: usize, _, cx| {
                    if i < a.explorer().map_or(0, |t| t.rows.len()) {
                        a.entry_row(i, &group, cx)
                    } else {
                        label(tr("showingTheFirst200Results"), ty::CAPTION, a.colors.sub)
                            .id("file-search-limit")
                            .role(gpui::Role::Status)
                            .p(px(8.))
                            .into_any_element()
                    }
                    .into_any_element()
                }),
            )
            .p(px(4.))
            .flex_1()
            .w_full();
            tree_view = tree_view.child(
                col()
                    .flex_1()
                    .relative()
                    .overflow_hidden()
                    .id("tree-rows")
                    .track_focus(tree.keyboard.as_ref().unwrap())
                    .on_key_down(cx.listener(|a, e: &KeyDownEvent, w, cx| {
                        if let Some(t) = a.explorer()
                            && t.keyboard.as_ref().unwrap().is_focused(w)
                        {
                            a.tree_key(t.cursor, e, w, cx)
                        }
                    }))
                    .on_drop(cx.listener(|a, d: &FileDrag, w, cx| a.move_files(d, "", w, cx)))
                    .on_drop(
                        cx.listener(|a, d: &ExternalPaths, w, cx| a.import_files(d, "", w, cx)),
                    )
                    .child(list_height_hint(scroll, height))
                    .child(feed)
                    .vertical_scrollbar(scroll),
            )
        } else if tree.error.is_empty() {
            tree_view = tree_view.child(
                label(
                    tr(if tree.busy {
                        "loading"
                    } else if tree.searching {
                        "noMatches"
                    } else {
                        "emptyFolder"
                    }),
                    ty::CONTROL,
                    c.sub,
                )
                .p(px(12.))
                .flex_1()
                .id("empty-files")
                .on_drop(cx.listener(|a, d: &ExternalPaths, w, cx| a.import_files(d, "", w, cx)))
                .context_menu(self.tree_menu(String::new(), false, cx)),
            )
        }
        let changes = &tree.changes.data;
        let scoped = changes["uncommitted"].is_array();
        let changed = tree.changes.uncommitted && scoped;
        let mut diff = col()
            .h(relative(1. - tools.files_share.unwrap_or(2. / 3.)))
            .border_t_1()
            .border_color(c.seam)
            .flex_none();
        let count = changes["entries"].items().len();
        if scoped {
            let mut select = row()
                .mx(px(7.))
                .my(px(4.))
                .h(px(28.))
                .p(px(2.))
                .gap(px(2.))
                .rounded(px(8.))
                .bg(c.selected);
            for (i, (name, n)) in [
                ("allChanges", count),
                ("gitDirty", changes["uncommitted"].items().len()),
            ]
            .into_iter()
            .enumerate()
            {
                let selected = changed == (i == 1);
                let short = width - 15. < 240. && !self.prefs.locale.starts_with("zh") && i == 0;
                let title = tr(if i == 0 { name } else { "uncommittedFiles" });
                select = select.child(
                    action(("scope", i), cx, move |a, w, cx| {
                        let t = &mut a.explorer_mut().unwrap().changes;
                        t.uncommitted = i == 1;
                        t.rebuild();
                        a.sync_change_scope(w, cx)
                    })
                    .aria_label(format!("{title} {n}"))
                    .aria_selected(selected)
                    .h_full()
                    .min_w_0()
                    .flex_1()
                    .justify_center()
                    .px(px(4.))
                    .gap(px(4.))
                    .rounded(px(6.))
                    .typography(ty::CAPTION)
                    .text_color(if selected { c.text } else { c.sub })
                    .when(selected, |v| {
                        v.bg(if c.dark {
                            c.card.blend(c.text.opacity(0.2))
                        } else {
                            c.card
                        })
                        .shadow_sm()
                    })
                    .hover(move |v| v.text_color(c.text))
                    .child(
                        div()
                            .truncate()
                            .min_w_0()
                            .font_weight(ty::ACTION_WEIGHT)
                            .child(tr(if short { "all" } else { name })),
                    )
                    .child(label(n.to_string(), ty::CAPTION, c.sub).flex_none()),
                );
            }
            diff = diff.child(select).child(separator(c).bg(c.seam));
        } else {
            diff = diff.child(
                label(
                    format!("{} {count}", tr("changedFiles")),
                    ty::CONTROL_ACTION,
                    c.sub,
                )
                .p(px(9.)),
            )
        }
        diff = diff.child(self.file_changes(false, cx));
        let show_device = !tree.root.s("device").is_empty() && !self.topic_rail_shows_device();
        let has_branch = !tree.root.s("branch").is_empty();
        let footer = extensions::sidebar_footer(c)
            .when(show_device, |v| {
                v.child(
                    extensions::metric_label("server", tree.root.s("device").to_owned(), c.sub)
                        .max_w(relative(0.45)),
                )
            })
            .when(has_branch, |v| {
                v.child(
                    action("open-git-graph", cx, Self::open_graph)
                        .tool_label("Git Graph")
                        .group("graph-trigger")
                        .flex_1()
                        .h_full()
                        .gap(px(4.))
                        .child(
                            extensions::metric_label(
                                "git-branch",
                                tree.root.s("branch").to_owned(),
                                c.sub,
                            )
                            .flex_1(),
                        )
                        .child(
                            div()
                                .flex_none()
                                .opacity(0.55)
                                .group_hover("graph-trigger", |v| v.opacity(1.))
                                .child(icon("chevron-right", 12., c.sub)),
                        ),
                )
            });
        col()
            .flex_none()
            .w(px((width - 1.).max(1.)))
            .h_full()
            .child(
                col().flex_1().min_h_0().child(tree_view).child(
                    diff.relative().child(
                        self.splitter(Resize::Changes, w, cx)
                            .absolute()
                            .left_0()
                            .top(px(-1.)),
                    ),
                ),
            )
            .when(show_device || has_branch, |v| v.child(footer))
    }
}
