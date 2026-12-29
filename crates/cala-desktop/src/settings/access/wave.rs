//! Optical invitation, compatible with desktop/src/shared/pairing/scan.ts.
//! The sampling tracks rotate with the invitation. Water moves independently.
use std::f32::consts::TAU;

fn encode(number: u32) -> [bool; 72] {
    let value = 0x58000000 + number;
    let mut crc = 0xffffu16;
    for i in (0..32).rev() {
        let flip = (crc >> 15) ^ ((value >> i) as u16 & 1);
        crc = (crc << 1) ^ if flip != 0 { 0x1021 } else { 0 };
    }
    let packet = (u64::from(value) << 16) | u64::from(crc);
    let mut bits = [false; 72];
    for w in 0..4 {
        let mut syndrome = 0;
        for (i, p) in [3, 5, 6, 7, 9, 10, 11, 12, 13, 14, 15, 17]
            .into_iter()
            .enumerate()
        {
            if (packet >> (12 * w + i)) & 1 != 0 {
                bits[4 * p + w] = true;
                syndrome ^= p;
            }
        }
        for p in [1, 2, 4, 8, 16] {
            bits[4 * p + w] = syndrome & p != 0;
        }
        bits[w] = (1..18).fold(false, |v, i| v ^ bits[4 * i + w]);
    }
    bits
}

