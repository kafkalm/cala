//! Markdown stays in the GPUI text engine. Interactive HTML fragments use
//! a clipped, isolated web surface with no application API bridge.
use super::*;
mod automation;
mod media_cache;
mod stream;
use browser::{FrameEvent, Surface};
use gpui_component::text::{RangeHighlight, TextView, TextViewState};
use markdown::mdast::Node;
pub(crate) use media_cache::MediaCache;
use std::{ops::Range, rc::Rc, sync::Arc};

pub(crate) fn file_route(task: &str, path: &str, event: Option<i64>) -> String {
    let mut url = resource("tasks", task, &format!("file?path={}", enc(path)));
    if let Some(event) = event
        && links::absolute(path)
    {
        url.push_str(&format!("&event={event}"))
    }
    url
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Embed {
    Automation(String),
    PartialCard,
    Html { body: String, revision: u64 },
    Ref { path: String, wide: bool },
    Diagram { code: String, revision: u64 },
    Image(Arc<str>, u64),
    Markdown(String),
    Table(PlainTable),
    Heading,
    Code(usize),
    Pending,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Block {
    span: Range<usize>,
    source: Embed,
    title: String,
}
fn reference(line: &str) -> Option<(Embed, String)> {
    let raw = line
        .trim()
        .strip_prefix("\u{e200}visualize\u{e202}")?
        .strip_suffix('\u{e201}')?;
    let data: Value = serde_json::from_str(raw).ok()?;
    let path = data.s("path").replace('\\', "/");
    if path.starts_with("//")
        || !matches!(
            path.rsplit('.').next()?.to_lowercase().as_str(),
            "html" | "htm"
        )
    {
        return None;
    }
    if let Some((prefix, suffix)) = path.split_once(':')
        && !prefix.contains('/')
        && !(prefix.len() == 1 && suffix.starts_with('/'))
    {
        return None;
    }
    let title = first(data.s("title"), path.rsplit('/').next()?).into();
    Some((
        Embed::Ref {
            path,
            wide: data.s("mode") == "wide",
        },
        title,
    ))
}
fn image_nodes(node: &Node, shown: &mut HashSet<String>, blocks: &mut Vec<Block>) {
    let (uri, title) = match node {
        Node::Image(image) => {
            let url = &image.url;
            let name = if url.starts_with("data:")
                || url.starts_with("http://")
                || url.starts_with("https://")
            {
                image.alt.clone()
            } else {
                markdown_source(url)
                    .rsplit('/')
                    .next()
                    .unwrap_or("")
                    .to_owned()
            };
            (url.to_owned(), first(&name, &image.alt).to_owned())
        }
        Node::Link(link) if !link.children.iter().any(|n| matches!(n, Node::Image(_))) => {
            let Some(file) = links::file(&link.url, "") else {
                return;
            };
            if file.line != 0 || !document::picture(&file.path) || shown.contains(&file.path) {
                return;
            }
            (
                link.url.clone(),
                file.path.rsplit('/').next().unwrap_or("").to_owned(),
            )
        }
        _ => {
            if let Some(children) = node.children() {
                for item in children {
                    image_nodes(item, shown, blocks)
                }
            }
            return;
        }
    };
    if let Some(pos) = node.position() {
        shown.insert(markdown_source(&uri));
        blocks.push(Block {
            span: pos.start.offset..pos.end.offset,
            source: Embed::Image(uri.as_str().into(), text_revision(&uri)),
            title,
        })
    }
}
// Base supplies .25em before the next marker. Round the additional
// .15em to a half point so its fractional part isn't lost on every line.
pub(super) fn marker_pad(size: f32) -> Pixels {
    px((size * 0.3).round() * 0.5)
}

fn ends_in_list(text: &str) -> bool {
    let line = text
        .trim_end()
        .lines()
        .next_back()
        .unwrap_or_default()
        .trim_start();
    let tail = line.trim_start_matches(|c: char| c.is_ascii_digit());
    if tail.len() == line.len() {
        ["- ", "* ", "+ "].iter().any(|m| line.starts_with(m))
    } else {
        tail.starts_with(". ") || tail.starts_with(") ")
    }
}

/// Byte range inside a closed CommonMark fence. An unfinished answer
/// can already be tokenized as code, before its last line has arrived.
pub(super) fn fence_body(raw: &str) -> Option<Range<usize>> {
    let first = raw.trim_start();
    let mark = first
        .chars()
        .next()
        .filter(|m| matches!(m, '~' | '\u{60}'))?;
    let open = first.chars().take_while(|&c| c == mark).count();
    let start = raw.find(['\r', '\n'])?;
    let end = raw.rfind(['\r', '\n'])? + 1;
    let closing = raw[end..].trim();
    (closing.len() >= open && closing.chars().all(|c| c == mark)).then_some(start..end)
}

fn special(text: &str) -> Vec<Block> {
    parse_blocks(text, HashSet::new()).0
}

fn parse_blocks(text: &str, mut shown: HashSet<String>) -> (Vec<Block>, usize) {
    // A short suffix can itself be a setext heading or indented code.
    if !text.contains(['\n', '\r', '#', '|', '\u{e200}'])
        && !text.contains("](")
        && !text.starts_with("    ")
        && !text.starts_with('\t')
        && !text.trim_start().starts_with(['~', '`'])
    {
        return (vec![], 0);
    }
    let Ok(Node::Root(root)) = markdown::to_mdast(text, &markdown::ParseOptions::gfm()) else {
        return (vec![], 0);
    };
    let resume = stream::boundary(text, &root.children);
    let mut blocks = vec![];
    for node in root.children {
        let Some(pos) = node.position() else { continue };
        let span = pos.start.offset..pos.end.offset;
        let raw = &text[span.clone()];
        match node {
            Node::Code(code) => {
                let language = code.lang.unwrap_or_default().to_ascii_lowercase();
                if !matches!(
                    language.as_str(),
                    "visualize" | "mermaid" | "markdown" | "md"
                ) {
                    blocks.push(Block {
                        span,
                        source: Embed::Code(code.value.lines().count()),
                        title: String::new(),
                    });
                    continue;
                }
                let source = if fence_body(raw).is_none() {
                    Embed::Pending
                } else if language == "mermaid" {
                    Embed::Diagram {
                        revision: text_revision(&code.value),
                        code: code.value,
                    }
                } else if language == "visualize" {
                    // Cache the HTML fingerprint with the parsed block.
                    Embed::Html {
                        revision: text_revision(&code.value),
                        body: code.value,
                    }
                } else {
                    Embed::Markdown(code.value)
                };
                blocks.push(Block {
                    span,
                    source,
                    title: code.meta.unwrap_or_default(),
                })
            }
            Node::Table(table) => {
                if let Some(data) = PlainTable::parse(table) {
                    blocks.push(Block {
                        span,
                        source: Embed::Table(data),
                        title: String::new(),
                    })
                }
            }
            Node::Heading(_) => blocks.push(Block {
                span,
                source: Embed::Heading,
                title: String::new(),
            }),
            Node::Paragraph(_) if raw.contains('\u{e200}') => {
                let mut offset = span.start;
                for line in raw.split_inclusive('\n') {
                    if let Some((source, title)) =
                        reference(line).or_else(|| automation::reference(line))
                    {
                        blocks.push(Block {
                            span: offset..offset + line.len(),
                            source,
                            title,
                        })
                    }
                    offset += line.len()
                }
            }
            _ => image_nodes(&node, &mut shown, &mut blocks),
        }
    }
    (blocks, resume)
}
fn markdown_source(path: &str) -> String {
    links::file(path, "")
        .map(|v| v.path)
        .unwrap_or_else(|| path.to_owned())
}
struct FindText {
    state: Entity<TextViewState>,
    query: String,
    ordinal: Option<usize>,
    outline: bool,
    at: Option<usize>,
    dark: bool,
    revision: Option<gpui_base::RenderedText>,
}
// Electron preserves newlines inside chat paragraphs (white-space: pre-wrap).
// GPUI folds Markdown soft breaks, even joining adjacent CJK words. Convert
// only soft breaks in prose. Fenced code, inline code, tables, hard breaks
// and the source used by Copy must be left intact.
pub(crate) fn chat_breaks(text: &str) -> String {
    if !text.contains('\n') {
        return text.to_owned();
    }
    fn visit(node: &Node, text: &str, out: &mut String, cursor: &mut usize) {
        if let Node::Text(run) = node
            && run.value.contains('\n')
            && let Some(pos) = &run.position
        {
            let span = pos.start.offset..pos.end.offset;
            for (at, _) in text[span.clone()].match_indices('\n') {
                let end = span.start + at;
                let end = end - usize::from(text[..end].ends_with('\r'));
                out.push_str(&text[*cursor..end]);
                out.push_str("  ");
                *cursor = end;
            }
        } else if let Some(children) = node.children() {
            for child in children {
                visit(child, text, out, cursor);
            }
        }
    }
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    if let Ok(root) = markdown::to_mdast(text, &markdown::ParseOptions::gfm()) {
        visit(&root, text, &mut out, &mut cursor);
    }
    out.push_str(&text[cursor..]);
    out
}

// A replacement may still have the previous document to show. Only a new,
// empty document needs space reserved until its first parse completes.
fn measure_prose(ch: &session::Chat, field: &TextViewState) {
    if field.is_parsing() && field.rendered_text().source().is_empty() {
        ch.parsing_row.set(true);
    }
}

pub(crate) fn search_view(
    key: String,
    text: &str,
    chat: Option<&session::Chat>,
    search: bool,
    w: &mut Window,
    cx: &mut Cx,
) -> TextView {
    let source = cached_source(&key, text, chat_breaks, w, cx);
    prose_view(key, &source, chat, search, w, cx)
}

fn prose_view(
    key: String,
    source: &SharedString,
    chat: Option<&session::Chat>,
    search: bool,
    w: &mut Window,
    cx: &mut Cx,
) -> TextView {
    let query = chat
        .filter(|_| search)
        .map(|ch| (ch.find.term.as_str(), Some(ch)));
    let field = find_field(&key, source, query, w, cx);
    let interactive = field.is_some();
    let field = field.unwrap_or_else(|| {
        let field = w.use_keyed_state(format!("prose-{key}"), cx, |_, cx| {
            TextViewState::markdown(source, cx)
        });
        field.update(cx, |s, cx| s.set_text(source, cx));
        field
    });
    if let Some(ch) = chat {
        measure_prose(ch, field.read(cx));
    }
    TextView::new(&field).when(interactive, |view| {
        view.on_link_hover(links::on_hover(cx.weak_entity(), field.downgrade()))
    })
}

fn text_revision(text: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut version = DefaultHasher::new();
    text.hash(&mut version);
    version.finish()
}

pub(crate) fn cached_source(
    key: &str,
    text: &str,
    prepare: fn(&str) -> String,
    w: &mut Window,
    cx: &mut Cx,
) -> SharedString {
    if text.len() < 512 && !text.contains(['\n', '[']) {
        return text.to_owned().into();
    }
    // Parse each visible revision once, including same-length replacements.
    let version = text_revision(text);
    w.use_keyed_state(format!("breaks-{key}-{version}"), cx, |_, _| {
        SharedString::from(prepare(text))
    })
    .read(cx)
    .clone()
}

pub(crate) fn find_field(
    key: &str,
    source: &SharedString,
    search: Option<(&str, Option<&session::Chat>)>,
    w: &mut Window,
    cx: &mut Cx,
) -> Option<Entity<TextViewState>> {
    let links = source.contains(['[', '@']) || source.contains("://") || source.contains("www.");
    let Some((query, chat)) = search.filter(|q| !q.0.is_empty()) else {
        if !links {
            return None;
        }
        let field = w.use_keyed_state(format!("prose-{key}"), cx, |_, cx| {
            TextViewState::markdown(source, cx).hit_testable(true)
        });
        field.update(cx, |s, cx| {
            s.set_hit_testable(true, cx);
            s.set_text(source, cx);
        });
        return Some(field);
    };
    let ordinal = chat.map(|ch| ch.find.local_hit());
    let outline = chat.is_some_and(|ch| ch.find.open);
    let text = source.as_str();
    let h = w.use_keyed_state(format!("found-{key}"), cx, |_, cx| {
        let state = cx.new(|cx| TextViewState::markdown(text, cx).hit_testable(true));
        FindText {
            state,
            query: String::new(),
            ordinal: None,
            outline: false,
            at: None,
            dark: false,
            revision: None,
        }
    });
    let field = h.read(cx).state.clone();
    field.update(cx, |state, cx| state.set_text(text, cx));
    let rendered = field.read(cx).rendered_text();
    let old = h.read(cx);
    let dark = Theme::global(cx).is_dark();
    if old.query != query
        || old.ordinal != ordinal
        || old.outline != outline
        || old.dark != dark
        || old.revision.as_ref() != Some(&rendered)
    {
        h.update(cx, |cache, _| {
            cache.query = query.into();
            cache.ordinal = ordinal;
            cache.outline = outline;
            cache.at = None;
            cache.dark = dark;
            cache.revision = Some(rendered.clone())
        });
        let pattern = regex::RegexBuilder::new(&regex::escape(query))
            .case_insensitive(true)
            .build();
        if let Ok(pattern) = pattern {
            let hits: Vec<_> = pattern
                .find_iter(rendered.as_str())
                .map(|m| m.range())
                .collect();
            // Core returns recent messages first. Within each message,
            // SessionFrame walks forward through the rendered matches.
            let chosen = ordinal.map(|n| n.min(hits.len().saturating_sub(1)));
            if let Some(hit) = chosen.and_then(|i| hits.get(i)) {
                h.update(cx, |cache, _| {
                    cache.at = rendered.source_for_index(hit.start)
                });
            }
            let (bg, fg) = if dark {
                (0x304c6c, 0xe1efff)
            } else {
                (0xd8e9fc, 0x174779)
            };
            field.update(cx, |state, cx| {
                let _ = state.set_range_highlights(
                    hits.iter().enumerate().map(|(i, r)| {
                        let border = if outline && Some(i) == chosen {
                            Colors::new(dark).focus()
                        } else {
                            gpui::transparent_black()
                        };
                        RangeHighlight::new(r.clone(), rgb(bg))
                            .with_foreground(rgb(fg))
                            .with_marker(border)
                    }),
                    cx,
                );
                // The transcript aligns its own list. A nested autoscroll
                // would also ask GPUI to prepaint the same accessible row twice.
                if ordinal.is_none()
                    && let Some(r) = hits.first()
                {
                    let _ = state.reveal_range(r.clone(), cx);
                }
            })
        }
    }
    if let Some(ch) = chat
        && let Some(at) = h.read(cx).at
    {
        ch.align_hit(&field, at, w, cx);
    }
    Some(field)
}

pub(crate) const FRAME_POLICY: &str = r#"<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; base-uri 'none'; form-action 'none'">"#;
fn wrapped(source: &str, dark: bool, size: u8) -> String {
    let theme = if dark { "dark" } else { "light" };
    // WKWebView rounds the default widget leading down for odd font sizes.
    let leading = if cfg!(target_os = "macos") {
        "line-height:round(nearest,1.5em,1px);"
    } else {
        ""
    };
    let frame = format!(
        r#"{FRAME_POLICY}
<style>{}:root{{color-scheme:{theme};font-size:{size}px;{leading}background-color:light-dark(#fbfbfb,#1c1c1e)}}</style><body>
<script>
window.openai={{widgetState:null,async setWidgetState(s){{this.widgetState=s}}}};
addEventListener("message",e=>{{
 if(e.source!==parent||e.data?.visual!=="theme")return;
 document.documentElement.style.colorScheme=e.data.theme;
 document.documentElement.style.fontSize=e.data.size;
}});
addEventListener("error",()=>parent.postMessage({{failed:true}},"*"));
addEventListener("load",async()=>{{
 await document.fonts.ready;
 let timer, last=0;
 function measure(){{
  const height=Math.ceil(document.body.getBoundingClientRect().height);
  if(height>0 && height!==last)parent.postMessage({{height:last=height}},"*");
 }}
 function resize(){{
  clearTimeout(timer);
  timer=setTimeout(measure,32);
 }}
 new ResizeObserver(resize).observe(document.body);
 resize();
}});
</script>{source}"#,
        include_str!("../../../desktop/src/shared/session/visualization.css")
    );
    let encoded = frame
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let bg = if dark { "#1c1c1e" } else { "#fbfbfb" };
    format!(
        r#"<!doctype html><meta charset="utf-8"><style>html,body{{padding:0;margin:0;overflow:hidden;background:{bg}}}iframe{{display:block;width:100%;border:0;height:100vh}}</style>
<script>
window.calaTheme=(dark,size)=>{{
 document.documentElement.style.background=document.body.style.background=dark?'#1c1c1e':'#fbfbfb';
 document.querySelector('iframe').contentWindow.postMessage({{visual:'theme',theme:dark?'dark':'light',size:size+'px'}},'*');
}};
addEventListener('message',e=>{{
 if(e.source!==document.querySelector('iframe').contentWindow)return;
 if(e.data?.failed)document.title='failed';
 if(document.title!=='failed' && Number.isFinite(e.data?.height) && e.data.height>0)document.title='ready-'+Math.min(e.data.height,4096);
}});
</script><iframe sandbox="allow-scripts" referrerpolicy="no-referrer" srcdoc="{encoded}"></iframe>"#
    )
}
fn mermaid(source: &str, dark: bool) -> anyhow::Result<String> {
    let dir = std::env::current_exe()?;
    let file = dir.parent().unwrap().join("../Resources/mermaid.min.js");
    let runtime = fs::read_to_string(file).or_else(|_| {
        fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../desktop/node_modules/mermaid/dist/mermaid.min.js"
        ))
    })?;
    let code = serde_json::to_string(source)?.replace('<', "\\u003c");
    let render = include_str!(concat!(env!("OUT_DIR"), "/diagram.js"));
    Ok(format!(
        r#"<!doctype html><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:">
<body><script>{runtime}
</script><script>{render}
window.rendered=render("calaGraph",{code},{dark}).then(xml=>{{
 const parsed=new DOMParser().parseFromString(xml,"image/svg+xml");
 const svg=parsed.documentElement;
 const {{width,height}}=svg.viewBox.baseVal;
 svg.style.removeProperty("max-width");
 for(const r of svg.querySelectorAll(".node rect,.actor,.cluster rect")){{
   const radius=r.closest(".cluster")?"10":"7"; r.setAttribute("rx",radius);r.setAttribute("ry",radius);
 }}
 for(const r of svg.querySelectorAll(".node.default > :is(rect,polygon,circle,path)"))r.setAttribute("fill-opacity",".72");
 svg.setAttribute("width",width);svg.setAttribute("height",height);
 return {{width,height,svg:new XMLSerializer().serializeToString(svg)}};
}});
</script>"#
    ))
}
/// Bind a decoded texture to the lifetime of the visible row, document or
/// lightbox. Keeping an Image asset in GPUI's application cache outlives all three.
struct Diagram {
    svg: ParsedSvg,
    size: (f32, f32),
}
impl Diagram {
    fn raster(&self, renderer: &SvgRenderer, width: f32) -> anyhow::Result<Arc<RenderImage>> {
        let (w, h) = self.size;
        let scale = (width / w)
            .min(8192. / w.max(h))
            .min((8_000_000. / (w * h)).sqrt());
        let size = size(
            DevicePixels((w * scale).round().max(1.) as i32),
            DevicePixels((h * scale).round().max(1.) as i32),
        );
        Ok(renderer.render_parsed(&self.svg, SvgSize::ExactSize(size))?)
    }
}
mod preview;
mod selection;
pub(crate) use selection::copyable_message;
pub(crate) struct Photo {
    pub source: PhotoSource,
    pub frame: Arc<RenderImage>,
    natural: (f32, f32),
    diagram: Option<Box<Diagram>>,
}
pub(crate) struct Zoom {
    pub source: Entity<Photo>,
    pub name: String,
    pub scale: f32,
    pub scroll: ScrollHandle,
    detail: Option<Entity<Arc<RenderImage>>>,
    drag: Option<(Point<Pixels>, Point<Pixels>)>,
}
pub(crate) fn frame_view(frame: Arc<RenderImage>, cx: &mut App) -> Entity<Arc<RenderImage>> {
    cx.new(move |cx| {
        cx.on_release(|frame: &mut Arc<RenderImage>, cx| cx.drop_image(frame.clone(), None))
            .detach();
        frame
    })
}

pub(crate) fn tile(
    name: &str,
    mime: &str,
    bytes: Vec<u8>,
    size: (u32, u32),
    svg: SvgRenderer,
) -> anyhow::Result<Arc<RenderImage>> {
    if let Ok(format) = image::guess_format(&bytes) {
        return preview::raster(format, &bytes, size).map(|(frame, _)| frame);
    }
    let format = document::raster(name, mime, &bytes).ok_or_else(|| anyhow::anyhow!("image"))?;
    Image::from_bytes(format, bytes).to_image_data(svg)
}

// Percentage widths use the viewport inside the scrollbars. Overlay
// scrollbars don't consume any image space, including on the first zoom.
struct PictureLayout {
    outer: Size<f32>,
    viewport: Size<f32>,
    image: Size<f32>,
}
impl PictureLayout {
    fn new(base: Size<f32>, available: Size<f32>, diagram: bool, zoom: f32, gutter: f32) -> Self {
        let (outer, gutter) = if diagram {
            (
                size(
                    (base.width * zoom).min(available.width),
                    (base.height * zoom).min(available.height),
                ),
                0.,
            )
        } else {
            (base, if zoom > 1. { gutter } else { 0. })
        };
        let viewport = size(
            (outer.width - gutter).max(1.),
            (outer.height - gutter).max(1.),
        );
        let scale = if diagram {
            zoom
        } else {
            zoom * viewport.width / base.width.max(1.)
        };
        Self {
            outer,
            viewport,
            image: size(base.width * scale, base.height * scale),
        }
    }
    fn offset(&self, next: &Self, old: Point<Pixels>, anchor: Point<f32>) -> Point<Pixels> {
        let axis = |offset: Pixels, position: f32, before: f32, after: f32, from: f32, to: f32| {
            let fraction = (position - f32::from(offset)) / before.max(from);
            let target = position + (to - from) * 0.5;
            // Keep subpixel offsets through successive zooms. Rounding each
            // step shifts the content away from the original anchor.
            px((target - fraction * after).clamp((to - after).min(0.), 0.))
        };
        point(
            axis(
                old.x,
                anchor.x,
                self.image.width,
                next.image.width,
                self.viewport.width,
                next.viewport.width,
            ),
            axis(
                old.y,
                anchor.y,
                self.image.height,
                next.image.height,
                self.viewport.height,
                next.viewport.height,
            ),
        )
    }
}
impl Zoom {
    fn layout(&self, zoom: f32, w: &Window, cx: &App) -> PictureLayout {
        let available = size(
            f32::from(w.viewport_size().width) - 32.,
            f32::from(w.viewport_size().height) - 90.,
        );
        let photo = self.source.read(cx);
        let (width, height) = photo.fit(available.width, available.height);
        PictureLayout::new(
            size(width, height),
            available,
            photo.diagram.is_some(),
            zoom,
            scrollbar_gutter(cx),
        )
    }
    fn set_detail(&mut self, frame: Arc<RenderImage>, cx: &mut Cx) {
        self.detail = Some(frame_view(frame, cx));
    }
    pub fn pixels(&self, cx: &App) -> u32 {
        self.detail
            .as_ref()
            .map_or_else(
                || self.source.read(cx).frame.size(0),
                |v| v.read(cx).size(0),
            )
            .width
            .0 as u32
    }
    fn max(&self, cx: &App) -> f32 {
        if self.source.read(cx).diagram.is_some() {
            8.
        } else {
            3.
        }
    }
    fn pan(&self, position: Point<Pixels>) {
        let max = self.scroll.max_offset();
        self.scroll.set_offset(point(
            position.x.clamp(-max.x, px(0.)),
            position.y.clamp(-max.y, px(0.)),
        ));
    }
    fn update(&mut self, scale: f32, anchor: Option<Point<Pixels>>, w: &Window, cx: &mut Cx) {
        let next = scale.clamp(0.25, self.max(cx));
        let area = self.scroll.bounds();
        let from = self.layout(self.scale, w, cx);
        let to = self.layout(next, w, cx);
        let position = anchor.map_or_else(
            || point(from.viewport.width / 2., from.viewport.height / 2.),
            |p| point(f32::from(p.x - area.left()), f32::from(p.y - area.top())),
        );
        self.scroll
            .set_offset(from.offset(&to, self.scroll.offset(), position));
        self.scale = next;
        if let Some(diagram) = &self.source.read(cx).diagram {
            let desired = to.image.width * w.scale_factor();
            if desired <= self.source.read(cx).frame.size(0).width.0 as f32 {
                self.detail = None
            } else if self
                .detail
                .as_ref()
                .is_none_or(|v| v.read(cx).size(0).width.0 as f32 + 1. < desired)
                && let Ok(frame) = diagram.raster(&cx.svg_renderer(), desired * 1.12)
            {
                self.set_detail(frame, cx);
            }
        }
        cx.notify();
    }
}
#[derive(Clone)]
pub(crate) enum PhotoSource {
    Memory(Arc<Image>),
    File(Arc<asset::File>, ImageFormat),
}
impl PhotoSource {
    pub fn load(&self) -> std::io::Result<Arc<Image>> {
        match self {
            Self::Memory(image) => Ok(image.clone()),
            Self::File(file, format) => {
                Ok(Arc::new(Image::from_bytes(*format, fs::read(file.path())?)))
            }
        }
    }
    fn raster(&self, limit: (u32, u32)) -> anyhow::Result<(Arc<RenderImage>, (f32, f32))> {
        let format = match self {
            Self::Memory(image) => image.format,
            Self::File(_, format) => *format,
        };
        let kind = match format {
            ImageFormat::Png => image::ImageFormat::Png,
            ImageFormat::Jpeg => image::ImageFormat::Jpeg,
            ImageFormat::Gif => image::ImageFormat::Gif,
            ImageFormat::Webp => image::ImageFormat::WebP,
            _ => anyhow::bail!("Unsupported image format"),
        };
        match self {
            Self::Memory(image) => preview::raster(kind, &image.bytes, limit),
            Self::File(file, _) => preview::from_reader(
                kind,
                std::io::BufReader::new(fs::File::open(file.path())?),
                limit,
            ),
        }
    }
    fn copy(&self, cx: &mut Cx) {
        let source = self.clone();
        let read = cx.background_spawn(async move { source.load() });
        cx.spawn(async move |weak, cx| {
            let result = read.await;
            let _ = weak.update(cx, |a, cx| match result {
                Ok(image) => cx.write_to_clipboard(ClipboardItem::new_image(&image)),
                Err(e) => {
                    a.error = e.to_string();
                    cx.notify()
                }
            });
        })
        .detach()
    }
}

impl Photo {
    pub(super) fn fit(&self, max_w: f32, max_h: f32) -> (f32, f32) {
        let (w, h) = self.natural;
        let factor = (max_w / w).min(max_h / h).min(1.);
        ((w * factor).round(), (h * factor).round())
    }
    pub fn decode(format: ImageFormat, bytes: Vec<u8>, svg: SvgRenderer) -> anyhow::Result<Self> {
        let source = Image::from_bytes(format, bytes);
        let frame = source.to_image_data(svg)?;
        let size = frame.size(0);
        Ok(Self {
            source: PhotoSource::Memory(Arc::new(source)),
            frame,
            natural: (size.width.0 as f32, size.height.0 as f32),
            diagram: None,
        })
    }
    // Inline photos fit a finite chat column. Keep the encoded source for
    // copy and zoom, and only upload a display-sized bitmap in the timeline.
    pub(crate) fn inline(
        format: ImageFormat,
        bytes: Vec<u8>,
        svg: SvgRenderer,
        limit: (u32, u32),
    ) -> anyhow::Result<Self> {
        if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg) {
            return Self::decode(format, bytes, svg);
        }
        Self::thumbnail(
            PhotoSource::Memory(Arc::new(Image::from_bytes(format, bytes))),
            limit,
        )
    }
    pub(super) fn from_file(
        file: asset::Asset,
        path: &str,
        svg: SvgRenderer,
        limit: (u32, u32),
    ) -> anyhow::Result<Self> {
        let format = document::raster(path, &file.mime, &file.bytes(0, 12)?)
            .ok_or_else(|| anyhow::anyhow!("Unsupported or damaged image"))?;
        match format {
            ImageFormat::Png | ImageFormat::Jpeg => {
                Self::thumbnail(PhotoSource::File(Arc::new(file.file()?), format), limit)
            }
            ImageFormat::Gif | ImageFormat::Webp if limit != (u32::MAX, u32::MAX) => {
                // Keep animation when it fits. A larger animation shows its
                // first frame in chat and plays in the original viewer.
                let photo =
                    Self::thumbnail(PhotoSource::File(Arc::new(file.file()?), format), limit)?;
                if photo.needs_original() {
                    return Ok(photo);
                }
                let source = photo.source.load()?;
                Ok(Self {
                    frame: source.to_image_data(svg)?,
                    ..photo
                })
            }
            _ => Self::decode(format, file.bytes(0, file.size)?, svg),
        }
    }
    fn thumbnail(source: PhotoSource, limit: (u32, u32)) -> anyhow::Result<Self> {
        let (frame, natural) = source.raster(limit)?;
        Ok(Self {
            source,
            frame,
            natural,
            diagram: None,
        })
    }
    pub(super) fn inline_img(&self, radius: f32) -> AnyElement {
        let frame = self.frame.clone();
        if frame.frame_count() > 1 {
            return img(frame)
                .size_full()
                .rounded(px(radius))
                .object_fit(ObjectFit::Contain)
                .into_any_element();
        }
        // The list virtualizes messages. A single message can itself be
        // taller than the window, so clip it before uploading to the atlas.
        canvas(
            |_, _, _| (),
            move |bounds, _, w, _| {
                if bounds.intersects(&w.content_mask().bounds) {
                    let fit = ObjectFit::Contain.get_bounds(bounds, frame.size(0));
                    let _ = w.paint_image(bounds, fit, Corners::all(px(radius)), frame, 0, false);
                }
            },
        )
        .size_full()
        .into_any_element()
    }
    fn needs_original(&self) -> bool {
        let shown = self.frame.size(0);
        self.diagram.is_none()
            && (self.natural.0 > shown.width.0 as f32 || self.natural.1 > shown.height.0 as f32)
    }
    fn diagram(data: &Value, renderer: SvgRenderer) -> anyhow::Result<Self> {
        let width = data["width"].as_f64().unwrap_or_default() as f32;
        let height = data["height"].as_f64().unwrap_or_default() as f32;
        anyhow::ensure!(width > 0. && height > 0.);
        let bytes = data.s("svg").as_bytes();
        let svg = renderer.parse_svg(bytes)?;
        let diagram = Diagram {
            svg,
            size: (width, height),
        };
        let frame = diagram.raster(&renderer, (width * 2.).min(1500.))?;
        Ok(Self {
            source: PhotoSource::Memory(Arc::new(Image::from_bytes(
                ImageFormat::Svg,
                bytes.to_vec(),
            ))),
            frame,
            natural: diagram.size,
            diagram: Some(Box::new(diagram)),
        })
    }
    pub fn view(self, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            cx.on_release(|photo: &mut Self, cx| cx.drop_image(photo.frame.clone(), None))
                .detach();
            self
        })
    }
}
enum Loaded {
    Frame(String),
    Image(Photo),
}

