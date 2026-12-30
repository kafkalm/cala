use super::*;

#[derive(Default)]
pub(super) struct Bots {
    pub(super) bindings: Vec<Value>,
    expanded: HashSet<String>,
    confirm: String,
    error: String,
}
fn key(bot: &Value) -> &str {
    first(bot.s("key"), bot.s("id"))
}
fn linked(bot: &Value, project: &str, bindings: &[Value]) -> bool {
    route_ids(&bot["route"]).iter().any(|id| id == project)
        || bindings.iter().any(|g| g.s("account") == key(bot))
}
fn change_membership(route: &Value, project: &str, add: bool) -> Value {
    let mut ids = route_ids(route);
    ids.retain(|id| id != project);
    if add {
        ids.push(project.into())
    }
    json!({"project_ids":ids})
}
fn destination(project: &str, space: &str, account: &str, add: bool) -> Value {
    json!({"host":owner(project),"project":forms::native_id(project),"space":space,"platform":"feishu","account":account,"action":if add{"add"}else{"remove"}})
}
fn save_each(
    targets: Vec<String>,
    mut save: impl FnMut(&str) -> anyhow::Result<Value>,
) -> (Vec<String>, String) {
    let mut failed = Vec::new();
    let mut error = String::new();
    for id in targets {
        if let Err(e) = save(&id) {
            if error.is_empty() {
                error = e.to_string()
            }
            failed.push(id);
        }
    }
    (failed, error)
}
impl Cala {
    fn feishu_accounts(&self, enabled: bool) -> Vec<&Value> {
        let allowed = &self.space()["feishu_connections"];
        let p = &self.preferences.project;
        let id = forms::native_id(&p.id);
        self.data("project-connections")["feishu"]
            .items()
            .iter()
            .filter(|b| {
                (allowed.is_null() || allowed.items().iter().any(|v| v == key(b)))
                    && linked(b, &id, &p.bots.bindings) == enabled
            })
            .collect()
    }
    pub(super) fn load_missing_routes(&mut self, w: &mut Window, cx: &mut Cx) {
        let missing = self.data("project-connections")["feishu"]
            .items()
            .iter()
            .filter(|b| b["route"].is_null())
            .map(|b| key(b).to_owned())
            .collect::<Vec<_>>();
        for account in missing {
            let path = route_path(&account);
            let project = self.preferences.project.id.clone();
            self.latest_job(
                format!("project-route-{account}"),
                w,
                cx,
                move |core| core.get(&path),
                move |a, res, _, cx| {
                    if a.preferences.project.id != project {
                        return;
                    }
                    if let Ok(route) = res
                        && let Some(bot) = a.queries.get_or_default("project-connections")["feishu"]
                            .as_array_mut()
                            .and_then(|bots| {
                                bots.iter_mut()
                                    .find(|b| key(b) == account && b["route"].is_null())
                            })
                    {
                        bot["route"] = route;
                        cx.notify()
                    }
                },
            );
        }
    }

    fn change_project_bot(&mut self, account: &str, add: bool, w: &mut Window, cx: &mut Cx) {
        if self.busy || self.preferences.project.saving {
            return;
        }
        if add {
            self.dismiss(w, cx)
        }
        let p = &mut self.preferences.project;
        p.bots.error.clear();
        p.bots.confirm.clear();
        p.groups = Groups::default();
        let project = p.id.clone();
        let groups = p
            .bots
            .bindings
            .iter()
            .filter(|g| g.s("account") == account)
            .map(|g| g.s("target").to_string())
            .collect::<Vec<_>>();
        let remote = account.contains('/') || !owner(&project).is_empty();
        let path = route_path(account);
        let mut body = destination(&project, &self.prefs.space, account, false);
        self.busy = true;
        cx.notify();
        self.job(
            w,
            cx,
            move |core| {
                // Read the full membership before editing one project, even for a peer catalog without routes.
                let route = core.get(&path)?;
                core.request(
                    "POST",
                    &path,
                    change_membership(&route, body.s("project"), add),
                )?;
                if remote && !add {
                    let (_, error) = save_each(groups, |id| {
                        body["target"] = json!(id);
                        core.request("POST", "connector-channels", body.clone())
                    });
                    anyhow::ensure!(error.is_empty(), "{error}");
                }
                Ok(())
            },
            move |a, result, w, cx| {
                a.busy = false;
                if a.preferences.project.id == project {
                    if let Err(e) = result {
                        a.preferences.project.bots.error = e.to_string()
                    }
                    a.project_channels_data(w, cx);
                    a.poll_board(true, w, cx);
                }
                cx.notify()
            },
        )
    }

