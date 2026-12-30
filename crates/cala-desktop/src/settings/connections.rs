use super::*;
mod bots;
mod menus;
mod routes;
pub(super) use bots::{Avatar, bot_identity, brand_badge};

fn connection_status(text: String, connected: bool, c: Colors) -> Div {
    row()
        .gap(px(6.))
        .when(connected, |v| {
            v.child(div().flex_none().size(px(7.)).rounded_full().bg(c.done))
        })
        .child(label(
            text,
            ty::CONTROL,
            if c.dark { rgb(0xa8aab8).into() } else { c.sub },
        ))
}

#[derive(Default)]
pub(super) struct Connections {
    routes: routes::Routes,
    link_focus: Option<FocusHandle>,
    dialog: Option<Connect>,
    pending_brand: Option<&'static str>,
    collapsed: HashSet<String>,
    profile_attempts: u8,
}
struct Connect {
    account: String,
    personal: bool,
    brand: String,
    path: String,
    draft: bool,
    inputs: Vec<Entity<InputState>>,
    state: Value,
    loading: bool,
    starting: bool,
    key: uuid::Uuid,
}
pub(crate) fn brand_name(brand: &str) -> String {
    if brand == "feishu" {
        tr("feishu")
    } else if brand == "lark" {
        "Lark".to_string()
    } else {
        "Slack".to_string()
    }
}
pub(super) fn brand_logo(service: &str, size: f32, cx: &App) -> impl IntoElement {
    use std::{cell::RefCell, sync::Arc};
    thread_local! {static LOGOS:RefCell<HashMap<&'static str,Arc<RenderImage>>>=RefCell::new(HashMap::new());}
    let (path, format) = match service {
        "slack" => ("slack.svg", ImageFormat::Svg),
        "puffin" => ("puffin.svg", ImageFormat::Svg),
        "puffin-dark" => ("puffin-dark.svg", ImageFormat::Svg),
        "gmail" | "x-mail" => ("gmail.svg", ImageFormat::Svg),
        _ => ("feishu.png", ImageFormat::Png),
    };
    let frame = LOGOS.with_borrow_mut(|logos| {
        logos
            .entry(path)
            .or_insert_with(|| {
                let data = Assets.load(path).unwrap().unwrap();
                if path == "feishu.png" {
                    let src = image::load_from_memory(&data).unwrap().thumbnail(64, 64);
                    setup::texture(src.into_rgba8())
                } else {
                    Image::from_bytes(format, data.into_owned())
                        .to_image_data(cx.svg_renderer())
                        .unwrap()
                }
            })
            .clone()
    });
    img(frame).size(px(size)).flex_none()
}
pub(crate) fn setup_path(service: &str, id: &str, draft: bool) -> String {
    format!(
        "connectors/{service}/setup?{}={}",
        if draft { "draft" } else { "account" },
        enc(id)
    )
}
fn primary_account(catalog: &Value, brand: &str) -> (&'static str, bool) {
    let slot = if brand == "lark" { "lark" } else { "default" };
    let exists = catalog["feishu"].items().iter().any(|v| v.s("id") == slot);
    (slot, exists)
}
fn status(item: &Value, feishu: bool) -> &'static str {
    if feishu {
        match item.s("phase") {
            "connected" => "connected",
            "unknown" | "" => "unknown",
            "starting" | "connecting" | "configure" | "scan" => "connectingLabel",
            "error" => "connectionFailed",
            _ if item.yes("enabled") => "connectionFailed",
            _ => "notConnectedLabel",
        }
    } else {
        let status = &item["status"];
        if status["running"].is_null() {
            "unknown"
        } else if !status.yes("running") {
            "notConnectedLabel"
        } else if status["ready"] == false {
            "connectingLabel"
        } else {
            "connected"
        }
    }
}
impl Cala {
    pub(super) fn connections_data(&mut self, w: &mut Window, cx: &mut Cx) {
        self.preferences.connections.profile_attempts = 0;
        self.preferences
            .connections
            .link_focus
            .get_or_insert_with(|| cx.focus_handle());
        self.load("extensions", &self.setting_path("extensions"), w, cx);
        self.connection_catalog(w, cx)
    }
    pub(crate) fn start_connection(&mut self, brand: &'static str, w: &mut Window, cx: &mut Cx) {
        // An explicit setup needs a fresh catalog, including any read error.
        self.queries.remove("connection-catalog");
        self.go(Page::Settings(2), w, cx);
        self.preferences.connections.pending_brand = Some(brand);
    }
    fn configure_connection(&mut self, brand: &str, account: &str, w: &mut Window, cx: &mut Cx) {
        let mut inputs = Vec::new();
        let slack = brand == "slack";
        let mut id = account.to_owned();
        if slack {
            id = uuid::Uuid::new_v4().to_string();
            for name in ["app_token", "bot_token", "owner_id"] {
                let field = ui::form::entry("", "", name != "owner_id", w, cx);
                ui::form::bind(
                    &field,
                    w,
                    cx,
                    |a, _, _, _| a.error.clear(),
                    |a, _, w, cx| a.submit_slack(w, cx),
                );
                inputs.push(field);
            }
        } else if id.is_empty() {
            let (slot, exists) = primary_account(self.data("connection-catalog"), brand);
            id = if exists {
                format!(
                    "{}{}",
                    if brand == "lark" { "lark-" } else { "" },
                    uuid::Uuid::new_v4()
                )
            } else {
                slot.into()
            }
        }
        let draft = !slack && account.is_empty();
        let path = self.setting_path(&setup_path(
            if slack { "slack" } else { "feishu" },
            &id,
            draft,
        ));
        self.preferences.connections.dialog = Some(Connect {
            account: id,
            personal: false,
            brand: brand.into(),
            path,
            draft,
            inputs,
            state: Value::Null,
            loading: false,
            starting: false,
            key: uuid::Uuid::new_v4(),
        });
        self.show(Panel::Connector, w, cx);
        if slack {
            self.preferences.connections.dialog.as_ref().unwrap().inputs[0]
                .update(cx, |s, cx| s.focus(w, cx))
        } else if self.data("extensions")["feishu"].yes("ready") {
            self.request_scan(true, w, cx)
        }
    }
    fn request_scan(&mut self, start: bool, w: &mut Window, cx: &mut Cx) {
        let Some(d) = self.preferences.connections.dialog.as_mut() else {
            return;
        };
        if d.loading {
            return;
        }
        d.loading = true;
        d.starting = start;
        if start {
            d.state = json!({"phase":"starting"})
        }
        let path = d.path.clone();
        let key = d.key;
        let draft = d.draft;
        let path_for_cancel = path.clone();
        self.job(
            w,
            cx,
            move |core| {
                if start {
                    core.request("POST", &path, json!({}))
                } else {
                    core.get(&path)
                }
            },
            move |a, answer, w, cx| {
                let Some(d) = a
                    .preferences
                    .connections
                    .dialog
                    .as_mut()
                    .filter(|d| d.key == key)
                else {
                    // A cancelled draft's POST can finish after the modal has closed.
                    if start && draft && answer.is_ok() {
                        a.cancel_scan(&path_for_cancel, w, cx)
                    }
                    return;
                };
                d.loading = false;
                d.state =
                    answer.unwrap_or_else(|e| json!({"phase":"error","message":e.to_string()}));
                cx.notify()
            },
        )
    }
    fn cancel_scan(&mut self, path: &str, w: &mut Window, cx: &mut Cx) {
        let path = path.to_string();
        self.job(
            w,
            cx,
            move |core| core.request("DELETE", &path, Value::Null),
            |_, _, _, _| {},
        )
    }
    pub(crate) fn close_connector(&mut self, w: &mut Window, cx: &mut Cx) {
        if let Some(d) = self.preferences.connections.dialog.take() {
            if d.draft && !d.state.is_null() && !(d.loading && d.starting) {
                self.cancel_scan(&d.path, w, cx)
            }
            if d.state.s("phase") == "connected" {
                self.preferences.connections.collapsed.remove("feishu");
                if d.personal {
                    self.connection_catalog(w, cx);
                    self.save_route(&d.account, routes::role_patch(true), w, cx);
                    return;
                }
            }
        }
        self.connection_catalog(w, cx);
    }
    pub(crate) fn poll_connector(&mut self, tick: u32, w: &mut Window, cx: &mut Cx) {
        if let Some(d) = &self.preferences.connections.dialog {
            if !d.inputs.is_empty() || d.loading {
                return;
            }
            if d.state.is_null() {
                if self.data("extensions")["feishu"].yes("ready") {
                    self.request_scan(true, w, cx)
                }
                return;
            }
            match d.state.s("phase") {
                "connected" => self.dismiss(w, cx),
                "idle" | "external" | "error" => (),
                _ => self.request_scan(false, w, cx),
            }
            return;
        }
        if self.host_online() {
            self.poll_personal(w, cx)
        }
        if !tick.is_multiple_of(3) || !self.host_online() {
            return;
        }
        let catalog = self.data("connection-catalog");
        let pending = catalog["feishu"]
            .items()
            .iter()
            .any(|a| a.yes("profile_pending"))
            && self.preferences.connections.profile_attempts < 5;
        let connecting = catalog["feishu"]
            .items()
            .iter()
            .any(|a| a.yes("enabled") && !matches!(a.s("phase"), "connected" | "external"))
            || catalog["slack"]
                .items()
                .iter()
                .any(|a| a["status"].yes("enabled") && !a["status"].yes("ready"));
        if pending || connecting {
            if pending {
                self.preferences.connections.profile_attempts += 1
            }
            self.connection_catalog(w, cx)
        }
    }
    fn submit_slack(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(d) = &self.preferences.connections.dialog else {
            return;
        };
        let vals: Vec<_> = d
            .inputs
            .iter()
            .map(|i| i.read(cx).value().trim().to_string())
            .collect();
        if let Some(i) = vals.iter().position(String::is_empty) {
            d.inputs[i].update(cx, |s, cx| s.focus(w, cx));
            return;
        }
        let path = d.path.clone();
        self.mutate(
            "PUT",
            path.clone(),
            json!({"app_token":vals[0],"bot_token":vals[1],"owner_id":vals[2]}),
            w,
            cx,
            move |a, _, w, cx| {
                a.dismiss(w, cx);
                a.preferences.connections.collapsed.remove("slack");
                a.mutate("POST", path, json!({}), w, cx, |a, _, w, cx| {
                    a.connection_catalog(w, cx)
                })
            },
        )
    }
}

