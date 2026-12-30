use super::*;
use std::borrow::Cow;
use std::cell::RefCell;
pub(crate) mod form;
pub(crate) mod typography;
pub(crate) use typography::{self as ty, Typography};
mod fragments;
mod single_line;
pub use fragments::SelectableFragments;
pub const MONO: &str = if cfg!(target_os = "macos") {
    // Chromium resolves ui-monospace to Menlo on macOS without SF Mono.
    // The native monospaced system font has a wider advance.
    "Menlo"
} else if cfg!(windows) {
    "Consolas"
} else {
    "DejaVu Sans Mono"
};
pub trait TextareaHost: InteractiveElement + ParentElement + Sized {
    fn textarea(
        self,
        field: &Entity<TextareaState>,
        style: impl FnOnce(Textarea) -> Textarea,
    ) -> Self {
        // GPUI's paste action clamps the reveal against the previous frame.
        // When an empty field grows past its limit that frame cannot scroll.
        // Use the measured caret after wrapping, including for a mid-text paste.
        let editor = field.clone();
        let host = self
            .capture_action(move |_: &gpui_base::input::Paste, w, cx| {
                let editor = editor.clone();
                let cursor = editor.read(cx).cursor();
                w.on_next_frame(move |w, cx| {
                    let field = editor.read(cx);
                    if cursor == field.cursor() || !field.focus_handle(cx).is_focused(w) {
                        return;
                    }
                    let Some(geometry) = field.prepaint_caret_geometry() else {
                        return;
                    };
                    let caret = geometry.cursor_bounds();
                    let line_bottom =
                        caret.bottom() + (geometry.line_height() - caret.size.height) * 0.5;
                    let bottom = geometry.input_bounds().bottom();
                    if line_bottom > bottom {
                        let dy = f64::from(f32::from(bottom - line_bottom));
                        editor.update(cx, |s, cx| s.scroll_by_y_f64(dy, cx));
                    }
                });
            })
            .child(style(Textarea::new(field)));
        #[cfg(target_os = "linux")]
        let host = host.child(crate::xim::commits(field));
        host
    }
}
impl<T: InteractiveElement + ParentElement> TextareaHost for T {}

// The reference line keeps the system font's baseline even when every
// glyph uses PingFang. Its measured leading is split in physical pixels.
// Move only the ink, preserving the line box, selection and hit target.
pub fn han_baseline(w: &Window, size: f32, height: f32) -> Pixels {
    let scale = w.scale_factor();
    let ts = w.text_system();
    let system = ts.resolve_font(&gpui::font(".SystemUIFont"));
    let han = ts.resolve_font(&gpui::font(cjk_family()));
    let em = px(size * scale);
    let ascent = f32::from(ts.ascent(system, em)).round();
    let descent = f32::from(ts.descent(system, em)).abs().round();
    let reference = ascent + ((height * scale - ascent - descent) * 0.5).floor();
    let native = (height * scale + f32::from(ts.ascent(han, em))
        - f32::from(ts.descent(han, em)).abs())
        * 0.5;
    px((reference - native.round()) / scale)
}

pub fn han_label(text: &str) -> bool {
    cfg!(target_os = "macos")
        && contains_han(text)
        && text.chars().all(|ch| !ch.is_ascii() || ch.is_whitespace())
}

