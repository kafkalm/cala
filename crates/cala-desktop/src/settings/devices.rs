use super::*;

#[derive(Default)]
pub(super) struct Devices {
    pub scroll: ScrollHandle,
    pub selected: String,
    info: HashSet<String>,
    since: Option<std::time::Instant>,
    folder: Option<Entity<InputState>>,
    pending: bool,
    pub(super) reading_routes: bool,
    saving_awake: Option<bool>,
    retry_awake: Option<bool>,
}

#[derive(Default, Clone)]
struct Peer {
    id: String,
    name: String,
    state: String,
    model: String,
    grant: String,
    outgoing: bool,
    grants: Vec<String>,
    mesh: bool,
}
impl Peer {
    fn can_manage(&self) -> bool {
        self.outgoing && self.state == "online"
    }
}
fn relations(peers: &Value, devices: &Value) -> Vec<Peer> {
    let mut result: Vec<_> = peers["peers"]
        .items()
        .iter()
        .map(|p| Peer {
            id: p.s("host_id").into(),
            name: p.s("name").into(),
            state: p.s("state").into(),
            grant: p.s("device_id").into(),
            outgoing: true,
            mesh: true,
            ..Default::default()
        })
        .collect();
    for d in devices["devices"].items() {
        let id = if d.s("host_id").is_empty() {
            format!("grant:{}", d.s("id"))
        } else {
            d.s("host_id").to_string()
        };
        let i = result.iter().position(|p| p.id == id).unwrap_or_else(|| {
            result.push(Peer {
                id,
                name: d.s("name").into(),
                model: d.s("mobile_model").into(),
                state: if d.yes("online") { "online" } else { "unknown" }.into(),
                mesh: true,
                ..Default::default()
            });
            result.len() - 1
        });
        result[i].grants.push(d.s("id").into());
        result[i].mesh &= d.yes("mesh");
    }
    result
}
pub(super) fn small_button(
    id: &'static str,
    key: &str,
    symbol: &str,
    c: Colors,
    cx: &Cx,
    click: impl Fn(&mut Cala, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    action(id, cx, click)
        .aria_label(tr(key))
        .h(px(32.))
        .rounded(px(8.))
        .gap(px(6.))
        .px(px(10.))
        .bg(c.card)
        .border_1()
        .border_color(c.seam)
        .hover(move |s| s.bg(c.weak))
        .child(icon(symbol, 15., c.text))
        .child(label(tr(key), ty::BUTTON, c.text))
}
impl Cala {
    pub(super) fn devices_state(&self, s: &mut Value, cx: &App) {
        let rows = self.relations();
        s["devices"] = json!(rows.len());
        s["receiving"] = json!(rows.iter().filter(|r| !r.grants.is_empty()).count());
        s["outgoing"] = json!(rows.iter().filter(|r| r.outgoing).count());
        s["mesh"] = json!(
            rows.iter()
                .filter(|p| p.mesh && !p.grants.is_empty())
                .count()
        );
        s["revoke"] = json!(matches!(
            self.preferences.confirmation,
            Some((ConfirmTarget::Access(_), _))
        ));
        s["selected_peer"] = json!(!self.preferences.devices.selected.is_empty());
        s["device_scroll"] = json!(f32::from(self.preferences.devices.scroll.offset().y) as i32);
        s["folder"] = json!(self.preferences.devices.folder.is_some());
        self.access_state(s, cx);
        self.worktree_state(s);
    }
    fn relations(&self) -> Vec<Peer> {
        relations(self.data("peers"), self.data("devices"))
    }
    fn current_peer(&self) -> Option<Peer> {
        self.relations()
            .into_iter()
            .find(|p| p.id == self.preferences.devices.selected)
    }
    pub(super) fn reset_devices(&mut self) {
        self.preferences.devices = Devices::default();
        self.preferences.access = Default::default();
        self.preferences.worktree = Default::default();
        self.queries.remove_where(|k| {
            k.starts_with("device-info:")
                || matches!(
                    k,
                    "device-projects" | "device-list" | "device-awake" | "pairing"
                )
        });
    }
    pub(super) fn devices_data(&mut self, w: &mut Window, cx: &mut Cx) {
        self.preferences.devices.since = Some(std::time::Instant::now());
        self.preferences.devices.info.clear();
        self.device_refresh(w, cx);
        self.read_routes(w, cx);
        if self.preferences.devices.selected.is_empty()
            || self.current_peer().is_some_and(|p| p.can_manage())
        {
            self.device_details(w, cx)
        }
    }
    pub(super) fn device_refresh(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.preferences.devices.pending || self.preferences.devices.saving_awake.is_some() {
            return;
        }
        self.preferences.devices.pending = true;
        self.latest_job(
            "device-list",
            w,
            cx,
            |core| Ok((core.get("peers")?, core.get("devices")?)),
            |a, res, w, cx| {
                if a.page != Page::Settings(3) {
                    return;
                }
                a.preferences.devices.pending = false;
                let (peers, grants) = match res {
                    Ok(v) => v,
                    Err(e) => {
                        a.error = e.to_string();
                        cx.notify();
                        return;
                    }
                };
                let changed = &peers != a.data("peers") || &grants != a.data("devices");
                a.queries.insert("peers".into(), peers);
                a.queries.insert("devices".into(), grants);
                let rows = a.relations();
                for id in std::iter::once("").chain(
                    rows.iter()
                        .filter(|p| p.can_manage())
                        .map(|p| p.id.as_str()),
                ) {
                    if a.preferences.devices.info.insert(id.to_string()) {
                        a.load(
                            &format!("device-info:{id}"),
                            &routed(id, "device/info"),
                            w,
                            cx,
                        );
                    }
                }
                let id = &a.preferences.devices.selected;
                if !id.is_empty() {
                    let next = rows.iter().find(|p| &p.id == id);
                    if next.is_none() {
                        a.select_device("", w, cx)
                    } else if next.is_some_and(|p| p.can_manage())
                        == a.preferences_host().is_empty()
                    {
                        let key = id.clone();
                        a.select_device(&key, w, cx)
                    }
                }
                if changed {
                    cx.notify()
                }
            },
        );
    }
    pub(crate) fn poll_devices(&mut self, tick: u32, w: &mut Window, cx: &mut Cx) {
        if self.busy {
            return;
        }
        self.poll_access(tick, w, cx);
        let connecting = self.data("peers")["peers"]
            .items()
            .iter()
            .any(|p| p.s("state") == "connecting");
        if tick.is_multiple_of(if connecting { 2 } else { 7 }) {
            self.device_refresh(w, cx);
        }
        if tick.is_multiple_of(7)
            && self.preferences.devices.selected.is_empty()
            && !self.preferences.devices.reading_routes
            && self.panel != Some(Panel::Access)
            && (self.data("routes")["relay"].is_object()
                || !self.data("routes").s("error").is_empty())
        {
            self.read_routes(w, cx)
        }
    }
    pub(super) fn select_device(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        if self.busy {
            return;
        }
        self.preferences.devices.folder = None;
        self.preferences.devices.selected = id.into();
        self.preferences.worktree = Default::default();
        self.queries.remove("device-projects");
        let online = self.current_peer().is_some_and(|p| p.can_manage());
        self.reset_host(if online { id } else { "" });
        if id.is_empty() || online {
            self.device_details(w, cx)
        }
        cx.notify();
    }
    fn save_awake(&mut self, enabled: bool, w: &mut Window, cx: &mut Cx) {
        let devices = &mut self.preferences.devices;
        if self.busy || devices.saving_awake.is_some() || !devices.selected.is_empty() {
            return;
        }
        devices.saving_awake = Some(enabled);
        devices.retry_awake = None;
        // A refresh started before the PUT must not restore the previous switch.
        self.queries.remove("device-list");
        devices.pending = false;
        cx.notify();
        self.latest_job(
            "device-awake",
            w,
            cx,
            move |core| core.request("PUT", "device/keep-awake", json!({"enabled":enabled})),
            move |a, res, _, cx| {
                a.preferences.devices.saving_awake = None;
                match res {
                    Ok(value) => a.queries.get_or_default("devices")["keep_awake"] = value,
                    Err(_) => a.preferences.devices.retry_awake = Some(enabled),
                }
                cx.notify()
            },
        );
    }
    pub(super) fn keep_awake_row(&self, cx: &Cx) -> Option<Div> {
        let devices = &self.preferences.devices;
        let state = &self.data("devices")["keep_awake"];
        if !devices.selected.is_empty() {
            return None;
        }
        let enabled = state["enabled"].as_bool()?;
        let checked = devices.saving_awake.unwrap_or(enabled);
        let retry = devices.retry_awake.filter(|&target| target != enabled);
        let busy = self.busy || devices.saving_awake.is_some();
        let c = self.colors;
        let mut line = row()
            .min_h(px(52.))
            .px(px(4.))
            .gap(px(4.))
            .child(label(tr("keepAwake"), ty::ACTION, c.text))
            .child(self.awake_button(cx))
            .child(spacer());
        if !busy && (retry.is_some() || state.yes("failed")) {
            line = line
                .child(label(
                    tr(if retry.is_some() {
                        "keepAwakeSaveFailed"
                    } else {
                        "keepAwakeFailed"
                    }),
                    ty::CONTROL,
                    c.red,
                ))
                .child(button(
                    "retry-awake",
                    tr("retry"),
                    false,
                    c,
                    cx,
                    move |a, w, cx| a.save_awake(retry.unwrap_or(enabled), w, cx),
                ));
        }
        Some(
            line.child(
                action("keep-awake", cx, move |a, w, cx| {
                    a.save_awake(!checked, w, cx)
                })
                .switch_label(tr("keepAwake"), checked)
                .when(busy, |v| v.opacity(0.55).tab_stop(false).cursor_default())
                .child(toggle(checked, c)),
            ),
        )
    }
    pub(super) fn device_tools(&mut self, w: &mut Window, cx: &mut Cx) {
        self.load("git", &self.setting_path("git"), w, cx);
        self.load("git-versions", &self.setting_path("git/versions"), w, cx);
        self.driver_data(w, cx)
    }
    fn device_details(&mut self, w: &mut Window, cx: &mut Cx) {
        self.device_tools(w, cx);
        self.worktree_data(w, cx);
        if !self.preferences_host().is_empty() {
            self.load(
                "device-projects",
                &self.setting_path(&format!(
                    "spaces/{}/snapshot?projects_only=true",
                    enc(&self.prefs.space)
                )),
                w,
                cx,
            )
        }
    }
    pub(super) fn device_actions(&self, cx: &Cx) -> Div {
        let c = self.colors;
        row()
            .gap(px(8.))
            .child(
                tool("refresh", "refresh-cw", c, cx, Self::devices_data)
                    .tool_label(tr("refreshDevices"))
                    .size(px(32.))
                    .border_1()
                    .border_color(c.seam)
                    .bg(c.card),
            )
            .when(self.preferences.devices.selected.is_empty(), |v| {
                v.child(small_button(
                    "invite",
                    "pairingCode",
                    "key-round",
                    c,
                    cx,
                    Self::open_invite,
                ))
            })
            .child(small_button(
                "connect",
                "addDevice",
                "plus",
                c,
                cx,
                Self::open_pair,
            ))
    }
    pub(super) fn devices_view(&self, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let rows = self.relations();
        let selected = rows
            .iter()
            .find(|p| p.id == self.preferences.devices.selected);
        let mut view = col()
            .gap(px(24.))
            .flex_none()
            .child(self.devices_map(&rows, w, cx));
        if let Some(peer) = selected {
            view = view.child(self.peer_view(peer, cx));
            if !peer.can_manage() {
                return view;
            }
        } else {
            view = view.child(self.external_routes(cx))
        }
        view.child(
            col()
                .flex_none()
                .gap(px(16.))
                .child(label(tr("developerTools"), ty::SECTION, c.text))
                .child(
                    box_view(c)
                        .px(px(16.))
                        .child(self.software_tools(false, cx)),
                ),
        )
        .child(self.worktree_settings(cx))
    }
    fn update_access(
        &mut self,
        peer: Peer,
        mesh: Option<bool>,
        outgoing: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error.clear();
        self.job(
            w,
            cx,
            move |core| {
                if outgoing {
                    let mut url = format!("peers/{}", enc(&peer.id));
                    if !peer.grant.is_empty() {
                        url += &format!("?grant_id={}", enc(&peer.grant))
                    }
                    core.request("DELETE", &url, Value::Null)?;
                } else {
                    for id in peer.grants {
                        let url = format!("devices/{}", enc(&id));
                        if let Some(allow) = mesh {
                            core.request("PUT", &format!("{url}/mesh"), json!({"mesh":allow}))?;
                        } else {
                            core.request("DELETE", &url, Value::Null)?;
                        }
                    }
                }
                Ok(())
            },
            move |a, result, w, cx| {
                a.busy = false;
                if let Err(e) = result {
                    a.error = e.to_string()
                } else if mesh.is_none() {
                    a.select_device("", w, cx)
                }
                a.device_refresh(w, cx);
                a.poll_board(true, w, cx);
                cx.notify()
            },
        );
    }
    fn peer_view(&self, p: &Peer, cx: &Cx) -> Div {
        let c = self.colors;
        let name = row()
            .flex_grow(1.)
            .flex_basis(px(85.))
            .gap(px(10.))
            .child(icon("monitor", 24., c.text))
            .child(label(p.name.clone(), ty::PROMPT, c.text).whitespace_normal());
        let mut top = row()
            .gap(px(8.))
            .justify_end()
            .flex_wrap()
            .flex_none()
            .max_w_full();
        if !p.grants.is_empty() {
            let mesh = p.mesh;
            top = top.child(
                row()
                    .gap(px(12.))
                    .h(px(44.))
                    .child(label(tr("calaMesh"), ty::BODY, c.text))
                    .child(self.mesh_button(cx).ml(px(-10.)).mr(px(-8.)))
                    .child(
                        action("mesh", cx, move |a, w, cx| {
                            if let Some(p) = a.current_peer() {
                                a.update_access(p, Some(!mesh), false, w, cx)
                            }
                        })
                        .switch_label(tr("calaMesh"), mesh)
                        .child(toggle(mesh, c)),
                    ),
            );
        }
        if p.can_manage() {
            top = top.child(
                button(
                    "allow",
                    tr("inviteNewDevice"),
                    false,
                    c,
                    cx,
                    Self::open_invite,
                )
                .px(px(10.)),
            )
        }
        for (visible, outgoing, key) in [
            (p.outgoing, true, "unpairFromDevice"),
            (!p.grants.is_empty(), false, "revokeAccess"),
        ] {
            if !visible {
                continue;
            }
            if let Some(trigger) = self.confirmation(&ConfirmTarget::Access(outgoing)) {
                let label = format!("{} · {}", tr(key), p.name);
                top = top.child(
                    self.confirm_actions(key, trigger, label, cx, move |a, w, cx| {
                        if let Some(p) = a.current_peer() {
                            a.update_access(p, None, outgoing, w, cx)
                        }
                    }),
                );
            } else {
                top = top.child(
                    action(key, cx, move |a, w, cx| {
                        a.ask_remove(ConfirmTarget::Access(outgoing), w, cx)
                    })
                    .aria_label(tr(key))
                    .h(px(32.))
                    .px(px(10.))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(c.red.opacity(0.45))
                    .hover(move |s| s.bg(c.red.opacity(0.08)))
                    .child(label(tr(key), ty::CONTROL_ACTION, c.red)),
                )
            }
        }
        let card = col()
            .flex_none()
            .p(px(16.))
            .px(px(20.))
            .border_1()
            .border_color(c.seam)
            .rounded(px(18.))
            .bg(c.card)
            .child(row().flex_wrap().gap(px(12.)).child(name).child(top));
        if !p.can_manage() {
            return card;
        }
        let mut v = col()
            .mt(px(12.))
            .border_t_1()
            .border_color(c.seam)
            .flex_none();
        let projects = self.data("device-projects");
        for project in projects["projects"].items().iter().filter(|p| {
            p.s("space_id") == self.prefs.space && !p.s("id").starts_with("inspiration")
        }) {
            let id = forms::qualified(&p.id, project.s("id"));
            v = v.child(
                action(id.clone(), cx, move |a, w, cx| a.project(&id, w, cx))
                    .gap(px(12.))
                    .h(px(60.))
                    .bg(c.card)
                    .hover(move |s| s.bg(c.weak))
                    .child(icon("folder-open", 20., c.sub))
                    .child(
                        col()
                            .flex_1()
                            .child(label(
                                project.s("name").to_string(),
                                ty::ITEM_ACTION,
                                c.text,
                            ))
                            .child(label(project.s("workdir").to_string(), ty::CONTROL, c.sub)),
                    )
                    .child(icon("arrow-right", 16., c.sub)),
            )
        }
        if !projects.s("error").is_empty() {
            v = v.child(
                row()
                    .gap(px(10.))
                    .child(label(projects.s("error").to_string(), ty::BODY, c.red))
                    .child(button(
                        "retry",
                        tr("retry"),
                        false,
                        c,
                        cx,
                        Self::device_details,
                    )),
            )
        }
        let projects_view = if let Some(input) = &self.preferences.devices.folder {
            let empty = input.read(cx).value().trim().is_empty();
            v.child(field("remoteFolder", Input::new(input), c)).child(
                row()
                    .gap(px(10.))
                    .child(
                        button(
                            "open",
                            tr("openProject"),
                            true,
                            c,
                            cx,
                            Self::open_device_folder,
                        )
                        .when(empty, |s| s.opacity(0.5)),
                    )
                    .child(button(
                        "cancel",
                        tr("cancelEdit"),
                        false,
                        c,
                        cx,
                        |a, _, _| a.preferences.devices.folder = None,
                    )),
            )
        } else if !projects.is_null() {
            v.child(
                action("remote-folder", cx, |a, w, cx| {
                    let input =
                        cx.new(|cx| InputState::new(w, cx).placeholder("/home/user/project"));
                    cx.subscribe_in(&input, w, |a, _, ev: &InputEvent, w, cx| {
                        if matches!(ev, InputEvent::PressEnter { .. }) {
                            a.open_device_folder(w, cx)
                        }
                        cx.notify()
                    })
                    .detach();
                    input.update(cx, |s, cx| s.focus(w, cx));
                    a.preferences.devices.folder = Some(input)
                })
                .aria_label(tr("openRemoteFolder"))
                .gap(px(12.))
                .h(px(40.))
                .w_full()
                .when(!projects["projects"].items().is_empty(), |v| {
                    v.border_t_1().border_color(c.seam)
                })
                .hover(move |s| s.bg(c.selected))
                .child(icon("plus", 16., c.sub))
                .child(label(tr("openRemoteFolder"), ty::CONTROL_ACTION, c.sub)),
            )
        } else {
            v.child(label(tr("loading"), ty::BODY, c.sub).py(px(16.)))
        };
        card.child(projects_view)
    }
    fn open_device_folder(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(input) = self.preferences.devices.folder.as_ref() else {
            return;
        };
        let path = input.read(cx).value().trim().to_string();
        if path.is_empty() {
            return;
        }
        let host = self.preferences_host().to_owned();
        let name = path
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| tr("project"));
        self.mutate(
            "POST",
            self.setting_path("projects"),
            json!({"workdir":path,"name":name,"space_id":self.prefs.space}),
            w,
            cx,
            move |a, p, w, cx| a.project(&forms::qualified(&host, p.s("id")), w, cx),
        )
    }
}

