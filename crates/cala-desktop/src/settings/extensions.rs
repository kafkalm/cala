use super::*;
use crate::extensions::{Group, Item, default_zone, extension_title, row_zone};
use projects::{crumb, search_box};

#[derive(Default)]
pub(super) struct Editor {
    query: Option<Entity<InputState>>,
    filters: [usize; 2],
    order: bool,
    repo: Option<Entity<InputState>>,
    kind: usize,
    path: String,
    candidate: Value,
    inspecting: bool,
    error: String,
    reveal: Option<String>,
    pub scroll: ScrollHandle,
}
#[derive(Clone)]
struct Drag {
    key: String,
    name: String,
    c: Colors,
}
impl Render for Drag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        row()
            .h(px(36.))
            .px(px(12.))
            .rounded(px(7.))
            .shadow_sm()
            .bg(self.c.card)
            .gap(px(7.))
            .child(icon("grip-vertical", 16., self.c.sub))
            .child(label(self.name.clone(), ty::BODY, self.c.text))
    }
}
fn name(r: &Value) -> String {
    first(r.s("name"), &extension_title(r.s("id"))).to_owned()
}
fn compact_entries(rows: &[Value]) -> Value {
    Value::Array(
        rows.iter()
            .map(|r| {
                let mut entry = json!({"id":r["id"],"enabled":r["enabled"]});
                if !r.s("zone").is_empty() {
                    entry["zone"] = r["zone"].clone()
                }
                entry
            })
            .collect(),
    )
}
fn movable(r: &Value) -> bool {
    r.s("input") != "source"
}
fn move_to(rows: &[Value], id: &str, zone: &str, index: usize) -> Option<Vec<Value>> {
    let from = rows.iter().position(|r| r.s("id") == id && movable(r))?;
    let mut next = rows.to_vec();
    let mut item = next.remove(from);
    let group: Vec<_> = next
        .iter()
        .enumerate()
        .filter(|(_, r)| movable(r) && row_zone(r) == zone)
        .map(|(i, _)| i)
        .collect();
    let at = group
        .get(index)
        .copied()
        .or_else(|| group.last().map(|n| n + 1))
        .unwrap_or(next.len());
    if first(item.s("default_zone"), default_zone(id)) == zone {
        item.as_object_mut()?.remove("zone");
    } else {
        item["zone"] = json!(zone)
    }
    next.insert(at, item);
    (next != rows).then_some(next)
}
fn sorted<'a>(rows: &'a [Value], filters: [usize; 2], query: &str) -> [Vec<&'a Value>; 2] {
    let mut lists: [Vec<&Value>; 2] = Default::default();
    let query = query.to_lowercase();
    let zh = tr("settings") == "设置";
    for r in rows {
        let community = usize::from(!r.s("name").is_empty());
        if filters[0] != 0 && filters[0] != community + 1 {
            continue;
        }
        if filters[1] != 0 && r.yes("enabled") != (filters[1] == 1) {
            continue;
        }
        if !query.is_empty() {
            let text = format!(
                "{} {} {} {} {}",
                name(r),
                r.s("id"),
                r.s("author"),
                r["origins"],
                if r.s("id") == "sources" {
                    "github pr pull request issue"
                } else {
                    ""
                }
            )
            .to_lowercase();
            if !query.split_whitespace().all(|q| text.contains(q)) {
                continue;
            }
        }
        lists[community].push(r)
    }
    for list in &mut lists {
        list.sort_by_cached_key(|r| {
            let text = name(r).to_lowercase();
            let latin = text.starts_with(|c: char| c.is_ascii_alphabetic());
            let zh_order = if zh {
                match r.s("id") {
                    "sources" => 1,
                    "timing" => 2,
                    "finished_at" => 3,
                    "device" => 4,
                    _ => 0,
                }
            } else {
                0
            };
            (!latin, zh_order, text, r.s("id").to_owned())
        })
    }
    lists
}
impl Cala {
    fn extension_global(&self) -> bool {
        matches!(
            self.preferences.detail.as_str(),
            "cardExtensions" | "project-defaults"
        )
    }
    fn extension_target(&self) -> String {
        let id = &self.preferences.project.id;
        if self.extension_global() {
            routed(&owner(id), "card-extensions/defaults")
        } else {
            resource("projects", id, "card-extensions")
        }
    }
    fn extension_rows(&self) -> (&[Value], bool) {
        if self.extension_global() {
            return (self.data("default-extensions").items(), false);
        }
        let data = self.data("project-extensions");
        if data["custom"].is_array() {
            (data["custom"].items(), false)
        } else {
            (data["defaults"].items(), true)
        }
    }
    pub(super) fn extension_state(&self, state: &mut Value) {
        let edit = &self.preferences.extensions;
        let (rows, inherit) = self.extension_rows();
        state["extension_count"] = json!(rows.len());
        state["inherited"] = json!(inherit);
        state["extension_global"] = json!(self.extension_global());
        state["reorder"] = json!(edit.order);
        state["extension_preview"] = json!(!edit.candidate.s("ticket").is_empty());
        state["install"] = json!(self.panel == Some(Panel::ExtensionInstall));
        state["extension_error"] = json!(!edit.error.is_empty());
        state["enabled"] = json!(rows.iter().filter(|row| row.yes("enabled")).count());
        state["found"] = json!(
            sorted(rows, edit.filters, "")
                .iter()
                .map(Vec::len)
                .sum::<usize>()
        )
    }
    pub(super) fn load_project_extensions(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.preferences.extensions.query.is_none() {
            let query = cx.new(|cx| InputState::new(w, cx).placeholder(tr("extensionSearch")));
            cx.subscribe_in(&query, w, |_, _, _: &InputEvent, _, cx| cx.notify())
                .detach();
            self.preferences.extensions.query = Some(query)
        }
        let path = self.extension_target();
        if self.extension_global() {
            self.load("default-extensions", &path, w, cx)
        } else {
            self.load(
                "project-extensions",
                &format!("{path}?include_defaults=true"),
                w,
                cx,
            )
        }
    }
    pub(crate) fn open_extension_defaults(&mut self, project: bool, w: &mut Window, cx: &mut Cx) {
        if self.busy {
            return;
        }
        self.preferences.detail = if project {
            "project-defaults"
        } else {
            "cardExtensions"
        }
        .into();
        self.preferences.extensions = Editor::default();
        self.load_project_extensions(w, cx);
        cx.notify()
    }
    fn save_extension_rows(&mut self, rows: Option<Vec<Value>>, w: &mut Window, cx: &mut Cx) {
        if self.busy {
            return;
        }
        let path = self.extension_target();
        let update = path.clone();
        let body = rows.as_deref().map(compact_entries).unwrap_or(Value::Null);
        self.mutate(
            if rows.is_none() { "DELETE" } else { "PUT" },
            path,
            body,
            w,
            cx,
            move |a, _, w, cx| {
                if a.extension_target() != update {
                    return;
                }
                if a.extension_global() {
                    a.queries.insert("default-extensions".into(), json!(rows));
                } else if let Some(v) = a.queries.get_mut("project-extensions") {
                    v["custom"] = json!(rows)
                }
                a.load_project_extensions(w, cx)
            },
        )
    }
    fn toggle_extension(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let mut rows = self.extension_rows().0.to_vec();
        if let Some(row) = rows
            .iter_mut()
            .find(|r| r.s("id") == id && !r.yes("locked"))
        {
            row["enabled"] = json!(!row.yes("enabled"));
            self.save_extension_rows(Some(rows), w, cx)
        }
    }
    fn reorder_extension(
        &mut self,
        key: &str,
        zone: &str,
        index: usize,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if let Some(rows) = move_to(self.extension_rows().0, key, zone, index) {
            self.save_extension_rows(Some(rows), w, cx)
        }
    }
    pub(super) fn default_extensions_view(&self, cx: &Cx) -> Div {
        let parent = if self.preferences.detail == "project-defaults" {
            self.project_label(self.board.project(&self.preferences.project.id))
        } else {
            tr("general")
        };
        col()
            .flex_none()
            .gap(px(19.))
            .child(crumb(parent, tr("cardExtensions"), self.colors, cx))
            .child(self.extension_editor(true, cx))
    }
    fn context_topic(&self) -> &Value {
        let id = &self.preferences.project.id;
        self.board.data["topics"]
            .items()
            .iter()
            .find(|t| {
                t.s("status") != "archived"
                    && if id.is_empty() {
                        owner(t.s("project_id")).is_empty()
                    } else {
                        t.s("project_id") == id
                    }
            })
            .unwrap_or(&Value::Null)
    }
    fn sample_project(&self) -> &Value {
        self.board.project(first(
            &self.preferences.project.id,
            first(
                self.context_topic().s("project_id"),
                self.space().s("inspiration_id"),
            ),
        ))
    }
    fn samples(&self, rows: &[Value]) -> HashMap<String, Item> {
        let topic = self.context_topic();
        let project = self.sample_project();
        let tasks = self.board.tasks(topic.s("id")).collect::<Vec<_>>();
        rows.iter()
            .map(|r| {
                (
                    r.s("id").to_owned(),
                    Item::sample(r, topic, &tasks, project, &self.prefs.completed_time_format),
                )
            })
            .collect()
    }
    fn extension_preview(
        &self,
        rows: &[Value],
        samples: &HashMap<String, Item>,
        single: bool,
        cx: &Cx,
    ) -> Div {
        let c = self.colors;
        let mut groups = [Group::default(), Group::default()];
        for r in rows {
            if !single && (!r.yes("enabled") || !movable(r)) {
                continue;
            }
            let group = &mut groups[usize::from(row_zone(r) == "footer")];
            if r.s("id") == "sources" && !single {
                let mut providers = rows
                    .iter()
                    .filter(|v| !movable(v) && v.yes("enabled"))
                    .peekable();
                if providers.peek().is_some() {
                    for p in providers {
                        if let Some(i) = samples.get(p.s("id")) {
                            group.push(Item {
                                key: "sources".into(),
                                link: true,
                                ..i.clone()
                            })
                        }
                    }
                    continue;
                }
            }
            if let Some(i) = samples.get(r.s("id")) {
                group.push(i.clone())
            }
        }
        let [tags, footer] = groups;
        let mut card = box_view(c)
            .w(px(380.))
            .max_w_full()
            .px(px(16.))
            .pt(px(12.))
            .gap(px(4.))
            .rounded(px(11.))
            .pb(px(8.))
            .shadow(vec![BoxShadow {
                inset: false,
                color: gpui::black().opacity(0.05),
                offset: point(px(0.), px(1.)),
                blur_radius: px(4.),
                spread_radius: px(0.),
            }]);
        if !single {
            card = card.child(
                row()
                    .gap(px(8.))
                    .h(px(17.))
                    .child(icon("folder", 14., c.sub))
                    .child(label(
                        self.project_label(self.sample_project()),
                        ty::NOTE,
                        c.sub,
                    )),
            )
        }
        card = card.child(
            row()
                .gap(px(8.))
                .h(px(20.))
                .child(icon("chevron-down", 14., c.text))
                .child(label(
                    first(title(self.context_topic()), &tr("newTopic")).to_owned(),
                    ty::TITLE,
                    c.text,
                )),
        );
        if !tags.items.is_empty() {
            card = card.child(tags.row("", false, 380., c, cx).h(px(24.)))
        }
        if !footer.items.is_empty() {
            card = card.child(
                footer
                    .row("", true, 380., c, cx)
                    .h(px(29.))
                    .pt(px(4.))
                    .border_t_1()
                    .border_color(c.line),
            )
        } else {
            card = card.pb(px(12.))
        }
        let heading = label(tr("extensionPreview"), ty::CAPTION, c.sub);
        if single {
            return col()
                .flex_none()
                .gap(px(6.))
                .child(heading.h(px(20.)))
                .child(card.w_full());
        }
        row()
            .relative()
            .flex_none()
            .justify_center()
            .rounded(px(12.))
            .p(px(16.))
            .bg(if c.dark { c.weak } else { rgb(0xe6e9ed).into() })
            .child(heading.absolute().left(px(16.)).top(px(16.)))
            .child(card)
    }
    pub(super) fn extension_editor(&self, global: bool, cx: &Cx) -> Div {
        let c = self.colors;
        let data = self.data(if global {
            "default-extensions"
        } else {
            "project-extensions"
        });
        let (rows, inherit) = self.extension_rows();
        let mut header = row()
            .flex_none()
            .h(px(34.))
            .gap(px(12.))
            .child(label(
                tr("cardExtensions"),
                if global { ty::PAGE } else { ty::TITLE },
                c.text,
            ))
            .child(spacer());
        if !inherit && owner(&self.preferences.project.id).is_empty() {
            header = header.child(
                action("install", cx, Self::open_install_extension)
                    .h_full()
                    .px(px(12.))
                    .gap(px(6.))
                    .rounded(px(9.))
                    .border_1()
                    .border_color(c.seam)
                    .bg(c.card)
                    .hover(move |s| s.bg(c.weak))
                    .child(icon("plus", 15., c.text))
                    .child(label(tr("extensionInstall"), ty::CAPTION, c.text)),
            )
        }
        if !global {
            header = header.child(
                action("defaults", cx, |a, w, cx| {
                    a.open_extension_defaults(true, w, cx)
                })
                .h_full()
                .gap(px(5.))
                .pr(px(4.))
                .child(label(tr("globalSettings"), ty::CAPTION, c.accent))
                .child(icon("arrow-up-right", 14., c.accent)),
            )
        }
        let mut body = col().flex_none().gap(px(10.)).child(header);
        if !data.s("error").is_empty() {
            return body.child(
                row()
                    .child(label(data.s("error").to_string(), ty::BODY, c.red))
                    .child(
                        tool(
                            "retry-extensions",
                            "refresh-cw",
                            c,
                            cx,
                            Self::load_project_extensions,
                        )
                        .tool_label(tr("retry")),
                    ),
            );
        }
        if data.is_null() {
            return body.child(label(tr("loading"), ty::BODY, c.sub));
        }
        if !global {
            let mut mode = row()
                .flex_none()
                .h(px(44.))
                .p(px(4.))
                .gap(px(4.))
                .rounded(px(11.))
                .border_1()
                .border_color(c.line)
                .bg(c.weak)
                .mb(px(6.));
            for (flag, key) in [(true, "followGlobal"), (false, "customExtensions")] {
                mode = mode.child(segment(
                    key,
                    tr(key),
                    flag == inherit,
                    c,
                    cx,
                    move |a, w, cx| {
                        if !a.busy && a.extension_rows().1 != flag {
                            a.preferences.extensions.order = false;
                            a.save_extension_rows(
                                (!flag).then(|| a.extension_rows().0.to_vec()),
                                w,
                                cx,
                            )
                        }
                    },
                ))
            }
            body = body.child(mode);
        }
        let samples = self.samples(rows);
        let preview = self.extension_preview(rows, &samples, false, cx);
        if inherit {
            return body.child(preview);
        }
        body.child(self.extension_catalog(rows, &samples, preview, cx))
    }
}