pub(super) fn inline_photo(
    uri: &str,
    svg: SvgRenderer,
    limit: (u32, u32),
    file: impl FnOnce() -> anyhow::Result<asset::Asset>,
) -> anyhow::Result<Photo> {
    use base64::Engine;
    let (mime, bytes) = if let Some(data) = uri.strip_prefix("data:image/") {
        let (format, data) = data
            .split_once(";base64,")
            .ok_or_else(|| anyhow::anyhow!("image"))?;
        (
            format!("image/{format}"),
            base64::engine::general_purpose::STANDARD.decode(data)?,
        )
    } else if uri.starts_with("http://") || uri.starts_with("https://") {
        let response = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(20))
            .build()?
            .get(uri)
            .send()?
            .error_for_status()?;
        (
            response
                .headers()
                .get("content-type")
                .and_then(|x| x.to_str().ok())
                .unwrap_or("")
                .to_owned(),
            response.bytes()?.to_vec(),
        )
    } else {
        return Photo::from_file(file()?, uri, svg, limit);
    };
    let format = document::raster(uri, &mime, &bytes)
        .ok_or_else(|| anyhow::anyhow!("Unsupported or damaged image"))?;
    Photo::inline(format, bytes, svg, limit)
}

// Mermaid needs a browser only to compute its SVG. The owner keeps this
// future until completion or unmount, including when a file tab is closed.
pub(super) async fn diagram_photo(
    source: String,
    dark: bool,
    width: f32,
    cx: &mut gpui::AsyncWindowContext,
) -> anyhow::Result<Photo> {
    let page = cx
        .background_spawn(async move { mermaid(&source, dark) })
        .await?;
    let surface = cx
        .update(|w, _| Surface::new(w, width.max(200.)))?
        .ok_or_else(|| anyhow::anyhow!("Mermaid"))?;
    surface.command(9, &page, "");
    drop(page);
    for tick in 0..29 {
        cx.background_executor()
            .timer(Duration::from_millis(if tick < 8 { 120 } else { 600 }))
            .await;
        let info = surface.state();
        if !info["diagram"].is_null() {
            drop(surface);
            let renderer = cx.update(|_, cx| cx.svg_renderer())?;
            return cx
                .background_spawn(async move { Photo::diagram(&info["diagram"], renderer) })
                .await;
        }
        if info.s("title") == "failed" || !info.s("error").is_empty() {
            break;
        }
    }
    anyhow::bail!("Mermaid")
}

