//! Read-only code uses the editor's rope, selection and
//! annotation anchors. Only the visible blocks need glyphs and line numbers.
//! Measure 20 logical lines together: 20 * 13 * 1.65 = 429 logical pixels.
//! Snapping each line individually loses over half a line per screen.
use super::patch::Tabs;
use super::*;
use gpui_base::input::Rope;
use gpui_component::scroll::{ScrollableElement, ScrollbarAxis};
use std::{cell::RefCell, ops::Range, rc::Rc};
use unicode_segmentation::UnicodeSegmentation;

use gpui_base::input::InputHighlighter;

const GROUP: usize = 20;
const LINE: f32 = 13. * 1.65;
const PAD: f32 = 12.;

// Work on a single line, including its original terminator. CRLF, emoji
// sequences and combining accents must each take one arrow key to cross.
fn step(text: &Rope, at: usize, back: bool, by_word: bool) -> usize {
    let row = text.offset_to_point(at).row;
    if back {
        let mut start = text.line_start_offset(row);
        if at == start && row > 0 {
            start = text.line_start_offset(row - 1);
        }
        let line = text.slice(start..at).to_string();
        let i = if by_word {
            line.unicode_word_indices().next_back()
        } else {
            line.grapheme_indices(true).next_back()
        };
        start + i.map_or(0, |(i, _)| i)
    } else {
        let end = if row + 1 < text.lines_len() {
            text.line_start_offset(row + 1)
        } else {
            text.len()
        };
        let line = text.slice(at..end).to_string();
        let i = if by_word {
            line.unicode_word_indices().next()
        } else {
            line.grapheme_indices(true).next()
        };
        at + i.map_or(line.len(), |(i, v)| i + v.len())
    }
}

struct Line {
    row: usize,
    raw: Range<usize>,
    tabs: Tabs,
    number: ShapedLine,
    glyphs: WrappedLine,
    bounds: Bounds<Pixels>,
}

impl Line {
    fn index(&self, at: Point<Pixels>) -> usize {
        let p = at - self.bounds.origin;
        let local = point(p.x, p.y.clamp(px(0.), self.bounds.size.height - px(1.)));
        let i = self
            .glyphs
            .closest_index_for_position(local, px(LINE))
            .unwrap_or_else(|i| i);
        self.raw.start + self.tabs.source(i).min(self.raw.len())
    }

    fn point(&self, i: usize) -> Point<Pixels> {
        let byte = i.clamp(self.raw.start, self.raw.end) - self.raw.start;
        self.bounds.origin
            + self
                .glyphs
                .position_for_index(self.tabs.display(byte), px(LINE))
                .unwrap_or_default()
    }

    fn highlight(&self, range: &Range<usize>, color: Hsla, w: &mut Window) {
        if range.start >= self.raw.end || range.end <= self.raw.start {
            return;
        }
        let a = self.point(range.start);
        let b = self.point(range.end);
        let mut y = a.y;
        while y <= b.y + px(0.1) {
            let x = if y == a.y { a.x } else { self.bounds.left() };
            let end = if y > b.y - px(0.1) {
                b.x
            } else {
                self.bounds.right()
            };
            if end > x {
                w.paint_quad(fill(
                    Bounds::new(point(x, y), size(end - x, px(LINE))),
                    color,
                ))
            }
            y += px(LINE);
        }
    }
}

#[derive(Default)]
struct Frame {
    bounds: Bounds<Pixels>,
    lines: Vec<Line>,
}

