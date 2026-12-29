//! A pane owns one terminal grid. Keep the control stream and replies in the
//! same order as the PTY bytes, including inline images and shell integration.
use super::*;
use alacritty_terminal::{
    Term,
    event::{Event, EventListener},
    grid::{Dimensions, Scroll},
    index::{Column, Line, Point as GridPoint},
    term::{
        Config,
        cell::{Cell, LineLength},
    },
    vte::ansi::Processor,
};
use std::{cell::RefCell, rc::Rc};

struct DimensionsInCells(Pos);
impl Dimensions for DimensionsInCells {
    fn columns(&self) -> usize {
        self.0.1.into()
    }
    fn screen_lines(&self) -> usize {
        self.0.0.into()
    }
    fn total_lines(&self) -> usize {
        self.screen_lines()
    }
}

#[derive(Clone, Default)]
struct Replies(Rc<RefCell<Vec<u8>>>);
impl EventListener for Replies {
    fn send_event(&self, event: Event) {
        if let Event::PtyWrite(value) = event {
            // The image layer also supports sixel and answers its own queries.
            let reply = if value == "\x1b[?6c" {
                "\x1b[?62;4;9;22c"
            } else {
                &value
            };
            self.0.borrow_mut().extend_from_slice(reply.as_bytes());
        }
    }
}

pub(super) struct Emulator {
    pub screen: Screen,
    processor: Processor,
    replies: Replies,
    pub response: Vec<u8>,
    pub history: links::History,
    selection: Selection,
    primary: Option<Lines>,
    pub cwd: Option<String>,
    pub menu: Option<Vec<suggestions::Item>>,
}

// Same absolute rows as cwd and image anchors. Scrolling only moves the
// viewport, and the text is materialized only when copied.
type Mark = (usize, u16);
#[derive(Default, Clone, Copy)]
enum Selection {
    #[default]
    None,
    All,
    Cells(Mark, Mark),
}

pub(super) fn parser(size: Pos) -> Emulator {
    let replies = Replies::default();
    let config = Config {
        scrolling_history: SCROLLBACK,
        ..Default::default()
    };
    let term = Term::new(config, &DimensionsInCells(size), replies.clone());
    Emulator {
        screen: Screen(term),
        processor: Processor::new(),
        replies,
        response: Vec::new(),
        history: links::History::default(),
        selection: Selection::None,
        primary: None,
        cwd: None,
        menu: None,
    }
}

impl Emulator {
    fn mark(&self, (row, col): Pos) -> Mark {
        // xterm snaps the second cell of a wide glyph to its right edge.
        let spacer = col > 0
            && self
                .screen
                .cell(row, col)
                .is_some_and(|cell| cell.flags.contains(Flags::WIDE_CHAR_SPACER));
        (
            self.history.first.saturating_sub(self.screen.scrollback()) + usize::from(row),
            col + u16::from(spacer),
        )
    }
    pub fn clear_selection(&mut self) {
        self.selection = Selection::None;
    }
    pub fn select_all(&mut self) {
        self.selection = Selection::All;
    }
    pub fn select(&mut self, range: Range<Pos>) {
        self.selection = Selection::Cells(self.mark(range.start), self.mark(range.end))
    }
    pub fn has_anchor(&self) -> bool {
        matches!(self.selection, Selection::Cells(..))
    }
    pub fn is_click(&self, pos: Pos) -> bool {
        matches!(self.selection, Selection::Cells(a,b) if a == b && a == self.mark(pos))
    }
    pub fn extend(&mut self, end: Pos) {
        if let Selection::Cells(start, _) = self.selection {
            self.selection = Selection::Cells(start, self.mark(end))
        }
    }
    fn selected(&self) -> Option<Range<Mark>> {
        let (rows, cols) = self.screen.size();
        let oldest = (
            self.history.first.saturating_sub(self.screen.available()),
            0,
        );
        let newest = (self.history.first + usize::from(rows) - 1, cols);
        match self.selection {
            Selection::None => None,
            Selection::All => Some(oldest..newest),
            Selection::Cells(a, b) => {
                let range = a.min(b).max(oldest)..a.max(b).min(newest);
                (!range.is_empty()).then_some(range)
            }
        }
    }
    pub fn visible_selection(&self) -> Option<Range<Pos>> {
        let range = self.selected()?;
        let (rows, cols) = self.screen.size();
        let top = self.mark((0, 0));
        let start = range.start.max(top);
        let end = range.end.min(self.mark((rows - 1, cols)));
        (start < end).then(|| ((start.0 - top.0) as u16, start.1)..((end.0 - top.0) as u16, end.1))
    }
    pub fn selection_text(&self) -> Option<String> {
        Some(self.screen.copy_range(self.history.first, self.selected()?))
    }
    pub fn metadata(&mut self, body: &[u8]) {
        if let Some(items) = body.strip_prefix(b"633;Cala;") {
            self.menu = Some(suggestions::parse(items));
        } else if let Some(dir) = self.history.osc(self.screen.cursor_position().0, body) {
            self.cwd = Some(dir);
        }
    }
    pub fn process(&mut self, bytes: &[u8]) {
        for part in bytes.chunks(4096) {
            let s = &mut self.screen;
            let previous = s.scrollback();
            let before = s.available();
            // A full history ring evicts as many rows as it adds. Its reading
            // position still moves by the exact number of scrolled lines.
            let pin = before + part.len() >= SCROLLBACK;
            if pin {
                s.set_scrollback(1)
            }
            self.processor.advance(&mut s.0, part);
            if !s.alternate_screen() {
                let added = if pin {
                    s.scrollback().saturating_sub(1)
                } else {
                    s.available().saturating_sub(before)
                };
                self.history.advance(added);
                if pin {
                    s.set_scrollback(if previous == 0 { 0 } else { previous + added });
                }
            }
        }
        self.response.append(&mut self.replies.0.borrow_mut());
    }

