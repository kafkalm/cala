//! A multi-package agent can be installed only in part. Resolve installed
//! versions and install/update targets independently of the overall status.
use super::*;

pub(in crate::settings) fn grouped(agent: &Value) -> bool {
    agent["components"]
        .as_object()
        .is_some_and(|parts| parts.len() > 1)
}

struct Part<'a> {
    id: &'a str,
    name: &'a str,
    state: &'a Value,
    version: &'a Value,
    failed: bool,
}

impl Part<'_> {
    fn installed(&self) -> bool {
        self.state.yes("installed")
    }
    fn update(&self) -> bool {
        self.installed() && self.version.yes("available")
    }

    fn caption(&self) -> String {
        if !self.installed() {
            return tr("notInstalled");
        }
        let current = first(self.version.s("current"), self.state.s("version"));
        let mut text = if current.is_empty() {
            tr("versionUnavailable")
        } else {
            current.to_owned()
        };
        if self.update() {
            text.push_str(&format!(" → {}", self.version.s("latest")))
        }
        text
    }
}

struct Group<'a> {
    name: &'a str,
    agent: &'a Value,
    parts: Vec<Part<'a>>,
    missing: usize,
    updates: usize,
}

impl<'a> Group<'a> {
    fn new(agent: &'a Value, versions: &'a Value) -> Self {
        let id = agent.s("id");
        let name = first(agent.s("name"), agent_name(id));
        let mut parts: Vec<_> = agent["components"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(key, state)| {
                let label = first(state.s("name"), if key == id { name } else { key });
                let version = versions["components"].items().iter().find(|v| {
                    // Older hosts sent only the display name.
                    if v.s("id").is_empty() {
                        v.s("name") == label || v.s("name") == key
                    } else {
                        v.s("id") == key
                    }
                });
                let failed = state.yes("installed")
                    && !versions.is_null()
                    && version.is_none_or(|v| v.yes("error") || !v.s("error").is_empty());
                Part {
                    id: key,
                    name: label,
                    state,
                    version: version.unwrap_or(&Value::Null),
                    failed,
                }
            })
            .collect();
        parts.sort_by_key(|p| p.id != id);
        let missing = parts.iter().filter(|p| !p.installed()).count();
        let updates = parts.iter().filter(|p| p.update()).count();
        Self {
            name,
            agent,
            parts,
            missing,
            updates,
        }
    }
    fn requirement(&self) -> &str {
        self.parts
            .iter()
            .map(|p| p.state.s("requirement"))
            .find(|s| !s.is_empty())
            .unwrap_or("")
    }
    // Finish a partial installation before offering any optional update.
    // Core expects no component for bulk operations.
    fn target(&self) -> Option<&Part<'a>> {
        if self.missing == 1 {
            self.parts.iter().find(|p| !p.installed())
        } else if self.missing == 0 && self.updates == 1 {
            self.parts.iter().find(|p| p.update())
        } else {
            None
        }
    }
    fn command(&self, part: Option<&Part<'a>>) -> &'a str {
        let (target, update) = match part {
            Some(p) => (p.state, p.installed()),
            None => (self.agent, self.missing == 0),
        };
        target.s(if update {
            "update_command"
        } else {
            "install_command"
        })
    }
    fn summary(&self) -> String {
        let mut items = Vec::new();
        if !self.requirement().is_empty() {
            items.push(tr("requires") + self.requirement())
        } else if self.parts.iter().any(|p| p.failed) {
            items.push(tr("versionCheckFailed"))
        } else if self
            .parts
            .iter()
            .any(|p| p.installed() && p.version.is_null())
        {
            items.push(tr("checking"))
        }
        let manual = self.command(self.target()).is_empty();
        if self.missing > 0 && manual {
            items.push(tr("toInstall").replace("{value}", &self.missing.to_string()))
        }
        if self.updates > 0 && (self.missing > 0 || manual) {
            items.push(if self.updates == 1 {
                self.parts
                    .iter()
                    .find(|p| p.update())
                    .unwrap()
                    .name
                    .to_owned()
                    + &tr("updateAvailable")
            } else {
                tr("toUpdate").replace("{value}", &self.updates.to_string())
            })
        }
        items.join(" · ")
    }
}