/// Render the modules directly on whole logical pixels. Keep the quiet zone
/// independent of the current theme.
pub(crate) fn qr_image(side: usize, bits: Vec<bool>, desired: usize) -> Div {
    if side == 0 || side * side != bits.len() {
        return div();
    }
    let stride = ((desired + (side + 8) / 2) / (side + 8)).max(2) as f32;
    let mut runs = vec![];
    for (i, line) in bits.chunks_exact(side).enumerate() {
        let mut x = 0;
        while x < side {
            if !line[x] {
                x += 1;
                continue;
            }
            let start = x;
            while x < side && line[x] {
                x += 1
            }
            runs.push((
                point(px((start + 4) as f32 * stride), px((i + 4) as f32 * stride)),
                size(px((x - start) as f32 * stride), px(stride)),
            ))
        }
    }
    div()
        .flex_none()
        .size(px((side + 8) as f32 * stride))
        .bg(gpui::white())
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, w, _| {
                    for (origin, dimensions) in runs {
                        w.paint_quad(fill(
                            Bounds::new(bounds.origin + origin, dimensions),
                            gpui::black(),
                        ))
                    }
                },
            )
            .size_full(),
        )
}
impl Cala {
    pub(crate) fn brand_menu(&self, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let mut view = popup("brands", 150., c)
            .max_w(px(150.))
            .gap_0()
            .p(px(4.))
            .rounded(px(10.))
            .border_color(c.seam);
        for key in ["feishu", "lark"] {
            view = view.child(
                action(key, cx, move |a, w, cx| {
                    a.configure_connection(key, "", w, cx)
                })
                .h(px(38.))
                .gap(px(10.))
                .rounded(px(7.))
                .px(px(10.))
                .hover(move |v| v.bg(c.selected))
                .aria_label(brand_name(key))
                .child(brand_logo("feishu", 18., cx))
                .child(label(brand_name(key), ty::CONTROL, c.text)),
            )
        }
        view
    }
    pub(crate) fn connector_dialog(&self, w: &Window, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let Some(d) = &self.preferences.connections.dialog else {
            return dialog("connect", 464., c);
        };
        let slack = d.brand == "slack";
        let brand = brand_name(&d.brand);
        let mut fields = ui::form::fields("connector-fields", w);
        if slack {
            fields = fields.pt(px(24.)).pb(px(26.));
            for (input, k) in d.inputs.iter().zip(["appToken", "botToken", "memberID"]) {
                fields = fields.child(
                    ui::form::field(k, false, c).child(ui::form::input(input, self.busy, c, w, cx)),
                );
            }
        } else if d.state.is_null() {
            let ext = &self.data("extensions")["feishu"];
            let working = self.preferences.software.running.contains("feishu");
            fields = fields.children(self.software_error("feishu", ext));
            if !self.data("extensions").s("error").is_empty() {
                fields = fields.child(button(
                    "retry",
                    tr("retryCheck"),
                    false,
                    c,
                    cx,
                    Self::connections_data,
                ));
            } else if working || ext.is_null() || ext.yes("ready") || ext.yes("external") {
                fields = fields.child(label(
                    tr(if working {
                        "installing"
                    } else if ext.yes("external") {
                        "feishuExternal"
                    } else {
                        "checking"
                    }),
                    ty::BODY,
                    c.sub,
                ));
            } else {
                fields = fields.child(button("install", tr("install"), true, c, cx, |a, w, cx| {
                    a.change_connector("feishu", true, w, cx)
                }));
            }
        } else {
            let phase = d.state.s("phase");
            let message = tr(match phase {
                "scan" => "feishuScan",
                "starting" => "feishuStarting",
                "configure" => "feishuConfigure",
                "connecting" => "feishuConnecting",
                "external" => "feishuExternal",
                "connected" => "connected",
                _ => "connectingLabel",
            })
            .replace("{brand}", &brand);
            let failed = matches!(phase, "error" | "idle");
            fields = fields.items_center();
            if phase == "scan" {
                fields = fields.child(qr_image(
                    d.state.n("size") as usize,
                    d.state.s("qr").bytes().map(|b| b == b'1').collect(),
                    202,
                ))
            } else if phase == "connected" {
                fields = fields.child(icon("check", 28., c.done))
            }
            if failed {
                fields = fields
                    .child(
                        div()
                            .text_color(c.red)
                            .child(first(d.state.s("message"), &tr("connectionFailed")).to_owned()),
                    )
                    .child(button("retry", tr("retry"), false, c, cx, |a, w, cx| {
                        a.request_scan(true, w, cx)
                    }))
            } else {
                fields = fields.child(div().text_color(c.sub).child(message))
            }
        }
        ui::form::sheet(
            brand_logo(&d.brand, 20., cx),
            tr("nativeFeishu").replace("{brand}", &brand),
            fields,
            &self.error,
            slack.then(|| {
                ui::form::submit_button(
                    tr(if self.busy {
                        "connectingLabel"
                    } else {
                        "connect"
                    }),
                    !self.busy,
                    c,
                    cx,
                    Self::submit_slack,
                )
            }),
            c,
            cx,
        )
    }
}

