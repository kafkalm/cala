//! A composer can contain local paths and uploads recalled from the queue.
//! Both layouts include both sources and route edits to the owning session.
use super::*;
use std::path::PathBuf;

pub(crate) enum FileLayout {
    Standard,
    Compact,
}

enum Source {
    Local(usize),
    Uploaded(usize),
}

impl Chat {
    pub(crate) fn attachment_count(&self) -> usize {
        self.files.paths().len() + self.uploads.len()
    }
}

impl Cala {
    pub(crate) fn pick_chat_files(
        &mut self,
        id: String,
        replace: Option<usize>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        self.input_focus(&id, w, cx);
        self.choose_paths(PathChoice::Files, w, cx, move |a, paths, _, cx| {
            if !paths.is_empty()
                && a.chat.as_ref().is_some_and(|ch| {
                    ch.id == id && replace.is_none_or(|i| i < ch.files.paths().len())
                })
            {
                a.insert_files(paths, replace, cx)
            }
        })
    }

    pub(crate) fn stage_files(&mut self, paths: Vec<PathBuf>, cx: &mut Cx) {
        self.insert_files(paths, None, cx)
    }

    fn insert_files(&mut self, paths: Vec<PathBuf>, replace: Option<usize>, cx: &mut Cx) {
        let Some(ch) = self.chat.as_mut() else { return };
        self.outbox.failed.remove(&ch.id);
        if ch.files.try_add(paths, replace, ch.uploads.len()) {
            self.save_draft(cx);
        } else {
            self.outbox
                .failed
                .insert(ch.id.clone(), tr("upTo8Attachments8MiBEach"));
        }
        cx.notify()
    }

    fn remove_chat_file(&mut self, id: &str, source: Source, w: &mut Window, cx: &mut Cx) {
        self.input_focus(id, w, cx);
        let Some(ch) = self.chat.as_mut().filter(|ch| ch.id == id) else {
            return;
        };
        match source {
            Source::Local(i) => ch.files.remove(i),
            Source::Uploaded(i) => {
                ch.uploads.remove(i);
            }
        }
        ch.input.update(cx, |input, cx| input.focus(w, cx));
        self.outbox.failed.remove(id);
        self.save_draft(cx);
        cx.notify()
    }

    pub(crate) fn composer_files(
        &self,
        ch: &Chat,
        layout: FileLayout,
        w: &mut Window,
        cx: &mut Cx,
    ) -> impl Iterator<Item = Div> + use<> {
        let c = self.colors;
        let local = (!ch.files.paths().is_empty()).then(|| match layout {
            FileLayout::Standard => self.file_tray(ch, w, cx),
            FileLayout::Compact => self.compact_files(ch, w, cx),
        });
        let recalled = (!ch.uploads.is_empty()).then(|| {
            row()
                .gap(px(6.))
                .flex_wrap()
                .children(ch.uploads.iter().enumerate().map(|(i, file)| {
                    let id = ch.id.clone();
                    let name = file.s("name");
                    action(("upload", i), cx, move |a, w, cx| {
                        a.remove_chat_file(&id, Source::Uploaded(i), w, cx)
                    })
                    .tool_label(tr("removePrefix") + name)
                    .max_w(px(160.))
                    .gap(px(4.))
                    .child(chip(name.to_owned(), c.info))
                    .child(icon("x", 12., c.sub))
                }))
        });
        local.into_iter().chain(recalled)
    }

