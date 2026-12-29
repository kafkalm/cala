//! Files stay on disk until submission. Decode only a tile or a short excerpt
//! on a worker, and release it together with the visible draft.
use super::preview::{Preview, preview};
use super::*;
use gpui_component::scroll::ScrollableElement;

/// The form and the forward dialog both stage local files and may already
/// own uploads on the source host. Each surface owns its draft and focus.
pub(crate) struct ComposerFiles<'a> {
    pub selection: &'a attachment::Selection,
    pub uploaded: &'a [Value],
    pub scroll: &'a ScrollHandle,
    pub width: Pixels,
    pub history: bool,
    pub choose: fn(&mut Cala, &mut Window, &mut Cx),
    pub remove: fn(&mut Cala, usize, &FocusHandle, &mut Window, &mut Cx),
}

impl Cala {
    fn choose_attachments(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.busy || !self.form.files.can_add(self.form.uploads().len()) {
            return;
        }
        self.choose_paths(PathChoice::Files, w, cx, |a, paths, _, cx| {
            a.creation_files(paths, cx)
        })
    }

    fn remove_attachment(
        &mut self,
        index: usize,
        target: &FocusHandle,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if self.busy {
            return;
        }
        let form = &mut self.form;
        let uploaded = form.uploads().len();
        if index < uploaded {
            form.forward.as_mut().unwrap().draft.uploads.remove(index);
        } else {
            form.files.remove(index - uploaded);
        }
        // A file added back at the same path may have different contents.
        form.receipt = None;
        let count = form.files.paths().len() + form.uploads().len();
        if count > 0 {
            form.tray.scroll_to_item(index.min(count - 1));
        }
        self.error.clear();
        target.focus(w, cx);
        self.save_creation(cx);
        cx.notify();
    }

    pub(super) fn creation_attachments(
        &self,
        w: &mut Window,
        cx: &mut Cx,
    ) -> (Option<Div>, Div, bool) {
        let f = &self.form;
        self.composer_attachments(
            ComposerFiles {
                selection: &f.files,
                uploaded: f.uploads(),
                scroll: &f.tray,
                width: form_width(w) - f.body_gutter(cx) - px(2. * (1. + 24. + 1. + 16.)),
                history: f.kind == Kind::Topic
                    && f.target.is_empty()
                    && f.fork.is_empty()
                    && f.forward.is_none(),
                choose: Self::choose_attachments,
                remove: Self::remove_attachment,
            },
            w,
            cx,
        )
    }

