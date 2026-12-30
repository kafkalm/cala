use super::*;

#[derive(Default)]
pub(super) struct Accounts {
    pub(super) edit: Option<Edit>,
    waiting: HashMap<String, String>,
    polling: bool,
    hint: HashMap<String, String>,
}
fn inactive(v: Stateful<Div>) -> Stateful<Div> {
    v.tab_stop(false).cursor_default().opacity(0.48)
}
pub(super) struct Edit {
    source: String,
    id: String,
    name: Entity<InputState>,
    login: String,
    original: String,
    ready: bool,
    plan: String,
    hint: String,
}
impl Edit {
    fn can_save(&self, cx: &App) -> bool {
        if self.id.is_empty() {
            return self.ready;
        }
        let value = self.name.read(cx).value();
        !value.trim().is_empty() && value.trim() != self.original
    }
}
fn account_button_label(text: String, setup: bool, c: Colors) -> Div {
    if setup {
        label(text, ty::NOTE, c.text)
    } else {
        label(text, ty::CONTROL_ACTION, c.text)
    }
}
fn suggested_name(provider: &str, accounts: &[Value]) -> String {
    let mut n = accounts.len() + 1;
    loop {
        let name = format!("{provider} {n}");
        if !accounts.iter().any(|a| a.s("name") == name) {
            return name;
        }
        n += 1;
    }
}
struct AccountRows<'a> {
    provider: &'a Value,
    items: &'a [Value],
    width: f32,
    add: &'a FocusHandle,
}

