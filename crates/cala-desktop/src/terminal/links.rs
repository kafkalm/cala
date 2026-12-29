//! Resolve a terminal reference against the directory at the corresponding
//! prompt, not the current process directory. Rows and columns are PTY cells.
use super::*;
use crate::links::{FileLink, absolute, file, workspace};
use regex::Regex;
use std::sync::LazyLock;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Target {
    Web(String),
    File(FileLink),
}

fn target(text: &str, cwd: &str, home: &str) -> Option<Target> {
    static LOCAL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^(?:localhost|127\.0\.0\.1|\[::1\]):[0-9]+").unwrap());
    static LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r":([0-9]+)(?::[0-9]+)?$").unwrap());
    static FILE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)/|\.[a-z][\w-]*(?:#L\d+)?$|^(?:Makefile|Dockerfile|README|LICENSE)$")
            .unwrap()
    });
    if LOCAL.is_match(text) {
        return target(&format!("http://{text}"), cwd, home);
    }
    if text
        .get(..7)
        .is_some_and(|s| s.eq_ignore_ascii_case("http://"))
        || text
            .get(..8)
            .is_some_and(|s| s.eq_ignore_ascii_case("https://"))
    {
        let url = url::Url::parse(text).ok()?;
        return url.has_host().then(|| Target::Web(url.into()));
    }
    let mut path = LINE
        .replace(text, "#L$1")
        .replace("\\ ", " ")
        .replace('\\', "/");
    if let Some(suffix) = path.strip_prefix("~/") {
        if home.is_empty() {
            return None;
        }
        path = format!("{}/{suffix}", home.trim_end_matches('/'))
    }
    if !absolute(&path) && !path.starts_with("file:///") {
        if cwd.is_empty()
            || !FILE.is_match(&path)
            || path.split_once(':').is_some_and(|(a, _)| !a.contains('/'))
        {
            return None;
        }
        path = format!("{}/{path}", cwd.trim_end_matches('/'))
    }
    let mut result = file(&path, "")?;
    if !absolute(&result.path) {
        return None;
    }
    let mut parts = Vec::new();
    for part in result.path.split('/') {
        match part {
            "" | "." => (),
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    result.path = format!(
        "{}{}",
        if result.path.starts_with('/') {
            "/"
        } else {
            ""
        },
        parts.join("/")
    );
    Some(Target::File(result))
}

fn token(text: &str, byte: usize, cwd: &str, home: &str) -> Option<(Range<usize>, Target)> {
    static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#""([^"\r\n]+)"|'([^'\r\n]+)'|(?:\\ |[^\s"'<>\x60])+"#).unwrap()
    });
    static PREFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:\w+|--[\w-]+)=").unwrap());
    let part = TOKEN
        .captures_iter(text)
        .find(|m| m.get(0).is_some_and(|s| s.range().contains(&byte)))?;
    let quoted = part.get(1).or_else(|| part.get(2));
    let full = quoted.unwrap_or_else(|| part.get(0).unwrap());
    let mut raw = full.as_str();
    if quoted.is_none() {
        if let Some((_, v)) = raw.split_once('：')
            && ["http://", "https://", "localhost:", "/"]
                .iter()
                .any(|a| v.starts_with(a))
        {
            raw = v
        }
        raw = raw.trim_start_matches(['(', '[', '{', '，', '。']);
        if let Some(prefix) = PREFIX.find(raw) {
            raw = &raw[prefix.end()..]
        }
    }
    let start = full.end() - raw.len();
    raw = raw.trim_end_matches([
        '.', ',', ';', ':', '!', '?', '，', '。', '；', '：', '！', '？',
    ]);
    for (l, r) in [('(', ')'), ('[', ']'), ('{', '}')] {
        let n = raw
            .matches(r)
            .count()
            .saturating_sub(raw.matches(l).count());
        for _ in 0..n {
            if let Some(shorter) = raw.strip_suffix(r) {
                raw = shorter
            } else {
                break;
            }
        }
    }
    let span = start..start + raw.len();
    if !span.contains(&byte) {
        return None;
    }
    Some((span, target(raw, cwd, home)?))
}
#[derive(Default)]
pub(super) struct History {
    pub first: usize,
    dirs: BTreeMap<usize, String>,
    default_dir: String,
}
impl History {
    pub(super) fn start(&mut self, cwd: &str) {
        self.default_dir = cwd.to_owned()
    }
    pub(super) fn advance(&mut self, amount: usize) {
        self.first += amount;
        let earliest = self.first.saturating_sub(SCROLLBACK);
        while self
            .dirs
            .first_key_value()
            .is_some_and(|(&i, _)| i < earliest)
        {
            self.default_dir = self.dirs.pop_first().unwrap().1;
        }
    }
    pub(super) fn reflow(&mut self, first: usize, remap: impl Fn(usize) -> Option<usize>) {
        self.first = first;
        for (line, dir) in std::mem::take(&mut self.dirs) {
            if let Some(row) = remap(line) {
                self.dirs.insert(row, dir);
            } else if self.dirs.is_empty() {
                self.default_dir = dir;
            }
        }
    }
    pub(super) fn reset(&mut self) {
        let default_dir = self.cwd(usize::MAX).to_owned();
        *self = Self {
            default_dir,
            ..Self::default()
        }
    }
    pub(super) fn cwd(&self, row: usize) -> &str {
        self.dirs
            .range(..=row)
            .next_back()
            .map_or(&self.default_dir, |(_, v)| v)
    }
    pub(super) fn osc(&mut self, y: u16, body: &[u8]) -> Option<String> {
        let line = self.first + usize::from(y);
        let dir = if let Some(path) = body.strip_prefix(b"7;") {
            let url = url::Url::parse(&String::from_utf8_lossy(path)).ok()?;
            if url.scheme() != "file" {
                return None;
            }
            percent_encoding::percent_decode_str(url.path())
                .decode_utf8()
                .ok()?
                .to_string()
        } else {
            String::from_utf8_lossy(body.strip_prefix(b"1337;CurrentDir=")?).into_owned()
        };
        if !absolute(&dir) {
            return None;
        }
        if self.cwd(line) != dir {
            self.dirs.insert(line, dir.clone());
        }
        Some(dir)
    }
    pub(super) fn locate(
        &self,
        screen: &Screen,
        pos: Pos,
        home: &str,
    ) -> Option<(Range<Pos>, Target)> {
        let (row, column) = pos;
        let (rows, cols) = screen.size();
        let first = self.first.saturating_sub(screen.scrollback());
        let cwd = self.cwd(if screen.alternate_screen() {
            usize::MAX
        } else {
            first + usize::from(row)
        });
        // OSC 8 belongs to each linked cell. Use its current position
        // after splitting or reflowing a pane.
        if let Some(url) = screen.cell(row, column)?.hyperlink() {
            let total = usize::from(rows) * usize::from(cols);
            let at = usize::from(row) * usize::from(cols) + usize::from(column);
            let pos = |i| {
                (
                    (i / usize::from(cols)) as u16,
                    (i % usize::from(cols)) as u16,
                )
            };
            let same = |i| {
                let (r, c) = pos(i);
                screen.cell(r, c).and_then(|v| v.hyperlink()).as_ref() == Some(&url)
            };
            let (mut a, mut b) = (at, at + 1);
            while a > 0 && same(a - 1) {
                a -= 1
            }
            while b < total && same(b) {
                b += 1
            }
            return Some((pos(a)..pos(b), target(url.uri(), cwd, home)?));
        }
        let mut top = row;
        while top > 0 && screen.row_wrapped(top - 1) {
            top -= 1;
            if (row - top) as usize * cols as usize >= 8192 {
                return None;
            }
        }
        let mut text = String::new();
        let mut offsets = Vec::new();
        let mut hit = None;
        for y in top..rows {
            if y > top && !screen.row_wrapped(y - 1) || (y - top) as usize * cols as usize >= 8192 {
                break;
            }
            for x in 0..cols {
                let cell = screen.cell(y, x)?;
                if cell
                    .flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                {
                    continue;
                }
                if y == row
                    && (x == column || cell.flags.intersects(Flags::WIDE_CHAR) && x + 1 == column)
                {
                    hit = Some(text.len())
                }
                append_cell(&mut text, cell);
                let end = (y, x + 1 + cell.flags.intersects(Flags::WIDE_CHAR) as u16);
                offsets.resize(text.len(), ((y, x), end));
            }
        }
        let (span, target) = token(&text, hit?, cwd, home)?;
        Some((offsets[span.start].0..offsets[span.end - 1].1, target))
    }
}

