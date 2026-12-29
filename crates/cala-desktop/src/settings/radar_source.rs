use super::*;
use radar::{key_name, source_icon, state_mark};
use std::net::TcpListener;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub(super) struct Dialog {
    id: String,
    kind: &'static str,
    remove: bool,
    direct: bool,
    target: Entity<InputState>,
    address: Entity<InputState>,
    password: Entity<InputState>,
    host: Entity<InputState>,
    port: Entity<InputState>,
    account: String,
    accounts: Vec<(String, String)>,
    folders: Vec<(String, String)>,
    folder: String,
    connecting: bool,
    discovery: Value,
    project_group: bool,
    checked: bool,
    sample: String,
    loading: bool,
    error: String,
    copied: bool,
    cancel: Arc<AtomicBool>,
}
impl Drop for Dialog {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
}
const TYPES: [&str; 8] = [
    "github", "feishu", "gmail", "email", "reddit", "push", "x-mail", "x",
];
fn mail(kind: &str) -> bool {
    matches!(kind, "email" | "gmail" | "x-mail")
}
fn hint(kind: &str) -> String {
    match kind {
        "github" => "owner/repository".into(),
        "feishu" => "oc_…".into(),
        "reddit" => "your_community".into(),
        "x" => "\"Cala\" -is:retweet".into(),
        _ => tr("productFeedback"),
    }
}
fn input_group(
    name: &str,
    input: &Entity<InputState>,
    height: f32,
    reddit: bool,
    c: Colors,
    w: &Window,
    cx: &Cx,
) -> Div {
    let focused = input.read(cx).focus_handle(cx).is_focused(w);
    col()
        .flex_none()
        .gap(px(8.))
        .child(label(tr(name), 13., c.text).line_height(px(if name == "API" { 19.5 } else { 18. })))
        .child(
            row()
                .relative()
                .flex_none()
                .h(px(height))
                .px(px(9.))
                .rounded(px(12.))
                .border_1()
                .border_color(c.seam)
                .bg(c.card)
                .when(focused, |s| {
                    s.child(
                        div()
                            .absolute()
                            .inset(px(-5.))
                            .rounded(px(16.))
                            .border_2()
                            .border_color(c.focus()),
                    )
                })
                .when(reddit, |s| s.child(label("r/", 13., c.sub)))
                .child(
                    div().flex_1().min_w_0().child(
                        Input::new(input)
                            .readonly(name == "API")
                            .when(name == "API", |v| v.font_weight(FontWeight::NORMAL))
                            .appearance(false)
                            .bordered(false)
                            .text_size(px(if name == "API" { 14. } else { 13. })),
                    ),
                ),
        )
}
fn lookup(options: &[(String, String)], key: &str) -> String {
    options
        .iter()
        .find(|(id, _)| id == key)
        .map(|(_, name)| name.to_string())
        .unwrap_or_default()
}
impl Dialog {
    fn ready(&self, cx: &App) -> bool {
        if self.loading {
            return false;
        }
        if mail(self.kind) {
            return !self.connecting
                && !self.account.is_empty()
                && !self.folder.is_empty()
                && (self.kind != "x-mail" || self.checked);
        }
        if self.kind == "feishu" {
            return !self.accounts.is_empty()
                && (self.project_group || !self.target.read(cx).value().trim().is_empty());
        }
        !self.target.read(cx).value().trim().is_empty()
    }
    fn request(&self, cx: &App) -> Value {
        let mut data = json!({"kind":if self.kind=="x-mail"{"gmail"}else{self.kind}});
        if !self.project_group {
            data["target"] = if mail(self.kind) {
                json!(self.folder)
            } else {
                json!(self.target.read(cx).value().trim())
            };
            if !self.account.is_empty() {
                data["account"] = json!(self.account)
            }
        }
        data
    }
}
impl Cala {
    pub(crate) fn close_radar_dialog(&mut self) {
        self.preferences.radar.dialog = None;
        self.queries.remove("radar-dialog");
    }
    pub(super) fn source_settings(&mut self, id: &str, remove: bool, w: &mut Window, cx: &mut Cx) {
        if self.busy {
            return;
        }
        self.close_radar_dialog();
        let kind = if id.is_empty() {
            "github"
        } else {
            TYPES
                .into_iter()
                .find(|k| *k == self.source(id).s("kind"))
                .unwrap_or("push")
        };
        let path = if kind == "push" {
            format!(
                "/v1/projects/{}/radar/sources/{id}/messages",
                forms::native_id(&self.preferences.radar.project)
            )
        } else {
            String::new()
        };
        let target = cx.new(|cx| {
            InputState::new(w, cx)
                .placeholder(hint(kind))
                .default_value(path)
        });
        cx.subscribe_in(&target, w, |a, h, event: &InputEvent, w, cx| {
            if a.panel == Some(Panel::RadarDialog)
                && a.preferences
                    .radar
                    .dialog
                    .as_ref()
                    .is_some_and(|d| d.id.is_empty() && &d.target == h)
                && matches!(event, InputEvent::PressEnter { .. })
            {
                a.add_source(w, cx)
            }
            cx.notify()
        })
        .detach();
        let address = launch::field("", "", false, w, cx);
        cx.subscribe_in(&address, w, |a, h, event: &InputEvent, _, cx| {
            if let Some(d) = &mut a.preferences.radar.dialog
                && &d.address == h
                && matches!(event, InputEvent::Change)
            {
                d.discovery = Value::Null;
                d.error.clear();
                cx.notify()
            }
        })
        .detach();
        self.preferences.radar.dialog = Some(Dialog {
            id: id.to_string(),
            kind,
            remove,
            direct: remove,
            target,
            address,
            password: launch::field("", "", true, w, cx),
            host: launch::field("", "", false, w, cx),
            port: launch::field("993", "", false, w, cx),
            account: String::new(),
            accounts: vec![],
            folder: String::new(),
            folders: vec![],
            connecting: false,
            discovery: Value::Null,
            project_group: false,
            checked: false,
            sample: String::new(),
            loading: false,
            error: String::new(),
            copied: false,
            cancel: Arc::new(AtomicBool::new(false)),
        });
        self.show(Panel::RadarDialog, w, cx);
        if id.is_empty() || kind == "push" && !remove {
            self.preferences
                .radar
                .dialog
                .as_ref()
                .unwrap()
                .target
                .update(cx, |s, cx| {
                    s.focus(w, cx);
                    if kind == "push" {
                        let end = s.value().len() as u32;
                        s.set_cursor_position(gpui_component::input::Position::new(0, end), w, cx);
                    }
                })
        }
    }
    fn add_source(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(d) = &self.preferences.radar.dialog else {
            return;
        };
        if !d.id.is_empty() {
            return;
        }
        if !d.ready(cx) {
            if !mail(d.kind) && !d.loading {
                d.target.update(cx, |s, cx| s.focus(w, cx))
            }
            return;
        }
        self.radar_change("POST", "sources".into(), d.request(cx), w, cx)
    }
    fn source_kind(&mut self, kind: &'static str, w: &mut Window, cx: &mut Cx) {
        if self.busy {
            return;
        }
        self.source_settings("", false, w, cx);
        let d = self.preferences.radar.dialog.as_mut().unwrap();
        d.kind = kind;
        self.panel_focus.focus(w, cx);
        d.target
            .update(cx, |s, cx| s.set_placeholder(hint(kind), w, cx));
        self.load_source_accounts(w, cx)
    }
    fn source_request(
        &mut self,
        method: &'static str,
        path: String,
        body: Value,
        w: &mut Window,
        cx: &mut Cx,
        done: impl FnOnce(&mut Cala, Value, &mut Window, &mut Cx) + 'static,
    ) {
        let r = &mut self.preferences.radar;
        let Some(d) = r.dialog.as_mut() else { return };
        d.loading = true;
        d.error.clear();
        let path = routed(&owner(&r.project), &path);
        self.latest_job(
            "radar-dialog",
            w,
            cx,
            move |core| core.request(method, &path, body),
            move |a, reply, w, cx| {
                let Some(d) = a.preferences.radar.dialog.as_mut() else {
                    return;
                };
                d.loading = false;
                match reply {
                    Ok(v) => done(a, v, w, cx),
                    Err(e) => d.error = e.to_string(),
                }
                cx.notify()
            },
        )
    }
    fn load_source_accounts(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(d) = &self.preferences.radar.dialog else {
            return;
        };
        let kind = d.kind;
        let path = match kind {
            "feishu" => "connection-catalog",
            "gmail" | "x-mail" => "connectors/gmail/accounts",
            "email" => "connectors/email/accounts",
            _ => return,
        };
        self.source_request(
            "GET",
            path.into(),
            Value::Null,
            w,
            cx,
            move |a, data, w, cx| {
                let default_account = a.space().s("feishu_account").to_owned();
                let allowed = &a.space()["feishu_connections"];
                let project = a.data("radar").s("project_group_account").to_string();
                let options = if kind == "feishu" {
                    data["feishu"]
                        .items()
                        .iter()
                        .filter(|v| {
                            allowed.is_null()
                                || allowed
                                    .items()
                                    .iter()
                                    .any(|k| k.as_str() == Some(v.s("id")))
                        })
                        .map(|v| (v.s("id").to_string(), space::account_caption(v)))
                        .collect::<Vec<_>>()
                } else {
                    data["accounts"]
                        .items()
                        .iter()
                        .filter_map(Value::as_str)
                        .map(|s| (s.into(), s.into()))
                        .collect()
                };
                let d = a.preferences.radar.dialog.as_mut().unwrap();
                d.accounts = options;
                if d.account.is_empty() {
                    d.account = default_account
                }
                if !d.accounts.iter().any(|(k, _)| k == &d.account) {
                    d.account = d
                        .accounts
                        .first()
                        .map(|(k, _)| k.to_string())
                        .unwrap_or_default()
                }
                d.project_group = kind == "feishu" && d.accounts.iter().any(|(k, _)| k == &project);
                if mail(kind) {
                    d.connecting = d.accounts.is_empty();
                    a.load_mail_folders(w, cx)
                }
            },
        )
    }
    fn load_mail_folders(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(d) = &mut self.preferences.radar.dialog else {
            return;
        };
        if !mail(d.kind) || d.account.is_empty() {
            return;
        }
        d.folder.clear();
        d.folders.clear();
        d.sample.clear();
        d.checked = false;
        let kind = d.kind;
        let method = match kind {
            "email" => "email/folders",
            "x-mail" => "gmail/preview",
            _ => "gmail/labels",
        };
        let path = format!("connectors/{method}?address={}", enc(&d.account));
        self.source_request("GET", path, Value::Null, w, cx, move |a, data, _, _| {
            let d = a.preferences.radar.dialog.as_mut().unwrap();
            if kind == "x-mail" {
                d.folder = "@x-notifications".into();
                d.sample = data.s("sample_url").to_owned();
                return;
            }
            d.folders = if kind == "gmail" {
                data["labels"]
                    .items()
                    .iter()
                    .map(|v| (v.s("id").to_string(), v.s("name").to_string()))
                    .collect()
            } else {
                data["folders"]
                    .items()
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|s| (s.into(), s.into()))
                    .collect()
            };
            d.folder = d
                .folders
                .first()
                .map(|(k, _)| k.to_string())
                .unwrap_or_default()
        })
    }
    fn connect_imap(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(d) = &self.preferences.radar.dialog else {
            return;
        };
        if d.loading {
            return;
        }
        let address = d.address.read(cx).value().trim().to_string();
        if address.is_empty() {
            return;
        }
        if d.discovery.is_null() {
            self.source_request(
                "GET",
                format!("connectors/email/discover?address={}", enc(&address)),
                Value::Null,
                w,
                cx,
                move |a, data, w, cx| {
                    let d = a.preferences.radar.dialog.as_mut().unwrap();
                    if address != d.address.read(cx).value().trim() {
                        return;
                    }
                    d.host
                        .update(cx, |s, cx| s.set_value(data.s("host").to_owned(), w, cx));
                    d.port.update(cx, |s, cx| {
                        s.set_value(data["port"].as_u64().unwrap_or(993).to_string(), w, cx)
                    });
                    d.discovery = data;
                    d.password.update(cx, |s, cx| s.focus(w, cx))
                },
            )
        } else {
            let Some(port) = d
                .port
                .read(cx)
                .value()
                .parse::<u16>()
                .ok()
                .filter(|n| *n > 0)
            else {
                return;
            };
            let fields = json!({"address":address,"host":d.host.read(cx).value().trim(),"password":d.password.read(cx).value().to_string(),"port":port});
            if fields.s("password").is_empty() || fields.s("host").is_empty() {
                return;
            }
            self.source_request(
                "POST",
                "connectors/email/accounts".into(),
                fields,
                w,
                cx,
                move |a, _, w, cx| {
                    let d = a.preferences.radar.dialog.as_mut().unwrap();
                    d.account = address;
                    d.connecting = false;
                    d.password.update(cx, |s, cx| s.set_value("", w, cx));
                    a.load_source_accounts(w, cx)
                },
            )
        }
    }
}