impl Cala {
    fn slack_row(&self, item: &Value, usable: bool, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let id = item.s("id");
        let service = "slack";
        let state = status(item, false);
        let enabled = item["status"].yes("running") && item["status"].yes("enabled");
        let url = self.setting_path(&setup_path(service, id, false));
        let mut line = setting_row(c)
            .id(format!("connector-{service}-{id}"))
            .gap(px(12.))
            .h(px(68.))
            .border_t_1()
            .border_color(c.seam)
            .child(
                col()
                    .flex_1()
                    .gap(px(4.))
                    .child(label(
                        first(item.s("name"), id).to_owned(),
                        ty::ITEM_ACTION,
                        c.text,
                    ))
                    .child(connection_status(tr(state), state == "connected", c)),
            );
        if enabled && usable {
            let path = url.clone();
            line = line.child(compact_button(
                "disconnect",
                tr("disconnect"),
                c,
                cx,
                move |a, w, cx| {
                    a.mutate("DELETE", path.clone(), Value::Null, w, cx, |a, _, w, cx| {
                        a.connection_catalog(w, cx)
                    })
                },
            ))
        }
        if (!enabled || item.s("phase") == "scan") && usable {
            line = line.child(compact_button(
                "connect",
                tr("connect"),
                c,
                cx,
                move |a, w, cx| {
                    a.mutate("POST", url.clone(), json!({}), w, cx, |a, _, w, cx| {
                        a.connection_catalog(w, cx)
                    })
                },
            ))
        }
        line
    }
    pub(super) fn connections(&self, width: f32, cx: &Cx) -> Div {
        let inner_width = width - 42.;
        let compact = inner_width <= 400.;
        let c = self.colors;
        let catalog = self.data("connection-catalog");
        let extensions = self.data("extensions");
        let mut panel = col().flex_none().gap(px(24.));
        for service in ["feishu", "slack"] {
            let ext = &extensions[service];
            let ready = ext.yes("ready");
            let feishu = service == "feishu";
            let name = tr(if feishu { "feishuAndLark" } else { "Slack" });
            let rows = catalog[service].items();
            let purpose = tr(if feishu {
                "feishuPurpose"
            } else {
                "slackPurpose"
            });
            let open = !self.preferences.connections.collapsed.contains(service);
            let working = self.preferences.software.running.contains(service);
            let mut head = row()
                .h(px(60.))
                .px(px(20.))
                .gap(px(6.))
                .child(
                    action("open", cx, move |a, _, _| {
                        if a.data("connection-catalog")[service].items().is_empty() {
                            return;
                        }
                        let set = &mut a.preferences.connections.collapsed;
                        if !set.remove(service) {
                            set.insert(service.into());
                        }
                    })
                    .gap(px(10.))
                    .h_full()
                    .child(brand_logo(service, 24., cx))
                    .child(label(name.clone(), ty::DETAIL_TITLE, c.text))
                    .when(rows.is_empty(), |v| v.tab_stop(false).cursor_default())
                    .when(!rows.is_empty(), |v| {
                        v.child(icon(
                            if open {
                                "chevron-down"
                            } else {
                                "chevron-right"
                            },
                            14.,
                            c.sub,
                        ))
                        .when(!open, |v| {
                            v.child(label(rows.len().to_string(), ty::CONTROL, c.sub))
                        })
                    }),
                )
                .child(div().ml(px(-4.)).child(self.software_info(
                    service,
                    purpose,
                    String::new(),
                    cx,
                )))
                .child(spacer());
            if !extensions.s("error").is_empty() {
                head = head.child(button(
                    "retry",
                    tr("retryCheck"),
                    false,
                    c,
                    cx,
                    Self::connections_data,
                ))
            } else if working || ext.is_null() || ext.yes("external") {
                head = head.child(label(
                    tr(if working {
                        "installing"
                    } else if ext.yes("external") {
                        "systemManaged"
                    } else {
                        "checking"
                    }),
                    ty::BODY,
                    c.sub,
                ))
            } else {
                if !ready {
                    head = head.child(
                        compact_button("install", tr("install"), c, cx, move |a, w, cx| {
                            a.change_connector(service, true, w, cx)
                        })
                        .min_w(px(98.))
                        .flex_row_reverse()
                        .child(icon("download", 14., c.text)),
                    )
                } else if !catalog.is_null() {
                    head = head.child(
                        compact_action(
                            trigger("add", cx, move |a, w, cx| {
                                if feishu {
                                    a.show(Panel::Brand, w, cx)
                                } else {
                                    a.configure_connection("slack", "", w, cx)
                                }
                            }),
                            c,
                        )
                        .aria_label(format!("{} · {name}", tr("addRobot")))
                        .when(compact, |v| v.w(px(32.)).px_0())
                        .mr(px(10.))
                        .when(feishu && self.panel == Some(Panel::Brand), |v| {
                            v.bg(c.selected)
                        })
                        .child(icon("plus", 15., c.text))
                        .when(!compact, |v| {
                            v.min_w(px(110.))
                                .child(label(tr("addRobot"), ty::CONTROL_VALUE, c.text))
                                .when(feishu, |v| v.child(icon("chevron-down", 14., c.text)))
                        }),
                    )
                }
                if ext.yes("installed") {
                    head = head.child(
                        trigger("uninstall", cx, move |a, w, cx| {
                            a.show(Panel::Uninstall(service), w, cx)
                        })
                        .size(px(32.))
                        .justify_center()
                        .rounded(px(8.))
                        .ml(px(10.))
                        .mr(px(-6.))
                        .child(
                            div()
                                .absolute()
                                .left(px(-10.))
                                .w(px(1.))
                                .h(px(19.))
                                .bg(c.seam),
                        )
                        .hover(move |v| v.bg(c.red.opacity(0.09)))
                        .when(self.panel == Some(Panel::Uninstall(service)), |v| {
                            v.bg(c.red.opacity(0.09))
                        })
                        .child(icon(
                            "trash",
                            16.,
                            if self.panel == Some(Panel::Uninstall(service)) {
                                c.red
                            } else {
                                c.sub
                            },
                        ))
                        .tool_label(Self::uninstall_label(service)),
                    )
                }
            }
            let mut card = box_view(c)
                .rounded(px(12.))
                .when(!c.dark, |v| v.shadow_sm())
                .id(service)
                .child(head)
                .children(self.software_error(service, ext));
            if open {
                let usable = ready && !working;
                if feishu {
                    if !rows.is_empty() || usable && !catalog.is_null() {
                        card = card.child(self.bot_sections(rows, usable, inner_width, cx));
                    }
                } else {
                    card = card.children(rows.iter().map(|a| self.slack_row(a, usable, cx)))
                }
            }
            panel = panel.child(card)
        }
        if !catalog.s("error").is_empty() {
            panel = panel.child(label(catalog.s("error").to_string(), ty::BODY, c.red))
        }
        panel
    }
}
