use super::*;
use std::{cell::RefCell, sync::Arc, time::Instant};

const FRAMES: u32 = 24;
pub(super) struct Switch {
    start: Instant,
    from: f32,
}
impl Switch {
    fn value(&self, dark: bool) -> f32 {
        let t = (self.start.elapsed().as_secs_f32() / 0.52).min(1.);
        let target = if dark { 1. } else { 0. };
        self.from + (target - self.from) * t * (2. - t)
    }
}

fn sky_svg(frame: u32) -> String {
    let transition = frame as f32 / FRAMES as f32;
    let color = |a: u32, b: u32| {
        let mut value = 0u32;
        for bit in [0, 8, 16] {
            let x = ((a >> bit) & 255) as f32;
            let y = ((b >> bit) & 255) as f32;
            value |= ((x + (y - x) * transition).round() as u32) << bit;
        }
        format!("#{value:06x}")
    };
    let src = include_str!("../../../../assets/shared/theme/cove.inline.svg");
    let (_, body) = src.split_once('>').unwrap();
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="152" height="64" viewBox="0 0 76 32">
    <defs><clipPath id="clip"><rect x="0" y="0" width="76" height="32" rx="16"/></clipPath><linearGradient id="sky" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0%" stop-color="{}"/><stop offset="{}%" stop-color="{}"/><stop offset="100%" stop-color="{}"/>
    </linearGradient></defs>
    <g clip-path="url(#clip)"><rect width="76" height="32" fill="url(#sky)"/>{}</g>
    <rect x=".5" y=".5" width="75" height="31" rx="15.5" stroke="{}" fill="none"/></svg>"##,
        color(0xaddce1, 0x192c48),
        55. + transition * 10.,
        color(0xe2efda, 0x38516c),
        color(0xffe0a7, 0xa2a7a2),
        body.trim_end().trim_end_matches("</svg>"),
        color(0x829eaa, 0x597487)
    );
    for (key, style) in [
        ("shore", format!("fill='{}'", color(0x83b5ab, 0x415a6b))),
        ("sea", format!("fill='{}'", color(0xa4dfda, 0x609099))),
        ("surf", format!("fill='{}'", color(0x5eb6bd, 0x355968))),
        (
            "glint",
            format!(
                "stroke='{}' transform='translate({} 0)'",
                color(0xfff4c5, 0xc5ece7),
                39. * transition
            ),
        ),
        (
            "sun",
            format!(
                "transform='translate({} {})'",
                6. * transition,
                26. * transition
            ),
        ),
        (
            "moon",
            format!(
                "transform='translate({} {})'",
                -5. * (1. - transition),
                24. * (1. - transition)
            ),
        ),
        ("stars", format!("opacity='{transition}'")),
    ] {
        svg = svg.replace(&format!("class=\"cove-{key}\""), &style)
    }
    svg
}
impl Cala {
    fn daylight_transition(&self, cx: &Cx) -> f32 {
        if !cx.reduce_motion()
            && let Some(s) = &self.preferences.sky
        {
            return s.value(self.colors.dark);
        }
        f32::from(self.colors.dark)
    }
    pub(crate) fn begin_theme_change(&mut self, cx: &Cx) {
        self.preferences.sky = (!cx.reduce_motion()).then(|| Switch {
            from: self.daylight_transition(cx),
            start: Instant::now(),
        });
    }
    fn theme_button(&self, id: &'static str, cx: &Cx) -> Stateful<Div> {
        let dark = self.colors.dark;
        action(id, cx, move |a, w, cx| {
            a.theme(if dark { "light" } else { "dark" }, w, cx)
        })
        .switch_label(tr("darkMode"), dark)
        .aria_description(tr("themeSwitch"))
        .tooltip(move |w, cx| {
            gpui_component::tooltip::Tooltip::new(tr(if dark {
                "sunriseLightMode"
            } else {
                "sunsetDarkMode"
            }))
            .build(w, cx)
        })
    }
    pub(crate) fn brand_theme(&self, w: &Window, cx: &Cx) -> Stateful<Div> {
        let t = self.daylight_transition(cx);
        if t != f32::from(self.colors.dark) {
            w.request_animation_frame()
        }
        // Clip the sky behind the original island. Move the two bodies along
        // opposite arcs and reuse the same textures on every frame.
        let body = |path: &'static str, side: f32, hidden: f32| {
            let shrink = hidden * 0.28;
            img(path)
                .absolute()
                .left(px((11. * side * hidden + 12. * shrink) * 41. / 48.))
                .top(px((31. * hidden * hidden + 16. * shrink) * 41. / 48.))
                .size(px(41. * (1. - shrink)))
                .opacity((1. - hidden * 1.55).max(0.))
        };
        let mut sky = div()
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h(relative(0.6))
            .overflow_hidden();
        if t < 1. {
            sky = sky.child(body("sun.svg", 1., t))
        }
        if t > 0. {
            sky = sky.child(body("moon.svg", -1., 1. - t)).child(
                img("stars.svg")
                    .absolute()
                    .top(px(4. * (1. - t)))
                    .size(px(41.))
                    .opacity(t * t),
            );
        }
        self.theme_button("theme", cx)
            .relative()
            .size(px(41.))
            .flex_none()
            .group("brand")
            .child(
                div()
                    .id("brand-art")
                    .absolute()
                    .inset_0()
                    .when(!cx.reduce_motion(), |v| {
                        v.group_hover("brand", |v| v.top(px(-1.5)).left(px(-0.5)).size(px(42.)))
                            .group_active("brand", |v| v.top(px(1.)).left(px(1.)).size(px(39.)))
                    })
                    .child(sky)
                    .child(img("island.svg").absolute().inset_0().size_full()),
            )
    }

    pub(super) fn sky(&self, w: &Window, cx: &Cx) -> Stateful<Div> {
        let value = self.daylight_transition(cx);
        if value != f32::from(self.colors.dark) {
            w.request_animation_frame()
        }
        // Only cache the 76 x 32 switch. No full-window transition textures.
        let frame = (value * FRAMES as f32).round() as u32;
        thread_local! {static CACHE:RefCell<HashMap<u32,Arc<RenderImage>>>=RefCell::new(HashMap::new());}
        let picture = CACHE.with_borrow_mut(|cache| {
            cache
                .entry(frame)
                .or_insert_with(|| {
                    Image::from_bytes(ImageFormat::Svg, sky_svg(frame).into_bytes())
                        .to_image_data(cx.svg_renderer())
                        .unwrap()
                })
                .clone()
        });
        self.theme_button("theme-toggle", cx)
            .w(px(76.))
            .h(px(32.))
            .rounded_full()
            .child(img(picture).size_full())
    }
}
