use super::*;

fn scoped(key: &str) -> bool {
    matches!(
        key,
        "git"
            | "git-versions"
            | "providers"
            | "installed"
            | "registry"
            | "presets"
            | "extensions"
            | "account-usage"
            | "connection-catalog"
    ) || [
        "version-",
        "accounts-",
        "policy-",
        "catalog-",
        "defaults-",
        "install-log-",
    ]
    .iter()
    .any(|prefix| key.starts_with(prefix))
}
impl Cala {
    pub(super) fn host_online(&self) -> bool {
        let id = self.preferences_host();
        id.is_empty()
            || self.data("peers")["peers"]
                .items()
                .iter()
                .any(|p| p.s("host_id") == id && p.s("state") == "online")
    }
    fn host_name(&self, id: &str) -> String {
        if id.is_empty() {
            return tr("thisDevice");
        }
        let peer = self.data("peers")["peers"]
            .items()
            .iter()
            .find(|p| p.s("host_id") == id);
        if let Some(p) = peer {
            let mut name = p.s("name").to_owned();
            if p.s("state") != "online" {
                name += &tr("offline")
            }
            name
        } else {
            tr("deviceOffline")
        }
    }
    pub(super) fn host_control(&self, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let id = self.preferences_host();
        trigger("settings-host", cx, |a, w, cx| {
            a.show(Panel::SettingsHosts, w, cx)
        })
        .gap(px(8.))
        .px(px(10.))
        .h(px(36.))
        .min_w(px(92.))
        .max_w(px(260.))
        .rounded(px(8.))
        .border_1()
        .bg(if c.dark {
            rgba(0x202022c7).into()
        } else {
            c.card
        })
        .border_color(if self.panel == Some(Panel::SettingsHosts) {
            c.accent
        } else {
            c.seam
        })
        .hover(move |v| v.border_color(c.muted))
        .child(icon("monitor", 16., c.sub))
        .child(label(self.host_name(id), ty::CONTROL, c.text))
        .child(icon("chevrons-up-down", 14., c.sub))
    }
    pub(crate) fn hosts_view(&self, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let peers = self.data("peers")["peers"].items();
        let mut view = popup("host-picker", if peers.is_empty() { 114. } else { 248. }, c)
            .p(px(4.))
            .gap_0()
            .max_h(px(380.))
            .overflow_y_scroll();
        for id in std::iter::once("").chain(peers.iter().map(|p| p.s("host_id"))) {
            let key = id.to_owned();
            let selected = id == self.preferences_host();
            view = view.child(
                action(format!("host-{id}"), cx, move |a, w, cx| {
                    if selected {
                        a.dismiss(w, cx);
                        return;
                    }
                    let unsaved = a.editing_account()
                        || a.preferences
                            .agents
                            .launch
                            .iter()
                            .any(|(id, form)| form.dirty(&a.installed_agent(id)["launch"], cx));
                    if unsaved {
                        a.show(Panel::SwitchHost(key.clone()), w, cx)
                    } else {
                        a.switch_host(&key, w, cx)
                    }
                })
                .flex_none()
                .gap(px(9.))
                .px(px(10.))
                .h(px(38.))
                .rounded(px(7.))
                .hover(move |s| s.bg(c.weak))
                .when(selected, |v| v.bg(c.selected))
                .child(icon("monitor", 17., c.text))
                .child(label(self.host_name(id), ty::BODY, c.text).flex_1())
                .when(selected, |v| v.child(icon("check", 16., c.text))),
            )
        }
        view
    }
    pub(crate) fn leave_host(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.editing_account() {
            self.cancel_account(w, cx)
        }
        self.reset_devices();
        self.preferences.agents = Default::default();
        self.preferences.accounts = Default::default();
        self.preferences.confirmation = None;
        self.preferences.connections = Default::default();
        self.expanded
            .retain(|k| !k.starts_with("software-group:") && !k.starts_with("subscription:"));
        if !self.preferences_host().is_empty() {
            self.reset_host("")
        }
    }
    pub(super) fn reset_host(&mut self, id: &str) {
        self.preferences.confirmation = None;
        self.queries.remove_where(scoped);
        self.preferences.software.reset(id);
    }
    pub(crate) fn switch_host(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        if self.busy {
            return;
        }
        self.dismiss(w, cx);
        self.leave_host(w, cx);
        if !id.is_empty() {
            self.reset_host(id)
        }
        self.page_data(w, cx)
    }
    pub(crate) fn sync_settings_host(&mut self, w: &mut Window, cx: &mut Cx) {
        if !matches!(self.page, Page::Settings(2..=4)) {
            return;
        }
        let online = self.host_online();
        self.job(
            w,
            cx,
            |core| core.get("peers"),
            move |a, result, w, cx| {
                let Ok(peers) = result else { return };
                if &peers != a.data("peers") {
                    a.queries.insert("peers".into(), peers);
                    if !online && a.host_online() && matches!(a.page, Page::Settings(2 | 4)) {
                        a.page_data(w, cx)
                    }
                    cx.notify()
                }
            },
        )
    }
}
