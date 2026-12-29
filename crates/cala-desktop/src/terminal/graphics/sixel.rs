//! DEC VT340 SIXEL. Each data byte encodes six vertical pixels, LSB first.
//! Determine the dimensions before allocating; avoid growing and recopying a
//! bitmap on every carriage return or colour plane.
use ::image::{Rgba, RgbaImage};

fn number(bytes: &mut &[u8]) -> u32 {
    let mut value = 0;
    while let [n @ b'0'..=b'9', rest @ ..] = *bytes {
        value = (value * 10 + (n - b'0') as u32).min(65536);
        *bytes = rest;
    }
    value
}
fn args(bytes: &mut &[u8]) -> [u32; 5] {
    let mut args = [0; 5];
    for arg in &mut args {
        *arg = number(bytes);
        if let Some(tail) = bytes.strip_prefix(b";") {
            *bytes = tail
        } else {
            break;
        }
    }
    args
}
fn color(space: u32, a: u32, b: u32, c: u32) -> Rgba<u8> {
    let unit = |n: u32| n.min(100) as f32 / 100.;
    let (r, g, b) = if space == 1 {
        let h = ((a + 240) % 360) as f32 / 60.;
        let l = unit(b);
        let chroma = (1. - (2. * l - 1.).abs()) * unit(c);
        let x = chroma * (1. - (h % 2. - 1.).abs());
        let base = l - chroma / 2.;
        let (r, g, b) = match h as u32 {
            0 => (chroma, x, 0.),
            1 => (x, chroma, 0.),
            2 => (0., chroma, x),
            3 => (0., x, chroma),
            4 => (x, 0., chroma),
            _ => (chroma, 0., x),
        };
        (base + r, base + g, base + b)
    } else {
        (unit(a), unit(b), unit(c))
    };
    Rgba([r, g, b, 1.].map(|v| (v * 255.).round() as u8))
}
fn draw(mut input: &[u8], mut out: Option<&mut RgbaImage>) -> Option<(u32, u32)> {
    let mut palette = [Rgba([0, 0, 0, 255]); 4096];
    for (n, p) in palette.iter_mut().take(16).enumerate() {
        let tone = if n < 8 { 176 } else { 255 };
        *p = Rgba([
            if n & 2 != 0 { tone } else { 0 },
            if n & 4 != 0 { tone } else { 0 },
            if n & 1 != 0 { tone } else { 0 },
            255,
        ])
    }
    let (mut x, mut y, mut width, mut height) = (0u32, 0u32, 0u32, 0u32);
    let mut ink = 7;
    let mut repeat = 1;
    let mut columns = 0;
    while let [op, tail @ ..] = input {
        input = tail;
        match op {
            b'"' => {
                let [_, _, w, h, _] = args(&mut input);
                width = width.max(w);
                height = height.max(h);
            }
            b'#' => {
                let [index, space, a, b, c] = args(&mut input);
                ink = index as usize % palette.len();
                if space == 1 || space == 2 {
                    palette[ink] = color(space, a, b, c)
                }
            }
            b'$' => x = 0,
            b'-' => {
                x = 0;
                y += 6;
                if y > 16384 {
                    return None;
                }
            }
            b'!' => repeat = number(&mut input).max(1),
            b'?'..=b'~' => {
                let bits = *op - b'?';
                let next = x + repeat;
                if next > 16384 || columns > super::LIMIT {
                    return None;
                }
                columns += repeat as usize;
                width = width.max(next);
                height = height.max(y + 6);
                if let Some(image) = out.as_deref_mut() {
                    for bit in 0..6 {
                        if bits & (1 << bit) != 0 {
                            for i in x..next {
                                image.put_pixel(i, y + bit, palette[ink])
                            }
                        }
                    }
                }
                x = next;
                repeat = 1;
            }
            _ => (),
        }
    }
    Some((width, height))
}
pub(super) fn decode(bytes: &[u8]) -> Option<RgbaImage> {
    let (w, h) = draw(bytes, None)?;
    if w == 0 || h == 0 || w as usize * h as usize > super::LIMIT / 4 {
        return None;
    }
    let mut out = RgbaImage::new(w, h);
    draw(bytes, Some(&mut out))?;
    Some(out)
}
