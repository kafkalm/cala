//! A quote stays unchanged when its source is edited. The editor tracks the
//! position independently, including while a removed annotation can be restored.
use super::*;
use gpui_component::input::{RangeDecoration, RangeDecorationCollection, RangeDecorationStyle};
use std::ops::Range;

#[derive(Clone)]
pub(super) struct Passage {
    text: String,
    mode: Mode,
    range: Option<Range<usize>>,
}
pub(super) struct Note {
    passage: Passage,
    feedback: String,
    removed: bool,
    marker: Option<RangeDecorationCollection>,
}
pub(super) struct Editor {
    index: Option<usize>,
    passage: Passage,
    field: Entity<TextareaState>,
}
#[derive(Default)]
pub(super) struct Review {
    pub notes: Vec<Note>,
    pub selected: Option<Passage>,
    pub editor: Option<Editor>,
}

fn mark(range: Range<usize>, removed: bool) -> RangeDecoration {
    RangeDecoration::new(range)
        .with_style(RangeDecorationStyle::Fill)
        .with_color(if removed {
            transparent_black()
        } else {
            rgba(0xf9ba485d).into()
        })
}
impl Review {
    pub(super) fn source_ranges(&self, cx: &App) -> Vec<Range<usize>> {
        self.notes
            .iter()
            .filter(|n| !n.removed)
            .filter_map(|n| n.marker.as_ref())
            .flat_map(|m| m.get_ranges(cx))
            .collect()
    }
    pub(super) fn count(&self) -> usize {
        self.notes.iter().filter(|n| !n.removed).count()
    }
    pub(super) fn patch_ranges<'a>(
        &'a self,
        text: &'a str,
    ) -> impl Iterator<Item = Range<usize>> + 'a {
        self.notes
            .iter()
            .filter_map(move |note| note.patch_range(text))
    }
    pub(super) fn preview_ranges<'a>(
        &'a self,
        text: &'a gpui_base::RenderedText,
    ) -> impl Iterator<Item = Range<usize>> + 'a {
        self.notes.iter().filter_map(|note| {
            let p = &note.passage;
            if note.removed || p.mode != Mode::Preview {
                return None;
            }
            let r = text.range_for_source(p.range.clone()?)?;
            (text.as_str().get(r.clone())? == p.text).then_some(r)
        })
    }
}
impl Note {
    fn patch_range(&self, text: &str) -> Option<Range<usize>> {
        if self.removed || self.passage.mode != Mode::Diff {
            return None;
        }
        let r = self.passage.range.clone()?;
        (text.get(r.clone())? == self.passage.text).then_some(r)
    }
}
impl Document {
    pub(super) fn select_passage(
        &mut self,
        at: Option<Point<Pixels>>,
        w: &mut Window,
        cx: &mut DocCx,
    ) -> Point<Pixels> {
        let mut pos = at.unwrap_or(w.mouse_position());
        let (text, range) = if self.mode == Mode::Diff {
            let view = &mut self.patch_view;
            if let Some(p) = at {
                if let Some(i) = view.offset_at(p)
                    && !(view.selected().start..=view.selected().end).contains(&i)
                {
                    view.select(i..i)
                }
            } else {
                pos = view.menu_position()
            }
            let r = view.selected();
            (self.patch.text[r.clone()].to_owned(), Some(r))
        } else if let Some(field) = self.active_field() {
            let state = field.read(cx);
            let mut r = state.selected_range();
            if let Some(p) = at {
                let i = if self.mode == Mode::Source {
                    self.source.at(p).unwrap_or_default()
                } else {
                    state.index_for_mouse_position(p).0
                };
                if i < r.start || i > r.end {
                    r = i..i;
                    field.update(cx, |s, cx| s.set_selected_range(r.clone(), cx))
                }
            } else if self.mode == Mode::Source {
                pos = self.source.position(r.end).unwrap_or(pos);
            } else if let Some(b) = state.range_to_bounds(&r) {
                pos = b.bottom_left()
            }
            (field.read(cx).selected_text().to_string(), Some(r))
        } else if let Some(model) = &self.find.preview {
            let state = model.read(cx);
            if at.is_none() {
                pos = state.bounds().origin
            }
            (
                state.selected_text().trim_end_matches('\n').to_owned(),
                state.selected_source_range(),
            )
        } else {
            (String::new(), None)
        };
        self.review.selected = Some(Passage {
            text,
            mode: self.mode,
            range,
        });
        cx.notify();
        pos
    }
    pub(super) fn open_file_menu(
        &mut self,
        at: Option<Point<Pixels>>,
        w: &mut Window,
        cx: &mut DocCx,
    ) {
        let pos = self.select_passage(at, w, cx);
        let _ = self.parent.update(cx, |a, cx| {
            a.popup.anchor = pos;
            a.panel = Some(Panel::FileMenu);
            cx.notify()
        });
    }
    fn note_index(&self, p: Point<Pixels>, cx: &App) -> Option<usize> {
        if self.mode == Mode::Edit {
            return None;
        }
        if self.mode == Mode::Diff {
            if !self.patch_view.selected().is_empty() {
                return None;
            }
            let at = self.patch_view.offset_at(p)?;
            return self.review.notes.iter().position(|n| {
                n.patch_range(&self.patch.text)
                    .is_some_and(|r| r.contains(&at))
            });
        }
        if let Some(field) = self.active_field() {
            let s = field.read(cx);
            if !s.selected_range().is_empty() {
                return None;
            }
            let offset = if self.mode == Mode::Source {
                self.source.at(p)?
            } else {
                s.index_for_mouse_position(p).0
            };
            self.review.notes.iter().position(|note| {
                !note.removed
                    && note
                        .marker
                        .as_ref()
                        .is_some_and(|m| m.get_ranges(cx).iter().any(|r| r.contains(&offset)))
            })
        } else {
            let state = self.find.preview.as_ref()?.read(cx);
            if !state.selected_text().is_empty() {
                return None;
            }
            let offset = state.source_offset_for_point(p)?.offset();
            let text = state.rendered_text();
            self.review.notes.iter().position(|n| {
                let pass = &n.passage;
                !n.removed
                    && pass.mode == Mode::Preview
                    && pass.range.as_ref().is_some_and(|r| {
                        r.contains(&offset)
                            && text
                                .range_for_source(r.clone())
                                .and_then(|r| text.as_str().get(r))
                                == Some(pass.text.as_str())
                    })
            })
        }
    }
    pub(super) fn note_at(&mut self, p: Point<Pixels>, w: &mut Window, cx: &mut DocCx) {
        if self.review.notes.is_empty() {
            return;
        }
        if let Some(i) = self.note_index(p, cx) {
            self.edit_note(Some(i), w, cx);
            let _ = self.parent.update(cx, |a, cx| {
                a.panel = Some(Panel::FileReview);
                cx.notify()
            });
        }
    }
    fn edit_note(&mut self, index: Option<usize>, w: &mut Window, cx: &mut DocCx) {
        let (passage, feedback) = if let Some(i) = index {
            let n = &self.review.notes[i];
            (n.passage.clone(), n.feedback.clone())
        } else {
            let Some(p) = self.review.selected.take() else {
                return;
            };
            if self.mode == Mode::Diff {
                self.patch_view.select(0..0)
            } else if let Some(field) = self.active_field() {
                field.update(cx, |s, cx| s.unselect(w, cx))
            } else if let Some(view) = &self.find.preview {
                view.update(cx, |s, cx| s.clear_selection(cx))
            }
            (p, String::new())
        };
        let input = cx.new(|cx| {
            TextareaState::new(w, cx)
                .placeholder(tr("whatShouldChange"))
                .default_value(feedback)
                .auto_grow(3, 10)
        });
        let parent = self.parent.clone();
        cx.observe(&input, move |_, _, cx| {
            let _ = parent.update(cx, |_, cx| cx.notify());
        })
        .detach();
        input.update(cx, |s, cx| s.focus(w, cx));
        self.review.editor = Some(Editor {
            index,
            passage,
            field: input,
        });
        cx.notify()
    }
    fn save_note(&mut self, w: &mut Window, cx: &mut DocCx) {
        let Some(editor) = self.review.editor.take() else {
            return;
        };
        let feedback = editor.field.read(cx).value().trim().to_owned();
        if let Some(i) = editor.index {
            self.review.notes[i].feedback = feedback
        } else {
            let passage = editor.passage;
            let marker = self
                .active_field()
                .zip(passage.range.as_ref())
                .map(|(field, r)| {
                    field.update(cx, |s, cx| {
                        s.create_range_decorations_collection(vec![mark(r.clone(), false)], cx)
                    })
                });
            self.review.notes.push(Note {
                passage,
                feedback,
                removed: false,
                marker,
            })
        }
        self.highlight(cx);
        self.focus(w, cx);
        cx.notify()
    }
    fn toggle_note(&mut self, i: usize, cx: &mut DocCx) {
        let note = &mut self.review.notes[i];
        note.removed = !note.removed;
        if let Some(m) = &note.marker
            && let Some(r) = m.get_ranges(cx).pop()
        {
            m.set(vec![mark(r, note.removed)], cx)
        }
        self.highlight(cx);
        cx.notify()
    }
    fn take_notes(&mut self, cx: &mut DocCx) -> String {
        let mut text = format!(
            "{}{}{}",
            tr("fileReviewInstruction"),
            tr("noteSeparator"),
            self.path
        );
        let mut index = 0;
        for n in std::mem::take(&mut self.review).notes {
            let r = n.marker.and_then(|m| {
                let r = m.get_ranges(cx).pop();
                m.dispose(cx);
                r
            });
            if n.removed {
                continue;
            }
            index += 1;
            let line = if matches!(n.passage.mode, Mode::Source | Mode::Edit)
                && let Some(r) = r.filter(|r| !r.is_empty())
                && let Some(e) = &self.editor
            {
                format!(
                    " · L{}",
                    e.read(cx).value()[..r.start].matches('\n').count() + 1
                )
            } else {
                String::new()
            };
            let quote = n
                .passage
                .text
                .replace("\r\n", "\n")
                .split('\n')
                .map(|s| format!("> {s}"))
                .collect::<Vec<_>>()
                .join("\n");
            text.push_str(&format!(
                "\n\n{index}. {}{line}\n{quote}\n\n{}{}",
                tr("selectedText"),
                tr("requestedChange"),
                n.feedback
            ));
        }
        self.highlight(cx);
        cx.notify();
        text
    }
}