struct Drop {
    u: f32,
    z: f32,
    m: f32,
    j: f32,
    k: f32,
    r: f32,
}
pub(super) struct Wave {
    tint: Vec<f32>,
    haze: Vec<u8>,
    body: Vec<Drop>,
    spray: Vec<Drop>,
    ocean: Vec<Drop>,
    mist: Vec<Drop>,
    dark: bool,
}
pub(super) const EDGE: usize = 768;
const SCALE: f32 = EDGE as f32 / 512.;
fn index(x: f32, y: f32) -> usize {
    (y.round() as i32 + 256) as usize * 512 + (x.round() as i32 + 256) as usize
}
// BGRA, keeping the channel ratio used by the camera in both appearances.
fn color(dark: bool, red: f32, blue: f32, tone: f32) -> [u8; 3] {
    let lift = |x: f32| {
        if dark {
            ((x - 127.5) * 0.87 + 127.5) * 1.38
        } else {
            x
        }
    };
    let r = lift(red);
    let b = lift(blue).min(255.);
    [b as u8, (r + (b - r) * tone).round() as u8, r as u8]
}
impl Wave {
    pub(super) fn new(number: u32, dark: bool) -> Self {
        let mut tint = vec![0.; 512 * 512];
        let angle = ((number % 90) as f32).to_radians();
        let mut lobe = |a: f32, d: f32, r: f32, strength: f32| {
            let (y, x) = (a.to_radians() + angle).sin_cos();
            let (x, y) = (x * d, y * d);
            for j in (y - r).floor() as i32..=(y + r).floor() as i32 {
                for i in (x - r).floor() as i32..=(x + r).floor() as i32 {
                    let t = ((i as f32 - x).powi(2) + (j as f32 - y).powi(2)) / (r * r);
                    tint[index(i as f32, j as f32)] += strength * (1. - t.min(1.)).powi(2);
                }
            }
        };
        for (i, bit) in encode(number).into_iter().enumerate() {
            let sector = i / 2;
            let (d, r) = if i % 2 == 0 { (158., 17.) } else { (196., 20.) };
            lobe(
                (90 * (sector / 9) + 13 + 8 * (sector % 9)) as f32,
                d,
                r,
                if bit { -0.19 } else { 0.19 },
            );
        }
        for a in [0., 90., 180., 270.] {
            lobe(a, 177., 36., 0.48);
        }
        let mut haze = vec![0; EDGE * EDGE * 4];
        for (i, p) in haze.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = (i % EDGE) as f32 / SCALE - 256.;
            let y = (i / EDGE) as f32 / SCALE - 256.;
            let d = (x * x + y * y).sqrt();
            if d >= 236. {
                continue;
            }
            p[..3].copy_from_slice(&color(dark, 42., 223., 0.42 + tint[index(x, y)]));
            p[3] = (14. + d * d * 0.0022)
                .min(59.)
                .min((236. - d) * 2.05)
                .round() as u8;
        }
        let mut seed = 3141u32;
        let mut rand = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed as f32 / 4294967296.
        };
        let mut points = |n| {
            (0..n)
                .map(|_| Drop {
                    u: rand(),
                    z: rand(),
                    m: rand(),
                    j: rand() + rand() - 1.,
                    k: rand() + rand() - 1.,
                    r: rand().powi(2),
                })
                .collect::<Vec<_>>()
        };
        let mut body = points(11700);
        body.sort_unstable_by(|a, b| a.z.total_cmp(&b.z));
        Self {
            tint,
            haze,
            body,
            spray: points(2700),
            ocean: points(6400),
            mist: points(10200),
            dark,
        }
    }
    pub(super) fn frame(&self, time: f32) -> Vec<u8> {
        let mut pixels = self.haze.clone();
        let cycle = (time + 4.22) / 8.;
        let phase = cycle * TAU;
        let (sy, cy) = (0.385 + 0.095 * phase.sin()).sin_cos();
        let (sp, cp) = (0.27 + 0.072 * phase.cos()).sin_cos();
        let mut project = |x: f32, y: f32, z: f32, size: f32, hue: f32, alpha: f32| {
            let depth = z * cy - x * sy;
            let near = depth * cp - y * sp;
            let scale = 625. / (625. - near);
            let x = (x * cy + z * sy) * scale;
            let y = (y * cp + depth * sp) * scale;
            let d = (x * x + y * y).sqrt();
            if d >= 246. {
                return;
            }
            let freedom = ((144. - d) / 42.).clamp(0.1, 1.);
            let tone = 0.42 + self.tint[index(x, y)] + freedom * (hue - 0.42);
            let alpha = alpha * (0.77 + near * 0.0021).min(1.) * ((246. - d) / 36.).min(1.);
            disc(
                &mut pixels,
                (x + 256.) * SCALE,
                (y + 256.) * SCALE,
                size * scale * SCALE,
                color(self.dark, 64., 185., tone),
                alpha,
            );
        };
        let veil = |front: bool, plot: &mut dyn FnMut(f32, f32, f32, f32, f32, f32)| {
            for p in &self.mist {
                let v = p.z * 2. - 1.;
                let a = TAU * p.u + phase + v * 0.7;
                let radius = if p.m > 0.42 { 210. } else { 119. }
                    + 19. * (4. * a + v * 6. + phase).sin()
                    + 22. * (a * 2. - phase + v * 9.).sin()
                    + p.j * 32.;
                let r = radius * (1. - v * v).sqrt();
                let (x, y, z) = (r * a.cos(), radius * v, r * a.sin());
                let d = (z * cy - x * sy) * cp - y * sp;
                if front == (d > 0.) {
                    plot(
                        x,
                        y,
                        z,
                        0.61 + 1.59 * p.r,
                        0.54 + 0.22 * (a * 2. + v * 6. - phase).sin(),
                        (0.75 - d * 0.0028).clamp(0.53, 0.98),
                    )
                }
            }
        };
        veil(false, &mut project);
        for p in &self.body {
            let z = (if p.m < 0.66 {
                ((p.z * 26.).floor() + 0.5) / 26.
            } else {
                p.z
            } - 0.5)
                * 340.;
            let u = (p.u + cycle * if p.m < 0.32 { 1. } else { 2. }).fract();
            let (x0, y0) = crest(z, phase);
            let q = phase + z * 0.016;
            let (x, y) = if u < 0.56 {
                let v = u / 0.56;
                (
                    cubic(-195., -126., -97., x0, v),
                    cubic(125., 86., y0 - 6., y0, v),
                )
            } else {
                let v = (u - 0.56) / 0.44;
                let reach = 118. + 19. * q.sin();
                (
                    x0 + cubic(0., reach, reach + 7., -26. + 16. * q.cos(), v),
                    y0 + cubic(0., 0., 204. + 22. * q.cos(), 103. + 23. * q.sin(), v),
                )
            };
            let eddy = (0.08 * z + u * 14. - phase * 2.).sin() * 6.
                + 4. * (21. * u + z * 0.15 + phase).cos();
            let swell = ((u - 0.55) * 2.).max(0.);
            let width = 2.8 + 14. * p.m.powi(4) + 3. * swell;
            project(
                x + p.j * width + eddy,
                y + p.k * width + eddy * 0.7,
                z + 104. * swell * swell,
                0.6 + 1.51 * p.r,
                0.37 + 0.36 * (u * 12. + z * 0.005 + 0.6).sin() + 0.1 * (z * 0.06 + phase).sin(),
                (0.76 + 0.23 * p.m) * ((1. - u) * 9.).min(u * 16.).min(1.),
            );
        }
        for p in &self.ocean {
            let x = (p.u + cycle).fract() * 610. - 305.;
            let z = p.z * 322. - 148.;
            let a = x * 0.019 + z * 0.024 - phase * 2.;
            let y = 80. - 30. * a.cos() - 42. * (x * 0.012 + 0.4 * phase.sin()).sin()
                + 9. * (z * 0.046 + a * 2.).sin()
                + 6. * p.k;
            project(
                x - 17. * a.sin(),
                y,
                z,
                0.68 + 1.71 * p.r,
                0.41 + 0.3 * (a * 2. + z * 0.04).sin(),
                0.78 * ((305. - x.abs()) / 55.).min(1.),
            );
        }
        for p in &self.spray {
            let age = (p.u + cycle * 5.).fract();
            let dt = age * 1.6;
            let z = p.z * 268. - 134.;
            let (x, y) = crest(z, phase - dt * TAU / 8.);
            project(
                x + (94. + 92. * p.j) * dt,
                y - (13. + 121. * p.m) * dt + 102. * dt * dt,
                z + dt * (43. + 95. * p.k),
                0.55 + 2.08 * p.r,
                0.57,
                (1. - age) * 0.95 * (age * 14.).min(1.),
            );
        }
        veil(true, &mut project);
        pixels
    }
}

