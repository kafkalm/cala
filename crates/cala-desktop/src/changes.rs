use super::*;
use gpui_component::label::Label;
use std::collections::BTreeMap;

#[derive(Default)]
struct Directory<'a> {
    dirs: BTreeMap<&'a str, Directory<'a>>,
    files: Vec<usize>,
}
struct Change {
    depth: usize,
    file: Option<usize>,
    path: String,
    text: String,
}
impl<'a> Directory<'a> {
    fn walk(
        &self,
        base: &str,
        depth: usize,
        files: &[Value],
        closed: &HashSet<String>,
        rows: &mut Vec<Change>,
    ) {
        for (&name, mut dir) in &self.dirs {
            let mut text = name.to_string();
            while dir.files.is_empty() && dir.dirs.len() == 1 {
                let (component, next) = dir.dirs.first_key_value().unwrap();
                text.push('/');
                text.push_str(component);
                dir = next;
            }
            let path = if base.is_empty() {
                text.clone()
            } else {
                format!("{base}/{text}")
            };
            rows.push(Change {
                depth,
                file: None,
                path: path.clone(),
                text,
            });
            if !closed.contains(&path) {
                dir.walk(&path, depth + 1, files, closed, rows)
            }
        }
        for &i in &self.files {
            let path = files[i].s("path");
            let text = path.rsplit('/').next().unwrap_or(path).to_string();
            rows.push(Change {
                depth,
                file: Some(i),
                text,
                path: path.into(),
            });
        }
    }
}
#[derive(Default)]
pub(super) struct Tree {
    pub data: Value,
    pub uncommitted: bool,
    closed: HashSet<String>,
    rows: Vec<Change>,
}
impl Tree {
    pub fn install(&mut self, page: Value) {
        self.data = page;
        if !self.data["uncommitted"].is_array() {
            self.uncommitted = false
        }
        self.rebuild()
    }
    fn entries(&self) -> &[Value] {
        entries(&self.data, self.uncommitted)
    }
    pub fn rebuild(&mut self) {
        self.rows.clear();
        let files = entries(&self.data, self.uncommitted);
        let mut paths = (0..files.len()).collect::<Vec<_>>();
        paths.sort_by(|&a, &b| files[a].s("path").cmp(files[b].s("path")));
        let mut root = Directory::default();
        for i in paths {
            let mut parent = &mut root;
            if let Some((path, _)) = files[i].s("path").rsplit_once('/') {
                for part in path.split('/') {
                    parent = parent.dirs.entry(part).or_default()
                }
            }
            parent.files.push(i);
        }
        root.walk("", 0, files, &self.closed, &mut self.rows)
    }
    fn toggle(&mut self, path: &str) {
        if !self.closed.remove(path) {
            self.closed.insert(path.to_owned());
        }
        self.rebuild()
    }
}
fn entries(page: &Value, uncommitted: bool) -> &[Value] {
    page[if uncommitted {
        "uncommitted"
    } else {
        "entries"
    }]
    .items()
}