    pub(in crate::settings) fn save_radar_groups(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.preferences.project.groups.radar {
            self.write_groups(None, w, cx)
        }
    }
    fn write_groups(&mut self, remove: Option<(&str, &str)>, w: &mut Window, cx: &mut Cx) {
        let p = &mut self.preferences.project;
        let g = &mut p.groups;
        let radar = remove.is_none() && g.radar;
        let (account, targets) = if let Some((account, id)) = remove {
            (account.to_string(), vec![id.to_string()])
        } else {
            (g.account.clone(), g.selected.clone())
        };
        if self.busy || p.saving || targets.is_empty() {
            return;
        }
        g.save_error.clear();
        p.bots.error.clear();
        let project = if radar {
            self.preferences.radar.project.clone()
        } else {
            p.id.clone()
        };
        let (path, mut body) = if radar {
            (
                self.radar_path("sources"),
                json!({"kind":"feishu","account":account}),
            )
        } else {
            (
                "connector-channels".to_string(),
                destination(&project, &self.prefs.space, &account, remove.is_none()),
            )
        };
        let removing = remove.is_some();
        self.busy = true;
        cx.notify();
        self.job(
            w,
            cx,
            move |core| {
                Ok(save_each(targets, |id| {
                    body["target"] = json!(id);
                    core.request("POST", &path, body.clone())
                }))
            },
            move |a, result, w, cx| {
                a.busy = false;
                cx.notify();
                let current = if radar {
                    &a.preferences.radar.project
                } else {
                    &a.preferences.project.id
                };
                if current != &project {
                    return;
                }
                let p = &mut a.preferences.project;
                let (failed, error) = match result {
                    Ok(r) => r,
                    Err(e) => {
                        p.bots.error = e.to_string();
                        return;
                    }
                };
                if removing {
                    p.bots.error = error
                } else if p.groups.account == account && p.groups.radar == radar {
                    for id in &p.groups.selected {
                        if !failed.contains(id) {
                            p.groups.excluded.insert(id.clone());
                        }
                    }
                    p.groups.selected = failed;
                    if p.groups.selected.is_empty() {
                        p.groups = Groups::default();
                        if radar {
                            a.dismiss(w, cx);
                            a.preferences.radar.sources = true;
                            if let Some(input) = &a.preferences.radar.query {
                                input.update(cx, |s, cx| s.set_value("", w, cx))
                            }
                        } else {
                            a.focus.focus(w, cx)
                        }
                    } else {
                        if radar {
                            p.groups.save_error = error
                        } else {
                            p.bots.error = error
                        }
                        p.groups.reconcile(cx);
                    }
                }
                if radar {
                    a.read_radar(w, cx)
                } else {
                    a.project_channels_data(w, cx)
                }
                a.poll_board(true, w, cx)
            },
        )
    }

    pub(super) fn project_bot_menu(&self, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let mut menu = popup("project-bots", 272., c)
            .max_h(px(304.))
            .overflow_y_scroll();
        for (i, b) in self.feishu_accounts(false).into_iter().enumerate() {
            let account = key(b).to_owned();
            menu = menu.child(
                action(("add-bot", i), cx, move |a, w, cx| {
                    a.change_project_bot(&account, true, w, cx)
                })
                .h(px(38.))
                .px(px(8.))
                .rounded(px(7.))
                .flex_none()
                .hover(move |s| s.bg(c.weak))
                .child(connections::bot_identity(b, c)),
            );
        }
        menu
    }