pub fn contains_han(text: &str) -> bool {
    text.chars()
        .any(|ch| matches!(ch,'\u{3400}'..='\u{9fff}'|'\u{20000}'..='\u{323af}'))
}
pub fn cjk_family() -> &'static str {
    match &*gpui_component::locale() {
        "ja" => "Hiragino Sans",
        "zh-TW" => "PingFang TC",
        "ko" => "Apple SD Gothic Neo",
        _ => "PingFang SC",
    }
}
pub const LANGS: [(&str, &str); 7] = [
    ("en", "English"),
    ("fr", "Français"),
    ("es", "Español"),
    ("ko", "한국어"),
    ("ja", "日本語"),
    ("zh-CN", "简体中文"),
    ("zh-TW", "繁體中文"),
];
thread_local! {static CATALOG:RefCell<Value>=const {RefCell::new(Value::Null)};}
pub fn locale(id: &str) {
    macro_rules! data {
        ($name:literal) => {
            include_str!(concat!(
                "../../../desktop/src/i18n/locales/",
                $name,
                ".json"
            ))
        };
    }
    let src = match id {
        "zh-CN" => data!("zh-CN"),
        "zh-TW" => data!("zh-TW"),
        "ja" => data!("ja"),
        "ko" => data!("ko"),
        "fr" => data!("fr"),
        "es" => data!("es"),
        _ => data!("en"),
    };
    CATALOG.with(|c| *c.borrow_mut() = serde_json::from_str(src).expect("desktop catalog"));
    gpui_component::set_locale(id);
}
pub fn tr(key: &str) -> String {
    CATALOG.with(|c| c.borrow()[key].as_str().unwrap_or(key).to_owned())
}
pub struct Assets;
impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        macro_rules! asset {
            ($file:literal) => {
                include_bytes!(concat!("../../../assets/", $file)).as_slice()
            };
        }
        // GPUI's img rasterizes color SVGs at twice their intrinsic size before
        // sizing the element. Bound the source to 2× the displayed size; keep the
        // original viewBox, artwork and full-size system Dock icon intact.
        macro_rules! flag {
            ($file:literal) => {
                return Ok(Some(Cow::Owned(
                    include_str!(concat!("../../../assets/shared/flags/", $file, ".svg"))
                        .replacen("viewBox=", r#"width="40" height="30" viewBox="#, 1)
                        .into_bytes(),
                )))
            };
        }
        // Lucide's default stroke is 2. Keep each requested weight under a
        // separate atlas key so other uses of the same glyph stay unchanged.
        if let Some((base, stroke)) = path.strip_suffix(".svg").and_then(|s| s.rsplit_once('@')) {
            let Some(data) = gpui_kit_assets::AllAssets.load(&format!("{base}.svg"))? else {
                return Ok(None);
            };
            let svg = std::str::from_utf8(&data)?.replacen(
                r#"stroke-width="2""#,
                &format!(r#"stroke-width="{stroke}""#),
                1,
            );
            return Ok(Some(Cow::Owned(svg.into_bytes())));
        }
        let data = match path {
            // RaceRoster shows 36% of a circle over a faint track.
            "icons/race-running.svg" => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="black" stroke-width="1.55" stroke-linecap="round"><circle cx="8" cy="8" r="6.35" opacity=".28"/><path d="M14.35 8 A6.35 6.35 0 0 1 3.952 12.893"/></svg>"#.as_slice(),
            "icons/speed.svg" => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 13 16"><path d="M8.6.9 1.1 9.2q-.5.8.4.8h4l-1.7 5.1q-.1.5.4.1l7.4-8.4q.5-.8-.4-.8h-4L9 1.1q.1-.6-.4-.2Z"/></svg>"#.as_slice(),
            "icons/speed-double.svg" => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 16"><path d="M8.6.9 1.1 9.2q-.5.8.4.8h4l-1.7 5.1q-.1.5.4.1l3.6-4.1H6.5c-1.5 0-2.1-1.5-1.2-2.6L7.5 6 9 1.1q.1-.6-.4-.2Z"/><path transform="translate(5 0)" d="M8.6.9 1.1 9.2q-.5.8.4.8h4l-1.7 5.1q-.1.5.4.1l7.4-8.4q.5-.8-.4-.8h-4L9 1.1q.1-.6-.4-.2Z"/></svg>"#.as_slice(),
            "icons/diamond-filled.svg" => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M9.4 2.1a3.7 3.7 0 0 1 5.2 0l7.3 7.3a3.7 3.7 0 0 1 0 5.2l-7.3 7.3a3.7 3.7 0 0 1-5.2 0l-7.3-7.3a3.7 3.7 0 0 1 0-5.2Z"/></svg>"#.as_slice(),
            "brand.svg" => asset!("shared/brand/cala-wordmark.inline.svg"),
            "island.svg" => {
                return Ok(Some(Cow::Owned(
                    include_str!("../../../assets/shared/brand/cala-island-semicircle.svg")
                        .replacen("viewBox=", r#"width="84" height="84" viewBox="#, 1)
                        .replace("id=\"transparent\"", "display=\"none\"")
                        .into_bytes(),
                )))
            }
            "cline.png" => asset!("shared/agents/cline.png"),
            "codebuddy.png" => asset!("shared/agents/codebuddy.png"),
            "dsh.png" => asset!("shared/agents/dsh.png"),
            "grok.png" => asset!("shared/agents/grok.png"),
            "hermes.png" => asset!("shared/agents/hermes.png"),
            "kilo.png" => asset!("shared/agents/kilo.png"),
            "kimi.png" => asset!("shared/agents/kimi.png"),
            "kiro.png" => asset!("shared/agents/kiro.png"),
            "mimo.png" => asset!("shared/agents/mimo.png"),
            "minimax.png" => asset!("shared/agents/minimax.png"),
            "muse.png" => asset!("shared/agents/muse.png"),
            "qoder.png" => asset!("shared/agents/qoder.png"),
            "qwen.png" => asset!("shared/agents/qwen.png"),
            "trae.png" => asset!("shared/agents/trae.png"),
            "zcode.png" => asset!("shared/agents/zcode.png"),
            "antigravity.svg" => asset!("shared/agents/antigravity.svg"),
            "puffin.svg" => asset!("shared/bot/puffin.svg"),
            "puffin-dark.svg"=> asset!("shared/bot/puffin-dark.svg"),
            "icons/github.svg" => asset!("shared/integrations/github.inline.svg"),
            "icons/slack.svg" => asset!("shared/integrations/slack.svg"),
            "icons/puffin.svg" => asset!("shared/bot/puffin.inline.svg"),
            "icons/brand.svg" => asset!("shared/brand/cala-wordmark.inline.svg"),
            "icons/codex.svg" => asset!("shared/agents/openai.inline.svg"),
            "icons/claude.svg" => asset!("shared/agents/claude.inline.svg"),
            "icons/pi.svg" => asset!("shared/agents/pi.inline.svg"),
            "icons/token-stack.svg" => asset!("desktop/monitor/token-stack.inline.svg"),
            "device/android.svg" => asset!("shared/devices/android.svg"),
            "device/desktop.svg" => asset!("shared/devices/desktop.svg"),
            "device/duo.svg" => asset!("shared/devices/duo.svg"),
            "device/generic.svg" => asset!("shared/devices/generic.svg"),
            "device/ipad.svg" => asset!("shared/devices/ipad.svg"),
            "device/laptop.svg" => asset!("shared/devices/laptop.svg"),
            "device/mini.svg" => asset!("shared/devices/mini.svg"),
            "device/phone.svg" => asset!("shared/devices/phone.svg"),
            "device/server.svg" => asset!("shared/devices/server.svg"),
            "device/studio.svg" => asset!("shared/devices/studio.svg"),
            "feishu.png" => asset!("shared/integrations/feishu.png"),
            "gmail.svg" => asset!("shared/integrations/gmail.inline.svg"),
            "slack.svg" => asset!("shared/integrations/slack.svg"),
            "icons/opencode.svg" => asset!("shared/agents/opencode.inline.svg"),
            "icons/copilot.svg" => asset!("shared/agents/copilot.inline.svg"),
            "zh-CN.svg" => flag!("cn"),
            "ja.svg" => flag!("jp"),
            "ko.svg" => flag!("kr"),
            "fr.svg" => flag!("fr"),
            "es.svg" => flag!("es"),
            "en.svg" => flag!("us"),
            "day.png" => asset!("desktop/setup/cove-day.png"),
            "night.jpg" => asset!("desktop/setup/cove-night.jpg"),
            "dock-dark.svg" | "dock-light.svg" => {
                let svg = if path == "dock-light.svg" {
                    include_str!("../../../assets/desktop/cala-macos-light.svg")
                } else {
                    include_str!("../../../assets/desktop/cala-macos.svg")
                };
                return Ok(Some(Cow::Owned(
                    svg.replacen(r#"width="1024" height="1024""#, r#"width="40" height="40""#, 1)
                        .into_bytes(),
                )))
            }
            "sun.svg" | "moon.svg" | "stars.svg" => {
                let sky = include_str!("../../../assets/desktop/theme/sky.inline.svg");
                let (sun, rest) = sky.split_once("<g class=\"brand-moon\">").unwrap();
                let (moon, stars) = rest.split_once("<g class=\"brand-stars\"").unwrap();
                let svg = match path {
                    "sun.svg" => format!("{sun}</svg>"),
                    "moon.svg" => format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48"><g>{moon}</svg>"#),
                    _ => format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48"><g{stars}"#),
                };
                return Ok(Some(Cow::Owned(svg.into_bytes())));
            }
            _ => return gpui_kit_assets::AllAssets.load(path),
        };
        Ok(Some(Cow::Borrowed(data)))
    }
    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        gpui_kit_assets::AllAssets.list(path)
    }
}
#[derive(Clone, Copy)]
pub struct Colors {
    pub dark: bool,
    pub bg: Hsla,
    pub panel: Hsla,
    pub card: Hsla,
    pub line: Hsla,
    pub seam: Hsla,
    pub surface: Hsla,
    pub selected: Hsla,
    pub weak: Hsla,
    pub text: Hsla,
    pub sub: Hsla,
    pub muted: Hsla,
    pub accent: Hsla,
    pub ink: Hsla,
    pub red: Hsla,
    pub attention: Hsla,
    pub work: Hsla,
    pub done: Hsla,
    pub info: Hsla,
}
impl Colors {
    pub fn new(dark: bool) -> Self {
        let c = |l, d| Hsla::from(rgb(if dark { d } else { l }));
        let seam = c(0x1c1c24, 0xececf0).opacity(if dark { 0.12 } else { 0.13 });
        Self {
            dark,
            bg: c(0xf7f7f8, 0x141416),
            panel: c(0xfdfdfd, 0x111113),
            card: c(0xffffff, 0x252527),
            line: if dark {
                Hsla::from(rgb(0xc4d4f5)).opacity(0.12)
            } else {
                seam.opacity(0.68)
            },
            seam,
            // --session-surface is 48% card, 52% canvas in sRGB.
            surface: c(0xfbfbfb, 0x1c1c1e),
            selected: c(0xeaeaec, 0x303033),
            weak: c(0xf5f5f6, 0x303033),
            text: c(0x202023, 0xd6d6d8),
            sub: c(0x515159, 0xaeaeb2),
            muted: c(0x696972, 0x99999f),
            accent: c(0x465987, 0xa5b1dc),
            ink: c(0xffffff, 0x181921),
            red: c(0xa83530, 0xf69b94),
            attention: c(0xb04c13, 0xf4bc76),
            work: c(0x3866c1, 0x9fabf7),
            done: c(0x1d6e4f, 0x83d4ac),
            info: c(0x506491, 0xa8b5de),
        }
    }
    // CSS color-mix weights sRGB channels by alpha when one color is translucent.
    pub fn tinted_seam(self, color: Hsla, weight: f32) -> Hsla {
        let alpha = weight + (1. - weight) * self.seam.a;
        self.seam.blend(color.opacity(weight / alpha)).alpha(alpha)
    }
    // Single-density Linux controls snap the entire seam to one pixel.
    // Match the lighter antialiased outline of the desktop form.
    pub fn control_border(self) -> Hsla {
        if cfg!(target_os = "linux") && !self.dark {
            self.seam.opacity(0.85)
        } else {
            self.seam
        }
    }
    pub fn control_surface(self) -> Hsla {
        gpui::white().opacity(if self.dark { 0.04 } else { 0.64 })
    }
    pub fn neutral_action(self) -> Self {
        let accent = Hsla::from(rgb(if self.dark { 0x252529 } else { 0xe9e9ed }));
        let ink = Hsla::from(rgb(if self.dark { 0xb7c0e0 } else { 0x424656 }));
        Self {
            accent,
            ink,
            info: accent.blend(ink.opacity(0.08)),
            ..self
        }
    }
    pub fn destructive(self) -> Self {
        Self {
            accent: self.red,
            info: self.red.opacity(0.85),
            ..self
        }
    }

    pub fn focus(self) -> Hsla {
        rgb(if self.dark { 0xa7b5cb } else { 0x6074a4 }).into()
    }
    pub fn focus_ring(self, width: f32, alpha: f32) -> Vec<BoxShadow> {
        vec![BoxShadow {
            inset: false,
            color: self.focus().opacity(alpha),
            offset: Point::default(),
            blur_radius: px(0.),
            spread_radius: px(width),
        }]
    }
    pub fn focus_outline(self) -> Vec<BoxShadow> {
        let mut ring = self.focus_ring(4., 1.);
        ring.push(BoxShadow {
            color: self.card,
            spread_radius: px(2.),
            ..ring[0]
        });
        ring
    }
    pub fn unread_dot(self) -> Hsla {
        rgb(if self.dark { 0x3988ff } else { 0x4879cb }).into()
    }
    pub fn lane(self, i: usize) -> Hsla {
        [self.attention, self.work, self.done][i]
    }
    pub fn lane_bg(self) -> Hsla {
        rgb(if self.dark { 0x1d1d1e } else { 0xf9f9f9 }).into()
    }
}
// File editors and chat fences use different palettes in Cala. Keep a
// stable Arc for each so GPUI can reuse highlighted runs when scrolling.
pub fn syntax_theme(
    dark: bool,
    file: bool,
) -> std::sync::Arc<gpui_component::highlighter::HighlightTheme> {
    use gpui_component::highlighter::HighlightTheme;
    use std::sync::{Arc, OnceLock};
    static THEMES: [OnceLock<Arc<HighlightTheme>>; 4] = [const { OnceLock::new() }; 4];
    THEMES[usize::from(dark) + 2 * usize::from(file)].get_or_init(|| {
        let mut t = if dark { HighlightTheme::default_dark() } else { HighlightTheme::default_light() };
        let c = Colors::new(dark);
        let (keyword, string, name, number) = if file {
            if dark { (rgb(0xc4a2ec).into(), rgb(0x93c8a7).into(), rgb(0x8ec5ed).into(), rgb(0xe7b183).into()) }
            else { (rgb(0x75429b).into(), rgb(0x256448).into(), rgb(0x155d84).into(), rgb(0x92521f).into()) }
        } else {
            (c.info, c.done, c.info, c.attention)
        };
        let style = &mut Arc::make_mut(&mut t).style;
        style.editor_foreground = Some(c.text);
        let background = if file { c.surface } else { c.bg };
        style.editor_background = Some(background);
        style.editor_gutter_background = Some(background);
        style.editor_active_line = None;
        style.editor_line_number = Some(c.sub);
        style.editor_active_line_number = Some(c.sub);
        let comment = json!({"color":c.sub, "font_style":"italic"});
        style.syntax = serde_json::from_value(json!({
            "keyword":{"color":keyword}, "preproc":{"color":keyword},
            "string":{"color":string}, "string.escape":{"color":string}, "string.regex":{"color":string},
            "number":{"color":number}, "boolean":{"color":number}, "constant":{"color":number},
            "type":{"color":name}, "function":{"color":name}, "constructor":{"color":name},
            "tag":{"color":name}, "attribute":{"color": if file { name } else { string }},
            "property":{"color": if file { name } else { c.text }},
            "label":{"color":name}, "link_uri":{"color":name},
            "text.literal":{"color":string}, "punctuation.special":{"color":keyword},
            "punctuation.list_marker":{"color":keyword},
            "variable.special":{"color": if file { c.text } else {number}},
            "variable":{"color": if file { name } else {c.text}},
            "comment":comment, "comment.doc":comment
        })).expect("valid desktop syntax colors");
        t
    }).clone()
}
/// Each track spans the viewport in its own axis. Including the opposite
/// track would stop the thumb one gutter short of the last pixels.
pub fn viewport_tracks(scroll: &ScrollHandle, right: f32, bottom: f32) -> Div {
    use gpui_base::Scrollbar;
    div()
        .absolute()
        .inset_0()
        .child(
            div().absolute().inset_0().right(px(right)).child(
                Scrollbar::horizontal(scroll)
                    .id("viewport-x")
                    .viewport_from_layout(),
            ),
        )
        .child(
            div().absolute().inset_0().bottom(px(bottom)).child(
                Scrollbar::vertical(scroll)
                    .id("viewport-y")
                    .viewport_from_layout(),
            ),
        )
}

/// Layout space reserved by a thin native scrollbar on this desktop.
pub fn scrollbar_gutter(cx: &App) -> f32 {
    if cx.should_auto_hide_scrollbars() {
        0.
    } else if cfg!(target_os = "linux") {
        10.
    } else {
        11.
    }
}

// Use the platform's overlay policy. GPUI Component defaults to hover-only
// even when the desktop requests a permanent scrollbar.
pub fn style_scrollbars(dark: bool, cx: &mut App) {
    let gutter = scrollbar_gutter(cx);
    let theme = gpui_base::Theme::global_mut(cx);
    let ink = if dark { gpui::white() } else { gpui::black() };
    if gutter == 0. {
        let styles = gpui_base::ScrollbarStyles::default()
            .thumb(|s| s.width(px(6.)).inset(px(1.5)).bg(ink.opacity(0.5)))
            .thumb_hover(|s| s.width(px(8.)).bg(ink.opacity(0.62)))
            .thumb_active(|s| s.width(px(8.)).bg(ink.opacity(0.7)));
        let motion = theme
            .scrollbar
            .motion()
            .with_enter(Duration::ZERO)
            .with_idle(Duration::from_millis(500))
            .with_exit(Duration::from_millis(250));
        theme.scrollbar = theme
            .scrollbar
            .clone()
            .with_mode(gpui_base::ScrollbarMode::Scrolling)
            .with_styles(styles)
            .with_motion(motion);
        return;
    }
    let mac = cfg!(target_os = "macos");
    let track = rgb(match (dark, mac) {
        (false, true) => 0xfafafa,
        (false, false) => 0xfcfcfc,
        (true, true) => 0x2c2c2c,
        (true, false) => 0x202020,
    })
    .into();
    let edge = if mac {
        ink.opacity(0.074)
    } else {
        transparent_black()
    };
    let styles = gpui_base::ScrollbarStyles::default()
        .track(|s| s.bg(track).border_color(edge).width(px(gutter)))
        .thumb(|s| {
            s.width(px(6.))
                .min_length(px(if mac { 22. } else { 36. }))
                .inset(px(2.))
                .radius(px(3.))
                .bg(ink.opacity(if mac { 0.23 } else { 0.45 }))
        })
        .thumb_hover(|s| s.bg(ink.opacity(0.58)))
        .thumb_active(|s| s.bg(ink.opacity(0.65)));
    theme.scrollbar = theme
        .scrollbar
        .clone()
        .with_mode(gpui_base::ScrollbarMode::Always)
        .with_styles(styles);
}

pub fn list_height_hint(scroll: &ListState, height: Pixels) -> impl IntoElement {
    // GPUI drops all size estimates on a width change. Restore
    // offscreen rows before the first wheel gesture or thumb drag.
    let measured = scroll.clone();
    canvas(
        move |bounds, _, cx| {
            if bounds.size.width != measured.viewport_bounds().size.width {
                cx.defer(move |_| {
                    measured.with_uniform_item_height(height);
                });
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

// GPUI snaps each absolute dimension before laying out the list. Use
// cumulative advances so fractional line heights do not drift down a column.
pub fn row_leading(w: &Window, height: f32, index: usize) -> Pixels {
    let start = px(height * index as f32);
    w.pixel_snap(start + px(height)) - w.pixel_snap(start)
}
// Match the scoped desktop CSS keyframes. The animation id belongs to
// the visible page, so data updates don't restart an entrance.
pub(crate) enum Entrance<'a> {
    Search,
    SessionDialog,
    Tools,
    Bot,
    Side,
    Project(usize),
    Finding(&'a str),
}

impl Entrance<'_> {
    pub(crate) fn reveal<E: Styled + IntoElement + 'static>(
        self,
        element: E,
        cx: &App,
    ) -> AnyElement {
        if cx.reduce_motion() {
            return element.into_any_element();
        }
        let (id, ms, opacity, dx, dy): (ElementId, _, _, _, _) = match self {
            Self::Search => ("search-in".into(), 220, 0., 0., -6.),
            Self::SessionDialog => ("session-dialog-in".into(), 180, 0.35, 0., 8.),
            Self::Tools => ("tools-in".into(), 180, 0.45, 0., -4.),
            Self::Bot => ("bot-in".into(), 210, 0.25, 0., 5.),
            Self::Side => ("side-in".into(), 180, 0., 8., 0.),
            Self::Project(tab) => (("project-in", tab).into(), 180, 0., 0., 4.),
            Self::Finding(key) => (
                SharedString::from(format!("finding-in:{key}")).into(),
                200,
                0.,
                7.,
                0.,
            ),
        };
        let ease = if matches!(self, Self::Project(_) | Self::Finding(_)) {
            gpui_base::animation::cubic_bezier(0., 0., 0.58, 1.)
        } else {
            gpui_base::animation::cubic_bezier(0.22, 1., 0.36, 1.)
        };
        element
            .with_animation(
                id,
                Animation::new(Duration::from_millis(ms)).with_easing(ease),
                move |view, t| {
                    let view = view.opacity(opacity + (1. - opacity) * t);
                    if dx != 0. {
                        view.left(px(dx * (1. - t)))
                    } else {
                        view.top(px(dy * (1. - t)))
                    }
                },
            )
            .into_any_element()
    }
}

pub fn row() -> Div {
    div().flex().flex_row().items_center().min_w_0()
}
pub fn col() -> Div {
    div().flex().flex_col().min_w_0().min_h_0()
}
pub fn unread_dot(c: Colors, diameter: f32) -> Div {
    div()
        .flex_none()
        .size(px(diameter))
        .rounded_full()
        .bg(c.unread_dot())
}
pub fn spacer() -> Div {
    div().flex_1().min_w_0().min_h_0()
}
pub fn label(text: impl Into<SharedString>, style: ty::Style, color: Hsla) -> Div {
    div()
        .typography(style)
        .text_color(color)
        .truncate()
        .child(text.into())
}
// Chromium on Linux uses a saturated selection with white type for
// selectable page content. Editors have their own translucent selection.
pub fn selection_fill(cx: &App) -> Hsla {
    if cfg!(target_os = "linux") {
        rgb(0x3367d1).into()
    } else {
        gpui_component::ActiveTheme::theme(cx).selection
    }
}

pub fn selectable_label(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    style: ty::Style,
    color: Hsla,
) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(id)
        .role(gpui::Role::Label)
        .aria_value(text.clone())
        .typography(style)
        .text_color(color)
        .overflow_hidden()
        .whitespace_nowrap()
        .cursor(CursorStyle::IBeam)
        .child(single_line::SingleLine::new(text))
}
// Core Text can substitute CJK Symbols for the middle dot even in an
// English model name. Use a Latin dot for UI separators like Chromium.
// Keep the original text (including spaces) for search and accessibility.
pub fn model_label(text: impl Into<SharedString>, style: ty::Style, color: Hsla) -> Div {
    let text = text.into();
    #[cfg(target_os = "macos")]
    if text.contains(" · ") {
        let dots = text
            .match_indices(" · ")
            .map(|(i, _)| i + 1..i + 1 + '·'.len_utf8());
        let content = StyledText::new(text.clone())
            .with_highlights(dots.clone().map(|r| (r, HighlightStyle::default())))
            .with_font_family_overrides(dots.map(|r| (r, "Arial".into())));
        return div()
            .typography(style)
            .text_color(color)
            .truncate()
            .child(content);
    }
    label(text, style, color)
}
pub fn speed_label(id: &str) -> String {
    match id {
        "" | "default" => tr("standardSpeed"),
        "priority" | "fast" => "Fast".into(),
        "ultrafast" => "Ultrafast".into(),
        s => s.into(),
    }
}
pub fn speed_mark(id: &str, color: Hsla) -> Option<AnyElement> {
    let double = id == "ultrafast";
    match id {
        "" | "default" => None,
        "priority" | "fast" | "ultrafast" => Some(
            icon(if double { "speed-double" } else { "speed" }, 16., color)
                .w(px(if double { 18. } else { 13. }))
                .into_any_element(),
        ),
        _ => Some(label(id.to_owned(), ty::CONTROL, color).into_any_element()),
    }
}
pub fn icon(name: &str, size: f32, color: Hsla) -> Svg {
    // GPUI rotates the sprite at presentation time and honors reduced
    // motion without invalidating the sidebar or the transcript.
    let (name, period) = match name {
        "project-working" => ("circle-dashed", Some(7000)),
        "circle-dashed" => (name, Some(8000)),
        "session-working" => ("loader-circle", Some(1000)),
        "loader-circle" => (name, Some(950)),
        "race-running" => (name, Some(1250)),
        "history" => ("rotate-ccw-clock", None),
        "trash-2" => ("trash", None),
        "circle-help" => ("circle-question-mark", None),
        other => (other, None),
    };
    svg()
        .path(format!("icons/{name}.svg"))
        .when_some(period, |v, ms| {
            v.with_timed_transformation(
                TimedTransformation::rotation(Duration::from_millis(ms), Transformation::default())
                    .with_max_fps(30.),
            )
        })
        .size(px(size))
        .flex_none()
        .text_color(color)
}
// A background hit area has no keyboard or screen reader action of its own.
pub fn click_area<T: 'static>(
    id: impl Into<ElementId>,
    cx: &Context<T>,
    f: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
) -> Stateful<Div> {
    row()
        .id(id)
        .cursor_pointer()
        .on_click(cx.listener(move |app, _, w, cx| {
            cx.stop_propagation();
            f(app, w, cx);
            cx.notify()
        }))
}
// All ordinary commands are buttons, including icon-only buttons. A more
// specific control (menu item, tab, etc.) can supply its own role and focus.
pub fn action<T: 'static>(
    id: impl Into<ElementId>,
    cx: &Context<T>,
    f: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
) -> Stateful<Div> {
    click_area(id, cx, f).key_button(Theme::global(cx).ring)
}
pub fn trigger(
    id: impl Into<ElementId>,
    cx: &Cx,
    click: impl Fn(&mut Cala, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    let bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::default()));
    let capture = bounds.clone();
    action(id, cx, move |a, w, cx| {
        a.popup.trigger = bounds.get();
        click(a, w, cx)
    })
    .relative()
    .child(
        canvas(move |b, _, _| capture.set(b), |_, _, _, _| {})
            .absolute()
            .inset_0(),
    )
}
/// An inset shadow keeps focus visible on transparent buttons without
/// changing the layout or covering their label.
pub trait ButtonNavigation {
    fn key_button(self, color: Hsla) -> Self;
    fn switch_label(self, label: impl Into<SharedString>, on: bool) -> Self;
}
impl ButtonNavigation for Stateful<Div> {
    fn switch_label(self, label: impl Into<SharedString>, on: bool) -> Self {
        self.role(gpui::Role::Switch)
            .aria_label(label)
            .aria_toggled(if on {
                gpui::Toggled::True
            } else {
                gpui::Toggled::False
            })
    }
    fn key_button(self, color: Hsla) -> Self {
        self.role(gpui::Role::Button)
            .tab_index(0)
            .focus_visible(move |s| {
                s.shadow(vec![BoxShadow {
                    color,
                    inset: true,
                    offset: Point::default(),
                    blur_radius: px(0.),
                    spread_radius: px(2.),
                }])
            })
    }
}

