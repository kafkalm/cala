//! One directory picker shared by project channels and radar sources.
use super::*;

#[derive(Default)]
pub(super) struct Groups {
    pub(super) account: String,
    path: String,
    input: Option<Entity<InputState>>,
    scroll: UniformListScrollHandle,
    rows: Vec<Value>,
    visible: Vec<usize>,
    duplicates: HashSet<String>,
    pinned: HashSet<String>,
    pub(super) excluded: HashSet<String>,
    pub(super) selected: Vec<String>,
    cursor: String,
    loading: bool,
    searching: bool,
    error: String,
    pub(super) save_error: String,
    active: Option<usize>,
    pub(super) radar: bool,
}
pub(in crate::settings) fn checkmark(on: bool, mixed: bool, c: Colors) -> Div {
    row()
        .size(px(16.))
        .flex_none()
        .justify_center()
        .rounded(px(5.))
        .border_1()
        .border_color(if on || mixed { c.accent } else { c.seam })
        .when(on || mixed, |v| {
            v.bg(c.accent)
                .child(icon(if mixed { "minus" } else { "check" }, 12., c.ink))
        })
}
pub(in crate::settings) fn group_avatar(group: &Value, c: Colors) -> connections::Avatar {
    connections::Avatar(group.s("avatar").into(), "users", c, 26.)
}
fn toggle(selected: &mut Vec<String>, choices: Vec<String>) {
    let missing: Vec<_> = choices
        .iter()
        .filter(|id| !selected.contains(id))
        .cloned()
        .collect();
    if missing.is_empty() {
        selected.retain(|id| !choices.contains(id))
    } else {
        selected.extend(missing)
    }
}
impl Groups {
    pub(super) fn reconcile(&mut self, cx: &App) {
        self.pinned.retain(|id| !self.excluded.contains(id));
        if let Some(input) = &self.input {
            self.filter(&input.read(cx).value())
        }
    }
    fn filter(&mut self, query: &str) {
        let query = query.trim().to_lowercase();
        self.visible = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, g)| {
                !self.excluded.contains(g.s("target"))
                    && (query.is_empty()
                        || g.s("name").to_lowercase().contains(&query)
                        || g.s("target").to_lowercase().contains(&query))
            })
            .map(|(i, _)| i)
            .collect();
        self.visible
            .sort_by_key(|&i| !self.pinned.contains(self.rows[i].s("target")));
        self.active = None;
    }
    fn append(&mut self, page: &Value, query: &str) {
        let mut indexes: HashMap<_, _> = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, g)| (g.s("target").to_string(), i))
            .collect();
        for group in page["groups"].items() {
            let id = group.s("target");
            if let Some(&i) = indexes.get(id) {
                self.rows[i] = group.clone()
            } else {
                indexes.insert(id.to_owned(), self.rows.len());
                self.rows.push(group.clone())
            }
        }
        self.cursor = page.s("cursor").to_owned();
        self.duplicates.clear();
        let mut names = HashSet::new();
        for g in &self.rows {
            if !names.insert(g.s("name")) {
                self.duplicates.insert(g.s("name").to_string());
            }
        }
        if self.cursor.is_empty() {
            self.selected
                .retain(|id| indexes.contains_key(id) && !self.excluded.contains(id))
        }
        self.filter(query)
    }
    fn pinned_visible(&self) -> Vec<String> {
        self.visible
            .iter()
            .map(|&i| self.rows[i].s("target"))
            .take_while(|id| self.pinned.contains(*id))
            .map(str::to_string)
            .collect()
    }
    fn choose(&mut self, index: usize) {
        if let Some(&i) = self.visible.get(index) {
            toggle(
                &mut self.selected,
                vec![self.rows[i].s("target").to_string()],
            )
        }
    }
}
impl Cala {
    pub(in crate::settings) fn close_radar_groups(&mut self) {
        if self.preferences.project.groups.radar {
            self.preferences.project.groups = Groups::default();
        }
    }
    pub(in crate::settings) fn open_radar_groups(
        &mut self,
        account: &str,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let radar = self.data("radar");
        let excluded: HashSet<_> = radar["sources"]
            .items()
            .iter()
            .filter(|s| s.s("kind") == "feishu" && s.s("account") == account)
            .map(|s| s.s("target").to_owned())
            .collect();
        let pinned = radar["project_groups"]
            .items()
            .iter()
            .filter(|g| g.s("account") == account && !excluded.contains(g.s("target")))
            .map(|g| g.s("target").to_owned())
            .collect();
        self.open_groups(account, Some(pinned), excluded, w, cx)
    }
    pub(super) fn open_groups(
        &mut self,
        account: &str,
        pinned: Option<HashSet<String>>,
        excluded: HashSet<String>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let radar = pinned.is_some();
        let host = owner(&self.preferences.radar.project);
        let (host, id) = if radar {
            (host.as_str(), account)
        } else {
            account.split_once('/').unwrap_or(("", account))
        };
        let path = routed(
            host,
            &format!("connectors/feishu/groups?account={}", enc(id)),
        );
        let input = ui::form::entry("", &tr("searchGroups"), false, w, cx);
        ui::form::bind(
            &input,
            w,
            cx,
            |a, input, w, cx| {
                let g = &mut a.preferences.project.groups;
                g.filter(&input.read(cx).value());
                g.scroll.scroll_to_item(0, ScrollStrategy::Top);
                // Filter loaded groups immediately. Only page the directory after typing pauses.
                g.searching = true;
                let key = input.entity_id();
                let ticket = a.queries.begin("feishu-search");
                cx.spawn_in(w, async move |entity, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(180))
                        .await;
                    let _ = entity.update_in(cx, move |a, w, cx| {
                        let g = &mut a.preferences.project.groups;
                        if !a.queries.finish(ticket)
                            || !g
                                .input
                                .as_ref()
                                .is_some_and(|input| input.entity_id() == key)
                        {
                            return;
                        }
                        g.searching = false;
                        if !g.cursor.is_empty()
                            && g.error.is_empty()
                            && (g.visible.len() < 9
                                || g.pinned_visible().len() < g.pinned.len()
                                    && g.input.as_ref().unwrap().read(cx).value().trim().is_empty())
                        {
                            a.load_groups(false, w, cx)
                        }
                        cx.notify()
                    });
                })
                .detach()
            },
            |a, _, _, cx| {
                let g = &mut a.preferences.project.groups;
                if let Some(i) = g.active.or_else(|| (g.visible.len() == 1).then_some(0)) {
                    g.choose(i);
                    cx.notify()
                }
            },
        );
        if !radar {
            input.update(cx, |s, cx| s.focus(w, cx))
        }
        self.preferences.project.groups = Groups {
            account: account.into(),
            path,
            input: Some(input),
            radar,
            pinned: pinned.unwrap_or_default(),
            excluded,
            ..Default::default()
        };
        self.load_groups(true, w, cx)
    }
    fn load_groups(&mut self, reset: bool, w: &mut Window, cx: &mut Cx) {
        let g = &mut self.preferences.project.groups;
        if g.loading || g.input.is_none() {
            return;
        }
        if reset {
            g.cursor.clear();
            g.scroll.scroll_to_item(0, ScrollStrategy::Top);
            g.active = None;
        }
        g.loading = true;
        g.error.clear();
        let mut path = g.path.clone();
        let first = g.cursor.is_empty();
        if !first {
            path += &format!("&cursor={}", enc(&g.cursor))
        }
        let key = g.input.as_ref().unwrap().entity_id();
        self.latest_job(
            "feishu-groups",
            w,
            cx,
            move |core| core.get(&path),
            move |a, res, w, cx| {
                let g = &mut a.preferences.project.groups;
                let Some(input) = g.input.as_ref().filter(|v| v.entity_id() == key) else {
                    return;
                };
                g.loading = false;
                match res {
                    Err(e) => g.error = e.to_string(),
                    Ok(page) => {
                        let query = input.read(cx).value();
                        if first {
                            g.rows.clear()
                        }
                        g.append(&page, &query);
                        if !g.searching
                            && !g.cursor.is_empty()
                            && (g.visible.len() < 9
                                || query.trim().is_empty()
                                    && g.pinned_visible().len() < g.pinned.len())
                        {
                            a.load_groups(false, w, cx)
                        }
                    }
                }
                cx.notify()
            },
        );
        cx.notify()
    }
    pub(in crate::settings) fn feishu_selection_count(&self) -> usize {
        self.preferences.project.groups.selected.len()
    }

    fn group_option(&self, i: usize, cx: &Cx) -> Stateful<Div> {
        let g = &self.preferences.project.groups;
        let item = &g.rows[g.visible[i]];
        let id = item.s("target");
        let c = self.colors;
        let checked = g.selected.iter().any(|s| s == id);
        let name = first(item.s("name"), id).to_string();
        action(("group-option", i), cx, move |a, _, cx| {
            if a.busy {
                return;
            }
            let g = &mut a.preferences.project.groups;
            g.active = None;
            g.choose(i);
            cx.notify()
        })
        .h(px(44.))
        .w_full()
        .gap(px(10.))
        .px(px(10.))
        .aria_selected(checked)
        .when(i > 0, |v| v.border_t_1().border_color(c.seam))
        .when(g.active == Some(i), |v| v.bg(c.selected))
        .hover(move |s| s.bg(c.weak))
        .child(group_avatar(item, c))
        .child(label(name.clone(), ty::BODY, c.text).flex_1())
        .when(g.duplicates.contains(item.s("name")), |v| {
            v.child(label(
                format!("…{}", &id[id.len().saturating_sub(6)..]),
                ty::META,
                c.sub,
            ))
        })
        .when(g.pinned.contains(id), |v| {
            v.child(label(tr("project"), ty::META, c.accent))
        })
        .child(checkmark(checked, false, c))
        .tool_label(name)
    }
    pub(in crate::settings) fn feishu_group_picker(&self, cx: &Cx) -> Div {
        let g = &self.preferences.project.groups;
        let Some(input) = &g.input else { return col() };
        let c = self.colors;
        let empty = input.read(cx).value().trim().is_empty();
        let count = g.visible.len();
        let mut picker = col().gap(px(8.)).flex_none().child(
            row()
                .gap(px(6.))
                .child(
                    search_box(input, "searchGroups", c)
                        .flex_1()
                        .capture_key_down(cx.listener(|a, e: &KeyDownEvent, w, cx| {
                            let g = &mut a.preferences.project.groups;
                            if a.busy || g.input.as_ref().is_some_and(|v| v.read(cx).is_composing())
                            {
                                return;
                            }
                            match e.keystroke.key.as_str() {
                                "up" | "down" if !g.visible.is_empty() => {
                                    let i = if e.keystroke.key == "down" {
                                        g.active.map_or(0, |i| i + 1).min(g.visible.len() - 1)
                                    } else {
                                        g.active.unwrap_or(0).saturating_sub(1)
                                    };
                                    g.active = Some(i);
                                    g.scroll.scroll_to_item(i, ScrollStrategy::Nearest)
                                }
                                "escape" if !g.radar => {
                                    *g = Groups::default();
                                    a.focus.focus(w, cx);
                                }
                                _ => return,
                            }
                            w.prevent_default();
                            cx.stop_propagation();
                            cx.notify()
                        })),
                )
                .child(
                    tool("refresh-groups", "refresh-cw", c, cx, |a, w, cx| {
                        a.load_groups(true, w, cx)
                    })
                    .tool_label(tr("refresh")),
                ),
        );
        if count > 0 {
            let mut list = box_view(c).rounded(px(9.));
            let pinned = g.pinned_visible();
            if empty && pinned.len() > 1 {
                let n = pinned.iter().filter(|id| g.selected.contains(id)).count();
                let total = pinned.len();
                let disabled = total < g.pinned.len() && !g.cursor.is_empty();
                list = list.child(
                    action("all-project-groups", cx, move |a, _, cx| {
                        if !disabled && !a.busy {
                            toggle(&mut a.preferences.project.groups.selected, pinned.clone());
                            cx.notify()
                        }
                    })
                    .gap(px(8.))
                    .h(px(36.))
                    .px(px(10.))
                    .bg(c.weak)
                    .when(disabled, |v| v.opacity(0.5))
                    .child(label(tr("allProjectGroups"), ty::CONTROL_ACTION, c.text))
                    .child(spacer())
                    .child(label(
                        if n > 0 && n < total {
                            format!("{n}/{total}")
                        } else {
                            total.to_string()
                        },
                        ty::META,
                        c.sub,
                    ))
                    .child(checkmark(n == total, n > 0 && n < total, c)),
                );
            }
            picker = picker.child(
                list.child(
                    uniform_list(
                        "feishu-directory",
                        count,
                        cx.processor(|a, range: std::ops::Range<usize>, w, cx| {
                            let g = &a.preferences.project.groups;
                            if range.end + 5 >= g.visible.len()
                                && !g.cursor.is_empty()
                                && !g.loading
                                && !g.searching
                                && g.error.is_empty()
                                && !a.busy
                            {
                                cx.defer_in(w, |a, w, cx| {
                                    if !a.preferences.project.groups.cursor.is_empty() {
                                        a.load_groups(false, w, cx)
                                    }
                                })
                            }
                            range
                                .filter(|i| *i < g.visible.len())
                                .map(|i| a.group_option(i, cx))
                                .collect::<Vec<_>>()
                        }),
                    )
                    .track_scroll(&g.scroll)
                    .h(px((count.min(4) * 44) as f32))
                    .w_full()
                    .flex_none(),
                ),
            );
        }
        if !g.save_error.is_empty() {
            picker = picker.child(
                div()
                    .text_size(ty::CONTROL.size())
                    .text_color(c.red)
                    .child(g.save_error.clone()),
            );
        }
        if !g.error.is_empty() {
            let error = g.error.clone();
            picker = picker.child(
                row()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .text_size(ty::CONTROL.size())
                            .text_color(c.red)
                            .child(tr("groupLoadError"))
                            .id("group-error")
                            .role(gpui::Role::Alert)
                            .tooltip(move |w, cx| {
                                gpui_component::tooltip::Tooltip::new(error.clone()).build(w, cx)
                            }),
                    )
                    .child(button("retry", tr("retry"), false, c, cx, |a, w, cx| {
                        a.load_groups(false, w, cx)
                    })),
            );
        } else if g.loading || count == 0 && g.cursor.is_empty() {
            picker = picker.child(
                label(
                    tr(if g.loading {
                        "loading"
                    } else if empty {
                        "noGroupsFound"
                    } else {
                        "noMatchingResults"
                    }),
                    ty::CONTROL,
                    c.sub,
                )
                .p(px(8.)),
            );
        }
        picker
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn feishu_directory_keeps_selections_across_pages_and_search() {
        let mut g = Groups {
            excluded: HashSet::from(["oc_bound".into()]),
            pinned: HashSet::from(["oc_late".into()]),
            ..Default::default()
        };
        g.append(&json!({"groups":[{"target":"oc_a","name":"Team"},{"target":"oc_bound","name":"Team"}],"cursor":"next"}),"team");
        assert_eq!(g.visible, vec![0]);
        assert!(g.duplicates.contains("Team"));
        g.choose(0);
        g.append(
            &json!({"groups":[{"target":"oc_a","name":"New"},{"target":"oc_late","name":"Team"}]}),
            " OC_LATE ",
        );
        assert_eq!(g.rows.len(), 3);
        g.choose(0);
        g.filter("");
        assert_eq!(g.visible, vec![2, 0]);
        assert_eq!(g.selected, vec!["oc_a", "oc_late"]);
        g.rows.clear();
        g.append(
            &json!({"groups":[{"target":"oc_late","name":"Team"}]}),
            "new",
        );
        assert!(g.visible.is_empty());
        assert_eq!(g.selected, vec!["oc_late"]);
    }
    #[test]
    fn feishu_toggle_all_only_changes_project_groups() {
        let mut selected = vec!["other".to_string(), "one".to_string()];
        let pinned = vec!["one".to_string(), "two".to_string()];
        toggle(&mut selected, pinned.clone());
        assert_eq!(selected, vec!["other", "one", "two"]);
        toggle(&mut selected, pinned);
        assert_eq!(selected, vec!["other"]);
    }
}