struct Layout {
    h: f32,
    compact: bool,
    origin: Point<f32>,
    destinations: Vec<Point<f32>>,
}
fn arrange(width: f32, n: usize) -> Layout {
    let compact = width < 480.;
    let columns = if compact {
        n.clamp(1, 2)
    } else if width > 620. && n > 2 {
        2
    } else {
        1
    };
    let rows = n.div_ceil(columns) as f32;
    let h = if compact {
        (178. + rows * 172.).max(320.)
    } else {
        (rows * 152. + 32.).max(304.)
    };
    let origin = if n == 0 {
        point(width / 2., h / 2. - 21.)
    } else if compact {
        point(width / 2., 75.)
    } else {
        point(width * 0.2, h / 2. - 25.)
    };
    let destinations = (0..n)
        .map(|i| {
            let row = (i / columns) as f32;
            let second = i % columns == 1;
            if compact {
                point(
                    width
                        * if columns == 1 {
                            0.5
                        } else if second {
                            0.75
                        } else {
                            0.25
                        },
                    223. + row * 172.,
                )
            } else {
                point(
                    width
                        * if columns == 1 {
                            0.76
                        } else if second {
                            0.84
                        } else {
                            0.57
                        },
                    (row + 0.5) * (h - 24.) / rows - 12. + if second { 18. } else { 0. },
                )
            }
        })
        .collect();
    Layout {
        h,
        compact,
        origin,
        destinations,
    }
}
fn disc(w: &mut Window, center: Point<Pixels>, r: f32, color: Hsla) {
    w.paint_quad(
        fill(
            Bounds::new(center - point(px(r), px(r)), size(px(2. * r), px(2. * r))),
            color,
        )
        .corner_radii(px(r)),
    );
}
const FIBER_DOTS: [(f32, f32, u32); 5] = [
    (20.5, 0.85, 0x4071da),
    (15.5, 1.1, 0x438fe1),
    (10.5, 1.4, 0x36add0),
    (5.5, 1.75, 0x1fb5be),
    (0., 2.15, 0x11a9ae),
];

