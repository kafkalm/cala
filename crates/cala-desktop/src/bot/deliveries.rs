use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use gpui_component::{label::Label, scroll::ScrollableElement};
use std::{rc::Rc, sync::Arc};

#[derive(Default)]
pub(super) struct Files {
    bytes: Arc<Vec<u8>>,
    text: SharedString,
    photo: Option<Entity<rich::Photo>>,
    pdf: Option<Rc<browser::Surface>>,
    thumbs: HashMap<String, Option<Entity<Arc<RenderImage>>>>,
    generation: u64,
}
impl Files {
    pub fn view(&self) -> Option<&browser::Surface> {
        self.pdf.as_deref()
    }
    pub fn release(&mut self) {
        *self = Self {
            generation: self.generation + 1,
            ..Default::default()
        }
    }
    pub fn reconnect(&mut self, host: &str) {
        self.thumbs
            .retain(|id, image| image.is_some() || owner(id) != host);
    }
    pub fn hide(&mut self) {
        self.pdf = None;
        self.photo = None;
        self.text = "".into();
        self.bytes = Default::default();
        self.generation += 1
    }
}
fn size(n: i64) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1048576 {
        format!("{} KB", (n + 1023) / 1024)
    } else {
        format!("{:.1} MB", n as f64 / 1048576.)
    }
}
pub(super) fn project(name: &str, c: Colors) -> Div {
    row()
        .gap(px(4.))
        .child(icon("layout-grid", 13., c.sub))
        .child(label(
            first(name, &tr("allProjects")).to_owned(),
            12.,
            c.sub,
        ))
}
impl Cala {
    pub(super) fn open_bot_file(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        self.queries.remove("bot-file");
        self.assistant.files.hide();
        let id = id.to_owned();
        let route = resource("bot/files", &id, "");
        let generation = self.assistant.files.generation;
        let svg = cx.svg_renderer();
        let home = self.assistant.feed.home.clone();
        self.job(
            w,
            cx,
            move |api| {
                let mut data = api.get(&route)?;
                feed::qualify(&mut data, &owner(&id), &home);
                let content = data["data"].take();
                let mut bytes = STANDARD.decode(content.as_str().unwrap_or(""))?;
                let text = if data.s("mime").starts_with("text/") {
                    String::from_utf8_lossy(&bytes)
                        .chars()
                        .take(100_000)
                        .collect::<String>()
                } else {
                    String::new()
                };
                let text = if data.s("mime").starts_with("text/markdown") {
                    markup::source(&text)
                } else {
                    text
                };
                let pdf = if data.s("mime") == "application/pdf" {
                    Some(content)
                } else {
                    None
                };
                let photo = if let Some(format) =
                    document::raster(data.s("name"), data.s("mime"), &bytes)
                {
                    Some(rich::Photo::inline(
                        format,
                        std::mem::take(&mut bytes),
                        svg,
                        (720, 580),
                    )?)
                } else {
                    None
                };
                Ok((data, bytes, text, photo, pdf))
            },
            move |a, res, w, cx| {
                let f = &mut a.assistant.files;
                if generation != f.generation {
                    return;
                }
                match res {
                    Ok((data, bytes, text, photo, pdf)) => {
                        f.bytes = Arc::new(bytes);
                        f.photo = photo.map(|p| p.view(cx));
                        f.text = text.into();
                        if let Some(content) = pdf
                            && let Some(surface) = browser::Surface::new(w, 330.)
                        {
                            surface.command(8, content.as_str().unwrap_or(""), "");
                            f.pdf = Some(Rc::new(surface));
                        }
                        a.queries.insert("bot-file".into(), data);
                        a.bot_query("versions", false, w, cx);
                    }
                    Err(e) => a.assistant.error = e.to_string(),
                }
                cx.notify()
            },
        );
    }
    fn save_bot_file(&mut self, w: &mut Window, cx: &mut Cx) {
        let name = self.data("bot-file").s("name");
        let base = std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_default()
            .join("Downloads");
        let target = cx.prompt_for_new_path(&base, Some(name));
        let bytes = self.assistant.files.bytes.clone();
        let photo = self
            .assistant
            .files
            .photo
            .as_ref()
            .map(|p| p.read(cx).source.clone());
        cx.spawn_in(w, async move |this, cx| {
            let Ok(Ok(Some(path))) = target.await else {
                return;
            };
            let result = cx
                .background_spawn(async move {
                    let photo = photo.map(|p| p.load()).transpose()?;
                    fs::write(path, photo.as_ref().map_or(bytes.as_slice(), |p| p.bytes()))
                })
                .await;
            if let Err(e) = result {
                let _ = this.update(cx, |a, cx| {
                    a.assistant.error = e.to_string();
                    cx.notify()
                });
            }
        })
        .detach()
    }
    fn bot_thumbnail(&mut self, id: String, w: &mut Window, cx: &mut Cx) {
        if !self.bot
            || self.assistant.feed.offline(&owner(&id))
            || self.assistant.files.thumbs.contains_key(&id)
        {
            return;
        }
        if self.assistant.files.thumbs.len() > 56 {
            self.assistant.files.thumbs.retain(|_, v| v.is_none())
        }
        self.assistant.files.thumbs.insert(id.clone(), None);
        let route = resource("bot/files", &id, "");
        let epoch = self.assistant.feed.epoch;
        let svg = cx.svg_renderer();
        self.job(
            w,
            cx,
            move |api| {
                let data = api.get(&route)?;
                let bytes = STANDARD.decode(data.s("data"))?;
                rich::tile(data.s("name"), data.s("mime"), bytes, (340, 260), svg)
            },
            move |a, r, _, cx| {
                if epoch == a.assistant.feed.epoch
                    && let Ok(p) = r
                {
                    a.assistant
                        .files
                        .thumbs
                        .insert(id, Some(rich::frame_view(p, cx)));
                    cx.notify()
                }
            },
        )
    }
    fn bot_preview(&self, file: &Value, width: f32, cx: &Cx) -> Div {
        let c = self.colors;
        let mut wrap = row()
            .relative()
            .justify_center()
            .h(px((width / 1.56).round()))
            .rounded(px(if width > 90. { 10. } else { 6. }))
            .flex_none()
            .bg(rgb(if c.dark { 0x293744 } else { 0xe8eaf0 }))
            .overflow_hidden();
        if file.s("mime").starts_with("image/") {
            let id = file.s("id").to_owned();
            let weak = cx.weak_entity();
            if let Some(loaded) = self.assistant.files.thumbs.get(&id) {
                if let Some(photo) = loaded {
                    return wrap.child(
                        img(photo.read(cx).clone())
                            .object_fit(ObjectFit::Cover)
                            .size_full(),
                    );
                }
            } else {
                wrap = wrap.child(
                    canvas(
                        |_, _, _| (),
                        move |b, _, w, cx| {
                            if w.content_mask().bounds.dilate(px(160.)).intersects(&b) {
                                w.defer(cx, move |w, cx| {
                                    let _ = weak.update(cx, |a, cx| a.bot_thumbnail(id, w, cx));
                                });
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
            }
            return wrap.child(icon("file-image", 23., c.info));
        }
        if !file.s("preview").is_empty() {
            let mut page = col()
                .absolute()
                .left(relative(0.13))
                .right(relative(0.13))
                .top(relative(0.09))
                .min_h_full()
                .gap(px(width * 0.023))
                .bg(rgb(0xfdfefe))
                .rounded_t(px(width * 0.02))
                .border_t(px(width * 0.024))
                .border_color(rgb(0x158a80))
                .shadow_sm()
                .p(px(width * 0.05));
            for (i, line) in file
                .s("preview")
                .lines()
                .filter(|s| !s.trim().is_empty())
                .take(9)
                .enumerate()
            {
                let heading = i == 0 || line.starts_with('#');
                let size = width
                    * if i == 0 {
                        0.064
                    } else if heading {
                        0.055
                    } else {
                        0.04
                    };
                let content = line
                    .trim_start_matches('#')
                    .trim_start()
                    .replacen("- ", "• ", 1);
                page = page.child(
                    label(
                        content,
                        size,
                        rgb(if heading { 0x193747 } else { 0x395667 }).into(),
                    )
                    .line_height(px(size * 1.5))
                    .when(heading, |v| v.font_weight(FontWeight(680.))),
                )
            }
            return wrap.child(page);
        }
        let ext = file
            .s("name")
            .rsplit('.')
            .next()
            .unwrap_or("")
            .chars()
            .take(5)
            .collect::<String>()
            .to_uppercase();
        wrap.child(
            col()
                .items_center()
                .gap(px(2.))
                .child(icon("file-text", 23., c.info))
                .child(strong(ext, 9., c.info)),
        )
    }
    pub(super) fn bot_file_card(&self, file: &Value, name: &str, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let id = file.s("id").to_owned();
        action(format!("file-{id}"), cx, move |a, w, cx| {
            a.inspect_bot(Detail::File(id.clone()), w, cx)
        })
        .w_full()
        .max_w(px(282.))
        .bg(c.card)
        .border_1()
        .border_color(c.seam.opacity(0.8))
        .rounded(px(13.))
        .p(px(8.))
        .gap(px(12.))
        .hover(move |s| s.border_color(c.accent))
        .child(self.bot_preview(file, 88., cx).w(px(88.)))
        .child(
            col()
                .flex_1()
                .gap(px(2.))
                .child(strong(file.s("name").to_owned(), 14., c.text).line_height(px(22.)))
                .child(
                    row()
                        .gap(px(8.))
                        .child(project(name, c))
                        .child(label(size(file.n("bytes")), 12., c.sub))
                        .when(file.n("version") > 1, |v| {
                            v.child(label(format!("v{}", file.n("version")), 12., c.sub))
                        }),
                ),
        )
        .child(icon("chevron-right", 14., c.sub))
    }
    pub(super) fn bot_tile_width(&self, small: bool, w: &Window) -> f32 {
        let inner = self.bot_panel_width(w) - 41.; // pane border and two 20px insets
        if small {
            (inner - 20.) / 3.
        } else {
            (inner - 16.) / 2.
        }
    }
    pub(super) fn bot_tile(&self, file: &Value, small: bool, w: &Window, cx: &Cx) -> Stateful<Div> {
        let width = self.bot_tile_width(small, w);
        let c = self.colors;
        let id = file.s("id").to_owned();
        let time = stamp(file.n("at"));
        let show = small || self.assistant.find.project.is_empty();
        action(format!("tile-{id}"), cx, move |a, w, cx| {
            a.inspect_bot(Detail::File(id.clone()), w, cx)
        })
        .flex_col()
        .items_stretch()
        .gap(px(8.))
        .rounded(px(10.))
        .hover(move |s| s.bg(c.selected))
        .when_else(small, |v| v.w(px(width)).flex_none(), |v| v.flex_1())
        .child(self.bot_preview(file, width, cx).w_full())
        .child(
            col()
                .gap(px(2.))
                .px(px(2.))
                .child(strong(file.s("name").to_owned(), 13., c.text).line_height(px(21.)))
                .child(
                    row()
                        .h(px(18.))
                        .gap(px(6.))
                        .when(show, |v| {
                            v.child(project(file.s("projectName"), c).flex_1())
                        })
                        .child(
                            label(
                                time.rsplit(' ').next().unwrap_or("").to_string(),
                                12.,
                                c.sub,
                            )
                            .max_w(relative(0.34)),
                        )
                        .when(file.n("version") > 1, |v| {
                            v.child(label(format!("v{}", file.n("version")), 12., c.sub))
                        }),
                ),
        )
    }
    pub(super) fn bot_files(&self, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let b = &self.assistant;
        let files = self.results("files");
        let mut body = col()
            .child(self.collection_title(Pane::Files, cx))
            .child(self.bot_search_box(w, cx))
            .child(
                row()
                    .mt(px(8.))
                    .mb(px(17.))
                    .gap(px(20.))
                    .child(self.bot_choice(
                        Filter::Project,
                        self.bot_projects("allProjects"),
                        &b.find.project,
                        cx,
                    ))
                    .child(self.bot_choice(
                        Filter::Type,
                        vec![
                            ("".into(), tr("botTypes")),
                            ("image/".into(), tr("botImages")),
                            ("application/pdf".into(), "PDF".into()),
                            ("text/".into(), tr("botText")),
                        ],
                        &b.find.kind,
                        cx,
                    )),
            );
        let mut offset = 0;
        while offset < files.len() {
            let day = |file: &Value| {
                stamp(file.n("at"))
                    .rsplit_once(' ')
                    .map(|(s, _)| s.to_owned())
                    .unwrap_or_default()
            };
            let name = day(&files[offset]);
            let count = files[offset..]
                .iter()
                .take_while(|f| day(f) == name)
                .count();
            body = body.child(strong(name, 15., c.text).line_height(px(25.)).mb(px(12.)));
            if offset == 0 {
                for pair in files[..count].chunks(2) {
                    body = body.child(
                        row()
                            .gap(px(16.))
                            .items_start()
                            .mb(px(12.))
                            .children(pair.iter().map(|file| self.bot_tile(file, false, w, cx)))
                            .when(pair.len() == 1, |v| v.child(spacer())),
                    )
                }
            } else {
                for f in &files[offset..offset + count] {
                    body = body.child(
                        self.bot_file_card(f, f.s("projectName"), cx)
                            .mb(px(8.))
                            .max_w_full(),
                    )
                }
            }
            offset += count;
        }
        body.child(self.collect_end("files", files.is_empty(), cx))
    }

    pub(super) fn bot_file_detail(&self, id: &str, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let file = self.data("bot-file");
        let files = &self.assistant.files;
        if file.s("id") != id {
            return row()
                .justify_center()
                .child(icon("loader-circle", 16., c.sub));
        }
        let name = file.s("name").to_string();
        let mut view = col()
            .w_full()
            .rounded(px(12.))
            .bg(c.card)
            .border_1()
            .border_color(c.seam.opacity(0.8))
            .overflow_hidden()
            .my(px(16.));
        if let Some(p) = files.photo.clone() {
            let title = name.clone();
            let original = p.clone();
            view = view.child(
                action("bot-image", cx, move |a, w, cx| {
                    a.zoom_image(p.clone(), title.clone(), w, cx)
                })
                .aria_label(name.clone())
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |a, e: &MouseDownEvent, _, cx| {
                        a.copy_image_menu(original.clone(), e, cx)
                    }),
                )
                .w_full()
                .child(
                    img(files.photo.as_ref().unwrap().read(cx).frame.clone())
                        .object_fit(ObjectFit::Contain)
                        .w_full()
                        .h(px(290.)),
                ),
            )
        } else if let Some(pdf) = files.pdf.clone() {
            let visible = self.panel.is_none();
            view = view.child(pdf.panel(visible, true).w_full().h(px(350.)));
        } else if file.s("mime").starts_with("text/") {
            let mut content = col()
                .p(px(16.))
                .text_size(px(14.))
                .line_height(px(24.08))
                .max_h(w.viewport_size().height * 0.48)
                .min_h(px(100.));
            if file.s("mime").starts_with("text/markdown") {
                let style = gpui_base::TextViewStyle::from_theme(&gpui_base::Theme::global(cx))
                    .with_paragraph_gap(rems(12. / 16.))
                    .with_heading(|level| {
                        let size = match level {
                            1 => 18.,
                            2 => 15.,
                            _ => 14.,
                        };
                        StyleRefinement::default()
                            .text_size(px(size))
                            .line_height(px(size * 1.45))
                            .pt(px(if level == 2 { 16. } else { 0. }))
                            .pb(px(12.))
                    });
                content = content.child(
                    gpui_base::TextView::markdown(format!("md-{id}"), files.text.clone())
                        .style(style)
                        .markdown_raw_html(false)
                        .selectable(true)
                        .scrollable(false)
                        .on_link_click(markup::open_web),
                );
            } else {
                content = content
                    .font_family(MONO)
                    .child(Label::new(files.text.clone()).selectable(true));
            }
            view = view.child(content.overflow_y_scrollbar().id(format!("delivery-{id}")))
        } else {
            view = view.child(self.bot_preview(file, 181., cx))
        }
        let quote = format!("{name} · v{}", file.n("version"));
        let key = id.to_string();
        let origin = key.clone();
        let source = self
            .assistant
            .feed
            .sources
            .get(&owner(id))
            .filter(|s| !s.name.is_empty() && self.assistant.feed.sources.len() > 1);
        let mut body = col()
            .child(strong(name, 17., c.text).line_height(px(24.65)).mb(px(6.)))
            .child(
                row()
                    .gap(px(8.))
                    .h(px(18.))
                    .child(project(file.s("projectName"), c).min_w_0())
                    .when_some(source, |v, s| {
                        v.child(label(s.name.clone(), 12., c.sub).max_w(relative(0.3)))
                    })
                    .child(label(stamp(file.n("at")), 12., c.sub))
                    .child(label(size(file.n("bytes")), 12., c.sub)),
            )
            .child(view)
            .child(
                row()
                    .gap(px(12.))
                    .mb(px(16.))
                    .child(
                        bot_button(
                            "quote-file",
                            "reply",
                            "botQuote",
                            true,
                            c,
                            cx,
                            move |a, w, cx| a.quote_bot(&quote, "", &key, w, cx),
                        )
                        .flex_1(),
                    )
                    .child(
                        bot_button(
                            "save-file",
                            "arrow-down-to-line",
                            "botDownload",
                            false,
                            c,
                            cx,
                            Self::save_bot_file,
                        )
                        .flex_1(),
                    ),
            )
            .child(bot_line(
                "origin",
                "arrow-up-right",
                "botOriginal",
                c,
                cx,
                move |a, w, cx| a.bot_locate(&origin, w, cx),
            ));
        if !file.s("schedule").is_empty() {
            let plan = file.s("schedule").to_owned();
            body = body.child(
                bot_line(
                    "from-plan",
                    "calendar-clock",
                    "botSchedules",
                    c,
                    cx,
                    move |a, w, cx| a.inspect_bot(Detail::Plan(plan.clone()), w, cx),
                )
                .child(spacer())
                .child(icon("chevron-right", 14., c.sub)),
            )
        }
        let versions = self.results("versions");
        if versions.len() > 1 {
            body = body.child(
                row()
                    .gap(px(8.))
                    .h(px(23.))
                    .mb(px(10.))
                    .child(icon("layers", 16., c.sub))
                    .child(strong(tr("botVersions"), 15., c.text)),
            );
            for file in versions {
                let key = file.s("id").to_owned();
                let current = key == id;
                body = body.child(
                    action(format!("version-{key}"), cx, move |a, w, cx| {
                        if !current {
                            a.inspect_bot(Detail::File(key.clone()), w, cx)
                        }
                    })
                    .h(px(39.))
                    .hover(move |s| s.bg(c.selected))
                    .rounded(px(8.))
                    .child(label(
                        format!("v{} · {}", file.n("version"), stamp(file.n("at"))),
                        13.,
                        c.text,
                    ))
                    .child(spacer())
                    .when(current, |v| v.child(icon("check", 15., c.accent))),
                )
            }
            body = body.child(self.collect_end("versions", false, cx))
        }
        body
    }
}
