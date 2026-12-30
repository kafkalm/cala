use super::*;
mod jobs;
mod queries;
mod retain;
pub(crate) use queries::Queries;
mod sync;
use gpui_component::label::Label;
pub(crate) use sync::SyncState;

impl Cala {
    pub(super) fn has_unavailable_hosts(&self) -> bool {
        !self.sync.error.is_empty() || !self.board.data["unavailable"].items().is_empty()
    }

    pub(super) fn host_notice(&self) -> Option<Stateful<Div>> {
        if !self.has_unavailable_hosts() {
            return None;
        }
        let c = self.colors;
        let mut view = col()
            .id("host-notice")
            .absolute()
            .left(px(16.))
            .bottom(px(12.))
            .max_w(relative(0.92))
            .rounded(px(10.))
            .py(px(8.))
            .px(px(12.))
            .border_1()
            .border_color(rgba(0xa88b5933))
            .bg(c.card)
            .typography(ty::CAPTION)
            .text_color(c.text)
            .role(gpui::Role::Status);
        if !self.sync.error.is_empty() {
            view = view.child(self.sync.error.clone())
        }
        for peer in self.board.data["unavailable"].items() {
            view = view.child(format!("{} · {}", peer.s("name"), peer.s("state")))
        }
        Some(view)
    }

    pub(super) fn connection_backdrop(&self) -> Background {
        let (top, bottom) = if self.colors.dark {
            (0x22293d, 0x141923)
        } else {
            (0xeaeeff, 0xf5f6fa)
        };
        linear_gradient(
            180.,
            linear_color_stop(rgb(top), 0.),
            linear_color_stop(rgb(bottom), 1.),
        )
    }

    pub(super) fn connection_view(&self, w: &Window, cx: &Cx) -> Stateful<Div> {
        let dark = self.colors.dark;
        let tint = |l, d| Hsla::from(rgb(if dark { d } else { l }));
        let text = tint(0x252b3d, 0xedf0f8);
        let muted = tint(0x71788c, 0xa0abc2);
        let busy = self.sync.loading;
        let mut symbol = icon(
            if busy { "refresh-cw" } else { "unplug" },
            26.,
            tint(0x6679bc, 0xb2c0f5),
        );
        if busy {
            symbol = symbol.with_timed_transformation(
                TimedTransformation::rotation(Duration::from_secs(2), Transformation::default())
                    .with_max_fps(30.),
            )
        }
        let title = tr(if busy {
            "connectingToWorkspace"
        } else {
            "workspaceUnavailable"
        });
        let mut panel = col()
            .id("connection")
            .w(px(420.))
            .max_w(w.viewport_size().width - px(48.))
            .max_h(w.viewport_size().height - px(48.))
            .overflow_y_scroll()
            .px(px(32.))
            .pt(px(36.))
            .pb(px(24.))
            .rounded(px(22.))
            .border_1()
            .border_color(rgba(if dark { 0xa2acc326 } else { 0xa2acc330 }))
            .bg(rgb(if dark { 0x232a3a } else { 0xf8f9fe }))
            .items_center()
            .shadow(vec![BoxShadow {
                inset: false,
                color: rgba(if dark { 0x00000060 } else { 0x35466830 }).into(),
                offset: point(px(0.), px(16.)),
                blur_radius: px(48.),
                spread_radius: px(-24.),
            }])
            .child(
                row()
                    .size(px(56.))
                    .flex_none()
                    .justify_center()
                    .mb(px(20.))
                    .rounded(px(18.))
                    .bg(rgba(if dark { 0xa0b0fa14 } else { 0x788ceb15 }))
                    .child(symbol),
            )
            .child(label("Cala", ty::WORKSPACE_BRAND, muted).flex_none())
            .child(
                label(title.clone(), ty::WORKSPACE_STATUS, text)
                    .id("workspace-status")
                    .role(gpui::Role::Status)
                    .aria_label(title)
                    .font_weight(FontWeight::SEMIBOLD)
                    .mt(px(8.))
                    .mb(px(10.))
                    .whitespace_normal()
                    .text_center()
                    .flex_none(),
            );
        if !busy {
            panel = panel.child(
                label(
                    tr("connectionRetryHint"),
                    ty::WORKSPACE_HINT,
                    tint(0x656f83, 0xadb6c9),
                )
                .text_center()
                .mb(px(24.))
                .flex_none()
                .whitespace_normal(),
            )
        }
        if !self.sync.error.is_empty() {
            let button = tr(if busy { "connecting" } else { "reconnect" });
            let white = Hsla::from(rgb(0xffffff));
            let details = tr("errorDetails");
            panel = panel
                .child(
                    action("retry", cx, Self::connect)
                        .role(gpui::Role::Button)
                        .aria_label(button.clone())
                        .h(px(38.))
                        .px(px(20.))
                        .rounded(px(10.))
                        .gap(px(8.))
                        .flex_none()
                        .bg(rgb(0x5869c5))
                        .shadow_sm()
                        .when(busy, |v| v.tab_stop(false).opacity(0.6).cursor_default())
                        .when(!busy, |v| v.hover(|h| h.bg(rgb(0x4b5db8))))
                        .child(icon("refresh-cw", 15., white))
                        .child(label(button, ty::BODY, white)),
                )
                .child(
                    action("details", cx, |a, _, _| a.sync.details = !a.sync.details)
                        .role(gpui::Role::Button)
                        .aria_label(details.clone())
                        .aria_expanded(self.sync.details)
                        .h(px(25.))
                        .flex_none()
                        .px(px(4.))
                        .mt(px(24.))
                        .gap(px(4.))
                        .child(label(
                            if self.sync.details { "▼" } else { "▶" },
                            ty::SMALL_SYMBOL,
                            muted,
                        ))
                        .child(label(details, ty::META, muted)),
                );
            if self.sync.details {
                panel = panel.child(
                    div()
                        .id("error-text")
                        .flex_none()
                        .w_full()
                        .max_h(px(160.))
                        .overflow_y_scroll()
                        .mt(px(12.))
                        .rounded(px(8.))
                        .bg(rgba(0x78839a0d))
                        .p(px(12.))
                        .text_color(muted)
                        .font_family(MONO)
                        .typography(ty::NOTE)
                        .child(
                            Label::new(self.sync.error.clone())
                                .text_color(muted)
                                .typography(ty::SMALL_NOTE)
                                .selectable(true),
                        ),
                )
            }
        }
        panel
    }
}