#[derive(Clone)]
struct AccountDrag {
    source: String,
    index: usize,
    name: String,
    c: Colors,
}
impl Render for AccountDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        row()
            .h(px(38.))
            .max_w(px(260.))
            .px(px(12.))
            .gap(px(8.))
            .bg(self.c.card)
            .rounded(px(9.))
            .shadow_sm()
            .child(icon("grip-vertical", 16., self.c.sub))
            .child(label(self.name.clone(), ty::BODY, self.c.text))
    }
}
fn account_url(source: &str, id: &str, suffix: &str) -> String {
    let mut path = format!("subscriptions/{}/accounts", enc(source));
    if !id.is_empty() {
        path += "/";
        path += &enc(id)
    }
    if !suffix.is_empty() {
        path += "/";
        path += suffix
    }
    path
}
impl Cala {
    pub(super) fn account_source(&self, id: &str) -> Option<&Value> {
        self.data("providers")["providers"]
            .items()
            .iter()
            .find(|p| p.s("native_agent") == id && !p.s("source").is_empty())
    }
    fn subscriptions(&self, setup: bool) -> Vec<&Value> {
        // The installation directory defines the same stable order as the
        // Agent settings above it. Tenant subscriptions can be managed even
        // before the corresponding CLI is installed.
        self.data("installed")["agents"]
            .items()
            .iter()
            .filter_map(|a| {
                let source = self.account_source(a.s("id"))?;
                (a.yes("installed") || (!setup && !source.yes("terminal_login"))).then_some(source)
            })
            .collect()
    }
    pub(super) fn account_data(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.preferences.software.loading || self.data("providers").is_null() {
            return;
        }
        if self.page == Page::Settings(4) {
            self.load_catalogs(w, cx)
        }
        let ids = self
            .subscriptions(matches!(self.page, Page::Setup(_)))
            .into_iter()
            .map(|row| row.s("source").to_string())
            .collect::<Vec<_>>();
        self.select_subscriptions(&ids);
        for source in ids {
            self.refresh_accounts(&source, false, w, cx);
            let path = self.setting_path(&format!("subscriptions/{}/policy", enc(&source)));
            self.load(&format!("policy-{source}"), &path, w, cx);
        }
        self.load(
            "account-usage",
            &self.setting_path("providers/usage?settings=false"),
            w,
            cx,
        )
    }
    fn refresh_accounts(&mut self, source: &str, refresh: bool, w: &mut Window, cx: &mut Cx) {
        let mut path = account_url(source, "", "");
        if refresh {
            path += "?refresh=true"
        }
        self.load(
            &format!("accounts-{source}"),
            &self.setting_path(&path),
            w,
            cx,
        )
    }
    pub(crate) fn account_removing(&self) -> bool {
        matches!(
            self.preferences.confirmation,
            Some((ConfirmTarget::Account(_), _))
        )
    }
    pub(crate) fn action_error(&mut self, msg: String) {
        self.error = if msg.contains("Provider is in use")
            || msg.contains("Provider selected for next turn")
        {
            tr("switchAccountFirst")
        } else if let Some(edit) = &mut self.preferences.accounts.edit
            && (msg.contains("Login expired") || msg.contains("Finish account login first"))
        {
            edit.ready = false;
            if msg.contains("Login expired") {
                edit.login.clear();
                edit.hint.clear()
            }
            tr("loginFailed")
        } else {
            msg
        }
    }
    fn subscription_provider(&self, source: &str) -> &Value {
        self.data("providers")["providers"]
            .items()
            .iter()
            .find(|p| p.s("source") == source)
            .unwrap_or(&Value::Null)
    }
    fn edit_account(&mut self, source: &str, id: &str, initial: &str, w: &mut Window, cx: &mut Cx) {
        let suggested = if id.is_empty() {
            suggested_name(
                self.subscription_provider(source).s("name"),
                self.data(&format!("accounts-{source}"))["accounts"].items(),
            )
        } else {
            initial.to_owned()
        };
        let field = ui::form::entry(initial, &suggested, false, w, cx);
        // An alias change must not dismiss an account sign-in error.
        ui::form::bind(
            &field,
            w,
            cx,
            |_, _, _, _| {},
            |a, _, w, cx| a.submit_account(w, cx),
        );
        self.show(Panel::Account, w, cx);
        field.update(cx, |s, cx| s.focus(w, cx));
        self.preferences.accounts.edit = Some(Edit {
            original: suggested,
            plan: String::new(),
            source: source.into(),
            id: id.into(),
            name: field,
            login: String::new(),
            ready: false,
            hint: String::new(),
        })
    }
    pub(crate) fn cancel_account(&mut self, w: &mut Window, cx: &mut Cx) {
        if let Some(edit) = self
            .preferences
            .accounts
            .edit
            .take()
            .filter(|edit| !edit.login.is_empty())
        {
            let path = self.setting_path(&account_url(&edit.source, &edit.login, "login"));
            self.job(
                w,
                cx,
                move |core| core.request("DELETE", &path, Value::Null),
                |_, _, _, _| {},
            )
        }
        self.error.clear();
        cx.notify();
    }
    fn submit_account(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(edit) = &self.preferences.accounts.edit else {
            return;
        };
        let new = edit.id.is_empty();
        let mut name = edit.name.read(cx).value().trim().to_string();
        if !edit.can_save(cx) {
            return;
        }
        let source = edit.source.clone();
        if name.is_empty() {
            name = edit.original.clone();
        }
        let path = self.setting_path(&account_url(&source, &edit.id, ""));
        let mut body = json!({"name":name});
        if new {
            body["login_id"] = json!(&edit.login)
        }
        self.mutate(
            if new { "POST" } else { "PATCH" },
            path,
            body,
            w,
            cx,
            move |a, _, w, cx| {
                a.preferences.accounts.edit = None;
                a.dismiss(w, cx);
                if matches!(a.page, Page::Setup(_)) {
                    a.expanded.remove(&format!("subscription:true:{source}"));
                } else {
                    a.expanded.insert(format!("subscription:false:{source}"));
                }
                a.load_providers(w, cx)
            },
        )
    }
    fn sign_in(&mut self, source: &str, id: &str, cancel: bool, w: &mut Window, cx: &mut Cx) {
        let path = self.setting_path(&account_url(source, id, "login"));
        let source = source.to_owned();
        let id = id.to_owned();
        self.mutate(
            if cancel { "DELETE" } else { "POST" },
            path,
            if cancel { Value::Null } else { json!({}) },
            w,
            cx,
            move |a, v, w, cx| {
                let note = if v.s("interactive_command").is_empty() {
                    tr(if id != "new" && v.yes("terminal") {
                        "terminalOpened"
                    } else {
                        "awaitingApproval"
                    })
                } else {
                    format!("{}{}", tr("inTheTerminalEnter"), v.s("interactive_command"))
                };
                let accounts = &mut a.preferences.accounts;
                if id == "new" {
                    if let Some(edit) = &mut accounts.edit {
                        edit.login = v.s("login_id").into();
                        edit.hint = note;
                    }
                } else {
                    if cancel {
                        accounts.waiting.remove(&source);
                        accounts.hint.remove(&id);
                    } else if v.yes("terminal") {
                        accounts.hint.insert(id, note);
                    } else {
                        accounts.waiting.insert(source.clone(), id.clone());
                        accounts.hint.insert(id, note);
                    }
                    a.refresh_accounts(&source, true, w, cx);
                }
            },
        )
    }
    pub(super) fn poll_accounts(&mut self, w: &mut Window, cx: &mut Cx) {
        if !matches!(self.page, Page::Setup(1) | Page::Settings(4)) {
            return;
        }
        let form = &self.preferences.accounts;
        if !form.polling
            && let Some(edit) = form
                .edit
                .as_ref()
                .filter(|e| !e.ready && !e.login.is_empty())
        {
            let id = edit.login.clone();
            let path = self.setting_path(&account_url(&edit.source, &id, "login"));
            self.preferences.accounts.polling = true;
            self.job(
                w,
                cx,
                move |core| core.get(&path),
                move |a, result, _, cx| {
                    a.preferences.accounts.polling = false;
                    let Some(edit) = a
                        .preferences
                        .accounts
                        .edit
                        .as_mut()
                        .filter(|e| e.login == id)
                    else {
                        return;
                    };
                    match result {
                        Ok(v) if v.yes("failed") => {
                            a.error = tr("loginFailed");
                            edit.login.clear();
                            edit.hint.clear()
                        }
                        Ok(v) if v["native"].yes("ready") => {
                            edit.ready = true;
                            edit.plan = v["native"].s("plan").to_owned();
                            edit.hint = first(v["native"].s("email"), &tr("connected")).to_owned()
                        }
                        Err(e) => {
                            edit.login.clear();
                            edit.hint.clear();
                            a.action_error(e.to_string())
                        }
                        _ => (),
                    }
                    cx.notify()
                },
            )
        }
        let mut waiting = self.preferences.accounts.waiting.clone();
        for (key, data) in self.queries.iter() {
            if let Some(source) = key.strip_prefix("accounts-")
                && let Some(pending) = data["accounts"]
                    .items()
                    .iter()
                    .find(|v| v.s("login") == "pending" && !v["native"].yes("ready"))
            {
                waiting.insert(source.into(), pending.s("id").into());
            }
        }
        for (source, id) in waiting {
            let rows = self.data(&format!("accounts-{source}"))["accounts"].items();
            if let Some(row) = rows.iter().find(|row| row.s("id") == id)
                && row.s("login") != "pending"
            {
                let ready = row["native"].yes("ready");
                self.preferences.accounts.waiting.remove(&source);
                self.preferences.accounts.hint.remove(&id);
                if ready {
                    self.load(
                        "account-usage",
                        &self.setting_path("providers/usage?settings=false&refresh=true"),
                        w,
                        cx,
                    )
                }
            } else {
                self.refresh_accounts(&source, true, w, cx)
            }
        }
    }
    fn move_account(
        &mut self,
        source: &str,
        index: usize,
        target: usize,
        restore: Option<FocusHandle>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let mut ids = self.data(&format!("accounts-{source}"))["accounts"]
            .items()
            .iter()
            .map(|v| v.s("id"))
            .collect::<Vec<_>>();
        if index == target || target >= ids.len() {
            return;
        }
        let item = ids.remove(index);
        ids.insert(target, item);
        let source = source.to_string();
        let previous = w.focused(cx);
        self.mutate(
            "PUT",
            self.setting_path(&account_url(&source, "", "order")),
            json!({"ids":ids}),
            w,
            cx,
            move |a, _, w, cx| {
                if let Some(handle) = restore
                    && w.focused(cx) == previous
                {
                    handle.focus(w, cx);
                }
                a.refresh_accounts(&source, false, w, cx)
            },
        )
    }
    fn remove_account(
        &mut self,
        source: &str,
        id: &str,
        add: &FocusHandle,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let path = self.setting_path(&account_url(source, id, ""));
        let add = add.clone();
        let key = format!("accounts-{source}");
        let id = id.to_string();
        self.mutate("DELETE", path, Value::Null, w, cx, move |a, _, w, cx| {
            a.preferences.confirmation = None;
            if let Some(items) = a
                .queries
                .get_mut(&key)
                .and_then(|v| v["accounts"].as_array_mut())
            {
                items.retain(|item| item.s("id") != id);
            }
            add.focus(w, cx);
            a.load_providers(w, cx)
        })
    }
    pub(crate) fn account_editor(&self, w: &Window, cx: &Cx) -> Option<Stateful<Div>> {
        let edit = self.preferences.accounts.edit.as_ref()?;
        let c = self.setup_or_workspace_colors();
        let source = edit.source.clone();
        let provider = self.subscription_provider(&source);
        let new = edit.id.is_empty();
        let title = format!(
            "{} · {}",
            tr(if new { "addAccount" } else { "editAlias" }),
            provider.s("name")
        );
        let mut fields = ui::form::fields("account-fields", w).child(
            ui::form::field("accountAliasLabel", new, c)
                .child(ui::form::input(&edit.name, self.busy, c, w, cx)),
        );
        if new {
            let auth = if edit.login.is_empty() {
                action("authorize", cx, move |a, w, cx| {
                    a.sign_in(&source, "new", false, w, cx)
                })
                .role(gpui::Role::Button)
                .aria_label(tr("signIn"))
                .h(px(34.))
                .px(px(12.))
                .gap(px(6.))
                .border_1()
                .border_color(c.seam)
                .rounded(px(8.))
                .hover(move |v| v.bg(c.selected))
                .when(self.busy, |v| v.tab_stop(false).opacity(0.5))
                .child(icon(
                    if self.busy {
                        "loader-circle"
                    } else {
                        "external-link"
                    },
                    15.,
                    c.text,
                ))
                .child(label(tr("signIn"), ty::FIELD_LABEL, c.text))
                .into_any_element()
            } else {
                row()
                    .flex_1()
                    .gap(px(6.))
                    .child(icon(
                        if edit.ready {
                            "circle-check"
                        } else {
                            "loader-circle"
                        },
                        16.,
                        c.accent,
                    ))
                    .child(
                        label(edit.hint.clone(), ty::BODY, c.sub)
                            .flex_shrink(1.)
                            .whitespace_normal(),
                    )
                    .when(!edit.plan.is_empty(), |v| {
                        v.child(metrics::plan_badge(&edit.plan, true, c))
                    })
                    .into_any_element()
            };
            fields = fields.child(
                ui::form::field("account", false, c)
                    .h_auto()
                    .min_h(px(34.))
                    .child(auth),
            )
        }
        Some(ui::form::sheet(
            agent_mark(provider.s("native_agent"), 21., c),
            title,
            fields,
            &self.error,
            Some(ui::form::submit_button(
                tr(if self.busy { "saving" } else { "save" }),
                !self.busy && edit.can_save(cx),
                c,
                cx,
                Self::submit_account,
            )),
            c,
            cx,
        ))
    }
    fn quota_meter(&self, usage: &Value, width: f32) -> Div {
        let c = self.setup_or_workspace_colors();
        let mut meters = col().gap(px(6.)).when(width > 720., |v| v.flex_1());
        let rows = usage["windows"].items();
        if rows.is_empty() {
            return meters.when(width > 720., |v| v.items_end()).child(label(
                tr(if self.data("account-usage").is_null() {
                    "loadingQuota"
                } else {
                    "quotaUnavailable"
                }),
                ty::CONTROL,
                c.sub,
            ));
        }
        let zh = self.prefs.locale.starts_with("zh");
        for p in rows {
            let reset = metrics::reset_label(p, zh);
            let mut line = row()
                .gap(px(10.))
                .h(px(16.))
                .child(label(metrics::duration(p, zh), ty::INLINE, c.text).min_w(px(42.)))
                .child(
                    p["remaining_percent"]
                        .as_f64()
                        .map_or_else(spacer, |n| metrics::quota_bar(n, 5., c).flex_1()),
                )
                .child(
                    metrics::remaining(p, c)
                        .min_w(px(if zh { 66. } else { 78. }))
                        .text_right(),
                );
            if width > 480. {
                line = line.child(
                    label(reset.unwrap_or_default(), ty::INLINE_META, c.sub)
                        .w(px(if zh { 132. } else { 174. }))
                        .text_right(),
                );
                meters = meters.child(line)
            } else {
                meters = meters.child(line).when_some(reset, |v, s| {
                    v.child(label(s, ty::INLINE_META, c.sub).text_right())
                })
            }
        }
        meters
    }
    fn account_row(
        &self,
        rows: &AccountRows<'_>,
        index: usize,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let &AccountRows {
            provider,
            items,
            width,
            add,
        } = rows;
        let source = provider.s("source");
        let c = self.setup_or_workspace_colors();
        let item = &items[index];
        let id = item.s("id");
        let state = &self.preferences.accounts;
        let locked = self.busy || self.account_removing();
        let default = item.yes("is_default");
        let name = if default {
            tr("defaultAccount")
        } else {
            item.s("name").into()
        };
        let ready = item["native"].yes("ready");
        let usage = self.data("account-usage")["providers"]
            .items()
            .iter()
            .find(|p| p.s("id") == item.s("connection_id"))
            .map(|p| &p["quota"])
            .unwrap_or(&Value::Null);
        let plan = first(item["native"].s("plan"), usage.s("plan"));
        let email = first(item["native"].s("email"), usage.s("email"));
        let multiple = items.len() > 1;
        let terminal = provider.yes("terminal_login");
        let narrow = width <= 720.;
        let small = width <= 480.;
        let pad = if small { 12. } else { 16. };
        let body = col()
            .py(px(if small { 8. } else { 10. }))
            .px(px(pad))
            .gap(px(6.))
            .border_t_1()
            .border_color(c.seam);
        let mut line = row().min_h(px(21.));
        let inset = if small { 26. } else { 32. };
        if multiple {
            let handles = w
                .use_keyed_state(format!("account-arrows-{source}-{id}"), cx, |_, cx| {
                    [cx.focus_handle(), cx.focus_handle()]
                })
                .read(cx)
                .clone();
            let up = source.to_string();
            let down = up.clone();
            let control = |key: &str, svg: &str, up: bool, origin: String| {
                let target = if up {
                    index.saturating_sub(1)
                } else {
                    index + 1
                };
                let enabled = !locked && target != index && target < items.len();
                // At either end only the opposite arrow remains enabled.
                let slot = usize::from(!up);
                let edge = target == 0 || target + 1 == items.len();
                let restore = handles[if edge { 1 - slot } else { slot }].clone();
                let title = tr(key).replace("{value}", &name);
                action(
                    if up { "move-up" } else { "move-down" },
                    cx,
                    move |a, w, cx| {
                        if enabled {
                            a.move_account(&origin, index, target, Some(restore.clone()), w, cx)
                        }
                    },
                )
                .track_focus(&handles[slot].clone().tab_stop(enabled))
                .aria_label(title)
                .w(px(28.))
                .h(px(20.))
                .rounded(px(6.))
                .justify_center()
                .when(!enabled, |v| v.opacity(0.25).cursor_default())
                .when(enabled, |v| v.hover(move |s| s.bg(c.selected)))
                .child(icon(svg, 14., c.sub))
            };
            line = line.child(
                col()
                    .ml(px(-6.))
                    .mr(px(inset - 22.))
                    .flex_none()
                    .cursor_grab()
                    .child(control("moveUp", "chevron-up", true, up))
                    .child(control("moveDown", "chevron-down", false, down)),
            );
        }
        let mut identity = col()
            .gap(px(4.))
            .pr(px(10.))
            .when(!narrow, |v| v.w(relative(0.30)))
            .when(narrow, |v| v.flex_1())
            .child(
                row()
                    .gap(px(if small { 4. } else { 6. }))
                    .flex_wrap()
                    .child(label(name.clone(), ty::ROW_TITLE, c.text).whitespace_normal())
                    .when(!plan.is_empty() && ready, |v| {
                        v.child(metrics::plan_badge(plan, false, c))
                    })
                    .when(item.yes("preferred"), |v| {
                        v.child(
                            label(tr("preferred"), ty::SMALL_COUNT, c.done)
                                .px(px(8.))
                                .py(px(2.))
                                .bg(c.done.opacity(0.12))
                                .rounded_full(),
                        )
                    }),
            );
        if ready && !email.is_empty() {
            identity = identity.child(selectable_label(
                "account-email",
                email.to_string(),
                ty::CONTROL,
                c.sub,
            ))
        }
        line = line.child(identity);
        if let Some(trigger) = self.confirmation(&ConfirmTarget::Account(id.to_owned())) {
            let add = add.clone();
            let id = id.to_owned();
            let key = source.to_string();
            let confirm = self.confirm_actions(
                "remove",
                trigger,
                format!("{} · {name}", tr("delete")),
                cx,
                move |a, w, cx| a.remove_account(&key, &id, &add, w, cx),
            );
            if small {
                return body.child(line).child(confirm);
            }
            return body.child(line.when(!narrow, |v| v.child(spacer())).child(confirm));
        }
        if !narrow {
            line = line.child(if ready {
                self.quota_meter(usage, width)
            } else {
                spacer()
            })
        }
        if !ready || terminal {
            let pending = !ready && item.s("login") == "pending";
            let identifier = id.to_owned();
            let key = source.to_string();
            if let Some(hint) = state.hint.get(id) {
                line = line.child(label(hint.clone(), ty::CONTROL, c.sub))
            } else if pending || item.s("login") == "failed" {
                line = line.child(label(
                    tr(if pending {
                        "awaitingApproval"
                    } else {
                        "loginFailed"
                    }),
                    ty::CONTROL,
                    c.sub,
                ))
            }
            if !pending && !item["native"].s("error").is_empty() {
                line = line.child(
                    label(item["native"].s("error").to_owned(), ty::CONTROL, c.red)
                        .whitespace_normal()
                        .flex_1(),
                )
            }
            let login = tr(if pending {
                "cancelSignIn"
            } else if ready {
                "reconnect"
            } else {
                "signIn"
            });
            line = line.child(
                action("login", cx, move |a, w, cx| {
                    if !locked {
                        a.sign_in(&key, &identifier, pending, w, cx)
                    }
                })
                .when(locked, inactive)
                .aria_label(format!("{login} · {name}"))
                .h(px(32.))
                .min_w(px(46.))
                .px(px(10.))
                .border_1()
                .border_color(c.seam)
                .rounded(px(7.))
                .bg(c.card.opacity(0.3))
                .mx(px(10.))
                .hover(move |v| v.bg(c.selected))
                .child(account_button_label(
                    login,
                    matches!(self.page, Page::Setup(_)),
                    c,
                )),
            );
        }
        if !default {
            let rename = id.to_string();
            let remove = rename.clone();
            let value = item.s("name").to_owned();
            let s = source.to_string();
            line = line.child(
                row()
                    .w(px(78.))
                    .justify_end()
                    .gap(px(4.))
                    .flex_none()
                    .child(
                        tool("rename", "pencil", c, cx, move |a, w, cx| {
                            if !locked {
                                a.edit_account(&s, &rename, &value, w, cx)
                            }
                        })
                        .size(px(30.))
                        .when(locked, inactive)
                        .aria_label(format!("{} · {name}", tr("editAlias"))),
                    )
                    .child(
                        tool("remove", "trash", c, cx, move |a, w, cx| {
                            if !locked {
                                a.ask_remove(ConfirmTarget::Account(remove.clone()), w, cx);
                            }
                        })
                        .size(px(30.))
                        .when(locked, inactive)
                        .aria_label(format!("{} · {name}", tr("deleteAccount"))),
                    ),
            );
        } else if multiple && ready && !narrow {
            line = line.child(div().w(px(78.)).flex_none())
        }
        body.child(line).when(narrow && ready, |v| {
            v.child(
                self.quota_meter(usage, width)
                    .when(multiple, |q| q.ml(px(inset))),
            )
        })
    }
    pub(super) fn subscription_box(
        &self,
        provider: &Value,
        setup: bool,
        width: f32,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Stateful<Div> {
        let c = self.setup_or_workspace_colors();
        let source = provider.s("source");
        let agent = provider.s("native_agent");
        let list = self.data(&format!("accounts-{source}"));
        let items = list["accounts"].items();
        let locked =
            self.busy || self.account_removing() || items.is_empty() && list.s("error").is_empty();
        let add = w
            .use_keyed_state(format!("account-add-{source}"), cx, |_, cx| {
                cx.focus_handle()
            })
            .read(cx)
            .clone()
            .tab_stop(!locked);
        let key = format!("subscription:{setup}:{source}");
        let expanded = setup ^ self.expanded.contains(&key);
        let mut name = provider.s("name").to_string();
        if !provider.yes("terminal_login") {
            name += &tr("plan")
        }
        let active = items.iter().any(|a| a["native"].yes("ready"));
        let mut header = row()
            .h(px(if setup { 52. } else { 51. }))
            .px(px(if setup { 16. } else { 20. }))
            .gap(px(10.))
            .child(
                action("toggle", cx, move |a, _, _| {
                    if !locked && !a.expanded.remove(&key) {
                        a.expanded.insert(key.clone());
                    }
                })
                .tab_stop(!locked)
                .when(locked, |v| v.tab_stop(false).cursor_default())
                .aria_label(name.clone())
                .aria_expanded(expanded)
                .h_full()
                .gap(px(if setup { 10. } else { 16. }))
                .child(agent_mark(agent, 22., c))
                .child(label(name, ty::GROUP_TITLE, c.text))
                .child(icon(
                    if expanded {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    14.,
                    c.sub,
                )),
            )
            .child(spacer());
        if !setup && !expanded && !items.is_empty() {
            let count = if !active && items.len() == 1 {
                tr("cardLogin")
            } else {
                tr(if items.len() == 1 {
                    "modelOneAccount"
                } else {
                    "modelAccountCount"
                })
                .replace("{count}", &items.len().to_string())
            };
            header = header.child(label(count, ty::CAPTION, c.sub))
        }
        if items.len() > 1 && setup {
            let name = source.to_owned();
            let policy = self.data(&format!("policy-{source}"));
            let auto = policy.yes("auto_switch");
            header = header.child(
                action("switch", cx, move |a, w, cx| {
                    a.change_policy(&name, None, w, cx)
                })
                .gap(px(8.))
                .child(label(tr("autoSwitch"), ty::BODY, c.sub))
                .switch_label(tr("autoSwitch"), auto)
                .child(toggle(auto, c)),
            )
        }
        if active && expanded {
            let name = source.to_string();
            header = header.child(
                tool("refresh", "refresh-cw", c, cx, move |a, w, cx| {
                    a.refresh_accounts(&name, true, w, cx);
                    a.load(
                        "account-usage",
                        &a.setting_path("providers/usage?settings=false&refresh=true"),
                        w,
                        cx,
                    )
                })
                .tool_label(tr("refreshQuota")),
            );
        }
        let s = source.to_string();
        if list.s("error").is_empty() {
            header = header.child(
                action("add", cx, move |a, w, cx| {
                    if !locked {
                        a.edit_account(&s, "", "", w, cx)
                    }
                })
                .track_focus(&add)
                .when(locked, inactive)
                .aria_label(format!("{} · {}", tr("addAccount"), provider.s("name")))
                .h(px(32.))
                .rounded(px(7.))
                .px(px(if setup { 11. } else { 10. }))
                .gap(px(6.))
                .border_1()
                .border_color(c.seam)
                .hover(move |v| v.bg(c.selected))
                .when(width <= 480., |v| v.size(px(32.)).px_0().justify_center())
                .child(icon("plus", 15., c.text))
                .when(width > 480., |v| {
                    v.child(account_button_label(tr("addAccount"), setup, c))
                }),
            );
        } else {
            header = header.child(button(
                "retry",
                tr("retry"),
                false,
                c,
                cx,
                move |a, w, cx| a.refresh_accounts(&s, true, w, cx),
            ))
        }
        let mut group = col()
            .id(format!("source-{source}"))
            .flex_none()
            .when(setup, |v| {
                v.border_1()
                    .border_color(c.seam)
                    .rounded(px(14.))
                    .bg(c.weak.opacity(0.67))
            })
            .child(header);
        if expanded {
            let rows = AccountRows {
                provider,
                items,
                width,
                add: &add,
            };
            for (i, item) in items.iter().enumerate() {
                let mut entry = div()
                    .id(format!("account-{}", item.s("id")))
                    .child(self.account_row(&rows, i, w, cx));
                if items.len() > 1 && !self.busy && !self.account_removing() {
                    let origin = source.to_owned();
                    let drag = AccountDrag {
                        index: i,
                        source: origin.clone(),
                        name: if item.yes("is_default") {
                            tr("defaultAccount")
                        } else {
                            item.s("name").into()
                        },
                        c,
                    };
                    entry = entry
                        .on_drag(drag, |d, _, _, cx| cx.new(|_| d.clone()))
                        .drag_over::<AccountDrag>(
                            move |v, d, _, _| if d.index != i { v.bg(c.selected) } else { v },
                        )
                        .on_drop(cx.listener(move |a, d: &AccountDrag, w, cx| {
                            if d.source == origin {
                                a.move_account(&origin, d.index, i, None, w, cx)
                            }
                        }))
                }
                group = group.child(
                    crate::board::motion::Row {
                        // Adding or removing an account is not a reorder.
                        key: format!("account-order-{}-{}", items.len(), item.s("id")).into(),
                        index: i,
                        easing: [0.2, 0.8, 0.2, 1.],
                        receipt: false,
                        item: entry.into_any_element(),
                    }
                    .into_any_element(),
                )
            }
        }
        if !list.s("error").is_empty() {
            group = group.child(label(list.s("error").to_string(), ty::BODY, c.red).p(px(12.)))
        }
        group
    }
    pub(super) fn account_list(&self, setup: bool, width: f32, w: &mut Window, cx: &mut Cx) -> Div {
        let c = self.setup_or_workspace_colors();
        let mut all = if setup {
            col().flex_none().gap(px(16.))
        } else {
            box_view(c).border_color(c.seam).rounded(px(14.))
        };
        let installed = self.data("installed")["agents"].items();
        if setup && !installed.iter().any(|a| a.yes("installed")) {
            return all.child(button(
                "go-install",
                tr("installAnAgent"),
                false,
                c,
                cx,
                |a, w, cx| a.go(Page::Setup(0), w, cx),
            ));
        }
        let providers = self.data("providers")["providers"].items();
        let mut populated = false;
        for provider in self.subscriptions(setup) {
            if !setup && populated {
                all = all.child(separator(c).bg(c.seam))
            }
            all = all.child(self.subscription_box(provider, setup, width, w, cx));
            populated = true;
        }
        for agent in installed.iter().filter(|a| a.yes("installed")) {
            let id = agent.s("id");
            if self.account_source(id).is_some() {
                continue;
            }
            let Some(source) = providers.iter().find(|p| {
                p.yes("builtin")
                    && p["agents"].items().iter().any(|s| s == id)
                    && p["actions"].items().iter().any(|a| a == "login")
            }) else {
                continue;
            };
            if !setup && populated {
                all = all.child(separator(c).bg(c.seam))
            }
            populated = true;
            let key = source.s("id").to_string();
            let name = first(agent.s("name"), agent_name(id)).to_string();
            let header = setting_row(c)
                .h(px(51.))
                .px(px(if setup { 16. } else { 20. }))
                .child(agent_mark(id, 22., c))
                .child(label(name.clone(), ty::GROUP_TITLE, c.text))
                .child(spacer())
                .children(
                    self.preferences
                        .accounts
                        .hint
                        .get(&key)
                        .map(|s| label(s.clone(), ty::CAPTION, c.sub)),
                )
                .child(
                    action(format!("login-{id}"), cx, move |a, w, cx| {
                        if a.busy {
                            return;
                        }
                        a.preferences.accounts.hint.remove(&key);
                        let url = a.setting_path(&format!("providers/{}/login", enc(&key)));
                        let provider = key.clone();
                        a.mutate("POST", url, json!({}), w, cx, move |a, result, w, cx| {
                            let command = result.s("interactive_command");
                            let text = if command.is_empty() {
                                tr("terminalOpened")
                            } else {
                                format!("{}{command}", tr("inTheTerminalEnter"))
                            };
                            a.preferences.accounts.hint.insert(provider, text);
                            a.account_data(w, cx)
                        })
                    })
                    .role(gpui::Role::Button)
                    .aria_label(format!("{} · {name}", tr("setUpAccount")))
                    .h(px(32.))
                    .px(px(10.))
                    .gap(px(6.))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(c.seam)
                    .hover(move |v| v.bg(c.selected))
                    .child(icon("external-link", 15., c.sub))
                    .child(account_button_label(tr("setUpAccount"), setup, c)),
                );
            all = all.child(if setup {
                box_view(c).child(header)
            } else {
                header
            })
        }
        let title = row()
            .h(px(if setup { 46. } else { 30. }))
            .child(label(
                "API",
                if setup {
                    ty::ACCOUNT_TITLE
                } else {
                    ty::SECTION
                },
                c.text,
            ))
            .child(spacer())
            .when(!setup, |v| v.px(px(4.)))
            .child(
                action("add-api", cx, |a, w, cx| a.show_form(Kind::Provider, w, cx))
                    .gap(px(7.))
                    .h(px(32.))
                    .child(icon("plus", 15., c.sub))
                    .child(label(tr("addAPI"), ty::FIELD_ACTION, c.sub)),
            );
        let mut section = col()
            .flex_none()
            .child(all)
            .gap(px(if setup { 16. } else { 0. }))
            .child(title.when(!setup, |v| v.mt(px(32.)).mb(px(10.))));
        let mut rows = box_view(c).when(!setup, |v| v.border_color(c.seam).rounded(px(14.)));
        let mut found = false;
        for item in self.data("providers")["providers"]
            .items()
            .iter()
            .filter(|p| p.s("kind") == "api")
        {
            if found {
                rows = rows.child(separator(c))
            }
            rows = rows.child(self.api_entry(item, width, cx));
            found = true;
        }
        let providers = self.data("providers");
        let error = providers.s("error");
        if found {
            section = section.child(rows.when(!setup, |v| v.mb(px(12.))))
        } else if (setup || self.form.kind != Kind::Provider)
            && !providers.is_null()
            && error.is_empty()
        {
            section = section.child(
                label(
                    tr("noAPIConnections"),
                    if setup { ty::FIELD } else { ty::LARGE },
                    c.text,
                )
                .pl(px(4.))
                .pt(px(if setup { 16. } else { 26. }))
                .h(px(if setup { 38. } else { 72. })),
            )
        }
        if !error.is_empty() {
            section = section.child(
                row()
                    .gap(px(8.))
                    .child(label(error.to_string(), ty::CONTROL, c.red))
                    .child(button(
                        "reload",
                        tr("retry"),
                        false,
                        c,
                        cx,
                        Self::load_providers,
                    )),
            )
        }
        section
    }
    fn api_entry(&self, item: &Value, width: f32, cx: &Cx) -> Stateful<Div> {
        let c = self.setup_or_workspace_colors();
        let id = item.s("id");
        let active = &item["actions"];
        let can = |key: &str| active.items().iter().any(|a| a == key);
        let name = item
            .s("name")
            .split_once(" · ")
            .filter(|(id, _)| matches!(*id, "codex" | "claude" | "agy" | "opencode"))
            .map(|(_, n)| n)
            .unwrap_or_else(|| item.s("name"));
        let address = item
            .s("base_url")
            .trim_start_matches("https://")
            .trim_start_matches("http://");
        let agents = item["agents"]
            .items()
            .iter()
            .filter_map(Value::as_str)
            .map(agent_name)
            .collect::<Vec<_>>()
            .join(" · ");
        let compact = width <= 620.;
        let entry = col().id(format!("provider-{id}")).flex_none().bg(c.card);
        let row_view = setting_row(c)
            .h_auto()
            .min_h(px(68.))
            .py(px(12.))
            .gap(px(if compact { 10. } else { 16. }))
            .px(px(if compact { 12. } else { 20. }))
            .child(
                div()
                    .w(px(22.))
                    .flex_none()
                    .flex()
                    .justify_center()
                    .child(icon("server", 20., c.sub)),
            )
            .child(
                col()
                    .gap(px(2.))
                    .flex_basis(px(0.))
                    .min_w_0()
                    .flex_grow(1.35)
                    .child(label(name.to_owned(), ty::ROW_TITLE, c.text))
                    .when(!address.is_empty(), |v| {
                        v.child(selectable_label(
                            "api-address",
                            address.to_owned(),
                            ty::CAPTION,
                            c.sub,
                        ))
                    }),
            );
        let key = id.to_owned();
        let report = self.data("account-usage")["providers"]
            .items()
            .iter()
            .find(|p| p.s("id") == id);
        let usage = report.map(|v| &v["usage"]).unwrap_or(&Value::Null);
        let mut values = col().gap(px(3.)).items_end().min_w(px(72.));
        let cost = usage["cost_usd"].as_f64().unwrap_or_default();
        let tokens = usage.n("total_tokens");
        if tokens > 0 {
            values = values.child(label(
                format!("{} {}", metrics::fmt_count(tokens), tr("tokenUnit")),
                ty::CONTROL,
                c.sub,
            ))
        } else if cost == 0. {
            values = values.child(label("—", ty::FIELD, c.text))
        }
        if cost > 0. {
            let suffix = if usage.s("cost_source") == "reported" {
                String::new()
            } else {
                format!(" {}", tr("estimated"))
            };
            values = values.child(label(format!("$ {cost:.3}{suffix}"), ty::CONTROL, c.sub));
        }
        if let Some(trigger) = self.confirmation(&ConfirmTarget::Provider(key.clone())) {
            let route = self.setting_path(&format!("providers/{}", enc(&key)));
            return entry.child(row_view.child(spacer()).child(self.confirm_actions(
                "remove",
                trigger,
                tr("remove"),
                cx,
                move |a, w, cx| {
                    a.mutate(
                        "DELETE",
                        route.clone(),
                        Value::Null,
                        w,
                        cx,
                        |a, _, w, cx| {
                            a.preferences.confirmation = None;
                            a.load_providers(w, cx);
                        },
                    )
                },
            )));
        }
        let control = |edit: bool| {
            let key = key.clone();
            let id = if edit { "edit" } else { "remove" };
            trigger(id, cx, move |a, w, cx| {
                // Keep the focused button fully visible, including when a
                // newly saved provider only partially fits in the viewport.
                if a.page == Page::Settings(4) {
                    let scroll = &a.preferences.agents.scroll;
                    // The 30px tool is replaced by 32px confirm controls.
                    let button = a.popup.trigger.dilate(if edit { px(0.) } else { px(1.) });
                    let bounds = scroll.bounds();
                    let dy = (button.bottom() - bounds.bottom()).max(px(0.))
                        + (button.top() - bounds.top()).min(px(0.));
                    if dy != px(0.) {
                        scroll.set_offset(scroll.offset() - point(px(0.), dy));
                    }
                }
                if edit {
                    a.form_for(Kind::Provider, &key, w, cx)
                } else {
                    a.ask_remove(ConfirmTarget::Provider(key.clone()), w, cx)
                }
            })
            .size(px(30.))
            .flex_none()
            .justify_center()
            .rounded(px(8.))
            .hover(move |s| s.bg(c.selected))
            .child(icon(
                if edit { "pencil" } else { "trash" },
                if edit { 16. } else { 17. },
                c.sub,
            ))
            .tool_label(format!("{} · {name}", tr(id)))
        };
        let actions = row()
            .flex_none()
            .gap(px(6.))
            .when(can("rename") || can("rotate_key"), |v| {
                v.child(control(true))
            })
            .when(can("delete"), |v| v.child(control(false)));
        let agents = label(agents, ty::FIELD, c.text)
            .whitespace_normal()
            .min_w_0();
        if compact {
            let details = if width <= 410. {
                col()
                    .gap(px(4.))
                    .items_start()
                    .child(agents)
                    .child(values.items_start())
            } else {
                row().gap(px(10.)).child(agents.flex_1()).child(values)
            };
            return entry
                .child(row_view.min_h(px(0.)).pb_0().child(actions))
                .child(details.mt(px(4.)).pl(px(44.)).pr(px(12.)).pb(px(12.)));
        }
        entry.child(
            row_view
                .child(agents.flex_1())
                .child(values.items_start().flex_basis(px(0.)).flex_grow(1.2))
                .child(actions),
        )
    }
}
