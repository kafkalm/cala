//! Keep search in the active document independent of transcript navigation.
use super::*;
use gpui_base::input::{TextDecoration, TextDecorationCollection};
use gpui_component::text::{RangeHighlight, TextViewState};
use std::{
    cell::RefCell,
    ops::Range,
    rc::{Rc, Weak},
};

#[derive(Default)]
pub(super) struct Find {
    pub field: Option<Entity<InputState>>,
    pub open: bool,
    pub preview: Option<Entity<TextViewState>>,
    query: String,
    matches: Rc<Vec<Range<usize>>>,
    current: usize,
    rendered: Option<gpui_base::RenderedText>,
    boundaries: Option<Vec<(usize, Option<usize>)>>,
    center: Option<usize>,
    marks: Option<Marks>,
}
impl Find {
    // Reveal mounts the matching paragraph. Once text has been shaped,
    // align an offscreen hit with the viewport just as FileFind does.
    pub(super) fn center_hit(&mut self) -> Option<impl IntoElement + use<>> {
        let at = self.center.take()?;
        let view = self.preview.clone()?;
        Some(
            canvas(
                |_, _, _| (),
                move |area, _, _, cx| {
                    cx.defer(move |cx| {
                        view.update(cx, |s, cx| {
                            if let Some(b) = s.bounds_for_source_offset(
                                at,
                                gpui_base::text::CaretAffinity::Downstream,
                            ) {
                                s.list_state()
                                    .scroll_by(b.center().y - area.center().y - px(8.5));
                                cx.notify();
                            }
                        })
                    });
                },
            )
            .absolute()
            .inset_0(),
        )
    }
    // FileFind opens a new query at its first match, regardless of where
    // the editor last scrolled. Share one index between read and edit.
    fn search(&mut self, text: &str) {
        let hits = Rc::make_mut(&mut self.matches);
        hits.clear();
        if !self.query.is_empty()
            && let Ok(re) = regex::RegexBuilder::new(&regex::escape(&self.query))
                .case_insensitive(true)
                .build()
        {
            hits.extend(re.find_iter(text).map(|m| m.range()))
        }
        self.current = self.current.min(hits.len().saturating_sub(1));
    }
    pub(super) fn results(&self) -> Option<(Rc<Vec<Range<usize>>>, usize)> {
        self.open.then(|| (self.matches.clone(), self.current))
    }
    pub(super) fn patch_hits(&self) -> (&[Range<usize>], usize) {
        if self.open {
            (&self.matches, self.current)
        } else {
            (&[], 0)
        }
    }
}
#[derive(Default)]
struct Visible {
    matches: Weak<Vec<Range<usize>>>,
    indices: Range<usize>,
    current: usize,
}

struct Marks {
    field: EntityId,
    layer: TextDecorationCollection,
    last: Rc<RefCell<Visible>>,
}

