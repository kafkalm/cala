use super::*;
use routes::{personal, scanning};

struct AvatarImage;
impl gpui::Asset for AvatarImage {
    type Source = String;
    type Output = Option<std::sync::Arc<RenderImage>>;
    fn load(uri: String, cx: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        let svg = cx.svg_renderer();
        cx.background_spawn(async move {
            rich::inline_photo(&uri, svg, (72, 72), || anyhow::bail!("avatar"))
                .ok()
                .map(|photo| photo.frame)
        })
    }
}
#[derive(IntoElement)]
pub(in crate::settings) struct Avatar(
    pub(in crate::settings) String,
    pub(in crate::settings) &'static str,
    pub(in crate::settings) Colors,
);
impl RenderOnce for Avatar {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self(uri, fallback, c) = self;
        let image = if uri.is_empty() {
            None
        } else {
            w.use_asset::<AvatarImage>(&uri, cx).flatten()
        };
        row()
            .size(px(26.))
            .flex_none()
            .justify_center()
            .rounded_full()
            .overflow_hidden()
            .bg(c.weak)
            .child(match image {
                Some(frame) => img(frame).size_full().rounded_full().into_any_element(),
                None => icon(fallback, 15., c.sub).into_any_element(),
            })
    }
}
pub(in crate::settings) fn bot_identity(bot: &Value, c: Colors) -> Div {
    let tone = Hsla::from(rgb(match (bot.s("brand"), c.dark) {
        ("lark", true) => 0xcc86ff,
        ("lark", false) => 0xa039dc,
        (_, true) => 0x50aaff,
        (_, false) => 0x0876ed,
    }));
    row()
        .flex_1()
        .min_w_0()
        .gap(px(8.))
        .child(Avatar(bot.s("avatar_url").into(), "bot", c))
        .child(
            strong(brand_name(first(bot.s("brand"), "feishu")), 11., tone)
                .flex_none()
                .min_w(px(44.))
                .text_center()
                .py(px(3.))
                .px(px(6.))
                .rounded_full()
                .bg(tone.opacity(0.1)),
        )
        .child(strong(space::account_caption(bot), 13., c.text).min_w_0())
}
impl Cala {
    fn feishu_bot_row(&self, bot: &Value, home: bool, usable: bool, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let id = bot.s("id");
        let state = status(bot, true);
        let mut line = row()
            .id(format!("bot-{home}-{id}"))
            .gap(px(8.))
            .min_h(px(if home { 50. } else { 60. }))
            .py(px(6.))
            .flex_wrap()
            .flex_none()
            .child(bot_identity(bot, c).min_w(px(138.)));
        if !home && usable {
            let ids = projects::route_ids(&bot["route"]);
            let projects = self.route_detail(id)["projects"].items();
            let name = ids
                .first()
                .map(|id| {
                    let p = projects
                        .iter()
                        .find(|p| p.s("id") == id)
                        .unwrap_or(&Value::Null);
                    format!("{} {}", p.s("icon"), first(p.s("name"), id))
                        .trim()
                        .to_string()
                })
                .unwrap_or_else(|| tr("selectProjects"));
            let key = id.to_owned();
            line = line.child(
                trigger("projects", cx, move |a, w, cx| {
                    a.bot_menu("bot-projects", &key, w, cx)
                })
                .w(px(182.))
                .min_w_0()
                .px(px(8.))
                .h(px(36.))
                .rounded(px(9.))
                .gap(px(6.))
                .border_1()
                .border_color(c.seam)
                .hover(move |s| s.bg(c.weak))
                .child(label(name, 12., if ids.is_empty() { c.sub } else { c.text }).flex_1())
                .when(ids.len() > 1, |v| {
                    v.child(strong(format!("+{}", ids.len() - 1), 11., c.accent))
                })
                .child(icon("chevron-down", 13., c.sub)),
            );
        }
        line = line.child(label(
            tr(state),
            12.,
            if state == "connected" { c.done } else { c.sub },
        ));
        if !usable {
            return line;
        }
        if bot.yes("enabled") {
            let path = self.setting_path(&setup_path("feishu", id, false));
            let key = id.to_owned();
            line = line.child(button(
                "disconnect",
                tr("disconnect"),
                false,
                c,
                cx,
                move |a, w, cx| {
                    let id = key.clone();
                    a.mutate_result(
                        "DELETE",
                        path.clone(),
                        Value::Null,
                        w,
                        cx,
                        move |a, result, w, cx| {
                            if let Err(e) = result {
                                a.preferences
                                    .connections
                                    .routes
                                    .errors
                                    .insert(id, e.to_string());
                            } else {
                                a.preferences.connections.routes.errors.remove(&id);
                                a.connection_catalog(w, cx)
                            }
                        },
                    )
                },
            ));
        }
        if !bot.yes("enabled") || bot.s("phase") == "scan" {
            let key = id.to_owned();
            let brand = first(bot.s("brand"), "feishu").to_string();
            line = line.child(button(
                "connect",
                tr("connect"),
                false,
                c,
                cx,
                move |a, w, cx| a.configure_connection(&brand, &key, w, cx),
            ));
        }
        let key = id.to_owned();
        line.child(
            trigger("role", cx, move |a, w, cx| {
                a.bot_menu("bot-role", &key, w, cx)
            })
            .size(px(30.))
            .justify_center()
            .rounded(px(7.))
            .hover(move |s| s.bg(c.weak))
            .child(icon("ellipsis", 16., c.sub))
            .tool_label(format!("{}{}", tr("moreOptionsFor"), bot.s("name"))),
        )
    }

