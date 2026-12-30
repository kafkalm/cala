//! A chat message can contain a whole gallery. Downsample PNG scanlines
//! directly into the preview, without allocating the full raster per file.
use super::*;
use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage};
use std::io::{BufRead, Cursor, Seek};

pub(super) fn raster(
    kind: image::ImageFormat,
    bytes: &[u8],
    limit: (u32, u32),
) -> anyhow::Result<(Arc<RenderImage>, (f32, f32))> {
    from_reader(kind, Cursor::new(bytes), limit)
}
pub(super) fn from_reader(
    kind: image::ImageFormat,
    mut input: impl BufRead + Seek,
    limit: (u32, u32),
) -> anyhow::Result<(Arc<RenderImage>, (f32, f32))> {
    let (bgra, natural) = if kind == image::ImageFormat::Png
        && let Some(preview) = read_png(&mut input, limit)?
    {
        preview
    } else {
        input.rewind()?;
        let mut decoder = ImageReader::with_format(input, kind).into_decoder()?;
        let orientation = decoder.orientation()?;
        let mut image = DynamicImage::from_decoder(decoder)?;
        image.apply_orientation(orientation);
        let natural = (image.width(), image.height());
        if natural.0 > limit.0 || natural.1 > limit.1 {
            image = image.thumbnail(limit.0, limit.1);
        }
        (image.into_rgba8(), natural)
    };
    Ok((frame(bgra), (natural.0 as f32, natural.1 as f32)))
}

fn frame(mut pixels: RgbaImage) -> Arc<RenderImage> {
    for p in pixels.pixels_mut() {
        p.0.swap(0, 2)
    }
    Arc::new(RenderImage::new([image::Frame::new(pixels)]))
}

pub(super) fn original(source: &Image, svg: SvgRenderer) -> anyhow::Result<Arc<RenderImage>> {
    if source.format == ImageFormat::Png
        && let Some((rgba, _)) = png_rows(&source.bytes, (u32::MAX, u32::MAX))?
    {
        return Ok(frame(rgba));
    }
    source.to_image_data(svg)
}

pub(super) fn png_rows(
    bytes: &[u8],
    (mw, mh): (u32, u32),
) -> anyhow::Result<Option<(RgbaImage, (u32, u32))>> {
    read_png(Cursor::new(bytes), (mw, mh))
}
fn read_png(
    input: impl BufRead + Seek,
    (mw, mh): (u32, u32),
) -> anyhow::Result<Option<(RgbaImage, (u32, u32))>> {
    let mut decoder = png::Decoder::new(input);
    decoder.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info()?;
    let info = reader.info();
    let (width, height) = (info.width, info.height);
    if info.interlaced
        || info.exif_metadata.is_some()
        || info.animation_control.is_some()
        || reader.output_color_type().0 != png::ColorType::Rgba
    {
        return Ok(None);
    }
    if width <= mw && height <= mh {
        let Some(length) = reader.output_buffer_size() else {
            return Ok(None);
        };
        if length > 512 * 1024 * 1024 {
            return Ok(None);
        }
        let mut out = RgbaImage::new(width, height);
        reader.next_frame(out.as_mut())?;
        return Ok(Some((out, (width, height))));
    }
    let ratio = (mw as f64 / width as f64).min(mh as f64 / height as f64);
    let w = (width as f64 * ratio).round().max(1.) as u32;
    let h = (height as f64 * ratio).round().max(1.) as u32;
    // A half-level sharpening bias tracks the desktop sampler. For smaller
    // thumbnails use a wider low-pass kernel to suppress moiré on fine text.
    let lod = -ratio.log2() - 0.5;
    if lod <= 1. {
        let out = mip_preview(&mut reader, w, h, lod.max(0.) as f32)?;
        return Ok(Some((out, (width, height))));
    }
    // Separable Catmull-Rom, with its footprint scaled to the destination.
    // Each source sample contributes to four output samples. Two virtual
    // cells at either edge let us clip and normalize without rounding the
    // source boundaries. This keeps fine text sharp at fractional scales.
    fn contributions(i: u32, from: u32, to: u32) -> (usize, [f32; 4]) {
        let at = (f64::from(i) + 0.5) * f64::from(to) / f64::from(from) - 0.5;
        let t = (at - at.floor()) as f32;
        let u = 1. - t;
        let core = |d: f32| 1. + d * d * (1.5 * d - 2.5);
        (
            (at.floor() + 1.) as usize,
            [-0.5 * t * u * u, core(t), core(u), -0.5 * t * t * u],
        )
    }
    let width_out = w as usize;
    let mut x_weights = vec![0f32; width_out + 4];
    let columns: Vec<_> = (0..width)
        .map(|x| {
            let (i, weights) = contributions(x, width, w);
            for (dst, k) in x_weights[i..].iter_mut().zip(weights) {
                *dst += k;
            }
            (i, weights)
        })
        .collect();
    let mut line = vec![[0f32; 4]; width_out + 4];
    let mut buffer = std::array::from_fn::<_, 4, _>(|_| vec![[0f32; 4]; width_out]);
    let mut y_weights = [0f32; 4];
    let mut out = RgbaImage::new(w, h);
    let mut rows = out.rows_mut();
    let mut write = |index: usize, channels: &[[f32; 4]], weight: f32| {
        if !(2..h as usize + 2).contains(&index) {
            return;
        }
        let row = rows.next().unwrap();
        for ((dst, &[r, g, b, a]), &dx) in row.zip(channels).zip(&x_weights[2..]) {
            if a > 0. {
                let value = |v: f32| (v / a).round() as u8;
                dst.0 = [
                    value(r),
                    value(g),
                    value(b),
                    (a / (dx * weight)).round() as u8,
                ];
            }
        }
    };
    let mut first = 0;
    for y in 0..height {
        let (iy, vertical) = contributions(y, height, h);
        if iy != first {
            write(first, &buffer[0], y_weights[0]);
            buffer.rotate_left(1);
            y_weights.rotate_left(1);
            buffer[3].fill([0.; 4]);
            y_weights[3] = 0.;
            first = iy;
        }
        let scan = reader
            .next_row()?
            .ok_or_else(|| anyhow::anyhow!("incomplete PNG"))?;
        line.fill([0.; 4]);
        for (&[r, g, b, a], &(i, weights)) in scan.data().as_chunks::<4>().0.iter().zip(&columns) {
            // Interpolate premultiplied samples, then return straight alpha.
            let a = f32::from(a);
            let rgba = [f32::from(r) * a, f32::from(g) * a, f32::from(b) * a, a];
            for (dst, k) in line[i..i + 4].iter_mut().zip(weights) {
                for ch in 0..4 {
                    dst[ch] += rgba[ch] * k;
                }
            }
        }
        for ((row, total), k) in buffer.iter_mut().zip(&mut y_weights).zip(vertical) {
            *total += k;
            for (dst, src) in row.iter_mut().zip(&line[2..]) {
                for ch in 0..4 {
                    dst[ch] += src[ch] * k;
                }
            }
        }
    }
    for (i, (row, weight)) in buffer.iter().zip(y_weights).enumerate() {
        write(first + i, row, weight);
    }
    reader.finish()?;
    Ok(Some((out, (width, height))))
}