    fn file_tray(&self, chat: &Chat, w: &mut Window, cx: &mut Cx) -> Div {
        let c = self.colors;
        let mut tray = row().flex_wrap().gap(px(6.)).flex_none();
        for (i, f) in chat.files.paths().iter().enumerate() {
            let id = chat.id.clone();
            let name = f
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let mut part = row()
                .id(("file", i))
                .max_w(px(212.))
                .h(px(34.))
                .gap(px(6.))
                .border_1()
                .border_color(c.seam)
                .rounded(px(7.))
                .pl(px(8.))
                .pr(px(6.));
            let missing = chat.files.missing().contains(f);
            if !missing && document::picture(&name) {
                part = part.child(self.thumbnail(f, w, cx))
            } else {
                part = part.child(icon("file-text", 14., c.sub))
            }
            part = part.child(attachment::name(&name, chat.files.paths(), c.text));
            if missing {
                let key = chat.id.clone();
                part = part.child(
                    action("choose-again", cx, move |a, w, cx| {
                        a.pick_chat_files(key.clone(), Some(i), w, cx)
                    })
                    .role(gpui::Role::Button)
                    .aria_label(tr("selectAgainLabel"))
                    .child(label(tr("selectAgain"), ty::META, c.attention).flex_none()),
                )
            }
            tray = tray.child(
                part.child(
                    tool("remove", "x", c, cx, move |a, w, cx| {
                        a.remove_chat_file(&id, Source::Local(i), w, cx)
                    })
                    .tool_label(tr("removePrefix") + &name)
                    .size(px(24.)),
                ),
            )
        }
        tray
    }

    fn compact_files(&self, ch: &Chat, w: &mut Window, cx: &mut Cx) -> Div {
        let c = self.colors;
        let mut files = row().flex_wrap().gap(px(6.));
        for (index, f) in ch.files.paths().iter().enumerate() {
            let id = ch.id.clone();
            let mut tile = action(("attachment", index), cx, move |a, w, cx| {
                a.remove_chat_file(&id, Source::Local(index), w, cx)
            })
            .gap(px(4.))
            .px(px(6.))
            .py(px(3.))
            .border_1()
            .border_color(c.line)
            .rounded(px(6.));
            if !ch.files.missing().contains(f) && document::picture(&f.to_string_lossy()) {
                tile = tile.child(self.thumbnail(f, w, cx))
            }
            let name = f.file_name().unwrap_or_default().to_string_lossy();
            files = files.child(
                tile.tool_label(tr("removePrefix") + &name)
                    .child(
                        attachment::name(
                            &name,
                            ch.files.paths(),
                            if ch.files.missing().contains(f) {
                                c.red
                            } else {
                                c.sub
                            },
                        )
                        .max_w(px(146.)),
                    )
                    .child(icon("x", 13., c.sub)),
            )
        }
        files
    }
}

fn references(draft: &str, at: usize, entries: &[(String, bool)]) -> String {
    let mut text = String::new();
    if draft[..at].ends_with(|c: char| !c.is_whitespace()) {
        text.push(' ')
    }
    for (i, (path, dir)) in entries.iter().enumerate() {
        if i > 0 {
            text.push(' ')
        }
        let mut target = path.clone();
        if *dir {
            target.push('/')
        }
        text.push('@');
        if target
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '"' | '\\'))
        {
            text.push_str(&json!(target).to_string())
        } else {
            text.push_str(&target)
        }
    }
    if !draft[at..].starts_with(char::is_whitespace) {
        text.push(' ')
    }
    text
}

impl Cala {
    pub(crate) fn drop_file_references(
        &mut self,
        drag: &crate::explorer::FileDrag,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(chat) = self.chat.as_mut().filter(|ch| ch.id == drag.task) else {
            return;
        };
        if self.board.task(&chat.id).s("status") == "queued" {
            return;
        }
        chat.input.update(cx, |field, cx| {
            let at = field.selected_range().end;
            let text = references(&field.value(), at, &drag.entries);
            field.set_selected_range(at..at, cx);
            field.insert(text, w, cx);
            field.focus(w, cx)
        });
        self.completions.clear();
        chat.dismissed = true;
        self.schedule_draft_save(w, cx);
        cx.stop_propagation();
        cx.notify()
    }
}

#[cfg(test)]
mod tests {
    use super::references;
    #[test]
    fn complete_references_keep_surrounding_text() {
        let entries = [("index.ts".into(), false), ("my docs".into(), true)];
        assert_eq!(
            references("check now", 5, &entries),
            r#" @index.ts @"my docs/""#
        );
        assert_eq!(references("", 0, &entries), "@index.ts @\"my docs/\" ");
        assert_eq!(
            references("看下代码", 6, &[("a\"b\\c".into(), false)]),
            " @\"a\\\"b\\\\c\" "
        );
    }
}