impl Marks {
    // The editor hides its native search tint in inactive windows. Keep
    // Cala's colors as text decorations, including across soft wraps.
    // Allocate only for matches in the viewport, even on a single long line.
    fn follow(
        &self,
        editor: Entity<EditorState>,
        hits: Rc<Vec<Range<usize>>>,
        current: usize,
    ) -> impl IntoElement + use<> {
        let last = self.last.clone();
        let layer = self.layer.clone();
        canvas(
            |_, _, _| (),
            move |_, _, _, cx| {
                let s = editor.read(cx);
                let Some(bounds) = s.text_bounds() else {
                    return;
                };
                let start = s.index_for_mouse_position(bounds.origin).0;
                let end = s.index_for_mouse_position(bounds.bottom_right()).0;
                let indices = hits.partition_point(|r| r.end <= start)
                    ..hits.partition_point(|r| r.start < end.max(start));
                let mut cached = last.borrow_mut();
                if cached.indices == indices
                    && cached.current == current
                    && cached.matches.as_ptr() == Rc::as_ptr(&hits)
                {
                    return;
                }
                *cached = Visible {
                    matches: Rc::downgrade(&hits),
                    indices: indices.clone(),
                    current,
                };
                let marks = indices
                    .map(|i| {
                        let active = i == current;
                        TextDecoration::new(
                            hits[i].clone(),
                            HighlightStyle {
                                background_color: Some(if active {
                                    rgb(0xffb445).into()
                                } else {
                                    rgba(0xecae2e52).into()
                                }),
                                color: active.then(|| rgb(0x241703).into()),
                                ..Default::default()
                            },
                        )
                    })
                    .collect();
                cx.defer(move |cx| layer.set(marks, cx))
            },
        )
        .absolute()
        .inset_0()
    }
    fn clear(&self, cx: &mut App) {
        self.last.replace(Visible::default());
        self.layer.clear(cx)
    }
}
fn text_boundaries(source: &str, rendered: &str) -> Vec<(usize, Option<usize>)> {
    use markdown::mdast::Node;
    fn visit(
        node: &Node,
        source: &str,
        text: &str,
        start: &mut usize,
        out: &mut Vec<(usize, Option<usize>)>,
    ) {
        let part = match node {
            Node::Text(t) => &t.value,
            Node::InlineCode(t) => &t.value,
            Node::Code(t) => &t.value,
            _ => {
                for child in node.children().into_iter().flatten() {
                    visit(child, source, text, start, out)
                }
                return;
            }
        };
        if !part.is_empty()
            && let Some(at) = text[*start..].find(part)
        {
            *start += at;
            // A direct mapping is possible for literal text (including a
            // fenced code body). Escapes fall back to TextView's reveal.
            let offset = node.position().and_then(|p| {
                source[p.start.offset..p.end.offset]
                    .find(part)
                    .map(|i| p.start.offset + i)
            });
            out.push((*start, offset));
            *start += part.len();
            out.push((*start, None))
        }
    }
    let mut ends = Vec::new();
    if let Ok(root) = markdown::to_mdast(source, &markdown::ParseOptions::gfm()) {
        visit(&root, source, rendered, &mut 0, &mut ends)
    }
    ends
}

pub(super) fn preview_style(c: Colors, cx: &App) -> gpui_base::TextViewStyle {
    let theme = gpui_component::ActiveTheme::theme(cx);
    let mut table = StyleRefinement::default()
        .rounded(px(0.))
        .border_color(c.seam)
        .bg(c.surface);
    table.overflow.x = Some(Overflow::Scroll);
    gpui_base::TextViewStyle::from_theme(&gpui_base::Theme::global(cx))
        .with_link(theme.link)
        .with_link_hover(theme.link_hover)
        .with_code_background(c.panel)
        .with_code_block(conversation::code_style(12., 21.6, c))
        .with_table(table)
        .with_table_head(
            StyleRefinement::default()
                .bg(c.text.opacity(0.045))
                .font_weight(FontWeight::SEMIBOLD),
        )
        .with_table_cell(
            StyleRefinement::default()
                .px(px(10.))
                .py(px(8.))
                .text_size(px(12.))
                .line_height(px(18.)),
        )
        .with_table_row_hover(theme.table_hover)
        .with_paragraph_gap(rems(12. / 16.))
        .with_block_style("top-inset", StyleRefinement::default().pb_0())
        .with_heading(|level| {
            let (size, height) = match level {
                1 => (21., 29.4),
                2 => (16., 24.),
                _ => (14., 21.),
            };
            let style = StyleRefinement::default()
                .text_size(px(size))
                .line_height(px(height))
                .pb(px(if level == 1 { 11.5 } else { 8. }));
            // The preceding paragraph already has a 12px gap.
            let style = match level {
                1 => style.pt_0(),
                2 => style.pt(px(8.)),
                _ => style,
            };
            if cfg!(target_os = "macos")
                && matches!(&*gpui_component::locale(), "zh-CN" | "zh-TW" | "ja" | "ko")
            {
                style
                    .font_family(cjk_family())
                    .font_weight(FontWeight(550.))
            } else {
                style
            }
        })
}
impl Document {
    pub(super) fn find_position(&self) -> (usize, usize) {
        if !self.find.open || self.find.query.is_empty() {
            return (0, 0);
        }
        let n = self.find.matches.len();
        ((self.find.current + 1).min(n), n)
    }
    pub(super) fn preview_text(&mut self, text: &str, c: Colors, cx: &mut DocCx) -> TextView {
        let model = self.find.preview.get_or_insert_with(|| {
            let field = cx.new(|cx| TextViewState::markdown(text, cx).hit_testable(true));
            cx.observe(&field, |d, model, cx| {
                if d.mode == Mode::Preview
                    && (d.find.open || !d.review.notes.is_empty())
                    && d.find.rendered.as_ref() != Some(&model.read(cx).rendered_text())
                {
                    d.find.boundaries = None;
                    if d.find.open {
                        d.apply_query(cx)
                    } else {
                        d.find.rendered = Some(model.read(cx).rendered_text());
                        d.highlight(cx)
                    }
                }
            })
            .detach();
            field
        });
        model.update(cx, |s, cx| s.set_text(text, cx));
        TextView::new(model)
            .on_link_hover(links::on_hover(self.parent.clone(), model.downgrade()))
            .style(preview_style(c, cx))
            .scrollable(true)
            .selectable(true)
    }

