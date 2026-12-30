//! Read-only unified diffs have variable-height headings and fractional
//! line heights. Keep byte ranges in the unexpanded text. Shape only visible
//! rows and use the same glyph positions for drawing, selection and review.
use super::*;
use changes::{Kind, Line};
use gpui_component::scroll::{ScrollableElement, ScrollbarAxis};
use std::{cell::RefCell, ops::Range};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthChar;

const ROW: f32 = 22.75;
// font 13 / 1.7 with 4 px above and below.
const HEADING: f32 = 13. * 1.7 + 8.;
const ADVANCE: f32 = 7.825;
const GUTTER: f32 = 12. * ADVANCE + 8.;
const SIGN: f32 = 2. * ADVANCE;

#[derive(PartialEq)]
struct Hunk {
    row: usize,
    title: SharedString,
}

#[derive(PartialEq)]
struct Row {
    line: Line,
    start: usize,
    top: f32,
}

#[derive(Default)]
pub(super) struct Patch {
    pub text: SharedString,
    rows: Vec<Row>,
    width: f32,
    height: f32,
    pub additions: usize,
    pub removals: usize,
    hunks: Vec<Hunk>,
    current: Option<usize>,
    pub folded: bool,
}

fn header(line: &str) -> String {
    // Unified diff omits ",1" and anchors empty ranges before the next line.
    fn range(s: &str) -> Option<String> {
        let (start, n) = s.split_once(',').unwrap_or((s, "1"));
        let start = start.parse::<usize>().ok()? + usize::from(n == "0");
        Some(format!("{start},{n}"))
    }
    let mut parts = line.split_whitespace();
    if let (Some("@@"), Some(a), Some(b)) = (parts.next(), parts.next(), parts.next())
        && let (Some(left), Some(right)) = (
            a.strip_prefix('-').and_then(range),
            b.strip_prefix('+').and_then(range),
        )
    {
        format!("@@ −{left} +{right} @@")
    } else {
        line.to_owned()
    }
}
impl Patch {
    pub fn parse(text: String, scoped: bool) -> Self {
        let (raw, lines, additions, removals) = changes::Patch::parse(text).into_editor();
        let mut text = String::with_capacity(raw.len());
        let mut hunks = vec![];
        let mut rows = Vec::with_capacity(lines.len());
        let mut height = 0.;
        let mut columns = 0;
        for (row, (src, line)) in raw.lines().zip(lines).enumerate() {
            // A heading separates two blocks, but never contributes a
            // leading blank line to Copy All, search or review offsets.
            if row != 0 && (row != 1 || hunks.is_empty()) {
                text.push('\n')
            }
            let start = text.len();
            let top = height;
            if !scoped && src.starts_with("@@") {
                hunks.push(Hunk {
                    row,
                    title: header(src).into(),
                });
                height += HEADING;
            } else {
                // Keep signs and coordinates out of selected text in file mode.
                let value = if !scoped && (line.kind != Kind::Meta || src.starts_with('\\')) {
                    src.get(1..).unwrap_or_default()
                } else {
                    src
                };
                text.push_str(value);
                columns = columns.max(cells(value));
                height += ROW;
            }
            rows.push(Row { line, start, top });
        }
        Self {
            text: text.into(),
            rows,
            height,
            width: GUTTER + 12. + if scoped { 0. } else { SIGN } + columns as f32 * ADVANCE,
            hunks,
            additions,
            removals,
            ..Default::default()
        }
    }
    pub fn between(head: &str, body: &str) -> anyhow::Result<Self> {
        if head == body {
            return Ok(Self::default());
        }
        let diff = similar::TextDiff::configure()
            .timeout(Duration::from_millis(250))
            .diff_lines(head, body)
            .unified_diff()
            .context_radius(3)
            .to_string();
        anyhow::ensure!(
            diff.lines().take(10001).count() <= 10000,
            "{}",
            tr("diffTooLarge")
        );
        Ok(Self::parse(diff, false))
    }
    pub fn same_content(&self, other: &Self) -> bool {
        self.text == other.text && self.rows == other.rows && self.hunks == other.hunks
    }
    pub fn count(&self) -> usize {
        self.hunks.len()
    }
    pub fn active(&self) -> usize {
        self.current.map_or(0, |n| n + 1)
    }
    fn adjacent(&self, back: bool, offset: f32) -> usize {
        let n = self.hunks.len();
        if let Some(i) = self.current {
            (i + if back { n - 1 } else { 1 }) % n
        } else if back {
            self.hunks
                .iter()
                .rposition(|h| self.rows[h.row].top < offset - 2.)
                .unwrap_or(n - 1)
        } else {
            self.hunks
                .iter()
                .position(|h| self.rows[h.row].top > offset + 2.)
                .unwrap_or(0)
        }
    }
    fn range(&self, row: usize) -> Range<usize> {
        self.rows[row].start
            ..self
                .rows
                .get(row + 1)
                .map_or(self.text.len(), |s| s.start.saturating_sub(1))
    }
    fn row_at(&self, y: f32) -> usize {
        self.rows.partition_point(|r| r.top <= y).saturating_sub(1)
    }
    fn line_at(&self, offset: usize) -> usize {
        self.rows
            .partition_point(|r| r.start <= offset)
            .saturating_sub(1)
    }
    pub fn step(&mut self, back: bool, view: &Viewport) {
        if self.hunks.is_empty() {
            return;
        }
        let next = self.adjacent(back, -f32::from(view.scroll.offset().y));
        self.current = Some(next);
        view.scroll.set_offset(point(
            view.scroll.offset().x,
            -px(self.rows[self.hunks[next].row].top),
        ))
    }
}

