//! Both inputs show the same removable, expandable reference summaries.
use super::*;
use session::Chat;

impl Chat {
    pub(crate) fn composer_empty(&self, cx: &App) -> bool {
        self.references.is_empty()
            && self.attachment_count() == 0
            && self.input.read(cx).value().trim().is_empty()
    }
}

fn snippet(text: &str) -> String {
    let mut chars = text
        .split_whitespace()
        .enumerate()
        .flat_map(|(i, word)| (i > 0).then_some(' ').into_iter().chain(word.chars()));
    let mut summary: String = chars.by_ref().take(90).collect();
    if chars.next().is_some() {
        summary.push('…')
    }
    summary
}

impl Cala {
    pub(crate) fn composer_references(&self, ch: &Chat, cx: &Cx) -> Option<Div> {
        if ch.references.is_empty() {
            return None;
        }
        let id = ch.id.clone();
        Some(self.reference_chips(
            &ch.references,
            ch.input.entity_id(),
            false,
            move |a, i, w, cx| {
                a.input_focus(&id, w, cx);
                let Some(chat) = a.chat.as_mut().filter(|s| s.id == id) else {
                    return;
                };
                chat.references.remove(i);
                chat.input.update(cx, |s, cx| s.focus(w, cx));
                a.save_draft(cx);
                a.chat_layer.update(cx, |_, cx| cx.notify());
            },
            cx,
        ))
    }
    pub(crate) fn reference_chips(
        &self,
        refs: &[Value],
        field: EntityId,
        disabled: bool,
        remove: impl Fn(&mut Self, usize, &mut Window, &mut Cx) + Clone + 'static,
        cx: &Cx,
    ) -> Div {
        let c = self.colors;
        let mut list = col()
            .id(("draft-references", field))
            .aria_label(tr("quotedReferences"))
            .max_h(px(220.))
            .overflow_y_scroll()
            .gap(px(6.));
        for (index, reference) in refs.iter().enumerate() {
            let key = (field, index);
            let open = self.popup.expanded_reference == Some(key);
            let from = first(
                reference.s("source_title"),
                reference.s("source_topic_title"),
            );
            let title = first(from, &tr("chatSession")).to_owned();
            let expand = action(("draft-quote", index), cx, move |a, _, cx| {
                a.popup.expanded_reference = (!open).then_some(key);
                a.chat_layer.update(cx, |_, cx| cx.notify());
            })
            .aria_label(title.clone())
            .aria_expanded(open)
            .flex_1()
            .min_w_0()
            .gap(px(6.))
            .py(px(3.))
            .px(px(2.))
            .child(icon("forward", 13., c.accent))
            .child(
                label(title.clone(), 12., c.accent)
                    .font_weight(FontWeight::MEDIUM)
                    .max_w(relative(0.42))
                    .flex_none(),
            )
            .child(label("·", 12., c.muted))
            .child(label(snippet(reference.s("text")), 12., c.sub).flex_1());
            let remove = remove.clone();
            let delete = tool_sized(("remove-quote", index), "x", 13., c, cx, move |a, w, cx| {
                if disabled {
                    return;
                }
                a.popup.expanded_reference = None;
                remove(a, index, w, cx);
            })
            .tool_label(tr("removePrefix") + &title)
            .size(px(24.))
            .when(disabled, |v| v.tab_stop(false).opacity(0.45));
            let chip = col()
                .flex_none()
                .border_1()
                .border_color(c.tinted_seam(c.accent, 0.22))
                .rounded(px(9.))
                .bg(c.card.blend(c.accent.opacity(0.05)))
                .overflow_hidden()
                .child(
                    row()
                        .h(px(30.))
                        .pl(px(8.))
                        .pr(px(4.))
                        .gap(px(4.))
                        .child(expand)
                        .child(delete),
                )
                .when(open, |v| {
                    v.child(
                        div()
                            .id(("draft-full", index))
                            .border_t_1()
                            .border_color(c.seam)
                            .max_h(px(180.))
                            .overflow_y_scroll()
                            .px(px(10.))
                            .py(px(8.))
                            .text_size(px(12.))
                            .text_color(c.sub)
                            .line_height(px(17.4))
                            .child(
                                gpui_component::label::Label::new(reference.s("text").to_owned())
                                    .selectable(true)
                                    .line_height(px(17.4)),
                            ),
                    )
                });
            list = list.child(chip);
        }
        col().flex_none().child(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn summary_does_not_split_unicode_and_keeps_newlines_in_the_payload() {
        assert_eq!(snippet("  甲  乙\n 丙  "), "甲 乙 丙");
        assert_eq!(snippet(&"语".repeat(90)), "语".repeat(90));
        assert_eq!(snippet(&"语".repeat(91)), "语".repeat(90) + "…");
    }
}