pub trait ToolLabel {
    fn tool_label(self, name: impl Into<SharedString>) -> Self;
}
impl ToolLabel for Stateful<Div> {
    fn tool_label(self, name: impl Into<SharedString>) -> Self {
        let name = name.into();
        self.role(gpui::Role::Button)
            .aria_label(name.clone())
            .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(name.clone()).build(w, cx))
    }
}
pub fn tool<T: 'static>(
    id: impl Into<ElementId>,
    name: &str,
    c: Colors,
    cx: &Context<T>,
    f: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
) -> Stateful<Div> {
    tool_sized(id, name, 16., c, cx, f)
}
pub fn tool_sized<T: 'static>(
    id: impl Into<ElementId>,
    name: &str,
    icon_size: f32,
    c: Colors,
    cx: &Context<T>,
    f: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
) -> Stateful<Div> {
    action(id, cx, f)
        .size(px(28.))
        .flex_none()
        .rounded(px(7.))
        .justify_center()
        .hover(move |s| s.bg(c.selected))
        .active(move |s| s.bg(c.seam))
        .child(icon(name, icon_size, c.sub))
}
// The file tree, transcript search and document find share .files-field.
pub fn files_field(
    field: &Entity<InputState>,
    glyph: f32,
    name: &str,
    c: Colors,
    w: &Window,
    cx: &App,
) -> Div {
    let focused = field.focus_handle(cx).is_focused(w);
    row()
        .min_w_0()
        .rounded(px(10.))
        .border_1()
        .border_color(if focused { c.focus() } else { c.seam })
        .bg(c.card)
        .when(focused, |v| v.shadow(c.focus_ring(2., 0.18)))
        .child(icon(
            "search",
            glyph,
            if focused { c.focus() } else { c.sub },
        ))
        .child(
            Input::new(field)
                .aria_label(tr(name))
                .flex_1()
                .min_w_0()
                .p_0()
                .appearance(false)
                .bordered(false)
                .focus_bordered(false)
                .text_size(ty::BODY.size())
                .font_weight(FontWeight::NORMAL),
        )
}