/// Same 260-wide viewBox as the two diagrams in PairingMode.
pub(super) fn control_flow(mesh: bool, c: Colors, since: std::time::Instant) -> Div {
    let top = if mesh { 0. } else { 37. };
    let diagram = canvas(
        |_, _, _| (),
        move |b, _, w, cx| {
            let color = Hsla::from(rgb(if c.dark { 0x62ded3 } else { 0x087e86 }));
            let place = |p: Point<f32>| b.origin + point(px(p.x), px(p.y - top));
            let motion = !cx.reduce_motion();
            let mut send =
                |from: Point<f32>, ctrl: Point<f32>, to: Point<f32>, target: f32, delay: f32| {
                    let mut path = PathBuilder::stroke(px(1.5));
                    path.move_to(place(from));
                    path.curve_to(place(to), place(ctrl));
                    let v = to - ctrl;
                    let unit = v * (1. / v.x.hypot(v.y));
                    let normal = point(-unit.y, unit.x) * 3.5;
                    let base = to - unit * 4.;
                    path.move_to(place(base + normal));
                    path.line_to(place(to));
                    path.line_to(place(base - normal));
                    if let Ok(path) = path.build() {
                        w.paint_path(path, color.opacity(0.46));
                    }
                    let elapsed = since.elapsed().as_secs_f32() - delay;
                    if !motion || elapsed < 0. {
                        return;
                    }
                    let t = (elapsed / 3.6).fract();
                    if t < 0.28 {
                        let alpha = (t.min(0.28 - t) / 0.06).min(1.);
                        let delta = to - from;
                        let length = delta.x.hypot(delta.y);
                        let u = t / 0.28;
                        let tangent = (ctrl - from) * (2. * (1. - u)) + (to - ctrl) * (2. * u);
                        let head =
                            from * (1. - u).powi(2) + ctrl * (2. * (1. - u) * u) + to * u.powi(2);
                        for (dx, r, tint) in FIBER_DOTS {
                            disc(
                                w,
                                place(head - tangent * (dx * 1.35 / length)),
                                r * 1.35,
                                Hsla::from(rgb(tint)).opacity(alpha),
                            );
                        }
                    }
                    if (0.22..0.4).contains(&t) {
                        let alpha = ((t - 0.22) / 0.06).min((0.4 - t) / 0.12) * 0.4;
                        let r = 30. * (0.68 + 0.67 * (1. - ((0.4 - t) / 0.18).powi(2)));
                        for i in 0..8 {
                            disc(
                                w,
                                place(point(target, 62.)),
                                r * (1. - i as f32 / 16.),
                                color.opacity(alpha / 8.),
                            );
                        }
                    }
                };
            if mesh {
                send(point(110., 20.), point(77., 20.), point(51., 38.), 40., 0.);
                send(
                    point(150., 20.),
                    point(183., 20.),
                    point(209., 38.),
                    220.,
                    0.,
                );
                send(
                    point(76., 56.),
                    point(130., 56.),
                    point(184., 56.),
                    220.,
                    1.2,
                );
                send(
                    point(184., 68.),
                    point(130., 68.),
                    point(76., 68.),
                    40.,
                    2.4,
                );
            } else {
                send(
                    point(76., 62.),
                    point(130., 62.),
                    point(184., 62.),
                    220.,
                    0.,
                );
            }
            if motion && w.is_window_active() && w.is_visible() {
                w.request_animation_frame()
            }
        },
    )
    .absolute()
    .inset_0();
    let device = |kind: &str, x: f32, y: f32, scale: f32| {
        img(format!("device/{kind}.svg"))
            .absolute()
            .left(px(x))
            .top(px(y - top))
            .w(px(160. * scale))
            .h(px(126. * scale))
    };
    div()
        .relative()
        .flex_none()
        .w(px(260.))
        .h(px(86. - top))
        .mt(px(4.))
        .mb(px(8.))
        .mx_auto()
        .child(diagram)
        .child(device("laptop", 0., 28., 0.5))
        .child(device("desktop", 178., 28., 0.5))
        .child(if mesh {
            device("phone", 98., -3., 0.4)
        } else {
            device("phone", -2., 50., 0.32)
        })
}