pub(super) struct View {
    rows: ListState,
    pub(super) syntax: crate::syntax::FileSyntax,
    frame: Rc<RefCell<Frame>>,
    pub(super) target: Range<usize>,
    pub(super) drag: Option<usize>,
}
impl Default for View {
    fn default() -> Self {
        Self {
            syntax: Default::default(),
            // Measure the preceding block too. A jump into an unvisited file
            // must be able to scroll up from the start of the target block.
            rows: ListState::new(0, ListAlignment::Top, px(1.)),
            frame: Default::default(),
            target: 0..0,
            drag: None,
        }
    }
}
impl View {
    pub(super) fn reset(&mut self, count: usize) {
        self.rows
            .reset_with_uniform_height(count.div_ceil(GROUP), px(GROUP as f32 * LINE));
        self.frame.borrow_mut().lines.clear();
        self.drag = None;
    }
    pub(super) fn colored(&self) -> bool {
        self.syntax.colored()
    }
    pub(super) fn visible(&self, last: bool) -> usize {
        let f = self.frame.borrow();
        let mut lines = f.lines.iter().filter(|l| l.bounds.intersects(&f.bounds));
        (if last {
            lines.next_back()
        } else {
            lines.next()
        })
        .map_or(0, |l| l.row + 1)
    }
    pub(super) fn reading_anchor(&self, len: usize) -> Option<usize> {
        // Preserve the edges even when half a row separates the geometric
        // center from the closest glyph during a reader/editor switch.
        if self.in_view(0) {
            Some(0)
        } else if self.in_view(len) {
            Some(len)
        } else {
            self.at(self.frame.borrow().bounds.center())
        }
    }
    pub(super) fn in_view(&self, byte: usize) -> bool {
        let v = self.frame.borrow().bounds;
        self.position(byte)
            .is_some_and(|p| p.y <= v.bottom() && p.y - px(LINE) >= v.top())
    }
    pub(super) fn centered(&self, row: usize) -> bool {
        let f = self.frame.borrow();
        f.lines
            .iter()
            .find(|line| line.row == row)
            .is_some_and(|line| (line.bounds.center().y - f.bounds.center().y).abs() <= px(LINE))
    }
    pub(super) fn at(&self, p: Point<Pixels>) -> Option<usize> {
        let f = self.frame.borrow();
        let i = f.lines.partition_point(|l| l.bounds.bottom() <= p.y);
        f.lines
            .get(i)
            .or_else(|| f.lines.last())
            .map(|l| l.index(p))
    }
    pub(super) fn position(&self, byte: usize) -> Option<Point<Pixels>> {
        self.frame
            .borrow()
            .lines
            .iter()
            .find(|l| (l.raw.start..=l.raw.end).contains(&byte))
            .map(|l| l.point(byte) + point(px(0.), px(LINE)))
    }
    fn reveal(&mut self, row: usize, byte: usize, cx: &mut DocCx) {
        let rows = self.rows.clone();
        let viewport = self.frame.clone();
        let block = row / GROUP;
        rows.scroll_to(ListOffset {
            item_ix: block,
            offset_in_item: px(0.),
        });
        let owner = cx.entity_id();
        cx.defer(move |cx| {
            let f = viewport.borrow();
            if let Some(line) = f.lines.iter().find(|l| l.row == row) {
                rows.scroll_by(line.point(byte).y + px(LINE / 2.) - f.bounds.center().y);
                cx.notify(owner)
            }
        });
    }
}