fn crest(z: f32, phase: f32) -> (f32, f32) {
    let q = phase + z * 0.012;
    (
        7. + 21. * q.sin() + 5. * (q * 2. + z * 0.03).sin(),
        -145. + 0.0013 * z * z - 16. * q.cos() + 8. * (z * 0.05 + phase * 2.).sin(),
    )
}
fn cubic(a: f32, b: f32, c: f32, d: f32, t: f32) -> f32 {
    let v = 1. - t;
    v * v * v * a + 3. * v * t * (v * b + t * c) + t * t * t * d
}

fn disc(pixels: &mut [u8], x: f32, y: f32, r: f32, color: [u8; 3], alpha: f32) {
    for j in (y - r) as usize..=(y + r) as usize {
        let dy = j as f32 + 0.5 - y;
        for i in (x - r) as usize..=(x + r) as usize {
            let dx = i as f32 + 0.5 - x;
            let a = alpha * (r + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0., 1.);
            if a <= 0. {
                continue;
            }
            let start = (j * EDGE + i) * 4;
            let p = &mut pixels[start..start + 4];
            let out = a + (1. - a) * p[3] as f32 / 255.;
            let mix = a / out;
            for k in 0..3 {
                p[k] = (p[k] as f32 + (color[k] as f32 - p[k] as f32) * mix + 0.5) as u8;
            }
            p[3] = (255. * out + 0.5) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_mobile_optical_packet() {
        let bits = encode(123456)
            .map(|b| if b { '1' } else { '0' })
            .into_iter()
            .collect::<String>();
        assert_eq!(
            bits,
            "001011101101010001110110110010001101100000100010001110110000110110001000"
        );
    }

    #[test]
    fn both_tracks_survive_droplets_and_dark_mode() {
        let number = 12345678;
        for dark in [false, true] {
            let wave = Wave::new(number, dark);
            for time in [0., 4.] {
                let frame = wave.frame(time);
                for (i, bit) in encode(number).into_iter().enumerate() {
                    let sector = i / 2;
                    let angle = (number % 90) as usize + 90 * (sector / 9) + 13 + 8 * (sector % 9);
                    let (y, x) = (angle as f32).to_radians().sin_cos();
                    let distance = if i % 2 == 0 { 158. } else { 196. };
                    let x = ((x * distance + 256.) * SCALE) as usize;
                    let y = ((y * distance + 256.) * SCALE) as usize;
                    let j = (y * EDGE + x) * 4;
                    let [b, g, r, a] = frame[j..j + 4].try_into().unwrap();
                    assert!(a > 0 && b > r);
                    assert_eq!((g - r) as f32 / ((b - r) as f32) < 0.42, bit, "cell {i}");
                }
            }
        }
    }
}