    pub fn erase(&mut self, kind: graphics::Clear, layer: &mut graphics::Layer) {
        use graphics::Clear;
        match kind {
            Clear::Reset => {
                self.clear_selection();
                self.primary = None;
                self.history.reset();
                self.processor.advance(&mut self.screen.0, b"\x1bc");
            }
            Clear::Line | Clear::LineEnd => {
                // ZLE writes a space past the margin and erases it. Like xterm
                // EL, an erase of the entire row starts a new logical line.
                // Alacritty stores that wrap flag on the previous row.
                let grid = self.screen.0.grid_mut();
                let point = grid.cursor.point;
                let full = matches!(kind, Clear::Line);
                if (full || point.column == Column(0)) && point.line > grid.topmost_line() {
                    let end = grid.last_column();
                    grid[point.line - 1i32][end].flags.remove(Flags::WRAPLINE);
                }
                self.process(if full { b"\x1b[2K" } else { b"\x1b[K" });
            }
            // xterm's ED 2 erases visible cells in place. Alacritty normally
            // moves them into history, making cleared commands reappear.
            Clear::Visible => self.screen.0.grid_mut().reset_region(..),
            Clear::History => self.processor.advance(&mut self.screen.0, b"\x1b[3J"),
            Clear::Enter if !self.screen.alternate_screen() => {
                self.clear_selection();
                self.primary = Some(self.screen.lines(self.history.first));
                self.screen.0.swap_alt();
            }
            Clear::Alternate if self.screen.alternate_screen() => {
                self.clear_selection();
                self.screen.0.swap_alt();
                if let Some(before) = self.primary.take() {
                    self.reflow(before, layer);
                }
            }
            _ => {}
        }
    }