impl Shell {
    fn locate(&self, pos: Pos) -> Option<(Range<Pos>, Target)> {
        self.parser
            .history
            .locate(&self.parser.screen, pos, self.session.s("home"))
    }
    pub(super) fn hover_link(&mut self, e: &MouseMoveEvent, cx: &mut ShellCx) {
        let pos = self.point_cell(e.position);
        if self.hover_cell == Some(pos) && !e.modifiers.shift {
            return;
        }
        self.hover_cell = (!e.modifiers.shift).then_some(pos);
        let linked = if e.modifiers.shift || self.parser.screen.mode(TermMode::MOUSE_MODE) {
            None
        } else {
            self.locate(pos).map(|r| r.0)
        };
        if linked != self.hover_link {
            self.hover_link = linked;
            cx.notify()
        }
    }
    pub(super) fn point_cell(&self, p: Point<Pixels>) -> Pos {
        let delta = p - self.bounds.origin;
        (
            (f32::from(delta.y) / H) as u16,
            (f32::from(delta.x) / self.graphics.cell) as u16,
        )
    }
    pub(super) fn clear_link(&mut self, cx: &mut ShellCx) {
        self.pending_link = None;
        if self.phase == Phase::Ready && !self.status.is_empty() {
            self.status.clear();
            cx.notify()
        }
    }
    pub(super) fn up(&mut self, e: &MouseUpEvent, w: &mut Window, cx: &mut ShellCx) {
        if !self.parser.has_anchor() {
            self.mouse_event(0, e.position, true, e.modifiers);
            return;
        }
        if e.modifiers.shift || !self.parser.is_click(self.pos(e.position)) {
            return;
        }
        let Some((_, target)) = self.locate(self.point_cell(e.position)) else {
            return;
        };
        self.clear_link(cx);
        match target {
            Target::Web(url) => cx.open_url(&url),
            Target::File(link) if self.task.is_empty() => {
                let path = std::path::Path::new(&link.path);
                let metadata = match path.metadata() {
                    Ok(m) => m,
                    Err(e) => {
                        self.status = format!("{} · {e}", link.path);
                        cx.notify();
                        return;
                    }
                };
                let executable = matches!(
                    path.extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase()
                        .as_str(),
                    "app" | "command" | "exe" | "bat" | "cmd" | "sh"
                );
                #[cfg(unix)]
                let executable = executable || {
                    use std::os::unix::fs::PermissionsExt;
                    metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
                };
                if executable {
                    cx.reveal_path(path)
                } else {
                    cx.open_with_system(path)
                }
            }
            Target::File(mut link) => {
                let Some(parent) = self.owner.upgrade().map(|v| v.read(cx).parent.clone()) else {
                    return;
                };
                let root = parent.upgrade();
                let Some(app) = root.as_ref().map(|v| v.read(cx)) else {
                    return;
                };
                let Some(ch) = app.chat.as_ref().filter(|ch| ch.id == self.task) else {
                    return;
                };
                let checkout = ch.paths.read(cx).root.clone();
                if let Some(v) = app.explorer() {
                    link.path = workspace(&link.path, &v.root)
                }
                let core = self.core.clone();
                let task = self.task.clone();
                let svg = cx.svg_renderer();
                let read = cx.background_spawn(async move {
                    link.path = checkout.resolve(&core, &task, &link.path);
                    document::Content::read(&core, &task, &link.path, None, false, svg)
                        .map(|content| (link, content))
                });
                // Only the most recent click in a still-focused terminal may
                // switch tabs. Typing or leaving the pane cancels the switch.
                self.pending_link = Some(cx.spawn_in(w, async move |weak, cx| {
                    let result = read.await;
                    let _ = weak.update_in(cx, |s, w, cx| {
                        if !s.focus.is_focused(w) {
                            return;
                        }
                        match result {
                            Ok((link, content)) => {
                                let _ = parent.update(cx, |a, cx| {
                                    if a.tools_visible()
                                        && a.chat.as_ref().is_some_and(|ch| ch.id == s.task)
                                    {
                                        a.show_link(link, Ok(content), None, w, cx)
                                    }
                                });
                            }
                            Err(err)
                                if s.phase == Phase::Ready
                                    && err.to_string() != "File not found" =>
                            {
                                s.status = err.to_string();
                                cx.notify();
                            }
                            _ => (),
                        }
                    });
                }));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    fn local(path: &str, line: usize) -> Target {
        Target::File(FileLink {
            path: path.to_string(),
            line,
            end: None,
        })
    }
    #[test]
    fn references_across_wrapping_prompts_and_osc8() {
        let mut p = parser((10, 32));
        p.history.start("/work");
        let mut d = graphics::Decoder::default();
        let url = "https://example.org/long/path?a=1&b=2";
        for piece in [
            format!("中文 ({url}).\r\nsrc/a.ts:42:9\r\n"),
            "\x1b]1337;CurrentDir=/work/sub\x07\"my file.md\"\r\n".into(),
            "\x1b]7;file:///work/new%20dir\x07../README.md ~/x.txt\r\nlocalhost:3000/test".into(),
            "\r\n\x1b]8;;file:///work/test.ts#L7\x07source\x1b]8;;\x07\r\n地址：https://example.org/。".into(),
        ]{for bytes in piece.as_bytes().chunks(3){p.feed(&mut d,bytes)}}
        let locate = |r, c| p.history.locate(&p.screen, (r, c), "/Users/me").unwrap().1;
        assert_eq!(p.cwd.as_deref(), Some("/work/new dir"));
        assert_eq!(locate(1, 0), Target::Web(url.into()));
        assert_eq!(locate(2, 2), local("/work/src/a.ts", 42));
        assert_eq!(locate(3, 2), local("/work/sub/my file.md", 0));
        assert_eq!(locate(4, 2), local("/work/README.md", 0));
        assert_eq!(locate(4, 14), local("/Users/me/x.txt", 0));
        assert_eq!(
            locate(5, 3),
            Target::Web("http://localhost:3000/test".into())
        );
        assert_eq!(locate(6, 1), local("/work/test.ts", 7));
        assert_eq!(locate(7, 8), Target::Web("https://example.org/".into()));
    }
    #[test]
    fn cwd_tracks_wrapped_rows_and_alternate_screen() {
        let mut p = parser((8, 56));
        let mut decoder = graphics::Decoder::default();
        let mut layer = graphics::Layer::default();
        for part in b"\x1b]7;file:///work/a\x07src/checkout-long-path-to-file.rs\r\n\x1b]7;file:///work/b\x07two.rs".chunks(3) {
            p.feed(&mut decoder, part);
        }
        let check = |p: &Emulator, row| {
            let lookup = |r| p.history.locate(&p.screen, (r, 2), "").unwrap().1;
            assert_eq!(
                lookup(row - 1),
                local("/work/a/src/checkout-long-path-to-file.rs", 0)
            );
            assert_eq!(lookup(row), local("/work/b/two.rs", 0));
        };
        check(&p, 1);
        p.resize(8, 22, &mut layer);
        check(&p, 2);
        p.feed(&mut decoder, b"\x1b[?1049h\x1b[H\x1b[2Jtemporary");
        assert!(p.screen.alternate_screen());
        p.resize(8, 56, &mut layer);
        p.feed(&mut decoder, b"\x1b[?1049l");
        check(&p, 1);
        assert_eq!(p.screen.scrollback(), 0);
    }

    #[test]
    fn erase_display_preserves_only_prior_history() {
        let mut p = parser((4, 32));
        let mut decoder = graphics::Decoder::default();
        p.process(b"history\r\nold\r\nold\r\nold\r\nold");
        p.feed(&mut decoder, b"\x1b[2J\x1b[Hnew");
        assert_eq!(p.screen.available(), 1);
        assert_eq!(p.screen.contents(), "new");
        p.screen.set_scrollback(1);
        assert_eq!(p.screen.contents(), "history\nnew");
        p.feed(&mut decoder, b"\x1b[3J\x1b[2J\x1b[H001\r\n002");
        assert_eq!(p.screen.available(), 0);
        assert_eq!(p.screen.contents(), "001\n002");
    }

    #[test]
    fn terminal_retains_prompt_and_view_after_scrollback_overflows() {
        let mut p = parser((10, 32));
        p.history.start("/work");
        p.process(&b"some log\r\n".repeat(5100));
        assert_eq!(p.history.first, 5091);
        p.feed(
            &mut graphics::Decoder::default(),
            b"\x1b]1337;CurrentDir=/work/sub\x07one.rs\r\n\x1b]7;file:///work\x07two.rs\r\n",
        );
        p.process(&b"...\r\n".repeat(38));
        p.screen.set_scrollback(40);
        p.process(&b"other line\r\n".repeat(10));
        assert_eq!(p.screen.scrollback(), 50);
        let locate = |r| p.history.locate(&p.screen, (r, 1), "").unwrap().1;
        assert_eq!(locate(9), local("/work/sub/one.rs", 0));
        p.screen.set_scrollback(49);
        assert_eq!(
            p.history.locate(&p.screen, (9, 2), "").unwrap().1,
            local("/work/two.rs", 0)
        );
    }
}