#[derive(Default)]
pub(super) struct Changes {
    tree: Tree,
    route: String,
    selected: String,
    error: String,
    content: Option<Patch>,
    folded: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Kind {
    Meta,
    Added,
    Removed,
    Context,
}
#[derive(PartialEq)]
pub(super) struct Line {
    offset: usize,
    pub kind: Kind,
    pub old: u32,
    pub new: u32,
}
#[derive(Default)]
pub(crate) struct Patch {
    text: String,
    lines: Vec<Line>,
    added: usize,
    removed: usize,
    widest: usize,
}
fn hunk(line: &str) -> Option<(u32, u32)> {
    let mut parts = line.strip_prefix("@@ -")?.split_whitespace();
    let old = parts.next()?.split(',').next()?.parse().ok()?;
    let new = parts
        .next()?
        .strip_prefix('+')?
        .split(',')
        .next()?
        .parse()
        .ok()?;
    Some((old, new))
}
impl Line {
    pub(super) fn palette(&self, c: Colors) -> (Option<Hsla>, Hsla, Hsla) {
        let tone = |light, dark| Hsla::from(rgb(if c.dark { dark } else { light }));
        match self.kind {
            Kind::Meta => (None, c.sub, tone(0x606875, 0xafb5c0)),
            Kind::Context => (None, c.text, tone(0x606875, 0xafb5c0)),
            Kind::Added => (
                Some(tone(0xd7f7e3, 0x194637)),
                tone(0x202632, 0xf2f5f8),
                tone(0x126338, 0x91efb9),
            ),
            Kind::Removed => (
                Some(tone(0xffdfdf, 0x582d38)),
                tone(0x202632, 0xf2f5f8),
                tone(0xa02a3c, 0xffb3bd),
            ),
        }
    }
}
impl Patch {
    pub(crate) fn parse(text: String) -> Self {
        let mut patch = Self::default();
        let mut counters = None;
        let mut offset = 0;
        let mut longest = 0;
        for line in text.split_inclusive('\n') {
            let mut row = Line {
                offset,
                kind: Kind::Meta,
                old: 0,
                new: 0,
            };
            if let Some(anchor) = hunk(line) {
                counters = Some(anchor)
            } else if let Some((old, new)) = &mut counters
                && !line.starts_with('\\')
            {
                row.kind = match line.as_bytes().first() {
                    Some(b'+') => {
                        patch.added += 1;
                        Kind::Added
                    }
                    Some(b'-') => {
                        patch.removed += 1;
                        Kind::Removed
                    }
                    _ => Kind::Context,
                };
                if row.kind != Kind::Added {
                    row.old = *old;
                    *old += 1
                }
                if row.kind != Kind::Removed {
                    row.new = *new;
                    *new += 1
                }
            }
            if line.len() > longest {
                longest = line.len();
                patch.widest = patch.lines.len()
            }
            offset += line.len();
            patch.lines.push(row)
        }
        patch.text = text;
        patch
    }
    pub(super) fn into_editor(self) -> (String, Vec<Line>, usize, usize) {
        (self.text, self.lines, self.added, self.removed)
    }
    pub(crate) fn len(&self) -> usize {
        self.lines.len()
    }
    pub(crate) fn storage(&self) -> usize {
        self.text.capacity() + self.lines.capacity() * std::mem::size_of::<Line>()
    }
    pub(crate) fn widest(&self) -> usize {
        self.widest
    }
    pub(crate) fn width(&self) -> f32 {
        if self.lines.is_empty() {
            return 0.;
        }
        let line = &self.lines[self.widest];
        let end = self
            .lines
            .get(self.widest + 1)
            .map_or(self.text.len(), |l| l.offset);
        118. + self.text[line.offset..end]
            .chars()
            .map(|c| if c.is_ascii() { 7.85 } else { 13. })
            .sum::<f32>()
    }
    pub(crate) fn stats(&self) -> (usize, usize) {
        if self.lines.iter().any(|l| l.kind != Kind::Meta) {
            (self.added, self.removed)
        } else {
            self.text.lines().fold((0, 0), |(a, b), s| {
                (
                    a + usize::from(s.starts_with('+')),
                    b + usize::from(s.starts_with('-')),
                )
            })
        }
    }
    pub(crate) fn line(&self, i: usize, c: Colors) -> Div {
        let line = &self.lines[i];
        let value =
            &self.text[line.offset..self.lines.get(i + 1).map_or(self.text.len(), |l| l.offset)];
        let (bg, ink, num) = line.palette(c);
        let number = |n: u32| {
            label(
                if n == 0 { String::new() } else { n.to_string() },
                ty::BODY,
                num,
            )
            .w(px(47.))
            .pr(px(8.))
            .text_right()
            .flex_none()
        };
        row()
            .h(px(22.75))
            .min_w_full()
            .flex_none()
            .pr(px(12.))
            .font_family(MONO)
            .typography(ty::PATCH_LINE)
            .when_some(bg, |v, b| v.bg(b))
            .child(number(line.old))
            .child(number(line.new))
            .child(
                div()
                    .pl(px(8.))
                    .flex_none()
                    .whitespace_nowrap()
                    .text_color(ink)
                    .child(
                        Label::new(value.trim_end_matches(['\r', '\n']).to_owned())
                            .id(("patch-line", i))
                            .line_height(ty::PATCH_LINE.leading())
                            .font_weight(FontWeight::NORMAL)
                            .text_color(ink)
                            .selectable(true),
                    ),
            )
    }
}
impl Cala {
    pub(super) fn changes_state(&self, state: &mut Value) {
        let p = &self.popup.changes;
        state["changes"] = json!(matches!(self.panel, Some(Panel::Changes(_))));
        state["changed_files"] = json!(p.tree.entries().len());
        state["change_rows"] = json!(p.tree.rows.len());
        state["patch_lines"] = json!(p.content.as_ref().map_or(0, |p| p.lines.len()));
        state["patch_folded"] = json!(p.folded);
    }
    pub(super) fn load_changes(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let kind = if self.board.task(id).is_null() {
            "topics"
        } else {
            "tasks"
        };
        let route = resource(kind, id, "changes");
        self.popup.changes = Changes {
            route: route.clone(),
            ..Default::default()
        };
        self.latest_job(
            "changes",
            w,
            cx,
            move |api| api.get(&route),
            move |a, r, _, cx| {
                if a.popup.changes.route.is_empty() {
                    return;
                }
                let view = &mut a.popup.changes;
                view.tree
                    .install(r.unwrap_or_else(|e| json!({"error":e.to_string()})));
                cx.notify()
            },
        )
    }
    fn select_change(&mut self, path: &str, w: &mut Window, cx: &mut Cx) {
        let v = &mut self.popup.changes;
        if v.selected == path && v.error.is_empty() {
            return;
        }
        v.selected = path.into();
        v.folded = false;
        v.content = None;
        v.error.clear();
        let route = format!("{}?path={}", v.route, enc(path));
        let path = path.to_owned();
        self.latest_job(
            "patch",
            w,
            cx,
            move |core| {
                let mut page = core.get(&route)?;
                let text = match page["diff"].take() {
                    Value::String(text) => text,
                    _ => String::new(),
                };
                Ok(Patch::parse(text))
            },
            move |a, result, _, cx| {
                let p = &mut a.popup.changes;
                if p.selected != path {
                    return;
                }
                match result {
                    Ok(patch) => p.content = Some(patch),
                    Err(e) => p.error = e.to_string(),
                }
                cx.notify()
            },
        )
    }
    fn change_tree(&self, panel: bool) -> Option<&Tree> {
        if panel {
            Some(&self.popup.changes.tree)
        } else {
            Some(&self.explorer()?.changes)
        }
    }
    fn changed_file(&self, i: usize, panel: bool, cx: &Cx) -> Stateful<Div> {
        let tree = self.change_tree(panel).unwrap();
        let item = &tree.rows[i];
        let c = self.colors;
        let path = item.path.clone();
        let selected = if panel {
            self.popup.changes.selected == path
        } else {
            matches!(self.desk().selected(),Some(tools::Tab::File(doc)) if doc.read(cx).follows_scope(&path))
        };
        let directory = item.file.is_none();
        let scope = if tree.uncommitted {
            "uncommitted"
        } else {
            "all"
        };
        let line = action(("change", i), cx, move |a, w, cx| {
            if directory {
                if panel {
                    a.popup.changes.tree.toggle(&path)
                } else if let Some(e) = a.explorer_mut() {
                    e.changes.toggle(&path)
                }
            } else if panel {
                a.select_change(&path, w, cx)
            } else {
                a.load_document(&path, 0, Some(scope), w, cx)
            }
        })
        .h(px(if panel { 40. } else { 24. }))
        .w_full()
        .pl(px(4. + 13. * item.depth as f32))
        .pr(px(4.))
        .gap(px(5.))
        .rounded(px(6.))
        .when(selected, |v| v.bg(c.selected))
        .hover(move |v| v.bg(c.selected));
        let name = label(item.text.clone(), ty::CAPTION, c.text).flex_1();
        let Some(index) = item.file else {
            let closed = tree.closed.contains(&item.path);
            return line
                .child(icon(
                    if closed {
                        "chevron-right"
                    } else {
                        "chevron-down"
                    },
                    13.,
                    c.sub,
                ))
                .child(icon(
                    if closed { "folder" } else { "folder-open" },
                    13.,
                    c.sub,
                ))
                .child(name);
        };
        let file = &tree.entries()[index];
        let (glyph, color) = match file.s("status") {
            "A" => ("square-plus", c.done),
            "D" => ("square-minus", c.red),
            _ => ("square-dot", c.info),
        };
        line.child(icon(glyph, 13., color))
            .child(name)
            .when(file["added"].is_number(), |v| {
                v.child(label(
                    format!("+{}", file.n("added")),
                    ty::CAPTION_BOLD,
                    c.done,
                ))
                .child(label(
                    format!("−{}", file.n("removed")),
                    ty::CAPTION_BOLD,
                    c.red,
                ))
            })
            .when(file["added"].is_null(), |v| {
                v.child(label(
                    tr(if file.yes("oversized") {
                        "largeFile"
                    } else {
                        "binary"
                    }),
                    ty::META,
                    c.sub,
                ))
            })
    }
    pub(super) fn file_changes(&self, panel: bool, cx: &Cx) -> Div {
        let c = self.colors;
        let Some(tree) = self.change_tree(panel) else {
            return col();
        };
        let mut view = col().flex_1().min_h_0().p(px(4.));
        if tree.rows.is_empty() {
            let err = tree.data.s("error");
            let msg = if !err.is_empty() {
                err.to_owned()
            } else {
                tr(if tree.data.is_null() {
                    "loading"
                } else {
                    "noChanges"
                })
            };
            view = view.child(
                label(msg, ty::META, if err.is_empty() { c.sub } else { c.red })
                    .p(px(6.))
                    .whitespace_normal(),
            )
        } else {
            view = view.child(
                uniform_list(
                    if panel {
                        "topic-changes"
                    } else if tree.uncommitted {
                        "explorer-uncommitted"
                    } else {
                        "explorer-changes"
                    },
                    tree.rows.len(),
                    cx.processor(move |a, range: std::ops::Range<usize>, _, cx| {
                        range
                            .map(|i| a.changed_file(i, panel, cx))
                            .collect::<Vec<_>>()
                    }),
                )
                .flex_1()
                .w_full(),
            )
        }
        view
    }
    pub(super) fn changes_view(&self, id: &str, w: &Window, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let v = &self.popup.changes;
        let title = tr(if self.board.task(id).is_null() {
            "gitViewChanges"
        } else {
            "gitViewWorkspaceChanges"
        });
        let selected = !v.selected.is_empty();
        let height = (w.viewport_size().height * 0.80).min(px(640.));
        let entries = v.tree.entries().len();
        let mut body = dialog("changes", 740., c)
            .h(height)
            .border_color(c.seam)
            .child(
                row()
                    .h(px(62.))
                    .flex_none()
                    .px(px(16.))
                    .child(label(title, ty::SECTION, c.text).flex_1())
                    .child(
                        tool("close", "x", c, cx, Self::back)
                            .tool_label(tr("close"))
                            .size(px(30.)),
                    ),
            )
            .child(
                col()
                    .px(px(8.))
                    .py(px(4.))
                    .border_t_1()
                    .border_color(c.seam)
                    .when(selected, |x| {
                        x.flex_none()
                            .h(px(49. + 40. * v.tree.rows.len() as f32).min(height * 0.4))
                            .border_b_1()
                            .border_color(c.seam)
                    })
                    .when(!selected, |x| x.flex_1())
                    .child(
                        row()
                            .px(px(10.))
                            .h(px(31.))
                            .flex_none()
                            .gap(px(6.))
                            .border_b_1()
                            .border_color(c.seam)
                            .child(icon("file-diff", 14., c.text))
                            .child(label(tr("changedFiles"), ty::CONTROL_ACTION, c.text))
                            .child(spacer())
                            .when(v.tree.data["entries"].is_array(), |x| {
                                x.child(label(entries.to_string(), ty::FINE_PRINT, c.sub))
                            }),
                    )
                    .child(self.file_changes(true, cx)),
            );
        if !selected {
            return body;
        }
        let Some(p) = &v.content else {
            return body.child(
                label(
                    if v.error.is_empty() {
                        tr("loading")
                    } else {
                        v.error.clone()
                    },
                    ty::CONTROL,
                    c.sub,
                )
                .p(px(12.))
                .whitespace_normal(),
            );
        };
        body = body.child(
            action("fold-patch", cx, |a, _, _| {
                a.popup.changes.folded = !a.popup.changes.folded
            })
            .h(px(34.))
            .flex_none()
            .gap(px(8.))
            .px(px(12.))
            .child(icon(
                if v.folded {
                    "chevron-right"
                } else {
                    "chevron-down"
                },
                13.,
                c.sub,
            ))
            .child(icon("file-text", 14., c.sub))
            .child(label(v.selected.clone(), ty::CONTROL, c.text).flex_1())
            .when(!p.text.is_empty(), |x| {
                x.child(
                    label(format!("+{}", p.added), ty::CONTROL, c.done)
                        .w(px(31.))
                        .text_right(),
                )
                .child(
                    label(format!("−{}", p.removed), ty::CONTROL, rgb(0xc36f78).into())
                        .w(px(31.))
                        .text_right(),
                )
            }),
        );
        if v.folded {
            return body;
        }
        if p.lines.is_empty() {
            return body.child(label(tr("noPatchSuppliedByThisEvent"), ty::META, c.sub).p(px(12.)));
        }
        body.child(
            uniform_list(
                v.selected.clone(),
                p.lines.len(),
                cx.processor(|a, range: std::ops::Range<usize>, _, _| {
                    let patch = a.popup.changes.content.as_ref().unwrap();
                    range.map(|i| patch.line(i, a.colors)).collect::<Vec<_>>()
                }),
            )
            .with_width_from_item(Some(p.widest))
            .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
            .w_full()
            .flex_1(),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn sides_start_at_each_hunk_and_skip_markers() {
        let p = Patch::parse(
            "--- a/x\n+++ b/x\n@@ -2,2 +9,2 @@\n-旧\n+新\n\\ No newline\n x\n@@ -7 +15 @@\n+中文\n"
                .into(),
        );
        assert_eq!((p.added, p.removed), (2, 1));
        assert_eq!(
            p.lines.iter().map(|l| (l.old, l.new)).collect::<Vec<_>>(),
            [
                (0, 0),
                (0, 0),
                (0, 0),
                (2, 0),
                (0, 9),
                (0, 0),
                (3, 10),
                (0, 0),
                (0, 15)
            ]
        );
    }
    #[test]
    fn collapse_single_directory_chains_and_switch_scope() {
        let mut t = Tree::default();
        t.install(json!({"entries":[{"path":"lib/cala/b.rs"},{"path":"lib/cala/a.rs"},{"path":"lib/cala/docs/启动.md"},{"path":"LICENSE"}],"uncommitted":[{"path":"LICENSE"}]}));
        assert_eq!(
            t.rows.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(),
            ["lib/cala", "docs", "启动.md", "a.rs", "b.rs", "LICENSE"]
        );
        t.toggle("lib/cala");
        assert_eq!(t.rows.len(), 2);
        t.uncommitted = true;
        t.rebuild();
        assert_eq!(t.rows[0].text, "LICENSE")
    }
}