    pub(super) fn preview_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut DocCx) {
        if self.mode != Mode::Preview
            || !self.focus.contains_focused(w, cx)
            || self
                .find
                .field
                .as_ref()
                .is_some_and(|f| f.read(cx).focus_handle(cx).is_focused(w))
        {
            return;
        }
        let Some(view) = &self.find.preview else {
            return;
        };
        let k = &e.keystroke;
        let command = if cfg!(target_os = "macos") {
            k.modifiers.platform
        } else {
            k.modifiers.control
        };
        let list = view.read(cx).list_state();
        let page = (list.viewport_bounds().size.height - px(40.)).max(px(40.));
        match k.key.as_str() {
            "home" => list.scroll_to(Default::default()),
            "end" => list.scroll_to_end(),
            "up" if command => list.scroll_to(Default::default()),
            "down" if command => list.scroll_to_end(),
            "up" => list.scroll_by(px(-40.)),
            "down" => list.scroll_by(px(40.)),
            "pageup" => list.scroll_by(-page),
            "pagedown" => list.scroll_by(page),
            "space" => list.scroll_by(if k.modifiers.shift { -page } else { page }),
            _ => return,
        }
        cx.stop_propagation();
        w.prevent_default();
        cx.notify();
    }
    pub(super) fn highlight(&mut self, cx: &mut DocCx) {
        self.find.center = None;
        if self.mode == Mode::Diff
            && let Some(hit) = self.find.patch_hits().0.get(self.find.current)
        {
            self.patch_view.reveal(&self.patch, hit);
        }
        if let Some(view) = self.find.preview.clone() {
            let f = &mut self.find;
            view.update(cx, |s, cx| {
                let text = s.rendered_text();
                let mut highlights: Vec<_> = self
                    .review
                    .preview_ranges(&text)
                    .map(|r| RangeHighlight::new(r, rgba(0xf9ba485d)))
                    .collect();
                if f.open && self.mode == Mode::Preview {
                    highlights.extend(f.matches.iter().enumerate().map(|(i, r)| {
                        if i == f.current {
                            RangeHighlight::new(r.clone(), rgb(0xffb445))
                                .with_foreground(rgb(0x241703))
                        } else {
                            RangeHighlight::new(r.clone(), rgba(0xecae2e52))
                        }
                    }));
                    if let Some(r) = f.matches.get(f.current) {
                        let offset = f.boundaries.as_ref().and_then(|runs| {
                            let index = runs
                                .partition_point(|(at, _)| *at <= r.start)
                                .checked_sub(1)?;
                            let (start, source) = runs[index];
                            Some(source? + r.start - start)
                        });
                        if let Some(at) = offset {
                            let viewport = s.list_state().viewport_bounds();
                            if s.bounds_for_source_offset(
                                at,
                                gpui_base::text::CaretAffinity::Downstream,
                            )
                            .is_none_or(|b| {
                                b.top() < viewport.top() || b.bottom() > viewport.bottom()
                            }) {
                                f.center = Some(at);
                            }
                        }
                        let _ = s.reveal_range(r.clone(), cx);
                    }
                }
                let _ = s.set_range_highlights(highlights, cx);
            });
        }
    }
    pub(super) fn apply_query(&mut self, cx: &mut DocCx) {
        if !self.find.open {
            return;
        }
        if self.mode == Mode::Diff {
            self.find.search(&self.patch.text);
            self.highlight(cx)
        } else if let Some(field) = self.active_field().cloned() {
            if self.mode == Mode::Edit
                && self
                    .find
                    .marks
                    .as_ref()
                    .is_none_or(|m| m.field != field.entity_id())
            {
                self.find.marks = Some(Marks {
                    field: field.entity_id(),
                    layer: field.update(cx, |s, cx| s.create_decorations_collection(vec![], cx)),
                    last: Default::default(),
                });
            }
            let text = if self.dirty {
                field.read(cx).value()
            } else {
                self.original.clone()
            };
            self.find.search(&text);
            self.reveal_match(cx);
        } else if let Some(model) = &self.find.preview {
            let text = model.read(cx).rendered_text();
            self.find.rendered = Some(text.clone());
            let query = &self.find.query;
            let matches = Rc::make_mut(&mut self.find.matches);
            matches.clear();
            if !query.is_empty()
                && let Ok(pattern) = regex::RegexBuilder::new(&regex::escape(query))
                    .case_insensitive(true)
                    .build()
            {
                // SessionTools searches each rendered text node separately.
                // Cache the runs once, then scan them linearly for each query.
                let boundaries = self
                    .find
                    .boundaries
                    .get_or_insert_with(|| text_boundaries(text.source(), text.as_str()));
                let mut next = 0;
                for hit in pattern.find_iter(text.as_str()) {
                    while next < boundaries.len() && boundaries[next].0 <= hit.start() {
                        next += 1
                    }
                    if next == boundaries.len() || hit.end() <= boundaries[next].0 {
                        matches.push(hit.range())
                    }
                }
            }
            self.find.current = self.find.current.min(matches.len().saturating_sub(1));
            self.highlight(cx);
        }
        cx.notify()
    }
    fn reveal_match(&mut self, cx: &App) {
        let Some(hit) = self.find.matches.get(self.find.current) else {
            return;
        };
        let Some(field) = self.active_field() else {
            return;
        };
        let visible = if self.mode == Mode::Source {
            self.source.in_view(hit.start)
        } else {
            let editor = field.read(cx);
            editor.range_to_bounds(hit).is_some_and(|r| {
                let v = editor.input_bounds();
                r.top() >= v.top() && r.bottom() <= v.bottom()
            })
        };
        if !visible {
            self.reveal = Some(hit.start);
        }
    }
    fn advance(&mut self, back: bool, cx: &mut DocCx) {
        let n = self.find.matches.len();
        if n != 0 {
            self.find.current = (self.find.current + if back { n - 1 } else { 1 }) % n;
            if self.active_field().is_some() {
                self.reveal_match(cx);
            } else {
                self.highlight(cx);
            }
            cx.notify()
        }
    }
    pub(super) fn begin_find(&mut self, w: &mut Window, cx: &mut DocCx) {
        // The diff is a selectable document. Release its selection before
        // highlighting hits in the search field, as with the DOM selection.
        if self.mode == Mode::Diff {
            self.patch_view.select(0..0);
        }
        if self.find.field.is_none() {
            let field = cx.new(|cx| InputState::new(w, cx).placeholder(tr("findInFile")));
            cx.subscribe_in(&field, w, |d, field, e, _, cx| match e {
                InputEvent::Change => {
                    d.find.query = field.read(cx).value().to_string();
                    d.find.current = 0;
                    d.apply_query(cx)
                }
                InputEvent::PressEnter { shift, .. } => d.advance(*shift, cx),
                _ => (),
            })
            .detach();
            self.find.field = Some(field)
        }
        self.find.open = true;
        self.find.field.as_ref().unwrap().update(cx, |s, cx| {
            s.focus(w, cx);
            s.select_all(w, cx)
        });
        self.apply_query(cx)
    }
    pub(super) fn update_find_after_edit(&mut self, text: &str) {
        if self.find.open && self.mode == Mode::Edit {
            self.find.search(text);
        }
    }
    pub(super) fn end_find(&mut self, w: &mut Window, cx: &mut DocCx) {
        self.find.open = false;
        self.find.matches = Default::default();
        if let Some(layer) = &self.find.marks {
            layer.clear(cx)
        }
        self.highlight(cx);
        self.focus(w, cx);
        cx.notify()
    }
    pub(super) fn source_marks(&self) -> Option<impl IntoElement + use<>> {
        if !self.find.open {
            return None;
        }
        if self.mode != Mode::Edit {
            return None;
        }
        let marks = self.find.marks.as_ref()?;
        let editor = self.active_field()?;
        (editor.entity_id() == marks.field)
            .then(|| marks.follow(editor.clone(), self.find.matches.clone(), self.find.current))
    }
    pub(super) fn find_bar(&self, c: Colors, w: &Window, cx: &DocCx) -> Div {
        let field = self.find.field.as_ref().unwrap();
        let (idx, n) = self.find_position();
        let output = if self.find.query.is_empty() {
            String::new()
        } else {
            format!("{idx}/{n}")
        };
        find_controls(
            field,
            "findInFile",
            (output, n),
            c,
            w,
            cx,
            |d, step, w, cx| {
                if step == 0 {
                    d.end_find(w, cx)
                } else {
                    d.advance(step < 0, cx)
                }
            },
        )
        .mt(px(6.))
        .mb(px(2.))
    }
}
impl Cala {
    pub(crate) fn document_key(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Cx) -> bool {
        if self.panel.is_some() || !self.tools_visible() || self.bot_has_focus(w, cx) {
            return false;
        }
        let Some(Tab::File(document)) = self.desk().selected() else {
            return false;
        };
        let d = document.read(cx);
        if d.editor.is_none() {
            return false;
        }
        // FileFind handles Find anywhere outside the chat pane, including
        // the tab bar and the explorer toggle after its button disappears.
        if self.prefs.matches_key("find", &shortcuts::chord(k)) {
            if self
                .chat
                .as_ref()
                .is_some_and(|ch| ch.pane.contains_focused(w, cx))
            {
                return false;
            }
            document.update(cx, |d, cx| d.begin_find(w, cx));
            return true;
        }
        if !d.focus.contains_focused(w, cx) {
            return false;
        }
        if k.key == "contextmenu" || k.key == "f10" && k.modifiers.shift {
            let doc = document.clone();
            self.popup.anchor = doc.update(cx, |doc, cx| doc.select_passage(None, w, cx));
            self.panel = Some(Panel::FileMenu);
        } else if k.key == "escape" && d.find.open {
            if d.find
                .field
                .as_ref()
                .is_some_and(|e| e.read(cx).is_composing())
            {
                return false;
            }
            document.update(cx, |d, cx| d.end_find(w, cx))
        } else {
            return false;
        }
        true
    }
}