fn cells(text: &str) -> usize {
    text.chars().fold(0, |col, ch| {
        col + if ch == '\t' {
            4 - col % 4
        } else {
            ch.width().unwrap_or(0)
        }
    })
}

// The scroll handle and shaped glyphs stay on the window thread. Parsing,
// including the line index, is performed alongside the diff on a worker.
#[derive(Default)]
pub(super) struct Viewport {
    scroll: ScrollHandle,
    visible: RefCell<Vec<Hit>>,
    anchor: usize,
    head: usize,
    dragging: bool,
}

#[derive(Default)]
pub(super) struct Tabs(Vec<(usize, usize)>);
impl Tabs {
    /// Split only at selection and find boundaries. Keep all offsets in the
    /// document until the final conversion to tab-expanded glyph positions.
    pub(super) fn runs(
        &self,
        start: usize,
        base: &TextStyle,
        spans: impl IntoIterator<Item = (Range<usize>, HighlightStyle)>,
        selected: &Range<usize>,
        current: Option<&Range<usize>>,
    ) -> Vec<TextRun> {
        let spans = spans.into_iter();
        let mut runs = Vec::with_capacity(spans.size_hint().0);
        let selection = (cfg!(target_os = "linux") && !selected.is_empty()).then_some(selected);
        for (span, token) in spans {
            let style = base.clone().highlight(token);
            let mut i = span.start;
            while i < span.end {
                let mut end = span.end;
                let mut color = style.color;
                for (range, ink) in [(selection, gpui::white()), (current, rgb(0x202023).into())] {
                    if let Some(range) = range {
                        if range.contains(&i) {
                            color = ink;
                            end = end.min(range.end);
                        } else if i < range.start {
                            end = end.min(range.start);
                        }
                    }
                }
                let mut run = style.to_run(self.display(end - start) - self.display(i - start));
                run.color = color;
                runs.push(run);
                i = end;
            }
        }
        runs
    }

