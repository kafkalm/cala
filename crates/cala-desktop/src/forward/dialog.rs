use super::*;
use gpui_component::Sizable;

impl Cala {
    fn edit_quote(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.busy {
            return;
        }
        let Some(d) = self.popup.forward.as_mut() else {
            return;
        };
        self.completions.clear();
        d.editing = !d.editing;
        if d.editing {
            d.quote.update(cx, |s, cx| s.focus(w, cx))
        } else {
            d.search.update(cx, |s, cx| s.focus(w, cx))
        }
    }

    fn forward_quote(&self, d: &Dialog, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let title = first(d.reference.s("source_title"), &tr("chatSession")).to_owned();
        let edit = tr(if d.editing {
            "doneEditing"
        } else {
            "trimQuote"
        });
        let header = row()
            .h(px(22.))
            .gap(px(5.))
            .child(icon("forward", 13., c.sub))
            .child(
                label(tr("quotedFrom").replace("{title}", &title), 11., c.sub)
                    .flex_1()
                    .font_weight(FontWeight::MEDIUM),
            )
            .child(
                action("edit-quote", cx, Self::edit_quote)
                    .aria_label(edit.clone())
                    .h(px(22.))
                    .px(px(7.))
                    .gap(px(4.))
                    .rounded(px(6.))
                    .flex_none()
                    .hover(move |s| s.bg(c.selected))
                    .when(!d.editing, |v| v.child(icon("pencil", 12., c.accent)))
                    .child(label(edit, 12., c.accent).font_weight(FontWeight::MEDIUM)),
            );
        let mut card = col()
            .flex_none()
            .relative()
            .gap(px(4.))
            .rounded(px(10.))
            .border_1()
            .border_color(c.seam)
            .bg(c.card.blend(c.selected.opacity(0.55)))
            .py(px(10.))
            .pl(px(13.))
            .pr(px(12.))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(9.))
                    .bottom(px(9.))
                    .rounded_r(px(3.))
                    .w(px(3.))
                    .bg(c.info),
            )
            .child(header);
        if d.editing {
            let focused = d.quote.focus_handle(cx).is_focused(w);
            card = card.child(
                col()
                    .id("forward-editor")
                    .mb(px(6.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(if focused { c.focus() } else { c.seam })
                    .bg(c.card)
                    .px(px(5.))
                    .py(px(5.))
                    .textarea(&d.quote, |v| {
                        v.xsmall()
                            .aria_label(tr("quotedReferences"))
                            .appearance(false)
                            .bordered(false)
                            .disabled(self.busy)
                            .text_size(px(12.))
                            .line_height(px(17.4))
                            .min_h(px(74.))
                            .max_h(px(160.))
                    }),
            );
        } else {
            let text = d
                .quote
                .read(cx)
                .value()
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            card = card.child(
                div()
                    .text_size(px(12.))
                    .line_height(px(17.4))
                    .text_color(c.sub)
                    .line_clamp(2)
                    .overflow_hidden()
                    .child(text),
            );
        }
        card
    }
    fn forward_search(&self, d: &Dialog, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let focus = d.search.focus_handle(cx).is_focused(w);
        let empty = d.search.read(cx).value().is_empty();
        let project = if d.project.is_empty() {
            tr("allProjects")
        } else {
            self.project_label(self.board.project(&d.project))
        };
        let input = row()
            .flex_1()
            .min_w_0()
            .h(px(36.))
            .pl(px(11.))
            .pr(px(8.))
            .gap(px(8.))
            .rounded(px(10.))
            .bg(c.card)
            .border_1()
            .border_color(c.seam)
            .when(focus, |v| {
                v.border_color(c.focus()).shadow(c.focus_ring(3., 0.12))
            })
            .child(icon("search", 15., c.sub))
            .child(
                Input::new(&d.search)
                    .readonly(self.busy)
                    .aria_label(tr("searchSessionsOrTopics"))
                    .p_0()
                    .appearance(false)
                    .bordered(false)
                    .text_size(px(13.))
                    .flex_1(),
            )
            .when(!empty, |v| {
                v.child(
                    tool_sized("clear-forward-search", "x", 14., c, cx, |a, w, cx| {
                        if !a.busy
                            && let Some(d) = &a.popup.forward
                        {
                            d.search.update(cx, |s, cx| {
                                s.set_value("", w, cx);
                                s.focus(w, cx)
                            });
                        }
                    })
                    .tool_label(tr("clear"))
                    .size(px(24.)),
                )
            });
        let picker = trigger("forward-project", cx, Self::open_scope)
            .aria_label(tr("project"))
            .max_w(relative(0.46))
            .min_w(px(101.))
            .justify_between()
            .h(px(36.))
            .gap(px(6.))
            .px(px(10.))
            .rounded(px(10.))
            .bg(c.card)
            .border_1()
            .border_color(c.seam)
            .hover(move |s| s.bg(c.selected))
            .child(label(project, 13., c.text))
            .child(icon("chevron-down", 16., c.sub));
        row().flex_none().gap(px(8.)).child(input).child(picker)
    }

    fn add_forward_files(&mut self, files: Vec<PathBuf>, cx: &mut Cx) {
        if self.busy || self.panel != Some(Panel::Forward) {
            return;
        }
        let Some(d) = &mut self.popup.forward else {
            return;
        };
        let files = files.into_iter().filter(|p| p.is_file()).collect();
        let uploaded = d.target_uploads().len();
        if d.files.try_add(files, None, uploaded) {
            self.outbox.forward_key = None;
            self.error.clear();
            if let Some(last) = (d.files.paths().len() + uploaded).checked_sub(1) {
                d.tray.scroll_to_item(last)
            }
        } else {
            self.error = tr("upTo8Attachments8MiBEach")
        }
        cx.notify()
    }
    fn pick_forward_files(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(d) = &self.popup.forward else { return };
        if self.busy || !d.files.can_add(d.target_uploads().len()) {
            return;
        }
        let field = d.note.entity_id();
        self.choose_paths(PathChoice::Files, w, cx, move |a, files, _, cx| {
            if !files.is_empty()
                && a.popup
                    .forward
                    .as_ref()
                    .is_some_and(|d| d.note.entity_id() == field)
            {
                a.add_forward_files(files, cx)
            }
        })
    }
    fn remove_forward_file(
        &mut self,
        index: usize,
        focus: &FocusHandle,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(d) = &mut self.popup.forward else {
            return;
        };
        if self.busy {
            return;
        }
        let uploaded = d.target_uploads().len();
        if index < uploaded {
            d.uploads.remove(index);
        } else {
            d.files.remove(index - uploaded);
        }
        self.outbox.forward_key = None;
        self.error.clear();
        focus.focus(w, cx);
        cx.notify()
    }

    fn forward_note(&self, d: &Dialog, w: &mut Window, cx: &mut Cx) -> Stateful<Div> {
        let c = self.colors;
        let width =
            (w.viewport_size().width - px(32.)).min(px(544.)) - px(2. * (1. + 20. + 1. + 16.));
        let (tray, tools, focus) = self.composer_attachments(
            forms::ComposerFiles {
                selection: &d.files,
                uploaded: d.target_uploads(),
                scroll: &d.tray,
                width,
                history: false,
                choose: Self::pick_forward_files,
                remove: Self::remove_forward_file,
            },
            w,
            cx,
        );
        let view = cx.weak_entity();
        col()
            .id("forward-compose")
            .relative()
            .flex_none()
            .px(px(8.))
            .pb(px(12.))
            .gap(px(14.))
            .border_1()
            .border_color(c.seam)
            .bg(c.card)
            .rounded(px(14.))
            .when(focus || d.note.focus_handle(cx).is_focused(w), |v| {
                v.border_color(c.focus()).shadow(c.focus_ring(2., 0.16))
            })
            .children(tray)
            .textarea(&d.note, |area| {
                area.small()
                    .aria_label(tr("forwardNotePlaceholder"))
                    .disabled(self.busy)
                    .appearance(false)
                    .bordered(false)
                    .text_size(px(13.))
                    .line_height(px(18.85))
                    .min_h(px(44.))
                    .max_h(px(120.))
                    .items_start()
                    .on_paste(move |item, _, cx| {
                        view.update(cx, |a, cx| match completion::paste_files(item) {
                            Ok(files) if !files.is_empty() => {
                                a.add_forward_files(files, cx);
                                true
                            }
                            Err(e) => {
                                a.error = e.to_string();
                                cx.notify();
                                true
                            }
                            _ => false,
                        })
                        .unwrap_or(false)
                    })
            })
            .child(tools)
            .child(drop_surface(14., c, cx, |a, files, _, cx| {
                a.add_forward_files(files, cx)
            }))
            .when(self.has_completion(), |v| {
                v.child(
                    deferred(
                        div()
                            .absolute()
                            .bottom_full()
                            .left_0()
                            .mb(px(4.))
                            .child(self.completion_menu(cx)),
                    )
                    .with_priority(2),
                )
            })
    }

    fn forward_buttons(&self, d: &Dialog, cx: &Cx) -> Div {
        let c = self.colors;
        let target = d.targets.selected();
        let draft = target.is_some() && !self.busy && d.ready(cx);
        let send = draft && !target.is_some_and(|s| s.offline);
        let text = tr(if self.busy {
            "sending"
        } else {
            match target.map(|t| self.forward_action(&t.id)) {
                Some(delivery::Delivery::Queue) => "addToQueue",
                Some(delivery::Delivery::Steer) => "steerNow",
                _ => "sendNow",
            }
        });
        row()
            .flex_none()
            .justify_end()
            .gap(px(8.))
            .child(
                action("forward-draft", cx, |a, w, cx| {
                    a.submit_forward(true, w, cx)
                })
                .aria_label(tr("saveToDraft"))
                .h(px(34.))
                .px(px(13.))
                .rounded(px(9.))
                .border_1()
                .border_color(c.seam)
                .bg(c.card)
                .when(draft, |v| v.hover(move |s| s.bg(c.selected)))
                .when(!draft, |v| v.tab_stop(false).cursor_default().opacity(0.45))
                .child(label(tr("saveToDraft"), 12., c.text).font_weight(FontWeight::MEDIUM)),
            )
            .child(
                action("forward-send", cx, |a, w, cx| {
                    a.submit_forward(false, w, cx)
                })
                .aria_label(text.clone())
                .h(px(34.))
                .px(px(14.))
                .min_w(px(109.))
                .justify_center()
                .gap(px(6.))
                .rounded(px(9.))
                .bg(c.accent)
                .when(send, |v| v.hover(move |s| s.bg(c.info)))
                .when(!send, |v| v.tab_stop(false).cursor_default().opacity(0.45))
                .when(self.busy, |v| v.child(icon("loader-circle", 14., c.ink)))
                .child(strong(text, 12., c.ink))
                .child(
                    row()
                        .ml(px(4.))
                        .gap(px(2.))
                        .opacity(0.85)
                        .when(cfg!(target_os = "macos"), |v| {
                            v.child(icon("command", 11., c.ink))
                        })
                        .when(!cfg!(target_os = "macos"), |v| {
                            v.child(label("Ctrl", 11., c.ink))
                        })
                        .child(icon("corner-down-left", 14., c.ink)),
                ),
            )
    }

    pub(crate) fn forward_dialog(&self, w: &mut Window, cx: &mut Cx) -> Option<Stateful<Div>> {
        let d = self.popup.forward.as_ref()?;
        let c = self.colors;
        let heading = row()
            .flex_none()
            .pt(px(16.))
            .pb(px(12.))
            .px(px(20.))
            .child(strong(tr("forwardToSession"), 17., c.text).flex_1())
            .child(
                tool_sized("close-forward", "x", 18., c, cx, Self::back)
                    .size(px(30.))
                    .tool_label(tr("dismissProject")),
            );
        let create = action("new-from-forward", cx, Self::create_from_forward)
            .aria_label(tr("newSessionOrTopic"))
            .flex_none()
            .h(px(36.5))
            .gap(px(8.))
            .px(px(10.))
            .border_t_1()
            .border_color(c.seam)
            .when(!self.busy && d.ready(cx), |v| {
                v.hover(move |s| s.bg(c.selected).rounded(px(8.)))
            })
            .when(self.busy || !d.ready(cx), |v| {
                v.tab_stop(false).opacity(0.45).cursor_default()
            })
            .child(icon("plus", 15., c.accent))
            .child(label(tr("newSessionOrTopic"), 13., c.accent).font_weight(FontWeight::MEDIUM));
        let body = col()
            .gap(px(10.))
            .px(px(20.))
            .pb(px(10.))
            .child(self.forward_quote(d, w, cx))
            .child(self.forward_search(d, w, cx))
            .child(self.forward_list(d, cx))
            .child(create);
        let footer = col()
            .px(px(20.))
            .pt(px(12.))
            .pb(px(16.))
            .gap(px(10.))
            .flex_none()
            .border_t_1()
            .border_color(c.seam)
            .bg(c.card.blend(c.surface.opacity(0.65)))
            .rounded_b(px(17.))
            .child(self.forward_note(d, w, cx))
            .when(
                d.targets.selected().is_some_and(|item| item.offline) && self.error.is_empty(),
                |v| v.child(label(tr("targetOfflineDraftOnly"), 12., c.sub)),
            )
            .when(!self.error.is_empty(), |v| {
                v.child(
                    label(self.error.clone(), 12., c.attention)
                        .id("forward-error")
                        .role(gpui::Role::Alert)
                        .whitespace_normal()
                        .line_clamp(3),
                )
            })
            .child(self.forward_buttons(d, cx));
        Some(
            dialog("forward-dialog", 544., c)
                .max_h((w.viewport_size().height - px(40.)).min(px(760.)))
                .bg(c.surface)
                .child(heading)
                .child(body)
                .child(footer),
        )
    }
}
