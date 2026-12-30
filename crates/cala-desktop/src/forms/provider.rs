use super::*;
const PROTOCOLS: [(&str, &str); 3] = [
    ("openai-responses", "responsesProtocol"),
    ("messages", "messagesProtocol"),
    ("openai-completions", "completionsProtocol"),
];
fn can(item: &Value, action: &str) -> bool {
    item["actions"].items().iter().any(|v| v == action)
}
impl Form {
    fn address_changed(&self, url: &str) -> bool {
        let choice = &self.choices[0];
        choice.s("source") == "custom" && url != choice.s("base_url")
    }
    pub(super) fn valid_provider(&self, cx: &App) -> bool {
        let choice = &self.choices[0];
        let key = self.value("key", cx);
        let name = self.value("name", cx);
        let url = self.value("url", cx);
        let custom = choice.s("source") == "custom";
        let moved = self.address_changed(&url);
        if custom && url.is_empty() || (self.target.is_empty() || moved) && key.is_empty() {
            return false;
        }
        self.target.is_empty()
            || !name.is_empty() && (name != choice.s("name") || moved || !key.is_empty())
    }
}
impl Cala {
    pub(super) fn start_provider(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let item = self.data("providers")["providers"]
            .items()
            .iter()
            .find(|p| p.s("id") == id)
            .cloned()
            .unwrap_or_else(|| json!({"source":"openai","protocol":PROTOCOLS[0].0}));
        self.form = Default::default();
        self.form.kind = Kind::Provider;
        self.form.target = id.into();
        self.form.host = self.preferences_host().to_owned();
        for (name, value) in [
            ("name", item.s("name")),
            ("key", ""),
            ("url", item.s("base_url")),
        ] {
            let field = ui::form::entry(value, "", name == "key", w, cx);
            Self::bind_form_field(&field, Kind::Provider, name, w, cx);
            self.form.fields.insert(name, field);
        }
        self.form.choices.push(item);
        self.update_provider_hints(w, cx);
        if self.page == Page::Settings(4)
            && !self.data("providers")["providers"]
                .items()
                .iter()
                .any(|p| p.s("kind") == "api")
        {
            // Measure the shorter settings page before taking the backdrop.
            // Don't present an intermediate frame or expose a scroll jump.
            let owner = cx.weak_entity();
            w.defer(cx, move |w, cx| {
                w.draw(cx).clear(cx);
                let _ = owner.update(cx, |a, cx| a.show_provider_dialog(w, cx));
            });
        } else {
            self.show_provider_dialog(w, cx)
        }
    }
    fn show_provider_dialog(&mut self, w: &mut Window, cx: &mut Cx) {
        self.show(Panel::Form, w, cx);
        if self.data("presets").is_null() {
            self.load("presets", &self.setting_path("provider-presets"), w, cx)
        }
        self.form.fields["name"].update(cx, |s, cx| s.focus(w, cx));
    }
    fn update_provider_hints(&self, w: &mut Window, cx: &mut Cx) {
        let item = &self.form.choices[0];
        let source = item.s("source");
        let name = if !self.form.target.is_empty() {
            String::new()
        } else if source == "custom" {
            "api.example.com".to_owned()
        } else {
            self.provider_title(&Pick::ApiSource)
        };
        let url = if item.s("protocol") == "messages" {
            "https://api.example.com"
        } else {
            "https://api.example.com/v1"
        };
        for (key, value) in [("name", name.as_str()), ("url", url)] {
            self.form.fields[key].update(cx, |s, cx| s.set_placeholder(value.to_owned(), w, cx));
        }
        self.update_key_hint(w, cx);
    }
    pub(super) fn update_key_hint(&self, w: &mut Window, cx: &mut Cx) {
        let f = &self.form;
        let mask = if f.target.is_empty() || f.address_changed(&f.value("url", cx)) {
            ""
        } else {
            "••••••••••••"
        };
        f.fields["key"].update(cx, |s, cx| s.set_placeholder(mask, w, cx));
    }
    pub(super) fn provider_options(&self, key: &Pick) -> Vec<(String, String)> {
        if key == &Pick::ApiProtocol {
            return PROTOCOLS
                .iter()
                .map(|(id, k)| (id.to_string(), tr(k)))
                .collect();
        }
        self.data("presets")
            .items()
            .iter()
            .map(|p| {
                let id = p.s("id");
                (
                    id.to_owned(),
                    if id == "custom" {
                        tr("customExtensions")
                    } else {
                        p.s("name").to_owned()
                    },
                )
            })
            .collect()
    }
    fn provider_title(&self, key: &Pick) -> String {
        let id = self.form.choices[0].s(if key == &Pick::ApiSource {
            "source"
        } else {
            "protocol"
        });
        self.provider_options(key)
            .into_iter()
            .find(|(k, _)| k == id)
            .map(|(_, s)| s)
            .unwrap_or_else(|| {
                if id == "openai" {
                    "OpenAI API".to_string()
                } else {
                    id.to_owned()
                }
            })
    }
    pub(super) fn choose_api(&mut self, key: &Pick, value: &str, w: &mut Window, cx: &mut Cx) {
        if key == &Pick::ApiSource {
            if self.form.choices[0].s("source") != value {
                self.form.fields["key"].update(cx, |s, cx| s.set_value("", w, cx));
                self.form.choices[0]["source"] = json!(value)
            }
        } else {
            self.form.choices[0]["protocol"] = json!(value)
        }
        self.error.clear();
        self.update_provider_hints(w, cx)
    }
    pub(super) fn save_provider(&mut self, w: &mut Window, cx: &mut Cx) {
        let f = &self.form;
        let choice = &f.choices[0];
        let editing = !f.target.is_empty();
        let key = f.value("key", cx);
        let name = f.value("name", cx);
        let url = f.value("url", cx);
        let custom = choice.s("source") == "custom";
        if custom && url::Url::parse(&url).is_err() {
            self.error = tr("toolsInvalidUrl");
            f.fields["url"].update(cx, |s, cx| s.focus(w, cx));
            cx.notify();
            return;
        }
        let mut body = json!({});
        if !name.is_empty() && (!editing || can(choice, "rename")) {
            body["name"] = json!(name)
        }
        if !key.is_empty() {
            body["api_key"] = json!(key)
        }
        if f.address_changed(&url) {
            body["base_url"] = json!(url)
        }
        let (method, path) = if editing {
            ("PATCH", format!("providers/{}", enc(&f.target)))
        } else {
            body["kind"] = json!("api");
            body["source"] = choice["source"].clone();
            if custom {
                body["protocol"] = choice["protocol"].clone()
            }
            ("POST", "providers".into())
        };
        self.mutate(
            method,
            self.setting_path(&path),
            body,
            w,
            cx,
            |a, _, w, cx| {
                a.dismiss(w, cx);
                a.load_providers(w, cx)
            },
        )
    }
    pub(super) fn provider_dialog(&self, w: &Window, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let f = &self.form;
        let item = &f.choices[0];
        let creating = f.target.is_empty();
        let enabled = !self.busy && f.valid_provider(cx);
        let title = if creating {
            tr("addAPI")
        } else {
            format!("{} · {}", tr("edit"), item.s("name"))
        };
        let edit = |name: &str| ui::form::input(&f.fields[name], self.busy, c, w, cx);
        let choose = |which: Pick| {
            let key = which.clone();
            option_line(
                if which == Pick::ApiSource {
                    "api-source"
                } else {
                    "protocol"
                },
                None,
                self.provider_title(&which),
                c,
                cx,
                move |a, w, cx| {
                    if creating && !a.busy {
                        a.pick(key.clone(), w, cx)
                    }
                },
            )
            .relative()
            .h(px(38.))
            .flex_1()
            .child(f.target_view(which))
            .when(!creating || self.busy, |v| {
                v.tab_stop(false).opacity(0.6).cursor_default()
            })
        };
        let mut fields = ui::form::fields("provider-fields", w);
        if creating || can(item, "rename") {
            fields = fields.child(ui::form::field("spaceName", creating, c).child(edit("name")))
        }
        if creating {
            fields = fields
                .child(ui::form::field("aPIConnection", false, c).child(choose(Pick::ApiSource)))
        }
        if item.s("source") == "custom" {
            fields = fields
                .child(ui::form::field("apiProtocol", false, c).child(choose(Pick::ApiProtocol)))
                .child(ui::form::field("apiBaseUrl", false, c).child(edit("url")));
        }
        if creating || can(item, "rotate_key") {
            fields = fields.child(ui::form::field("aPIKey", false, c).child(edit("key")))
        }
        ui::form::sheet(
            icon("server", 20., c.text),
            title,
            fields,
            first(&self.error, self.data("presets").s("error")),
            Some(ui::form::submit_button(
                tr(if self.busy { "saving" } else { "save" }),
                enabled,
                c,
                cx,
                Self::submit_form,
            )),
            c,
            cx,
        )
    }
}
