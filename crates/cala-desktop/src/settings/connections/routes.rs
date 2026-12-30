use super::*;

#[derive(Default)]
pub(super) struct Routes {
    pub(super) filter: Option<Entity<InputState>>,
    details: HashMap<String, Value>,
    pub(super) loading: HashSet<String>,
    pub(super) errors: HashMap<String, String>,
    pub(super) menu: String,
    pub(super) search: Option<Entity<InputState>>,
    pub(super) selected_only: bool,
    pub(super) confirm: Option<(String, Value)>,
}

pub(super) fn scanning(route: &Value) -> bool {
    !route.s("grant").is_empty()
        && matches!(route["authorization"].s("phase"), "" | "starting" | "scan")
}
pub(super) fn role_patch(personal: bool) -> Value {
    if personal {
        json!({"role":"personal","visibility":"private","replace_personal":true})
    } else {
        json!({"role":"project","visibility":"private","authorize":false})
    }
}
pub(super) fn personal(rows: &[Value]) -> Option<&Value> {
    rows.iter().find(|b| b["route"].s("role") == "personal")
}
impl Cala {
    pub(super) fn connection_catalog(&mut self, w: &mut Window, cx: &mut Cx) {
        let path = self.setting_path("connection-catalog?profiles=true");
        self.latest_job(
            "connection-catalog",
            w,
            cx,
            move |core| core.get(&path),
            |a, response, w, cx| {
                let catalog = response.unwrap_or_else(|e| json!({"error":e.to_string()}));
                let rows = catalog["feishu"].items();
                let routes = &mut a.preferences.connections.routes;
                if rows.len() >= 6 && routes.filter.is_none() {
                    let input = ui::form::entry("", &tr("filterBotsPlaceholder"), false, w, cx);
                    ui::form::bind(&input, w, cx, |_, _, _, _| {}, |_, _, _, _| {});
                    routes.filter = Some(input);
                }
                let mut hydrate = vec![];
                for bot in rows {
                    let id = bot.s("id");
                    let route = &bot["route"];
                    if route.is_null()
                        || scanning(route)
                        || (!projects::route_ids(route).is_empty()
                            && !routes.details.contains_key(id))
                    {
                        hydrate.push(id.to_owned());
                    }
                }
                a.queries.insert("connection-catalog".into(), catalog);
                for id in hydrate {
                    a.read_route(&id, w, cx)
                }
                if let Some(brand) = a.preferences.connections.pending_brand.take()
                    && a.page == Page::Settings(2)
                    && a.panel.is_none()
                    && a.preferences_host().is_empty()
                {
                    let catalog = a.data("connection-catalog");
                    if catalog.s("error").is_empty() {
                        let (slot, exists) = primary_account(catalog, brand);
                        a.configure_connection(brand, if exists { slot } else { "" }, w, cx)
                    } else {
                        a.error = catalog.s("error").to_owned()
                    }
                }
                cx.notify();
            },
        )
    }

    pub(super) fn poll_personal(&mut self, w: &mut Window, cx: &mut Cx) {
        if let Some(bot) = personal(self.data("connection-catalog")["feishu"].items())
            && scanning(&bot["route"])
            && !self.busy
        {
            let id = bot.s("id").to_owned();
            self.read_route(&id, w, cx);
        }
    }

    pub(super) fn read_route(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let routes = &mut self.preferences.connections.routes;
        if !routes.loading.insert(id.to_owned()) {
            return;
        }
        let host = self.preferences_host().to_owned();
        let path = self.setting_path(&projects::route_path(id));
        let id = id.to_owned();
        self.latest_job(
            format!("feishu-route-{id}"),
            w,
            cx,
            move |core| core.get(&path),
            move |a, result, _, cx| {
                if a.preferences_host() != host {
                    return;
                }
                let routes = &mut a.preferences.connections.routes;
                routes.loading.remove(&id);
                match result {
                    Ok(detail) => {
                        routes.errors.remove(&id);
                        if let Some(bot) = a.queries.get_or_default("connection-catalog")["feishu"]
                            .as_array_mut()
                            .and_then(|rows| rows.iter_mut().find(|b| b.s("id") == id))
                        {
                            bot["route"] = detail.clone();
                        }
                        routes.details.insert(id, detail);
                    }
                    Err(e) => {
                        routes.errors.insert(id, e.to_string());
                    }
                }
                cx.notify()
            },
        )
    }

