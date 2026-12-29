//! Terminal images share the PTY's scrolling coordinate system. A pane
//! owns its decoded pixels and releases the Metal textures on eviction.
use super::*;
use std::{sync::Arc, time::Instant};
mod decode;
mod sixel;
pub(super) use decode::Decoder;

const LIMIT: usize = 32 * 1024 * 1024;
#[derive(Default, Clone)]
pub(super) struct Fields(HashMap<String, String>);
impl Fields {
    fn parse(s: &[u8], sep: char) -> Option<Self> {
        let mut fields = HashMap::new();
        for pair in std::str::from_utf8(s).ok()?.split(sep) {
            if let Some((k, v)) = pair.split_once('=') {
                fields.insert(k.to_string(), v.to_string());
            }
        }
        Some(Self(fields))
    }
    fn get(&self, k: &str) -> &str {
        self.0.get(k).map(String::as_str).unwrap_or_default()
    }
    fn uint(&self, k: &str) -> u32 {
        self.get(k).parse().unwrap_or(0)
    }
    fn size(&self, k: &str, cell: f32, count: u16) -> f32 {
        let s = self.get(k);
        let (n, scale) = if let Some(v) = s.strip_suffix('%') {
            (v, cell * count as f32 / 100.)
        } else if let Some(v) = s.strip_suffix("px") {
            (v, 1.)
        } else {
            (s, cell)
        };
        n.parse::<f32>().unwrap_or(0.) * scale
    }
}
pub(super) struct Picture {
    image: Arc<RenderImage>,
    bytes: usize,
    width: f32,
    height: f32,
    times: Vec<u64>,
    source: Option<Arc<decode::Source>>,
}
impl Picture {
    fn frame(&self, start: Instant, motion: bool) -> (usize, Option<Duration>) {
        if self.times.len() < 2 || !motion {
            return (0, None);
        }
        let t = start.elapsed().as_millis() as u64 % self.times.last().unwrap();
        let index = self.times.partition_point(|v| *v <= t);
        (index, Some(Duration::from_millis(self.times[index] - t)))
    }
}
#[derive(Clone, Copy)]
pub(super) enum Clear {
    Reset,
    Line,
    LineEnd,
    Visible,
    History,
    Enter,
    Alternate,
}
pub(super) enum Command {
    Text(Vec<u8>),
    Metadata(Vec<u8>),
    Erase(Clear),
    Inline(Fields, Picture),
    Kitty(Fields, Option<Picture>),
    Sixel(Picture),
}
struct Asset {
    id: Option<u32>,
    picture: Picture,
    places: Vec<Place>,
}
struct Place {
    alt: bool,
    line: usize,
    x: f32,
    dy: f32,
    width: f32,
    height: f32,
    id: u32,
    z: i32,
    start: Instant,
}
impl Place {
    fn last(&self) -> usize {
        self.line + ((self.dy + self.height) / H).ceil() as usize - 1
    }
    fn visible(&self, alt: bool, top: usize, rows: u16) -> bool {
        self.alt == alt && self.last() >= top && self.line < top + rows as usize
    }
}
#[derive(Default)]
pub(super) struct Layer {
    pub(super) cell: f32,
    assets: Vec<Asset>,
    pub(super) bytes: usize,
    repaint: Option<Instant>,
}
impl Layer {
    pub(super) fn count(&self) -> usize {
        self.assets.iter().map(|a| a.places.len()).sum()
    }
    pub(super) fn release(&mut self, cx: &mut App) {
        for asset in self.assets.drain(..) {
            cx.drop_image(asset.picture.image, None)
        }
        self.bytes = 0;
        self.repaint = None
    }
    fn drop_if(&mut self, mut test: impl FnMut(&mut Asset) -> bool, cx: &mut App) {
        self.assets.retain_mut(|a| {
            if !test(a) {
                return true;
            }
            self.bytes -= a.picture.bytes;
            cx.drop_image(a.picture.image.clone(), None);
            false
        })
    }
    fn add(&mut self, picture: Picture, id: Option<u32>, cx: &mut App) -> usize {
        if id.is_some() {
            self.drop_if(|a| a.id == id, cx)
        }
        while self.bytes + picture.bytes > LIMIT || self.assets.len() >= 256 {
            let old = self.assets.remove(0).picture;
            self.bytes -= old.bytes;
            cx.drop_image(old.image, None)
        }
        self.bytes += picture.bytes;
        self.assets.push(Asset {
            id,
            picture,
            places: Vec::new(),
        });
        self.assets.len() - 1
    }
    pub(super) fn reflow(&mut self, remap: impl Fn(usize) -> Option<usize>) {
        for asset in &mut self.assets {
            asset.places.retain_mut(|p| {
                if p.alt {
                    return true;
                }
                let Some(line) = remap(p.line) else {
                    return false;
                };
                p.line = line;
                true
            })
        }
    }
    fn clear(&mut self, kind: Clear, p: &mut Emulator, cx: &mut App) {
        p.erase(kind, self);
        if matches!(kind, Clear::Enter | Clear::Line | Clear::LineEnd) {
            return;
        }
        let alt = p.screen.alternate_screen();
        let first = p.history.first;
        let rows = p.screen.size().0;
        if matches!(kind, Clear::Reset) {
            self.release(cx);
            return;
        }
        self.drop_if(
            |a| {
                a.places.retain(|v| !match kind {
                    Clear::Visible => v.visible(alt, first, rows),
                    Clear::History => !v.alt && v.last() < first,
                    Clear::Alternate => v.alt,
                    _ => unreachable!(),
                });
                a.places.is_empty() && a.id.is_none()
            },
            cx,
        );
    }
    fn delete(&mut self, args: &Fields, p: &Emulator, cx: &mut App) {
        let alt = p.screen.alternate_screen();
        let top = p.history.first;
        let rows = p.screen.size().0;
        let kind = args.get("d").bytes().next().unwrap_or(b'a');
        let id = args.uint("i");
        let (cy, cx0) = p.screen.cursor_position();
        let cell = self.cell;
        self.drop_if(
            |a| {
                let Some(image) = a.id else { return false };
                let mut affected = kind.eq_ignore_ascii_case(&b'i') && image == id;
                a.places.retain(|v| {
                    if v.alt != alt {
                        return true;
                    }
                    let on_screen = v.visible(alt, top, rows);
                    let hit = |x: usize, y: usize| {
                        x as f32 * cell + cell > v.x
                            && (x as f32) * cell < v.x + v.width
                            && v.line <= top + y
                            && v.last() >= top + y
                    };
                    let remove = match kind.to_ascii_lowercase() {
                        b'i' => id == image && (args.uint("p") == 0 || args.uint("p") == v.id),
                        b'a' => on_screen,
                        b'c' => hit(cx0 as usize, cy as usize),
                        b'p' => hit(
                            args.uint("x").saturating_sub(1) as usize,
                            args.uint("y").saturating_sub(1) as usize,
                        ),
                        b'z' => on_screen && args.get("z").parse().unwrap_or(0) == v.z,
                        _ => false,
                    };
                    affected |= remove;
                    !remove
                });
                kind.is_ascii_uppercase() && affected && a.places.is_empty()
            },
            cx,
        )
    }
    fn place(&mut self, index: usize, args: &Fields, mode: Mode, p: &mut Emulator) -> bool {
        let asset = &mut self.assets[index];
        let (rows, cols) = p.screen.size();
        let (y, x) = p.screen.cursor_position();
        let (w, h) = (asset.picture.width, asset.picture.height);
        let (width, height) = match mode {
            Mode::Sixel => (w, h),
            Mode::Inline => {
                let width = args.size("width", self.cell, cols);
                let height = args.size("height", H, rows);
                let scale = if width > 0. {
                    width / w
                } else if height > 0. {
                    height / h
                } else {
                    1f32.min(cols as f32 * self.cell / w)
                        .min(rows.saturating_sub(1) as f32 * H / h)
                };
                (
                    (w * scale).floor(),
                    if height > 0. && args.get("preserveAspectRatio") == "0" {
                        height
                    } else {
                        (h * scale).floor()
                    },
                )
            }
            Mode::Kitty => {
                let width = args.uint("c") as f32 * self.cell;
                let height = args.uint("r") as f32 * H;
                match (width > 0., height > 0.) {
                    (true, true) => (width, height),
                    (true, false) => (width, width * h / w),
                    (false, true) => (height * w / h, height),
                    _ => (w, h),
                }
            }
        };
        if !(width >= 1. && height >= 1. && width * height <= 4096. * 4096.) {
            return false;
        }
        let id = args.uint("p");
        if id != 0 {
            asset.places.retain(|v| v.id != id)
        }
        let alt = p.screen.alternate_screen();
        asset.places.push(Place {
            alt,
            line: p.history.first + y as usize,
            x: x as f32 * self.cell + args.uint("X") as f32,
            dy: args.uint("Y") as f32,
            width,
            height,
            id,
            z: args.get("z").parse().unwrap_or(0),
            start: Instant::now(),
        });
        if args.uint("C") != 1 {
            let newlines = ((height / H).ceil() as usize).saturating_sub(1);
            if newlines > 0 {
                p.process(&vec![b'\n'; newlines])
            }
            if !matches!(mode, Mode::Sixel) {
                p.process(format!("\x1b[{}C", (width / self.cell).ceil() as u16).as_bytes())
            }
        }
        true
    }
    fn kitty(&mut self, args: Fields, picture: Option<Picture>, p: &mut Emulator, cx: &mut App) {
        let id = args.uint("i");
        let a = args.get("a");
        if a == "d" {
            self.delete(&args, p, cx);
            return;
        }
        let success = match a {
            "q" => picture.is_some(),
            "p" => self
                .assets
                .iter()
                .position(|v| v.id == Some(id))
                .is_some_and(|mut index| {
                    if let Some(full) = picture {
                        let placements = std::mem::take(&mut self.assets[index].places);
                        index = self.add(full, Some(id), cx);
                        self.assets[index].places = placements;
                    }
                    self.place(index, &args, Mode::Kitty, p)
                }),
            "" | "t" | "T" => picture.is_some_and(|picture| {
                let index = self.add(picture, (id > 0).then_some(id), cx);
                a != "T" || self.place(index, &args, Mode::Kitty, p)
            }),
            _ => false,
        };
        if id == 0 || args.uint("q") >= 2 || success && args.uint("q") == 1 {
            return;
        }
        let mut reply = format!("\x1b_Gi={id}");
        if args.uint("p") > 0 {
            reply.push_str(&format!(",p={}", args.uint("p")))
        }
        reply.push_str(if success {
            ";OK\x1b\\"
        } else {
            ";EINVAL:invalid image or placement\x1b\\"
        });
        p.response.extend_from_slice(reply.as_bytes())
    }
    pub(super) fn consume(&mut self, parts: Vec<Command>, p: &mut Emulator, cx: &mut App) {
        for part in parts {
            match part {
                Command::Text(text) => p.process(&text),
                Command::Metadata(body) => p.metadata(&body),
                Command::Erase(kind) => self.clear(kind, p, cx),
                Command::Kitty(args, picture) => self.kitty(args, picture, p, cx),
                Command::Inline(args, picture) => {
                    let i = self.add(picture, None, cx);
                    self.place(i, &args, Mode::Inline, p);
                }
                Command::Sixel(picture) => {
                    let i = self.add(picture, None, cx);
                    self.place(i, &Fields::default(), Mode::Sixel, p);
                }
            }
        }
        self.trim(p, cx)
    }
    pub(super) fn trim(&mut self, p: &Emulator, cx: &mut App) {
        let oldest = p.history.first.saturating_sub(SCROLLBACK);
        self.drop_if(
            |a| {
                a.places.retain(|v| v.alt || v.last() >= oldest);
                a.id.is_none() && a.places.is_empty()
            },
            cx,
        )
    }
    pub(super) fn paint(
        &mut self,
        behind: bool,
        p: &Emulator,
        bounds: Bounds<Pixels>,
        w: &mut Window,
        cx: &mut ShellCx,
    ) {
        if self.assets.is_empty() {
            return;
        }
        let alt = p.screen.alternate_screen();
        let top = p.history.first.saturating_sub(p.screen.scrollback());
        let rows = p.screen.size().0;
        let mut shown = Vec::new();
        for a in &self.assets {
            for v in &a.places {
                if (v.z < 0) == behind && v.visible(alt, top, rows) {
                    shown.push((v, a))
                }
            }
        }
        shown.sort_by_key(|(v, a)| (v.z, a.id));
        let mut next = None::<Duration>;
        for (v, a) in shown {
            let origin =
                bounds.origin + point(px(v.x), px((v.line as i64 - top as i64) as f32 * H + v.dy));
            let rect = Bounds::new(origin, size(px(v.width), px(v.height)));
            let (frame, delay) = a.picture.frame(v.start, !cx.reduce_motion());
            let _ = w.paint_image(
                rect,
                rect,
                Corners::default(),
                a.picture.image.clone(),
                frame,
                false,
            );
            if let Some(d) = delay {
                next = Some(next.map_or(d, |n| n.min(d)))
            }
        }
        if let Some(delay) = next
            && w.is_visible()
        {
            let due = Instant::now() + delay;
            if self.repaint.is_some_and(|at| at <= due) {
                return;
            }
            self.repaint = Some(due);
            cx.spawn(async move |weak, cx| {
                cx.background_executor().timer(delay).await;
                let _ = weak.update(cx, |s, cx| {
                    if s.graphics.repaint == Some(due) {
                        s.graphics.repaint = None;
                        cx.notify()
                    }
                });
            })
            .detach();
        }
    }
}
enum Mode {
    Inline,
    Kitty,
    Sixel,
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn kitty_keeps_a_split_command_in_order() {
        let stream=b"\x1b[31mA\x1b_Ga=T,f=24,i=42,C=1,s=3,v=1,q=2,m=1;AQID\x1b\\\x1b_Gm=0,q=2;BAUGBwgJ\x1b\\Z";
        for n in 1..=stream.len() {
            let mut d = Decoder::default();
            let mut plain = Vec::new();
            let mut found = 0;
            for chunk in stream.chunks(n) {
                for command in d.parse(chunk) {
                    match command {
                        Command::Text(data) => plain.extend_from_slice(&data),
                        Command::Kitty(args, Some(picture)) => {
                            assert_eq!(plain, b"\x1b[31mA");
                            assert_eq!(args.uint("i"), 42);
                            assert_eq!(args.uint("C"), 1);
                            assert_eq!(
                                picture.image.as_bytes(0).unwrap(),
                                [3, 2, 1, 255, 6, 5, 4, 255, 9, 8, 7, 255]
                            );
                            found += 1
                        }
                        _ => panic!("unexpected graphic"),
                    }
                }
            }
            assert_eq!(plain, b"\x1b[31mAZ");
            assert_eq!(found, 1)
        }
    }
    #[test]
    fn ignore_malformed_image_preserve_osc_and_cursor_report() {
        let mut d = Decoder::default();
        let mut p = parser((8, 32));
        p.feed(
            &mut d,
            b"\x1b]1337;CurrentDir=/tmp\x07\x1b]1337;File=inline=1:bad!\x07ok\x1b[6n\x1b[c",
        );
        assert_eq!(p.response, b"\x1b[1;3R\x1b[?62;4;9;22c");
        assert_eq!(p.cwd.as_deref(), Some("/tmp"));
        assert_eq!(p.screen.contents(), "ok");
    }
    #[test]
    fn sixel_planes_repetition_and_hls() {
        let img = sixel::decode(b"#1;2;100;0;0!5@$#2;1;0;50;100!5A-!3~").unwrap();
        assert_eq!(img.dimensions(), (5, 12));
        assert_eq!(img.get_pixel(4, 0).0, [255, 0, 0, 255]);
        assert_eq!(img.get_pixel(4, 1).0, [0, 0, 255, 255]);
        assert_eq!(img.get_pixel(0, 2).0, [0; 4]);
        assert_eq!(img.get_pixel(2, 11).0, [0, 0, 255, 255]);
        assert!(sixel::decode(b"!99999999~").is_none());
        assert!(sixel::decode(b"\"1;1;65536;65536").is_none());
    }
}