    fn personal_controls(&self, bot: &Value, cx: &Cx) -> Div {
        let c = self.colors;
        let route = &bot["route"];
        let id = bot.s("id");
        let detail = self.route_detail(id);
        let auth = if detail["grant"] == route["grant"]
            && scanning(route)
            && detail["authorization"].s("phase") == "scan"
        {
            &detail["authorization"]
        } else {
            &route["authorization"]
        };
        let original = route.s("visibility") == "original";
        let mut modes = row()
            .h(px(32.))
            .w(px(244.))
            .rounded(px(9.))
            .bg(c.weak)
            .p(px(2.));
        for (key, visibility) in [("replyPrivate", "private"), ("replyOriginal", "original")] {
            let key_id = id.to_owned();
            let selected = original == (visibility == "original");
            modes = modes.child(segment(key, tr(key), selected, c, cx, move |a, w, cx| {
                if !selected {
                    a.save_route(
                        &key_id,
                        json!({"role":"personal","visibility":visibility}),
                        w,
                        cx,
                    )
                }
            }));
        }
        let mut body = col().gap(px(10.)).child(
            row()
                .child(label(tr("replyVisibility"), 13., c.text))
                .child(spacer())
                .child(modes),
        );
        let pending = scanning(route);
        let connected = auth.s("phase") == "connected";
        let need_send = connected && original && auth["canSend"] == false;
        let warning = need_send || auth.s("phase") == "error";
        let (caption, command, authorize) = if pending {
            ("waitingForScan", "cancelEdit", false)
        } else if need_send {
            ("needSendPermission", "rescan", true)
        } else if connected {
            (
                if auth.yes("canSend") {
                    "authorizedCanSend"
                } else {
                    "authorized"
                },
                "disableAuth",
                false,
            )
        } else if warning {
            ("connectionFailed", "reauthorize", true)
        } else {
            ("", "scanToAuthorize", true)
        };
        let key = id.to_owned();
        let control = button(
            "authorize",
            tr(command),
            authorize,
            c,
            cx,
            move |a, w, cx| {
                a.save_route(&key,json!({"role":"personal","visibility":if original{"original"}else{"private"},"authorize":authorize}),w,cx)
            },
        );
        let mut line = row()
            .gap(px(8.))
            .child(label(tr("personalCommand"), 13., c.text))
            .child(
                strong("/ai", 12., c.text)
                    .px(px(6.))
                    .py(px(3.))
                    .rounded(px(5.))
                    .bg(c.weak),
            )
            .child(spacer());
        if !caption.is_empty() {
            let text = if warning {
                first(auth.s("message"), &tr(caption)).to_owned()
            } else {
                tr(caption)
            };
            line = line.child(
                div()
                    .text_size(px(12.))
                    .text_color(if warning {
                        c.red
                    } else if connected {
                        c.done
                    } else {
                        c.sub
                    })
                    .child(text),
            );
        }
        if !pending {
            return body.child(line.child(control));
        }
        let seconds = (auth.n("expires") - chrono::Utc::now().timestamp_millis()).max(0) / 1000;
        let brand = brand_name(first(bot.s("brand"), "feishu"));
        body = body.child(line);
        body.child(
            row()
                .gap(px(16.))
                .p(px(12.))
                .bg(c.weak)
                .rounded(px(10.))
                .child(qr_image(
                    auth.n("size") as usize,
                    auth.s("qr").bytes().map(|b| b == b'1').collect(),
                    112,
                ))
                .child(
                    col()
                        .gap(px(8.))
                        .items_start()
                        .child(strong(
                            tr("scanWithBrandToAuthorize").replace("{brand}", &brand),
                            13.,
                            c.text,
                        ))
                        .when(auth.n("expires") > 0, |v| {
                            v.child(label(
                                format!("{:02}:{:02}", seconds / 60, seconds % 60),
                                12.,
                                c.sub,
                            ))
                        })
                        .child(control),
                ),
        )
    }