    pub fn resize(&mut self, rows: u16, cols: u16, layer: &mut graphics::Layer) {
        if self.screen.alternate_screen() {
            // The hidden primary grid is reflowed too. Its new coordinates
            // become available once the full-screen application exits.
            self.screen.set_size(rows, cols);
            self.clear_selection();
        } else {
            // At an interactive prompt ZLE/readline redraw from their previous
            // visual cursor row after SIGWINCH. Joining those rows first can
            // make the subsequent cursor-up erase the last command's output.
            if cols != self.screen.size().1 && self.screen.mode(TermMode::BRACKETED_PASTE) {
                let grid = self.screen.0.grid_mut();
                if grid.cursor.point.column.0 >= usize::from(cols) {
                    grid.cursor.point.column = Column(usize::from(cols) - 1);
                    grid.cursor.input_needs_wrap = false;
                }
                let end = grid.last_column();
                let mut row = grid.cursor.point.line;
                while row > grid.topmost_line()
                    && grid[row - 1i32][end].flags.contains(Flags::WRAPLINE)
                {
                    row -= 1i32;
                    grid[row][end].flags.remove(Flags::WRAPLINE);
                }
            }
            let before = self.screen.lines(self.history.first);
            let saved = self.selected().filter(|_| self.has_anchor()).map(|r| {
                (
                    before.anchor(&self.screen, r.start),
                    before.anchor(&self.screen, r.end),
                )
            });
            self.screen.set_size(rows, cols);
            let after = self.reflow(before, layer);
            if self.has_anchor() {
                self.selection = saved
                    .and_then(|(start, end)| {
                        Some(Selection::Cells(
                            after.position(&self.screen, start)?,
                            after.position(&self.screen, end)?,
                        ))
                    })
                    .unwrap_or_default();
            }
        }
    }

    fn reflow(&mut self, before: Lines, layer: &mut graphics::Layer) -> Lines {
        let first = self.screen.available();
        let after = self.screen.lines(first);
        let remap = |line| {
            let index = before
                .starts
                .partition_point(|&v| v <= line)
                .checked_sub(1)?;
            let i = (index + after.cursor).checked_sub(before.cursor)?;
            after.starts.get(i).copied()
        };
        self.history.reflow(first, remap);
        layer.reflow(remap);
        after
    }

    #[cfg(test)]
    pub fn feed(&mut self, decoder: &mut graphics::Decoder, bytes: &[u8]) {
        for cmd in decoder.parse(bytes) {
            match cmd {
                graphics::Command::Text(data) => self.process(&data),
                graphics::Command::Metadata(data) => self.metadata(&data),
                graphics::Command::Erase(kind) => self.erase(kind, &mut graphics::Layer::default()),
                _ => panic!("unexpected graphics command"),
            }
        }
    }
}

// Shell directory changes and image placements follow logical lines.
// Count from the cursor because a shrink can drop rows at either end.
struct Lines {
    starts: Vec<usize>,
    cursor: usize,
    first: usize,
}