    pub(super) fn expand(value: &str) -> (SharedString, Self) {
        if !value.contains('\t') {
            return (value.to_string().into(), Self::default());
        }
        let mut out = String::with_capacity(value.len());
        let mut tabs = Self::default();
        let mut col = 0;
        for (i, c) in value.char_indices() {
            if c == '\t' {
                let spaces = 4 - col % 4;
                tabs.0.push((i, spaces - 1));
                out.extend(std::iter::repeat_n(' ', spaces));
                col += spaces
            } else {
                out.push(c);
                col += c.width().unwrap_or(0)
            }
        }
        (out.into(), tabs)
    }
    pub(super) fn display(&self, byte: usize) -> usize {
        byte + self
            .0
            .iter()
            .take_while(|(i, _)| *i < byte)
            .map(|p| p.1)
            .sum::<usize>()
    }
    pub(super) fn source(&self, mut byte: usize) -> usize {
        for &(start, extra) in &self.0 {
            if byte <= start {
                break;
            }
            if byte <= start + extra {
                return start + usize::from((byte - start) * 2 > extra);
            }
            byte -= extra;
        }
        byte
    }
}

struct Hit {
    bounds: Bounds<Pixels>,
    range: Range<usize>,
    text: ShapedLine,
    tabs: Tabs,
}
impl Hit {
    fn x(&self, byte: usize) -> Pixels {
        let at = byte.clamp(self.range.start, self.range.end) - self.range.start;
        self.bounds.left() + self.text.x_for_index(self.tabs.display(at))
    }
    fn index(&self, x: Pixels) -> usize {
        let i = self.text.closest_index_for_x(x - self.bounds.left());
        self.range.start + self.tabs.source(i).min(self.range.len())
    }
}

impl Viewport {
    pub(super) fn y(&self) -> i32 {
        (-f32::from(self.scroll.offset().y)).round() as i32
    }
    pub(super) fn at_bottom(&self) -> bool {
        self.scroll.max_offset().y > px(0.)
            && (self.scroll.max_offset().y + self.scroll.offset().y).abs() < px(1.)
    }
    pub(super) fn selected(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }
    pub(super) fn select(&mut self, r: Range<usize>) {
        self.anchor = r.start;
        self.head = r.end;
        self.dragging = false
    }
    pub(super) fn offset_at(&self, p: Point<Pixels>) -> Option<usize> {
        let v = self.visible.borrow();
        let row = v.partition_point(|line| line.bounds.bottom() <= p.y);
        let line = v.get(row).or_else(|| v.last())?;
        Some(line.index(p.x))
    }
    pub(super) fn menu_position(&self) -> Point<Pixels> {
        self.visible
            .borrow()
            .iter()
            .find(|line| line.range.start <= self.head && self.head <= line.range.end)
            .map_or_else(
                || self.scroll.bounds().origin,
                |line| point(line.x(self.head), line.bounds.bottom()),
            )
    }
    pub(super) fn reveal(&self, patch: &Patch, hit: &Range<usize>) {
        let i = patch.line_at(hit.start);
        let top = px(patch.rows[i].top);
        let size = self.scroll.bounds().size;
        let mut o = self.scroll.offset();
        if top + o.y < px(0.) || top + px(ROW) + o.y > size.height {
            o.y = (size.height * 0.5 - top - px(ROW / 2.)).min(px(0.))
        }
        let prefix = &patch.text[patch.rows[i].start..hit.start];
        let left = px(GUTTER + SIGN + cells(prefix) as f32 * ADVANCE);
        if left + o.x < px(0.) || left + o.x + px(24.) > size.width {
            o.x = (size.width * 0.5 - left).min(px(0.))
        }
        self.scroll.set_offset(o)
    }
}

struct Frame {
    backgrounds: Vec<(Bounds<Pixels>, Hsla)>,
    labels: Vec<(Point<Pixels>, Pixels, ShapedLine)>,
}