pub(super) fn diagram_tile(
    image: &Entity<Photo>,
    offset: usize,
    width: f32,
    c: Colors,
    parent: WeakEntity<Cala>,
    cx: &App,
) -> Stateful<Div> {
    let (iw, ih) = image.read(cx).fit(width.max(30.), 400.);
    let zoom = div()
        .absolute()
        .top(px(4.))
        .right(px(4.))
        .size(px(32.))
        .rounded(px(8.))
        .border_1()
        .border_color(c.seam)
        .bg(c.card)
        .flex()
        .items_center()
        .justify_center()
        .child(icon("maximize-2", 16., c.sub));

    let original = image.clone();
    let data = image.clone();
    let menu = parent.clone();
    row()
        .id(("diagram", offset))
        .key_button(c.focus())
        .aria_label(format!("{} · Mermaid", tr("zoomIn")))
        .cursor_pointer()
        .on_click(move |_, w, cx| {
            let _ = parent.update(cx, |a, cx| {
                a.zoom_image(data.clone(), "Mermaid".into(), w, cx)
            });
            cx.stop_propagation();
        })
        .on_mouse_down(MouseButton::Right, move |e, w, cx| {
            let _ = menu.update(cx, |a, cx| a.copy_image_menu(original.clone(), e, cx));
            w.prevent_default();
            cx.stop_propagation();
        })
        .w_full()
        .h(px(ih.max(40.)))
        .justify_center()
        .relative()
        .child(img(image.read(cx).frame.clone()).w(px(iw)).h(px(ih)))
        .child(zoom)
}

