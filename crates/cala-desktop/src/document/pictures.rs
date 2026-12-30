//! Markdown images resolve relative to the open document on the executor.
//! GPUI measures all paragraphs for scrolling. Start reading only on paint.
use super::*;
use gpui_base::{MarkdownNode, MarkdownParseContext, MarkdownPlugin};
use markdown::mdast::Node;
use std::sync::OnceLock;

#[derive(Clone, PartialEq, Eq, Hash)]
enum Asset {
    Image(SharedString),
    Diagram(SharedString, bool),
}

enum Load {
    Pending { _read: Task<()> },
    Ready(Entity<rich::Photo>),
    Missing,
}

#[derive(Default)]
pub(super) struct Cache(HashMap<Asset, Load>);

impl Cache {
    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    pub(super) fn count(&self) -> (usize, usize, usize) {
        let mut diagrams = 0;
        let mut found = 0;
        let mut missing = 0;
        for (asset, state) in &self.0 {
            match state {
                Load::Ready(_) if matches!(asset, Asset::Diagram(..)) => diagrams += 1,
                Load::Ready(_) => found += 1,
                Load::Missing => missing += 1,
                _ => {}
            }
        }
        (found, diagrams, missing)
    }
}

impl Document {
    fn read_picture(&mut self, asset: Asset, width: f32, w: &mut Window, cx: &mut DocCx) {
        if self.pictures.0.contains_key(&asset) {
            return;
        }
        let core = self.core.clone();
        let task = self.task.clone();
        let event = self.event;
        let svg = cx.svg_renderer();
        let key = asset.clone();
        let bound = (width * w.scale_factor()).ceil().max(1.) as u32;
        let read = cx.spawn_in(w, async move |weak, cx| {
            let result = match &asset {
                Asset::Image(uri) => {
                    let uri = uri.clone();
                    cx.background_spawn(async move {
                        rich::inline_photo(&uri, svg, (bound, 8192), || {
                            asset::Asset::fetch(&core, &task, &uri, event)
                        })
                    })
                    .await
                }
                Asset::Diagram(code, dark) => {
                    rich::diagram_photo(code.to_string(), *dark, width, cx).await
                }
            };
            let _ = weak.update(cx, |d, cx| {
                let state = match result {
                    Ok(p) => Load::Ready(p.view(cx)),
                    Err(_) => Load::Missing,
                };
                d.pictures.0.insert(asset, state);
                if let Some(model) = &d.find.preview {
                    model.update(cx, |s, cx| s.invalidate_inline_layout(cx));
                }
                cx.notify();
            });
        });
        self.pictures.0.insert(key, Load::Pending { _read: read });
    }
}

pub(super) struct Pictures {
    document: WeakEntity<Document>,
    width: f32,
    colors: Colors,
    references: OnceLock<HashMap<String, String>>,
}

impl Pictures {
    pub(super) fn new(document: WeakEntity<Document>, width: f32, colors: Colors) -> Self {
        Self {
            document,
            width,
            colors,
            references: OnceLock::new(),
        }
    }
    fn references(&self, source: &str) -> &HashMap<String, String> {
        self.references.get_or_init(|| {
            fn visit(node: &Node, urls: &mut HashMap<String, String>) {
                if let Node::Definition(link) = node {
                    urls.entry(link.identifier.clone())
                        .or_insert_with(|| link.url.clone());
                }
                for child in node.children().into_iter().flatten() {
                    visit(child, urls)
                }
            }
            let mut urls = HashMap::new();
            if let Ok(doc) = markdown::to_mdast(source, &markdown::ParseOptions::gfm()) {
                visit(&doc, &mut urls);
            }
            urls
        })
    }
}

impl MarkdownPlugin for Pictures {
    fn name(&self) -> &str {
        "document-image"
    }

    fn parse(&self, node: &Node, source: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let (url, alt) = match node {
            Node::Image(i) => (&i.url, &i.alt),
            Node::ImageReference(i) => {
                (self.references(source.source()).get(&i.identifier)?, &i.alt)
            }
            _ => return None,
        };
        Some(
            MarkdownNode::new(self.name(), SharedString::from(url.clone()))
                .text("")
                .accessibility_label(alt.clone()),
        )
    }

