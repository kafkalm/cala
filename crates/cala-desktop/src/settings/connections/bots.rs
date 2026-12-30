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
    pub(in crate::settings) f32,
);
impl RenderOnce for Avatar {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self(uri, fallback, c, size) = self;
        let image = if uri.is_empty() {
            None
        } else {
            w.use_asset::<AvatarImage>(&uri, cx).flatten()
        };
        row()
            .size(px(size))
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
pub(in crate::settings) fn brand_badge(bot: &Value, c: Colors) -> Div {
    let tone = Hsla::from(rgb(match (bot.s("brand"), c.dark) {
        ("lark", true) => 0xcc86ff,
        ("lark", false) => 0xa039dc,
        (_, true) => 0x50aaff,
        (_, false) => 0x0876ed,
    }));
    let brand = brand_name(first(bot.s("brand"), "feishu"));
    let width = if brand.is_ascii() { 53. } else { 42. };
    label(brand, ty::META_HEADING, tone.blend(c.text.opacity(0.32)))
        .flex_none()
        .min_w(px(width))
        .text_center()
        .py(px(2.))
        .px(px(6.))
        .rounded_full()
        .bg(tone.opacity(0.13))
}

pub(in crate::settings) fn bot_identity(bot: &Value, c: Colors) -> Div {
    identity(bot, c, 26.)
}

fn identity(bot: &Value, c: Colors, size: f32) -> Div {
    row()
        .flex_1()
        .gap(px(8.))
        .child(Avatar(bot.s("avatar_url").into(), "bot", c, size))
        .child(brand_badge(bot, c).ml(px(2.)))
        .child(label(space::account_caption(bot), ty::BODY_VALUE, c.text).min_w_0())
}

impl Cala {
    fn feishu_bot_row(
        &self,
        bot: &Value,
        heading: Option<Div>,
        usable: bool,
        width: f32,
        cx: &Cx,
    ) -> Stateful<Div> {
        let c = self.colors;
        let id = bot.s("id");
        let state = status(bot, true);
        let home = heading.is_some();
        let narrow = width <= 560.;
        let line = row()
            .id(format!("bot-{home}-{id}"))
            .gap(px(if home { 14. } else { 16. }))
            .gap_y(px(10.))
            .flex_wrap()
            .flex_none()
            .when(home, |v| v.pb(px(14.)))
            .when(!home, |v| v.py(px(12.)).px(px(2.)).min_h(px(60.)))
            .child(
                row()
                    .flex_1()
                    .min_w(px(if home { 180. } else { 136. }))
                    .gap(px(10.))
                    .flex_wrap()
                    .when_some(heading, |v, head| {
                        v.child(head).when(!narrow, |v| {
                            v.child(label("·", ty::LARGE, c.sub).opacity(0.45))
                        })
                    })
                    .child(identity(bot, c, 30.).min_w(px(136.))),
            );
        let status = connection_status(tr(state), state == "connected", c);
        if !usable {
            return line.child(status);
        }
        let actions = self.bot_actions(bot, cx);
        if home {
            line.child(row().gap(px(14.)).flex_wrap().child(status).child(actions))
        } else if narrow {
            line.child(status)
                .child(row().w_full().child(self.project_trigger(bot, cx)))
                .child(actions)
        } else {
            line.child(
                self.project_trigger(bot, cx)
                    .min_w(px(156.))
                    .flex_1()
                    .max_w(px(224.)),
            )
            .child(status.min_w(px(78.)))
            .child(actions)
        }
    }