struct Media {
    diagram: Option<Task<()>>,
    checkout: links::Checkout,
    surface: Option<Rc<Surface>>,
    image: Option<Entity<Photo>>,
    limit: (u32, u32),
    height: f32,
    width: f32,
    error: Option<String>,
    source: Embed,
    task: String,
    event: i64,
    file_event: i64,
    dark: bool,
    font: u8,
    core: Core,
    parent: WeakEntity<Cala>,
}
impl Media {
    fn resize_photo(&mut self, limit: (u32, u32), cx: &mut Context<Self>) {
        self.limit = limit;
        let Some(photo) = &self.image else { return };
        let source = photo.read(cx).source.clone();
        let work = cx.background_spawn(async move { source.raster(limit) });
        cx.spawn(async move |weak, cx| {
            if let Ok((frame, _)) = work.await {
                let _ = weak.update(cx, |m, cx| {
                    if m.limit == limit
                        && let Some(photo) = &m.image
                    {
                        photo.update(cx, |image, cx| {
                            let old = std::mem::replace(&mut image.frame, frame);
                            cx.drop_image(old, None);
                        });
                        m.refresh(cx);
                    }
                });
            }
        })
        .detach();
    }
    fn theme(&self) {
        if let Some(view) = &self.surface {
            view.command(
                11,
                &format!("window.calaTheme?.({},{})", self.dark, self.font),
                "",
            )
        }
    }
    fn refresh(&self, cx: &mut Context<Self>) {
        let parent = self.parent.clone();
        let event = self.event;
        let task = self.task.clone();
        cx.defer(move |cx| {
            let _ = parent.update(cx, |a, cx| {
                let Some(ch) = a.entry(&task) else { return };
                ch.media.trim(cx);
                if let Some(i) = ch
                    .transcript
                    .rows
                    .iter()
                    .position(|row| row.contains(event))
                {
                    ch.list
                        .remeasure_items(ch.prefix() + i..ch.prefix() + i + 1);
                    cx.notify()
                }
            });
        });
        cx.notify()
    }
    fn read(
        &self,
        svg: SvgRenderer,
    ) -> impl Future<Output = anyhow::Result<Loaded>> + Send + 'static {
        let core = self.core.clone();
        let task = self.task.clone();
        let source = self.source.clone();
        let (event, dark, size) = (self.file_event, self.dark, self.font);
        let checkout = self.checkout.clone();
        let limit = self.limit;
        async move {
            let task = task.as_str();
            let html = match source {
                Embed::Image(uri, _) => {
                    let photo = inline_photo(&uri, svg, limit, || {
                        let path = checkout.resolve(&core, task, &markdown_source(&uri));
                        asset::Asset::fetch(
                            &core,
                            task,
                            &path,
                            (!uri.contains("/attachments/")).then_some(event),
                        )
                    })?;
                    return Ok(Loaded::Image(photo));
                }
                Embed::Ref { path, .. } => String::from_utf8(
                    core.content(&file_route(
                        task,
                        &checkout.resolve(&core, task, &path),
                        None,
                    ))?
                    .1,
                )?,
                Embed::Html { body, .. } => body,
                Embed::Automation(_)
                | Embed::PartialCard
                | Embed::Diagram { .. }
                | Embed::Pending
                | Embed::Markdown(_)
                | Embed::Table(_)
                | Embed::Code(_)
                | Embed::Heading => {
                    unreachable!()
                }
            };
            anyhow::ensure!(!html.trim().is_empty(), "empty");
            Ok(Loaded::Frame(wrapped(&html, dark, size)))
        }
    }
    fn fetch(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        self.height = 0.;
        self.surface = None;
        let (dark, font) = (self.dark, self.font);

        if let Embed::Diagram { code, .. } = &self.source {
            let code = code.clone();
            let width = self.width;
            self.diagram = Some(cx.spawn_in(w, async move |weak, cx| {
                let ready = diagram_photo(code, dark, width, cx).await;
                let _ = weak.update(cx, |m, cx| {
                    match ready {
                        Ok(p) => {
                            m.image = Some(p.view(cx));
                            m.source = Embed::Pending;
                        }
                        Err(e) => m.error = Some(e.to_string()),
                    }
                    m.refresh(cx);
                });
            }));
            return;
        }
        let read = cx.background_spawn(self.read(cx.svg_renderer()));
        cx.spawn_in(w, async move |weak, cx| {
            let loaded = read.await;
            let mut events = None;
            let Ok(poll) = weak.update_in(cx, |m, w, cx| {
                match loaded {
                    Ok(Loaded::Image(image)) => {
                        m.source = Embed::Pending;
                        m.image = Some(image.view(cx))
                    }
                    Ok(Loaded::Frame(page)) => {
                        if let Some(mut surface) = Surface::new(w, m.width.max(200.)) {
                            events = Some(surface.observe());
                            surface.command(7, &page, "");
                            m.surface = Some(Rc::new(surface));
                        } else {
                            m.error = Some(tr("unableToRender"))
                        }
                    }
                    Err(e) => m.error = Some(e.to_string()),
                }
                // The placeholder stays mounted until WebKit has measured the
                // fragment. Creating its native surface does not change the row.
                if m.surface.is_none() || !cfg!(target_os = "macos") {
                    m.refresh(cx);
                }
                m.surface.is_some()
            }) else {
                return;
            };
            if !poll {
                return;
            }
            let mut ready = false;
            loop {
                // Once laid out, wake only for a native ResizeObserver report
                // or a wheel event on the child surface. Dropping it closes rx.
                let Some(rx) = &events else { break };
                let event = if ready {
                    rx.recv().await
                } else {
                    use futures_util::future::{Either, select};
                    let timeout = cx.background_executor().timer(Duration::from_secs(14));
                    match select(std::pin::pin!(rx.recv()), std::pin::pin!(timeout)).await {
                        Either::Left((event, _)) => event,
                        Either::Right(_) => {
                            let _ = weak.update(cx, |m, cx| {
                                m.error = Some(tr("unableToRender"));
                                m.surface = None;
                                m.refresh(cx);
                            });
                            break;
                        }
                    }
                };
                match event {
                    Err(_) => break,
                    Ok(FrameEvent::Scroll { position, lines }) => {
                        if cx
                            .update(|w, cx| {
                                w.dispatch_event(
                                    PlatformInput::Scroll(ScrollEvent {
                                        position,
                                        delta: ScrollDelta::Lines(point(0., lines)),
                                        ..Default::default()
                                    }),
                                    cx,
                                )
                            })
                            .is_err()
                        {
                            break;
                        }
                        continue;
                    }
                    Ok(FrameEvent::Title) => {}
                }
                if weak
                    .update(cx, |m, cx| {
                        let Some(surface) = m.surface.as_ref() else {
                            return false;
                        };
                        let info = surface.state();
                        let title = info.s("title");
                        if let Some(h) = title
                            .strip_prefix("ready-")
                            .and_then(|n| n.parse::<u32>().ok())
                        {
                            let h = h.clamp(1, 4096) as f32;
                            if !ready && (dark != m.dark || font != m.font) {
                                m.theme()
                            }
                            if m.height != h {
                                m.height = h;
                                m.refresh(cx)
                            }
                            ready = true;
                        } else if title == "failed" || !info.s("error").is_empty() {
                            m.error = Some(tr("unableToRender"));
                            m.surface = None;
                            m.refresh(cx);
                            return false;
                        }
                        true
                    })
                    .ok()
                    != Some(true)
                {
                    break;
                }
            }
        })
        .detach()
    }
}
impl Cala {
    fn embedded(
        &self,
        ch: &session::Chat,
        message: &transcript::Message,
        block: &Block,
        bounds: Size<f32>,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let c = self.colors;
        let generated = message.generated.then_some(message);
        let Size { width, height: cap } = bounds;
        let mut area = col().w_full().flex_none();
        if block.source == Embed::Pending {
            return media_placeholder(width, false, block.span.start, c);
        }

        let Some(core) = self.core.clone() else {
            return area;
        };
        // The first event locates this row even after the reply is finalized.
        // The current source event still authorizes file reads for this block.
        let event = message.receipt_event();
        let (kind, revision) = match &block.source {
            Embed::Html { revision, .. } => ("html", *revision),
            Embed::Ref { path, .. } => ("ref", text_revision(path)),
            Embed::Image(_, revision) => ("image", *revision),
            Embed::Diagram { revision, .. } => ("diagram", *revision),
            _ => unreachable!(),
        };
        let interactive = matches!(block.source, Embed::Html { .. } | Embed::Ref { .. });
        if !interactive {
            area = area.overflow_hidden();
        }
        let width = if matches!(block.source, Embed::Ref { wide: true, .. })
            && ch.full
            && self.split.is_none()
            && !self.comparing()
        {
            let pane = self.stage_width(w)
                - if ch.show_tools {
                    self.session_tool_width(w)
                } else {
                    0.
                };
            let wide = (pane - 2. * scrollbar_gutter(cx) - 60.)
                .min(1024.)
                .max(width);
            area = area.w(px(wide)).ml(px((width - wide) / 2.));
            wide
        } else {
            width
        };
        let dark = matches!(block.source, Embed::Diagram { .. }) && c.dark;
        let key = format!(
            "media-{}-{}-{event}-{kind}-{revision}-{dark}",
            ch.input.entity_id(),
            block.span.start
        );
        let parent = cx.weak_entity();
        let scale = w.scale_factor().max(1.);
        let limit = (
            (width * scale).ceil().max(1.) as u32,
            (cap * scale).ceil() as u32,
        );
        let create = |w: &mut Window, cx: &mut Context<Media>| {
            // Large data URIs should only be materialized on mount, never on
            // every scroll, hover or edit in the conversation.
            let source = if message.role == transcript::Role::Image {
                let text = message.text.as_str();
                if !text.is_empty() && !text.starts_with("http") && !text.starts_with("data:") {
                    Embed::Image(format!("data:image/png;base64,{text}").into(), revision)
                } else {
                    Embed::Image(first(&message.path, text).into(), revision)
                }
            } else {
                block.source.clone()
            };
            let mut m = Media {
                diagram: None,
                core,
                limit,
                checkout: ch.paths.read(cx).root.clone(),
                task: ch.id.clone(),
                event,
                file_event: message.source,
                source,
                error: None,
                surface: None,
                image: None,
                height: 0.,
                width,
                parent,
                dark: c.dark,
                font: self.prefs.chat_size,
            };
            m.fetch(w, cx);
            m
        };
        // Native child views must disappear with their visible GPUI element.
        let media = if interactive {
            w.use_keyed_state(key, cx, create)
        } else {
            ch.media.image(key, w, cx, create)
        };
        if interactive
            && (media.read(cx).dark != c.dark || media.read(cx).font != self.prefs.chat_size)
        {
            media.update(cx, |m, _| {
                m.dark = c.dark;
                m.font = self.prefs.chat_size;
                if m.height > 0. {
                    m.theme()
                }
            });
        }
        let m = media.read(cx);
        if m.limit != limit
            && let Some(photo) = &m.image
        {
            // Reuse the encoded attachment rather than fetching a remote
            // URL again. Ignore minor changes while a splitter is moving.
            let p = photo.read(cx);
            let fit = |(w, h): (u32, u32)| p.fit(w as f32, h as f32).0;
            let (old, new) = (fit(m.limit), fit(limit));
            if p.diagram.is_none() && old.max(new) > old.min(new) * 1.25 {
                media.update(cx, |m, cx| m.resize_photo(limit, cx));
            }
        }
        let m = media.read(cx);
        if let Some(image) = &m.image {
            if image.read(cx).diagram.is_some() {
                // The message already supplies 8px below the author,
                // paragraph spacing between blocks and 4px above the copy action.
                return area
                    .when(message.text[..block.span.start].trim().is_empty(), |v| {
                        v.pt(px(4.))
                    })
                    .when(message.text[block.span.end..].trim().is_empty(), |v| {
                        v.pb(px(8.))
                    })
                    .child(diagram_tile(
                        image,
                        block.span.start,
                        width,
                        c,
                        cx.weak_entity(),
                        cx,
                    ));
            }
            let data = image.clone();
            let original = image.clone();
            let name = if block.title.is_empty() {
                tr("image")
            } else {
                block.title.clone()
            };
            let (width, height) = if generated.is_some() {
                frame_size(width)
            } else {
                image.read(cx).fit(width.max(30.), cap)
            };
            let radius = if generated.is_some() { 16. } else { 8. };
            let title = name.clone();
            return area.w(px(width)).h(px(height)).rounded(px(radius)).child(
                action(("picture", block.span.start), cx, move |a, w, cx| {
                    a.zoom_image(data.clone(), title.clone(), w, cx)
                })
                .aria_label(name)
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |a, e: &MouseDownEvent, _, cx| {
                        a.copy_image_menu(original.clone(), e, cx)
                    }),
                )
                .size_full()
                .child(image.read(cx).inline_img(radius)),
            );
        }
        if let Some(msg) = generated {
            return self.generation(
                ch,
                msg,
                width,
                m.error.is_some().then(|| media.clone()),
                w,
                cx,
            );
        }
        if let Embed::Diagram { ref code, .. } = m.source {
            if m.error.is_some() {
                let text = format!("~~~mermaid\n{code}\n~~~");
                let view = self.markdown(TextView::markdown("source", text), event, width, cx);
                return area.child(view.code_block_actions(conversation::code_bar(
                    width,
                    event as usize,
                    c,
                    true,
                )));
            }
            return media_placeholder(width, false, block.span.start, c);
        }
        if let Some(error) = &m.error {
            let mut actions = row().gap(px(8.)).child(button(
                ("retry-embed", block.span.start),
                tr("retry"),
                false,
                c,
                cx,
                move |_, w, cx| media.update(cx, |m, cx| m.fetch(w, cx)),
            ));
            if let Embed::Image(uri, _) = &m.source
                && !uri.starts_with("data:")
            {
                let uri = uri.clone();
                let task = m.task.clone();
                let checkout = m.checkout.clone();
                let event = m.file_event;
                actions = actions.child(button(
                    ("open-original", block.span.start),
                    tr("toolsOpenFile"),
                    false,
                    c,
                    cx,
                    move |a, w, cx| {
                        if uri.starts_with("http://") || uri.starts_with("https://") {
                            cx.open_url(&uri);
                            return;
                        }
                        a.open_original(
                            task.clone(),
                            markdown_source(&uri),
                            Some(event),
                            Some(checkout.clone()),
                            w,
                            cx,
                        )
                    },
                ));
            }
            return area
                .gap(px(6.))
                .child(
                    label(
                        format!("{} · {}", first(&block.title, &tr("preview")), error),
                        ty::CONTROL,
                        c.red,
                    )
                    .whitespace_normal(),
                )
                .child(actions);
        }
        if matches!(m.source, Embed::Image(..)) {
            return media_placeholder(width, true, block.span.start, c);
        }
        if let Some(surface) = m.surface.clone()
            && (m.height > 0. || !cfg!(target_os = "macos"))
        {
            let visible = self.inline_web_visible(ch, w);
            return area
                .h(px(if m.height == 0. { 156. } else { m.height }))
                .child(surface.panel(visible, true).size_full());
        }
        let placeholder = media_placeholder(width, false, block.span.start, c);
        area.child(placeholder.when(interactive, |v| v.h(px(156.))))
    }
    pub(crate) fn file_thumbnail(
        &self,
        path: &std::path::Path,
        side: u32,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Option<Arc<RenderImage>> {
        let data = w.use_keyed_state(format!("thumb-{side}-{}", path.display()), cx, |w, cx| {
            let file = path.to_owned();
            let svg = cx.svg_renderer();
            let read = cx.background_spawn(async move {
                let bytes = fs::read(&file).ok()?;
                tile(&file.to_string_lossy(), "", bytes, (side, side), svg).ok()
            });
            cx.spawn_in(w, async move |weak, cx| {
                let decoded = read.await;
                let _ = weak.update_in(cx, |state, w, cx| {
                    *state = decoded.map(|p| frame_view(p, cx));
                    cx.notify();
                    w.refresh();
                });
            })
            .detach();
            None::<Entity<Arc<RenderImage>>>
        });
        data.read(cx).as_ref().map(|frame| frame.read(cx).clone())
    }
    pub(crate) fn thumbnail(&self, path: &std::path::Path, w: &mut Window, cx: &mut Cx) -> Div {
        let thumbnail = div()
            .size(px(22.))
            .rounded(px(4.))
            .overflow_hidden()
            .bg(self.colors.weak);
        if let Some(image) = self.file_thumbnail(path, 44, w, cx) {
            thumbnail.child(img(image).size_full().object_fit(ObjectFit::Contain))
        } else {
            thumbnail.child(icon("image", 14., self.colors.sub))
        }
    }
    pub(crate) fn message_picture(
        &self,
        ch: &session::Chat,
        m: &transcript::Message,
        n: usize,
        width: f32,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let c = self.colors;
        if m.generated && (m.status != "completed" || m.path.is_empty() && m.text.is_empty()) {
            return self.generation(ch, m, width, None, w, cx);
        }
        if m.status == "failed" {
            return col().child(label(tr("imageUnavailable"), ty::CONTROL, c.red));
        }
        let (limit, cap) = if m.role == transcript::Role::User {
            if m.attachments
                .iter()
                .filter(|p| document::picture(p))
                .count()
                == 1
            {
                (300., 220.)
            } else {
                (150., 120.)
            }
        } else {
            (width, 440.)
        };
        let width = width.min(limit);
        if m.status == "running" {
            return media_placeholder(width, true, n, c);
        }
        let uri = if m.role == transcript::Role::User {
            m.attachments[n].as_str()
        } else {
            m.path.as_str()
        };
        let name = if m.heading.is_empty() {
            uri.rsplit('/').next().unwrap_or("").to_owned()
        } else {
            m.heading.clone()
        };
        self.embedded(
            ch,
            m,
            &Block {
                span: n..n,
                source: Embed::Image(
                    uri.into(),
                    if m.role == transcript::Role::User {
                        text_revision(uri)
                    } else {
                        m.source as u64
                    },
                ),
                title: name,
            },
            size(width, cap),
            w,
            cx,
        )
    }
    pub(crate) fn rich_answer(
        &self,
        ch: &session::Chat,
        m: &transcript::Message,
        width: f32,
        turn: Option<usize>,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let search =
            (turn.is_some() && ch.find.hit().is_some_and(|id| m.contains(id))).then_some(ch);
        let font = self.prefs.chat_size as f32;
        let mut out = col().w_full().gap(px(font * 0.9));
        // Keep the larger gap between list items, not after the last one.
        let finish =
            |view: TextView, text: &str| view.when(ends_in_list(text), |v| v.mb(-marker_pad(font)));
        let copy = m.copy_text(w, cx);
        let document = stream::Document::load(ch, m, &copy, w, cx);
        let parsed = document.read(cx);
        let (blocks, resume, visible) = (parsed.blocks.clone(), parsed.resume, parsed.visible);
        let pending = ch.parsing_row.get();
        let row_id = m.receipt_event();
        let mut offset = 0;
        let prose = |out: Div, span: Range<usize>, w: &mut Window, cx: &mut Cx| {
            let start = span.end - m.text[span.clone()].trim_start_matches('\n').len();
            let text = m.text[start..span.end].trim_end_matches('\n');
            if text.trim().is_empty() {
                return out;
            }
            let key = format!("message-{}-{row_id}-{}", ch.input.entity_id(), span.start);
            let boundary = resume.saturating_sub(start);
            let boundary = if boundary < text.len() { boundary } else { 0 };
            let source = stream::prose(ch, &key, text, boundary, w, cx);
            let live = search.is_none()
                && !ch.later
                && ch.transcript.live_reply(m)
                && !cx.reduce_motion()
                && fence_body(text).is_none()
                && !text.starts_with("```")
                && !text.starts_with("~~~");
            let mut motion = gpui_base::text::TextViewMotion::default();
            if live {
                // Spread each poll across successive frames. GPUI compresses
                // long bursts to at most one fade before the last word starts.
                motion = motion
                    .with_stream_fade(Duration::from_millis(160))
                    .with_stream_fade_stagger(Duration::from_millis(22))
                    .with_stream_fade_easing(
                        gpui_base::motion::Easing::cubic_bezier(0.2, 0., 0.4, 1.).unwrap(),
                    );
            }
            let view = prose_view(key, &source, Some(ch), search.is_some(), w, cx).motion(motion);
            let view = finish(self.markdown(view, m.source, width, cx), text)
                .when(cfg!(target_os = "linux") && contains_han(text), |v| {
                    v.relative().bottom(px(2.))
                });
            out.child(view)
        };
        let mut code_end = 0;
        let mut baseline = px(turn.map_or(0., |t| (t + 1) as f32 * conversation::AUTHOR_HEIGHT));
        for block in blocks.iter() {
            out = prose(out, offset..block.span.start, w, cx);
            offset = block.span.end;
            if let Embed::Automation(id) = &block.source {
                let c = self.colors;
                // Receipts use an 8px block margin instead of the prose gap.
                out = out.child(
                    row()
                        .when(block.span.start > 0, |v| v.mt(px(8. - font * 0.9)))
                        .gap(px(8.))
                        .px(px(12.))
                        .py(px(10.))
                        .rounded(px(8.))
                        .bg(c.panel)
                        .border_1()
                        .border_color(c.seam)
                        .child(icon("calendar-clock", 16., c.sub))
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .typography(ty::CHAT_QUOTE)
                                .text_color(c.text)
                                .child(m.automation_title(id)),
                        ),
                );
            } else if let Embed::PartialCard = block.source {
                continue;
            } else if let Embed::Heading = block.source {
                // TextView's heading line is shorter than the 1.4em line box.
                let extra = font * 0.05;
                out = out.child(prose(col().pb(px(extra)), block.span.clone(), w, cx));
            } else if let Embed::Code(lines) = block.source {
                // Round code and its author's line on the same physical grid.
                // Rounding each fenced block separately accumulates drift
                // below short, repeated snippets.
                let h = ty::chat_code(font).leading() * lines as f32;
                let adjust = w.pixel_snap(baseline + h) - w.pixel_snap(baseline) - w.pixel_snap(h);
                baseline += h;
                // The 12 px code margin replaces the paragraph gap. Consecutive
                // code blocks share it, even when separated by blank lines.
                let correction = px(12. - font * 0.9);
                let before = !m.text[code_end..block.span.start].trim().is_empty();
                let after = !m.text[block.span.end..].trim().is_empty();
                let wrap = col().when(before, |v| v.mt(correction)).mb(if after {
                    correction + adjust
                } else {
                    adjust
                });
                out = out.child(prose(wrap, block.span.clone(), w, cx));
                code_end = block.span.end;
            } else if let Embed::Table(data) = &block.source {
                out = out.child(
                    data.render(
                        block.span.start,
                        width,
                        self.prefs.chat_size as f32,
                        self.colors,
                        search.map(|ch| ch.find.term.as_str()),
                    )
                    .mt(px(font * 0.1)),
                );
            } else if let Embed::Markdown(inner) = &block.source {
                let view = search_view(
                    format!("markdown-{row_id}-{}", block.span.start),
                    inner,
                    Some(ch),
                    search.is_some(),
                    w,
                    cx,
                );
                out = out.child(finish(self.markdown(view, m.source, width, cx), inner));
            } else {
                out = out.child(self.embedded(ch, m, block, size(width, 440.), w, cx))
            }
        }
        let body = prose(out, offset..m.text.len(), w, cx);
        // An asynchronously parsed new paragraph must not blank the already
        // visible part of a reply (including an interactive chart above it).
        if visible {
            ch.parsing_row.set(pending);
        } else if !ch.parsing_row.get() && !m.text.is_empty() {
            document.update(cx, |doc, _| doc.visible = true);
        }
        copyable_message(body, m.event as u64, m.copy_text(w, cx), cx)
    }
    pub(crate) fn zoom_image(
        &mut self,
        image: Entity<Photo>,
        name: String,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let photo = image.read(cx);
        if photo.needs_original() {
            let id = image.entity_id();
            let source = photo.source.clone();
            let renderer = cx.svg_renderer();
            let read = cx.background_spawn(async move {
                match &source {
                    PhotoSource::Memory(image) => preview::original(image, renderer),
                    PhotoSource::File(_, ImageFormat::Gif | ImageFormat::Webp) => {
                        source.load()?.to_image_data(renderer)
                    }
                    PhotoSource::File(..) => source.raster((u32::MAX, u32::MAX)).map(|v| v.0),
                }
            });
            cx.spawn(async move |weak, cx| {
                let result = read.await;
                let _ = weak.update(cx, |a, cx| {
                    if let Some(z) = a.popup.image.as_mut()
                        && z.source.entity_id() == id
                    {
                        match result {
                            Ok(frame) => z.set_detail(frame, cx),
                            Err(e) => a.error = e.to_string(),
                        }
                        cx.notify()
                    }
                });
            })
            .detach();
        }
        self.popup.image = Some(Zoom {
            source: image,
            name,
            scale: 1.,
            scroll: ScrollHandle::new(),
            detail: None,
            drag: None,
        });
        self.show(Panel::Lightbox, w, cx)
    }
    pub(crate) fn zoom_key(&mut self, key: &str, w: &Window, cx: &mut Cx) -> bool {
        let Some(z) = self.popup.image.as_mut() else {
            return false;
        };
        let delta = match key {
            "+" | "=" => {
                z.update(z.scale + 0.25, None, w, cx);
                return true;
            }
            "-" => {
                z.update(z.scale - 0.25, None, w, cx);
                return true;
            }
            "0" => {
                z.update(1., None, w, cx);
                return true;
            }
            "left" => point(px(64.), px(0.)),
            "right" => point(px(-64.), px(0.)),
            "up" => point(px(0.), px(64.)),
            "down" => point(px(0.), px(-64.)),
            "pageup" => point(px(0.), z.scroll.bounds().size.height * 0.9),
            "pagedown" => point(px(0.), z.scroll.bounds().size.height * (-0.9)),
            _ => return false,
        };
        z.pan(z.scroll.offset() + delta);
        true
    }
    pub(crate) fn lightbox(&self, w: &Window, cx: &Cx) -> Div {
        let Some(z) = &self.popup.image else {
            return col();
        };
        let c = self.colors;
        let mut top = row()
            .id("photo-tools")
            .h(px(44.))
            .pl(px(20.))
            .pr(px(6.))
            .gap(px(2.))
            .rounded_full()
            .bg(c.card.opacity(0.94))
            .shadow_md()
            .border_1()
            .border_color(c.panel)
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                label(z.name.clone(), ty::ACTION, c.text)
                    .max_w(px(234.))
                    .mr(px(12.)),
            );
        for (i, symbol) in ["minus", "", "plus", "x"].into_iter().enumerate() {
            if i == 3 {
                top = top.child(divider(c).mx(px(4.)))
            }
            let disabled = (i == 0 && z.scale <= 0.25) || (i == 2 && z.scale >= z.max(cx));
            let item = action(("picture-action", i), cx, move |a, w, cx| {
                if i == 3 {
                    a.dismiss(w, cx)
                } else if let Some(z) = a.popup.image.as_mut() {
                    z.update(
                        match i {
                            0 => z.scale - 0.25,
                            2 => z.scale + 0.25,
                            _ => 1.,
                        },
                        None,
                        w,
                        cx,
                    )
                }
            })
            .aria_label(tr(["zoomOut", "resetZoom", "zoomIn", "close"][i]))
            .size(px(34.))
            .rounded_full()
            .justify_center()
            .hover(move |s| s.bg(c.selected))
            .when(disabled, |v| v.tab_stop(false).opacity(0.4));
            top = top.child(if i == 1 {
                item.w(px(50.))
                    .child(label(format!("{:.0}%", z.scale * 100.), ty::BODY, c.text))
            } else {
                item.child(icon(symbol, 16., c.text))
            })
        }
        let layout = z.layout(z.scale, w, cx);
        let photo = z.source.read(cx);
        let diagram = photo.diagram.is_some();
        let shade = if diagram {
            if c.dark {
                gpui::black().opacity(0.6)
            } else {
                gpui::white().opacity(0.72)
            }
        } else {
            Hsla::from(rgba(0x0d131e8a))
        };
        let frame = z
            .detail
            .as_ref()
            .map_or_else(|| photo.frame.clone(), |v| v.read(cx).clone());
        let (iw, ih) = (layout.image.width, layout.image.height);
        let (vw, vh) = (layout.viewport.width, layout.viewport.height);
        let original = z.source.clone();
        let content = div()
            .id("photo-scroll")
            .w(px(vw))
            .h(px(vh))
            .overflow_scroll()
            .track_scroll(&z.scroll)
            .cursor(if z.drag.is_some() {
                CursorStyle::ClosedHand
            } else {
                CursorStyle::OpenHand
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |a, e: &MouseDownEvent, _, cx| {
                    a.copy_image_menu(original.clone(), e, cx)
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|a, e: &MouseDownEvent, _, cx| {
                    if let Some(z) = a.popup.image.as_mut() {
                        z.drag = Some((e.position, z.scroll.offset()));
                        cx.notify()
                    }
                }),
            )
            .on_scroll(cx.listener(|a, e: &ScrollEvent, w, cx| {
                if (e.modifiers.platform || e.modifiers.control)
                    && let Some(z) = a.popup.image.as_mut()
                {
                    let delta = f32::from(e.delta.pixel_delta(px(16.)).y);
                    z.update(z.scale * (delta * 0.01).exp(), Some(e.position), w, cx);
                    cx.stop_propagation()
                }
            }))
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                img(frame)
                    .w(px(iw))
                    .h(px(ih))
                    .flex_none()
                    .ml(px(((vw - iw) / 2.).max(0.)))
                    .mt(px(((vh - ih) / 2.).max(0.)))
                    .object_fit(ObjectFit::Contain),
            );
        col()
            .size_full()
            .items_center()
            .bg(shade)
            .pt(px(14.))
            .pb(px(16.))
            .gap(px(16.))
            .child(top)
            .on_mouse_move(cx.listener(|a, e: &MouseMoveEvent, _, cx| {
                if e.dragging()
                    && let Some(z) = &a.popup.image
                    && let Some((at, offset)) = z.drag
                {
                    z.pan(offset + e.position - at);
                    cx.notify()
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|a, _, _, cx| {
                    if let Some(z) = a.popup.image.as_mut() {
                        z.drag = None;
                        cx.notify()
                    }
                }),
            )
            .child(
                col().flex_1().justify_center().child(
                    col()
                        .relative()
                        .w(px(layout.outer.width))
                        .h(px(layout.outer.height))
                        .when(vw < layout.outer.width, |v| v.bg(c.weak))
                        .child(content)
                        .child(viewport_tracks(
                            &z.scroll,
                            layout.outer.width - vw,
                            layout.outer.height - vh,
                        )),
                ),
            )
    }
    pub(crate) fn copy_photo(&self, cx: &mut Cx) {
        if let Some(z) = &self.popup.image {
            z.source.read(cx).source.clone().copy(cx)
        }
    }
}