impl Document {
    fn source_block(
        &self,
        index: usize,
        gutter: Pixels,
        c: Colors,
        w: &Window,
        cx: &App,
    ) -> AnyElement {
        let Some(e) = &self.editor else {
            return div().into_any_element();
        };
        let editor = e.read(cx);
        let t = editor.text();
        let count = t.lines_len();
        let end = ((index + 1) * GROUP).min(count);
        let frame = self.source.frame.clone();
        let width = (frame.borrow().bounds.size.width - gutter - px(26.)).max(px(24.));
        let mut style = w.text_style();
        style.font_family = gpui::font(MONO).family;
        style.font_weight = FontWeight::NORMAL;
        style.color = c.text;
        let theme = syntax_theme(c.dark, true);
        let selected = editor.selected_range();
        let results = self.find.results();
        let current = results.as_ref().and_then(|(hits, i)| hits.get(*i));
        let mut lines = Vec::with_capacity(GROUP);
        let mut y = if index == 0 { px(PAD) } else { px(0.) };
        for row in index * GROUP..end {
            let text = t.slice_line(row).to_string();
            let raw = text.strip_suffix('\r').unwrap_or(&text);
            let start = t.line_start_offset(row);
            let (source, tabs) = Tabs::expand(raw);
            let spans = self
                .source
                .syntax
                .styles(&(start..start + raw.len()), theme.as_ref());
            let runs = tabs.runs(start, &style, spans, &selected, current);
            let Some(glyphs) = w
                .text_system()
                .shape_text(source, px(13.), &runs, Some(width), None)
                .ok()
                .and_then(|mut l| l.pop())
            else {
                continue;
            };
            let number: SharedString = (row + 1).to_string().into();
            let mut ink = style.to_run(number.len());
            ink.color = c.sub;
            let number = w.text_system().shape_line(number, px(13.), &[ink], None);
            let height = glyphs.size(px(LINE)).height;
            let bounds = Bounds::new(point(gutter + px(13.), y), size(width, height));
            y += height;
            lines.push(Line {
                row,
                raw: start..start + raw.len(),
                tabs,
                number,
                glyphs,
                bounds,
            });
        }
        if end == count {
            y += px(PAD)
        }
        let selection = selection_fill(cx);
        let cell = w.text_system().layout_width(
            w.text_system().resolve_font(&gpui::font(MONO)),
            px(13.),
            '0',
        );
        let notes = self.review.source_ranges(cx);
        let target = self.source.target.clone();
        canvas(
            |_, _, _| (),
            move |bounds, _, w, cx| {
                let mut frame = frame.borrow_mut();
                for mut l in lines {
                    l.bounds.origin += bounds.origin;
                    if target.contains(&l.row) {
                        let band = Bounds::new(
                            point(bounds.left() + gutter + px(1.), l.bounds.top()),
                            size(bounds.size.width - gutter - px(1.), l.bounds.size.height),
                        );
                        w.paint_quad(fill(band, c.focus().opacity(0.12)));
                        w.paint_quad(fill(
                            Bounds::new(band.origin, size(px(2.), band.size.height)),
                            c.focus(),
                        ));
                    }
                    if !selected.is_empty() {
                        l.highlight(&selected, selection, w);
                        // Make a selected line break visible, including empty
                        // lines. CRLF occupies one cell, just like LF.
                        if selected.start <= l.raw.end && l.raw.end < selected.end {
                            let start = l.point(l.raw.end);
                            w.paint_quad(fill(Bounds::new(start, size(cell, px(LINE))), selection));
                        }
                    }
                    for n in &notes {
                        l.highlight(n, rgba(0xf9ba485d).into(), w)
                    }
                    if let Some((matches, current)) = &results {
                        let start = matches.partition_point(|m| m.end <= l.raw.start);
                        for (i, m) in matches
                            .iter()
                            .enumerate()
                            .skip(start)
                            .take_while(|(_, m)| m.start < l.raw.end)
                        {
                            l.highlight(
                                m,
                                if i == *current {
                                    rgb(0xffb445).into()
                                } else {
                                    rgba(0xecae2e52).into()
                                },
                                w,
                            );
                        }
                    }
                    let pos = point(
                        bounds.left() + gutter - px(10.) - l.number.width,
                        l.bounds.top(),
                    );
                    let _ = l.number.paint(pos, px(LINE), TextAlign::Left, None, w, cx);
                    let _ = l
                        .glyphs
                        .paint(l.bounds.origin, px(LINE), TextAlign::Left, None, w, cx);
                    frame.lines.push(l);
                }
            },
        )
        .w_full()
        .h(y)
        .into_any_element()
    }

