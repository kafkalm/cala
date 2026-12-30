use super::*;

pub(super) const SERVICES: [&str; 2] = ["feishu", "slack"];
pub(super) fn account_caption(v: &Value) -> String {
    let mut name = first(v.s("name"), v.s("id")).to_owned();
    if !v.s("hostId").is_empty() && !v.s("deviceName").is_empty() {
        name += &format!(" · {}", v.s("deviceName"))
    }
    name
}
fn row_label(service: &str, account: &Value, c: Colors) -> Div {
    row()
        .gap(px(8.))
        .when(service == "feishu", |v| {
            v.child(connections::brand_badge(account, c))
        })
        .child(label(account_caption(account), ty::ROW_ACTION, c.text))
}
pub(super) fn icon_control(
    symbol: &str,
    label: String,
    expanded: bool,
    c: Colors,
    cx: &Cx,
    click: impl Fn(&mut Cala, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    trigger("emoji", cx, click)
        .aria_label(label)
        .aria_expanded(expanded)
        .rounded(px(12.))
        .border_1()
        .border_color(c.seam)
        .w(px(66.))
        .h(px(44.))
        .flex_none()
        .bg(c.card)
        .justify_center()
        .gap(px(3.))
        .typography(ty::EMOJI_TRIGGER)
        .hover(move |s| s.bg(c.selected))
        .when(expanded, |v| v.bg(c.selected))
        .child(symbol.to_string())
        .child(icon(
            if expanded {
                "chevron-up"
            } else {
                "chevron-down"
            },
            14.,
            c.sub,
        ))
}
fn connections_link(key: &'static str, c: Colors, cx: &Cx) -> Stateful<Div> {
    action(key, cx, |a, w, cx| a.go(Page::Settings(2), w, cx))
        .h(px(34.))
        .gap(px(8.))
        .rounded(px(6.))
        .hover(move |v| v.bg(c.weak))
        .child(label(tr(key), ty::CAPTION, c.sub))
        .child(icon("arrow-up-right", 13., c.sub))
}
impl Cala {
    pub(super) fn space_data(&mut self, w: &mut Window, cx: &mut Cx) {
        let name = self.space().s("name").to_string();
        let input = cx.new(|cx| {
            InputState::new(w, cx)
                .placeholder(tr("spaceName"))
                .default_value(name)
        });
        cx.subscribe_in(&input, w, |a, i, e: &InputEvent, w, cx| {
            if a.preferences.name.as_ref() != Some(i) || a.page != Page::Settings(5) {
                return;
            }
            if matches!(e, InputEvent::PressEnter { .. }) {
                a.save_space_name(w, cx)
            }
            cx.notify()
        })
        .detach();
        self.preferences.name = Some(input);
        self.load("workspace-connections", "workspace/connections", w, cx)
    }
    fn save_space_name(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(field) = &self.preferences.name else {
            return;
        };
        let name = field.read(cx).value().trim().to_string();
        if !name.is_empty() && name != self.space().s("name") {
            self.patch_space(json!({"name":name}), w, cx)
        }
    }
    fn patch_space(&mut self, change: Value, w: &mut Window, cx: &mut Cx) {
        let id = self.prefs.space.clone();
        self.mutate(
            "PATCH",
            format!("spaces/{}", enc(&id)),
            change.clone(),
            w,
            cx,
            move |a, _, w, cx| {
                let Some(s) = a
                    .spaces
                    .as_array_mut()
                    .and_then(|rows| rows.iter_mut().find(|r| r.s("id") == id))
                else {
                    return;
                };
                for name in ["icon", "name"] {
                    if !change[name].is_null() {
                        s[name] = change[name].clone()
                    }
                }
                if change["connections"].is_object() {
                    for service in SERVICES {
                        s[format!("{service}_connections")] = change["connections"][service].clone()
                    }
                }
                if a.prefs.space == id
                    && a.page == Page::Settings(5)
                    && change["name"].is_string()
                    && let Some(field) = &a.preferences.name
                {
                    field.update(cx, |s, cx| s.set_value(change.s("name").to_owned(), w, cx))
                }
            },
        )
    }
    fn space_connections(&self, service: &str) -> Vec<String> {
        let selection = &self.space()[format!("{service}_connections")];
        if selection.is_null() {
            self.data("workspace-connections")[service]
                .items()
                .iter()
                .map(|u| first(u.s("key"), u.s("id")).to_owned())
                .collect()
        } else {
            selection
                .items()
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        }
    }
    fn set_connections(
        &mut self,
        all: bool,
        item: Option<(&str, &str)>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let mut next = json!({});
        let catalog = self.data("workspace-connections");
        if catalog.is_null() || !catalog.s("error").is_empty() {
            return;
        }
        for service in SERVICES {
            let mut ids = self.space_connections(service);
            if let Some((platform, id)) = item.filter(|(p, _)| *p == service) {
                if ids.iter().any(|s| s == id) {
                    ids.retain(|s| s != id)
                } else {
                    ids.push(id.into())
                }
                next[platform] = json!(ids)
            } else if item.is_some() {
                next[service] = self.space()[format!("{service}_connections")].clone()
            } else {
                next[service] = json!((!all).then_some(ids))
            }
        }
        self.patch_space(json!({"connections":next}), w, cx)
    }
    pub(super) fn space_view(&self, cx: &Cx) -> Div {
        let c = self.colors;
        let space = self.space();
        let mut top = row()
            .items_end()
            .gap(px(10.))
            .h(px(48.))
            .flex_none()
            .child(icon_control(
                first(space.s("icon"), "🏝️"),
                tr("chooseIconLabel"),
                self.popup.emoji.is_some(),
                c,
                cx,
                |a, w, cx| {
                    a.open_emoji(a.space().s("icon").into(), w, cx, |a, value, w, cx| {
                        a.patch_space(json!({"icon":value}), w, cx)
                    })
                },
            ));
        if let Some(field) = &self.preferences.name {
            let name = field.read(cx).value();
            top = top
                .child(
                    row()
                        .h(px(48.))
                        .px(px(7.))
                        .flex_1()
                        .rounded(px(12.))
                        .border_1()
                        .bg(c.card.opacity(0.65))
                        .border_color(c.seam)
                        .child(
                            Input::new(field)
                                .appearance(false)
                                .bordered(false)
                                .text_size(ty::ITEM.size())
                                .readonly(self.busy)
                                .flex_1(),
                        ),
                )
                .when(name.trim() != space.s("name"), |v| {
                    v.child(
                        button("save-name", tr("save"), true, c, cx, Self::save_space_name)
                            .h(px(42.))
                            .when(name.trim().is_empty(), |s| s.opacity(0.5)),
                    )
                })
        }
        let all = SERVICES
            .into_iter()
            .all(|k| space[format!("{k}_connections")].is_null());
        let mut options = row()
            .h(px(44.))
            .flex_none()
            .gap(px(4.))
            .bg(rgba(0x8585a60b))
            .border_1()
            .border_color(rgba(0x8585a625))
            .rounded(px(14.))
            .p(px(4.));
        for (key, inherit) in [("allFromUser", true), ("choose", false)] {
            let selected = inherit == all;
            options = options.child(
                action(key, cx, move |a, w, cx| {
                    if !selected {
                        a.set_connections(inherit, None, w, cx)
                    }
                })
                .aria_label(tr(key))
                .aria_selected(selected)
                .h_full()
                .px(px(16.))
                .rounded(px(10.))
                .when(selected, |v| {
                    v.bg(c.card)
                        .shadow_sm()
                        .border_1()
                        .border_color(c.line)
                        .px(px(15.))
                })
                .child(label(
                    tr(key),
                    ty::CAPTION,
                    if selected { c.accent } else { c.text },
                )),
            );
        }
        let mut view = col()
            .flex_none()
            .child(top)
            .child(separator(c).bg(c.seam).mt(px(32.)).mb(px(28.)))
            .child(label(tr("connections"), ty::SECTION, c.text))
            .child(
                row()
                    .flex_wrap()
                    .gap_y(px(8.))
                    .mt(px(24.))
                    .child(options)
                    .child(spacer())
                    .child(connections_link("manageUserConnections", c, cx)),
            );
        let catalog = self.data("workspace-connections");
        if catalog.is_null() {
            return view.child(label(tr("loading"), ty::BODY, c.sub).p(px(16.)));
        }
        if !catalog.s("error").is_empty() {
            return view.child(
                row()
                    .mt(px(14.))
                    .child(label(catalog.s("error").to_owned(), ty::CONTROL, c.red))
                    .child(button("retry", tr("retry"), false, c, cx, |a, w, cx| {
                        a.load("workspace-connections", "workspace/connections", w, cx)
                    })),
            );
        }
        for service in SERVICES {
            let accounts = catalog[service].items();
            let ids = self.space_connections(service);
            let mut list = box_view(c).rounded(px(12.)).px(px(16.)).id(service);
            for (index, row) in accounts.iter().enumerate() {
                let id = first(row.s("key"), row.s("id")).to_string();
                let active = ids.contains(&id);
                list = list.child(
                    setting_row(c)
                        .h(px(68.))
                        .px(px(4.))
                        .gap(px(16.))
                        .when(index > 0, |v| v.border_t_1().border_color(c.line))
                        .child(connections::brand_logo(service, 30., cx))
                        .child(
                            col()
                                .flex_1()
                                .gap(px(4.))
                                .child(row_label(service, row, c))
                                .child(label(tr("fromUser"), ty::CONTROL, c.sub)),
                        )
                        .child(
                            action(id.clone(), cx, move |a, w, cx| {
                                if !all {
                                    a.set_connections(false, Some((service, &id)), w, cx)
                                }
                            })
                            .when(all, |s| s.tab_stop(false).cursor_default().opacity(0.5))
                            .switch_label(account_caption(row), active)
                            .child(toggle(active, c)),
                        ),
                )
            }
            if accounts.is_empty() {
                list = list.child(row().h(px(72.)).px(px(4.)).child(connections_link(
                    "addConnection",
                    c,
                    cx,
                )))
            }
            view = view
                .child(
                    label(
                        if service == "slack" {
                            "Slack".into()
                        } else {
                            tr("feishuAndLark")
                        },
                        ty::SECTION,
                        c.text,
                    )
                    .mt(px(24.))
                    .mb(px(16.)),
                )
                .child(list)
        }
        view
    }
}