fn media_placeholder(width: f32, photo: bool, index: usize, c: Colors) -> Div {
    let (width, height) = if photo {
        frame_size(width)
    } else {
        (width, 64.)
    };
    col()
        .flex_none()
        .w(px(width))
        .h(px(height))
        .rounded(px(8.))
        .bg(c.weak)
        .items_center()
        .justify_center()
        .child(
            div()
                .id(("loading-media", index))
                .role(gpui::Role::ProgressIndicator)
                .aria_label(tr("loading"))
                .child(icon("loader-circle", 18., c.muted)),
        )
}

fn frame_size(width: f32) -> (f32, f32) {
    let width = width.clamp(1., 480.);
    (width, width / 1.65)
}
fn generation_background(failed: bool) -> Arc<RenderImage> {
    // The three overlapping ellipses are the gradients from sessionContent.css.
    // Sample into a small texture once, then composite the footer in GPUI.
    static ERROR: std::sync::OnceLock<Arc<RenderImage>> = std::sync::OnceLock::new();
    static LIVE: std::sync::OnceLock<Arc<RenderImage>> = std::sync::OnceLock::new();
    let slot = if failed { &ERROR } else { &LIVE };
    slot.get_or_init(|| {
        let surface = image::RgbaImage::from_fn(165, 100, |x, y| {
            let x = (x as f32 / 165. + 0.32) / 1.64;
            let y = (y as f32 / 100. + 0.32) / 1.64;
            let mut bg = [69., 73., 100.];
            for (cx, cy, r, color) in [
                (0.49f32, 0.51f32, 0.53, [192., 151., 188.]),
                (0.32, 0.32, 0.39, [169., 194., 250.]),
                (0.68, 0.46, 0.28, [255., 192., 154.]),
            ] {
                let d = ((x - cx) / cx.max(1. - cx)).hypot((y - cy) / cy.max(1. - cy))
                    / (r * 2f32.sqrt());
                let alpha = (1. - d).max(0.);
                for (value, target) in bg.iter_mut().zip(color) {
                    *value += (target - *value) * alpha
                }
            }
            if failed {
                let gray = bg[0] * 0.213 + bg[1] * 0.715 + bg[2] * 0.072;
                for value in &mut bg {
                    *value = (*value * 0.25 + gray * 0.75) * 0.65
                }
            }
            image::Rgba([bg[2] as u8, bg[1] as u8, bg[0] as u8, 255])
        });
        Arc::new(RenderImage::new([image::Frame::new(surface)]))
    })
    .clone()
}
#[derive(Default)]
struct Retry {
    loading: bool,
    error: String,
}
impl Cala {
    fn generation(
        &self,
        ch: &session::Chat,
        msg: &transcript::Message,
        width: f32,
        reload: Option<Entity<Media>>,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let field = ch.input.entity_id();
        let id = ch.id.clone();
        let task = self.board.task(&ch.id);
        let stopped = msg.status == "interrupted";
        let unavailable = stopped || msg.status == "failed" || reload.is_some();
        let retry = reload.is_some()
            || (!self.busy
                && ch.transcript.ended
                && !ch.later
                && !task.is_null()
                && !session::active(task)
                && task.s("status") != "queued"
                && task.s("race_state") != "inactive"
                && ch.pending_requests() == 0
                && self.prefs.queued(&ch.id).next().is_none()
                && ch
                    .transcript
                    .prompts
                    .last()
                    .is_none_or(|&i| ch.transcript.rows[i].source < msg.source));
        let status = if stopped {
            "interrupted"
        } else if reload.is_some() {
            "imageUnavailable"
        } else if unavailable {
            "imageGenerationFailed"
        } else {
            "generatingImage"
        };
        let (width, height) = frame_size(width);
        let mut area = col()
            .w(px(width))
            .h(px(height))
            .flex_none()
            .rounded(px(16.))
            .overflow_hidden()
            .relative()
            .justify_end()
            .child(
                img(generation_background(unavailable))
                    .rounded(px(16.))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Fill),
            );
        let white = Hsla::from(rgb(0xffffff));
        let mut footer = col()
            .rounded_b(px(16.))
            .px(px(20.))
            .pt(px(52.))
            .pb(px(16.))
            .gap(px(12.))
            .bg(linear_gradient(
                180.,
                linear_color_stop(rgba(0x14142400), 0.),
                linear_color_stop(rgba(0x141424cd), 1.),
            ));
        let mut controls = row()
            .gap(px(12.))
            .child(label(tr(status), ty::ITEM, white).flex_1());
        if unavailable {
            let state =
                w.use_keyed_state(format!("regenerate-{field}-{}", msg.event), cx, |_, _| {
                    Retry::default()
                });
            let pending = state.read(cx).loading;
            let error = state.read(cx).error.clone();
            if retry {
                let title = tr(if reload.is_some() {
                    "retry"
                } else {
                    "regenerateImage"
                });
                let button = action("retry-picture", cx, move |a, w, cx| {
                    if state.read(cx).loading {
                        return;
                    }
                    if let Some(media) = &reload {
                        media.update(cx, |m, cx| m.fetch(w, cx));
                        return;
                    }
                    let route = resource("tasks", &id, "reply");
                    let payload = json!({"prompt":tr("retryImagePrompt"),"expected_idle":true});
                    state.update(cx, |s, _| {
                        s.loading = true;
                        s.error.clear()
                    });
                    let state = state.clone();
                    a.job(
                        w,
                        cx,
                        move |core| core.request("POST", &route, payload),
                        move |a, r, w, cx| {
                            if let Err(e) = r {
                                state.update(cx, |s, _| {
                                    s.loading = false;
                                    s.error = e.to_string()
                                });
                            } else {
                                if let Some(ch) = a.chat_by_field(field) {
                                    ch.list.scroll_to_end()
                                }
                                a.after_dispatch(w, cx);
                                a.poll_session(w, cx)
                            }
                            cx.notify()
                        },
                    );
                })
                .h(px(41.))
                .px(px(16.))
                .rounded(px(12.))
                .bg(white.opacity(0.15))
                .hover(move |v| v.bg(white.opacity(0.22)))
                .when(pending, |v| v.child(icon("loader-circle", 16., white)))
                .when(!pending, |v| v.child(label(title, ty::ITEM, white)));
                controls = controls.child(button)
            }
            footer = footer.child(controls).when(!error.is_empty(), |v| {
                v.child(label(error, ty::CONTROL, white).whitespace_normal())
            })
        } else {
            if let Some(since) = msg.since {
                let secs = (chrono::Utc::now().timestamp_millis() - since).max(0) / 1000;
                controls = controls.child(label(
                    format!("{}:{:02}", secs / 60, secs % 60),
                    ty::ITEM,
                    white.opacity(0.8),
                ));
            }
            let mut track = div()
                .relative()
                .h(px(3.))
                .w_full()
                .overflow_hidden()
                .rounded(px(2.))
                .bg(white.opacity(0.25));
            let streak = div()
                .absolute()
                .h_full()
                .w(relative(0.44))
                .bg(linear_gradient(
                    90.,
                    linear_color_stop(white.opacity(0.), 0.),
                    linear_color_stop(white, 1.),
                ));
            if cx.reduce_motion() {
                track = track.child(streak)
            } else {
                track = track.child(
                    streak.with_animation(
                        "glide",
                        Animation::new(Duration::from_secs(5))
                            .repeat()
                            .with_max_fps(24.),
                        |line, t| {
                            line.left(relative(0.28 - 0.36 * (t * std::f32::consts::TAU).cos()))
                        },
                    ),
                )
            }
            footer = footer.child(controls).child(track)
        }
        area = area.child(footer);
        area
    }
}

