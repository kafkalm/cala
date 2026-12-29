//! Decode terminal images before entering the window update. Core expands
//! local Kitty file transfers on the host that owns the PTY.
use super::*;
use ::image::{
    AnimationDecoder, Frame, ImageDecoder, ImageFormat, RgbaImage, codecs::gif::GifDecoder,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::io::{Cursor, Read};

fn decode(data: &[u8]) -> Option<Vec<u8>> {
    STANDARD.decode(data).ok()
}
// Keep full resolution for later placements. A small encoded source costs
// less than keeping a large decoded bitmap and its texture alive for a tile.
pub(super) struct Source {
    fields: Fields,
    payload: Vec<u8>,
}
#[derive(Default, Clone, Copy)]
struct Fit {
    width: f32,
    height: f32,
    source_bytes: usize,
}
impl Fit {
    fn reduce(self, buf: &mut RgbaImage) {
        let (w, h) = buf.dimensions();
        if self.width <= 0. && self.height <= 0. {
            return;
        }
        let width = if self.width > 0. {
            self.width
        } else {
            self.height * w as f32 / h as f32
        };
        let height = if self.height > 0. {
            self.height
        } else {
            self.width * h as f32 / w as f32
        };
        let (tw, th) = ((width.ceil() as u32).min(w), (height.ceil() as u32).min(h));
        if tw > 0
            && th > 0
            && (self.source_bytes + tw as usize * th as usize * 4) * 2 < buf.as_raw().len()
        {
            *buf = ::image::imageops::thumbnail(buf, tw, th);
        }
    }
}
fn image(frames: impl Iterator<Item = ::image::ImageResult<Frame>>, fit: Fit) -> Option<Picture> {
    let mut bytes = 0;
    let mut out = Vec::new();
    let mut times = Vec::new();
    let mut duration = 0;
    let mut dimensions = None;
    for frame in frames {
        let mut frame = frame.ok()?;
        let buf = frame.buffer_mut();
        dimensions.get_or_insert(buf.dimensions());
        fit.reduce(buf);
        let n = buf.as_raw().len();
        if buf.width() == 0 || buf.height() == 0 || bytes + n > LIMIT {
            break;
        }
        for pixel in buf.pixels_mut() {
            pixel.0.swap(0, 2)
        }
        let (num, den) = frame.delay().numer_denom_ms();
        duration += match num / den {
            0 => 100,
            delay => delay.max(10),
        } as u64;
        times.push(duration);
        bytes += n;
        out.push(frame)
    }
    let (width, height) = dimensions?;
    if out.is_empty() {
        return None;
    }
    let image = Arc::new(RenderImage::new(out));
    Some(Picture {
        image,
        times,
        width: width as f32,
        height: height as f32,
        bytes,
        source: None,
    })
}
fn still(buf: RgbaImage, fit: Fit) -> Option<Picture> {
    image(std::iter::once(Ok(Frame::new(buf))), fit)
}
fn raster(bytes: &[u8], fit: Fit) -> Option<Picture> {
    let fmt = ::image::guess_format(bytes).ok()?;
    let mut limits = ::image::Limits::default();
    limits.max_alloc = Some(2 * LIMIT as u64);
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    if fmt == ImageFormat::Gif {
        let mut gif = GifDecoder::new(Cursor::new(bytes)).ok()?;
        gif.set_limits(limits).ok()?;
        if gif.total_bytes() > LIMIT as u64 {
            return None;
        }
        return image(gif.into_frames(), fit);
    }
    if !matches!(fmt, ImageFormat::Png | ImageFormat::Jpeg) {
        return None;
    }
    let mut reader = ::image::ImageReader::with_format(Cursor::new(bytes), fmt);
    reader.limits(limits);
    let decoder = reader.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    if u64::from(w) * u64::from(h) > LIMIT as u64 / 4 {
        return None;
    }
    still(
        ::image::DynamicImage::from_decoder(decoder)
            .ok()?
            .into_rgba8(),
        fit,
    )
}
fn pixels(params: &Fields, data: &[u8], fit: Fit) -> Option<Picture> {
    if !matches!(params.get("t"), "" | "d") {
        return None;
    }
    let (w, h) = (params.uint("s"), params.uint("v"));
    let count = u64::from(w) * u64::from(h);
    if count > LIMIT as u64 / 4 {
        return None;
    }
    let format = params.get("f");
    let mut bytes = decode(data)?;
    if params.get("o") == "z" {
        let mut decoder = flate2::read::ZlibDecoder::new(&bytes[..]);
        let mut inflated;
        if format == "100" {
            inflated = Vec::new();
            decoder
                .take(LIMIT as u64 + 1)
                .read_to_end(&mut inflated)
                .ok()?;
            if inflated.len() > LIMIT {
                return None;
            }
        } else {
            // Kitty specifies the exact byte count for raw RGB(A). Growing
            // through powers of two also allocates a second bitmap at EOF.
            inflated = vec![0; count as usize * if format == "24" { 3 } else { 4 }];
            decoder.read_exact(&mut inflated).ok()?;
            if decoder.read(&mut [0]).ok()? != 0 {
                return None;
            }
        }
        bytes = inflated;
    }
    match format {
        "100" => raster(&bytes, fit),
        "" | "32" if bytes.len() == w as usize * h as usize * 4 => {
            still(RgbaImage::from_raw(w, h, bytes)?, fit)
        }
        "24" if bytes.len() == w as usize * h as usize * 3 => {
            let mut buf = RgbaImage::new(w, h);
            for (pixel, rgb) in buf.pixels_mut().zip(bytes.as_chunks::<3>().0) {
                pixel.0 = [rgb[0], rgb[1], rgb[2], 255];
            }
            still(buf, fit)
        }
        _ => None,
    }
}
#[derive(Default)]
pub(in crate::terminal) struct Decoder {
    packet: Vec<u8>,
    originals: HashMap<u32, std::sync::Weak<Source>>,
    pub(in crate::terminal) scale: f32,
    pub(in crate::terminal) cell: f32,
    more: Option<(Fields, Vec<u8>)>,
    overflow: bool,
}
impl Decoder {
    fn kitty(&mut self, body: &[u8]) -> Option<Command> {
        let mut iter = body.splitn(2, |b| *b == b';');
        let cmd = Fields::parse(iter.next()?, ',')?;
        let payload = iter.next().unwrap_or_default();
        if cmd.get("a") == "d" {
            self.more = None
        }
        let (params, mut data) = self
            .more
            .take()
            .unwrap_or_else(|| (cmd.clone(), Vec::new()));
        if data.len() + payload.len() > LIMIT {
            return None;
        }
        data.extend_from_slice(payload);
        if cmd.get("m") == "1" {
            self.more = Some((params, data));
            return None;
        }
        let id = params.uint("i");
        self.originals.retain(|_, v| v.strong_count() > 0);
        let picture = match params.get("a") {
            "d" => None,
            "p" => self
                .originals
                .remove(&id)
                .and_then(|weak| weak.upgrade())
                .and_then(|s| pixels(&s.fields, &s.payload, Fit::default())),
            "T" => {
                let scale = self.scale.max(1.);
                let fit = Fit {
                    width: params.uint("c") as f32 * self.cell * scale,
                    height: params.uint("r") as f32 * H * scale,
                    source_bytes: if id > 0 { data.len() } else { 0 },
                };
                let mut picture = pixels(&params, &data, fit);
                if id > 0
                    && let Some(pic) = &mut picture
                    && pic.bytes < (pic.width * pic.height) as usize * 4
                {
                    data.shrink_to_fit();
                    pic.bytes += data.len();
                    let source = Arc::new(Source {
                        fields: params.clone(),
                        payload: data,
                    });
                    self.originals.insert(id, Arc::downgrade(&source));
                    pic.source = Some(source);
                } else {
                    self.originals.remove(&id);
                }
                picture
            }
            _ => pixels(&params, &data, Fit::default()),
        };
        Some(Command::Kitty(params, picture))
    }
    fn string(&mut self, seq: &[u8]) -> Option<Command> {
        let body = seq
            .strip_suffix(b"\x07")
            .or_else(|| seq.strip_suffix(b"\x1b\\"))?;
        if let Some(body) = body.strip_prefix(b"\x1b_G") {
            return self.kitty(body);
        }
        if let Some(body) = body.strip_prefix(b"\x1b]1337;File=") {
            let mut iter = body.splitn(2, |b| *b == b':');
            let fields = Fields::parse(iter.next()?, ';')?;
            if fields.get("inline") != "1" {
                return None;
            }
            let scale = self.scale.max(1.);
            let fit = Fit {
                width: fields.size("width", self.cell, 0) * scale,
                height: fields.size("height", H, 0) * scale,
                source_bytes: 0,
            };
            let pic = raster(&decode(iter.next()?)?, fit)?;
            return Some(Command::Inline(fields, pic));
        }
        if let Some(body) = body.strip_prefix(b"\x1bP") {
            let code = body.iter().position(|&b| !(0x30..=0x3f).contains(&b))?;
            if body[code] == b'q' {
                return Some(Command::Sixel(still(
                    sixel::decode(&body[code + 1..])?,
                    Fit::default(),
                )?));
            }
        }
        None
    }
    pub(in crate::terminal) fn relevant(&self, bytes: &[u8]) -> bool {
        !self.packet.is_empty() || bytes.contains(&27)
    }
    // Retain only an incomplete escape sequence between WebSocket packets.
    // Coalesce ordinary CSI/OSC and text so a colored line still takes a
    // single terminal pass. Never treat a base64 fragment as printable text.
    pub(in crate::terminal) fn parse(&mut self, mut bytes: &[u8]) -> Vec<Command> {
        let mut result = Vec::new();
        let mut text = Vec::new();
        while !bytes.is_empty() {
            if self.packet.is_empty() {
                let count = bytes.iter().position(|&v| v == 27).unwrap_or(bytes.len());
                text.extend_from_slice(&bytes[..count]);
                bytes = &bytes[count..];
                if bytes.is_empty() {
                    break;
                }
                self.packet.push(27);
                bytes = &bytes[1..];
                continue;
            }
            let b = bytes[0];
            bytes = &bytes[1..];
            if self.packet.len() >= LIMIT {
                self.overflow = true
            }
            if self.overflow {
                if b == 7 || b == b'\\' && self.packet.last() == Some(&27) {
                    self.overflow = false;
                    self.packet = Vec::new()
                } else {
                    *self.packet.last_mut().unwrap() = b
                }
                continue;
            }
            self.packet.push(b);
            match self.packet[1] {
                b']' | b'_' | b'P' if !(b == 7 || self.packet.ends_with(b"\x1b\\")) => continue,
                b'[' if self.packet.len() == 2
                    || !(0x40..=0x7e).contains(&b) && self.packet.len() < 1024 =>
                {
                    continue;
                }
                _ => (),
            }
            if self.packet.starts_with(b"\x1b_G")
                || self.packet.starts_with(b"\x1b]1337;File=")
                || self.packet.starts_with(b"\x1bP")
            {
                let seq = std::mem::take(&mut self.packet);
                if let Some(part) = self.string(&seq) {
                    if !text.is_empty() {
                        result.push(Command::Text(std::mem::take(&mut text)))
                    }
                    result.push(part)
                }
                continue;
            }
            if self.packet.starts_with(b"\x1b]633;Cala;")
                || self.packet.starts_with(b"\x1b]1337;CurrentDir=")
                || self.packet.starts_with(b"\x1b]7;")
            {
                if !text.is_empty() {
                    result.push(Command::Text(std::mem::take(&mut text)));
                }
                let end = self.packet.len() - if b == 7 { 1 } else { 2 };
                result.push(Command::Metadata(self.packet[2..end].to_vec()));
                self.packet.clear();
                continue;
            }
            let clear = match self.packet.as_slice() {
                b"\x1bc" => Some(Clear::Reset),
                b"\x1b[K" | b"\x1b[0K" => Some(Clear::LineEnd),
                b"\x1b[2K" => Some(Clear::Line),
                b"\x1b[2J" => Some(Clear::Visible),
                b"\x1b[3J" => Some(Clear::History),
                b"\x1b[?1049h" | b"\x1b[?47h" | b"\x1b[?1047h" => Some(Clear::Enter),
                b"\x1b[?1049l" | b"\x1b[?47l" | b"\x1b[?1047l" => Some(Clear::Alternate),
                _ => None,
            };
            if let Some(clear) = clear {
                if !text.is_empty() {
                    result.push(Command::Text(std::mem::take(&mut text)))
                }
                if matches!(clear, Clear::Reset) {
                    self.more = None
                }
                result.push(Command::Erase(clear))
            } else {
                text.extend_from_slice(&self.packet);
            }
            self.packet.clear()
        }
        if !text.is_empty() {
            result.push(Command::Text(text))
        }
        result
    }
}