pub fn find_controls<T: 'static>(
    field: &Entity<InputState>,
    name: &str,
    (result, count): (String, usize),
    c: Colors,
    w: &Window,
    cx: &Context<T>,
    step: impl Fn(&mut T, i32, &mut Window, &mut Context<T>) + Copy + 'static,
) -> Div {
    let arrow = |id: &'static str, glyph: &'static str, title: &'static str, delta| {
        if count == 0 {
            return row()
                .id(id)
                .size(px(28.))
                .flex_none()
                .justify_center()
                .opacity(0.4)
                .child(icon(glyph, 15., c.sub))
                .tool_label(tr(title));
        }
        tool_sized(id, glyph, 15., c, cx, move |a, w, cx| step(a, delta, w, cx))
            .tool_label(tr(title))
    };
    files_field(field, 14., name, c, w, cx)
        .h(px(34.))
        .flex_none()
        .gap(px(4.))
        .pl(px(8.))
        .pr(px(2.))
        .child(label(result, ty::CONTROL, c.sub).font_features(tabular_numbers()))
        .child(arrow("prev", "arrow-up", "previousMatch", -1))
        .child(arrow("next", "arrow-down", "nextMatch", 1))
        .child(
            tool_sized("done", "x", 15., c, cx, move |a, w, cx| step(a, 0, w, cx))
                .tool_label(tr("closeNamed").replace("{name}", &tr(name))),
        )
}
pub fn workspace_button(
    id: impl Into<ElementId>,
    glyph: &str,
    key: &str,
    c: Colors,
    cx: &Cx,
    f: impl Fn(&mut Cala, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    let text = tr(key);
    action(id, cx, f)
        .aria_label(text.clone())
        .h(px(34.))
        .flex_none()
        .justify_center()
        .rounded(px(8.))
        .px(px(12.))
        .gap(px(4.))
        .bg(if c.dark { c.surface } else { c.card })
        .border_1()
        .border_color(c.seam)
        .hover(move |s| s.bg(c.weak))
        .when(!glyph.is_empty(), |v| v.child(icon(glyph, 16., c.text)))
        .typography(ty::FIELD_LABEL)
        .child(div().truncate().text_color(c.text).child(text))
}
pub fn button<T: 'static>(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    primary: bool,
    c: Colors,
    cx: &Context<T>,
    f: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
) -> Stateful<Div> {
    let text = text.into();
    action(id, cx, f)
        .aria_label(text.clone())
        .h(px(32.))
        .px(px(12.))
        .gap(px(5.))
        .justify_center()
        .rounded(px(8.))
        .border_1()
        .border_color(if primary { c.accent } else { c.seam })
        .bg(if primary { c.accent } else { c.card })
        .hover(move |s| s.bg(if primary { c.info } else { c.weak }))
        .active(|s| s.opacity(0.8))
        .typography(if primary {
            ty::PRIMARY_BUTTON
        } else {
            ty::BUTTON
        })
        .text_color(if primary { c.ink } else { c.text })
        .child(div().truncate().child(text))
}
// Keep pointer and keyboard targets identical across tools and PTY panes.
pub fn splitter_mark(
    handle: Stateful<Div>,
    horizontal: bool,
    outlined: bool,
    c: Colors,
) -> Stateful<Div> {
    handle
        .text_color(transparent_black())
        .hover(move |s| s.text_color(c.focus()))
        .when(outlined, |v| {
            v.text_color(c.focus()).child(
                div()
                    .absolute()
                    .top(px(-4.))
                    .bottom(px(-4.))
                    .left(px(-4.))
                    .right(px(-4.))
                    .border_2()
                    .border_color(c.focus()),
            )
        })
        .child(
            canvas(
                |_, _, _| (),
                |bounds, _, w, _| {
                    let color = w.text_style().color;
                    if color.a > 0. {
                        w.paint_quad(fill(bounds, color));
                    }
                },
            )
            .flex_none()
            .when(horizontal, |v| v.w_full().h(px(3.)))
            .when(!horizontal, |v| v.h_full().w(px(3.))),
        )
}

