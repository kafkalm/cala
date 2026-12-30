//! Shared single-line fields and form chrome. Each form owns validation,
//! exchange with Core and the decision to clear an error on edit.
use super::*;

pub(crate) fn entry(
    value: &str,
    placeholder: &str,
    secret: bool,
    w: &mut Window,
    cx: &mut Cx,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(w, cx)
            .masked(secret)
            .placeholder(placeholder.to_owned())
            .default_value(value.to_owned())
    })
}

/// A confirmation keystroke during IME composition belongs to the input
/// method. Leave validation and page-specific pickers to the caller.
pub(crate) fn bind(
    field: &Entity<InputState>,
    w: &mut Window,
    cx: &mut Cx,
    changed: impl Fn(&mut Cala, &Entity<InputState>, &mut Window, &mut Cx) + 'static,
    submit: impl Fn(&mut Cala, &Entity<InputState>, &mut Window, &mut Cx) + 'static,
) {
    cx.subscribe_in(field, w, move |a, input, event, w, cx| match event {
        InputEvent::PressEnter { .. } if !a.busy && !input.read(cx).is_composing() => {
            submit(a, input, w, cx)
        }
        InputEvent::Change => {
            changed(a, input, w, cx);
            cx.notify()
        }
        _ => (),
    })
    .detach();
}

pub(crate) fn fields(id: &'static str, w: &Window) -> Stateful<Div> {
    col()
        .id(id)
        .overflow_y_scroll()
        .max_h((w.viewport_size().height - px(155.)).max(px(90.)))
        .p(px(20.))
        .gap(px(16.))
}
pub(crate) fn field(key: &str, optional: bool, c: Colors) -> Div {
    row().flex_none().h(px(38.)).gap(px(8.)).child(
        row()
            .w(px(104.))
            .flex_none()
            .gap(px(6.))
            .child(label(tr(key), ty::FIELD_LABEL, c.text))
            .when(optional, |v| {
                v.child(label(tr("optional"), ty::NOTE, c.sub))
            }),
    )
}
pub(crate) fn input(
    field: &Entity<InputState>,
    readonly: bool,
    c: Colors,
    w: &Window,
    cx: &Cx,
) -> Div {
    let focused = field.focus_handle(cx).is_focused(w);
    row()
        .flex_1()
        .min_w_0()
        .h(px(38.))
        .border_1()
        .rounded(px(9.))
        .px(px(12.))
        .bg(c.card)
        .border_color(if focused { c.focus() } else { c.seam })
        .when(focused, |v| v.shadow(c.focus_ring(3., 0.12)))
        .child(
            Input::new(field)
                .readonly(readonly)
                .p_0()
                .appearance(false)
                .bordered(false)
                .text_size(ty::BODY.size())
                .flex_1(),
        )
}

pub(crate) fn submit_button(
    title: String,
    valid: bool,
    c: Colors,
    cx: &Cx,
    submit: impl Fn(&mut Cala, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    if valid {
        return button("submit", title, true, c, cx, submit);
    }
    // GPUI applies opacity to the individual paint operations. Tint the
    // surface once, so the border doesn't darken and the title stays legible.
    row()
        .id("submit")
        .role(gpui::Role::Button)
        .aria_label(title.clone())
        .h(px(38.))
        .px(px(12.))
        .justify_center()
        .rounded(px(8.))
        .cursor_default()
        .bg(c.accent.opacity(0.45))
        .child(label(title, ty::PRIMARY_BUTTON, c.ink))
}

pub(crate) fn sheet(
    mark: impl IntoElement,
    title: String,
    fields: Stateful<Div>,
    error: &str,
    submit: Option<Stateful<Div>>,
    c: Colors,
    cx: &Cx,
) -> Stateful<Div> {
    let cancel = if submit.is_some() {
        "cancelEdit"
    } else {
        "close"
    };
    dialog("form-sheet", 464., c)
        .bg(c.card)
        .border_color(c.seam)
        .child(
            row()
                .h(px(65.))
                .gap(px(10.))
                .pl(px(20.))
                .pr(px(18.))
                .border_b_1()
                .border_color(c.seam)
                .flex_none()
                .child(mark)
                .child(label(title, ty::DIALOG_TITLE, c.text).flex_1())
                .child(tool("close", "x", c, cx, Cala::back).tool_label(tr("close"))),
        )
        .child(fields.when(!error.is_empty(), |v| {
            v.child(
                label(error.to_owned(), ty::BODY, c.red)
                    .id("form-error")
                    .role(gpui::Role::Alert)
                    .whitespace_normal()
                    .flex_none(),
            )
        }))
        .child(
            row()
                .h(px(67.))
                .px(px(20.))
                .gap(px(8.))
                .border_t_1()
                .border_color(c.seam)
                .flex_none()
                .child(spacer())
                .child(
                    action("cancel", cx, Cala::back)
                        .aria_label(tr(cancel))
                        .h(px(34.))
                        .px(px(12.))
                        .rounded(px(8.))
                        .hover(move |s| s.bg(c.selected))
                        .child(label(tr(cancel), ty::FIELD, c.sub)),
                )
                .when_some(submit, |v, button| {
                    v.child(button.h(px(34.)).min_w(px(76.)))
                }),
        )
}
