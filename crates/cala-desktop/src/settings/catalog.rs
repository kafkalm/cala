use super::*;
use forms::{Pick, effort, permission_text};

/// Keep the protocol-specific model id next to each offer. A display id shared
/// by the subscription and two APIs isn't necessarily valid on all three.
fn merge_catalogs(providers: &[Value], results: &[Value]) -> Value {
    let mut models = Vec::<Value>::new();
    let mut index = HashMap::new();
    let mut errors = vec![];
    for (p, answer) in providers.iter().zip(results) {
        if !answer.s("error").is_empty() {
            errors.push(format!("{} · {}", p.s("name"), answer.s("error")))
        }
        for entry in answer["models"].items() {
            let id = first(entry.s("match_id"), entry.s("id"));
            let i=*index.entry(id).or_insert_with(||{
                models.push(json!({"id":id,"name":first(entry.s("name"),id),"aliases":[],"reasoning_efforts":[],
                 "service_tiers":[],"offers":[],"is_default":p.s("kind")!="api"&&entry.yes("is_default")}));
                models.len()-1
            });
            let model = &mut models[i];
            model["aliases"]
                .as_array_mut()
                .unwrap()
                .push(entry["id"].clone());
            for option in entry["accounts"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or(std::slice::from_ref(entry))
            {
                for key in ["reasoning_efforts", "service_tiers"] {
                    let values = model[key].as_array_mut().unwrap();
                    for v in option[key].items().iter().chain(entry[key].items()) {
                        if !values.contains(v) {
                            values.push(v.clone())
                        }
                    }
                }
                model["offers"].as_array_mut().unwrap().push(json!({"provider":p["id"],"name":p["name"],
                    "account":if entry["accounts"].is_array(){option.s("id")}else{""},"api":p.s("kind")=="api",
                    "model":entry["id"],"levels":option["reasoning_efforts"],"tiers":option["service_tiers"],"default_service_tier":option["default_service_tier"]}));
            }
        }
    }
    let api_catalogs = providers
        .iter()
        .zip(results)
        .filter(|(p, _)| p.s("kind") == "api")
        .map(|(p, v)| (p.s("id").to_owned(), v.clone()))
        .collect::<serde_json::Map<_, _>>();
    json!({"models":models,"error":errors.join("\n"),"api_catalogs":api_catalogs})
}
fn compatible(offer: &Value, selection: &Value) -> bool {
    let level = selection.s("reasoning_effort");
    let tier = selection.s("service_tier");
    (level.is_empty()
        || offer["levels"]
            .items()
            .iter()
            .any(|v| v == level || v.s("id") == level))
        && (tier.is_empty()
            || offer["tiers"]
                .items()
                .iter()
                .any(|v| tier == "default" || v.s("id") == tier || v == tier))
}
// A provider can be selected before its catalog has loaded. Only retain
// settings supported by one and the same offer on the destination.
fn switch_source(choice: &Value, model: &Value, key: &str) -> Value {
    let mut next = choice.clone();
    next["provider_id"] = json!(key);
    let offers = model["offers"]
        .items()
        .iter()
        .filter(|o| o.s("provider") == key && !choice.s("model").is_empty());
    let mut effort = choice.clone();
    effort["service_tier"] = Value::Null;
    let keep = offers.clone().any(|o| compatible(o, &effort));
    if !keep {
        next["reasoning_effort"] = Value::Null;
    }
    let mut candidates = offers.filter(|o| !keep || compatible(o, &effort));
    let matched = candidates.clone().find(|o| compatible(o, &next));
    if matched.is_none() {
        next["service_tier"] = Value::Null;
    }
    next["model"] = matched
        .or_else(|| candidates.next())
        .map_or(Value::Null, |o| o["model"].clone());
    next
}
fn picker_catalog(data: &Value, choice: &Value) -> Value {
    let api = &data["api_catalogs"][choice.s("provider_id")];
    if api.is_object() {
        api.clone()
    } else {
        data.clone()
    }
}
fn match_model<'a>(catalog: &'a Value, choice: &Value) -> &'a Value {
    let id = choice.s("model");
    let provider = choice.s("provider_id");
    catalog["models"]
        .items()
        .iter()
        .find(|m| {
            if id.is_empty() {
                m.yes("is_default")
            } else {
                m.s("id") == id
                    || m["offers"]
                        .items()
                        .iter()
                        .any(|o| o.s("provider") == provider && o.s("model") == id)
            }
        })
        .unwrap_or(&Value::Null)
}
impl Cala {
    fn providers_for(&self, id: &str) -> Vec<Value> {
        let mut rows = vec![
            self.account_source(id)
                .cloned()
                .unwrap_or_else(|| json!({"id":format!("native-{id}"),"name":tr("default")})),
        ];
        rows.extend(
            self.data("providers")["providers"]
                .items()
                .iter()
                .filter(|p| p.s("kind") == "api" && p["agents"].items().iter().any(|a| a == id))
                .cloned(),
        );
        rows
    }
    pub(super) fn load_catalogs(&mut self, w: &mut Window, cx: &mut Cx) {
        let ids: Vec<_> = self.data("installed")["agents"]
            .items()
            .iter()
            .filter(|a| a.yes("installed"))
            .map(|a| a.s("id").to_owned())
            .collect();
        for id in ids {
            if !self.data("installed")["defaults"].is_object() {
                self.load(
                    &format!("defaults-{id}"),
                    &self.setting_path(&format!("agents/{}/defaults", enc(&id))),
                    w,
                    cx,
                )
            }
            self.load_agent_catalog(&id, w, cx)
        }
    }
    pub(crate) fn load_agent_catalog(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let key = format!("catalog-{id}");
        let host = self.preferences.software.host.clone();
        let providers = self.providers_for(id);
        let paths: Vec<_> = providers
            .iter()
            .map(|p| {
                routed(
                    &host,
                    &format!("agents/{}/models?provider_id={}", enc(id), enc(p.s("id"))),
                )
            })
            .collect();
        let agent = id.to_owned();
        self.latest_job(
            key.clone(),
            w,
            cx,
            move |core| {
                let catalogs: Vec<_> = paths
                    .iter()
                    .map(|p| {
                        core.get(p)
                            .unwrap_or_else(|e| json!({"error":e.to_string()}))
                    })
                    .collect();
                Ok(merge_catalogs(&providers, &catalogs))
            },
            move |a, res, w, cx| {
                if a.preferences.software.host != host {
                    return;
                }
                if let Ok(data) = res {
                    if a.form.kind == Kind::DefaultModel && a.form.target == agent {
                        let visible = picker_catalog(&data, &a.form.choices[0]);
                        a.queries.insert("models".into(), visible);
                        a.center_model(0, w, cx)
                    }
                    a.queries.insert(key, data);
                    cx.notify()
                }
            },
        )
    }
    fn default_choice(&self, id: &str) -> Value {
        let saved = &self.data("installed")["defaults"];
        let mut value = if saved.is_object() {
            saved[id].clone()
        } else {
            self.data(&format!("defaults-{id}"))["selection"].clone()
        };
        value["agent"] = json!(id);
        value["permission_mode"] = self.installed_agent(id)["launch"]["permission_mode"].clone();
        if value.s("provider_id").is_empty() || value.s("provider_id") == format!("native-{id}") {
            value["provider_id"] = self
                .account_source(id)
                .map_or_else(|| json!(format!("native-{id}")), |p| p["id"].clone());
        }
        value
    }
    fn edit_default(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let models = self.data(&format!("catalog-{id}")).clone();
        let mut choice = self.default_choice(id);
        let providers = self.providers_for(id);
        let custom_route = providers
            .iter()
            .any(|p| p.s("kind") == "api" && p.s("id") == choice.s("provider_id"));
        if !custom_route && !choice.s("model").is_empty() {
            let model = match_model(&models, &choice);
            if !model.is_null() {
                choice["model"] = model["id"].clone()
            }
        }
        self.queries
            .insert("models".into(), picker_catalog(&models, &choice));
        self.queries.insert(
            "agent-providers".into(),
            json!({"providers":providers.iter().filter(|p|!custom_route||p.s("id")==choice.s("provider_id")).collect::<Vec<_>>()}),
        );
        self.form = Default::default();
        self.form.kind = Kind::DefaultModel;
        self.form.host = self.preferences.software.host.clone();
        self.form.target = id.into();
        self.form.choices.push(choice);
        self.show(Panel::Form, w, cx);
        self.pick(Pick::Agent(0), w, cx)
    }
    pub(crate) fn save_default(
        &mut self,
        mut choice: Value,
        permission: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let agent = choice.s("agent").to_owned();
        let id = enc(&agent);
        let base = format!("agents/{id}");
        let (method, path, body) = if permission {
            let launch = &self.installed_agent(&agent)["launch"];
            let env: serde_json::Map<_, _> = launch["environment"]
                .items()
                .iter()
                .filter_map(Value::as_str)
                .map(|k| (k.to_owned(), Value::Null))
                .collect();
            (
                "PUT",
                format!("{base}/launch"),
                json!({"permission_mode":choice["permission_mode"],"arguments":launch["arguments"],"environment":env}),
            )
        } else {
            let catalog = self.data(&format!("catalog-{agent}"));
            let model = match_model(catalog, &choice);
            let provider = choice.s("provider_id");
            let native = self.providers_for(&agent)[0].s("id").to_owned();
            if choice.s("model").is_empty()
                && choice.s("service_tier").is_empty()
                && provider == native
            {
                ("DELETE", format!("{base}/defaults"), Value::Null)
            } else {
                if !choice.s("model").is_empty() && provider == native && !model.is_null() {
                    let Some(offer) = model["offers"]
                        .items()
                        .iter()
                        .filter(|o| compatible(o, &choice))
                        .min_by_key(|o| o.s("provider") != provider)
                    else {
                        self.error = tr("unavailable");
                        return;
                    };
                    choice["provider_id"] = offer["provider"].clone();
                    choice["model"] = offer["model"].clone()
                }
                choice.as_object_mut().unwrap().retain(|k, v| {
                    !v.is_null() && !matches!(k.as_str(), "agent" | "permission_mode")
                });
                ("PUT", format!("{base}/defaults"), choice)
            }
        };
        self.mutate(
            method,
            self.setting_path(&path),
            body,
            w,
            cx,
            move |a, _, w, cx| {
                a.default_model_saved(w, cx);
                a.load_installed(false, w, cx)
            },
        )
    }
}