/// The lane badge and race progress share the same digit roll. Keep the
/// containing button in place, including during rapid changes of direction.
#[derive(IntoElement)]
pub struct RollingCount {
    pub value: usize,
    pub color: Hsla,
    pub stage: Option<Hsla>,
}

#[derive(Clone, Copy)]
struct CountRoll {
    from: usize,
    to: usize,
    started: std::time::Instant,
    progress: f32,
    pulse: f32,
}

impl CountRoll {
    fn settled(n: usize, now: std::time::Instant) -> Self {
        Self {
            from: n,
            to: n,
            started: now,
            progress: 1.,
            pulse: 0.,
        }
    }

    fn sample(self, now: std::time::Instant, stage: bool) -> (f32, f32, bool) {
        if self.from == self.to {
            return (1., 0., false);
        }
        let ease = gpui_base::animation::cubic_bezier(0.22, 1., 0.36, 1.);
        let ms = now.duration_since(self.started).as_secs_f32() * 1000.;
        let delay = if self.progress == 0. { 45. } else { 0. };
        let t = ease(((ms - delay) / 290.).clamp(0., 1.));
        let roll = self.progress + (1. - self.progress) * t;
        let rising = stage && self.from < self.to;
        let pulse = if !rising {
            self.pulse * (1. - t)
        } else if ms < 264. {
            self.pulse + (1. - self.pulse) * ease(ms / 264.)
        } else {
            1. - ease(((ms - 264.) / 616.).min(1.))
        };
        (roll, pulse, ms < if rising { 880. } else { delay + 290. })
    }