// Blend the two neighbouring mip levels at normal viewing sizes. Read
// premultiplied scanlines into a four-row ring, not a full image pyramid.
type Sample = [f32; 4];

#[derive(Clone, Copy)]
struct Taps {
    full: [usize; 2],
    half: [usize; 4],
    full_t: f32,
    half_t: f32,
}

impl Taps {
    fn at(i: u32, from: u32, to: u32) -> Self {
        let center = (i as f64 + 0.5) * from as f64 / to as f64;
        let x = center - 0.5;
        let u = center * 0.5 - 0.5;
        let clamp = |pos: i64| pos.clamp(0, i64::from(from) - 1) as usize;
        Self {
            full: std::array::from_fn(|j| clamp(x.floor() as i64 + j as i64)),
            half: std::array::from_fn(|j| clamp(2 * u.floor() as i64 + j as i64)),
            full_t: x.fract() as f32,
            half_t: (u - u.floor()) as f32,
        }
    }
    fn filter(&self, at: impl Fn(usize) -> Sample) -> (Sample, Sample) {
        let [a, b] = self.full.map(&at);
        let [p, q, r, s] = self.half.map(at);
        (
            std::array::from_fn(|k| a[k] + (b[k] - a[k]) * self.full_t),
            std::array::from_fn(|k| {
                let left = p[k] + q[k];
                (left + (r[k] + s[k] - left) * self.half_t) * 0.5
            }),
        )
    }
}

fn mip_preview(
    reader: &mut png::Reader<impl BufRead + Seek>,
    w: u32,
    h: u32,
    lod: f32,
) -> anyhow::Result<RgbaImage> {
    let (width, height) = reader.info().size();
    let columns = (0..w).map(|i| Taps::at(i, width, w)).collect::<Vec<_>>();
    let mut ring = std::array::from_fn::<_, 4, _>(|_| vec![([0.; 4], [0.; 4]); w as usize]);
    let mut out = RgbaImage::new(w, h);
    let mut next = 0;
    for (y, row) in out.rows_mut().enumerate() {
        let yt = Taps::at(y as u32, height, h);
        while next <= yt.half[3] {
            let scan = reader
                .next_row()?
                .ok_or_else(|| anyhow::anyhow!("incomplete PNG"))?;
            let pixels = scan.data().as_chunks::<4>().0;
            for (dst, taps) in ring[next % 4].iter_mut().zip(&columns) {
                *dst = taps.filter(|i| {
                    let [r, g, b, a] = pixels[i].map(f32::from);
                    [r * a, g * a, b * a, a]
                });
            }
            next += 1;
        }
        for (x, pixel) in row.enumerate() {
            let (full, _) = yt.filter(|i| ring[i % 4][x].0);
            let (_, half) = yt.filter(|i| ring[i % 4][x].1);
            let [r, g, b, a]: Sample = std::array::from_fn(|k| full[k] + (half[k] - full[k]) * lod);
            if a > 0. {
                pixel.0 = [
                    (r / a).round() as u8,
                    (g / a).round() as u8,
                    (b / a).round() as u8,
                    a.round() as u8,
                ];
            }
        }
    }
    reader.finish()?;
    Ok(out)
}