impl Lines {
    // A selection endpoint is a logical line relative to the cursor and an
    // offset in terminal cells. A placeholder before a wide glyph isn't text.
    fn anchor(&self, screen: &Screen, (absolute, column): Mark) -> (isize, usize) {
        let grid = screen.0.grid();
        let index = self.starts.partition_point(|&v| v <= absolute) - 1;
        let cells = &grid[Line(absolute as i32 - self.first as i32)];
        let occupied = cells.line_length().0;
        let last_wide =
            occupied > 0 && cells[Column(occupied - 1)].flags.contains(Flags::WIDE_CHAR);
        let mut offset = usize::from(column).min(occupied + usize::from(last_wide));
        for line in self.starts[index]..absolute {
            offset += self.width(screen, line);
        }
        (index as isize - self.cursor as isize, offset)
    }
    fn width(&self, screen: &Screen, line: usize) -> usize {
        let grid = screen.0.grid();
        let last = &grid[Line(line as i32 - self.first as i32)][grid.last_column()];
        grid.columns() - usize::from(last.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER))
    }
    fn position(&self, screen: &Screen, (relative, mut offset): (isize, usize)) -> Option<Mark> {
        let index = self.cursor.checked_add_signed(relative)?;
        let mut line = *self.starts.get(index)?;
        let end = self
            .starts
            .get(index + 1)
            .copied()
            .unwrap_or(self.first + screen.0.screen_lines());
        while line < end {
            let width = self.width(screen, line);
            if offset <= width {
                return Some((line, offset as u16));
            }
            offset -= width;
            line += 1;
        }
        None
    }
}
pub(super) struct Screen(Term<Replies>);
impl Screen {
    fn lines(&self, first: usize) -> Lines {
        let grid = self.0.grid();
        let oldest = first.saturating_sub(self.available());
        let mut starts = vec![oldest];
        let column = self.0.last_column();
        for line in oldest + 1..first + self.0.screen_lines() {
            let previous = Line((line - 1) as i32 - first as i32);
            if !grid[previous][column].flags.contains(Flags::WRAPLINE) {
                starts.push(line)
            }
        }
        let point = first + usize::from(self.cursor_position().0);
        let cursor = starts.partition_point(|&v| v <= point) - 1;
        Lines {
            starts,
            cursor,
            first,
        }
    }
    pub fn size(&self) -> Pos {
        (self.0.screen_lines() as u16, self.0.columns() as u16)
    }
    pub fn set_size(&mut self, rows: u16, cols: u16) {
        let (old_rows, old_cols) = self.size();
        // A new shell often has blank space below the prompt. Let wrapped
        // output occupy those rows before pushing any of it into history.
        if !self.alternate_screen() && cols < old_cols && self.available() == 0 {
            let mut used = old_rows;
            let cursor = self.cursor_position().0;
            while used > 2
                && used > cursor + 1
                && self.0.grid()[Line(i32::from(used) - 1)].line_length().0 == 0
            {
                used -= 1;
            }
            if used < old_rows && used < rows {
                self.0.resize(DimensionsInCells((used, cols)));
            }
        }
        self.0.resize(DimensionsInCells((rows, cols)))
    }
    pub fn available(&self) -> usize {
        self.0.history_size()
    }
    pub fn scrollback(&self) -> usize {
        self.0.grid().display_offset()
    }
    pub fn set_scrollback(&mut self, back: usize) {
        let amount = back.min(self.available()) as i32 - self.scrollback() as i32;
        if amount != 0 {
            self.0.grid_mut().scroll_display(Scroll::Delta(amount));
        }
    }
    pub fn mode(&self, mode: TermMode) -> bool {
        self.0.mode().intersects(mode)
    }
    pub fn alternate_screen(&self) -> bool {
        self.mode(TermMode::ALT_SCREEN)
    }
    pub fn cursor_position(&self) -> Pos {
        let p = self.0.grid().cursor.point;
        (p.line.0 as u16, p.column.0 as u16)
    }
    fn point(&self, y: u16, x: u16) -> GridPoint {
        GridPoint::new(
            Line(i32::from(y) - self.scrollback() as i32),
            Column(x.into()),
        )
    }
    pub fn cell(&self, y: u16, x: u16) -> Option<&Cell> {
        (usize::from(x) < self.0.columns() && usize::from(y) < self.0.screen_lines())
            .then(|| &self.0.grid()[self.point(y, x)])
    }
    pub fn row_wrapped(&self, y: u16) -> bool {
        self.0.grid()[self.point(y, self.size().1 - 1)]
            .flags
            .contains(Flags::WRAPLINE)
    }
    fn copy_range(&self, first: usize, range: Range<Mark>) -> String {
        // xterm joins hard lines, including a selection ending at column
        // zero or part way through an empty row. Soft wraps add no newline.
        let grid = self.0.grid();
        let mut result = String::new();
        for row in range.start.0..=range.end.0 {
            let y = Line(row as i32 - first as i32);
            if row != range.start.0
                && !grid[y - 1i32][grid.last_column()]
                    .flags
                    .contains(Flags::WRAPLINE)
            {
                result.push('\n');
            }
            let line = &grid[y];
            let start = if row == range.start.0 {
                usize::from(range.start.1)
            } else {
                0
            };
            let mut end = line.line_length().0;
            if row == range.end.0 {
                end = end.min(usize::from(range.end.1));
            }
            for column in start..end {
                let cell = &line[Column(column)];
                if !cell
                    .flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                {
                    append_cell(&mut result, cell);
                }
            }
        }
        if result.contains('\u{a0}') {
            return result.replace('\u{a0}', " ");
        }
        result
    }
    #[cfg(test)]
    pub fn contents_between(&self, y: u16, x: u16, last: u16, end: u16) -> String {
        self.copy_range(
            self.scrollback(),
            (usize::from(y), x)..(usize::from(last), end),
        )
    }
    #[cfg(test)]
    pub fn contents(&self) -> String {
        let (rows, cols) = self.size();
        self.contents_between(0, 0, rows - 1, cols)
            .trim_end_matches('\n')
            .to_owned()
    }
}

pub(super) fn append_cell(text: &mut String, cell: &Cell) {
    text.push(if cell.c == '\t' { ' ' } else { cell.c });
    if let Some(marks) = cell.zerowidth() {
        text.extend(marks);
    }
}