impl Frame {
    fn paint(self, w: &mut Window, cx: &mut App) {
        for (bounds, bg) in self.backgrounds {
            w.paint_quad(fill(bounds, bg))
        }
        for (origin, height, line) in self.labels {
            // Align the monospaced baseline to the top device pixel.
            let baseline = point(origin.x, origin.y - px(0.5));
            let _ = line.paint(baseline, height, TextAlign::Left, None, w, cx);
        }
    }
    fn band(&mut self, line: &Hit, range: &Range<usize>, color: Hsla) {
        if line.range.end <= range.start || line.range.start >= range.end {
            return;
        }
        let left = line.x(range.start);
        let right = line.x(range.end);
        if right > left {
            self.backgrounds.push((
                Bounds::new(
                    point(left, line.bounds.top()),
                    size(right - left, line.bounds.size.height),
                ),
                color,
            ));
        }
    }
}

impl Document {
    fn shape_patch(&self, bounds: Bounds<Pixels>, c: Colors, w: &Window, cx: &App) -> Frame {
        let p = &self.patch;
        let view = &self.patch_view;
        let mut visible = view.visible.borrow_mut();
        visible.clear();
        let mask = w.content_mask().bounds;
        let first = p.row_at(f32::from(mask.top() - bounds.top()));
        let scoped = self.scope.is_some();
        let mut frame = Frame {
            backgrounds: vec![],
            labels: vec![],
        };
        let selected = view.selected();
        let (matches, current) = self.find.patch_hits();
        let notes = self.review.patch_ranges(&p.text).collect::<Vec<_>>();
        let face = gpui::font(MONO);
        let mut style = w.text_style();
        style.font_family = face.family;
        style.font_weight = FontWeight::NORMAL;
        let shape = {
            let style = style.clone();
            move |text: SharedString, color: Hsla| {
                let mut run = style.to_run(text.len());
                run.color = color;
                w.text_system().shape_line(text, px(13.), &[run], None)
            }
        };
        let mut header = p.hunks.partition_point(|h| h.row < first);
        for (i, row) in p.rows.iter().enumerate().skip(first) {
            let y = bounds.top() + px(row.top);
            if y >= mask.bottom() {
                break;
            }
            let bottom = bounds.top() + px(p.rows.get(i + 1).map_or(p.height, |r| r.top));
            let area = Bounds::new(point(bounds.left(), y), size(bounds.size.width, bottom - y));
            let origin = |x| point(bounds.left() + px(x), y);
            if let Some(h) = p.hunks.get(header).filter(|h| h.row == i) {
                frame.backgrounds.push((area, c.selected));
                let active = p.current == Some(header);
                if active {
                    frame.backgrounds.push((
                        Bounds::new(area.origin, size(px(3.), area.size.height)),
                        c.focus(),
                    ));
                }
                frame.labels.push((
                    origin(12.),
                    area.size.height,
                    shape(h.title.clone(), if active { c.text } else { c.sub }),
                ));
                header += 1;
                continue;
            }
            let (bg, ink, number) = row.line.palette(c);
            if let Some(color) = bg {
                frame.backgrounds.push((area, color))
            }
            for (n, x) in [(row.line.old, 39.), (row.line.new, 86.)] {
                if n != 0 {
                    let glyphs = shape(n.to_string().into(), number);
                    frame.labels.push((
                        origin(x - f32::from(glyphs.width)),
                        area.size.height,
                        glyphs,
                    ))
                }
            }
            if !scoped {
                let sign = match row.line.kind {
                    Kind::Added => "+",
                    Kind::Removed => "-",
                    Kind::Meta => "\\",
                    Kind::Context => "",
                };
                if !sign.is_empty() {
                    frame.labels.push((
                        origin(GUTTER),
                        area.size.height,
                        shape(sign.into(), number),
                    ))
                }
            }
            let range = p.range(i);
            let (value, tabs) = Tabs::expand(&p.text[range.clone()]);
            style.color = ink;
            let runs = tabs.runs(
                range.start,
                &style,
                [(range.clone(), HighlightStyle::default())],
                &selected,
                matches.get(current),
            );
            let text = w.text_system().shape_line(value, px(13.), &runs, None);
            let at = origin(if scoped { GUTTER } else { GUTTER + SIGN });
            let hit = Hit {
                bounds: Bounds::new(at, size(text.width, area.size.height)),
                range,
                text,
                tabs,
            };
            if !selected.is_empty() {
                frame.band(&hit, &selected, selection_fill(cx))
            }
            for note in &notes {
                frame.band(&hit, note, rgba(0xf9ba485d).into())
            }
            let start = matches.partition_point(|m| m.end <= hit.range.start);
            for (j, m) in matches
                .iter()
                .enumerate()
                .skip(start)
                .take_while(|(_, m)| m.start < hit.range.end)
            {
                frame.band(
                    &hit,
                    m,
                    if j == current {
                        rgb(0xffb445).into()
                    } else {
                        rgba(0xecae2e52).into()
                    },
                )
            }
            frame.labels.push((at, area.size.height, hit.text.clone()));
            visible.push(hit);
        }
        frame
    }

