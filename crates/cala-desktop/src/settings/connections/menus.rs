use super::*;
use routes::{personal, role_patch};

pub(super) fn link_width(rows: &[Value]) -> f32 {
    if rows.is_empty() { 172. } else { 280. }
}

fn group_info<'a>(prefs: &'a Preferences, id: &str) -> (usize, &'a str, &'a str) {
    if let Some(group) = prefs.group_of.get(id) {
        for groups in prefs.groups.values() {
            for (i, g) in groups.iter().enumerate() {
                match g {
                    navigation::Group::Folder { id, name, icon } if id == group => {
                        return (i, name, icon);
                    }
                    navigation::Group::Old(name) if name == group => return (i, name, "📁"),
                    _ => (),
                }
            }
        }
    }
    (usize::MAX, "", "")
}
fn confirmation(detail: &Value, next: &[String], removed: Option<&Value>) -> Option<String> {
    let ids = projects::route_ids(detail);
    let count = detail["projects"]
        .items()
        .iter()
        .filter(|p| ids.iter().any(|id| id == p.s("id")) && !next.iter().any(|id| id == p.s("id")))
        .map(|p| p["groups"].items().len())
        .sum::<usize>();
    (count > 0).then(|| {
        match removed {
            Some(p) => tr("confirmUncheckBoundProject").replace("{name}", p.s("name")),
            None => tr("confirmClearBoundProjects"),
        }
        .replace("{count}", &count.to_string())
    })
}
impl Cala {
    pub(in crate::settings) fn feishu_menu(&self, kind: &str, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let routes = &self.preferences.connections.routes;
        let id = routes.menu.clone();
        let rows = self.data("connection-catalog")["feishu"].items();
        let mut menu = popup(
            "feishu-menu",
            match kind {
                "bot-projects" => 356.,
                "bot-link" => link_width(rows),
                _ => 280.,
            },
            c,
        )
        .gap(px(6.));
        if let Some((msg, body)) = &routes.confirm {
            let body = body.clone();
            let key = if body["project_ids"].is_array() {
                "confirmUnbind"
            } else if body.yes("replace_personal") {
                "confirmReplace"
            } else {
                "confirmAction"
            };
            return menu
                .p(px(14.))
                .child(
                    div()
                        .text_size(ty::BODY.size())
                        .text_color(c.text)
                        .child(msg.clone()),
                )
                .child(
                    row()
                        .gap(px(8.))
                        .justify_end()
                        .child(button(
                            "cancel",
                            tr("cancelEdit"),
                            false,
                            c,
                            cx,
                            |a, _, cx| {
                                a.preferences.connections.routes.confirm = None;
                                cx.notify()
                            },
                        ))
                        .child(button("confirm", tr(key), true, c, cx, move |a, w, cx| {
                            a.save_route(&id, body.clone(), w, cx)
                        })),
                );
        }
        if kind == "bot-link" {
            menu = menu
                .p(px(6.))
                .gap(px(2.))
                .rounded(px(12.))
                .border_color(c.seam);
            let mut list = col().id("link-bots").max_h(px(260.)).overflow_y_scroll();
            for (i, bot) in rows.iter().enumerate() {
                let key = bot.s("id").to_string();
                list = list
                    .child(
                        action(("link-bot", i), cx, move |a, w, cx| {
                            a.save_route(&key, role_patch(true), w, cx)
                        })
                        .px(px(8.))
                        .h(px(36.))
                        .flex_none()
                        .rounded(px(7.))
                        .hover(move |s| s.bg(c.weak))
                        .child(bot_identity(bot, c)),
                    )
                    .children(self.route_error(bot.s("id")));
            }
            if !rows.is_empty() {
                menu = menu.child(list).child(separator(c))
            }
            for brand in ["feishu", "lark"] {
                let caption = format!("{} {}", tr("add"), brand_name(brand));
                menu = menu.child(
                    action(brand, cx, move |a, w, cx| {
                        a.configure_connection(brand, "", w, cx);
                        if let Some(d) = a.preferences.connections.dialog.as_mut() {
                            d.personal = true;
                        }
                    })
                    .aria_label(caption.clone())
                    .h(px(42.))
                    .flex_none()
                    .px(px(10.))
                    .gap(px(8.))
                    .rounded(px(8.))
                    .hover(move |v| v.bg(c.selected))
                    .child(brand_logo(brand, 30., cx))
                    .child(label(caption, ty::CAPTION, c.text)),
                );
            }
            return menu;
        }
        let Some(bot) = rows.iter().find(|bot| bot.s("id") == id) else {
            return menu;
        };
        menu = menu.children(self.route_error(&id));
        if kind == "bot-role" {
            let route = &bot["route"];
            let home = route.s("role") == "personal";
            let confirm = if home {
                (!route.s("grant").is_empty() && route["authorization"].s("phase") != "idle")
                    .then(|| tr("confirmSwitchToProjectBot").replace("{name}", bot.s("name")))
            } else {
                personal(rows).map(|b| tr("confirmReplaceCalaBot").replace("{name}", b.s("name")))
            };
            return menu.child(option_line(
                "role",
                None,
                tr(if home {
                    "switchToProjectBot"
                } else {
                    "setAsCalaBot"
                }),
                c,
                cx,
                move |a, w, cx| {
                    if let Some(msg) = &confirm {
                        a.preferences.connections.routes.confirm =
                            Some((msg.clone(), role_patch(!home)));
                        cx.notify()
                    } else {
                        a.save_route(&id, role_patch(!home), w, cx)
                    }
                },
            ));
        }
        let Some(input) = routes.search.as_ref() else {
            return menu;
        };
        let query = input.read(cx).value().trim().to_lowercase();
        menu = menu.child(projects::search_box(input, "searchProjects", c));
        let detail = self.route_detail(&id);
        if detail.is_null() {
            return if routes.errors.contains_key(&id) {
                menu.child(button(
                    "retry",
                    tr("retry"),
                    false,
                    c,
                    cx,
                    move |a, w, cx| a.read_route(&id, w, cx),
                ))
            } else {
                menu.child(label(tr("loading"), ty::BODY, c.sub).p(px(12.)))
            };
        }
        let ids = projects::route_ids(detail);
        let mut count = tr("selectedCount").replace("{count}", &ids.len().to_string());
        if routes.selected_only {
            count += &format!(" · {}", tr("onlySelected"))
        }
        let mut meta = row().justify_between().child(
            action("selected", cx, |a, _, cx| {
                let r = &mut a.preferences.connections.routes;
                r.selected_only = !r.selected_only;
                cx.notify()
            })
            .p(px(6.))
            .child(label(count, ty::CONTROL, c.accent)),
        );
        if self.busy || routes.loading.contains(&id) && !routes::scanning(detail) {
            meta = meta.child(label(
                tr(if self.busy { "saving" } else { "loading" }),
                ty::CONTROL,
                c.sub,
            ))
        } else if !ids.is_empty() {
            meta = meta.child(
                action("clear", cx, |a, w, cx| a.toggle_bot_project(None, w, cx))
                    .p(px(6.))
                    .child(label(tr("clear"), ty::CONTROL, c.sub)),
            );
        }
        menu = menu.child(meta);
        let all = detail["projects"].items();
        let multi = all.iter().any(|p| p["space"] != all[0]["space"]);
        let mut items = all
            .iter()
            .filter_map(|p| {
                let checked = ids.iter().any(|id| id == p.s("id"));
                let (order, group, symbol) = group_info(&self.prefs, p.s("id"));
                if routes.selected_only && !checked
                    || ![p.s("name"), p.s("space"), group]
                        .iter()
                        .any(|v| v.to_lowercase().contains(&query))
                {
                    return None;
                }
                Some((p, checked, order, group, symbol))
            })
            .collect::<Vec<_>>();
        items.sort_by(|a, b| (a.0.s("space"), a.2).cmp(&(b.0.s("space"), b.2)));
        let mut list = col()
            .id("eligible-projects")
            .max_h(px(280.))
            .overflow_y_scroll();
        if items.is_empty() {
            list = list.child(
                label(
                    tr(if routes.selected_only {
                        "noSelectedProjects"
                    } else {
                        "noMatchingProjects"
                    }),
                    ty::BODY,
                    c.sub,
                )
                .p(px(12.)),
            )
        }
        let mut previous = ("", usize::MAX);
        for (i, (p, checked, order, group, symbol)) in items.into_iter().enumerate() {
            if multi && previous.0 != p.s("space") {
                list = list.child(
                    label(p.s("space").to_string(), ty::CONTROL_ACTION, c.sub)
                        .p(px(6.))
                        .flex_none(),
                )
            }
            if !group.is_empty() && previous != (p.s("space"), order) {
                list = list.child(
                    label(format!("{symbol} {group}"), ty::CONTROL, c.sub)
                        .p(px(6.))
                        .flex_none(),
                )
            }
            previous = (p.s("space"), order);
            let key = p.s("id").to_owned();
            let groups = p["groups"].items();
            let mut option = action(("route", i), cx, move |a, w, cx| {
                a.toggle_bot_project(Some(&key), w, cx)
            })
            .h(px(34.))
            .flex_none()
            .gap(px(8.))
            .px(px(8.))
            .rounded(px(6.))
            .aria_selected(checked)
            .when(!group.is_empty(), |s| s.pl(px(20.)))
            .when(checked, |s| s.bg(c.selected))
            .hover(move |s| s.bg(c.weak))
            .child(projects::checkmark(checked, false, c))
            .child(label(first(p.s("icon"), "📁").to_string(), ty::BODY, c.sub))
            .child(label(p.s("name").to_string(), ty::BODY, c.text).flex_1());
            if !groups.is_empty() {
                let tip = groups
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|id| first(detail["group_names"].s(id), id))
                    .collect::<Vec<_>>()
                    .join("\n");
                option = option
                    .child(label(
                        tr("boundGroupCount").replace("{count}", &groups.len().to_string()),
                        ty::META,
                        c.accent,
                    ))
                    .tool_label(tip);
            }
            list = list.child(option);
        }
        menu.child(list)
    }

    fn toggle_bot_project(&mut self, key: Option<&str>, w: &mut Window, cx: &mut Cx) {
        if self.busy {
            return;
        }
        let id = self.preferences.connections.routes.menu.clone();
        let detail = self.route_detail(&id);
        if self.preferences.connections.routes.loading.contains(&id) && !routes::scanning(detail) {
            return;
        }
        let mut ids = projects::route_ids(detail);
        let mut removed = None;
        if let Some(key) = key {
            if let Some(index) = ids.iter().position(|p| p == key) {
                ids.remove(index);
                removed = detail["projects"].items().iter().find(|p| p.s("id") == key);
            } else {
                ids.push(key.into())
            }
        } else {
            ids.clear()
        }
        let body = json!({"project_ids":ids});
        if let Some(msg) = confirmation(detail, &ids, removed) {
            self.preferences.connections.routes.confirm = Some((msg, body));
            cx.notify()
        } else {
            self.save_route(&id, body, w, cx)
        }
    }
}