    fn retarget(&mut self, n: usize, now: std::time::Instant, stage: bool) {
        if self.to == n {
            return;
        }
        let (roll, pulse, _) = self.sample(now, stage);
        // On reversal the two labels exchange roles at the same positions.
        self.progress = if self.from == n { 1. - roll } else { 0. };
        self.pulse = pulse;
        self.from = self.to;
        self.to = n;
        self.started = now;
    }
}

impl RenderOnce for RollingCount {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let n = self.value;
        let now = std::time::Instant::now();
        let state = w.use_state(cx, |_, _| std::cell::Cell::new(CountRoll::settled(n, now)));
        let state = state.read(cx);
        let mut motion = state.get();
        if cx.reduce_motion() {
            motion = CountRoll::settled(n, now);
        } else {
            motion.retarget(n, now, self.stage.is_some());
        }
        state.set(motion);
        let from = motion.from;
        let (roll, pulse, running) = motion.sample(now, self.stage.is_some());
        if running {
            w.request_animation_frame();
        }
        let stage = self.stage.is_some();
        let scale = 1. + 0.12 * pulse;
        let height = if stage { 22. } else { 15. };
        let travel = if stage { 14. * 1.45 } else { 15. * 1.05 } * scale;
        let sign = if from < n { 1. } else { -1. };
        let digit = |value: usize| {
            label(
                value.to_string(),
                if stage {
                    ty::stage_count(scale)
                } else {
                    ty::CONTROL_TITLE
                },
                self.color,
            )
            .font_features(tabular_numbers())
        };
        let counter = row()
            .flex_none()
            .h(px(height))
            .justify_center()
            .relative()
            .overflow_hidden()
            .when(stage, |s| s.min_w(px(24.)).px(px(8.)))
            .child(digit(n).relative().top(px((1. - roll) * travel * sign)))
            .when(roll < 1., |s| {
                s.child(
                    row()
                        .absolute()
                        .inset_0()
                        .justify_center()
                        .child(digit(from).relative().top(px(-roll * travel * sign))),
                )
            });
        row()
            .relative()
            .flex_none()
            .when_some(self.stage, |s, tone| {
                s.child(
                    div()
                        .absolute()
                        .inset(px(-height * (scale - 1.) * 0.5))
                        .rounded(px(7. * scale))
                        .bg(tone.opacity(0.09 + 0.15 * pulse)),
                )
            })
            .child(counter)
    }
}