    fn patch_down(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut DocCx) {
        let v = &mut self.patch_view;
        let Some(at) = v.offset_at(e.position) else {
            return;
        };
        self.focus.focus(w, cx);
        let p = &self.patch;
        if e.click_count > 1 {
            let row = p.range(p.line_at(at));
            let word = if e.click_count == 2 {
                p.text[row.clone()]
                    .split_word_bound_indices()
                    .find_map(|(i, s)| {
                        let start = row.start + i;
                        (at < start + s.len()).then_some(start..start + s.len())
                    })
            } else {
                None
            };
            v.select(word.unwrap_or(row));
        } else {
            if !e.modifiers.shift {
                v.anchor = at
            }
            v.head = at;
            v.dragging = true;
        }
        cx.notify()
    }
    fn drag_patch(&mut self, at: Point<Pixels>, cx: &mut DocCx) {
        let v = &mut self.patch_view;
        if !v.dragging {
            return;
        }
        let b = v.scroll.bounds();
        let old = v.scroll.offset();
        let limit = v.scroll.max_offset();
        let next = |pos: Pixels, p: Pixels, left: Pixels, right: Pixels, max: Pixels| {
            let delta = if p < left + px(12.) {
                px(ROW)
            } else if p > right - px(12.) {
                -px(ROW)
            } else {
                px(0.)
            };
            (pos + delta).clamp(-max, px(0.))
        };
        let offset = point(
            next(old.x, at.x, b.left(), b.right(), limit.x),
            next(old.y, at.y, b.top(), b.bottom(), limit.y),
        );
        let head = if at.y < b.top() && old.y >= px(0.) {
            0
        } else if at.y > b.bottom() && old.y <= -limit.y {
            self.patch.text.len()
        } else {
            v.offset_at(at).unwrap_or(v.head)
        };
        if offset != old || v.head != head {
            v.head = head;
            v.scroll.set_offset(offset);
            cx.notify()
        }
    }