    pub(super) fn project_bots_view(&self, cx: &Cx) -> Div {
        let c = self.colors;
        let p = &self.preferences.project;
        let enabled = self.feishu_accounts(true);
        let available = !self.feishu_accounts(false).is_empty();
        let mut header = row()
            .gap(px(10.))
            .child(connections::brand_logo("feishu", 30., cx))
            .child(label(tr("feishuAndLark"), ty::BRAND_TITLE, c.text))
            .child(spacer());
        if available {
            header = header.child(
                trigger("add-bot", cx, |a, w, cx| {
                    if !a.busy {
                        a.show(Panel::Destination("project-bots"), w, cx)
                    }
                })
                .h(px(32.))
                .px(px(10.))
                .rounded(px(8.))
                .gap(px(6.))
                .border_1()
                .border_color(c.seam)
                .hover(move |s| s.bg(c.weak))
                .child(icon("plus", 14., c.text))
                .child(label(tr("addProjectBot"), ty::ACTION, c.text))
                .child(icon("chevron-down", 13., c.sub)),
            );
        }
        let mut view = box_view(c).p(px(20.)).gap(px(12.)).child(header);
        if !p.bots.error.is_empty() {
            view = view.child(
                div()
                    .text_color(c.red)
                    .text_size(ty::CONTROL.size())
                    .child(p.bots.error.clone()),
            )
        }
        if enabled.is_empty() {
            return view.child(label(
                tr(if available {
                    "noProjectBotsAdded"
                } else {
                    "noConnectionEnabledInThisSpace"
                }),
                ty::FIELD,
                c.sub,
            ));
        }
        for (i, bot) in enabled.into_iter().enumerate() {
            let account = key(bot);
            let mut seen = HashSet::new();
            let groups = p
                .bots
                .bindings
                .iter()
                .filter(|b| b.s("account") == account && seen.insert(b.s("target")))
                .collect::<Vec<_>>();
            let count = groups.len();
            let expanded = p.bots.expanded.contains(account);
            let adding = p.groups.account == account && !p.groups.radar;
            let bind = account.to_string();
            let remove = bind.clone();
            let mut card = col()
                .id(("project-bot", i))
                .gap(px(6.))
                .border_t_1()
                .border_color(c.seam)
                .pt(px(12.))
                .child(
                    row()
                        .gap(px(8.))
                        .child(connections::bot_identity(bot, c))
                        .child(button(
                            "bind",
                            tr("bindGroup"),
                            false,
                            c,
                            cx,
                            move |a, w, cx| {
                                if a.busy {
                                    return;
                                }
                                let p = &mut a.preferences.project;
                                p.bots.confirm.clear();
                                p.bots.error.clear();
                                if adding {
                                    p.groups = Groups::default();
                                    cx.notify();
                                    return;
                                }
                                let excluded = p
                                    .bots
                                    .bindings
                                    .iter()
                                    .filter(|b| b.s("account") == bind)
                                    .map(|g| g.s("target").to_string())
                                    .collect();
                                a.open_groups(&bind, None, excluded, w, cx)
                            },
                        ))
                        .child(button(
                            "remove",
                            tr("remove"),
                            false,
                            c,
                            cx,
                            move |a, w, cx| {
                                if a.busy {
                                    return;
                                }
                                let p = &mut a.preferences.project;
                                p.groups = Groups::default();
                                if count == 0 {
                                    a.change_project_bot(&remove, false, w, cx)
                                } else {
                                    p.bots.confirm = if p.bots.confirm == remove {
                                        String::new()
                                    } else {
                                        remove.clone()
                                    };
                                    cx.notify()
                                }
                            },
                        )),
                );
            if p.bots.confirm == account {
                let id = account.to_owned();
                card = card.child(
                    row()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_size(ty::BODY.size())
                                .flex_1()
                                .text_color(c.text)
                                .child(
                                    tr("confirmRemoveBoundBot")
                                        .replace("{name}", bot.s("name"))
                                        .replace("{count}", &count.to_string()),
                                ),
                        )
                        .child(button(
                            "cancel",
                            tr("cancelEdit"),
                            false,
                            c,
                            cx,
                            |a, _, cx| {
                                a.preferences.project.bots.confirm.clear();
                                cx.notify()
                            },
                        ))
                        .child(button(
                            "confirm",
                            tr("remove"),
                            true,
                            c,
                            cx,
                            move |a, w, cx| a.change_project_bot(&id, false, w, cx),
                        ))
                        .bg(c.red),
                );
            }
            for (j, g) in groups
                .into_iter()
                .take(if expanded { count } else { 4 })
                .enumerate()
            {
                let target = g.s("target").to_owned();
                let account = account.to_owned();
                let name = first(g.s("name"), &target).to_string();
                card = card.child(
                    row()
                        .id(("bound", j))
                        .gap(px(8.))
                        .pl(px(12.))
                        .h(px(36.))
                        .child(group_avatar(g, c))
                        .child(label(name, ty::BODY, c.text).flex_1())
                        .child(button(
                            "unbind",
                            tr("unbind"),
                            false,
                            c,
                            cx,
                            move |a, w, cx| a.write_groups(Some((&account, &target)), w, cx),
                        )),
                );
            }
            if !expanded && count > 4 {
                let id = account.to_owned();
                card = card.child(
                    action("more", cx, move |a, _, cx| {
                        a.preferences.project.bots.expanded.insert(id.clone());
                        cx.notify()
                    })
                    .p(px(6.))
                    .child(label(
                        tr("showMoreGroups").replace("{count}", &(count - 4).to_string()),
                        ty::CONTROL,
                        c.accent,
                    )),
                );
            }
            if adding {
                let count = self.feishu_selection_count();
                card = card.child(self.feishu_group_picker(cx)).child(
                    row()
                        .gap(px(8.))
                        .justify_end()
                        .child(button(
                            "cancel",
                            tr("cancelEdit"),
                            false,
                            c,
                            cx,
                            |a, w, cx| {
                                if !a.busy {
                                    a.preferences.project.groups = Groups::default();
                                    a.focus.focus(w, cx);
                                    cx.notify()
                                }
                            },
                        ))
                        .child(
                            button(
                                "add",
                                if self.busy {
                                    tr("saving")
                                } else if count == 0 {
                                    tr("add")
                                } else {
                                    format!("{} ({count})", tr("add"))
                                },
                                true,
                                c,
                                cx,
                                |a, w, cx| a.write_groups(None, w, cx),
                            )
                            .when(count == 0 || self.busy, |v| v.opacity(0.5).tab_stop(false)),
                        ),
                );
            }
            view = view.child(card);
        }
        view
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn feishu_project_edits_leave_other_memberships_and_personal_role_alone() {
        let route = json!({"role":"personal","visibility":"original","project_ids":["a","b"]});
        assert_eq!(
            change_membership(&route, "a", false),
            json!({"project_ids":["b"]})
        );
        assert_eq!(
            change_membership(&json!({"project":"a"}), "b", true),
            json!({"project_ids":["a","b"]})
        );
        assert_eq!(
            route_path("peer/lark"),
            "hosts/peer/connectors/feishu/route?account=lark"
        );
        let body = destination(r#"["executor","project"]"#, "space", "lark", false);
        assert_eq!(
            body,
            json!({"project":"project","host":"executor","space":"space","platform":"feishu","account":"lark","action":"remove"})
        );
    }
    #[test]
    fn feishu_failed_groups_are_the_only_retry_targets() {
        let mut writes = vec![];
        let (failed, message) =
            save_each(vec!["one".into(), "two".into(), "three".into()], |target| {
                writes.push(target.to_string());
                anyhow::ensure!(target != "two", "unavailable");
                Ok(Value::Null)
            });
        assert_eq!(writes, vec!["one", "two", "three"]);
        assert_eq!(failed, vec!["two"]);
        assert_eq!(message, "unavailable");
    }
}