pub fn separator(c: Colors) -> Div {
    div().w_full().flex_none().h(px(1.)).bg(c.line)
}
pub fn divider(c: Colors) -> Div {
    div().h(px(12.)).flex_none().w(px(1.)).bg(c.seam)
}
pub fn chip(text: impl Into<SharedString>, color: Hsla) -> Div {
    row()
        .px(px(8.))
        .h(px(23.))
        .rounded(px(6.))
        .gap(px(4.))
        .bg(color.opacity(0.09))
        .child(label(text, ty::CONTROL, color))
}
pub fn first<'a>(a: &'a str, b: &'a str) -> &'a str {
    if a.is_empty() { b } else { a }
}
pub fn prose_font() -> Font {
    let mut body = gpui::font(".SystemUIFont");
    body.features = tabular_numbers();
    body.fallbacks = Some(FontFallbacks(std::sync::Arc::new(vec![
        cjk_family().into(),
    ])));
    body
}

pub fn tabular_numbers() -> FontFeatures {
    static FEATURES: std::sync::LazyLock<FontFeatures> =
        std::sync::LazyLock::new(|| FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])));
    FEATURES.clone()
}
pub fn duration(ms: i64) -> String {
    let (h, m, s) = match &*gpui_component::locale() {
        "zh-CN" => ("小时", "分钟", "秒"),
        "zh-TW" => (" 小時", " 分鐘", " 秒"),
        "ko" => ("시간", "분", "초"),
        "es" | "fr" => ("h", "min", "s"),
        _ => ("h", "m", "s"),
    };
    let secs = ms / 1000;
    if secs < 60 {
        format!("{secs}{s}")
    } else if secs < 3600 {
        format!("{}{m} {}{s}", secs / 60, secs % 60)
    } else {
        format!("{}{h} {}{m}", secs / 3600, secs % 3600 / 60)
    }
}
pub fn agent_mark(agent: &str, size: f32, c: Colors) -> AnyElement {
    match agent {
        "agy" | "antigravity" => img("antigravity.svg")
            .size(px(size))
            .flex_none()
            .into_any_element(),
        "opencode" => row()
            .size(px(size))
            .flex_none()
            .justify_center()
            .child(
                div()
                    .w(px(size * 0.8))
                    .h_full()
                    .bg(c.text)
                    .p(px(size * 0.2))
                    .child(
                        col()
                            .h_full()
                            .bg(c.card)
                            .justify_end()
                            .child(div().h(px(size * 0.4)).bg(rgb(0x77717d))),
                    ),
            )
            .into_any_element(),
        "traecli" => img("trae.png")
            .size(px(size))
            .flex_none()
            .into_any_element(),
        "cline" | "codebuddy" | "dsh" | "grok" | "hermes" | "kilo" | "kimi" | "kiro" | "mimo"
        | "minimax" | "muse" | "qoder" | "qwen" | "trae" | "zcode" => {
            img(SharedString::from(format!("{agent}.png")))
                .size(px(size))
                .flex_none()
                .into_any_element()
        }
        _ => icon(
            agent_icon(agent),
            size,
            if agent == "claude" {
                rgb(0xd97757).into()
            } else {
                c.text
            },
        )
        .into_any_element(),
    }
}
pub fn agent_icon(name: &str) -> &'static str {
    match name {
        "codex" => "codex",
        "claude" => "claude",
        "pi" => "pi",
        "opencode" => "opencode",
        "copilot" => "copilot",
        _ => "bot",
    }
}

pub fn toggle(on: bool, c: Colors) -> Div {
    row()
        .flex_none()
        .w(px(42.))
        .h(px(24.))
        .p(px(3.))
        .rounded_full()
        .bg(if on {
            c.accent
        } else if c.dark {
            rgb(0x505052).into()
        } else {
            rgb(0xd0d0d3).into()
        })
        .when(on, |v| v.justify_end())
        .child(div().size(px(18.)).rounded_full().shadow_sm().bg(if on {
            c.ink
        } else {
            gpui::white()
        }))
}
pub fn segment<T: 'static>(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    selected: bool,
    c: Colors,
    cx: &Context<T>,
    activate: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
) -> Stateful<Div> {
    let text = text.into();
    action(id, cx, activate)
        .aria_selected(selected)
        .aria_label(text.clone())
        .h_full()
        .flex_1()
        .rounded(px(8.))
        .justify_center()
        .when(selected, |v| v.bg(c.card).shadow_sm())
        .when(!selected, |v| v.hover(move |s| s.bg(c.selected)))
        .child(label(
            text,
            ty::CONTROL_ACTION,
            if selected { c.accent } else { c.sub },
        ))
}
pub fn option_line<T: 'static>(
    id: impl Into<ElementId>,
    symbol: Option<AnyElement>,
    text: impl Into<SharedString>,
    c: Colors,
    cx: &Context<T>,
    activate: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
) -> Stateful<Div> {
    let text = text.into();
    action(id, cx, activate)
        .aria_label(text.clone())
        .h(px(40.))
        .flex_none()
        .px(px(12.))
        .gap(px(10.))
        .rounded(px(9.))
        .border_1()
        .border_color(c.seam)
        .bg(c.card)
        .hover(move |s| s.border_color(c.muted))
        .children(symbol)
        .typography(ty::PICKER)
        .child(div().flex_1().text_color(c.text).truncate().child(text))
        .child(icon("chevrons-up-down", 14., c.muted))
}
pub fn field(name: &str, control: impl IntoElement, c: Colors) -> Div {
    col()
        .flex_1()
        .gap(px(8.))
        .child(label(tr(name), ty::FORM_LABEL, c.text))
        .child(control)
}
pub fn dialog(id: impl Into<ElementId>, width: f32, c: Colors) -> Stateful<Div> {
    col()
        .id(id)
        .occlude()
        .w(px(width))
        .max_w(relative(0.96))
        .rounded(px(18.))
        .border_1()
        .border_color(c.line)
        .bg(c.surface)
        .shadow_lg()
        .overflow_hidden()
        .cursor_default()
        .on_click(|_, _, cx| cx.stop_propagation())
}
pub fn heading(name: impl Into<SharedString>, c: Colors, cx: &Cx) -> Div {
    heading_with_back(name, None, c, cx)
}
pub fn heading_with_back(
    name: impl Into<SharedString>,
    back: Option<Stateful<Div>>,
    c: Colors,
    cx: &Cx,
) -> Div {
    let name = name.into();
    let han = cfg!(target_os = "linux") && contains_han(&name);
    row()
        .flex_none()
        .h(px(54.))
        .pt(px(24.))
        .px(px(24.))
        .children(back.map(|button| button.mr(px(16.))))
        .child(label(name, ty::PAGE, c.text).when(han, |v| v.relative().bottom(px(2.))))
        .child(spacer())
        .child(tool("close", "x", c, cx, Cala::back).tool_label(tr("close")))
}
pub fn hint_key(cmd: &str, c: Colors) -> Div {
    row()
        .h(px(20.))
        .min_w(px(19.))
        .px(px(5.))
        .rounded(px(5.))
        .justify_center()
        .border_1()
        .border_color(c.line)
        .bg(c.bg)
        .child(label(cmd.to_owned(), ty::META, c.sub))
}