    fn bot_actions(&self, bot: &Value, cx: &Cx) -> Div {
        let c = self.colors;
        let id = bot.s("id");
        let mut actions = row().gap(px(8.)).flex_wrap();
        if bot.yes("enabled") {
            let path = self.setting_path(&setup_path("feishu", id, false));
            let key = id.to_owned();
            actions = actions.child(compact_button(
                "disconnect",
                tr("disconnect"),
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
            actions = actions.child(compact_button(
                "connect",
                tr("connect"),
                c,
                cx,
                move |a, w, cx| a.configure_connection(&brand, &key, w, cx),
            ));
        }
        let key = id.to_owned();
        actions.child(
            compact_action(
                trigger("role", cx, move |a, w, cx| {
                    a.bot_menu("bot-role", &key, w, cx)
                }),
                c,
            )
            .w(px(32.))
            .px_0()
            .child(icon("ellipsis", 15., c.text))
            .tool_label(format!("{}{}", tr("moreOptionsFor"), bot.s("name"))),
        )
    }

    fn project_trigger(&self, bot: &Value, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let id = bot.s("id");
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
        trigger("projects", cx, move |a, w, cx| {
            a.bot_menu("bot-projects", &key, w, cx)
        })
        .aria_label(name.clone())
        .w(px(224.))
        .max_w_full()
        .when(ids.is_empty(), |v| v.border_dashed())
        .when(!ids.is_empty(), |v| v.bg(c.bg))
        .min_w_0()
        .px(px(12.))
        .h(px(36.))
        .rounded(px(9.))
        .gap(px(8.))
        .border_1()
        .border_color(c.seam)
        .hover(move |s| s.bg(c.weak))
        .child(label(name, ty::BODY, if ids.is_empty() { c.sub } else { c.text }).flex_1())
        .when(ids.len() > 1, |v| {
            v.child(label(
                format!("+{}", ids.len() - 1),
                ty::META_ACTION,
                c.accent,
            ))
        })
        .child(icon("chevron-down", 13., c.sub))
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
            .max_w_full()
            .flex_wrap()
            .rounded(px(10.))
            .gap(px(2.))
            .p(px(3.))
            .border_1()
            .border_color(c.seam)
            .bg(if c.dark {
                rgba(0x202022c7).into()
            } else {
                c.bg
            });
        for (key, visibility) in [("replyPrivate", "private"), ("replyOriginal", "original")] {
            let key_id = id.to_owned();
            let selected = original == (visibility == "original");
            modes = modes.child(
                action(key, cx, move |a, w, cx| {
                    if !selected {
                        a.save_route(
                            &key_id,
                            json!({"role":"personal","visibility":visibility}),
                            w,
                            cx,
                        )
                    }
                })
                .aria_label(tr(key))
                .aria_selected(selected)
                .rounded(px(7.))
                .px(px(12.))
                .min_h(px(27.))
                .flex_grow(1.)
                .justify_center()
                .typography(ty::CONTROL)
                .text_center()
                .text_color(c.sub)
                .when(selected, |v| {
                    v.text_color(c.text)
                        .border_1()
                        .border_color(c.seam.opacity(0.75))
                        .px(px(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .bg(c.card)
                        .shadow_sm()
                })
                .hover(move |s| s.text_color(c.text))
                .child(tr(key)),
            );
        }
        let setting = || {
            row()
                .gap(px(14.))
                .flex_wrap()
                .justify_between()
                .border_t_1()
                .border_color(c.seam.opacity(0.64))
                .pt(px(14.))
        };
        let mut body = col().gap(px(14.)).child(
            setting()
                .child(label(tr("replyVisibility"), ty::BODY, c.sub))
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
        let control = compact_button("authorize", tr(command), c, cx, move |a, w, cx| {
            let visibility = if original { "original" } else { "private" };
            a.save_route(
                &key,
                json!({"role":"personal", "visibility":visibility, "authorize":authorize}),
                w,
                cx,
            )
        });
        let mut actions = row().gap(px(8.)).flex_wrap();
        if warning {
            actions = actions.child(
                div()
                    .text_size(ty::CONTROL.size())
                    .text_color(c.red)
                    .child(first(auth.s("message"), &tr(caption)).to_owned()),
            );
        } else if !caption.is_empty() {
            actions = actions.child(connection_status(tr(caption), connected, c));
        }
        let line = setting().child(
            row()
                .gap(px(8.))
                .child(label(tr("personalCommand"), ty::BODY, c.sub))
                .child(
                    label("/ai", ty::INLINE_META, c.text)
                        .font_family(MONO)
                        .px(px(7.))
                        .py(px(2.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(c.seam)
                        .bg(c.card),
                ),
        );
        if !pending {
            return body.child(line.child(actions.child(control)));
        }
        body = body.child(line.child(actions));
        let seconds = (auth.n("expires") - chrono::Utc::now().timestamp_millis()).max(0) / 1000;
        let brand = brand_name(first(bot.s("brand"), "feishu"));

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
                        .child(label(
                            tr("scanWithBrandToAuthorize").replace("{brand}", &brand),
                            ty::ACTION,
                            c.text,
                        ))
                        .when(auth.n("expires") > 0, |v| {
                            v.child(label(
                                format!("{:02}:{:02}", seconds / 60, seconds % 60),
                                ty::CONTROL,
                                c.sub,
                            ))
                        })
                        .child(control),
                ),
        )
    }

    pub(super) fn bot_sections(&self, rows: &[Value], usable: bool, width: f32, cx: &Cx) -> Div {
        let c = self.colors;
        let mut body = col().gap(px(20.)).px(px(20.)).pt(px(8.)).pb(px(18.));
        let mut head = row()
            .gap(px(8.))
            .child(brand_logo(
                if c.dark { "puffin-dark" } else { "puffin" },
                21.,
                cx,
            ))
            .child(label(tr("calaBot"), ty::BODY_TITLE, c.text))
            .child(
                label(tr("personalOnly"), ty::SMALL_COUNT, c.accent)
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
                home.bg(c.selected.opacity(if c.dark { 0.22 } else { 0.48 }))
                    .child(self.feishu_bot_row(bot, Some(head), usable, width, cx))
                    .when(usable, |v| v.child(self.personal_controls(bot, cx)))
                    .children(self.route_error(bot.s("id"))),
            );
        } else if usable {
            let open = self.panel == Some(Panel::Destination("bot-link"));
            head = head.child(spacer()).child(
                compact_action(
                    trigger("link", cx, |a, w, cx| {
                        if let Some(focus) = &a.preferences.connections.link_focus {
                            focus.focus(w, cx)
                        }
                        // Destination anchors at bottom left. Align the link menu with the trailing edge.
                        let width =
                            menus::link_width(a.data("connection-catalog")["feishu"].items());
                        let trigger = &mut a.popup.trigger;
                        trigger.origin.x += trigger.size.width - px(width);
                        trigger.origin.y += px(1.);
                        a.bot_menu("bot-link", "", w, cx)
                    }),
                    c,
                )
                .aria_label(tr("linkBot"))
                .aria_expanded(open)
                .when_some(
                    self.preferences.connections.link_focus.as_ref(),
                    |v, focus| v.track_focus(focus),
                )
                .focus_visible(move |s| s.shadow(c.focus_outline()))
                .when(open, |v| {
                    v.bg(c.text.opacity(0.06))
                        .border_color(c.text.opacity(0.22))
                })
                .child(icon("plus", 14., c.text))
                .child(label(tr("linkBot"), ty::CONTROL_ACTION, c.text))
                .child(icon("chevron-down", 13., c.text)),
            );
            body = body.child(home.py(px(14.)).border_dashed().child(head));
        }
        if rows.is_empty() {
            return body;
        }
        let mut header = row()
            .gap(px(10.))
            .mb(px(8.))
            .child(label(tr("projectBots"), ty::CONTROL, c.sub))
            .child(
                label(rows.len().to_string(), ty::COUNT_BADGE, c.sub)
                    .min_w(px(22.))
                    .text_center()
                    .px(px(6.))
                    .rounded_full()
                    .bg(c.weak),
            )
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
                .child(self.feishu_bot_row(bot, None, usable, width, cx))
                .children(self.route_error(bot.s("id")));
        }
        body.child(list.when(empty, |v| {
            v.child(label(tr("noMatchingBots"), ty::BODY, c.sub).py(px(12.)))
        }))
    }
}
