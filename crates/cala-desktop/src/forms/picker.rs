use super::*;
use gpui_base::FocusTrapElement;
mod speed;
mod window;
use speed::available_speeds;
#[derive(Clone)]
struct OptionRow {
    id: String,
    name: String,
    symbol: &'static str,
    selected: bool,
    section: &'static str,
}
impl OptionRow {
    fn new(id: &str, name: impl Into<String>, symbol: &'static str, selected: bool) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            symbol,
            selected,
            section: "",
        }
    }
}
pub(crate) fn effort(id: &str) -> String {
    tr(if id == "xhigh" { "extraHigh" } else { id })
}
impl Form {
    fn take_nested_picker(&mut self) -> Option<Pick> {
        if self.kind.picker_only() {
            return None;
        }
        self.picker.take()
    }
    pub(super) fn target_view(&self, key: Pick) -> impl IntoElement {
        let targets = self.targets.clone();
        canvas(
            move |b, _, _| {
                targets.borrow_mut().insert(key, b);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }
    fn place(&self, key: Pick, above: bool) -> Anchored {
        let mut bounds = self.targets.borrow().get(&key).copied().unwrap_or_default();
        if !matches!(key, Pick::Branch | Pick::RaceInfo) {
            bounds = bounds.dilate(px(1.));
        }
        let (from, to, y) = if above {
            (Anchor::TopLeft, Anchor::BottomLeft, -6.)
        } else {
            (Anchor::BottomLeft, Anchor::TopLeft, 6.)
        };
        anchored()
            .attach(bounds, from)
            .anchor(to)
            .offset(point(px(0.), px(y)))
            .snap_to_window_with_margin(px(8.))
    }
    fn term(&self, cx: &App) -> String {
        self.picker_search
            .as_ref()
            .map(|s| s.read(cx).value().trim().to_string())
            .unwrap_or_default()
    }
}
impl Cala {
    pub(crate) fn back_form_picker(&mut self, w: &mut Window, cx: &mut Cx) -> bool {
        let Some(picker) = self.form.take_nested_picker() else {
            return false;
        };
        if let Pick::Agent(slot) = &picker
            && self.form.reviewing(*slot)
        {
            self.form.choices.pop();
            self.panel_focus.focus(w, cx);
            cx.notify();
            return true;
        }
        if matches!(picker, Pick::Project | Pick::Host)
            && let Some(trigger) = self
                .form
                .destination_trigger
                .take()
                .and_then(|h| h.upgrade())
        {
            trigger.focus(w, cx)
        } else if picker == Pick::Fork
            && let Some(button) = &self.form.fork_trigger
        {
            button.focus(w, cx)
        } else if let Some(prompt) = &self.form.prompt {
            prompt.update(cx, |s, cx| s.focus(w, cx))
        } else {
            self.panel_focus.focus(w, cx)
        }
        cx.notify();
        true
    }
    pub(crate) fn pick(&mut self, which: Pick, w: &mut Window, cx: &mut Cx) {
        if self.busy {
            return;
        }
        self.form.submenu_timer = None;
        self.form.dropdown = None;
        self.form.cascade = None;
        self.form.picker_search = None;
        self.form.detail_trigger = None;
        self.form.highlighted = None;
        self.form.picker_scroll.set_offset(Point::default());
        if matches!(which, Pick::Project | Pick::Host) {
            self.form.destination_trigger = w.focused(cx).map(|h| h.downgrade());
        }
        self.form.picker = Some(which.clone());
        self.form
            .picker_focus
            .get_or_insert_with(|| cx.focus_handle().tab_stop(false))
            .focus(w, cx);
        match which {
            Pick::Agent(slot) => {
                self.form.agent_strip.set_offset(Point::default());
                self.prepare_catalog(slot, w, cx)
            }
            Pick::Branch => {
                self.search_picker("searchBranches", w, cx);
                self.refresh_branches(w, cx)
            }
            _ => (),
        }
        cx.notify()
    }
    fn search_picker(&mut self, key: &str, w: &mut Window, cx: &mut Cx) {
        let entry = cx.new(|cx| InputState::new(w, cx).placeholder(tr(key)));
        cx.subscribe_in(&entry, w, |a, _, event, w, cx| {
            if matches!(event, InputEvent::Change) {
                a.form.highlighted = None;
                a.form.submenu_timer = None;
                a.form.cascade = None;
                a.form.picker_scroll.set_offset(Point::default());
                if let Some(Pick::Agent(slot)) = a.form.picker {
                    a.center_model(slot, w, cx)
                }
                cx.notify()
            }
        })
        .detach();
        entry.update(cx, |s, cx| s.focus(w, cx));
        self.form.picker_search = Some(entry);
    }
    fn refresh_branches(&mut self, w: &mut Window, cx: &mut Cx) {
        self.load(
            "branches",
            &routed(
                &self.form.host,
                &format!(
                    "projects/{}/branches?refresh=true",
                    native_id(&self.form.project)
                ),
            ),
            w,
            cx,
        )
    }
    pub(crate) fn project_label(&self, project: &Value) -> String {
        if project.s("id") == self.space().s("inspiration_id") {
            tr("inspiration")
        } else {
            project.s("name").to_string()
        }
    }
    pub(super) fn fork_candidates(&self) -> impl Iterator<Item = &Value> {
        let f = &self.form;
        let pinned = f
            .turn
            .as_ref()
            .map(|turn| self.board.task(&turn.task))
            .filter(|task| task.s("topic_id") == f.target);
        pinned
            .into_iter()
            .chain(self.board.tasks(&f.target).filter(move |t| {
                f.turn_for(t.s("id")).is_none()
                    && (t.s("id") == f.fork
                        || (t.s("status") == "completed" && t.s("race_state") != "inactive"))
            }))
    }
    fn option_rows(&self, which: &Pick, cx: &App) -> Vec<OptionRow> {
        let f = &self.form;
        let mut rows = vec![];
        let query = f.term(cx).to_lowercase();
        match which {
            Pick::ApiSource | Pick::ApiProtocol => {
                let selected = f.choices[0].s(if which == &Pick::ApiSource {
                    "source"
                } else {
                    "protocol"
                });
                for (id, name) in self.provider_options(which) {
                    rows.push(OptionRow::new(&id, name, "", id == selected))
                }
            }
            Pick::Project => {
                for p in self.board.data["projects"]
                    .items()
                    .iter()
                    .filter(|p| p.s("hostId") == f.host)
                {
                    rows.push(OptionRow::new(
                        p.s("id"),
                        self.project_label(p),
                        "folder-open",
                        p.s("id") == f.project,
                    ));
                }
            }
            Pick::Host => {
                rows.push(OptionRow::new(
                    "",
                    tr("thisDevice"),
                    "laptop",
                    f.host.is_empty(),
                ));
                for p in self.board.data["projects"].items() {
                    let host = p.s("hostId");
                    if !rows.iter().any(|v| v.id == host) {
                        rows.push(OptionRow::new(
                            host,
                            first(p.s("deviceName"), host),
                            "monitor",
                            f.host == host,
                        ))
                    }
                }
            }
            Pick::Fork => {
                rows.push(OptionRow::new(
                    "",
                    tr("blankSession"),
                    "",
                    f.fork.is_empty(),
                ));
                for t in self.fork_candidates() {
                    rows.push(OptionRow::new(
                        t.s("id"),
                        f.fork_label(t),
                        agent_icon(t["session"].s("agent")),
                        t.s("id") == f.fork,
                    ));
                }
            }
            Pick::Branch => {
                let data = self.data("branches");
                if f.kind == Kind::Task && query.is_empty() {
                    rows.push(OptionRow::new(
                        "",
                        tr("useTopicTree"),
                        "git-branch",
                        f.branch.is_empty(),
                    ))
                }
                for (key, prefix, section) in [
                    ("local", "refs/heads/", "localBranches"),
                    ("remote", "refs/remotes/", "remoteBranches"),
                ] {
                    let mut section = section;
                    for name in data[key]
                        .items()
                        .iter()
                        .filter_map(Value::as_str)
                        .filter(|n| n.to_lowercase().contains(&query))
                    {
                        let id =
                            if f.kind == Kind::Topic && key == "local" && name == data.s("current")
                            {
                                String::new()
                            } else {
                                format!("{prefix}{name}")
                            };
                        let mut row = OptionRow::new(&id, name, "git-branch", id == f.branch);
                        row.section = section;
                        section = "";
                        rows.push(row);
                    }
                }
            }
            _ => (),
        }
        rows
    }
    fn choose_option(&mut self, which: &Pick, key: &str, w: &mut Window, cx: &mut Cx) {
        match which {
            Pick::ApiSource | Pick::ApiProtocol => self.choose_api(which, key, w, cx),
            Pick::Project if key != self.form.project => self.select_project(key, w, cx),
            Pick::Host if key != self.form.host => {
                let id = self
                    .form
                    .project_on_host(key, self.board.data["projects"].items());
                self.select_project(&id, w, cx);
            }
            Pick::Branch => self.form.branch = key.to_string(),
            Pick::Fork => {
                self.choose_fork(key, w, cx);
                return;
            }
            _ => (),
        }
        self.creation_changed(w, cx);
        self.back(w, cx);
    }
    fn picker_options(&self, which: &Pick, w: &Window, cx: &Cx) -> Stateful<Div> {
        let f = &self.form;
        let c = self.colors;
        let branch = which == &Pick::Branch;
        let width = if branch {
            340.
        } else {
            f.targets
                .borrow()
                .get(which)
                .map(|b| f32::from(b.size.width) + 2.)
                .unwrap_or(237.)
        };
        let mut menu = popup("picker-options", width, c)
            .max_w(px(width))
            .p(px(if branch { 8. } else { 4. }))
            .rounded(px(if branch { 14. } else { 10. }))
            .gap(px(if branch { 6. } else { 4. }))
            .when(branch, |v| v.border_color(c.seam));
        let key = which.clone();
        let mut list = col()
            .id("picker-items")
            .overflow_y_scroll()
            .track_scroll(&f.picker_scroll)
            .max_h((w.viewport_size().height - px(86.)).min(px(if branch { 360. } else { 310. })));
        if branch {
            let field = f.picker_search.as_ref().unwrap();
            menu = menu.child(
                row()
                    .h(px(36.))
                    .flex_none()
                    .bg(c.bg)
                    .border_1()
                    .border_color(if field.focus_handle(cx).is_focused(w) {
                        c.focus()
                    } else {
                        transparent_black()
                    })
                    .rounded(px(8.))
                    .gap(px(8.))
                    .pl(px(9.))
                    .child(icon("search", 16., c.sub))
                    .child(
                        Input::new(field)
                            .appearance(false)
                            .bordered(false)
                            .text_size(ty::BODY.size())
                            .px(px(0.))
                            .flex_1(),
                    )
                    .child(
                        tool(
                            "reload-branches",
                            "refresh-cw",
                            c,
                            cx,
                            Self::refresh_branches,
                        )
                        .tool_label(tr("refresh"))
                        .w(px(36.)),
                    ),
            );
            let err = self.data("branches").s("error");
            if !err.is_empty() {
                menu = menu.child(label(err.to_string(), ty::CONTROL, c.red))
            }
        }
        let rows = self.option_rows(which, cx);
        if rows.is_empty() {
            list = list.child(label(tr("noResults"), ty::BODY, c.sub).p(px(8.)))
        }
        for (i, entry) in rows.into_iter().enumerate() {
            let pick = key.clone();
            let selected = if branch {
                c.accent.opacity(0.09)
            } else {
                c.selected
            };
            let mut item = col().flex_none();
            if !entry.section.is_empty() {
                item = item.child(
                    label(tr(entry.section), ty::META, c.sub)
                        .px(px(10.))
                        .py(px(8.))
                        .when(i > 0, |v| v.mt(px(4.)).border_t_1().border_color(c.seam)),
                )
            }
            item = item.child(
                action(("pick-row", i), cx, move |a, w, cx| {
                    a.choose_option(&pick, &entry.id, w, cx)
                })
                .aria_label(entry.name.clone())
                .h(px(if branch { 36. } else { 38. }))
                .gap(px(if branch { 8. } else { 10. }))
                .px(px(10.))
                .rounded(px(if branch { 8. } else { 7. }))
                .when(entry.selected || f.highlighted == Some(i), |v| {
                    v.bg(selected)
                })
                .hover(move |s| s.bg(if branch { selected } else { c.weak }))
                .when(!entry.symbol.is_empty(), |v| {
                    v.child(icon(entry.symbol, if branch { 16. } else { 19. }, c.text))
                })
                .child(
                    label(
                        entry.name,
                        if branch {
                            ty::TEXT_ROW
                        } else {
                            ty::MENU_OPTION
                        },
                        c.text,
                    )
                    .flex_1(),
                )
                .when(entry.selected, |v| v.child(icon("check", 16., c.accent))),
            );
            list = list.child(item)
        }
        menu.child(list)
    }
    pub(crate) fn picker_layer(&self, w: &Window, cx: &Cx) -> Option<impl IntoElement + use<>> {
        let f = &self.form;
        let which = f.picker.clone()?;
        let c = self.colors;
        let view = match &which {
            Pick::RaceInfo => popup("race-info", 280., c)
                .p(px(14.))
                .text_color(c.text)
                .typography(ty::TEXT_ROW)
                .child(tr(if f.collab {
                    "teamRaceHint"
                } else {
                    "individualRaceHint"
                })),
            Pick::Agent(slot) => self.catalog_popup(*slot, w, cx),
            _ => self.picker_options(&which, w, cx),
        };
        let above = matches!(which, Pick::RaceInfo | Pick::Agent(_) | Pick::Branch);
        let placement = if f.kind == Kind::Session {
            anchored()
                .attach(
                    self.chat.as_ref()?.config.bounds.get().map(|p| p.round()),
                    Anchor::TopLeft,
                )
                .anchor(Anchor::BottomLeft)
                .offset(point(px(-1.), px(-8.)))
                .snap_to_window_with_margin(px(12.))
        } else if matches!(f.kind, Kind::EditProject | Kind::BotAgent) {
            anchored()
                .attach(self.popup.trigger, Anchor::BottomLeft)
                .anchor(Anchor::TopLeft)
                .offset(point(px(0.), px(6.)))
                .snap_to_window_with_margin(px(10.))
        } else if f.kind == Kind::DefaultModel {
            anchored()
                .attach(self.popup.trigger, Anchor::BottomCenter)
                .anchor(Anchor::TopCenter)
                .offset(point(px(0.), px(7.)))
                .snap_to_window_with_margin(px(8.))
        } else {
            f.place(which.clone(), above)
        };
        // Anchor offsets are rounded relative to the parent. Centering an
        // odd-height popup here would put all its separators at half points.
        let mut layer = click_area("close-picker", cx, Self::back)
            .items_start()
            .absolute()
            .inset_0()
            .occlude()
            .cursor_default()
            .child(placement.child(view));
        if let Pick::Agent(slot) = which
            && let Some(child) = self.detail_layer(slot, w, cx)
        {
            layer = layer.child(child)
        }
        Some(
            div()
                .absolute()
                .inset_0()
                .child(layer)
                .focus_trap("picker-focus", f.picker_focus.as_ref()?),
        )
    }
    pub(crate) fn form_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Cx) -> bool {
        if self.panel != Some(Panel::Form) || self.popup.emoji.is_some() {
            return false;
        }
        let k = &e.keystroke;
        let key = k.key.as_str();
        let f = &self.form;
        if f.dropdown == Some(Pick::WindowSize)
            && key != "escape"
            && f.fields
                .get("window")
                .is_some_and(|s| s.focus_handle(cx).is_focused(w))
        {
            return false;
        }
        if key == "enter" && k.modifiers == Modifiers::secondary_key(cx) {
            if self.race_discussion_open() {
                self.send_criteria(w, cx)
            } else if f.picker.is_none() || f.kind == Kind::Session {
                self.submit_form(w, cx)
            }
        } else if let Some(which) = f.picker.clone() {
            if f.picker_search
                .as_ref()
                .is_some_and(|s| s.read(cx).is_composing())
            {
                return false;
            }
            if key == "escape" {
                if f.dropdown.is_some() || f.cascade.is_some() {
                    self.collapse_detail(w, cx)
                } else {
                    self.back(w, cx)
                }
            } else if key == "enter"
                && !f.picker_focus.as_ref().is_some_and(|h| h.is_focused(w))
                && !f
                    .picker_search
                    .as_ref()
                    .is_some_and(|s| s.focus_handle(cx).is_focused(w))
            {
                // Tab reached a concrete button. Let GPUI activate that button on key-up.
                return false;
            } else if let Pick::Agent(slot) = which {
                if !self.catalog_key(slot, key, w, cx) {
                    return false;
                }
            } else if matches!(key, "up" | "down" | "enter") {
                let rows = self.option_rows(&which, cx);
                if rows.is_empty() {
                    return false;
                }
                if key == "enter" {
                    if let Some(row) = rows.get(self.form.highlighted.unwrap_or(0)) {
                        self.choose_option(&which, &row.id, w, cx)
                    }
                } else {
                    self.move_highlight(key, rows.len())
                }
            } else {
                return false;
            }
        } else {
            return false;
        }
        cx.stop_propagation();
        w.prevent_default();
        cx.notify();
        true
    }
    fn move_highlight(&mut self, key: &str, n: usize) {
        if n == 0 {
            return;
        }
        let index = match (key, self.form.highlighted) {
            ("home", _) => 0,
            ("end", _) | ("up", None) => n - 1,
            ("up", Some(i)) => (i + n - 1) % n,
            (_, Some(i)) => (i + 1) % n,
            (_, None) => 0,
        };
        self.form.highlighted = Some(index);
        if self.form.dropdown.is_some() || self.form.cascade.is_some() {
            let header = self.form.cascade.is_some()
                || (index > 0 && self.form.dropdown == Some(Pick::WindowSize));
            self.form
                .detail_scroll
                .scroll_to_item(index + usize::from(header))
        } else {
            self.form.picker_scroll.scroll_to_item(index)
        }
    }
}

struct ModelRow {
    id: String,
    name: String,
    levels: Vec<String>,
    provider: Option<String>,
    detail: String,
}
fn labels(rows: &[Value]) -> Vec<String> {
    rows.iter()
        .filter_map(|r| r.as_str().or_else(|| r["id"].as_str()))
        .map(str::to_string)
        .collect()
}
fn account_id<'a>(choice: &'a Value, accounts: &'a Value) -> &'a str {
    let agent = choice.s("agent");
    let default = accounts["providers"]
        .items()
        .iter()
        .find(|p| p.s("native_agent") == agent);
    first(choice.s("provider_id"), default.map_or("", |p| p.s("id")))
}
impl Cala {
    fn agent_index(&self, slot: usize) -> Option<usize> {
        let id = self.form.choices[slot].s("agent");
        self.data("installed-agents")["agents"]
            .items()
            .iter()
            .filter(|r| r.yes("installed"))
            .position(|r| r.s("id") == id)
    }
    pub(super) fn has_agent(&self, slot: usize) -> bool {
        self.form.kind == Kind::DefaultModel || self.agent_index(slot).is_some()
    }
    pub(super) fn prepare_catalog(&mut self, slot: usize, w: &mut Window, cx: &mut Cx) {
        if self.form.kind != Kind::DefaultModel {
            let Some(ix) = self.agent_index(slot) else {
                return;
            };
            self.form.agent_strip.scroll_to_item(ix);
            self.refresh_catalog(slot, w, cx);
        }
        self.search_picker(self.model_placeholder(slot), w, cx);
        self.center_model(slot, w, cx);
    }
    fn selected_model(&self, slot: usize) -> &str {
        let id = self.form.choices[slot].s("model");
        if self.form.kind == Kind::Session && id == "default" {
            ""
        } else {
            id
        }
    }
    fn model_max_height(&self, w: &Window) -> Pixels {
        if self.form.kind == Kind::Session {
            // Only the list shrinks inside the session popup. Use its measured
            // viewport when centering the selection in a short window.
            let height = self.form.picker_scroll.bounds().size.height;
            return if height > px(0.) { height } else { px(216.) };
        }
        let mut height = w.viewport_size().height;
        if let Some(Pick::Agent(slot)) = self.form.picker
            && self.has_window_control(slot)
        {
            height -= px(41.);
        }
        (height - px(330.)).clamp(px(56.), px(238.))
    }
    pub(crate) fn center_model(&self, slot: usize, w: &Window, cx: &App) {
        if !self.form.term(cx).is_empty() {
            return;
        }
        let id = self.selected_model(slot);
        let rows = self.data("models")["models"].items();
        let ix = rows
            .iter()
            .filter(|m| self.form.kind != Kind::Session || m.s("id") != "default")
            .position(|m| m.s("id") == id);
        let height = self
            .model_max_height(w)
            .min(px((rows.len() + 1).clamp(3, 6) as f32 * 36.));
        let start = ix.map_or(0, |i| {
            (i + 1).saturating_sub((f32::from(height) / 72.) as usize)
        });
        self.form
            .picker_scroll
            .set_offset(point(px(0.), px(-36. * start as f32)))
    }
    fn accepts_model_id(&self, slot: usize) -> bool {
        let accounts = self.data("agent-providers");
        let preferred = account_id(&self.form.choices[slot], accounts);
        accounts["providers"].items().iter().any(|p| {
            p.s("source") == "custom"
                && (self.form.kind == Kind::DefaultModel || p.s("id") == preferred)
        })
    }
    fn model_placeholder(&self, slot: usize) -> &'static str {
        if self.accepts_model_id(slot) {
            "customModelSearch"
        } else {
            "searchModelsPlaceholder"
        }
    }
    fn refresh_catalog(&mut self, slot: usize, w: &mut Window, cx: &mut Cx) {
        let host = self.form.host.clone();
        let choice = self.form.choices[slot].clone();
        self.queries.remove("models");
        self.queries.remove("agent-providers");
        // Sources must remain selectable while the model catalog is loading.
        let agent = enc(choice.s("agent"));
        let route = routed(&host, &format!("providers?agent={agent}"));
        self.latest_job(
            "agent-providers",
            w,
            cx,
            move |core| core.get(&route),
            move |a, answer, w, cx| {
                if a.form.picker != Some(Pick::Agent(slot)) {
                    return;
                }
                let accounts = answer.unwrap_or_else(|e| json!({"error":e.to_string()}));
                let account = account_id(&choice, &accounts);
                let mut path = format!("agents/{agent}/models");
                if !account.is_empty() {
                    path += &format!("?provider_id={}", enc(account))
                }
                a.queries.insert("agent-providers".into(), accounts);
                if let Some(input) = &a.form.picker_search {
                    let hint = tr(a.model_placeholder(slot));
                    input.update(cx, |field, cx| field.set_placeholder(hint, w, cx));
                }
                a.latest_job(
                    "models",
                    w,
                    cx,
                    move |core| core.get(&routed(&host, &path)),
                    move |a, answer, w, cx| {
                        if a.form.picker != Some(Pick::Agent(slot)) {
                            return;
                        }
                        let models = answer.unwrap_or_else(|e| json!({"error":e.to_string()}));
                        a.queries.insert("models".into(), models);
                        a.center_model(slot, w, cx);
                        cx.notify()
                    },
                );
                cx.notify()
            },
        )
    }
    fn agent_options(&self, slot: usize) -> &Value {
        let f = &self.form;
        self.data(if f.host.is_empty() {
            "agents"
        } else {
            "task-agents"
        })["agents"]
            .items()
            .iter()
            .find(|v| v.s("id") == f.choices[slot].s("agent"))
            .unwrap_or(&Value::Null)
    }
    fn account_options(&self, slot: usize) -> Vec<OptionRow> {
        let c = &self.form.choices[slot];
        let data = self.data("agent-providers");
        let id = account_id(c, data);
        let pool = data["providers"]
            .items()
            .iter()
            .any(|p| p.s("native_agent") == c.s("agent"));
        data["providers"]
            .items()
            .iter()
            .filter(|p| !pool || !p.yes("builtin") || p.s("id") == id)
            .map(|p| {
                let mut name = if p.yes("builtin") {
                    format!("{} · {}", agent_name(c.s("agent")), tr("defaultLogin"))
                } else {
                    p.s("name").into()
                };
                name.push_str(" · ");
                name.push_str(&if p.s("kind") == "api" {
                    "API".to_string()
                } else {
                    tr("subscription")
                });
                OptionRow::new(
                    p.s("id"),
                    name,
                    "",
                    p.s("id") == id || (id.is_empty() && p.yes("builtin")),
                )
            })
            .collect()
    }
    fn catalog_info(&self, id: &str) -> &Value {
        self.data("models")["models"]
            .items()
            .iter()
            .find(|m| {
                if id.is_empty() {
                    m.yes("is_default")
                } else {
                    m.s("id") == id || m.s("resolved_model") == id
                }
            })
            .unwrap_or(&Value::Null)
    }
    // Search Enter accepts an exact custom-provider hit or the manual ID,
    // independently of the first substring match in display order.
    fn model_options(&self, slot: usize, cx: &App) -> (Vec<ModelRow>, Option<usize>) {
        let term = self.form.term(cx);
        let query = term.to_lowercase();
        let matches = |s: &str| s.to_lowercase().contains(&query);
        let mut rows = vec![];
        if matches(&tr("default")) {
            rows.push(ModelRow {
                id: String::new(),
                name: tr("default"),
                provider: None,
                detail: String::new(),
                levels: labels(self.catalog_info("")["reasoning_efforts"].items()),
            })
        }
        let data = self.data("models");
        let accounts = self.data("agent-providers")["providers"].items();
        let choice = &self.form.choices[slot];
        let unified = self.form.kind == Kind::DefaultModel;
        let show_sources = unified
            && (accounts.len() > 1
                || data["models"]
                    .items()
                    .iter()
                    .any(|m| m["offers"].items().len() > 1));
        let mut exact = rows.iter().position(|r| r.name == term);
        for m in data["models"].items() {
            if self.form.kind == Kind::Session && m.s("id") == "default" {
                continue;
            }
            let names = [m.s("name"), m.s("id")]
                .into_iter()
                .chain(m["aliases"].items().iter().filter_map(Value::as_str));
            if !names.clone().any(matches) {
                continue;
            }
            if exact.is_none() && names.into_iter().any(|s| s == term) {
                exact = Some(rows.len());
            }
            let levels = labels(m["reasoning_efforts"].items());
            let detail = if show_sources {
                let level = choice.s("reasoning_effort");
                let filter = !level.is_empty() && levels.iter().any(|s| s == level);
                let offers = m["offers"]
                    .items()
                    .iter()
                    .filter(|o| {
                        !filter
                            || o["levels"]
                                .items()
                                .iter()
                                .any(|v| v == level || v.s("id") == level)
                    })
                    .collect::<Vec<_>>();
                self.offer_summary(accounts.first().map_or("", |p| p.s("source")), &offers)
            } else {
                String::new()
            };
            rows.push(ModelRow {
                id: m.s("id").into(),
                name: first(m.s("name"), m.s("id")).into(),
                levels,
                provider: None,
                detail,
            })
        }
        if !term.is_empty() && exact.is_none() {
            let current = account_id(choice, self.data("agent-providers"));
            for account in accounts
                .iter()
                .filter(|p| p.s("source") == "custom" && (unified || p.s("id") == current))
            {
                rows.push(ModelRow {
                    id: term.clone(),
                    name: tr("useModelId").replace("{id}", &term),
                    levels: vec![],
                    provider: Some(account.s("id").into()),
                    detail: if unified {
                        account.s("name").into()
                    } else {
                        String::new()
                    },
                });
            }
        }
        let submit = exact.or_else(|| rows.iter().position(|r| r.provider.is_some()));
        (rows, submit)
    }
    fn pick_model_row(
        &mut self,
        slot: usize,
        id: &str,
        provider: Option<&str>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if self.busy {
            return;
        }
        if let Some(source) = provider {
            self.form.choices[slot]["provider_id"] = json!(source)
        }
        self.choose_model(slot, id, "", w, cx);
    }
    fn open_effort(&mut self, model: String, w: &mut Window, cx: &mut Cx) {
        if self.form.cascade.is_none() {
            // The keyboard-only list focus is transient. On leaving it
            // the user can immediately refine the search again.
            self.form.detail_trigger = w
                .focused(cx)
                .filter(|h| self.form.picker_focus.as_ref() != Some(h))
                .map(|h| h.downgrade());
        }
        self.form.cascade = Some(model);
        self.form.highlighted = None;
        self.form.submenu_timer = None;
        // Move keyboard navigation off the text field while the submenu owns it.
        if let Some(handle) = &self.form.picker_focus {
            handle.focus(w, cx);
        }
    }
    fn hover_effort(&mut self, id: Option<String>, over: bool, w: &mut Window, cx: &mut Cx) {
        if self.form.dropdown.is_some() {
            return;
        }
        let stamp = std::time::Instant::now();
        self.form.submenu_timer = Some(stamp);
        cx.spawn_in(w, async move |weak, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(if over { 120 } else { 180 }))
                .await;
            let _ = weak.update_in(cx, |a, w, cx| {
                if a.form.submenu_timer != Some(stamp) {
                    return;
                }
                a.form.submenu_timer = None;
                if a.panel != Some(Panel::Form)
                    || !matches!(a.form.picker, Some(Pick::Agent(_)))
                    || a.form.dropdown.is_some()
                    || a.form
                        .picker_search
                        .as_ref()
                        .is_some_and(|s| s.read(cx).is_composing())
                {
                    return;
                }
                if over && let Some(id) = id {
                    a.open_effort(id, w, cx);
                } else if a.form.cascade.is_some() && (over || a.form.cascade == id) {
                    a.collapse_detail(w, cx);
                }
                cx.notify()
            });
        })
        .detach();
    }
    // In Settings the model, speed and permissions share a single popover.
    // A model without any follow-up controls can close right after saving.
    pub(crate) fn default_model_saved(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.panel != Some(Panel::Form) || self.form.kind != Kind::DefaultModel {
            return;
        }
        let launch = &self.installed_agent(&self.form.target)["launch"];
        if launch["permission_modes"].is_array() || !self.speed_options(0).is_empty() {
            self.collapse_detail(w, cx);
        } else {
            self.dismiss(w, cx);
        }
    }
    fn collapse_detail(&mut self, w: &mut Window, cx: &mut Cx) {
        self.form.cascade = None;
        self.form.submenu_timer = None;
        self.form.dropdown = None;
        self.form.highlighted = None;
        // An effort submenu can open on hover, while the user is still
        // typing in search or has just changed speed or provider.
        if let Some(trigger) = self.form.detail_trigger.take().and_then(|h| h.upgrade()) {
            trigger.focus(w, cx)
        } else if let Some(s) = &self.form.picker_search {
            s.update(cx, |s, cx| s.focus(w, cx))
        }
        cx.notify()
    }
    fn detail_options(&self, slot: usize) -> Vec<OptionRow> {
        if self.form.dropdown == Some(Pick::Speed) {
            return self.speed_options(slot);
        } else if self.form.dropdown == Some(Pick::WindowSize) {
            return self.window_rows(slot);
        }
        if self.form.dropdown.is_some() {
            return self.account_options(slot);
        }
        let Some(id) = self.form.cascade.as_ref() else {
            return vec![];
        };
        let choice = &self.form.choices[slot];
        let levels = labels(self.catalog_info(id)["reasoning_efforts"].items());
        std::iter::once(String::new())
            .chain(levels)
            .map(|value| {
                OptionRow::new(
                    &value,
                    if value.is_empty() {
                        tr("default")
                    } else {
                        effort(&value)
                    },
                    "",
                    self.selected_model(slot) == id && choice.s("reasoning_effort") == value,
                )
            })
            .collect()
    }
    fn choose_detail(&mut self, slot: usize, key: &str, w: &mut Window, cx: &mut Cx) {
        if self.busy {
            return;
        }
        if self.form.dropdown == Some(Pick::Speed) {
            self.collapse_detail(w, cx);
            return self.choose_speed(slot, key, w, cx);
        }
        if self.form.dropdown == Some(Pick::WindowSize) {
            return self.choose_window(slot, key.parse().ok(), w, cx);
        }
        if self.form.dropdown.is_some() {
            let agent = self.form.choices[slot]["agent"].clone();
            let mode = self.form.choices[slot]["permission_mode"].clone();
            let choice = json!({"agent":agent,"provider_id":key,"permission_mode":mode});
            if self.form.kind == Kind::Session {
                self.collapse_detail(w, cx);
            }
            self.choose_agent_source(slot, choice, w, cx)
        } else if let Some(id) = self.form.cascade.take() {
            self.choose_model(slot, &id, key, w, cx)
        }
    }
    fn choose_agent_source(&mut self, slot: usize, choice: Value, w: &mut Window, cx: &mut Cx) {
        self.form.choices[slot] = choice;
        if self.form.reviewing(slot) {
            self.form.discussion.agent = self.form.choices[slot].clone();
        }
        // A session refreshes its catalog after Core accepts the switch.
        // Other pickers let the user choose a model before saving.
        if self.form.kind == Kind::Session {
            self.apply_configuration(None, w, cx)
        } else {
            self.pick(Pick::Agent(slot), w, cx);
            self.creation_changed(w, cx)
        }
    }
    pub(super) fn commit_agent_choice(
        &mut self,
        slot: usize,
        permission: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if self.form.reviewing(slot) {
            self.form.discussion.agent = self.form.choices[slot].clone();
        }
        match self.form.kind {
            Kind::Session => self.apply_configuration(None, w, cx),
            Kind::BotAgent => self.save_bot_agent(w, cx),
            Kind::EditProject => self.apply_project_agent(slot, w, cx),
            Kind::DefaultModel => {
                self.save_default(self.form.choices[slot].clone(), permission, w, cx)
            }
            _ => self.creation_changed(w, cx),
        }
    }
    fn choose_model(&mut self, slot: usize, id: &str, level: &str, w: &mut Window, cx: &mut Cx) {
        let info = self.catalog_info(id);
        let selected = if id.is_empty() && !level.is_empty() {
            info.s("id")
        } else {
            id
        }
        .to_owned();
        let speeds = available_speeds(info, level);
        let no_speeds = speeds.tiers.is_empty();
        let keep_tier = speeds.supports(self.form.choices[slot].s("service_tier"));
        let clear_window = selected.is_empty() && info.is_null();
        let choice = &mut self.form.choices[slot];
        if clear_window && choice["context_window"].is_number() {
            choice["context_window"] = Value::Null;
        }
        choice["model"] = if selected.is_empty() {
            Value::Null
        } else {
            json!(selected)
        };
        choice["reasoning_effort"] = if level.is_empty() {
            Value::Null
        } else {
            json!(level)
        };
        if !keep_tier {
            choice["service_tier"] = Value::Null
        }
        // Settings and Bot pickers finish their own navigation on success.
        if !self.form.kind.picker_only() || self.form.kind == Kind::Session {
            self.collapse_detail(w, cx);
        }
        if self.form.kind == Kind::Project && no_speeds {
            self.back(w, cx)
        }
        self.commit_agent_choice(slot, false, w, cx)
    }
    fn catalog_key(&mut self, slot: usize, key: &str, w: &mut Window, cx: &mut Cx) -> bool {
        if !self.has_agent(slot) {
            return matches!(key, "enter" | "down" | "up" | "right");
        }
        let nested = self.form.dropdown.is_some() || self.form.cascade.is_some();
        let i = self.form.highlighted.unwrap_or(0);
        if nested {
            let rows = self.detail_options(slot);
            match key {
                "left" => self.collapse_detail(w, cx),
                "up" | "down" | "home" | "end" => self.move_highlight(key, rows.len()),
                "enter" => {
                    if let Some(row) = rows.get(i) {
                        self.choose_detail(slot, &row.id, w, cx)
                    }
                }
                _ => return false,
            }
        } else {
            if matches!(key, "home" | "end" | "right" | "up") && self.form.highlighted.is_none() {
                return false;
            }
            if key == "up" && self.form.highlighted == Some(0) {
                self.collapse_detail(w, cx);
                return true;
            }
            if !matches!(key, "up" | "down" | "home" | "end" | "enter" | "right") {
                return false;
            }
            self.form.submenu_timer = None;
            let (rows, submit) = self.model_options(slot, cx);
            if key == "enter" && self.form.highlighted.is_none() && self.form.kind == Kind::Session
            {
                if self.accepts_model_id(slot)
                    && !self.form.term(cx).is_empty()
                    && let Some(row) = submit.and_then(|i| rows.get(i))
                {
                    self.pick_model_row(slot, &row.id, row.provider.as_deref(), w, cx);
                }
                return true;
            }
            if key == "enter"
                && self.form.highlighted.is_none()
                && rows.iter().filter(|r| r.provider.is_some()).count() > 1
            {
                return true;
            }
            match key {
                "up" | "down" | "home" | "end" => {
                    self.move_highlight(key, rows.len());
                    if self.form.highlighted.is_some()
                        && let Some(handle) = &self.form.picker_focus
                    {
                        handle.focus(w, cx);
                    }
                }
                "enter" | "right" => {
                    if let Some(row) = rows.get(i) {
                        if !row.levels.is_empty() {
                            self.open_effort(row.id.clone(), w, cx)
                        } else if key == "enter" {
                            self.pick_model_row(slot, &row.id, row.provider.as_deref(), w, cx)
                        } else {
                            return false;
                        }
                    }
                }
                _ => return false,
            }
        }
        true
    }
    fn detail_layer(&self, slot: usize, w: &Window, cx: &Cx) -> Option<Stateful<Div>> {
        let f = &self.form;
        if f.dropdown.is_none() && f.cascade.is_none() {
            return None;
        }
        let c = self.colors;
        let layer = |place: Anchored, menu: Stateful<Div>| {
            click_area("close-detail", cx, Self::collapse_detail)
                .absolute()
                .inset_0()
                .cursor_default()
                .occlude()
                .child(place.child(menu))
        };
        if f.dropdown == Some(Pick::WindowSize) {
            let (place, menu) = self.window_menu(slot, w, cx);
            return Some(layer(place, menu));
        }
        let compact = matches!(f.kind, Kind::Session | Kind::EditProject);
        let account = f.kind == Kind::Session && f.dropdown == Some(Pick::Provider);
        let drop = f.dropdown.clone().unwrap_or(Pick::Provider);
        let mut place = f.place(drop.clone(), false);
        let width = if let Some(id) = &f.cascade {
            let key = Pick::Effort(id.to_string());
            let bounds = f.targets.borrow().get(&key).copied().unwrap_or_default();
            let width = if compact { 176. } else { 184. };
            let (from, to, dx) = if bounds.right() + px(width + 15.) > w.viewport_size().width
                && bounds.left() > px(width + 15.)
            {
                (Anchor::TopLeft, Anchor::TopRight, -5.)
            } else {
                (Anchor::TopRight, Anchor::TopLeft, 5.)
            };
            place = anchored()
                .attach(bounds, from)
                .anchor(to)
                .offset(point(px(dx), px(0.)))
                .snap_to_window_with_margin(px(10.));
            width
        } else {
            f.targets
                .borrow()
                .get(&drop)
                .map(|b| f32::from(b.size.width) + if account { 2. } else { 0. })
                .unwrap_or(322.)
        };
        let mut sub = popup("options-detail", width, c)
            .max_w(px(width))
            .max_h(px(338.))
            .overflow_y_scroll()
            .track_scroll(&f.detail_scroll)
            .p(px(5.))
            .gap(px(1.));
        if account {
            sub = sub.p(px(4.)).gap_0().rounded(px(10.))
        } else if compact {
            sub = sub.p(px(6.)).gap_0().rounded(px(12.))
        }
        if f.dropdown.is_none() {
            sub = sub.child(
                label(
                    tr("reasoningEffort"),
                    if compact { ty::META } else { ty::CONTROL },
                    c.sub,
                )
                .h(px(31.))
                .flex()
                .items_center()
                .px(px(8.)),
            )
        }
        for (i, row) in self.detail_options(slot).into_iter().enumerate() {
            sub = sub.child(
                action(("option-detail", i), cx, move |a, w, cx| {
                    a.choose_detail(slot, &row.id, w, cx)
                })
                .aria_label(row.name.clone())
                .aria_selected(row.selected)
                .flex_none()
                .h(px(36.))
                .rounded(px(7.))
                .px(px(10.))
                .gap(px(6.))
                .hover(move |v| v.bg(c.selected))
                .when(row.selected || f.highlighted == Some(i), |v| {
                    v.bg(if account { c.selected } else { c.weak })
                })
                .when(compact && !account, |v| v.px(px(8.)))
                .when(account, |v| v.h(px(38.)).rounded(px(6.)).gap(px(10.)))
                .child(
                    label(
                        row.name,
                        if compact { ty::CONTROL } else { ty::BODY },
                        c.text,
                    )
                    .flex_1(),
                )
                .when(row.selected, |v| {
                    v.child(icon("check", 15., if account { c.text } else { c.accent }))
                }),
            );
        }
        if let Some(key) = &f.cascade {
            let key = key.clone();
            sub = sub.on_hover(cx.listener(move |a, over: &bool, w, cx| {
                if *over {
                    a.form.submenu_timer = None
                } else {
                    a.hover_effort(Some(key.clone()), false, w, cx)
                }
            }));
            return Some(
                div()
                    .id("detail-layer")
                    .absolute()
                    .inset_0()
                    .child(place.child(sub)),
            );
        }
        Some(layer(place, sub))
    }
}