    pub(super) fn bot_sections(&self, rows: &[Value], usable: bool, cx: &Cx) -> Div {
        let c = self.colors;
        let mut body = col().gap(px(20.)).px(px(20.)).pt(px(8.)).pb(px(18.));
        let mut head = row()
            .gap(px(8.))
            .child(brand_logo(
                if c.dark { "puffin-dark" } else { "puffin" },
                18.,
                cx,
            ))
            .child(strong(tr("calaBot"), 13., c.text).font_weight(FontWeight::SEMIBOLD))
            .child(
                strong(tr("personalOnly"), 11., c.accent)
                    .line_height(px(16.))
                    .px(px(8.))
                    .py(px(2.))
                    .rounded_full()
                    .bg(c.accent.opacity(0.12)),
            );
        let home = col()
            .px(px(18.))
            .py(px(16.))
            .rounded(px(14.))
            .border_1()
            .border_color(c.seam);
        if let Some(bot) = personal(rows) {
            body = body.child(
                home.bg(c.selected.opacity(0.42))
                    .child(head)
                    .child(self.feishu_bot_row(bot, true, usable, cx))
                    .when(usable, |v| v.child(self.personal_controls(bot, cx)))
                    .children(self.route_error(bot.s("id"))),
            );
        } else if usable {
            let open = self.panel == Some(Panel::Destination("bot-link"));
            head = head.child(spacer()).child(
                trigger("link", cx, |a, w, cx| {
                    if let Some(focus) = &a.preferences.connections.link_focus {
                        focus.focus(w, cx)
                    }
                    // Destination anchors at bottom left. Align the link menu with the trailing edge.
                    let width = menus::link_width(a.data("connection-catalog")["feishu"].items());
                    let trigger = &mut a.popup.trigger;
                    trigger.origin.x += trigger.size.width - px(width);
                    trigger.origin.y += px(1.);
                    a.bot_menu("bot-link", "", w, cx)
                })
                .aria_label(tr("linkBot"))
                .aria_expanded(open)
                .when_some(
                    self.preferences.connections.link_focus.as_ref(),
                    |v, focus| v.track_focus(focus),
                )
                .bg(c.card)
                .shadow_sm()
                .focus_visible(move |s| s.shadow(c.focus_outline()))
                .h(px(32.))
                .px(px(10.))
                .rounded(px(8.))
                .border_1()
                .border_color(c.seam)
                .gap(px(6.))
                .hover(move |s| s.bg(c.weak))
                .when(open, |v| {
                    v.bg(c.text.opacity(0.06))
                        .border_color(c.text.opacity(0.22))
                })
                .child(icon("plus", 14., c.text))
                .child(strong(tr("linkBot"), 12., c.text))
                .child(icon("chevron-down", 13., c.text)),
            );
            body = body.child(home.py(px(14.)).border_dashed().child(head));
        }
        if rows.is_empty() {
            return body;
        }
        let mut header = row()
            .gap(px(8.))
            .child(strong(tr("projectBots"), 13., c.sub))
            .child(label(rows.len().to_string(), 12., c.sub))
            .child(div().flex_1().h(px(1.)).bg(c.seam));
        let mut query = String::new();
        if rows.len() >= 6
            && let Some(input) = &self.preferences.connections.routes.filter
        {
            query = input.read(cx).value().trim().to_lowercase();
            header = header.child(
                projects::search_box(input, "filterBotsPlaceholder", c)
                    .w(px(180.))
                    .h(px(32.)),
            );
        }
        let mut list = col().child(header);
        let mut empty = true;
        for bot in rows
            .iter()
            .filter(|bot| bot.s("name").to_lowercase().contains(&query))
        {
            if !empty {
                list = list.child(separator(c))
            }
            empty = false;
            list = list
                .child(self.feishu_bot_row(bot, false, usable, cx))
                .children(self.route_error(bot.s("id")));
        }
        body.child(list.when(empty, |v| {
            v.child(label(tr("noMatchingBots"), 13., c.sub).py(px(12.)))
        }))
    }
}