fn source_name(pool: &Value) -> String {
    let mut text = pool.s("name").to_owned();
    if !pool.yes("terminal_login") {
        text += &tr("plan")
    }
    text
}
fn offer_count(accounts: usize, apis: usize) -> String {
    [
        (accounts, "modelOneAccount", "modelAccountCount"),
        (apis, "modelOneApi", "modelApiCount"),
    ]
    .into_iter()
    .filter(|(n, _, _)| *n != 0)
    .map(|(n, one, many)| tr(if n == 1 { one } else { many }).replace("{count}", &n.to_string()))
    .collect::<Vec<_>>()
    .join(" · ")
}
impl Cala {
    pub(crate) fn offer_summary(&self, source: &str, list: &[&Value]) -> String {
        if let [offer] = list {
            if offer.yes("api") {
                return format!("{} API", offer.s("name"));
            }
            let account = self.data(&format!("accounts-{source}"))["accounts"]
                .items()
                .iter()
                .find(|a| a.s("id") == offer.s("account"));
            return account.map_or_else(
                || offer.s("name").to_owned(),
                |a| {
                    if a.yes("is_default") {
                        tr("defaultAccount")
                    } else {
                        a.s("name").into()
                    }
                },
            );
        }
        let apis = list.iter().filter(|o| o.yes("api")).count();
        offer_count(list.len() - apis, apis)
    }
    pub(super) fn default_controls(
        &self,
        id: &str,
        agent: &str,
        cx: &Cx,
    ) -> (Stateful<Div>, Option<Stateful<Div>>) {
        let c = self.colors;
        let choice = self.default_choice(id);
        let permission = choice.s("permission_mode");
        let catalog = self.data(&format!("catalog-{id}"));
        let model = match_model(catalog, &choice);
        let name = if choice.s("model").is_empty() {
            tr("defaultModel")
        } else {
            first(model.s("name"), choice.s("model")).to_string()
        };
        let mut details = vec![];
        if !choice.s("reasoning_effort").is_empty() {
            details.push(effort(choice.s("reasoning_effort")))
        }
        if !permission.is_empty() {
            details.push(permission_text(permission))
        }
        let key = id.to_owned();
        let button = trigger("model", cx, move |a, w, cx| a.edit_default(&key, w, cx))
            .aria_label(format!("{agent} · {} · {name}", tr("modelLabel")))
            .flex_1()
            .rounded(px(9.))
            .h(px(50.))
            .px(px(8.))
            .when(
                self.form.kind == Kind::DefaultModel
                    && self.form.target == id
                    && self.form.picker.is_some(),
                |v| v.bg(c.text.opacity(0.07)),
            )
            .hover(move |v| v.bg(c.selected))
            .child(
                col()
                    .gap(px(2.))
                    .flex_1()
                    .child(
                        row()
                            .gap(px(7.))
                            .child(strong(name, 14., c.text).line_height(px(21.)))
                            .children(speed_mark(choice.s("service_tier"), c.text))
                            .child(icon("chevron-down", 14., c.text)),
                    )
                    .child(
                        label(
                            details.join(" · "),
                            12.,
                            if permission == "full_access" {
                                c.red
                            } else {
                                c.sub
                            },
                        )
                        .line_height(px(19.)),
                    ),
            );
        let route = self.account_source(id).map(|pool| {
            let source = pool.s("source");
            let provider = choice.s("provider_id");
            let policy = self.data(&format!("policy-{source}"));
            let auto = provider == pool.s("id") && policy.yes("auto_switch");
            let primary = self.data("providers")["providers"]
                .items()
                .iter()
                .find(|p| p.s("id") == provider && p.s("kind") == "api");
            let name = if auto {
                tr("autoSwitch")
            } else if let Some(api) = primary {
                format!("{} API", api.s("name"))
            } else {
                source_name(pool)
            };
            let mut active = model["offers"]
                .items()
                .iter()
                .filter(|o| {
                    compatible(o, &choice)
                        && (o.s("provider") == provider
                            || auto && policy["api_fallbacks"].items().contains(&o["provider"]))
                })
                .collect::<Vec<_>>();
            if !auto {
                active.truncate(1)
            }
            let status = if primary.is_some() {
                first(choice.s("model"), &tr("defaultModel")).to_owned()
            } else if active.is_empty() {
                tr(if catalog.is_null() {
                    "loadingModels"
                } else if choice.s("model").is_empty() {
                    "default"
                } else {
                    "unavailable"
                })
            } else {
                self.offer_summary(source, &active)
            };
            let key = id.to_owned();
            trigger("route", cx, move |a, w, cx| {
                a.show(Panel::Route(key.clone()), w, cx)
            })
            .aria_label(format!("{agent} · {} · {name}", tr("modelSource")))
            .h(px(50.))
            .rounded(px(9.))
            .px(px(8.))
            .when(
                matches!(&self.panel,Some(Panel::Route(key)) if key==id),
                |v| v.bg(c.selected),
            )
            .hover(move |v| v.bg(c.selected))
            .child(
                col()
                    .gap(px(2.))
                    .flex_1()
                    .child(
                        row()
                            .gap(px(7.))
                            .when(auto, |v| v.child(icon("refresh-cw", 14., c.accent)))
                            .child(
                                strong(name, 14., if auto { c.accent } else { c.text })
                                    .line_height(px(21.)),
                            )
                            .child(icon("chevron-right", 14., c.sub)),
                    )
                    .child(label(status, 12., c.sub).line_height(px(19.))),
            )
        });
        (button, route)
    }
    pub(super) fn change_policy(
        &mut self,
        source: &str,
        toggle_id: Option<&str>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let key = format!("policy-{source}");
        let policy = self.data(&key);
        if !policy["auto_switch"].is_boolean() {
            return;
        }
        let mut ids = policy["api_fallbacks"].items().to_vec();
        if let Some(id) = toggle_id {
            if ids.iter().any(|v| v == id) {
                ids.retain(|v| v != id)
            } else {
                ids.push(json!(id))
            }
        }
        let body = json!({"auto_switch":policy.yes("auto_switch")^toggle_id.is_none(),"api_fallbacks":ids});
        let path = self.setting_path(&format!("subscriptions/{}/policy", enc(source)));
        self.mutate("PUT", path, body, w, cx, move |a, result, _, _| {
            a.queries.insert(key, result);
        })
    }
    pub(crate) fn route_view(&self, id: &str, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let mut card = popup("routes", 335., c)
            .max_w(px(335.))
            .max_h(px(455.))
            .overflow_y_scroll()
            .rounded(px(14.))
            .border_color(c.seam)
            .gap(px(4.));
        let Some(pool) = self.account_source(id) else {
            return card;
        };
        let source = pool.s("source").to_string();
        let policy = self.data(&format!("policy-{source}"));
        let enabled = policy["api_fallbacks"].items();
        let choice = self.default_choice(id);
        let catalog = self.data(&format!("catalog-{id}"));
        let model = match_model(catalog, &choice);
        let primary = choice.s("provider_id");
        let auto = policy.yes("auto_switch");
        if primary == pool.s("id") {
            let key = source.clone();
            card = card.child(
                action("auto", cx, move |a, w, cx| {
                    a.change_policy(&key, None, w, cx)
                })
                .h(px(40.))
                .px(px(8.))
                .child(label(tr("autoSwitch"), 13., c.text))
                .child(spacer())
                .switch_label(tr("autoSwitch"), auto)
                .child(toggle(auto, c)),
            )
        }
        let apis = self.providers_for(id);
        let accounts = model["offers"]
            .items()
            .iter()
            .filter(|o| !o.yes("api") && compatible(o, &choice))
            .map(|o| o.s("name"))
            .collect::<Vec<_>>()
            .join(" · ");
        for source in &apis {
            let key = source.s("id");
            let value = switch_source(&choice, model, key);
            let api = source.s("kind") == "api";
            let name = if api {
                format!("{} · API", source.s("name"))
            } else {
                source_name(pool)
            };
            let selected = primary == key;
            card = card.child(
                action(format!("select-{key}"), cx, move |a, w, cx| {
                    if !selected {
                        a.save_default(value.clone(), false, w, cx)
                    }
                })
                .h(px(37.))
                .flex_none()
                .gap(px(8.))
                .px(px(8.))
                .rounded(px(8.))
                .when(primary == key, |s| s.bg(c.accent.opacity(0.12)))
                .when(primary != key, |s| s.hover(move |s| s.bg(c.selected)))
                .child(icon(
                    "check",
                    15.,
                    if primary == key {
                        c.accent
                    } else {
                        transparent_black()
                    },
                ))
                .child(
                    label(name, 14., if primary == key { c.accent } else { c.text })
                        .font_weight(FontWeight::MEDIUM)
                        .flex_1(),
                )
                .when(!api, |s| {
                    s.child(label(accounts.clone(), 12., c.sub).max_w(relative(0.48)))
                }),
            )
        }
        let apis = apis
            .iter()
            .filter(|p| {
                p.s("kind") == "api"
                    && model["offers"]
                        .items()
                        .iter()
                        .any(|o| o.s("provider") == p.s("id") && compatible(o, &choice))
            })
            .collect::<Vec<_>>();
        if auto && primary == pool.s("id") && !apis.is_empty() {
            card = card.child(strong(tr("apiFallbacks"), 13., c.text).p(px(8.)));
            for api in apis {
                let is_on = enabled.contains(&api["id"]);
                let key = api.s("id").to_string();
                let s = source.clone();
                card = card.child(
                    action(format!("backup-{key}"), cx, move |a, w, cx| {
                        a.change_policy(&s, Some(&key), w, cx)
                    })
                    .h(px(40.))
                    .px(px(8.))
                    .child(label(api.s("name").to_string(), 13., c.text))
                    .child(spacer())
                    .switch_label(api.s("name").to_owned(), is_on)
                    .child(toggle(is_on, c)),
                )
            }
        }
        if !policy.s("error").is_empty() {
            card = card.child(
                action("retry", cx, move |a, w, cx| {
                    let path = a.setting_path(&format!("subscriptions/{}/policy", enc(&source)));
                    a.load(&format!("policy-{source}"), &path, w, cx)
                })
                .child(label(tr("retry"), 13., c.red).p(px(10.))),
            )
        }
        card
    }
}