    fn render(&self, node: &MarkdownNode, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(doc) = self.document.upgrade() else {
            return div();
        };
        let d = doc.read(cx);
        let raw = node.data::<SharedString>().unwrap();
        let file = links::file(raw, &d.path);
        let uri = file.map_or_else(|| raw.clone(), |link| SharedString::from(link.path));
        let key = ("doc-picture", node.source_range().unwrap().start);
        let parent = d.parent.clone();
        let c = self.colors;
        let asset = Asset::Image(uri.clone());
        match d.pictures.0.get(&asset) {
            Some(Load::Ready(image)) => {
                let photo = image.read(cx);
                let (width, height) = photo.fit(self.width, f32::MAX);
                let picture = image.clone();
                let name = first(node.accessibility_name(), &tr("image")).to_string();
                let original = image.clone();
                let menu = parent.clone();
                let event = d.event;
                div().w(px(width)).h(px(height)).child(
                    div()
                        .id(key)
                        .key_button(c.focus())
                        .aria_label(name.clone())
                        .size_full()
                        .cursor_pointer()
                        .on_click(move |_, w, cx| {
                            let _ = parent.update(cx, |a, cx| {
                                if let Some(link) = links::file(&uri, "") {
                                    a.show_section(link, event, w, cx);
                                } else {
                                    a.show_picture(picture.clone(), &name, w, cx);
                                }
                            });
                            cx.stop_propagation()
                        })
                        .on_mouse_down(MouseButton::Right, move |e, w, cx| {
                            let _ =
                                menu.update(cx, |a, cx| a.copy_image_menu(original.clone(), e, cx));
                            w.prevent_default();
                            cx.stop_propagation()
                        })
                        .child(photo.inline_img(8.)),
                )
            }
            Some(Load::Missing) => div()
                .h(px(24.))
                .text_color(c.sub)
                .child(tr("imageUnavailable")),
            state => div()
                .w(px(36.))
                .h(px(28.))
                .rounded(px(6.))
                .bg(c.panel)
                .when(state.is_none(), |v| v.child(self.load_on_paint(asset))),
        }
    }
}

impl Pictures {
    fn load_on_paint(&self, asset: Asset) -> impl IntoElement + use<> {
        let weak = self.document.clone();
        let width = self.width;
        canvas(
            |_, _, _| (),
            move |area, _, w, cx| {
                if area.intersects(&w.content_mask().bounds) {
                    let _ = weak.update(cx, |d, cx| d.read_picture(asset, width, w, cx));
                }
            },
        )
        .size_full()
    }

    pub(super) fn diagrams(
        self,
        extensions: gpui_base::MarkdownExtensions,
    ) -> gpui_base::MarkdownExtensions {
        extensions
            .block_parser(|node, source| {
                let Node::Code(code) = node else { return None };
                if !code.lang.as_ref()?.eq_ignore_ascii_case("mermaid") {
                    return None;
                }
                Some(
                    MarkdownNode::new("document-diagram", SharedString::from(code.value.clone()))
                        .text("")
                        .markdown(source.node_source(node)?.to_owned())
                        .accessibility_label("Mermaid"),
                )
            })
            .block_renderer("document-diagram", move |node, _, cx| {
                let Some(doc) = self.document.upgrade() else {
                    return div();
                };
                let d = doc.read(cx);
                let c = self.colors;
                let code = node.data::<SharedString>().unwrap();
                let key = Asset::Diagram(code.clone(), c.dark);
                let offset = node.source_range().unwrap().start;
                let frame = col().w_full();
                match d.pictures.0.get(&key) {
                    Some(Load::Ready(image)) => frame.child(rich::diagram_tile(
                        image,
                        offset,
                        self.width,
                        c,
                        d.parent.clone(),
                        cx,
                    )),
                    Some(Load::Missing) => frame.py(px(12.)).child(
                        TextView::markdown(("doc-mermaid", offset), node.as_markdown().to_owned())
                            .style(super::find::preview_style(c, cx))
                            .selectable(true)
                            .code_block_actions(conversation::code_bar(
                                self.width,
                                doc.entity_id().as_u64() as usize,
                                c,
                                true,
                            )),
                    ),
                    state => frame
                        .h(px(40.))
                        .justify_center()
                        .child(label(tr("rendering"), ty::CONTROL, c.sub))
                        .when(state.is_none(), |v| {
                            v.relative()
                                .child(div().absolute().inset_0().child(self.load_on_paint(key)))
                        }),
                }
            })
    }
}

impl Cala {
    // An image embedded as a data URL or fetched from the web has no
    // workspace path. Keep it in a temporary tab, outside saved file tabs.
    fn show_picture(
        &mut self,
        image: Entity<rich::Photo>,
        name: &str,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let path = format!("image://{}/{}", image.entity_id().as_u64(), name);
        let Some((index, doc)) = self.file_slot(&path, Origin::Picture, None, cx) else {
            return;
        };
        doc.update(cx, |d, cx| {
            d.address = name.to_owned();
            d.image = Some(image);
            d.loaded = true;
            cx.notify()
        });
        self.select_tool(index, w, cx);
    }
}