pub fn menu_item<T: 'static>(
    id: impl Into<ElementId>,
    symbol: &str,
    text: impl Into<SharedString>,
    c: Colors,
    cx: &Context<T>,
    activate: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
) -> Stateful<Div> {
    let text = text.into();
    action(id, cx, activate)
        .aria_label(text.clone())
        .w_full()
        .flex_none()
        .h(px(34.))
        .px(px(10.))
        .rounded(px(7.))
        .gap(px(9.))
        .hover(move |s| s.bg(c.selected))
        .when(!symbol.is_empty(), |v| v.child(icon(symbol, 15., c.sub)))
        .child(label(text, ty::BODY, c.text).flex_1())
}
pub fn popup(id: impl Into<ElementId>, width: f32, c: Colors) -> Stateful<Div> {
    dialog(id, width, c)
        .rounded(px(13.))
        .bg(c.card)
        .p(px(8.))
        .gap(px(3.))
}
pub fn copy_string<T: 'static>(content: impl Into<String>, cx: &mut Context<T>) {
    cx.write_to_clipboard(ClipboardItem::new_string(content.into()))
}

pub fn file_drag(drag: &DragMoveEvent<ExternalPaths>, w: &mut Window, cx: &mut App) {
    // GPUI converts the platform drag into a pointer move after its
    // input-modality check. Forward that real move once so a drop
    // arriving directly after typing participates in hit testing.
    if w.last_input_was_keyboard() && drag.bounds.contains(&drag.event.position) {
        let event = drag.event.clone();
        w.defer(cx, move |w, cx| {
            if w.last_input_was_keyboard() && cx.has_active_drag() {
                w.dispatch_event(PlatformInput::MouseMove(event), cx);
            }
        });
    }
}

/// Keep file drops above text editors which consume mouse-up for selection.
pub fn drop_surface(
    radius: f32,
    c: Colors,
    cx: &Cx,
    receive: impl Fn(&mut Cala, Vec<std::path::PathBuf>, &mut Window, &mut Cx) + 'static,
) -> Div {
    div()
        .absolute()
        .inset_0()
        .rounded(px(radius))
        .on_drag_move(file_drag)
        .drag_over::<ExternalPaths>(move |v, _, _, _| {
            v.bg(c.info.opacity(0.1)).border_2().border_color(c.info)
        })
        .on_drop(cx.listener(move |a, paths: &ExternalPaths, w, cx| {
            receive(
                a,
                paths.0.iter().filter(|p| p.is_file()).cloned().collect(),
                w,
                cx,
            )
        }))
}

#[cfg(test)]
mod tests {
    use super::{Assets, Colors, syntax_theme};
    use gpui::{AssetSource, SvgRenderer};
    use std::sync::Arc;

    #[test]
    fn reversing_a_count_preserves_both_digits_and_the_pulse() {
        let start = std::time::Instant::now();
        for stage in [false, true] {
            let mut motion = super::CountRoll::settled(9, start);
            motion.retarget(10, start, stage);
            for (ms, value) in [(92, 9), (139, 10)] {
                let now = start + std::time::Duration::from_millis(ms);
                let (roll, pulse, _) = motion.sample(now, stage);
                motion.retarget(value, now, stage);
                let (reverse, next_pulse, _) = motion.sample(now, stage);
                assert!((reverse + roll - 1.).abs() < 0.0001);
                assert!((next_pulse - pulse).abs() < 0.0001);
            }
            assert_eq!(
                motion.sample(start + std::time::Duration::from_secs(2), stage),
                (1., 0., false)
            );
        }
    }

    #[test]
    fn toolbar_icons_keep_the_lucide_paths_and_local_strokes() {
        for (name, stroke) in [
            ("panel-left-open", "1.7"),
            ("panel-left-close", "1.7"),
            ("panels-top-left", "1.75"),
            ("x", "1.6"),
        ] {
            let load = |id: &str| {
                let data = Assets.load(&format!("icons/{id}.svg")).unwrap().unwrap();
                String::from_utf8(data.into_owned()).unwrap()
            };
            let styled = load(&format!("{name}@{stroke}"));
            let attr = format!(r#"stroke-width="{stroke}""#);
            assert!(styled.contains(&attr));
            assert_eq!(styled.replace(&attr, r#"stroke-width="2""#), load(name));
        }
    }

    #[test]
    fn small_color_icons_use_small_rasters() {
        let svg = SvgRenderer::new(Arc::new(Assets));
        let check = |path: &str, expected| {
            let data = Assets.load(path).unwrap().unwrap();
            let image = svg.render_single_frame(&data, 1.).unwrap();
            let size = image.size(0);
            assert_eq!((size.width.0, size.height.0), expected, "{path}");
        };
        check("island.svg", (168, 168));
        for theme in ["light", "dark"] {
            check(&format!("dock-{theme}.svg"), (80, 80));
        }
        for code in ["zh-CN", "en", "ko", "ja", "fr", "es"] {
            check(&format!("{code}.svg"), (80, 60));
        }
    }

    #[test]
    fn desktop_syntax_palettes_match_the_surface_and_appearance() {
        for dark in [false, true] {
            let chat = syntax_theme(dark, false);
            let file = syntax_theme(dark, true);
            assert_ne!(chat.style.syntax.keyword, file.style.syntax.keyword);
            assert_eq!(
                chat.style.syntax.style("number").unwrap().color,
                Some(Colors::new(dark).attention)
            );
            assert!(std::sync::Arc::ptr_eq(&chat, &syntax_theme(dark, false)));
        }
    }
}