impl Cala {
    /// Setup and the two Agent lists use the same operation and version data.
    pub(in crate::settings) fn component_group(&self, agent: &Value, setup: bool, cx: &Cx) -> Div {
        let id = agent.s("id");
        let group = Group::new(agent, self.version_data(id));
        let c = self.setup_or_workspace_colors();
        let compact = !setup && agent.yes("installed");
        let key = format!("software-group:{id}");
        let expanded = self.expanded.contains(&key);
        let job = &agent["operation"];
        let running =
            self.preferences.software.running.contains(id) || job.s("status") == "running";
        let version = if agent.yes("installed") && !agent.s("version").is_empty() {
            agent.s("version").to_owned()
        } else {
            tr("versionsInstallation")
        };
        let summary = if running || compact {
            String::new()
        } else {
            group.summary()
        };
        let mut trigger = action("component-toggle", cx, move |a, _, _| {
            if !a.expanded.remove(&key) {
                a.expanded.insert(key.clone());
            }
        })
        .when(compact, |v| {
            v.rounded(px(6.)).when(expanded, |v| v.bg(c.selected))
        })
        .aria_label(format!("{} · {}", group.name, tr("versionsInstallation")))
        .aria_expanded(expanded)
        .min_w_0()
        .when(!compact, |v| v.flex_1())
        .gap(px(if setup { 12. } else { 4. }))
        .min_h(px(if setup {
            58.
        } else if compact {
            21.
        } else {
            36.
        }))
        .when(setup, |v| {
            v.child(
                row()
                    .size(px(32.))
                    .flex_none()
                    .justify_center()
                    .child(agent_mark(id, 20., c)),
            )
            .child(label(group.name.to_owned(), ty::FIELD_ACTION, c.text))
        })
        .when(!setup, |v| v.child(label(version, ty::VERSION, c.sub)))
        .child(icon(
            if expanded {
                "chevron-down"
            } else {
                "chevron-right"
            },
            15.,
            if setup { c.text } else { c.sub },
        ));
        if !summary.is_empty() {
            trigger = trigger
                .child(spacer())
                .child(label(summary.clone(), ty::NOTE, c.sub))
        }
        let status = |busy: bool| {
            let mut view = row().gap(px(5.)).justify_center();
            if busy {
                let stage = if job.s("stage") == "installing" {
                    "installing"
                } else {
                    "updating"
                };
                view = view
                    .child(label(tr(stage), ty::CONTROL, c.accent))
                    .child(icon("loader-circle", 14., c.accent));
            } else if !compact {
                view = view
                    .px(px(8.))
                    .py(px(3.))
                    .rounded_full()
                    .bg(c.done.opacity(0.12))
                    .child(icon("check", 13., c.done))
                    .child(label(tr("upToDate"), ty::NOTE, c.done));
            }
            view
        };
        let controls = |part: Option<&Part>, header: bool| {
            let name = id.to_string();
            let area = row()
                .gap(px(4.))
                .justify_end()
                .flex_none()
                .when(setup, |v| v.min_w(px(132.)));
            let key = if header {
                name.clone()
            } else {
                format!("{}-{}", id, part.unwrap().id)
            };
            if running
                && (header
                    || job.s("component").is_empty()
                    || part.is_some_and(|p| p.id == job.s("component")))
            {
                return if header && expanded {
                    row()
                } else {
                    area.child(status(true))
                };
            }
            let update = part.map_or(group.missing == 0, Part::installed);
            if header {
                if group.missing + group.updates == 0 {
                    return if summary.is_empty() && !expanded && !compact {
                        area.child(status(false))
                    } else {
                        row()
                    };
                }
            } else if let Some(p) = part {
                if p.failed {
                    let recheck_installation = !agent.s("error").is_empty();
                    return area.child(
                        button("check", tr("retryCheck"), false, c, cx, move |a, w, cx| {
                            if !running {
                                if recheck_installation {
                                    a.load_installed(true, w, cx)
                                } else {
                                    a.check_version(&name, true, w, cx)
                                }
                            }
                        })
                        .when(compact, |v| v.p_0().border_0().h(px(22.))),
                    );
                }
                let requires = p.state.s("requirement");
                if !requires.is_empty() && !p.update() {
                    return area.child(label(requires.to_owned(), ty::META, c.sub));
                }
                if update && !p.update() {
                    if p.version.is_null() {
                        return area.child(label(tr("checking"), ty::META, c.sub));
                    }
                    return area.child(status(false));
                }
            }
            let command = group.command(part);
            if command.is_empty() {
                if header {
                    return row();
                }
                let p = part.unwrap();
                let guide = first(p.state.s("guide_url"), agent.s("guide_url")).to_owned();
                if !update && group.requirement().is_empty() && !guide.is_empty() {
                    return area.child(button(
                        "guide",
                        tr("installGuide"),
                        false,
                        c,
                        cx,
                        move |_, _, cx| cx.open_url(&guide),
                    ));
                }
                return area.child(label(
                    first(group.requirement(), &tr("unavailable")).to_owned(),
                    ty::META,
                    c.sub,
                ));
            }
            let single = tr(if update { "update" } else { "install" });
            let full = part
                .map(|p| format!("{single} {}", p.name))
                .unwrap_or_else(|| tr(if update { "updateAll" } else { "installAll" }));
            let caption = if header && (!update || part.is_none()) {
                full.clone()
            } else {
                single
            };
            let target = part.map(|p| p.id.to_owned());
            let run = action("start", cx, move |a, w, cx| {
                if !running {
                    a.install_package(&name, update, target.clone(), w, cx)
                }
            })
            .aria_label(full.clone())
            .rounded(px(6.))
            .justify_center()
            .when(!compact, |v| {
                v.h(px(if setup { 30. } else { 32. }))
                    .min_w(px(if setup { 56. } else { 76. }))
                    .px(px(10.))
                    .border_1()
                    .border_color(c.seam)
                    .bg(c.card.opacity(0.38))
            })
            .when(compact, |v| v.h(px(22.)))
            .when(running, |v| v.opacity(0.5).cursor_default().tab_stop(false))
            .when(!running && !compact, |v| v.hover(move |v| v.bg(c.selected)))
            .child(label(
                caption,
                if setup {
                    ty::META_ACTION
                } else {
                    ty::CONTROL_ACTION
                },
                if compact { c.accent } else { c.text },
            ));
            if compact {
                return area.child(run);
            }
            area.child(
                row()
                    .min_w(px(if setup { 100. } else { 76. }))
                    .justify_center()
                    .child(run),
            )
            .child(
                self.software_info(
                    &key,
                    part.filter(|p| p.id != id && !update)
                        .map(|p| {
                            tr("installSoCalaCanUse")
                                .replace("{value}", p.name)
                                .replace("{value2}", group.name)
                        })
                        .unwrap_or_default(),
                    command.to_owned(),
                    cx,
                )
                .label(tr("componentDetails").replace("{value}", &full)),
            )
        };
        let target = group.target();
        let mut view = col().min_w_0().flex_1().child(
            row()
                .gap(px(if setup { 12. } else { 4. }))
                .child(trigger)
                .child(controls(target, true)),
        );
        if expanded {
            for (i, p) in group.parts.iter().enumerate() {
                let key = format!("{id}-{}", p.id);
                let rail = if compact { 8. } else { 12. };
                let rule = c.text.opacity(0.22);
                let mut part = row()
                    .id(key.clone())
                    .min_h(px(44.))
                    .gap(px(if compact { 4. } else { 10. }))
                    .ml(px(if compact { 4. } else { 16. }))
                    .child(
                        col()
                            .w(px(rail))
                            .flex_none()
                            .self_stretch()
                            .child(
                                div()
                                    .flex_1()
                                    .border_l_1()
                                    .border_b_1()
                                    .border_color(rule)
                                    .when(i + 1 == group.parts.len(), |v| v.rounded_bl(px(6.))),
                            )
                            .child(div().flex_1().when(i + 1 < group.parts.len(), |v| {
                                v.border_l_1().border_color(rule)
                            })),
                    );
                let name = label(
                    p.name.to_string(),
                    ty::CONTROL,
                    if setup || compact { c.text } else { c.sub },
                )
                .when(setup, |v| v.ml(px(7.)));
                let caption = p.caption();
                let version = label(
                    caption.clone(),
                    if setup { ty::CONTROL } else { ty::META },
                    if setup { c.text } else { c.sub },
                );
                if compact {
                    // Preserve the per-component action even when the installed
                    // column is too small for the full upgrade path.
                    let tip = format!("{} · {}", p.name, caption);
                    part = part.tooltip(move |w, cx| {
                        gpui_component::tooltip::Tooltip::new(tip.clone()).build(w, cx)
                    });
                }
                part = part
                    .child(name.min_w_0().flex_1().when(compact, |v| v.flex_grow(1.12)))
                    .child(
                        version
                            .min_w_0()
                            .flex_1()
                            .when(setup, |v| v.flex_grow(1.6).text_right()),
                    )
                    .child(controls(Some(p), false));
                view = view.child(part);
            }
        }
        view
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    fn fixture(a: bool, b: bool) -> Value {
        json!({"id":"pi","install_command":"install both","update_command":"update both",
        "components":{
          "pi":{"installed":a,"install_command":"install main","update_command":"update main"},
          "openma-pi-acp":{"installed":b,"install_command":"install adapter","update_command":"update adapter"}
        }})
    }
    #[test]
    fn missing_adapter_precedes_available_main_update() {
        let agent = fixture(true, false);
        let found = json!({"components":[{"id":"pi","name":"Pi","available":true}]});
        let g = Group::new(&agent, &found);
        assert_eq!(g.parts[0].id, "pi");
        assert_eq!(g.target().unwrap().id, "openma-pi-acp");
        assert_eq!(g.command(g.target()), "install adapter");
        assert_eq!(g.command(Some(&g.parts[0])), "update main");
        assert!(!g.parts[1].failed);
    }
    #[test]
    fn bulk_commands_do_not_pick_an_arbitrary_component() {
        let agent = fixture(false, false);
        let g = Group::new(&agent, &Value::Null);
        assert!(g.target().is_none());
        assert_eq!(g.command(g.target()), "install both");
        let both = fixture(true, true);
        let old = json!({"components":[{"name":"openma-pi-acp","available":true},{"name":"Pi","available":true}]});
        let g = Group::new(&both, &old);
        assert_eq!(g.updates, 2);
        assert!(g.target().is_none());
        assert_eq!(g.command(g.target()), "update both");
    }
    #[test]
    fn missing_check_result_is_retriable_but_not_a_missing_installation() {
        let both = fixture(true, true);
        let legacy = json!({"components":[{"name":"Pi","available":true}]});
        let g = Group::new(&both, &legacy);
        assert_eq!((g.missing, g.updates), (0, 1));
        assert!(g.parts[1].failed);
        assert_eq!(g.target().unwrap().id, "pi");
        let loading = Group::new(&both, &Value::Null);
        assert!(!loading.parts[1].failed);
    }
}
