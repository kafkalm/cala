use super::*;
use devices::small_button;
use std::path::{Path, PathBuf};

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Method {
    #[default]
    Code,
    Link,
    Ssh,
}
#[derive(Default)]
pub(super) struct Access {
    host: String,
    method: Method,
    inputs: Vec<Entity<InputState>>,
    offer: Value,
    partial: Value,
    invitation: Value,
    mesh: bool,
    allow_mesh: bool,
    copied: bool,
    configure: bool,
    aliases: Vec<String>,
    // None closes the list. Zero leaves the typed address selected.
    alias_choice: Option<usize>,
    relay: bool,
    removing: bool,
    help: Option<(Bounds<Pixels>, std::time::Instant)>,
    pending: bool,
    error: String,
}
impl Access {
    fn text(&self, i: usize, cx: &App) -> String {
        self.inputs
            .get(i)
            .map(|v| v.read(cx).value().trim().to_string())
            .unwrap_or_default()
    }
    fn matching_aliases(&self, cx: &App) -> Vec<&str> {
        let value = self.text(0, cx);
        let query = value.to_lowercase();
        self.aliases
            .iter()
            .map(String::as_str)
            .filter(|s| *s != value && s.to_lowercase().contains(&query))
            .take(6)
            .collect()
    }
    fn route(&self) -> &'static str {
        if self.relay { "relay" } else { "https" }
    }
    fn secs(&self) -> i64 {
        (self.invitation.n("expires_at") - chrono::Utc::now().timestamp()).clamp(0, 300)
    }
    fn active(&self) -> bool {
        self.invitation.s("state") == "active" && self.secs() > 0
    }
}
fn invite_link(text: &str) -> bool {
    text.strip_prefix("cala://pair#").is_some_and(|s| {
        let payload = s.trim_end_matches('=');
        !payload.is_empty()
            && s.len() - payload.len() <= 2
            && payload
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/'))
    })
}
fn friendly(raw: &str) -> String {
    let msg = raw.split_once(" · ").map_or(raw, |(_, s)| s);
    tr(match msg {
        "Invalid route address" => "invalidRouteAddress",
        "Relay key rejected" => "invalidRelayKey",
        "Route is unreachable" => "routeUnreachable",
        "Wrong Cala host" => "wrongRouteHost",
        "Cannot save route" => "routeSaveFailed",
        "Code expired or not found" => "pairingExpired",
        "Enter an eight-digit code" => "pairingDigits",
        "Cannot pair host with itself" => "pairingSelf",
        "Invalid or expired pairing invite" => "pairingInviteInvalid",
        "Cannot reach the computer. Check your network." => "pairingComputerUnavailable",
        "Cala Pair is unavailable. Try again." => "pairingUnavailable",
        "Too many attempts. Try again in a minute." => "pairingThrottled",
        "Connection failed" => "connectionFailed",
        s if s.contains("Cala Mesh access denied") => "meshInviteBusy",
        s if s.contains("Unsupported peer route") || s.contains("Manage devices on the host") => {
            "updateRemoteCala"
        }
        _ => return msg.into(),
    })
}
// Read names only. The SSH client resolves the target and its options.
fn aliases(home: &Path) -> Vec<String> {
    let base = home.join(".ssh");
    let mut seen = HashSet::new();
    let mut todo = vec![base.join("config")];
    let mut list = std::collections::BTreeSet::new();
    while let Some(path) = todo.pop() {
        let Ok(path) = path.canonicalize() else {
            continue;
        };
        if !seen.insert(path.clone()) {
            continue;
        }
        let Ok(contents) = fs::read_to_string(path) else {
            continue;
        };
        for line in contents.lines() {
            let Some((key, rest)) = line.trim().split_once([' ', '\t', '=']) else {
                continue;
            };
            let host = key.eq_ignore_ascii_case("host");
            if !host && !key.eq_ignore_ascii_case("include") {
                continue;
            }
            for word in shlex::split(rest.trim_start_matches([' ', '\t', '='])).unwrap_or_default()
            {
                if host {
                    if !word.is_empty()
                        && word.bytes().enumerate().all(|(i, b)| {
                            b.is_ascii_alphanumeric() || b == b'_' || i != 0 && b".:-".contains(&b)
                        })
                    {
                        list.insert(word);
                    }
                } else {
                    let pattern = word
                        .strip_prefix("~/")
                        .map_or_else(|| base.join(&word), |s| home.join(s));
                    if let Ok(paths) = glob::glob(&pattern.to_string_lossy()) {
                        todo.extend(paths.flatten())
                    }
                }
            }
        }
    }
    list.into_iter().collect()
}
impl Cala {
    pub(super) fn access_state(&self, s: &mut Value, cx: &App) {
        let a = &self.preferences.access;
        s["pair"] = json!(self.panel == Some(Panel::Pair));
        s["invite"] = json!(self.panel == Some(Panel::Invite));
        s["invite_active"] = json!(a.active());
        s["mesh_help"] = json!(a.help.is_some());
        s["invite_mesh"] = json!(a.mesh);
        s["offer"] = json!(a.offer.is_object());
        s["partial"] = json!(a.partial.is_object());
        s["access_error"] = json!(!a.error.is_empty());
        s["relay"] = json!(a.relay);
        s["aliases"] = json!(a.aliases.len());
        s["alias_menu"] = json!(a.alias_choice.is_some() && !a.matching_aliases(cx).is_empty());
        s["alias_selected"] = json!(a.method == Method::Ssh && a.aliases.contains(&a.text(0, cx)));
        if self.panel == Some(Panel::Pair)
            && a.method == Method::Code
            && let Some(input) = a.inputs.first()
        {
            let field = input.read(cx);
            let selected = field.selected_range();
            s["digit_count"] = json!(field.value().len());
            s["digit_start"] = json!(selected.start);
            s["digit_end"] = json!(selected.end);
        }
    }
    pub(crate) fn back_access(&mut self, _w: &mut Window, cx: &mut Cx) -> bool {
        if self.preferences.access.help.take().is_some() {
            cx.notify();
            return true;
        }
        if !matches!(
            self.panel,
            Some(Panel::Access | Panel::Invite | Panel::Pair)
        ) {
            return false;
        }
        let access = &mut self.preferences.access;
        if access.pending {
            return true;
        }
        if access.removing {
            access.removing = false;
            access.error.clear();
            cx.notify();
            return true;
        }
        false
    }
    pub(crate) fn close_access(&mut self, w: &mut Window, cx: &mut Cx) {
        self.preferences.access = Default::default();
        self.queries.remove("pairing");
        if self.page == Page::Settings(3) {
            self.device_refresh(w, cx)
        }
    }
    fn access_input(
        &self,
        initial: &str,
        hint: &str,
        secret: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Entity<InputState> {
        let input = cx.new(|cx| {
            InputState::new(w, cx)
                .default_value(initial.to_owned())
                .placeholder(hint.to_owned())
                .masked(secret)
        });
        cx.subscribe_in(&input, w, |a, input, ev: &InputEvent, w, cx| {
            if !a.preferences.access.inputs.contains(input) || a.preferences.access.pending {
                return;
            }
            match ev {
                InputEvent::Change => {
                    a.preferences.access.error.clear();
                    if a.preferences.access.method == Method::Ssh {
                        let access = &mut a.preferences.access;
                        let value = access.text(0, cx);
                        access.alias_choice =
                            (!value.is_empty() && !access.aliases.contains(&value)).then_some(0);
                    }
                    if a.panel == Some(Panel::Pair) && a.preferences.access.method == Method::Code {
                        let text = input.read(cx).value().to_string();
                        let value = if text.trim().starts_with("cala://pair#") {
                            text.trim().to_owned()
                        } else {
                            text.chars()
                                .filter(|c| c.is_ascii_digit())
                                .take(8)
                                .collect()
                        };
                        if value != text {
                            input.update(cx, |s, cx| s.set_value(value, w, cx))
                        } else if value.len() == 8 || value.starts_with("cala://pair#") {
                            a.pair_submit(w, cx)
                        }
                    }
                }
                InputEvent::Blur => a.preferences.access.alias_choice = None,
                InputEvent::PressEnter { .. } => match a.panel {
                    Some(Panel::Access) => a.submit_route(w, cx),
                    Some(Panel::Pair) => a.pair_submit(w, cx),
                    Some(Panel::Invite) => a.configure_pairing(w, cx),
                    _ => (),
                },
                _ => (),
            }
            cx.notify()
        })
        .detach();
        input
    }
    fn access_focus(&mut self, index: usize, w: &mut Window, cx: &mut Cx) {
        if let Some(input) = self.preferences.access.inputs.get(index) {
            input.update(cx, |s, cx| s.focus(w, cx))
        }
    }
    pub(super) fn open_pair(&mut self, w: &mut Window, cx: &mut Cx) {
        self.show(Panel::Pair, w, cx);
        self.preferences.access = Default::default();
        self.pair_method(Method::Code, w, cx)
    }
    fn pair_method(&mut self, method: Method, w: &mut Window, cx: &mut Cx) {
        let initial = if method == Method::Link {
            cx.read_from_clipboard()
                .and_then(|c| c.text())
                .map(|s| s.trim().to_owned())
                .filter(|s| invite_link(s))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let input = self.access_input(
            &initial,
            match method {
                Method::Code => "",
                Method::Link => "cala://pair#…",
                Method::Ssh => "user@host",
            },
            false,
            w,
            cx,
        );
        // Arrow keys and range selection also move the visible digit highlight.
        if method == Method::Code {
            cx.observe(&input, |_, _, cx| cx.notify()).detach();
        }
        let id = input.entity_id();
        let a = &mut self.preferences.access;
        a.method = method;
        a.alias_choice = None;
        a.inputs = vec![input];
        a.offer = Value::Null;
        a.error.clear();
        if method == Method::Ssh {
            self.job(
                w,
                cx,
                |_| {
                    Ok(std::env::var_os("HOME")
                        .map(PathBuf::from)
                        .map(|p| aliases(&p))
                        .unwrap_or_default())
                },
                move |a, answer, _, cx| {
                    if a.preferences
                        .access
                        .inputs
                        .first()
                        .is_some_and(|i| i.entity_id() == id)
                    {
                        a.preferences.access.aliases = answer.unwrap_or_default();
                        cx.notify()
                    }
                },
            )
        }
        self.access_focus(0, w, cx)
    }
    pub(crate) fn pair_confirming(&self) -> bool {
        let a = &self.preferences.access;
        a.offer.is_object() || a.partial.is_object()
    }
    pub(crate) fn pair_submit(&mut self, w: &mut Window, cx: &mut Cx) {
        let a = &mut self.preferences.access;
        if a.pending {
            return;
        }
        if !a.partial.is_null() {
            let peer = a.partial.take();
            self.paired(peer, w, cx);
            return;
        }
        let code = a.text(0, cx);
        let confirm = a.offer.is_object();
        if code.is_empty() || a.method == Method::Code && code.len() < 8 {
            return;
        }
        if a.method == Method::Link && !invite_link(&code) {
            a.error = tr("invalidInviteLink");
            self.access_focus(0, w, cx);
            cx.notify();
            return;
        }
        let mesh = a.offer.yes("mesh");
        let (route, body) = if confirm {
            (
                "peers/code",
                json!({"code":code,"expected_host":a.offer.s("host_id"),"mesh":mesh}),
            )
        } else if a.method == Method::Ssh {
            ("peers/ssh", json!({"target":code}))
        } else {
            ("peers/code/preview", json!({"code":code}))
        };
        let key = a.inputs[0].entity_id();
        a.pending = true;
        a.error.clear();
        cx.notify();
        self.job(
            w,
            cx,
            move |core| core.request("POST", route, body),
            move |a, res, w, cx| {
                let access = &mut a.preferences.access;
                if !access.inputs.first().is_some_and(|v| v.entity_id() == key) {
                    return;
                }
                access.pending = false;
                match res {
                    Ok(offer) if route == "peers/code/preview" => {
                        access.offer = offer;
                        a.panel_focus.focus(w, cx)
                    }
                    Ok(peer) if mesh && !peer.yes("reverse_connected") => {
                        access.partial = peer;
                        a.panel_focus.focus(w, cx)
                    }
                    Ok(peer) => a.paired(peer, w, cx),
                    Err(e) => access.error = friendly(&e.to_string()),
                }
                cx.notify()
            },
        )
    }
    fn paired(&mut self, peer: Value, w: &mut Window, cx: &mut Cx) {
        let id = peer.s("host_id").to_string();
        let mut peers = self.data("peers")["peers"].items().to_vec();
        peers.retain(|p| p.s("host_id") != id);
        peers.push(json!({"host_id":id,"name":peer["name"],"state":"connecting"}));
        self.queries.insert("peers".into(), json!({"peers":peers}));
        self.dismiss(w, cx);
        self.select_device(&id, w, cx);
        self.poll_board(true, w, cx)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Invitation {
    Initialize,
    Poll,
    Issue,
    Cancel,
    Configure,
}
impl Cala {
    pub(super) fn open_invite(&mut self, w: &mut Window, cx: &mut Cx) {
        self.preferences.access = Access {
            host: self.preferences_host().to_owned(),
            ..Default::default()
        };
        self.show(Panel::Invite, w, cx);
        self.invite(Invitation::Initialize, w, cx)
    }
    pub(super) fn poll_access(&mut self, tick: u32, w: &mut Window, cx: &mut Cx) {
        if self.panel == Some(Panel::Invite)
            && self.preferences.access.invitation.s("state") == "active"
        {
            if tick.is_multiple_of(3) {
                self.invite(Invitation::Poll, w, cx)
            }
            cx.notify()
        }
    }
    fn configure_pairing(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.preferences.access.configure && !self.preferences.access.text(0, cx).is_empty() {
            self.invite(Invitation::Configure, w, cx)
        }
    }
    fn invite(&mut self, op: Invitation, w: &mut Window, cx: &mut Cx) {
        let a = &mut self.preferences.access;
        if a.pending {
            return;
        }
        if op != Invitation::Poll {
            a.error.clear();
            a.pending = true;
            a.copied = false;
        }
        let mut path = routed(&a.host, "pairing/code");
        if op == Invitation::Issue && a.mesh {
            path += "?mesh=true"
        }
        let endpoints = if op == Invitation::Configure {
            let remote = a.text(1, cx);
            json!({"local_url":a.text(0,cx),"remote_url":(!remote.is_empty()).then_some(remote)})
        } else {
            Value::Null
        };
        self.latest_job(
            "pairing",
            w,
            cx,
            move |core| match op {
                Invitation::Initialize | Invitation::Poll => core.get(&path),
                Invitation::Issue => core.request("POST", &path, json!({})),
                Invitation::Cancel => core.request("DELETE", &path, Value::Null),
                Invitation::Configure => core.request("PUT", "pairing/endpoints", endpoints),
            },
            move |a, result, w, cx| {
                if a.panel != Some(Panel::Invite) {
                    return;
                }
                let s = &mut a.preferences.access;
                s.pending = false;
                match result {
                    Ok(_) if op == Invitation::Cancel => a.dismiss(w, cx),
                    Ok(_) if op == Invitation::Configure => a.invite(Invitation::Issue, w, cx),
                    Ok(data) => {
                        s.allow_mesh = data["can_mesh"].as_bool().unwrap_or(s.host.is_empty());
                        let active = data.s("state") == "active";
                        if active {
                            s.mesh = data.yes("mesh")
                        } else if data.s("state") != "expired" || op == Invitation::Initialize {
                            s.mesh = s.allow_mesh
                        }
                        if data != s.invitation {
                            s.copied = false
                        }
                        s.invitation = data;
                        s.configure = false;
                        if op == Invitation::Initialize && !active {
                            a.invite(Invitation::Issue, w, cx)
                        } else if !active {
                            a.device_refresh(w, cx)
                        }
                    }
                    Err(e) => {
                        let message = e.to_string();
                        if op == Invitation::Issue || message.contains("Cala Mesh access denied") {
                            s.invitation = Value::Null
                        }
                        if message.contains("Configure pairing endpoints first")
                            && s.host.is_empty()
                        {
                            s.configure = true;
                            a.preferences.access.inputs = vec![
                                a.access_input("", "http://192.168.1.10:4318", false, w, cx),
                                a.access_input("", "https://", false, w, cx),
                            ];
                            a.access_focus(0, w, cx)
                        } else if op != Invitation::Poll
                            || message.contains("Cala Mesh access denied")
                        {
                            s.error = friendly(&message)
                        }
                    }
                }
                cx.notify()
            },
        )
    }
    pub(super) fn external_routes(&self, cx: &Cx) -> Div {
        let c = self.colors;
        let routes = self.data("routes");
        let available = ["https", "relay"]
            .into_iter()
            .find(|&kind| routes[kind].is_null());
        let head = row()
            .h(px(32.))
            .child(strong(tr("remoteAccess"), 17., c.text))
            .child(spacer())
            .when_some(available, |v, kind| {
                v.child(small_button(
                    "add-route",
                    "addRoute",
                    "plus",
                    c,
                    cx,
                    move |a, w, cx| a.edit_route(kind, w, cx),
                ))
            });
        let mut list = box_view(c);
        if !routes.s("error").is_empty() {
            list = list.child(label(routes.s("error").to_owned(), 13., c.red).p(px(18.)))
        } else if routes["https"].is_null() && routes["relay"].is_null() {
            list = list.child(
                row()
                    .h(px(68.))
                    .px(px(20.))
                    .gap(px(16.))
                    .child(icon("globe", 20., c.sub))
                    .child(label(
                        tr(if routes.is_null() {
                            "loading"
                        } else {
                            "routeNotSet"
                        }),
                        13.,
                        c.sub,
                    )),
            )
        }
        for (kind, title, symbol) in [("https", "HTTPS", "globe"), ("relay", "Relay", "network")] {
            let route = &routes[kind];
            if route.is_null() {
                continue;
            }
            let url = url::Url::parse(route.s("url"))
                .ok()
                .map(|u| u[url::Position::BeforeHost..url::Position::AfterPort].to_owned())
                .unwrap_or_default();
            let state = tr(if kind == "https" {
                "routeConfigured"
            } else if route.yes("connected") {
                "connected"
            } else {
                "disconnected"
            });
            let managed = route.yes("managed");
            list = list.child(
                action(kind, cx, move |a, w, cx| {
                    if !managed {
                        a.edit_route(kind, w, cx)
                    }
                })
                .h(px(68.))
                .gap(px(16.))
                .px(px(20.))
                .border_b_1()
                .border_color(c.line)
                .child(icon(symbol, 21., c.sub))
                .child(
                    col()
                        .gap(px(4.))
                        .flex_1()
                        .child(strong(title, 14., c.text))
                        .child(label(url, 12., c.sub)),
                )
                .child(label(state, 13., c.sub))
                .when(!managed, |v| {
                    v.hover(move |s| s.bg(c.weak))
                        .child(icon("chevron-right", 16., c.sub))
                })
                .when(managed, |v| v.tab_stop(false).cursor_default()),
            )
        }
        col().gap(px(16.)).flex_none().child(head).child(list)
    }
    fn edit_route(&mut self, kind: &str, w: &mut Window, cx: &mut Cx) {
        self.show(Panel::Access, w, cx);
        let routes = self.data("routes");
        let inputs = vec![
            self.access_input(
                routes["https"].s("url"),
                "https://mini.example.com",
                false,
                w,
                cx,
            ),
            self.access_input(
                routes["relay"].s("url"),
                "https://relay.example.com",
                false,
                w,
                cx,
            ),
            self.access_input(
                "",
                if routes["relay"].is_null() {
                    ""
                } else {
                    "••••••••"
                },
                true,
                w,
                cx,
            ),
        ];
        let relay = kind == "relay";
        self.preferences.access = Access {
            relay,
            inputs,
            ..Default::default()
        };
        self.access_focus(relay as usize, w, cx)
    }
    fn route_valid(&self, cx: &App) -> bool {
        let a = &self.preferences.access;
        let url = a.text(a.relay as usize, cx);
        !url.is_empty()
            && (!a.relay
                || self.data("routes")["relay"].s("url") == url
                || !a.text(2, cx).is_empty())
    }
    fn submit_route(&mut self, w: &mut Window, cx: &mut Cx) {
        if !self.preferences.access.removing && !self.route_valid(cx) {
            return;
        }
        let s = &mut self.preferences.access;
        if s.pending {
            return;
        }
        s.pending = true;
        s.error.clear();
        self.panel_focus.focus(w, cx);
        let kind = s.route();
        let id = s.inputs[0].entity_id();
        let method = if s.removing { "DELETE" } else { "PUT" };
        let mut body = if s.removing {
            Value::Null
        } else {
            json!({"url":s.text(s.relay as usize,cx)})
        };
        if !s.removing && s.relay && !s.text(2, cx).is_empty() {
            body["key"] = json!(s.text(2, cx))
        }
        self.job(
            w,
            cx,
            move |core| core.request(method, &format!("pairing/routes/{kind}"), body),
            move |a, res, w, cx| {
                if !a
                    .preferences
                    .access
                    .inputs
                    .first()
                    .is_some_and(|s| s.entity_id() == id)
                {
                    return;
                }
                a.preferences.access.pending = false;
                match res {
                    Ok(v) => {
                        a.queries.insert("routes".into(), v);
                        a.dismiss(w, cx)
                    }
                    Err(e) => a.preferences.access.error = friendly(&e.to_string()),
                }
                cx.notify()
            },
        )
    }
}

fn address(
    input: &Entity<InputState>,
    height: f32,
    off: bool,
    c: Colors,
    w: &Window,
    cx: &Cx,
) -> Div {
    let focused = input.read(cx).focus_handle(cx).is_focused(w);
    row()
        .relative()
        .h(px(height))
        .px(px(6.))
        .rounded(px(12.))
        .border_1()
        .border_color(c.text.opacity(0.17))
        .bg(c.text.opacity(0.03))
        .min_w_0()
        .when(focused, |s| {
            s.child(
                div()
                    .absolute()
                    .inset(px(-6.))
                    .rounded(px(17.))
                    .border_2()
                    .border_color(rgb(0x9b88cb)),
            )
        })
        .child(
            div().flex_1().min_w_0().child(
                Input::new(input)
                    .readonly(off)
                    .appearance(false)
                    .bordered(false)
                    .text_size(px(if height > 46. { 16. } else { 13. })),
            ),
        )
}
fn input_field(
    text: &str,
    input: &Entity<InputState>,
    off: bool,
    c: Colors,
    w: &Window,
    cx: &Cx,
) -> Div {
    col()
        .gap(px(8.))
        .child(
            label(tr(text), 13., c.text)
                .h(px(19.5))
                .line_height(px(19.5)),
        )
        .child(address(input, 45.5, off, c, w, cx))
}
fn code_cells(
    code: &str,
    input: Option<&Entity<InputState>>,
    invalid: bool,
    c: Colors,
    w: &Window,
    cx: &Cx,
) -> Div {
    let accent = Hsla::from(rgb(0x32a58e));
    let selection = input
        .map(|i| i.read(cx))
        .filter(|s| s.focus_handle(cx).is_focused(w))
        .map(|s| s.selected_range());
    let mut digits = row().gap(px(8.)).w_full().h(px(72.)).flex_none();
    let n = code.len();
    for i in 0..8 {
        if i == 4 {
            digits = digits.child(row().w(px(12.)).flex_none().justify_center().child(strong(
                "–",
                20.,
                c.sub.opacity(0.65),
            )));
        }
        let current = selection.as_ref().is_some_and(|range| {
            if range.is_empty() {
                i == range.start.min(7)
            } else {
                range.contains(&i)
            }
        });
        let value = code.chars().nth(i);
        digits = digits.child(
            row()
                .h_full()
                .flex_1()
                .rounded(px(15.))
                .border_1()
                .border_color(if invalid {
                    c.red
                } else if current {
                    accent
                } else {
                    c.seam
                })
                .justify_center()
                .when(current, |v| {
                    v.shadow(vec![BoxShadow {
                        inset: false,
                        color: accent.opacity(0.15),
                        offset: Point::default(),
                        blur_radius: px(0.),
                        spread_radius: px(3.),
                    }])
                })
                .when_some(value, |e, d| e.child(strong(d.to_string(), 32., c.text)))
                .when(current && value.is_none(), |e| {
                    e.child(div().w(px(2.)).h(px(29.)).bg(accent))
                })
                .when_some(input, |e, field| {
                    let field = field.clone();
                    e.occlude().cursor_text().on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |_, _, w, cx| {
                            cx.stop_propagation();
                            w.prevent_default();
                            field.update(cx, |s, cx| {
                                s.focus(w, cx);
                                s.set_selected_range(i.min(n)..(i + 1).min(n), cx)
                            });
                        }),
                    )
                }),
        )
    }
    digits
}
impl Cala {
    fn access_header(&self, name: String, back: bool, help: bool, cx: &Cx) -> Div {
        let c = self.colors;
        row()
            .h(px(if help { 32. } else { 32.8 }))
            .flex_none()
            .gap(px(16.))
            .when(back, |v| {
                v.child(
                    tool("pair-back", "arrow-left", c, cx, |a, w, cx| {
                        let access = &mut a.preferences.access;
                        if access.pending {
                            return;
                        }
                        access.error.clear();
                        if access.offer.is_object() {
                            access.offer = Value::Null;
                            a.access_focus(0, w, cx)
                        } else {
                            a.pair_method(Method::Code, w, cx)
                        }
                    })
                    .tool_label(tr("back"))
                    .size(px(32.)),
                )
            })
            .child(
                strong(name, 22., c.text)
                    .line_height(px(30.8))
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .when(help, |v| v.child(self.mesh_button(cx)))
            .child(spacer())
            .child(
                action("close", cx, Self::back)
                    .tool_label(tr("close"))
                    .size(px(32.))
                    .justify_center()
                    .rounded(px(10.))
                    .hover(move |s| s.bg(c.text.opacity(0.07)))
                    .child(icon("x", 20., c.text)),
            )
    }
    pub(super) fn mesh_button(&self, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let tint = c.text.opacity(0.08);
        trigger("about-mesh", cx, |a, _, _| {
            a.preferences.access.help = Some((a.popup.trigger, std::time::Instant::now()));
        })
        .tool_label(tr("aboutMesh"))
        .size(px(32.))
        .rounded_full()
        .justify_center()
        .hover(move |s| s.bg(tint))
        .when(self.preferences.access.help.is_some(), |s| s.bg(tint))
        .child(icon("info", 16., c.text))
    }
    pub(crate) fn mesh_help(&self, w: &Window, cx: &Cx) -> Option<Stateful<Div>> {
        let (bounds, since) = self.preferences.access.help?;
        let c = self.colors;
        let mut body = dialog("mesh-help", 338., c)
            .max_w(w.viewport_size().width - px(28.))
            .bg(c.card)
            .rounded(px(15.))
            .border_color(c.seam)
            .py(px(16.))
            .px(px(20.))
            .max_h(w.viewport_size().height - px(24.))
            .overflow_y_scroll()
            .shadow(vec![BoxShadow {
                inset: false,
                color: Hsla::from(rgb(0x0c2233)).opacity(0.125),
                offset: point(px(0.), px(6.)),
                blur_radius: px(24.),
                spread_radius: px(0.),
            }]);
        for mesh in [true, false] {
            let title = tr(if mesh { "calaMesh" } else { "oneWayControl" });
            let description = tr(if mesh {
                "meshDescription"
            } else {
                "oneWayDescription"
            });
            body = body
                .child(
                    strong(title, 15., c.text)
                        .line_height(px(21.75))
                        .when(!mesh, |s| {
                            s.mt(px(12.)).pt(px(12.)).border_t_1().border_color(c.seam)
                        }),
                )
                .child(devices::control_flow(mesh, c, since))
                .child(
                    label(description, 14., c.sub)
                        .line_height(px(20.3))
                        .whitespace_normal(),
                );
        }
        Some(
            click_area("mesh-dismiss", cx, Self::back)
                .absolute()
                .inset_0()
                .occlude()
                .cursor_default()
                .child(
                    anchored()
                        .attach(bounds, Anchor::TopLeft)
                        .anchor(Anchor::BottomLeft)
                        .offset(point((bounds.size.width - px(338.)) * 0.5, px(-6.)))
                        .snap_to_window_with_margin(px(12.))
                        .child(body),
                ),
        )
    }
    pub(crate) fn access_view(&self, w: &Window, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let s = &self.preferences.access;
        let route = self.panel == Some(Panel::Access);
        let body = dialog("access", if route { 440. } else { 520. }, c)
            .mt(px(1. / w.scale_factor()))
            .border_0()
            .shadow(vec![])
            .p(px(24.))
            .rounded(px(24.))
            .bg(c.card)
            .gap(px(if route { 20. } else { 24. }))
            .max_h(relative(0.94))
            .overflow_y_scroll();
        let body = match self.panel {
            Some(Panel::Invite) => self.invite_view(body, w, cx),
            Some(Panel::Pair) => self.pair_dialog(body, w, cx),
            _ => self.route_dialog(body, w, cx),
        };
        body.when(
            !route && self.panel != Some(Panel::Pair) && !s.error.is_empty(),
            |v| v.child(label(s.error.clone(), 13., c.red).whitespace_normal()),
        )
    }
    fn route_dialog(&self, mut body: Stateful<Div>, w: &Window, cx: &Cx) -> Stateful<Div> {
        let a = &self.preferences.access;
        let c = self.colors;
        let routes = self.data("routes");
        let edit = routes[a.route()].is_object();
        body = body.child(self.access_header(
            tr(if edit { "editRoute" } else { "addRoute" }),
            false,
            false,
            cx,
        ));
        if routes["https"].is_null() && routes["relay"].is_null() {
            let mut group = row()
                .h(px(44.))
                .flex_none()
                .bg(c.bg)
                .border_1()
                .border_color(c.line)
                .p(px(3.))
                .gap(px(4.))
                .rounded(px(14.));
            for (i, name) in ["HTTPS", "Relay"].into_iter().enumerate() {
                group = group.child(segment(
                    name,
                    name,
                    a.relay as usize == i,
                    c,
                    cx,
                    move |a, w, cx| {
                        let state = &mut a.preferences.access;
                        if !state.pending {
                            state.relay = i == 1;
                            state.error.clear();
                            a.panel_focus.focus(w, cx)
                        }
                    },
                ))
            }
            body = body.child(group)
        }
        let off = a.pending || a.removing;
        body = body.child(input_field(
            if a.relay {
                "relayAddress"
            } else {
                "httpsAddress"
            },
            &a.inputs[a.relay as usize],
            off,
            c,
            w,
            cx,
        ));
        if a.relay {
            body = body.child(input_field("relayKey", &a.inputs[2], off, c, w, cx))
        }
        if !a.error.is_empty() {
            body = body.child(
                label(a.error.clone(), 13., c.red)
                    .line_height(px(19.5))
                    .whitespace_normal(),
            )
        }
        let mut actions = row().mt(px(4.)).gap(px(10.)).flex_none();
        if edit && !a.removing {
            actions = actions.child(
                button("remove-route", tr("remove"), false, c, cx, |a, _, _| {
                    if !a.preferences.access.pending {
                        a.preferences.access.removing = true;
                        a.preferences.access.error.clear()
                    }
                })
                .border_color(c.red),
            )
        }
        let submit = if a.removing {
            format!(
                "{} · {}",
                tr("remove"),
                if a.relay { "Relay" } else { "HTTPS" }
            )
        } else {
            tr(if a.pending { "checking" } else { "testAndSave" })
        };
        body.child(
            actions
                .child(spacer())
                .child(
                    button("cancel", tr("cancelEdit"), false, c, cx, Self::back)
                        .h(px(38.))
                        .min_w(px(58.)),
                )
                .child(
                    button("save-route", submit, true, c, cx, Self::submit_route)
                        .h(px(38.))
                        .min_w(px(106.))
                        .when(a.removing, |v| v.bg(c.red))
                        .when(a.pending || !a.removing && !self.route_valid(cx), |v| {
                            v.opacity(0.5)
                        }),
                ),
        )
    }
    fn pair_dialog(&self, body: Stateful<Div>, w: &Window, cx: &Cx) -> Stateful<Div> {
        let a = &self.preferences.access;
        let c = self.colors;
        let code = a.method == Method::Code;
        let ssh = a.method == Method::Ssh;
        let partial = a.partial.is_object();
        let confirm = a.offer.is_object();
        let mesh = a.offer.yes("mesh");
        let title = if partial {
            "oneWayControl"
        } else if confirm {
            if mesh { "joinMesh" } else { "oneWayControl" }
        } else if ssh {
            "connectViaSSH"
        } else if code {
            "addDevice"
        } else {
            "pairViaLink"
        };
        let mut body = body.child(self.access_header(
            tr(title),
            !partial && (!code || confirm),
            confirm && mesh && !partial,
            cx,
        ));
        let submit = tr(if a.pending {
            "connecting"
        } else if !a.error.is_empty() {
            "retry"
        } else if confirm && mesh {
            "pairMutual"
        } else if confirm || ssh {
            "connect"
        } else {
            "continue"
        });
        if partial {
            return body
                .child(label(tr("reverseConnectionFailed"), 14., c.text).whitespace_normal())
                .child(
                    button("continue", tr("continue"), true, c, cx, Self::pair_submit).h(px(42.)),
                );
        }
        if confirm {
            let half = |local: bool| {
                let symbol = match a.offer.s(if local { "local_kind" } else { "kind" }) {
                    "laptop" => "laptop",
                    "mini" => "hard-drive",
                    "desktop" => "monitor",
                    "server" => "server",
                    _ => "computer",
                };
                let name = a.offer.s(if local { "local_name" } else { "name" });
                col()
                    .items_center()
                    .flex_1()
                    .gap(px(6.))
                    .child(icon(symbol, 50., c.text))
                    .child(
                        strong(name.to_owned(), 16., c.text)
                            .line_height(px(22.))
                            .whitespace_normal()
                            .text_center(),
                    )
                    .when(local, |v| {
                        v.child(
                            label(tr("thisDevice"), 12., c.sub)
                                .line_height(px(17.))
                                .rounded_full()
                                .px(px(8.))
                                .py(px(2.))
                                .bg(c.selected),
                        )
                    })
            };
            let action_button =
                |id: &'static str,
                 text: String,
                 primary,
                 callback: fn(&mut Self, &mut Window, &mut Cx)| {
                    action(id, cx, callback)
                        .aria_label(text.clone())
                        .flex_grow(1.)
                        .flex_basis(px(0.))
                        .relative()
                        .when(
                            primary && self.panel_focus.is_focused(w) && !a.pending,
                            |v| {
                                v.child(
                                    div()
                                        .absolute()
                                        .inset(px(-5.))
                                        .rounded(px(16.))
                                        .border_2()
                                        .border_color(c.accent),
                                )
                            },
                        )
                        .min_h(px(44.))
                        .rounded(px(12.))
                        .justify_center()
                        .border_1()
                        .border_color(if primary { c.accent } else { c.seam })
                        .bg(if primary { c.accent } else { c.card })
                        .hover(move |v| v.bg(if primary { c.info } else { c.weak }))
                        .when(a.pending, |v| v.opacity(0.5))
                        .child(
                            strong(text, 14., if primary { c.ink } else { c.text })
                                .whitespace_normal(),
                        )
                };
            return body
                .child(
                    row()
                        .items_start()
                        .gap(px(8.))
                        .pt(px(6.))
                        .flex_none()
                        .child(half(true))
                        .child(div().mt(px(10.)).child(icon(
                            if mesh {
                                "arrow-right-left"
                            } else {
                                "arrow-right"
                            },
                            30.,
                            c.accent,
                        )))
                        .child(half(false)),
                )
                .child(
                    row()
                        .gap(px(8.))
                        .rounded(px(12.))
                        .border_1()
                        .border_color(c.seam)
                        .px(px(16.))
                        .py(px(12.))
                        .flex_none()
                        .child(icon("network", 17., c.sub))
                        .child(
                            label(tr("sharingScope"), 14., c.sub)
                                .line_height(px(20.))
                                .flex_none(),
                        )
                        .child(
                            strong(
                                if mesh {
                                    tr("meshScope")
                                } else {
                                    a.offer.s("name").to_owned()
                                },
                                14.,
                                c.text,
                            )
                            .flex_1()
                            .line_height(px(20.))
                            .whitespace_normal()
                            .text_right(),
                        ),
                )
                .when(!a.error.is_empty(), |v| {
                    v.child(label(a.error.clone(), 13., c.red).whitespace_normal())
                })
                .child(
                    row()
                        .gap(px(10.))
                        .flex_none()
                        .child(action_button("cancel", tr("cancelEdit"), false, Self::back))
                        .child(
                            action_button("confirm", submit, true, Self::pair_submit).flex_grow(2.),
                        ),
                );
        }
        let input = &a.inputs[0];
        let value = a.text(0, cx);
        let mut form = col().gap(px(12.)).flex_none().child(
            row()
                .h(px(18.))
                .child(label(
                    tr(if ssh {
                        "sSHHost"
                    } else if code {
                        "pairingCode"
                    } else {
                        "inviteLink"
                    }),
                    13.,
                    c.text,
                ))
                .when(code && a.pending, |v| {
                    v.child(spacer()).child(label(tr("connecting"), 12., c.sub))
                }),
        );
        let error = |form: Div| {
            form.when(!a.error.is_empty(), |v| {
                v.child(
                    label(a.error.clone(), 13., c.red)
                        .whitespace_normal()
                        .line_height(px(20.)),
                )
            })
        };
        if code {
            form = form.gap(px(16.)).child(
                action("digits", cx, |a, w, cx| a.access_focus(0, w, cx))
                    .relative()
                    .child(
                        div().absolute().inset_0().opacity(0.).child(
                            Input::new(input)
                                .aria_label(tr("pairingCode"))
                                .readonly(a.pending)
                                .appearance(false)
                                .bordered(false),
                        ),
                    )
                    .when(a.pending, |v| v.opacity(0.6))
                    .when_else(
                        value.starts_with("cala://pair#"),
                        |v| {
                            v.child(
                                label(value.clone(), 13., c.text)
                                    .flex_1()
                                    .px(px(12.))
                                    .py(px(14.))
                                    .border_1()
                                    .border_color(c.seam)
                                    .rounded(px(12.)),
                            )
                        },
                        |v| {
                            v.child(code_cells(
                                &value,
                                (!a.pending).then_some(input),
                                !a.error.is_empty(),
                                c,
                                w,
                                cx,
                            ))
                        },
                    ),
            );
            form = error(form);
            if !a.error.is_empty() && value.len() >= 8 {
                form = form.child(button(
                    "retry",
                    tr("retry"),
                    false,
                    c,
                    cx,
                    Self::pair_submit,
                ))
            }
            let mut links = col()
                .flex_none()
                .pt(px(4.))
                .border_t_1()
                .border_color(c.seam)
                .gap(px(8.));
            for (method, name, symbol) in [
                (Method::Link, "pairViaLink", "link-2"),
                (Method::Ssh, "connectViaSSH", "terminal"),
            ] {
                links = links.child(
                    action(name, cx, move |a, w, cx| {
                        if !a.preferences.access.pending {
                            a.pair_method(method, w, cx)
                        }
                    })
                    .relative()
                    .aria_label(tr(name))
                    .h(px(46.))
                    .gap(px(8.))
                    .mx(px(-10.))
                    .px(px(10.))
                    .rounded(px(11.))
                    .when(method == Method::Ssh, |v| {
                        v.child(
                            div()
                                .absolute()
                                .top(px(-5.))
                                .left(px(10.))
                                .right(px(10.))
                                .h(px(1.))
                                .bg(c.seam),
                        )
                    })
                    .tool_label(tr(name))
                    .hover(move |s| s.bg(c.weak))
                    .child(icon(symbol, 17., c.text))
                    .child(label(tr(name), 13., c.text))
                    .child(spacer())
                    .child(icon("chevron-right", 16., c.sub)),
                )
            }
            body = body.pb(px(14.));
            form = form.child(links.mt(px(-2.)))
        } else if ssh {
            let mut field = address(input, 50., a.pending, c, w, cx);
            if !a.pending && !a.aliases.is_empty() {
                field = field.child(
                    action("show-aliases", cx, |a, w, cx| {
                        a.access_focus(0, w, cx);
                        let index = &mut a.preferences.access.alias_choice;
                        *index = index.is_none().then_some(0);
                        cx.notify()
                    })
                    .aria_label(tr("sSHHost"))
                    .size(px(24.))
                    .justify_center()
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .child(icon("chevron-down", 14., c.text)),
                );
                if let Some(choice) = a.alias_choice {
                    let matches = a.matching_aliases(cx);
                    if !matches.is_empty() {
                        let mut menu = popup("aliases", 472., c).w_full().max_w_full();
                        for (i, name) in matches.into_iter().enumerate() {
                            let name = name.to_owned();
                            menu = menu.child(
                                menu_item(
                                    name.clone(),
                                    "terminal",
                                    name.clone(),
                                    c,
                                    cx,
                                    move |a, w, cx| a.pick_alias(&name, w, cx),
                                )
                                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                                .when(i + 1 == choice, |v| v.bg(c.selected)),
                            );
                        }
                        field = field.child(deferred(menu.absolute().top(px(54.)).left_0()));
                    }
                }
            }
            form = error(form.child(field)).child(
                button("connect", submit, true, c, cx, Self::pair_submit)
                    .mt(px(8.))
                    .h(px(44.))
                    .when(value.is_empty() || a.pending, |v| v.opacity(0.5)),
            );
        } else {
            form = form.child(
                row()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(address(input, 50., a.pending, c, w, cx)),
                    )
                    .child(
                        button("continue", submit, true, c, cx, Self::pair_submit)
                            .w(px(88.))
                            .h(px(50.))
                            .when(value.is_empty() || a.pending, |v| v.opacity(0.5)),
                    ),
            );
            form = error(form)
        }
        body.child(form)
    }

    fn pick_alias(&mut self, name: &str, w: &mut Window, cx: &mut Cx) {
        let a = &mut self.preferences.access;
        a.alias_choice = None;
        a.inputs[0].update(cx, |s, cx| {
            s.set_value(name.to_owned(), w, cx);
            s.focus(w, cx)
        });
        cx.notify()
    }

    pub(crate) fn alias_key(&mut self, key: &Keystroke, w: &mut Window, cx: &mut Cx) -> bool {
        let a = &mut self.preferences.access;
        if self.panel != Some(Panel::Pair)
            || a.method != Method::Ssh
            || a.pending
            || key.modifiers.modified()
            || !matches!(key.key.as_str(), "up" | "down" | "escape" | "enter" | "tab")
        {
            return false;
        }
        let input = a.inputs[0].read(cx);
        if !input.focus_handle(cx).is_focused(w) || input.is_composing() {
            return false;
        }
        let choices = a.matching_aliases(cx);
        if choices.is_empty() {
            return false;
        }
        let choice = a.alias_choice.unwrap_or_default();
        match key.key.as_str() {
            "down" => a.alias_choice = Some((choice + 1).min(choices.len())),
            "up" if a.alias_choice.is_some() => a.alias_choice = Some(choice.saturating_sub(1)),
            "escape" if a.alias_choice.is_some() => a.alias_choice = None,
            "enter" | "tab" if choice > 0 => {
                let name = choices[choice - 1].to_owned();
                self.pick_alias(&name, w, cx);
            }
            _ => return false,
        }
        true
    }
    fn invite_view(&self, mut body: Stateful<Div>, w: &Window, cx: &Cx) -> Stateful<Div> {
        let s = &self.preferences.access;
        let c = self.colors;
        let code = &s.invitation;
        body = body
            .role(gpui::Role::Dialog)
            .aria_label(tr("pairingInvitation"));
        let name = first(
            code.s("host_name"),
            &tr(if s.host.is_empty() {
                "allowOtherDevicesToConnect"
            } else {
                "inviteNewDevice"
            }),
        )
        .to_owned();
        body = body.child(self.access_header(name, false, false, cx));
        if s.configure {
            return body
                .child(input_field(
                    "localNetworkAddress",
                    &s.inputs[0],
                    s.pending,
                    c,
                    w,
                    cx,
                ))
                .child(input_field(
                    "remoteAddressOptional",
                    &s.inputs[1],
                    s.pending,
                    c,
                    w,
                    cx,
                ))
                .child(
                    button(
                        "configure",
                        tr("generateCode"),
                        true,
                        c,
                        cx,
                        Self::configure_pairing,
                    )
                    .h(px(42.)),
                );
        }
        let active = s.active();
        let paired = code.s("state") == "paired";
        let link = code.s("code").is_empty() && !code["expires_at"].is_null();
        if !paired {
            let mut options = row()
                .h(px(44.))
                .gap(px(4.))
                .rounded(px(12.))
                .bg(c.bg)
                .p(px(4.))
                .flex_none();
            if s.allow_mesh {
                for mesh in [true, false] {
                    let key = if mesh { "calaMesh" } else { "oneWayControl" };
                    options = options.child(segment(
                        key,
                        tr(key),
                        s.mesh == mesh,
                        c,
                        cx,
                        move |a, w, cx| {
                            let s = &mut a.preferences.access;
                            if !s.pending && s.mesh != mesh {
                                s.mesh = mesh;
                                a.invite(Invitation::Issue, w, cx)
                            }
                        },
                    ));
                }
            } else {
                options = options.child(
                    label(tr("oneWayControl"), 13., c.sub)
                        .flex_1()
                        .text_center(),
                )
            }
            body = body.child(options.child(self.mesh_button(cx)))
        }
        let mut display = row().h(px(72.)).justify_center().gap(px(6.)).flex_none();
        if s.pending {
            display = display.child(icon("loader", 18., c.sub))
        } else if active {
            if link {
                display = display.child(
                    label(code.s("link").to_string(), 13., c.sub)
                        .font_family(MONO)
                        .flex_1()
                        .p(px(14.))
                        .rounded(px(12.))
                        .bg(c.bg),
                )
            } else {
                display = display.child(code_cells(code.s("code"), None, false, c, w, cx))
            }
        } else if paired {
            display = display.child(icon("check", 20., c.done)).child(strong(
                format!("{} {}", code.s("paired_name"), tr("connected")),
                16.,
                c.text,
            ))
        } else {
            display = display.child(label(
                tr(if link {
                    "inviteLinkExpired"
                } else if code.n("expires_at") > 0 {
                    "codeExpired"
                } else {
                    "noActiveCode"
                }),
                14.,
                c.sub,
            ))
        }
        let time = s.secs();
        body = body
            .child(display)
            .child(
                row()
                    .gap(px(12.))
                    .h(px(18.))
                    .when(active && !s.pending, |v| {
                        v.child(
                            div()
                                .id("invite-remaining")
                                .role(gpui::Role::ProgressIndicator)
                                .aria_label(tr("timeRemaining"))
                                .aria_min_numeric_value(0.)
                                .aria_max_numeric_value(300.)
                                .aria_numeric_value(time as f64)
                                .aria_value(format!("{:02}:{:02}", time / 60, time % 60))
                                .flex_1()
                                .h(px(4.))
                                .rounded_full()
                                .bg(c.line)
                                .child(
                                    div()
                                        .h_full()
                                        .rounded_full()
                                        .bg(c.done)
                                        .w(relative(time as f32 / 300.)),
                                ),
                        )
                        .child(label(
                            format!("{:02}:{:02}", time / 60, time % 60),
                            13.,
                            c.sub,
                        ))
                    }),
            );
        let mut actions = row().gap(px(12.)).justify_center();
        if active {
            let value = first(code.s("code"), code.s("link")).to_owned();
            actions = actions
                .child(
                    small_button(
                        "copy-invite",
                        if s.copied {
                            "copied"
                        } else if link {
                            "copyInviteLink"
                        } else {
                            "copyCode"
                        },
                        if s.copied { "check" } else { "copy" },
                        c,
                        cx,
                        move |a, _, cx| {
                            if a.preferences.access.pending {
                                return;
                            }
                            copy_string(value.clone(), cx);
                            a.preferences.access.copied = true;
                        },
                    )
                    .h(px(40.)),
                )
                .child(
                    small_button(
                        "cancel-invite",
                        "cancelPairing",
                        "circle-x",
                        c,
                        cx,
                        |a, w, cx| a.invite(Invitation::Cancel, w, cx),
                    )
                    .h(px(40.)),
                )
        } else {
            if paired {
                actions = actions.child(
                    small_button("complete", "boardDone", "check", c, cx, Self::back).h(px(40.)),
                )
            }
            actions = actions.child(
                small_button(
                    "generate",
                    if paired {
                        "inviteAgain"
                    } else if link {
                        "regenerateInvite"
                    } else {
                        "generateCode"
                    },
                    if paired { "plus" } else { "refresh-cw" },
                    c,
                    cx,
                    |a, w, cx| a.invite(Invitation::Issue, w, cx),
                )
                .h(px(40.)),
            )
        }
        body.child(actions.when(s.pending, |s| s.opacity(0.55)))
    }
}

#[cfg(test)]
mod tests {
    use super::invite_link;
    #[test]
    fn only_pair_urls_are_accepted() {
        assert!(invite_link("cala://pair#QWJjaQ=="));
        for wrong in [
            "https://example.com",
            "cala://pair#",
            "cala://pair#one two",
            "cala://other#12345678",
        ] {
            assert!(!invite_link(wrong))
        }
    }
}