impl Cala {
    fn permission_strip(&self, slot: usize, values: &[String], current: &str, cx: &Cx) -> Div {
        let c = self.colors;
        let mut strip = row()
            .flex_none()
            .border_t_1()
            .border_color(c.seam)
            .pt(px(8.))
            .h(px(37.))
            .gap(px(4.));
        for opt in values {
            let val = opt.clone();
            let selected = opt == current;
            let text = permission_text(opt);
            strip = strip.child(
                action(format!("permission_mode-{val}"), cx, move |a, w, cx| {
                    if a.busy {
                        return;
                    }
                    a.form.cascade = None;
                    a.form.choices[slot]["permission_mode"] = if val.is_empty() {
                        Value::Null
                    } else {
                        json!(val)
                    };
                    a.commit_agent_choice(slot, true, w, cx)
                })
                .aria_label(text.clone())
                .aria_selected(selected)
                .h_full()
                .flex_1()
                .justify_center()
                .rounded(px(10.))
                .border_1()
                .border_color(transparent_black())
                .hover(move |v| v.bg(c.selected))
                .when(selected, |v| v.bg(c.selected).border_color(c.seam))
                .child(label(
                    text,
                    ty::BODY,
                    if opt == "full_access" {
                        c.red
                    } else if selected {
                        c.text
                    } else {
                        c.sub
                    },
                )),
            );
        }
        strip
    }
    fn catalog_body(&self, slot: usize, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let f = &self.form;
        let choice = &f.choices[slot];
        let agents = self.data("installed-agents");
        let session = f.kind == Kind::Session;
        let mut tabs = row()
            .id("agent-tabs")
            .flex_none()
            .h(px(49.))
            .overflow_x_scroll()
            .track_scroll(&f.agent_strip)
            .border_b_1()
            .border_color(c.seam);
        for (i, row) in agents["agents"]
            .items()
            .iter()
            .filter(|a| a.yes("installed"))
            .enumerate()
        {
            let id = row.s("id").to_string();
            let name = first(row.s("name"), agent_name(&id)).to_owned();
            let active = id == choice.s("agent");
            let select = id.clone();

            tabs = tabs.child(
                action(("agent-tab", i), cx, move |a, w, cx| {
                    if !active {
                        a.choose_agent_source(slot, json!({"agent":select}), w, cx)
                    }
                })
                .aria_label(name.clone())
                .relative()
                .flex_1()
                .aria_selected(active)
                .min_w(px(44.))
                .h_full()
                .justify_center()
                .when(i > 0, |v| {
                    v.child(divider(c).absolute().left_0().h(px(22.)))
                })
                .hover(move |v| v.bg(c.weak))
                .child(agent_mark(&id, 23., c))
                .when(active, |v| {
                    v.child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left(relative(0.15))
                            .right(relative(0.15))
                            .h(px(3.))
                            .bg(c.text),
                    )
                })
                .tooltip(move |w, cx| {
                    gpui_component::tooltip::Tooltip::new(name.clone()).build(w, cx)
                }),
            );
        }
        let mut body = col().gap(px(8.)).min_h_0().font_weight(FontWeight::NORMAL);
        if f.kind != Kind::DefaultModel {
            if !agents.s("error").is_empty() {
                return body.child(button(
                    "agent-retry",
                    tr("retry"),
                    false,
                    c,
                    cx,
                    Self::load_pickable_agents,
                ));
            }
            if agents.is_null() {
                return body.child(
                    row()
                        .gap(px(8.))
                        .p(px(10.))
                        .child(icon("loader-circle", 15., c.sub))
                        .child(label(tr("loading"), ty::CONTROL, c.sub)),
                );
            }
            let mut installed = agents["agents"]
                .items()
                .iter()
                .filter(|a| a.yes("installed"))
                .peekable();
            if installed.peek().is_none() {
                return body
                    .child(label(tr("noInstalledAgentsDetected"), ty::CONTROL, c.sub).p(px(10.)));
            }
            if !f.reviewing(slot) {
                body = body.child(tabs);
            }
            if !installed.any(|p| p.s("id") == choice.s("agent")) {
                return body;
            }
        }
        if !self.data("agent-providers").s("error").is_empty() {
            body = body.child(
                action("reload-providers", cx, move |a, w, cx| {
                    a.refresh_catalog(slot, w, cx)
                })
                .aria_label(tr("reloadProviders"))
                .h(px(24.))
                .flex_none()
                .justify_center()
                .child(label(tr("reloadProviders"), ty::BRAND, c.text)),
            )
        }
        let accounts = self.account_options(slot);
        if f.kind != Kind::DefaultModel
            && !(f.kind == Kind::EditProject && slot == 1)
            && let Some(account) = accounts
                .iter()
                .find(|row| row.selected)
                .or_else(|| accounts.first())
        {
            body = body.child(
                option_line(
                    "agent-provider",
                    None,
                    account.name.clone(),
                    c,
                    cx,
                    |a, w, cx| {
                        a.form.detail_trigger = w.focused(cx).map(|h| h.downgrade());
                        a.form.cascade = None;
                        a.form.dropdown = Some(Pick::Provider);
                        a.form.highlighted = None;
                    },
                )
                .text_size(ty::CONTROL.size())
                .aria_label(format!("{} · {}", tr("modelAccount"), account.name))
                .relative()
                .h(px(39.))
                .rounded(px(10.))
                .when(f.dropdown == Some(Pick::Provider), |v| {
                    v.border_color(c.focus())
                })
                .child(f.target_view(Pick::Provider)),
            );
        }
        if let Some(field) = &f.picker_search {
            let focused = field.focus_handle(cx).is_focused(w);
            body = body.child(
                row()
                    .h(px(39.))
                    .flex_none()
                    .border_1()
                    .border_color(if focused { c.focus() } else { c.seam })
                    .when(focused, |v| v.bg(c.card).shadow(c.focus_ring(2., 0.12)))
                    .rounded(px(10.))
                    .gap(px(10.))
                    .px(px(12.))
                    .child(icon("search", 17., c.text))
                    .child(
                        Input::new(field)
                            .aria_label(tr("searchModels"))
                            .cleanable(!session)
                            .p_0()
                            .text_size(ty::BODY.size())
                            .appearance(false)
                            .bordered(false)
                            .flex_1(),
                    ),
            );
        }
        let size = (self.data("models")["models"].items().len() + 1).clamp(3, 6);
        let mut models = col()
            .id("picker-models")
            .overflow_y_scroll()
            .track_scroll(&f.picker_scroll)
            .h(px(size as f32 * 36.))
            .when(session, |v| v.min_h(px(36.)).flex_shrink(1.))
            .when(!session, |v| v.max_h(self.model_max_height(w)).flex_none());
        let (rows, _) = self.model_options(slot, cx);
        let catalog = self.data("models");
        let loading = catalog.is_null() || catalog.s("status") == "loading";
        if rows.is_empty() && !loading && catalog.s("error").is_empty() {
            models = models.child(label(tr("noMatchingModels"), ty::CONTROL, c.sub).p(px(11.)))
        }
        for (i, m) in rows.into_iter().enumerate() {
            let selected = m.id == self.selected_model(slot)
                && m.provider
                    .as_ref()
                    .is_none_or(|p| p == choice.s("provider_id"));
            let expanded = !m.levels.is_empty();
            let hover = m.id.clone();
            let key = m.id.clone();
            let target = Pick::Effort(m.id.clone());
            let title = if m.detail.is_empty() {
                m.name.clone()
            } else {
                format!("{} · {}", m.name, m.detail)
            };
            models = models.child(
                action(("agent-model", i), cx, move |a, w, cx| {
                    if expanded {
                        a.open_effort(key.clone(), w, cx)
                    } else {
                        if session && let Some(handle) = &a.form.picker_focus {
                            a.form.detail_trigger = Some(handle.downgrade());
                        }
                        a.pick_model_row(slot, &key, m.provider.as_deref(), w, cx)
                    }
                })
                .aria_label(title)
                .aria_selected(selected)
                .relative()
                .rounded(px(8.))
                .flex_none()
                .h(px(36.))
                .px(px(12.))
                .gap(px(12.))
                .hover(move |v| v.bg(c.selected))
                .on_hover(cx.listener(move |a, over: &bool, w, cx| {
                    a.hover_effort(expanded.then(|| hover.clone()), *over, w, cx)
                }))
                .when(
                    selected
                        || f.cascade.as_deref() == Some(m.id.as_str())
                        || f.cascade.is_none() && f.highlighted == Some(i),
                    |v| {
                        v.bg(if session {
                            c.focus().opacity(0.16)
                        } else {
                            c.info.opacity(0.14)
                        })
                    },
                )
                .child(label(m.name, ty::BODY, c.text).flex_1())
                .when(!m.detail.is_empty(), |v| {
                    v.child(label(m.detail, ty::INLINE_META, c.sub).max_w(relative(0.48)))
                })
                .when(expanded, |v| {
                    v.child(f.target_view(target))
                        .when(selected, |v| {
                            v.child(label(
                                effort(first(choice.s("reasoning_effort"), "default")),
                                ty::INLINE_META,
                                c.sub,
                            ))
                        })
                        .child(icon("chevron-right", 14., c.text))
                })
                .when(!expanded && selected, |v| {
                    v.child(icon("check", 16., c.text))
                }),
            );
        }
        if loading {
            models = models.child(
                row()
                    .gap(px(8.))
                    .p(px(10.))
                    .child(icon("loader-circle", 15., c.sub))
                    .child(label(tr("loadingModels"), ty::CONTROL, c.sub)),
            )
        } else if catalog.s("status") == "unsupported" {
            models = models.child(label(tr("modelListUnavailable"), ty::CONTROL, c.sub).p(px(10.)))
        }
        if !catalog.s("error").is_empty() {
            models = models.child(
                row()
                    .h(px(36.))
                    .gap(px(8.))
                    .px(px(12.))
                    .flex_none()
                    .id("model-error")
                    .role(gpui::Role::Alert)
                    .child(label(tr("couldNotLoadModels"), ty::CONTROL, c.attention).flex_1())
                    .child(
                        tool("model-retry", "refresh-cw", c, cx, move |a, w, cx| {
                            if a.form.kind == Kind::DefaultModel {
                                return a.load_agent_catalog(&a.form.target.clone(), w, cx);
                            }
                            a.refresh_catalog(slot, w, cx)
                        })
                        .tool_label(tr("retry")),
                    ),
            );
        }
        body = body.child(models);
        if let Some(speed) = self.speed_picker(slot, cx) {
            body = body.child(speed)
        }
        if f.reviewing(slot) {
            return body;
        }
        body = body.children(self.window_picker(slot, cx));
        let key = if f.host.is_empty() {
            "agents"
        } else {
            "task-agents"
        };
        if matches!(f.kind, Kind::Task | Kind::Topic | Kind::Session)
            && !self.data(key).s("error").is_empty()
        {
            let retry = action("access-retry", cx, move |a, w, cx| {
                a.load(key, &routed(&a.form.host, "agents"), w, cx)
            })
            .aria_label(tr("reloadAccessOptions"))
            .h(px(36.))
            .flex_none()
            .px(px(10.))
            .gap(px(10.))
            .rounded(px(6.))
            .justify_center()
            .hover(move |v| v.bg(c.selected))
            .child(icon("refresh-cw", 15., c.sub))
            .child(label(tr("reloadAccessOptions"), ty::CONTROL, c.sub));
            return if session {
                self.config_footer(body.child(retry), cx)
            } else {
                body.child(retry)
            };
        }
        let agent = self.agent_options(slot);
        let permissions = if f.kind == Kind::DefaultModel {
            labels(self.installed_agent(choice.s("agent"))["launch"]["permission_modes"].items())
        } else {
            labels(agent["capabilities"]["permission_modes"].items())
        };
        let access = first(
            choice.s("permission_mode"),
            agent["defaults"].s("permission_mode"),
        );
        if !matches!(f.kind, Kind::Project | Kind::EditProject | Kind::BotAgent)
            && !permissions.is_empty()
        {
            body = body.child(self.permission_strip(slot, &permissions, access, cx));
        }
        if session {
            self.config_footer(body, cx)
        } else {
            body
        }
    }
    fn catalog_popup(&self, slot: usize, w: &Window, cx: &Cx) -> Stateful<Div> {
        let width = self
            .form
            .targets
            .borrow()
            .get(&Pick::Agent(slot))
            .map(|b| f32::from(b.size.width) + 2.)
            .unwrap_or(490.);
        let width = match self.form.kind {
            Kind::Session => self.chat.as_ref().map_or(436., |ch| {
                (f32::from(ch.config.bounds.get().size.width) + 2.)
                    .min(480.)
                    .min(f32::from(w.viewport_size().width) - 24.)
            }),
            Kind::DefaultModel => 340.,
            Kind::EditProject => f32::from(self.popup.trigger.size.width) + 2.,
            Kind::BotAgent => 340.,
            _ => width.max(352.),
        };
        popup("agent-picker", width, self.colors)
            .max_w(px(width))
            .rounded(px(18.))
            .p(px(12.))
            .when(self.form.kind != Kind::Session, |v| v.py(px(12.5)))
            .when(self.form.kind == Kind::Session, |v| {
                let top = self
                    .chat
                    .as_ref()
                    .map_or(w.viewport_size().height, |ch| ch.config.bounds.get().top());
                v.rounded(px(20.))
                    .max_h((top - px(20.)).max(px(120.)))
                    .overflow_y_scroll()
            })
            .child(self.catalog_body(slot, w, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{Form, Kind, Pick};

    #[test]
    fn back_returns_to_a_sheet_only_for_nested_pickers() {
        for kind in [Kind::Task, Kind::Topic, Kind::Project, Kind::Provider] {
            let picker = if kind == Kind::Provider {
                Pick::ApiSource
            } else {
                Pick::Agent(0)
            };
            let mut form = Form {
                kind,
                picker: Some(picker.clone()),
                ..Default::default()
            };
            assert_eq!(form.take_nested_picker(), Some(picker));
            assert_eq!(form.take_nested_picker(), None);
        }
        for kind in [
            Kind::Session,
            Kind::EditProject,
            Kind::DefaultModel,
            Kind::BotAgent,
        ] {
            let mut form = Form {
                kind,
                picker: Some(Pick::Agent(0)),
                ..Default::default()
            };
            assert_eq!(form.take_nested_picker(), None);
            assert_eq!(form.picker, Some(Pick::Agent(0)));
        }
    }
}