#[cfg(test)]
mod tests {
    use super::{Fields, Value, compatible, json, match_model, merge_catalogs};
    #[test]
    fn select_source_before_models_and_drop_unsupported_settings() {
        let choice =
            json!({"agent":"codex","model":"a","reasoning_effort":"high","service_tier":"fast"});
        let empty = super::switch_source(&choice, &Value::Null, "api");
        assert_eq!(empty["provider_id"], "api");
        assert!(
            empty["model"].is_null()
                && empty["reasoning_effort"].is_null()
                && empty["service_tier"].is_null()
        );
        let model = json!({"offers":[{"provider":"api","model":"low","levels":["low"],"tiers":["fast"]},{"provider":"api","model":"hi","levels":["high"]}]});
        let selected = super::switch_source(&choice, &model, "api");
        assert_eq!(selected["model"], "hi");
        assert_eq!(selected["reasoning_effort"], "high");
        assert!(selected["service_tier"].is_null());
    }
    #[test]
    fn combines_model_aliases_without_using_unknown_tiers() {
        let sources = [
            json!({"id":"pool","name":"Team","kind":"subscription"}),
            json!({"id":"api","name":"Gateway","kind":"api"}),
        ];
        let pool = json!({"models":[{"id":"native-fast","match_id":"fast","name":"Speed","is_default":true,
            "accounts":[{"id":"one","reasoning_efforts":["high"],"service_tiers":[{"id":"fast"}]},{"id":"two","reasoning_efforts":["low"]}]}]});
        let api = json!({"models":[{"id":"api-fast","match_id":"fast","reasoning_efforts":["high","xhigh"]}]});
        let catalog = merge_catalogs(&sources, &[pool, api]);
        let choice = json!({"model":"api-fast","provider_id":"api","reasoning_effort":"high","service_tier":"fast"});
        let m = match_model(&catalog, &choice);
        assert_eq!(catalog["models"].items().len(), 1);
        assert_eq!(m["reasoning_efforts"], json!(["high", "low", "xhigh"]));
        assert_eq!(
            m["offers"]
                .items()
                .iter()
                .filter(|o| compatible(o, &choice))
                .map(|o| o.s("account"))
                .collect::<Vec<_>>(),
            vec!["one"]
        );
        assert_eq!(match_model(&catalog, &Value::Null).s("id"), "fast");
    }
}