fn google_redirect(server: &TcpListener) -> String {
    format!(
        "http://127.0.0.1:{}/callback",
        server.local_addr().unwrap().port()
    )
}
fn read_callback(
    server: TcpListener,
    state: &str,
    cancelled: &AtomicBool,
    replies: [String; 4],
    timeout: Duration,
) -> anyhow::Result<String> {
    use std::io::{BufRead, BufReader, Write};
    let [invalid, ok, cancel, expired] = replies;
    let started = std::time::Instant::now();
    server.set_nonblocking(true)?;
    while started.elapsed() < timeout && !cancelled.load(Ordering::Relaxed) {
        let (mut conn, _) = match server.accept() {
            Ok(v) => v,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::park_timeout(Duration::from_millis(75));
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        conn.set_nonblocking(false)?;
        conn.set_read_timeout(Some(Duration::from_secs(3)))?;
        let Some(line) = BufReader::new(&conn).lines().next().and_then(Result::ok) else {
            continue;
        };
        let path = line.split_whitespace().nth(1).unwrap_or_default();
        let url = url::Url::parse(&format!("http://127.0.0.1{path}"));
        let valid = url.as_ref().is_ok_and(|u| {
            u.path() == "/callback" && u.query_pairs().any(|(k, v)| k == "state" && v == state)
        });
        let (status, msg) = if valid {
            ("200 OK", &ok)
        } else {
            ("400 Bad Request", &invalid)
        };
        let _ = write!(
            conn,
            "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{msg}",
            msg.len()
        );
        if !valid {
            continue;
        }
        let url = url?;
        if let Some((_, code)) = url
            .query_pairs()
            .find(|(k, v)| k == "code" && !v.is_empty())
        {
            return Ok(code.into_owned());
        }
        anyhow::bail!(cancel)
    }
    if cancelled.load(Ordering::Relaxed) {
        anyhow::bail!(cancel)
    }
    anyhow::bail!(expired)
}
impl Cala {
    fn connect_gmail(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(d) = self.preferences.radar.dialog.as_mut() else {
            return;
        };
        if d.loading {
            return;
        }
        let listener = match TcpListener::bind(("127.0.0.1", 0)) {
            Ok(s) => s,
            Err(e) => {
                d.error = e.to_string();
                return;
            }
        };
        let cancel = d.cancel.clone();
        let body = json!({"redirect_uri":google_redirect(&listener)});
        self.source_request(
            "POST",
            "connectors/gmail/start".into(),
            body,
            w,
            cx,
            move |a, data, w, cx| {
                let state = data.s("state").to_string();
                let url = data.s("authorization_url");
                if state.is_empty() || !url.starts_with("https://") {
                    a.error = tr("invalidCallback");
                    return;
                }
                a.preferences.radar.dialog.as_mut().unwrap().loading = true;
                let replies = [
                    "invalidCallback",
                    "returnToCala",
                    "googleCancelled",
                    "googleExpired",
                ]
                .map(tr);
                cx.open_url(url);
                let (send, receive) = async_channel::bounded(1);
                let active = cancel.clone();
                std::thread::spawn(move || {
                    let result =
                        read_callback(listener, &state, &cancel, replies, Duration::from_secs(600))
                            .map(|code| json!({"code":code,"state":state}));
                    let _ = send.send_blocking(result);
                });
                cx.spawn_in(w, async move |weak, cx| {
                    let Ok(result) = receive.recv().await else {
                        return;
                    };
                    let _ = weak.update_in(cx, move |a, w, cx| {
                        if active.load(Ordering::Relaxed) {
                            return;
                        }
                        let Some(d) = a.preferences.radar.dialog.as_mut() else {
                            return;
                        };
                        match result {
                            Ok(data) => a.source_request(
                                "POST",
                                "connectors/gmail/finish".into(),
                                data,
                                w,
                                cx,
                                |a, result, w, cx| {
                                    let d = a.preferences.radar.dialog.as_mut().unwrap();
                                    d.account = result.s("address").to_owned();
                                    d.connecting = false;
                                    a.load_source_accounts(w, cx)
                                },
                            ),
                            Err(e) => {
                                d.loading = false;
                                d.error = e.to_string()
                            }
                        }
                        cx.notify()
                    });
                })
                .detach();
            },
        )
    }
    fn source_picker(&self, d: &Dialog, account: bool, cx: &Cx) -> Div {
        let c = self.colors;
        let label_id = if account {
            if d.kind == "feishu" {
                "connection"
            } else {
                "account"
            }
        } else if d.kind == "gmail" {
            "label"
        } else {
            "folder"
        };
        let value = if account {
            lookup(&d.accounts, &d.account)
        } else {
            lookup(&d.folders, &d.folder)
        };
        field(
            label_id,
            trigger(label_id, cx, move |a, w, cx| {
                a.show(Panel::RadarChoice(account), w, cx)
            })
            .h(px(40.))
            .border_1()
            .border_color(c.seam)
            .rounded(px(9.))
            .px(px(12.))
            .bg(c.card)
            .child(label(value, 13., c.text).flex_1())
            .child(icon("chevrons-up-down", 15., c.sub)),
            c,
        )
        .flex_none()
    }
    fn source_choices(&self, d: &Dialog, account: bool, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let options = if account { &d.accounts } else { &d.folders };
        let mut body = popup("radar-choices", f32::from(self.popup.trigger.size.width), c)
            .max_h(px(320.))
            .overflow_y_scroll();
        for (i, (id, text)) in options.iter().enumerate() {
            let active = id == if account { &d.account } else { &d.folder };
            let key = id.to_string();
            body = body.child(
                action(("choice", i), cx, move |a, w, cx| {
                    let d = a.preferences.radar.dialog.as_mut().unwrap();
                    if account {
                        d.account = key.clone()
                    } else {
                        d.folder = key.clone()
                    }
                    a.panel = Some(Panel::RadarDialog);
                    if account && !active {
                        a.load_mail_folders(w, cx)
                    }
                })
                .h(px(36.))
                .px(px(10.))
                .rounded(px(6.))
                .flex_none()
                .hover(move |s| s.bg(c.weak))
                .child(label(text.clone(), 13., c.text).flex_1())
                .when(active, |s| s.child(icon("check", 14., c.accent))),
            )
        }
        if account && mail(d.kind) {
            body = body.child(separator(c)).child(
                action("more-mail", cx, |a, _, _| {
                    a.preferences.radar.dialog.as_mut().unwrap().connecting = true;
                    a.panel = Some(Panel::RadarDialog)
                })
                .p(px(10.))
                .gap(px(8.))
                .child(icon("plus", 15., c.sub))
                .child(label(tr("connectAccount"), 13., c.text)),
            )
        }
        body
    }
    fn source_mail(&self, d: &Dialog, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let mut form = col().gap(px(12.)).flex_none();
        if !d.connecting && !d.accounts.is_empty() {
            form = form.child(self.source_picker(d, true, cx))
        }
        if d.loading {
            return form.child(
                row()
                    .gap(px(8.))
                    .child(icon("loader-circle", 16., c.sub))
                    .child(label(
                        tr(if d.connecting && d.kind != "email" {
                            "waitingForGoogle"
                        } else {
                            "loading"
                        }),
                        13.,
                        c.sub,
                    )),
            );
        }
        if d.connecting {
            if d.kind == "email" {
                form =
                    form.child(input_group("email", &d.address, 41., false, c, w, cx).mb(px(8.)));
                if d.discovery.is_null() {
                    form = form.child(
                        button("discover", tr("continue"), false, c, cx, Self::connect_imap)
                            .h(px(38.))
                            .when(d.address.read(cx).value().is_empty(), |v| v.opacity(0.5)),
                    )
                } else if d.discovery["supported"].as_bool() == Some(false) {
                    form = form.child(label(tr("oauthRequired"), 13., c.sub).whitespace_normal())
                } else {
                    form = form.child(
                        field("appPassword", Input::new(&d.password).h(px(42.)), c).flex_none(),
                    );
                    if d.discovery.s("host").is_empty() {
                        form = form.child(
                            row()
                                .gap(px(8.))
                                .child(field("iMAPHost", Input::new(&d.host), c))
                                .child(field("port", Input::new(&d.port), c).max_w(px(82.))),
                        )
                    }
                    form = form.child(
                        button("connect", tr("connect"), false, c, cx, Self::connect_imap)
                            .h(px(38.)),
                    )
                }
            } else {
                form = form.child(
                    col()
                        .gap(px(12.))
                        .items_center()
                        .child(icon("mail", 28., c.sub))
                        .child(
                            label(tr("googleMailboxAccess"), 13., c.sub)
                                .whitespace_normal()
                                .text_center(),
                        )
                        .child(
                            button(
                                "google",
                                tr("connectGoogleAccount"),
                                false,
                                c,
                                cx,
                                Self::connect_gmail,
                            )
                            .h(px(38.))
                            .child(icon("external-link", 15., c.sub)),
                        ),
                )
            }
            if !d.accounts.is_empty() {
                form = form.child(
                    action("existing-email", cx, |a, _, _| {
                        a.preferences.radar.dialog.as_mut().unwrap().connecting = false
                    })
                    .child(label(tr("useConnectedAccount"), 12., c.accent)),
                )
            }
        } else if d.kind == "x-mail" && !d.account.is_empty() {
            form = form
                .child(
                    action("notifications", cx, |_, _, cx| {
                        cx.open_url("https://x.com/settings/email_notifications")
                    })
                    .child(label(tr("xEmailNotifications"), 13., c.accent))
                    .child(icon("external-link", 14., c.accent)),
                )
                .child(
                    action("checked", cx, |a, _, _| {
                        let d = a.preferences.radar.dialog.as_mut().unwrap();
                        d.checked = !d.checked
                    })
                    .gap(px(8.))
                    .child(icon(
                        if d.checked { "square-check" } else { "square" },
                        16.,
                        c.sub,
                    ))
                    .child(label(tr("xMailboxNotifications"), 13., c.text)),
                );
            let sample = d.sample.clone();
            if sample.starts_with("https://") || sample.starts_with("http://") {
                form = form.child(
                    action("sample", cx, move |_, _, cx| cx.open_url(&sample)).child(label(
                        tr("viewOriginalSample"),
                        12.,
                        c.accent,
                    )),
                )
            } else {
                form = form.child(label(tr("waitingForTheFirstNotification"), 12., c.sub))
            }
        } else if !d.folders.is_empty() {
            form = form.child(self.source_picker(d, false, cx))
        }
        form
    }
}

impl Cala {
    fn source_edit(&self, d: &Dialog, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let mut grid = col().flex_none().gap(px(8.));
        for entries in TYPES.as_chunks::<2>().0 {
            let mut buttons = row().gap(px(8.)).flex_none();
            for &kind in entries {
                let active = kind == d.kind;
                buttons = buttons.child(
                    action(kind, cx, move |a, w, cx| {
                        if !active {
                            a.source_kind(kind, w, cx)
                        }
                    })
                    .gap(px(8.))
                    .h(px(48.))
                    .flex_1()
                    .min_w_0()
                    .px(px(12.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(if active { c.accent } else { c.seam })
                    .bg(if active { c.selected } else { c.panel })
                    .hover(move |s| s.border_color(c.accent))
                    .child(source_icon(kind, 20., c, cx))
                    .child(
                        label(key_name(kind), 13., if active { c.accent } else { c.text }).flex_1(),
                    )
                    .when(active, |s| s.child(icon("check", 15., c.accent))),
                )
            }
            grid = grid.child(buttons)
        }
        let mut section = col()
            .gap(px(12.))
            .flex_none()
            .border_t_1()
            .border_color(c.seam)
            .pt(px(20.));
        if mail(d.kind) {
            section = section.child(self.source_mail(d, w, cx))
        } else if d.kind == "feishu" {
            if d.accounts.is_empty() {
                section = section.child(label(
                    tr(if d.loading {
                        "loading"
                    } else {
                        "noConnectionEnabledInThisSpace"
                    }),
                    13.,
                    c.sub,
                ))
            } else {
                let existing = d
                    .accounts
                    .iter()
                    .any(|(key, _)| key == self.data("radar").s("project_group_account"));
                let mut group = row().h(px(38.)).rounded(px(10.)).bg(c.weak).p(px(4.));
                for (flag, key) in [(true, "projectGroup"), (false, "otherGroup")] {
                    group = group.child(
                        segment(
                            key,
                            tr(key),
                            flag == d.project_group,
                            c,
                            cx,
                            move |a, _, _| {
                                if !flag || existing {
                                    a.preferences.radar.dialog.as_mut().unwrap().project_group =
                                        flag
                                }
                            },
                        )
                        .when(flag && !existing, |s| s.opacity(0.4)),
                    )
                }
                section = section.child(group);
                if !d.project_group {
                    section = section
                        .child(self.source_picker(d, true, cx))
                        .child(input_group("chatID", &d.target, 46., false, c, w, cx))
                }
            }
        } else {
            let key = match d.kind {
                "github" => "repository",
                "reddit" => "subredditLabel",
                "x" => "searchExpression",
                _ => "sourceName",
            };
            section = section.child(input_group(
                key,
                &d.target,
                46.,
                d.kind == "reddit",
                c,
                w,
                cx,
            ))
        }
        if !d.error.is_empty() {
            section = section.child(
                row()
                    .gap(px(8.))
                    .child(
                        label(d.error.clone(), 13., c.red)
                            .whitespace_normal()
                            .flex_1(),
                    )
                    .child(
                        tool("reload", "refresh-cw", c, cx, Self::load_source_accounts)
                            .tool_label(tr("refresh")),
                    ),
            )
        }
        if !self.error.is_empty() {
            section = section.child(label(self.error.clone(), 13., c.red).whitespace_normal())
        }
        col()
            .gap(px(20.))
            .pt(px(24.))
            .pb(px(12.))
            .px(px(28.))
            .flex_none()
            .child(grid)
            .child(section)
            .child(
                col()
                    .mt(px(10.))
                    .mx(px(-28.))
                    .border_t_1()
                    .border_color(c.seam)
                    .pt(px(20.))
                    .pb(px(8.))
                    .px(px(28.))
                    .child(
                        button(
                            "save-source",
                            tr(if self.busy {
                                "adding"
                            } else if self.error.is_empty() {
                                "addSource"
                            } else {
                                "retryAddingSource"
                            }),
                            true,
                            c,
                            cx,
                            Self::add_source,
                        )
                        .h(px(38.))
                        .when(
                            d.loading
                                || self.busy
                                || (mail(d.kind) || d.kind == "feishu") && !d.ready(cx),
                            |v| v.opacity(0.48),
                        ),
                    ),
            )
    }
    fn source_detail(&self, d: &Dialog, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let record = self.source(&d.id);
        let enabled = record.yes("enabled");
        let kind = record.s("kind");
        let id = d.id.clone();
        let mut view = col().flex_none().px(px(28.)).py(px(24.)).gap(px(24.));
        if d.remove {
            let path = format!("channels/{}/{}", enc(kind), enc(&id));
            let direct = d.direct;
            return view
                .child(strong(record.s("target").to_string(), 15., c.text))
                .child(label(tr("existingFeedbackWillBeKept"), 13., c.sub))
                .child(
                    row()
                        .gap(px(10.))
                        .child(spacer())
                        .child(
                            button("cancel", tr("cancelEdit"), false, c, cx, move |a, w, cx| {
                                if direct {
                                    a.back(w, cx)
                                } else {
                                    a.preferences.radar.dialog.as_mut().unwrap().remove = false
                                }
                            })
                            .h(px(38.)),
                        )
                        .child(
                            button("remove", tr("remove"), true, c, cx, move |a, w, cx| {
                                a.radar_change("POST", format!("{path}/remove"), json!({}), w, cx)
                            })
                            .bg(c.red)
                            .h(px(38.)),
                        ),
                );
        }
        view = view.child(
            row()
                .gap(px(12.))
                .h(px(21.))
                .child(source_icon(kind, 20., c, cx))
                .child(strong(key_name(kind), 14., c.text))
                .child(spacer())
                .child(state_mark(enabled, false, c)),
        );
        for field in ["target", "account"] {
            if record.s(field).is_empty() {
                continue;
            }
            view = view.child(
                row()
                    .child(
                        label(tr(field), 12., c.sub)
                            .line_height(px(20.5))
                            .w(px(86.)),
                    )
                    .child(
                        label(record.s(field).to_owned(), 12., c.text)
                            .line_height(px(20.5))
                            .whitespace_normal()
                            .flex_1(),
                    ),
            )
        }
        if !record.s("error").is_empty() {
            view = view.child(label(record.s("error").to_string(), 13., c.red).whitespace_normal())
        }
        if kind == "push" {
            view = view.child(
                input_group("API", &d.target, 42.5, false, c, w, cx).child(
                    button(
                        "api",
                        tr(if d.copied { "copied" } else { "copyPath" }),
                        false,
                        c,
                        cx,
                        |a, _, cx| {
                            let d = a.preferences.radar.dialog.as_mut().unwrap();
                            copy_string(d.target.read(cx).value().to_string(), cx);
                            d.copied = true
                        },
                    )
                    .h(px(38.)),
                ),
            )
        }
        view.child(
            row()
                .gap(px(10.))
                .child(spacer())
                .child(
                    action("toggle", cx, move |a, w, cx| {
                        a.toggle_radar_source(&id, !enabled, w, cx)
                    })
                    .gap(px(8.))
                    .px(px(16.))
                    .h(px(38.))
                    .rounded(px(9.))
                    .border_1()
                    .border_color(c.seam)
                    .bg(c.card)
                    .child(icon(if enabled { "pause" } else { "play" }, 15., c.text))
                    .child(label(
                        tr(if enabled {
                            "pauseAction"
                        } else {
                            "enableAction"
                        }),
                        12.,
                        c.text,
                    )),
                )
                .child(
                    action("remove", cx, |a, _, _| {
                        a.preferences.radar.dialog.as_mut().unwrap().remove = true
                    })
                    .h(px(38.))
                    .px(px(16.))
                    .rounded(px(9.))
                    .gap(px(8.))
                    .border_1()
                    .border_color(c.red.opacity(0.4))
                    .child(icon("trash", 15., c.red))
                    .child(label(tr("remove"), 12., c.red)),
                ),
        )
    }
    pub(crate) fn radar_overlay(
        &self,
        shade: Stateful<Div>,
        panel: Panel,
        w: &Window,
        cx: &Cx,
    ) -> Stateful<Div> {
        let c = self.colors;
        let Some(d) = &self.preferences.radar.dialog else {
            return shade;
        };
        let title = if d.id.is_empty() {
            tr("addSource")
        } else if d.remove {
            tr("removeSource")
        } else {
            self.source(&d.id).s("target").to_string()
        };
        let header = row()
            .px(px(28.))
            .h(px(79.))
            .pt(px(8.))
            .border_b_1()
            .border_color(c.seam)
            .flex_none()
            .child(strong(title, 22., c.text).flex_1())
            .child(
                tool("close", "x", c, cx, Self::back)
                    .tool_label(tr("close"))
                    .size(px(34.))
                    .border_1()
                    .border_color(c.seam),
            );
        let view = dialog("radar-dialog", 464., c).child(header).child(
            col()
                .id("source-body")
                .overflow_y_scroll()
                .max_h(w.viewport_size().height - px(129.))
                .child(if d.id.is_empty() {
                    self.source_edit(d, w, cx)
                } else {
                    self.source_detail(d, w, cx)
                }),
        );
        let shade = shade.child(view);
        if let Panel::RadarChoice(account) = panel {
            return shade.child(
                click_area("hide-picker", cx, Self::back)
                    .absolute()
                    .inset_0()
                    .occlude()
                    .cursor_default()
                    .child(
                        anchored()
                            .attach(self.popup.trigger, Anchor::BottomLeft)
                            .anchor(Anchor::TopLeft)
                            .offset(point(px(0.), px(5.)))
                            .snap_to_window_with_margin(px(8.))
                            .child(self.source_choices(d, account, cx)),
                    ),
            );
        }
        shade
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    use std::io::{BufRead, BufReader, Write};
    fn callback(path: &str, port: u16) -> String {
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        write!(stream, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        let mut status = String::new();
        BufReader::new(stream).read_line(&mut status).unwrap();
        status
    }
    #[test]
    fn oauth_callback_ignores_mismatches_and_expires() {
        let socket = || TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let listener = socket();
        let port = listener.local_addr().unwrap().port();
        let replies = || ["invalid", "ok", "cancel", "expired"].map(String::from);
        let task = std::thread::spawn(move || {
            read_callback(
                listener,
                "expected",
                &AtomicBool::new(false),
                replies(),
                Duration::from_secs(4),
            )
        });
        assert!(callback("/callback?state=wrong", port).starts_with("HTTP/1.1 400"));
        assert!(
            callback("/callback?state=expected&code=local%2Bexample", port)
                .starts_with("HTTP/1.1 200")
        );
        assert_eq!(task.join().unwrap().unwrap(), "local+example");
        let listener = socket();
        assert_eq!(
            read_callback(
                listener,
                "state",
                &AtomicBool::new(true),
                replies(),
                Duration::from_secs(2)
            )
            .unwrap_err()
            .to_string(),
            "cancel"
        );
        assert_eq!(
            read_callback(
                socket(),
                "state",
                &AtomicBool::new(false),
                replies(),
                Duration::ZERO
            )
            .unwrap_err()
            .to_string(),
            "expired"
        )
    }
}