pub(crate) enum Selection {
    Text(String),
    Image(Entity<Photo>),
}
impl Cala {
    pub(crate) fn copy_text_menu(&mut self, text: String, e: &MouseDownEvent, cx: &mut Cx) {
        self.popup.selection = Some((e.position, Selection::Text(text)));
        cx.stop_propagation();
        cx.notify()
    }
    pub(crate) fn copy_image_menu(
        &mut self,
        image: Entity<Photo>,
        e: &MouseDownEvent,
        cx: &mut Cx,
    ) {
        self.popup.selection = Some((e.position, Selection::Image(image)));
        cx.stop_propagation();
        cx.notify()
    }
    pub(crate) fn copy_selected(&mut self, cx: &mut Cx) {
        let Some((_, value)) = self.popup.selection.take() else {
            return;
        };
        let item = match value {
            Selection::Image(image) => {
                image.read(cx).source.clone().copy(cx);
                cx.notify();
                return;
            }
            Selection::Text(text) => ClipboardItem::new_string(text),
        };
        cx.write_to_clipboard(item);
        cx.notify()
    }
    pub(crate) fn selection_menu(&self, w: &Window, cx: &Cx) -> Option<Stateful<Div>> {
        let (p, what) = self.popup.selection.as_ref()?;
        let c = self.colors;
        let pos = point(
            p.x.min(w.viewport_size().width - px(154.)),
            p.y.min(w.viewport_size().height - px(54.)),
        );
        let caption = tr(if matches!(what, Selection::Image(_)) {
            "copyImage"
        } else {
            "copy"
        });
        Some(
            click_area("dismiss-selection", cx, |a, _, _| a.popup.selection = None)
                .absolute()
                .inset_0()
                .occlude()
                .cursor_default()
                .child(
                    popup("selection", 146., c)
                        .absolute()
                        .left(pos.x)
                        .top(pos.y)
                        .p(px(5.))
                        .rounded(px(10.))
                        .child(menu_item(
                            "copy-selection",
                            "copy",
                            caption,
                            c,
                            cx,
                            |a, _, cx| a.copy_selected(cx),
                        )),
                ),
        )
    }
}