    pub(crate) fn composer_attachments(
        &self,
        controls: ComposerFiles<'_>,
        w: &mut Window,
        cx: &mut Cx,
    ) -> (Option<Div>, Div, bool) {
        let ComposerFiles {
            selection,
            uploaded,
            scroll,
            width,
            history,
            choose,
            remove,
        } = controls;
        let c = self.colors;
        let available = !self.busy && selection.can_add(uploaded.len());
        // Returning to the source host can bring its attachments back alongside
        // a full local selection. Keep every removal button reachable.
        const ADD: usize = 2 * attachment::MAX_FILES;
        let handles = w.use_keyed_state("attachment-controls", cx, |_, cx| {
            std::array::from_fn::<_, { ADD + 1 }, _>(|_| cx.focus_handle().tab_stop(true))
        });
        let add = action("attach", cx, choose)
            .tool_label(tr("addAttachment"))
            .size(px(32.))
            .flex_none()
            .justify_center()
            .rounded(px(8.))
            .child(icon("paperclip", 16., c.sub))
            .when(available, |v| {
                v.track_focus(&handles.read(cx)[ADD])
                    .hover(move |s| s.bg(c.selected))
                    .focus_visible(move |s| s.border_2().border_color(c.focus()))
            })
            .when(!available, |v| {
                v.tab_stop(false).opacity(0.45).cursor_default()
            });
        let tools = row()
            .flex_none()
            .child(add)
            .when(history, |v| v.child(self.project_history_button(cx)));
        let focused = handles.read(cx).iter().any(|h| h.is_focused(w));
        let combined;
        let files = if uploaded.is_empty() {
            selection.paths()
        } else {
            combined = uploaded
                .iter()
                .map(|file| PathBuf::from(file.s("name")))
                .chain(selection.paths().iter().cloned())
                .collect::<Vec<_>>();
            combined.as_slice()
        };
        if files.is_empty() {
            return (None, tools, focused);
        }
        // The web layout fits at least two tiles on narrow windows. A
        // classic scrollbar consumes its own row only if the tray overflows.
        let tile_width = ((width - px(8.)) / 2.).clamp(px(0.), px(112.));
        let overflow = (tile_width + px(8.)) * files.len() as f32 - px(8.) > width;
        // As in useAttachmentTray, adding a file reveals it. Resizing keeps
        // the user's horizontal scroll position, clamped to the new range.
        let mut tray = row()
            .id("staged-files")
            .track_scroll(scroll)
            .gap(px(8.))
            .h(px(114.))
            .pb(px(2.))
            .flex_none()
            .overflow_x_scroll()
            .restrict_scroll_to_axis();
        for (i, file) in files.iter().enumerate() {
            let name = file
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let ext = file
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            // Core attachment names are labels, never local paths to read.
            let local = i >= uploaded.len();
            let missing = local && selection.missing().contains(file);
            let page = matches!(ext.as_str(), "html" | "htm");
            let mut tile = col()
                .id(("draft-file", i))
                .group("draft-file")
                .w(tile_width)
                .h(px(112.))
                .flex_none()
                .relative()
                .border_1()
                .border_color(c.seam)
                .rounded(px(11.))
                .bg(c.card)
                .overflow_hidden();
            let image = if local && !missing && (document::picture(&name) || ext == "svg") {
                self.file_thumbnail(file, 224, w, cx)
            } else {
                None
            };
            if let Some(image) = image {
                tile = tile.child(img(image).size_full().object_fit(ObjectFit::Cover))
            } else {
                let preview = if local
                    && !missing
                    && (page
                        || matches!(
                            ext.as_str(),
                            "md" | "markdown"
                                | "txt"
                                | "json"
                                | "csv"
                                | "yaml"
                                | "yml"
                                | "toml"
                                | "log"
                                | "py"
                                | "ts"
                                | "tsx"
                                | "js"
                                | "jsx"
                                | "rs"
                                | "go"
                                | "sh"
                                | "css"
                                | "xml"
                        )) {
                    preview(file, page, w, cx)
                } else {
                    Preview::default()
                };
                let symbol = if page { "globe" } else { "file-text" };
                tile = tile
                    .child(
                        col()
                            .flex_1()
                            .overflow_hidden()
                            .bg(c.selected)
                            .when(preview.image.is_none(), |v| v.p(px(8.)))
                            .when(page, |v| v.bg(c.card))
                            .when_some(preview.image.clone(), |v, frame| {
                                v.child(img(frame).size_full())
                            })
                            .when(preview.image.is_none() && !preview.text.is_empty(), |v| {
                                v.font_family(MONO)
                                    .text_size(px(9.))
                                    .text_color(c.sub)
                                    .line_height(px(12.6))
                                    .child(preview.text.clone())
                            })
                            .when(preview.image.is_none() && preview.text.is_empty(), |v| {
                                v.justify_center()
                                    .items_center()
                                    .child(icon(symbol, 23., c.sub))
                            }),
                    )
                    .child(
                        col()
                            .flex_none()
                            .px(px(8.))
                            .py(px(6.))
                            .gap(px(2.))
                            .child(
                                row()
                                    .h(px(16.))
                                    .gap(px(4.))
                                    .child(icon(symbol, 14., c.text))
                                    .child(attachment::name(&name, files, c.text)),
                            )
                            .when(missing, |v| {
                                v.child(label(tr("selectAgainLabel"), 11., c.attention))
                            }),
                    );
            }
            let title = name.clone();
            tile = tile.tooltip(move |w, cx| {
                gpui_component::tooltip::Tooltip::new(title.clone()).build(w, cx)
            });
            if !self.busy {
                let next = if files.len() == 1 {
                    ADD
                } else {
                    i.min(files.len() - 2)
                };
                let target = handles.read(cx)[next].clone();
                let remove = action(("remove-file", i), cx, move |a, w, cx| {
                    remove(a, i, &target, w, cx)
                })
                .tool_label(tr("removePrefix") + &name)
                .track_focus(&handles.read(cx)[i])
                .absolute()
                .right(px(2.))
                .top(px(2.))
                .size(px(24.))
                .rounded_full()
                .justify_center()
                .bg(Hsla::from(rgb(0x191e27)).opacity(0.75))
                .opacity(0.)
                .group_hover("draft-file", |s| s.opacity(1.))
                .focus(move |s| s.opacity(1.))
                .focus_visible(move |s| s.border_2().border_color(c.focus()))
                .child(icon("x", 13., white()));
                tile = tile.child(remove);
            }
            tray = tray.child(tile);
        }
        let strip = col()
            .relative()
            .mx(px(8.))
            .mt(px(8.))
            .mb(px(4.))
            .flex_none()
            .child(tray)
            .when(overflow, |s| {
                s.pb(px(scrollbar_gutter(cx))).horizontal_scrollbar(scroll)
            });
        let strip = if files.len() > attachment::MAX_FILES {
            col()
                .flex_none()
                .gap(px(4.))
                .child(strip)
                .child(label(tr("upTo8Attachments8MiBEach"), 12., c.attention).mx(px(8.)))
        } else {
            strip
        };
        (Some(strip), tools, focused)
    }
}