    pub(super) fn save_route(&mut self, id: &str, body: Value, w: &mut Window, cx: &mut Cx) {
        if self.busy {
            return;
        }
        let projects = body.get("project_ids").cloned();
        let host = self.preferences_host().to_owned();
        let path = self.setting_path(&projects::route_path(id));
        let id = id.to_owned();
        let routes = &mut self.preferences.connections.routes;
        routes.confirm = None;
        routes.errors.remove(&id);
        self.mutate_result("POST", path, body, w, cx, move |a, result, w, cx| {
            if a.preferences_host() != host {
                return;
            }
            let routes = &mut a.preferences.connections.routes;
            if let Err(e) = result {
                routes.errors.insert(id, e.to_string());
                return;
            }
            if let Some(ids) = projects {
                // Keep the picker in place while Core refreshes the bound group counts.
                if let Some(detail) = routes.details.get_mut(&id) {
                    detail["project_ids"] = ids.clone()
                }
                if let Some(bot) = a.queries.get_or_default("connection-catalog")["feishu"]
                    .as_array_mut()
                    .and_then(|rows| rows.iter_mut().find(|b| b.s("id") == id))
                {
                    bot["route"]["project_ids"] = ids;
                }
            } else if matches!(a.panel, Some(Panel::Destination("bot-link" | "bot-role"))) {
                a.dismiss(w, cx);
            }
            a.preferences.connections.routes.loading.remove(&id);
            a.read_route(&id, w, cx);
            a.connection_catalog(w, cx);
        })
    }

    pub(super) fn bot_menu(&mut self, kind: &'static str, id: &str, w: &mut Window, cx: &mut Cx) {
        if self.busy {
            return;
        }
        let routes = &mut self.preferences.connections.routes;
        routes.menu = id.into();
        routes.confirm = None;
        routes.selected_only = false;
        routes.errors.remove(id);
        self.show(Panel::Destination(kind), w, cx);
        if kind == "bot-projects" {
            let search = ui::form::entry("", &tr("searchProjectsPlaceholder"), false, w, cx);
            ui::form::bind(&search, w, cx, |_, _, _, _| {}, |_, _, _, _| {});
            search.update(cx, |s, cx| s.focus(w, cx));
            self.preferences.connections.routes.search = Some(search);
            self.read_route(id, w, cx);
        }
    }

    pub(super) fn route_detail(&self, id: &str) -> &Value {
        self.preferences
            .connections
            .routes
            .details
            .get(id)
            .unwrap_or(&Value::Null)
    }
    pub(super) fn route_error(&self, id: &str) -> Option<Div> {
        self.preferences
            .connections
            .routes
            .errors
            .get(id)
            .map(|msg| {
                div()
                    .text_color(self.colors.red)
                    .text_size(ty::CONTROL.size())
                    .child(msg.clone())
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn native_setup_uses_only_the_latest_catalog() {
        let mut queries = crate::workspace::Queries::default();
        let key = "connection-catalog";
        let feishu = queries.begin(key);
        let lark = queries.begin(key);
        assert!(!queries.finish(feishu));
        assert!(queries.finish(lark));
        let catalog = json!({"feishu":[{"id":"lark","route":{"role":"personal"}}]});
        assert_eq!(primary_account(&catalog, "lark"), ("lark", true));
        assert_eq!(primary_account(&catalog, "feishu"), ("default", false));
    }

    #[test]
    fn feishu_personal_role_and_grant_are_independent_of_project_selection() {
        assert_eq!(
            role_patch(true),
            json!({"role":"personal","visibility":"private","replace_personal":true})
        );
        assert_eq!(
            role_patch(false),
            json!({"role":"project","visibility":"private","authorize":false})
        );
        assert!(!scanning(&json!({"role":"personal"})));
        assert!(scanning(
            &json!({"grant":"g","authorization":{"phase":"scan"}})
        ));
        assert!(!scanning(
            &json!({"grant":"g","authorization":{"phase":"connected"}})
        ));
    }
}