    pub(super) fn patch_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut DocCx) {
        if self.mode != Mode::Diff || !self.focus.is_focused(w) || self.patch.folded {
            return;
        }
        let k = &e.keystroke;
        let command = if cfg!(target_os = "macos") {
            k.modifiers.platform
        } else {
            k.modifiers.control
        };
        let v = &mut self.patch_view;
        let mut pos = v.scroll.offset();
        let page = v.scroll.bounds().size.height;
        match k.key.as_str() {
            "a" if command => v.select(0..self.patch.text.len()),
            "c" if command && !v.selected().is_empty() => {
                copy_string(self.patch.text[v.selected()].to_owned(), cx)
            }
            "home" => pos.y = px(0.),
            "end" => pos.y = -v.scroll.max_offset().y,
            "up" if command => pos.y = px(0.),
            "down" if command => pos.y = -v.scroll.max_offset().y,
            "up" => pos.y += px(ROW),
            "down" => pos.y -= px(ROW),
            "left" => pos.x += px(40.),
            "right" => pos.x -= px(40.),
            "pageup" => pos.y += page,
            "pagedown" => pos.y -= page,
            "space" => pos.y += if k.modifiers.shift { page } else { -page },
            _ => return,
        }
        if pos != v.scroll.offset() {
            v.scroll.set_offset(pos)
        }
        cx.stop_propagation();
        w.prevent_default();
        cx.notify();
    }

    pub(super) fn patch_body(&self, c: Colors, cx: &DocCx) -> impl IntoElement + use<> {
        let p = &self.patch;
        let scoped = self.scope.is_some();
        let scroll = &self.patch_view.scroll;
        let owner = cx.entity();
        let target = owner.downgrade();
        let self_drag = self.patch_view.dragging;
        let mut pane = col()
            .id("patch-scroll")
            .flex_1()
            .relative()
            .role(gpui::Role::Document)
            .aria_label(tr(if scoped {
                "changes"
            } else {
                "uncommittedChanges"
            }))
            .aria_value(p.text.clone())
            .bg(c.surface)
            .overflow_scroll()
            .track_scroll(scroll);
        // Scoped changes use a single document viewport. The summary and
        // path scroll away with the patch, and the trailing inset is visible
        // only at the end of the file.
        if scoped {
            pane = pane
                .p(px(28.))
                .child(
                    row()
                        .h(px(34.))
                        .flex_none()
                        .bg(c.card)
                        .px(px(12.))
                        .border_b_1()
                        .border_color(c.seam)
                        .child(label(
                            format!("{} · 1 {}", tr("changes"), tr("fileUnit")),
                            ty::CONTROL,
                            c.sub,
                        )),
                )
                .child(
                    action("fold-file-diff", cx, |d, _, _| {
                        d.patch.folded = !d.patch.folded
                    })
                    .tool_label(self.path.clone())
                    .h(px(34.))
                    .flex_none()
                    .px(px(12.))
                    .gap(px(8.))
                    .child(icon(
                        if self.patch.folded {
                            "chevron-right"
                        } else {
                            "chevron-down"
                        },
                        13.,
                        c.sub,
                    ))
                    .child(icon("file-text", 14., c.sub))
                    .child(label(self.path.clone(), ty::CONTROL, c.text).flex_1())
                    .child(
                        label(format!("+{}", self.patch.additions), ty::CONTROL, c.done)
                            .w(px(31.))
                            .text_right(),
                    )
                    .child(
                        label(
                            format!("−{}", self.patch.removals),
                            ty::CONTROL,
                            rgb(0xc36f78).into(),
                        )
                        .w(px(31.))
                        .text_right(),
                    ),
                );
        }
        if !p.folded {
            pane = pane.child(
                div()
                    .flex_none()
                    .min_w_full()
                    .w(px(p.width))
                    .cursor_text()
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::patch_down))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|d, _, _, _| d.patch_view.dragging = false),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|d, _, _, _| d.patch_view.dragging = false),
                    )
                    .child(
                        canvas(
                            move |bounds, w, cx| owner.read(cx).shape_patch(bounds, c, w, cx),
                            move |_, frame, w, cx| {
                                frame.paint(w, cx);
                                let next = target.clone();
                                // Continue receiving moves after crossing the pane edge.
                                w.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                                    if phase == DispatchPhase::Capture && e.dragging() {
                                        let _ =
                                            target.update(cx, |d, cx| d.drag_patch(e.position, cx));
                                    }
                                });
                                if self_drag {
                                    w.on_next_frame(move |w, cx| {
                                        let _ = next.update(cx, |d, cx| {
                                            d.drag_patch(w.mouse_position(), cx)
                                        });
                                    })
                                }
                            },
                        )
                        .h(px(p.height))
                        .w_full(),
                    ),
            );
        }
        pane.scrollbar(scroll, ScrollbarAxis::Both)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn find_text_stays_legible_inside_a_selected_syntax_token() {
        let (text, tabs) = Tabs::expand("a\t甲éz");
        let base = TextStyle {
            color: rgb(0x9200ff).into(),
            ..Default::default()
        };
        let runs = tabs.runs(
            100,
            &base,
            [(100..108, HighlightStyle::default())],
            &(101..107),
            Some(&(102..105)),
        );
        let mut bytes = Vec::new();
        for run in runs {
            bytes.extend(std::iter::repeat_n(run.color, run.len));
        }
        assert_eq!(bytes.len(), text.len());
        let selected = if cfg!(target_os = "linux") {
            gpui::white()
        } else {
            base.color
        };
        assert_eq!(bytes[0], base.color);
        assert_eq!(&bytes[1..4], &[selected; 3]);
        assert_eq!(&bytes[4..7], &[Hsla::from(rgb(0x202023)); 3]);
        assert_eq!(&bytes[7..9], &[selected; 2]);
        assert_eq!(bytes[9], base.color);
    }

    #[test]
    fn tabs_keep_utf8_source_offsets() {
        let raw = "甲\tab\té🙂\tc";
        let (shown, tabs) = Tabs::expand(raw);
        assert_eq!(shown.as_ref(), "甲  ab  é🙂 c");
        for (i, _) in raw.char_indices().chain([(raw.len(), ' ')]) {
            assert!(shown.is_char_boundary(tabs.display(i)));
            assert_eq!(tabs.source(tabs.display(i)), i)
        }
        assert_eq!(cells(raw), cells(&shown));
    }
    #[test]
    fn hunk_boundaries_use_one_origin_for_numbers_text_and_selection() {
        let text = "@@ -1,2 +1,2 @@\n     甲\n-旧\n+新\n@@ -10,2 +10,2 @@\n-订单\t一\n+订单\t二\n";
        let p = Patch::parse(text.into(), false);
        let h = HEADING + ROW * 3.;
        assert_eq!(p.range(0), 0..0);
        assert_eq!(p.line_at(0), 1);
        assert_eq!(&p.text[..], "    甲\n旧\n新\n\n订单\t一\n订单\t二");
        assert_eq!(p.row_at(h - 0.1), 3);
        assert_eq!(p.row_at(h), 4);
        assert_eq!(p.row_at(h + HEADING), 5);
        assert_eq!(&p.text[p.range(5)], "订单\t一");
        assert_eq!(&p.text[p.range(2).start..p.range(3).end], "旧\n新");
        assert_eq!(p.line_at(p.text.find('二').unwrap()), 6);
        assert_eq!(p.line_at(p.text.len()), 6);
        assert_eq!(p.row_at(p.height), 6);
        assert_eq!(p.adjacent(false, 0.), 1);
    }
    #[test]
    fn previous_and_next_follow_scroll_then_wrap() {
        let mut p = Patch::parse(
            "@@ -1 +1 @@\n-旧\n+新\n@@ -12 +12 @@\n-旧\n+新\n@@ -26 +26 @@\n-旧\n+新\n".into(),
            false,
        );
        assert_eq!(p.adjacent(false, 0.), 1);
        assert_eq!(p.adjacent(true, 0.), 2);
        assert_eq!(p.adjacent(true, ROW * 4.), 1);
        assert_eq!(p.adjacent(false, ROW * 4.), 2);
        p.current = Some(2);
        assert_eq!(p.adjacent(false, 0.), 0);
        assert_eq!(p.hunks[0].title.as_ref(), "@@ −1,1 +1,1 @@");
        assert_eq!(header("@@ -0,0 +1 @@"), "@@ −1,0 +1,1 @@");
        assert_eq!(p.text.as_ref(), "旧\n新\n\n旧\n新\n\n旧\n新");
        assert_eq!((p.additions, p.removals), (3, 3));
    }
}