impl Cala {
    pub(crate) fn extension_filters(&self, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let mut menu = popup("filter-extensions", 184., c)
            .p(px(4.))
            .gap_0()
            .border_color(c.seam);
        for (group, [heading, all, one, two]) in [
            ["source", "all", "extensionBuiltin", "extensionCommunity"],
            [
                "extensionState",
                "all",
                "extensionEnabled",
                "extensionDisabled",
            ],
        ]
        .into_iter()
        .enumerate()
        {
            if group > 0 {
                menu = menu.child(separator(c).bg(c.seam).my(px(4.)))
            }
            menu = menu.child(label(tr(heading), ty::NOTE, c.sub).py(px(5.)).px(px(10.)));
            for (index, key) in [all, one, two].into_iter().enumerate() {
                let selected = self.preferences.extensions.filters[group] == index;
                menu = menu.child(
                    action(
                        ("extension-choice", group * 3 + index),
                        cx,
                        move |a, _, _| a.preferences.extensions.filters[group] = index,
                    )
                    .h(px(38.))
                    .px(px(10.))
                    .rounded(px(7.))
                    .when(selected, |v| v.bg(c.selected))
                    .hover(move |s| s.bg(c.selected))
                    .child(label(tr(key), ty::BODY, c.text).flex_1())
                    .when(selected, |v| v.child(icon("check", 15., c.accent))),
                )
            }
        }
        menu
    }
    fn extension_toolbar(&self, cx: &Cx) -> Div {
        let c = self.colors;
        let edit = &self.preferences.extensions;
        let order = edit.order;
        let mut tools = row().h(px(36.)).gap(px(8.)).flex_none();
        if order {
            tools = tools.child(label(tr("extensionReorder"), ty::ACTION, c.text).flex_1())
        } else if let Some(entry) = &edit.query {
            let active = edit.filters.iter().filter(|i| **i != 0).count();
            tools = tools
                .child(
                    search_box(entry, "extensionSearch", c)
                        .h_full()
                        .flex_1()
                        .min_w_0(),
                )
                .child(
                    trigger("extension-filters", cx, |a, w, cx| {
                        a.show(Panel::ExtensionFilters, w, cx)
                    })
                    .h_full()
                    .px(px(12.))
                    .rounded(px(9.))
                    .border_1()
                    .border_color(c.seam)
                    .gap(px(8.))
                    .bg(if active > 0 { c.selected } else { c.card })
                    .hover(move |s| s.bg(c.selected))
                    .child(icon("sliders-horizontal", 15., c.text))
                    .child(label(tr("extensionFilter"), ty::FIELD, c.text))
                    .when(active > 0, |s| {
                        s.child(
                            label(active.to_string(), ty::META, c.ink)
                                .px(px(4.))
                                .rounded_full()
                                .bg(c.accent),
                        )
                    }),
                )
        }
        let color = if order { c.ink } else { c.text };
        tools.child(
            action("extension-order", cx, move |a, _, _| {
                a.preferences.extensions.order = !order
            })
            .gap(px(8.))
            .h_full()
            .px(px(12.))
            .bg(if order { c.accent } else { c.card })
            .rounded(px(9.))
            .border_1()
            .border_color(c.seam)
            .hover(move |s| s.bg(if order { c.info } else { c.selected }))
            .child(icon(
                if order { "check" } else { "arrow-up-down" },
                15.,
                color,
            ))
            .child(label(
                tr(if order {
                    "extensionDone"
                } else {
                    "extensionReorder"
                }),
                ty::FIELD,
                color,
            )),
        )
    }
    fn extension_catalog(
        &self,
        rows: &[Value],
        samples: &HashMap<String, Item>,
        preview: Div,
        cx: &Cx,
    ) -> Div {
        let c = self.colors;
        let edit = &self.preferences.extensions;
        let mut view = col()
            .flex_none()
            .child(preview)
            .child(self.extension_toolbar(cx).mt(px(12.)).mb(px(10.)));
        if edit.order {
            let mut list = box_view(c);
            for (zone, heading) in [
                ("below_title", "extensionBelowTitle"),
                ("footer", "extensionFooter"),
            ] {
                list = list.child(
                    row()
                        .id(zone)
                        .bg(c.weak)
                        .flex_none()
                        .px(px(16.))
                        .h(px(34.))
                        .drag_over::<Drag>(move |s, _, _, _| s.bg(c.selected))
                        .on_drop(cx.listener(move |a, drag: &Drag, w, cx| {
                            a.reorder_extension(&drag.key, zone, 0, w, cx)
                        }))
                        .child(label(tr(heading), ty::CONTROL_ACTION, c.sub)),
                );
                for (i, r) in rows
                    .iter()
                    .filter(|r| movable(r) && row_zone(r) == zone)
                    .enumerate()
                {
                    list = list.child(self.extension_line(r, samples, Some((zone, i)), true, cx));
                    if r.s("id") == "sources" {
                        for provider in rows.iter().filter(|p| !movable(p)) {
                            list =
                                list.child(self.extension_line(provider, samples, None, true, cx))
                        }
                    }
                }
            }
            return view.child(list);
        }
        let text = edit
            .query
            .as_ref()
            .map(|q| q.read(cx).value().to_string())
            .unwrap_or_default();
        let mut any = false;
        for (key, group) in ["extensionBuiltin", "extensionCommunity"]
            .into_iter()
            .zip(sorted(rows, edit.filters, &text))
        {
            if group.is_empty() {
                continue;
            }
            let section = row()
                .flex_none()
                .gap(px(8.))
                .mt(px(if any { 16. } else { 4. }))
                .mb(px(8.))
                .px(px(4.))
                .h(px(18.))
                .child(label(tr(key), ty::CAPTION_VALUE, c.sub))
                .child(label(group.len().to_string(), ty::CAPTION, c.muted));
            let mut list = box_view(c);
            for (i, r) in group.iter().enumerate() {
                list = list.child(self.extension_line(r, samples, None, i > 0, cx))
            }
            view = view.child(section).child(list);
            any = true
        }
        if !any {
            view = view.child(
                row()
                    .justify_center()
                    .h(px(90.))
                    .gap(px(10.))
                    .child(label(tr("noResults"), ty::BODY, c.sub))
                    .child(button(
                        "reset",
                        tr("extensionReset"),
                        false,
                        c,
                        cx,
                        |a, w, cx| {
                            let edit = &mut a.preferences.extensions;
                            edit.filters = [0; 2];
                            if let Some(input) = &edit.query {
                                input.update(cx, |s, cx| {
                                    s.set_value("", w, cx);
                                    s.focus(w, cx)
                                })
                            }
                        },
                    )),
            )
        }
        view
    }
    fn extension_line(
        &self,
        r: &Value,
        samples: &HashMap<String, Item>,
        position: Option<(&'static str, usize)>,
        border: bool,
        cx: &Cx,
    ) -> Stateful<Div> {
        let c = self.colors;
        let key = r.s("id");
        let text = name(r);
        let title = [text.as_str(), r.s("version"), r.s("author")]
            .into_iter()
            .filter(|v| !v.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let mut line = row()
            .id(format!("extension-{key}"))
            .group("extension")
            .gap(px(10.))
            .px(px(16.))
            .flex_none()
            .h(px(46.))
            .when(border, |v| v.border_t_1().border_color(c.line))
            .tooltip(move |w, cx| {
                gpui_component::tooltip::Tooltip::new(title.clone()).build(w, cx)
            });
        // An installation appends a disabled entry, but the filtered
        // catalog sorts by name. Scroll just enough to expose its row.
        if self.preferences.extensions.reveal.as_deref() == Some(key) {
            let owner = cx.weak_entity();
            let id = key.to_string();
            line = line.relative().child(
                canvas(
                    move |bounds, _, cx| {
                        cx.defer(move |cx| {
                            let _ = owner.update(cx, |a, cx| {
                                let editor = &mut a.preferences.extensions;
                                if editor.reveal.as_ref() != Some(&id) {
                                    return;
                                }
                                editor.reveal = None;
                                let scroll = &editor.scroll;
                                let port = scroll.bounds();
                                let delta = if bounds.top() < port.top() {
                                    bounds.top() - port.top()
                                } else {
                                    (bounds.bottom() - port.bottom()).max(px(0.))
                                };
                                if delta != px(0.) {
                                    scroll.set_offset(scroll.offset() - point(px(0.), delta));
                                    cx.notify();
                                }
                            });
                        })
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            );
        }
        if let Some((zone, index)) = position {
            let drag = Drag {
                key: key.into(),
                name: text.clone(),
                c,
            };
            line = line
                .drag_over::<Drag>(move |s, _, _, _| s.bg(c.selected))
                .on_drop(cx.listener(move |a, drag: &Drag, w, cx| {
                    a.reorder_extension(&drag.key, zone, index, w, cx)
                }))
                .child(
                    row()
                        .id("extension-handle")
                        .h_full()
                        .cursor_grab()
                        .on_drag(drag, |d, _, _, cx| cx.new(|_| d.clone()))
                        .child(icon("grip-vertical", 16., c.sub)),
                )
        } else if self.preferences.extensions.order {
            line = line.pl(px(52.))
        }
        let enabled = r.yes("enabled");
        line = line.child(
            row()
                .flex_1()
                .min_w_0()
                .gap(px(8.))
                .child(label(text.clone(), ty::FIELD, c.text))
                .when(position.is_some() && !r.s("name").is_empty(), |s| {
                    s.child(label(tr("extensionCommunity"), ty::META, c.sub))
                }),
        );
        let mut sample =
            row()
                .flex_1()
                .min_w_0()
                .ml(px(if position.is_some() { -72. } else { -14. }));
        if let Some(item) = samples.get(key) {
            sample = sample.child(item.content(false, ty::CAPTION, c))
        }
        if key == "finished_at" && position.is_none() {
            sample = sample.child(spacer()).child(
                self.preference_button("completedFormat", cx)
                    .h(px(28.))
                    .px(px(9.))
                    .gap(px(6.))
                    .rounded(px(7.))
                    .flex_none(),
            )
        }
        if let Some((zone, index)) = position {
            let below = zone == "below_title";
            let count = self
                .extension_rows()
                .0
                .iter()
                .filter(|r| movable(r) && row_zone(r) == zone)
                .count();
            let mut buttons = row();
            for up in [true, false] {
                let dst = match (up, index) {
                    (true, 0) if below => None,
                    (true, 0) => Some(("below_title", usize::MAX)),
                    (true, i) => Some((zone, i - 1)),
                    (false, i) if i + 1 < count => Some((zone, i + 1)),
                    (false, _) if below => Some(("footer", 0)),
                    _ => None,
                };
                let name = if up { "chevron-up" } else { "chevron-down" };
                let id = key.to_string();
                buttons = buttons.child(
                    tool(name, name, c, cx, move |a, w, cx| {
                        if let Some((zone, index)) = dst {
                            a.reorder_extension(&id, zone, index, w, cx)
                        }
                    })
                    .tool_label(
                        tr(if up { "moveUp" } else { "moveDown" }).replace("{value}", &text),
                    )
                    .tab_stop(dst.is_some())
                    .opacity(0.)
                    .group_hover("extension", move |s| {
                        s.opacity(if dst.is_some() { 1. } else { 0.35 })
                    })
                    .focus(|s| s.opacity(1.)),
                )
            }
            sample = sample.child(spacer()).child(buttons)
        }
        let id = key.to_string();
        line.child(sample).child(
            action("extension-toggle", cx, move |a, w, cx| {
                a.toggle_extension(&id, w, cx)
            })
            .when(r.yes("locked") || self.busy, |v| {
                v.tab_stop(false).opacity(0.55)
            })
            .switch_label(text.clone(), enabled)
            .child(toggle(enabled, c)),
        )
    }
}

const KINDS: [&str; 3] = ["github", "zip", "directory"];
fn kind_label(kind: usize) -> String {
    match kind {
        0 => "GitHub".into(),
        1 => tr("extensionZip"),
        _ => tr("extensionDirectory"),
    }
}
fn install_error(error: &str) -> String {
    tr(
        match error.split_once(" · ").map_or(error, |(_, msg)| msg.trim()) {
            "Expected owner/repository" => "extensionRepo",
            "Extension already installed" => "extensionDuplicate",
            "Missing extension.json"
            | "Invalid extension.json"
            | "Invalid card extension"
            | "Invalid extension ID" => "extensionBadManifest",
            "Preview expired" | "Extension changed since preview" => "extensionRecheck",
            _ => return error.to_owned(),
        },
    )
}
impl Cala {
    fn open_install_extension(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.busy {
            return;
        }
        let entry = cx.new(|cx| InputState::new(w, cx).placeholder(tr("extensionRepo")));
        cx.subscribe_in(&entry, w, |a, h, event: &InputEvent, w, cx| {
            if a.preferences.extensions.repo.as_ref() != Some(h)
                || a.panel != Some(Panel::ExtensionInstall)
            {
                return;
            }
            match event {
                InputEvent::Change => a.reset_candidate(),
                InputEvent::PressEnter { .. } if a.preferences.extensions.candidate.is_null() => {
                    a.install_extension(w, cx)
                }
                _ => {}
            }
            cx.notify()
        })
        .detach();
        self.reset_candidate();
        let edit = &mut self.preferences.extensions;
        edit.kind = 0;
        edit.path.clear();
        edit.repo = Some(entry.clone());
        self.show(Panel::ExtensionInstall, w, cx);
        entry.update(cx, |s, cx| s.focus(w, cx))
    }
    fn reset_candidate(&mut self) {
        self.queries.remove("inspect-extension");
        let edit = &mut self.preferences.extensions;
        edit.candidate = Value::Null;
        edit.inspecting = false;
        edit.error.clear()
    }
    fn switch_source(&mut self, kind: usize, w: &mut Window, cx: &mut Cx) {
        if self.busy {
            return;
        }
        self.reset_candidate();
        let edit = &mut self.preferences.extensions;
        edit.kind = kind;
        edit.path.clear();
        if kind == 0 {
            if let Some(repo) = &edit.repo {
                repo.update(cx, |s, cx| s.focus(w, cx))
            }
        } else {
            self.focus.focus(w, cx)
        }
    }
    fn preview_path(&mut self, path: &std::path::Path, w: &mut Window, cx: &mut Cx) {
        if self.panel != Some(Panel::ExtensionInstall) || self.busy {
            return;
        }
        self.switch_source(if path.is_dir() { 2 } else { 1 }, w, cx);
        self.preferences.extensions.path = path.to_string_lossy().into_owned();
        self.install_extension(w, cx)
    }
    fn install_extension(&mut self, w: &mut Window, cx: &mut Cx) {
        let edit = &self.preferences.extensions;
        if self.busy || edit.inspecting {
            return;
        }
        let kind = edit.kind;
        let ticket = edit.candidate.s("ticket").to_owned();
        let value = if kind == 0 {
            edit.repo
                .as_ref()
                .unwrap()
                .read(cx)
                .value()
                .trim()
                .to_owned()
        } else {
            edit.path.clone()
        };
        if value.is_empty() {
            return;
        }
        self.reset_candidate();
        let install = !ticket.is_empty();
        if install {
            self.busy = true
        } else {
            self.preferences.extensions.inspecting = true
        }
        let check = self.queries.begin("inspect-extension");
        self.job(
            w,
            cx,
            move |core| {
                if install {
                    core.request("POST", "card-extensions/install", json!({"ticket":ticket}))
                } else {
                    core.request(
                        "POST",
                        "card-extensions/inspect",
                        json!({"kind":KINDS[kind],"value":value}),
                    )
                }
            },
            move |a, reply, w, cx| {
                if install {
                    a.busy = false
                }
                if !a.queries.finish(check) || a.panel != Some(Panel::ExtensionInstall) {
                    return;
                }
                let edit = &mut a.preferences.extensions;
                edit.inspecting = false;
                match reply {
                    Ok(added) if install => {
                        let search = edit
                            .query
                            .as_ref()
                            .map(|q| q.read(cx).value().to_string())
                            .unwrap_or_default();
                        if !edit.order
                            && sorted(std::slice::from_ref(&added), edit.filters, &search)[1]
                                .is_empty()
                        {
                            edit.filters = [0; 2];
                            if let Some(query) = &edit.query {
                                query.update(cx, |s, cx| s.set_value("", w, cx))
                            }
                        }
                        edit.reveal = Some(added.s("id").into());
                        a.dismiss(w, cx);
                        a.load_project_extensions(w, cx);
                        a.poll_board(true, w, cx)
                    }
                    Ok(info) => edit.candidate = info,
                    Err(e) => edit.error = install_error(&e.to_string()),
                }
                cx.notify()
            },
        );
        cx.notify()
    }
    pub(crate) fn install_extension_view(&self, w: &Window, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let edit = &self.preferences.extensions;
        let kind = edit.kind;
        let mut dialog = dialog("install-extension", 408., c)
            .rounded(px(16.))
            .border_color(c.seam)
            .p(px(20.))
            .gap(px(16.))
            .on_drag_move(file_drag)
            .drag_over::<ExternalPaths>(move |s, _, _, _| s.border_color(c.info))
            .on_drop(cx.listener(|a, paths: &ExternalPaths, w, cx| {
                if let Some(p) = paths.0.first() {
                    a.preview_path(p, w, cx)
                }
            }))
            .child(
                row()
                    .h(px(28.))
                    .child(label(tr("extensionInstall"), ty::PAGE, c.text))
                    .child(spacer())
                    .child(tool("close-install", "x", c, cx, Self::back).tool_label(tr("close"))),
            );
        let mut tabs = row()
            .h(px(38.))
            .rounded(px(9.))
            .bg(c.selected)
            .p(px(4.))
            .gap(px(4.));
        for i in 0..3 {
            let selected = kind == i;
            tabs = tabs.child(
                action(("kind", i), cx, move |a, w, cx| a.switch_source(i, w, cx))
                    .role(gpui::Role::Tab)
                    .aria_selected(selected)
                    .aria_label(kind_label(i))
                    .h_full()
                    .flex_1()
                    .justify_center()
                    .rounded(px(7.))
                    .when(selected, |v| {
                        v.bg(c.card).shadow_sm().font_weight(FontWeight::MEDIUM)
                    })
                    .child(label(kind_label(i), ty::CAPTION, c.text)),
            );
        }
        dialog = dialog.child(tabs);
        let mut empty = edit.path.is_empty();
        if kind == 0 {
            if let Some(repo) = &edit.repo {
                empty = repo.read(cx).value().trim().is_empty();
                dialog = dialog.child(
                    row()
                        .h(px(40.))
                        .px(px(12.))
                        .bg(c.card)
                        .rounded(px(9.))
                        .border_1()
                        .border_color(c.seam)
                        .when(repo.focus_handle(cx).is_focused(w), |v| {
                            v.shadow(vec![
                                BoxShadow {
                                    color: c.focus(),
                                    spread_radius: px(3.),
                                    inset: false,
                                    blur_radius: px(0.),
                                    offset: Point::default(),
                                },
                                BoxShadow {
                                    color: c.surface,
                                    spread_radius: px(1.),
                                    inset: false,
                                    blur_radius: px(0.),
                                    offset: Point::default(),
                                },
                            ])
                        })
                        .child(
                            Input::new(repo)
                                .p_0()
                                .flex_1()
                                .bordered(false)
                                .appearance(false)
                                .focus_bordered(false)
                                .text_size(ty::BODY.size())
                                .readonly(self.busy),
                        ),
                )
            }
        } else {
            let path = std::path::Path::new(&edit.path)
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| kind_label(kind));
            dialog = dialog.child(
                action("choose", cx, move |a, w, cx| {
                    if a.busy {
                        return;
                    }
                    let choice = if kind == 2 {
                        PathChoice::ExtensionFolder
                    } else {
                        PathChoice::ExtensionZip
                    };
                    a.choose_paths(choice, w, cx, |a, paths, w, cx| {
                        if let Some(path) = paths.first() {
                            a.preview_path(path, w, cx)
                        }
                    })
                })
                .h(px(40.))
                .px(px(12.))
                .gap(px(8.))
                .rounded(px(8.))
                .border_1()
                .border_color(c.seam)
                .bg(c.card)
                .child(icon(
                    if kind == 1 {
                        "file-archive"
                    } else {
                        "folder-open"
                    },
                    17.,
                    c.sub,
                ))
                .child(label(path, ty::BODY, c.text)),
            )
        }
        let info = &edit.candidate;
        if !info.is_null() {
            let rows = std::slice::from_ref(info);
            let fields = if info.s("input") == "source" {
                "origins"
            } else {
                "fields"
            };
            let labels = info[fields]
                .items()
                .iter()
                .filter_map(Value::as_str)
                .map(|name| match name {
                    "git" => "Git".into(),
                    "timing" => tr("cardElapsed"),
                    "usage" => tr("tokenUsage"),
                    "status" => tr("extensionStatus"),
                    "topic_id" => "Topic ID".into(),
                    _ => name.to_string(),
                })
                .collect::<Vec<_>>()
                .join(", ");
            dialog = dialog
                .child(
                    row()
                        .mt(px(8.))
                        .gap(px(10.))
                        .child(icon("puzzle", 22., c.text))
                        .child(
                            col()
                                .flex_1()
                                .gap(px(4.))
                                .child(label(info.s("name").to_string(), ty::TITLE, c.text))
                                .child(label(
                                    first(info.s("author"), info.s("id")).to_string(),
                                    ty::BODY,
                                    c.sub,
                                )),
                        )
                        .child(label(info.s("version").to_string(), ty::CONTROL, c.sub)),
                )
                .child(self.extension_preview(rows, &self.samples(rows), true, cx))
                .child(
                    col()
                        .gap(px(10.))
                        .child(
                            row()
                                .child(label(tr("extensionFields"), ty::BODY, c.sub).w(px(72.)))
                                .child(
                                    label(first(&labels, "—").to_owned(), ty::BODY, c.text)
                                        .flex_1()
                                        .whitespace_normal(),
                                ),
                        )
                        .child(
                            row()
                                .child(label(tr("extensionRuns"), ty::BODY, c.sub).w(px(72.)))
                                .child(icon("monitor", 15., c.sub))
                                .child(label(tr("thisMac"), ty::BODY, c.text).ml(px(6.))),
                        ),
                )
        }
        if !edit.error.is_empty() {
            dialog = dialog.child(label(edit.error.clone(), ty::BODY, c.red).whitespace_normal())
        }
        let confirm = if self.busy {
            "installing"
        } else if !edit.candidate.is_null() {
            "install"
        } else if edit.inspecting {
            "loading"
        } else {
            "preview"
        };
        dialog.child(
            row()
                .border_t_1()
                .border_color(c.seam)
                .mt(px(4.))
                .pt(px(16.))
                .gap(px(8.))
                .child(spacer())
                .child(
                    button("cancel", tr("cancelEdit"), false, c, cx, Self::back)
                        .typography(ty::FIELD)
                        .font_weight(FontWeight::NORMAL)
                        .w(px(72.))
                        .h(px(34.)),
                )
                .child(
                    button(
                        "continue",
                        tr(confirm),
                        true,
                        c,
                        cx,
                        Self::install_extension,
                    )
                    .font_weight(FontWeight::NORMAL)
                    .min_w(px(72.))
                    .border_color(transparent_black())
                    .h(px(34.))
                    .when(empty || edit.inspecting || self.busy, |v| {
                        v.tab_stop(false).opacity(0.5)
                    }),
                ),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn settings_keep_zone_and_ignore_display_filters() {
        let rows = json!([{"id":"sources","enabled":true},{"id":"cache","name":"Team Cache","input":"source","enabled":false},
            {"id":"git","enabled":true},{"id":"timing","enabled":true},{"id":"device","enabled":true}]);
        assert!(move_to(rows.items(), "cache", "footer", 0).is_none());
        assert_eq!(sorted(rows.items(), [2, 2], "team cache")[1].len(), 1);
        let next = move_to(rows.items(), "git", "footer", 1).unwrap();
        assert_eq!(next[3].s("id"), "git");
        assert_eq!(compact_entries(&next)[3]["zone"], "footer");
        let back = move_to(&next, "git", "below_title", 1).unwrap();
        assert!(compact_entries(&back)[1].get("zone").is_none());
        assert_eq!(back[1].s("id"), "git");
    }
}