// GPUI's text view handles rich inline markup and links. Compact text-only
// tables also use the desktop's first-column minimum and horizontal overflow.
#[derive(Debug, PartialEq, Eq, Clone)]
struct PlainTable {
    align: Vec<markdown::mdast::AlignKind>,
    rows: Vec<Vec<SharedString>>,
}
impl PlainTable {
    fn parse(table: markdown::mdast::Table) -> Option<Self> {
        let mut rows = Vec::new();
        for row in table.children {
            let mut cells = Vec::new();
            for cell in row.children()?.iter().take(table.align.len()) {
                if !cell.children()?.iter().all(|c| matches!(c, Node::Text(_))) {
                    return None;
                }
                cells.push(cell.to_string().into())
            }
            cells.resize(table.align.len(), SharedString::default());
            rows.push(cells);
        }
        (!table.align.is_empty()).then_some(Self {
            align: table.align,
            rows,
        })
    }
    fn widths(&self, space: f32, font: f32) -> Vec<f32> {
        let mut widths: Vec<_> = (0..self.align.len())
            .map(|i| {
                let em = self
                    .rows
                    .iter()
                    .map(|row| {
                        row[i]
                            .chars()
                            .map(|c| if c.is_ascii() { 0.56 } else { 1. })
                            .sum::<f32>()
                    })
                    .fold(0., f32::max);
                22. + em.clamp(if i == 0 { 6. } else { 3. }, 32.) * font
            })
            .collect();
        let total = widths.iter().sum::<f32>();
        let ratio = (space / total).max(1.);
        for width in &mut widths {
            *width *= ratio
        }
        widths
    }
    fn render(&self, id: usize, width: f32, size: f32, c: Colors, highlight: Option<&str>) -> Div {
        use markdown::mdast::AlignKind;
        let pattern = highlight.filter(|s| !s.is_empty()).and_then(|term| {
            regex::RegexBuilder::new(&regex::escape(term))
                .case_insensitive(true)
                .build()
                .ok()
        });
        let font = (size - 1.).max(13.);
        let widths = self.widths(width - 2., font);
        let mut body = col().w(px(widths.iter().sum())).flex_none();
        for (i, values) in self.rows.iter().enumerate() {
            let mut track = row()
                .items_stretch()
                .flex_none()
                .text_size(px(font))
                .when(i > 0, |v| v.border_t_1().border_color(c.seam))
                .when(i == 0, |v| {
                    v.bg(c.text.opacity(0.04)).font_weight(ty::ACTION_WEIGHT)
                });
            for (j, text) in values.iter().enumerate() {
                let ranges = pattern.iter().flat_map(|re| re.find_iter(text)).map(|m| {
                    (
                        m.range(),
                        HighlightStyle {
                            color: Some(c.info),
                            ..Default::default()
                        },
                    )
                });
                let selectable = gpui_base::SelectableText::new("value", text.clone())
                    .in_paint_order()
                    .highlights(ranges);
                let content = div()
                    .id(("column", j))
                    .min_w_0()
                    .role(gpui::Role::Label)
                    .aria_value(text.clone())
                    .line_height(ty::content(font).leading())
                    .text_color(c.text)
                    .child(selection::CellText {
                        text: selectable,
                        width: px(widths[j]),
                        align: self.align[j],
                    });
                track = track.child(
                    div()
                        .flex_none()
                        .w(px(widths[j]))
                        .py(px(8.))
                        .px(px(10.))
                        .when(j != 0, |v| v.border_l_1().border_color(c.seam))
                        .when(self.align[j] == AlignKind::Center, |v| {
                            v.flex().justify_center().text_center()
                        })
                        .when(self.align[j] == AlignKind::Right, |v| {
                            v.flex().justify_end().text_right()
                        })
                        .child(content),
                )
            }
            body = body.child(track.id(("row", i)))
        }
        col()
            .w_full()
            .flex_none()
            .border_1()
            .border_color(c.seam)
            .rounded(px(12.))
            .overflow_hidden()
            .child(
                col()
                    .id(("message-table", id))
                    .w_full()
                    .overflow_x_scroll()
                    .child(body),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Embed, chat_breaks, markdown_source, reference, special};
    #[test]
    fn zoom_uses_the_scrollable_viewport_and_keeps_its_center() {
        use super::PictureLayout;
        use gpui::{point, px, size};
        let layout =
            |zoom| PictureLayout::new(size(778., 778.), size(1408., 778.), false, zoom, 11.);
        let fit = layout(1.);
        let zoom = layout(1.25);
        assert_eq!(zoom.viewport, size(767., 767.));
        assert_eq!(zoom.image, size(958.75, 958.75));
        let origin = point(px(0.), px(0.));
        let offset = fit.offset(&zoom, origin, point(389., 389.));
        assert_eq!(offset, point(px(-95.875), px(-95.875)));
        assert_eq!(zoom.offset(&fit, offset, point(383.5, 383.5)), origin);
        assert_eq!(layout(0.5).offset(&zoom, origin, point(389., 389.)), offset);
        let overlay = PictureLayout::new(size(1167., 778.), size(1408., 778.), false, 2., 0.);
        assert_eq!(overlay.viewport, size(1167., 778.));
        assert_eq!(overlay.image, size(2334., 1556.));
        let mut layout = PictureLayout::new(overlay.viewport, overlay.viewport, false, 1., 0.);
        let mut offset = origin;
        for level in [1.25, 1.5, 1.75, 2.] {
            let next = PictureLayout::new(layout.viewport, layout.viewport, false, level, 0.);
            offset = layout.offset(&next, offset, point(583.5, 389.));
            layout = next;
        }
        assert_eq!(offset, point(px(-583.5), px(-389.)));
    }
    #[test]
    fn preserve_soft_breaks_in_chat_without_editing_markdown_blocks() {
        assert_eq!(
            chat_breaks("核对退款金额\n核对退款金额"),
            "核对退款金额  \n核对退款金额"
        );
        assert_eq!(
            chat_breaks("First\r\n中文\n**粗体**\nEnglish"),
            "First  \r\n中文  \n**粗体**  \nEnglish"
        );
        for text in [
            "一  \n二",
            "一\\\n二",
            "一\n\n二",
            "~~~rust\nlet n = 0;\n~~~",
            "a | b\n---|---\nc | d",
            "1. a\n2. b",
            "\x60跨\n行\x60",
        ] {
            assert_eq!(chat_breaks(text), text);
        }
    }
    #[test]
    fn png_preview_reads_odd_dimensions_and_transparent_edges() {
        use super::preview::png_rows;
        fn png(data: impl Into<image::DynamicImage>) -> Vec<u8> {
            let mut out = std::io::Cursor::new(vec![]);
            data.into()
                .write_to(&mut out, image::ImageFormat::Png)
                .unwrap();
            out.into_inner()
        }
        let bytes = png(image::RgbImage::from_fn(75, 39, |x, y| {
            image::Rgb([x as u8, 47, y as u8])
        }));
        let (half, natural) = png_rows(&bytes, (24, 60)).unwrap().unwrap();
        assert_eq!(natural, (75, 39));
        assert_eq!(half.dimensions(), (24, 12));
        assert_eq!(half.get_pixel(23, 11).0, [73, 47, 37, 255]);
        let (full, _) = png_rows(&bytes, (75, 39)).unwrap().unwrap();
        assert_eq!(full.get_pixel(74, 38).0, [74, 47, 38, 255]);
        let alpha = png(image::RgbaImage::from_fn(2, 2, |x, _| {
            image::Rgba(if x == 0 {
                [255, 0, 0, 255]
            } else {
                [0, 0, 255, 0]
            })
        }));
        let (one, _) = png_rows(&alpha, (1, 1)).unwrap().unwrap();
        assert_eq!(one.get_pixel(0, 0).0, [255, 0, 0, 128]);

        // Compare both axes and the clipped outer taps against a full raster.
        for (w, h, size) in [
            (315, 327, (107, 123)),
            (221, 107, (126, 17)),
            (1, 73, (9, 11)),
        ] {
            let rgb = image::RgbImage::from_fn(w, h, |x, y| {
                image::Rgb([(x * 97 + y * 17) as u8, (x ^ y) as u8, (y * 83) as u8])
            });
            let (actual, _) = png_rows(&png(rgb.clone()), size).unwrap().unwrap();
            let expected = image::imageops::resize(
                &rgb,
                actual.width(),
                actual.height(),
                image::imageops::FilterType::CatmullRom,
            );
            for (pixel, reference) in actual.pixels().zip(expected.pixels()) {
                assert_eq!(pixel.0[3], 255);
                for (got, want) in pixel.0.iter().zip(reference.0) {
                    assert!(got.abs_diff(want) <= 1, "{pixel:?} {reference:?}");
                }
            }
        }

        // Narrow alternating lines above the destination Nyquist limit
        // should not become large waves after a non-integer reduction.
        let grid = png(image::RgbImage::from_fn(300, 180, |x, y| {
            image::Rgb([if (x / 3 + y / 3) % 2 == 0 { 0 } else { 255 }; 3])
        }));
        // At 44% these fine lines still resolve on the physical display.
        // Compare the streaming blend against full and half resolution
        // textures sampled independently. The half level averages 2x2 blocks.
        let (expanded, _) = png_rows(&grid, (132, 88)).unwrap().unwrap();
        let original = image::load_from_memory(&grid).unwrap().to_rgb8();
        let half = image::RgbImage::from_fn(150, 90, |x, y| {
            let sum: u32 = [(0, 0), (1, 0), (0, 1), (1, 1)]
                .into_iter()
                .map(|(dx, dy)| u32::from(original.get_pixel(2 * x + dx, 2 * y + dy)[0]))
                .sum();
            image::Rgb([((sum + 2) / 4) as u8; 3])
        });
        let bias = (300_f32 / 132.).log2() - 0.5;
        for (x, y, p) in expanded.enumerate_pixels() {
            let sample = |image: &image::RgbImage| {
                let sx = image.width() as f32 / expanded.width() as f32;
                let sy = image.height() as f32 / expanded.height() as f32;
                let at = |pos: u32, scale: f32| (pos as f32 + 0.5) * scale - 0.5;
                f32::from(
                    image::imageops::interpolate_bilinear(image, at(x, sx), at(y, sy)).unwrap()[0],
                )
            };
            let value = sample(&original) * (1. - bias) + sample(&half) * bias;
            assert!(p[0].abs_diff(value.round() as u8) <= 1);
        }
        let (thumb, _) = png_rows(&grid, (80, 48)).unwrap().unwrap();
        let contrast = thumb
            .enumerate_pixels()
            .filter(|(x, y, _)| (2..78).contains(x) && (2..46).contains(y))
            .map(|(_, _, p)| p.0[0].abs_diff(128))
            .max()
            .unwrap();
        assert!(contrast <= 15, "aliasing contrast {contrast}");
        for (w, h) in [
            (1, 7),
            (7, 1),
            (1, 1),
            (9, 11),
            (7, 9),
            (25, 25),
            (225, 115),
        ] {
            let flat = png(image::RgbaImage::from_pixel(
                w,
                h,
                image::Rgba([63, 123, 7, 114]),
            ));
            let (image, _) = png_rows(&flat, (5, 5)).unwrap().unwrap();
            assert!(image.pixels().all(|p| p.0 == [63, 123, 7, 114]));
        }
    }
    #[test]
    fn previews_keep_original_size_bytes_and_straight_alpha() {
        let encoded = |size| {
            let mut data = std::io::Cursor::new(Vec::new());
            let rgba =
                image::RgbaImage::from_pixel(size, size / 2, image::Rgba([128, 40, 230, 192]));
            rgba.write_to(&mut data, image::ImageFormat::Png).unwrap();
            data.into_inner()
        };
        let svg = gpui::SvgRenderer::new(std::sync::Arc::new(()));
        let bytes = encoded(500);
        let photo = super::Photo::inline(
            gpui::ImageFormat::Png,
            bytes.clone(),
            svg.clone(),
            (100, 100),
        )
        .unwrap();
        assert!(photo.needs_original());
        assert_eq!(photo.fit(420., 300.), (420., 210.));
        assert_eq!(photo.frame.size(0).width.0, 100);
        assert_eq!(photo.frame.as_bytes(0).unwrap().len(), 100 * 50 * 4);
        assert_eq!(&photo.frame.as_bytes(0).unwrap()[..4], &[230, 40, 128, 192]);
        let source = photo.source.load().unwrap();
        assert_eq!(source.bytes(), bytes);
        let original = super::preview::original(&source, svg.clone()).unwrap();
        assert_eq!(
            original.as_bytes(0),
            source.to_image_data(svg.clone()).unwrap().as_bytes(0)
        );
        assert_eq!(original.size(0).width.0, 500);
        let small =
            super::Photo::inline(gpui::ImageFormat::Png, encoded(88), svg, (100, 100)).unwrap();
        assert!(!small.needs_original());
        assert_eq!(small.fit(150., 120.), (88., 44.));
    }
    #[test]
    fn images_render_once_before_download() {
        let pictures = special(
            "- **桌面** [图](file:///tmp/a.jpg)\n- **窄窗** [B](/tmp/b.PNG)\n\n[下载](sandbox:/tmp/a.jpg)",
        );
        assert_eq!(pictures.len(), 2);
        assert_eq!(
            special("![图](/tmp/a.jpg)\n\n[下载](file:///tmp/a.jpg)").len(),
            1
        );
        assert!(special("[web](https://example.org/item.jpg) [doc](guide.md)").is_empty())
    }
    #[test]
    fn fence_requires_real_end() {
        assert_eq!(
            special("~~~~visualize 网络\nexample\n~~~")[0].source,
            Embed::Pending
        );
        assert!(matches!(
            &special("~~~visualize 网络\nexample\n~~~~")[0].source,
            Embed::Html { body, .. } if body == "example"
        ));
        assert!(special("> ~~~visualize\n> sample\n> ~~~").is_empty());
    }
    #[test]
    fn only_standalone_visual_references() {
        let msg = "\u{e200}visualize\u{e202}{\"path\":\"/project/中文 1.html\"}\u{e201}";
        assert_eq!(special(&format!("开头\n{msg}\n结尾")).len(), 1);
        for text in [format!("> {msg}"), format!("引用 {msg}")] {
            assert!(special(&text).is_empty())
        }
        let quoted = special(&format!("~~~rust\n{msg}\n~~~"));
        assert_eq!(quoted.len(), 1);
        assert_eq!(quoted[0].source, Embed::Code(1));
        let wide = msg.replace("\"path\"", "\"mode\":\"wide\",\"path\"");
        assert!(matches!(
            reference(&wide),
            Some((Embed::Ref { wide: true, .. }, _))
        ));
        assert!(reference(&msg.replace("/project/", "https://host/")).is_none());
        assert_eq!(markdown_source("file:///some/a%20b+c.md"), "/some/a b+c.md");
    }
}