fn pulse(
    w: &mut Window,
    b: Bounds<Pixels>,
    origin: Point<f32>,
    end: Point<f32>,
    p: &Peer,
    compact: bool,
    time: Option<f32>,
) {
    let side = if end.x < origin.x { -1. } else { 1. };
    let start = point(origin.x + side * 36., origin.y);
    let end = point(
        end.x - if compact { 0. } else { 36. },
        end.y - if compact { 34. } else { 0. },
    );
    let reach = (end.x - start.x) * 0.42;
    let lift = (12. - (end.y - start.y).abs() * 0.4).max(0.);
    let a = if compact {
        point(start.x + 48. * side, start.y + 12.)
    } else {
        point(start.x + reach, start.y - lift)
    };
    let z = if compact {
        point(end.x, end.y - 56.)
    } else {
        point(end.x - reach, end.y - lift)
    };
    let place = |p: Point<f32>| b.origin + point(px(p.x), px(p.y));
    let mut line = PathBuilder::stroke(px(1.));
    let connected = p.state == "online";
    if !connected && p.state != "unknown" {
        line = line.dash_array(&[px(1.6), px(5.)])
    }
    let color = Hsla::from(rgb(if connected { 0x53a9a5 } else { 0x909bac }));
    line.move_to(place(start));
    line.cubic_bezier_to(place(end), place(a), place(z));
    if let Ok(path) = line.build() {
        w.paint_path(path, color.opacity(0.72))
    }
    let length = (end.x - start.x).hypot(end.y - start.y).max(1.);
    for incoming in [false, true] {
        if incoming && p.grants.is_empty() || !incoming && !p.outgoing {
            continue;
        }
        let at = if connected && let Some(t) = time {
            if incoming {
                1. - ((t + 2.9) / 4.).fract()
            } else {
                ((t + 0.95) / 4.).fract()
            }
        } else if p.grants.is_empty() || !p.outgoing {
            0.5
        } else if incoming {
            0.33
        } else {
            0.67
        };
        for (dx, r, col) in FIBER_DOTS {
            let t = at + if incoming { dx / length } else { -dx / length };
            if !(0.0..=1.).contains(&t) {
                continue;
            }
            let u = 1. - t;
            let center = place(
                start * (u * u * u)
                    + a * (3. * u * u * t)
                    + z * (3. * u * t * t)
                    + end * (t * t * t),
            );
            disc(
                w,
                center,
                r,
                if connected {
                    Hsla::from(rgb(col))
                } else {
                    color
                },
            );
        }
    }
}
fn waves(b: Bounds<Pixels>, secs: f32, dark: bool, w: &mut Window) {
    let width = f32::from(b.size.width);
    let h = f32::from(b.size.height);
    let teal = Hsla::from(rgb(0x72b6bb));
    for counter in [false, true] {
        let phase = if counter {
            (0.9 - secs / 39.).rem_euclid(1.)
        } else {
            (secs / 28.).fract()
        };
        let opacity = if counter { 0.55 } else { 1. } * if dark { 0.6 } else { 1. };
        let place = |x: f32, y: f32| {
            b.origin
                + point(
                    px(width * (x / 600. - phase)),
                    px(h * if counter { 1. - y / 400. } else { y / 400. }),
                )
        };
        for (base, depth, fill) in [
            (70., 62., false),
            (88., 62., false),
            (304., 56., false),
            (304., 56., true),
        ] {
            let mut path = if fill {
                PathBuilder::fill()
            } else {
                PathBuilder::stroke(px(0.7))
            };
            path.move_to(place(0., base));
            for i in 0..4 {
                let x = i as f32 * 300.;
                path.curve_to(
                    place(x + 300., base),
                    place(x + 150., base + if i % 2 == 0 { -depth } else { depth }),
                );
            }
            if fill {
                path.line_to(place(1200., 400.));
                path.line_to(place(0., 400.));
                path.close()
            }
            if let Ok(path) = path.build() {
                w.paint_path(
                    path,
                    teal.opacity(opacity * if fill { 0.035 } else { 0.13 }),
                )
            }
        }
    }
}
fn glyph<'a>(info: &'a Value, peer: Option<&Peer>) -> &'a str {
    if info
        .s("model")
        .to_lowercase()
        .replace(' ', "")
        .contains("macstudio")
    {
        return "studio";
    }
    if !info.s("kind").is_empty() {
        return info.s("kind");
    }
    if let Some(p) = peer.filter(|p| !p.outgoing) {
        return match first(&p.model, &p.name)
            .trim()
            .to_lowercase()
            .trim_start_matches("cala ")
        {
            "iphone" => "phone",
            "iphone duo" => "duo",
            "ipad" => "ipad",
            "android" | "android phone" => "android",
            _ => "generic",
        };
    }
    "generic"
}
impl Cala {
    fn devices_map(&self, peers: &[Peer], w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let width = self.settings_content_width(w, cx) - 2.;
        let layout = arrange(width, peers.len());
        let mut area = div().w_full().relative().flex_none().h(px(layout.h));
        let elapsed = self.preferences.devices.since;
        let rows = peers.to_vec();
        for (peer, loc) in std::iter::once((None, layout.origin)).chain(
            peers
                .iter()
                .map(Some)
                .zip(layout.destinations.iter().copied()),
        ) {
            let id = peer.map_or("", |p| &p.id).to_string();
            let info = self.data(&format!("device-info:{id}"));
            let kind = glyph(info, peer);
            let model = first(
                info.s("model"),
                match info.s("platform") {
                    "macos" => "Mac",
                    "linux" => "Linux",
                    "windows" => "Windows",
                    _ => "",
                },
            );
            let name = peer.map_or_else(|| tr("thisDevice"), |p| p.name.clone());
            let selected = id == self.preferences.devices.selected;
            let narrow = width <= 380.;
            let mut node = action(format!("device:{id}"), cx, move |a, w, cx| {
                a.select_device(&id, w, cx)
            })
            .absolute()
            .left(px(loc.x - if narrow { 67. } else { 75. }))
            .top(px(loc.y - 62.))
            .w(px(if narrow { 134. } else { 150. }))
            .h(px(166.))
            .flex_col()
            .items_center()
            .rounded(px(14.))
            .hover(move |s| s.bg(c.selected.opacity(0.45)))
            .child(
                img(format!("device/{kind}.svg"))
                    .w(px(if narrow { 108. } else { 120. }))
                    .h(px(104.))
                    .object_fit(ObjectFit::Contain)
                    .flex_none()
                    .when(peer.is_some_and(|p| p.state != "online"), |s| {
                        s.opacity(0.6)
                    }),
            )
            .child(
                label(name, ty::TEXT_ROW_VALUE, c.text)
                    .max_w_full()
                    .when(selected, |s| s.border_b_1().border_color(rgb(0x64b6ac))),
            );
            if let Some(p) = peer {
                if p.outgoing {
                    let mut message = tr(match p.state.as_str() {
                        "online" => "connected",
                        "offline" => "offlineLabel",
                        "unauthorized" => "pairAgain",
                        _ => "connecting",
                    });
                    if !model.is_empty() {
                        message += &format!(" · {model}")
                    }
                    node = node.child(
                        row()
                            .gap(px(5.))
                            .max_w_full()
                            .child(div().size(px(6.)).rounded_full().bg(if p.can_manage() {
                                c.done
                            } else {
                                c.muted
                            }))
                            .child(label(message, ty::SMALL_NOTE, c.sub)),
                    )
                }
                let msg = tr(if !p.outgoing {
                    "canControlThisComputer"
                } else if p.grants.is_empty() {
                    "youCanControlThisDevice"
                } else {
                    "mutualControl"
                });
                node = node.tooltip(move |w, cx| {
                    gpui_component::tooltip::Tooltip::new(msg.clone()).build(w, cx)
                })
            } else {
                node = node.child(label(
                    first(model, "Cala").to_owned(),
                    ty::SMALL_NOTE,
                    c.sub,
                ))
            }
            area = area.child(node)
        }
        let routes = canvas(
            |_, _, _| (),
            move |b, _, w, cx| {
                if b.bottom() < px(0.) || b.top() > w.viewport_size().height {
                    return;
                }
                let time = elapsed
                    .filter(|_| !cx.reduce_motion())
                    .map(|start| start.elapsed().as_secs_f32());
                waves(b, time.unwrap_or(0.), c.dark, w);
                for (peer, pos) in rows.iter().zip(&layout.destinations) {
                    pulse(w, b, layout.origin, *pos, peer, layout.compact, time)
                }
                if time.is_some() && w.is_window_active() && w.is_visible() {
                    w.request_animation_frame()
                }
            },
        )
        .absolute()
        .inset_0();
        div()
            .flex_none()
            .rounded(px(18.))
            .overflow_hidden()
            .border_1()
            .border_color(c.seam)
            .bg(c.card)
            .child(
                div()
                    .id("device-map")
                    .max_h(px(510.))
                    .overflow_y_scroll()
                    .child(div().relative().child(routes).child(area)),
            )
    }
}
#[cfg(test)]
mod tests {
    use super::{arrange, json, relations};
    #[test]
    fn twenty_devices_fit_without_collisions() {
        for width in [340., 460., 501., 641., 860.] {
            let layout = arrange(width, 20);
            for (i, p) in layout.destinations.iter().enumerate() {
                assert!(p.x > 60. && p.x < width - 60. && p.y > 50. && p.y < layout.h - 50.);
                assert!(
                    layout.destinations[..i]
                        .iter()
                        .all(|q| (q.x - p.x).abs() >= 128. || (q.y - p.y).abs() >= 145.)
                );
            }
        }
    }
    #[test]
    fn mesh_preserves_outgoing_and_all_incoming_grants() {
        let rows = relations(
            &json!({"peers":[{"host_id":"server","state":"online","device_id":"access"}]}),
            &json!({"devices":[{"id":"one","host_id":"server","mesh":true},{"id":"two","host_id":"server","mesh":false},{"id":"three"}]}),
        );
        assert_eq!(rows.len(), 2);
        assert!(rows[0].can_manage());
        assert!(!rows[0].mesh);
        assert_eq!(rows[0].grants, ["one", "two"]);
        assert_eq!(rows[1].id, "grant:three");
    }
}