impl Cala {
    fn reviewed_file(&self) -> Option<Entity<Document>> {
        if let Some(Tab::File(doc)) = self.desk().selected() {
            Some(doc.clone())
        } else {
            None
        }
    }
    pub(crate) fn close_review(&mut self, w: &mut Window, cx: &mut Cx) {
        self.panel = None;
        if let Some(document) = self.reviewed_file() {
            document.update(cx, |d, cx| {
                d.review.editor = None;
                d.review.selected = None;
                d.focus(w, cx);
                cx.notify()
            })
        }
        cx.notify()
    }
    fn review_command(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let Some(file) = self.reviewed_file() else {
            return;
        };
        self.panel = None;
        file.update(cx, |d, cx| {
            if id == "addNote" {
                self.panel = Some(Panel::FileReview);
                d.edit_note(None, w, cx);
                return;
            }
            let Some(p) = d.review.selected.take() else {
                return;
            };
            d.focus(w, cx);
            if matches!(id, "copy" | "cut") {
                copy_string(p.text, cx)
            }
            match id {
                "find" => d.begin_find(w, cx),
                "copyFullPath" => d.copy_path(w, cx),
                "selectAll" => {
                    if d.mode == Mode::Diff {
                        d.patch_view.select(0..d.patch.text.len())
                    } else if let Some(field) = d.active_field() {
                        field.update(cx, |s, cx| s.select_all(w, cx))
                    } else if let Some(view) = &d.find.preview {
                        view.update(cx, |s, cx| s.select_all(cx))
                    }
                }
                "paste" | "cut" if d.mode == Mode::Edit => {
                    let content = if id == "cut" {
                        Some(String::new())
                    } else {
                        cx.read_from_clipboard().and_then(|c| c.text())
                    };
                    if let (Some(text), Some(field), Some(range)) = (content, &d.editor, p.range) {
                        field.update(cx, |s, cx| {
                            s.focus(w, cx);
                            s.set_selected_range(range, cx);
                            s.replace(text, w, cx)
                        });
                        d.changed(w, cx)
                    }
                }
                _ => (),
            }
            cx.notify()
        });
        cx.notify()
    }
    pub(crate) fn file_menu(&self, w: &Window, cx: &Cx) -> Option<Stateful<Div>> {
        let doc = self.reviewed_file()?;
        let file = doc.read(cx);
        let p = file.review.selected.as_ref()?;
        let c = self.colors;
        let mut list = popup("file-menu", 208., c)
            .rounded(px(10.))
            .p(px(4.))
            .gap(px(0.));
        let mut height = 10.;
        let modifier = if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl+"
        };
        for (id, symbol, shortcut) in [
            ("addNote", "message-square-plus", ""),
            ("cut", "scissors", "X"),
            ("copy", "copy", "C"),
            ("paste", "clipboard", "V"),
            ("selectAll", "square-dashed", "A"),
            ("find", "search", "F"),
            ("copyFullPath", "link", ""),
        ] {
            if id == "addNote" && (p.text.trim().is_empty() || self.chat.is_none())
                || matches!(id, "cut" | "paste") && file.mode != Mode::Edit
            {
                continue;
            }
            let enabled = !matches!(id, "copy" | "cut") || !p.text.is_empty();
            if id == "find" {
                height += 9.;
                list = list.child(separator(c).my(px(4.)))
            }
            let key = if id == "find" {
                self.prefs.hint("find")
            } else {
                format!("{modifier}{shortcut}")
            };
            list = list.child(
                menu_item(id, symbol, tr(id), c, cx, move |a, w, cx| {
                    if enabled {
                        a.review_command(id, w, cx)
                    }
                })
                .h(px(32.))
                .when(!enabled, |v| {
                    v.tab_stop(false).opacity(0.45).cursor_default()
                })
                .when(!shortcut.is_empty(), |v| v.child(label(key, 12., c.sub))),
            );
            height += 32.;
            if id == "addNote" {
                list = list.child(separator(c).my(px(4.)));
                height += 9.
            }
        }
        let pos = self.popup.anchor;
        let v = w.viewport_size();
        let y = if pos.y + px(height + 22.) > v.height {
            (pos.y - px(height + 14.)).max(px(8.))
        } else {
            pos.y + px(14.)
        };
        Some(list.absolute().left(pos.x.min(v.width - px(216.))).top(y))
    }
    fn save_note(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(file) = self.reviewed_file() else {
            return;
        };
        if file
            .read(cx)
            .review
            .editor
            .as_ref()
            .is_none_or(|e| e.field.read(cx).value().trim().is_empty())
        {
            return;
        }
        self.panel = None;
        file.update(cx, |d, cx| d.save_note(w, cx));
        cx.notify()
    }
    fn attach_notes(&mut self, w: &mut Window, cx: &mut Cx) {
        let (Some(doc), Some(chat)) = (self.reviewed_file(), self.chat.as_ref()) else {
            return;
        };
        if doc.read(cx).review.count() == 0 {
            return;
        }
        let text = doc.update(cx, |d, cx| d.take_notes(cx));
        self.panel = None;
        chat.input.update(cx, |s, cx| {
            let mut body = s.value().to_string();
            if !body.is_empty() {
                body.push_str("\n\n")
            }
            body.push_str(&text);
            s.set_value(body, w, cx);
            s.focus(w, cx)
        });
        cx.notify()
    }
    pub(crate) fn file_review(&self, w: &Window, cx: &Cx) -> Option<Stateful<Div>> {
        let document = self.reviewed_file()?;
        let review = &document.read(cx).review;
        let c = self.colors;
        let title = match review.editor.as_ref() {
            Some(e) if e.index.is_some() => "editNote",
            Some(_) => "addNote",
            None => "reviewNotes",
        };
        let mut panel = dialog("file-review", 440., c)
            .rounded(px(16.))
            .max_h(relative(0.8))
            .overflow_y_scroll()
            .bg(c.card)
            .p(px(16.))
            .child(
                row()
                    .w_full()
                    .h(px(32.))
                    .flex_none()
                    .mb(px(10.))
                    .child(strong(tr(title), 13., c.text))
                    .child(spacer())
                    .child(
                        tool("close-review", "x", c, cx, Self::close_review)
                            .tool_label(tr("close"))
                            .w(px(36.)),
                    ),
            );
        let quote = |p: &Passage| {
            div()
                .border_l_2()
                .border_color(rgb(0xbd8426))
                .pl(px(10.))
                .w_full()
                .flex_none()
                .child(
                    div()
                        .text_size(px(13.))
                        .line_height(px(20.))
                        .text_color(c.sub)
                        .child(p.text.clone()),
                )
        };
        let commit =
            |id: &'static str, enabled: bool, handler: fn(&mut Cala, &mut Window, &mut Cx)| {
                row().mt(px(12.)).flex_none().justify_end().child(
                    action(id, cx, handler)
                        .aria_label(tr(id))
                        .h(px(32.))
                        .rounded(px(8.))
                        .child(label(tr(id), 13., c.card))
                        .px(px(9.))
                        .border_color(c.text)
                        .bg(c.text)
                        .hover(move |v| v.bg(c.text).opacity(0.86))
                        .when(!enabled, |v| {
                            v.tab_stop(false).opacity(0.5).cursor_default()
                        }),
                )
            };
        if let Some(e) = &review.editor {
            let enabled = !e.field.read(cx).value().trim().is_empty();
            panel = panel
                .child(quote(&e.passage))
                .child(
                    div()
                        .mt(px(10.))
                        .rounded(px(10.))
                        .bg(c.bg)
                        .min_h(px(76.))
                        .border_1()
                        .border_color(c.line)
                        .when(e.field.focus_handle(cx).is_focused(w), |v| {
                            v.shadow(vec![
                                BoxShadow {
                                    inset: false,
                                    color: c.info,
                                    offset: point(px(0.), px(0.)),
                                    blur_radius: px(0.),
                                    spread_radius: px(4.),
                                },
                                BoxShadow {
                                    inset: false,
                                    color: c.card,
                                    offset: point(px(0.), px(0.)),
                                    blur_radius: px(0.),
                                    spread_radius: px(2.),
                                },
                            ])
                        })
                        .textarea(&e.field, |area| {
                            area.aria_label(tr("requestedChangeLabel"))
                                .appearance(false)
                                .bordered(false)
                                .text_size(px(13.))
                                .line_height(px(20.))
                                .px(px(0.))
                                .py(px(0.))
                        }),
                )
                .child(commit("saveNote", enabled, Self::save_note));
        } else {
            for removed in [false, true] {
                for (i, note) in review
                    .notes
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| n.removed == removed)
                {
                    let file = document.clone();
                    let toggle = action(("remove-note", i), cx, move |_, _, cx| {
                        file.update(cx, |d, cx| d.toggle_note(i, cx))
                    })
                    .h(px(32.))
                    .px(px(10.))
                    .rounded(px(8.))
                    .hover(move |v| v.bg(c.selected))
                    .child(label(
                        tr(if removed { "undoRemoval" } else { "remove" }),
                        13.,
                        c.text,
                    ));
                    if removed {
                        panel = panel.child(
                            row()
                                .w_full()
                                .flex_none()
                                .child(
                                    label(note.passage.text.clone(), 13., c.sub)
                                        .max_w(relative(0.70))
                                        .text_ellipsis(),
                                )
                                .child(toggle),
                        );
                    } else {
                        let file = document.clone();
                        panel = panel.child(
                            col()
                                .w_full()
                                .flex_none()
                                .child(quote(&note.passage))
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .text_color(c.text)
                                        .line_height(px(20.))
                                        .my(px(6.))
                                        .child(note.feedback.clone()),
                                )
                                .child(
                                    row()
                                        .justify_end()
                                        .child(
                                            action(("edit-note", i), cx, move |_, w, cx| {
                                                file.update(cx, |d, cx| d.edit_note(Some(i), w, cx))
                                            })
                                            .h(px(32.))
                                            .px(px(10.))
                                            .rounded(px(8.))
                                            .hover(move |v| v.bg(c.selected))
                                            .child(label(tr("edit"), 13., c.text)),
                                        )
                                        .child(toggle),
                                ),
                        )
                    }
                }
            }
            panel = panel.child(commit(
                "addToMessage",
                review.count() > 0,
                Self::attach_notes,
            ))
        }
        Some(panel)
    }
}