    pub(super) fn source_body(
        &mut self,
        e: &Entity<EditorState>,
        c: Colors,
        w: &Window,
        cx: &mut DocCx,
    ) -> impl IntoElement + use<> {
        let s = e.read(cx);
        let t = s.text();
        let text = t.clone();
        let digits = t.lines_len().max(1).ilog10() + 1;
        if let Some(byte) = self.reveal.take() {
            let byte = byte.min(t.len());
            if byte == t.len() {
                self.source.rows.scroll_to_end();
            } else {
                self.source.reveal(t.offset_to_point(byte).row, byte, cx)
            }
        }
        self.source.syntax.prepare(&text, e, cx);
        let id = w.text_system().resolve_font(&gpui::font(MONO));
        let digit = w.text_system().layout_width(id, px(13.), '0');
        let gutter = (digit * digits as f32 + px(20.)).max(digit * 3.5);
        let frame = self.source.frame.clone();
        let rows = &self.source.rows;
        let measured = rows.clone();
        let task = cx.processor(move |d, i: usize, w, cx| d.source_block(i, gutter, c, w, cx));
        let layer = canvas(
            move |bounds, _, cx| {
                let mut f = frame.borrow_mut();
                // GPUI invalidates every height hint on width changes.
                // Restore the estimate for page-up and the scrollbar thumb.
                if f.bounds.size.width != bounds.size.width {
                    cx.defer(move |_| {
                        measured.with_uniform_item_height(px(GROUP as f32 * LINE));
                    });
                }
                f.bounds = bounds;
                f.lines.clear();
            },
            |_, _, _, _| {},
        );
        let owner = cx.weak_entity();
        let selecting = self.source.drag.is_some();
        let watch = canvas(
            |_, _, _| (),
            move |_, _, w, _| {
                let weak = owner.clone();
                w.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && e.dragging() {
                        let _ = owner.update(cx, |d, cx| d.source_drag(e.position, cx));
                    }
                });
                if selecting {
                    w.on_next_frame(move |w, cx| {
                        let _ = weak.update(cx, |d, cx| d.source_drag(w.mouse_position(), cx));
                    });
                }
            },
        );
        col()
            .id("code-reader")
            .flex_1()
            .relative()
            .overflow_hidden()
            .bg(c.surface)
            .role(gpui::Role::Document)
            .aria_label(self.path.clone())
            .aria_value(self.original.clone())
            .cursor_text()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::source_down))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|d, _, _, _| d.source.drag = None),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|d, _, _, _| d.source.drag = None),
            )
            .child(layer.absolute().inset_0())
            .child(list(rows.clone(), task).w_full().flex_1())
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(gutter)
                    .w(px(1.))
                    .bg(c.seam),
            )
            .child(watch.absolute().inset_0())
            .scrollbar(rows, ScrollbarAxis::Vertical)
    }

    fn source_down(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut DocCx) {
        let Some(at) = self.source.at(e.position) else {
            return;
        };
        let Some(field) = self.editor.as_ref() else {
            return;
        };
        self.focus.focus(w, cx);
        field.update(cx, |s, cx| {
            let text = s.text();
            if e.click_count > 1 {
                let row = text.offset_to_point(at).row;
                let start = text.line_start_offset(row);
                let line = text.slice_line(row).to_string();
                let range = if e.click_count == 2 {
                    line.split_word_bound_indices().find_map(|(i, v)| {
                        let end = start + i + v.len();
                        (end > at).then_some(start + i..end)
                    })
                } else {
                    None
                };
                s.set_selected_range(range.unwrap_or(start..start + line.len()), cx);
            } else {
                let r = s.selected_range();
                let anchor = if !e.modifiers.shift {
                    at
                } else if s.cursor() == r.start {
                    r.end
                } else {
                    r.start
                };
                self.source.drag = Some(anchor);
                s.set_selected_range_with_direction(
                    anchor.min(at)..at.max(anchor),
                    at < anchor,
                    cx,
                );
            }
        });
        cx.notify()
    }

    fn source_drag(&mut self, at: Point<Pixels>, cx: &mut DocCx) {
        let (Some(anchor), Some(field)) = (self.source.drag, &self.editor) else {
            return;
        };
        let list = &self.source.rows;
        let view = list.viewport_bounds();
        let before = list.logical_scroll_top();
        if at.y < view.top() + px(12.) {
            list.scroll_by(-px(LINE));
        } else if at.y > view.bottom() - px(12.) && list.is_scrolled_to_end() != Some(true) {
            list.scroll_by(px(LINE));
        }
        let Some(head) = self.source.at(at) else {
            return;
        };
        if field.read(cx).cursor() != head {
            field.update(cx, |s, cx| {
                s.set_selected_range_with_direction(
                    anchor.min(head)..head.max(anchor),
                    head < anchor,
                    cx,
                )
            });
        } else if list.logical_scroll_top() != before {
            cx.notify()
        }
    }
    pub(super) fn source_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut DocCx) {
        if self.mode != Mode::Source || !self.focus.is_focused(w) {
            return;
        }
        let Some(field) = &self.editor else { return };
        let k = &e.keystroke;
        let command = if cfg!(target_os = "macos") {
            k.modifiers.platform
        } else {
            k.modifiers.control
        };
        let list = &self.source.rows;
        let page = list.viewport_bounds().size.height - px(LINE);
        match k.key.as_str() {
            "a" if command => field.update(cx, |s, cx| s.set_selected_range(0..s.text().len(), cx)),
            "c" if command && !field.read(cx).selected_range().is_empty() => {
                copy_string(field.read(cx).selected_text().to_string(), cx)
            }
            "left" | "right" | "up" | "down" | "home" | "end"
                if k.modifiers.shift || matches!(k.key.as_str(), "left" | "right") =>
            {
                let s = field.read(cx);
                let r = s.selected_range();
                let at = s.cursor();
                let back = matches!(k.key.as_str(), "left" | "up" | "home");
                let word = if cfg!(target_os = "macos") {
                    k.modifiers.alt
                } else {
                    command
                };
                let edge = if back { 0 } else { s.text().len() };
                let dest = match k.key.as_str() {
                    "home" | "end" => edge,
                    "up" | "down" if command => edge,
                    "up" | "down" => self
                        .source
                        .position(at)
                        .and_then(|p| {
                            let y = p.y + px(if back { -1.5 } else { 0.5 } * LINE);
                            self.source.at(point(p.x, y))
                        })
                        .unwrap_or(edge),
                    _ if k.modifiers.platform && cfg!(target_os = "macos") => self
                        .source
                        .position(at)
                        .and_then(|p| {
                            let v = list.viewport_bounds();
                            self.source.at(point(
                                if back { v.left() } else { v.right() },
                                p.y - px(LINE / 2.),
                            ))
                        })
                        .unwrap_or(edge),
                    _ if !r.is_empty() && !k.modifiers.shift && !word => {
                        if back {
                            r.start
                        } else {
                            r.end
                        }
                    }
                    _ => step(s.text(), at, back, word),
                };
                let anchor = if !k.modifiers.shift {
                    dest
                } else if at == r.start {
                    r.end
                } else {
                    r.start
                };
                field.update(cx, |s, cx| {
                    s.set_selected_range_with_direction(
                        anchor.min(dest)..anchor.max(dest),
                        dest < anchor,
                        cx,
                    )
                });
                if !self.source.in_view(dest) {
                    if let Some(p) = self.source.position(dest) {
                        let v = list.viewport_bounds();
                        list.scroll_by(if p.y > v.bottom() {
                            p.y - v.bottom()
                        } else {
                            p.y - px(LINE) - v.top()
                        });
                    } else {
                        self.reveal = Some(dest);
                    }
                }
            }
            "home" | "end" => {
                let start = k.key == "home";
                field.update(cx, |s, cx| {
                    let at = if start { 0 } else { s.text().len() };
                    s.set_selected_range(at..at, cx)
                });
                if start {
                    list.scroll_to(ListOffset::default())
                } else {
                    list.scroll_to_end()
                }
            }
            "up" if command => list.scroll_to(ListOffset::default()),
            "down" if command => list.scroll_to_end(),
            "up" => list.scroll_by(-px(LINE)),
            "down" => list.scroll_by(px(LINE)),
            "pageup" => list.scroll_by(-page),
            "pagedown" => list.scroll_by(page),
            "space" => list.scroll_by(if k.modifiers.shift { -page } else { page }),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify()
    }
}

#[cfg(test)]
mod tests {
    use super::{Rope, UnicodeSegmentation, step};

    #[test]
    fn reader_steps_over_whole_graphemes_and_newlines() {
        let text = "中a\u{301}👩‍💻\r\n\t\nCala 42";
        let t = Rope::from(text);
        let mut i = 0;
        for g in text.graphemes(true) {
            let j = step(&t, i, false, false);
            assert_eq!(&text[i..j], g);
            assert_eq!(step(&t, j, true, false), i);
            i = j;
        }
        assert_eq!(step(&t, i, false, false), text.len());
        assert_eq!(step(&t, 0, true, false), 0);
        assert_eq!(step(&t, i, true, true), i - 2);
        assert_eq!(step(&t, i - 3, false, true), i);
    }
}
