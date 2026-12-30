//! Creation dialogs shared by the project rail and space menu.
use super::*;

#[derive(Default)]
pub(super) struct ProjectSetup {
    clone: bool,
    local: Option<PathBuf>,
    parent: Option<PathBuf>,
    suggested: String,
    pub(super) folder_focus: Option<FocusHandle>,
}
fn repository(url: &str) -> &str {
    let last = url
        .trim()
        .trim_end_matches('/')
        .rsplit(['/', ':'])
        .next()
        .unwrap_or("");
    last.strip_suffix(".git").unwrap_or(last)
}
impl ProjectSetup {
    pub(super) fn path_error(&self, error: &str) -> Option<&'static str> {
        if error.contains("Clone destination already exists") {
            return Some("cloneExists");
        }
        self.folder()?;
        if error.contains("workdir must be absolute") {
            Some("enterAnAbsolutePath")
        } else if error.contains("workdir must be a directory")
            || error.contains("No such file or directory")
        {
            Some("useExistingDirectory")
        } else {
            None
        }
    }
    fn folder(&self) -> Option<&PathBuf> {
        if self.clone {
            self.parent.as_ref()
        } else {
            self.local.as_ref()
        }
    }
}
impl Form {
    fn project_title(&self, cx: &App) -> String {
        if self.setup.clone {
            return self.value("clone-name", cx);
        }
        let name = self.value("name", cx);
        if !name.is_empty() {
            return name;
        }
        self.setup
            .local
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default()
    }
    pub(super) fn valid_project(&self, cx: &App) -> bool {
        !self.project_title(cx).is_empty()
            && (!self.setup.clone || !matches!(repository(&self.value("url", cx)), "" | "." | ".."))
    }
    pub(super) fn new_project(&self, space: &str, cx: &App) -> Value {
        let mut v = json!({"name":self.project_title(cx),"icon":self.icon,"space_id":space});
        let url = self.value("url", cx);
        if let Some(folder) = self.setup.folder() {
            let dest = if self.setup.clone {
                folder.join(repository(&url))
            } else {
                folder.clone()
            };
            v["workdir"] = json!(dest)
        }
        if self.setup.clone {
            v["clone_url"] = json!(url)
        }
        for k in [
            "agent",
            "provider_id",
            "model",
            "reasoning_effort",
            "service_tier",
        ] {
            if let Some(value) = self.choices[0][k].as_str() {
                v[format!("default_{k}")] = json!(value)
            }
        }
        v
    }
    pub(super) fn update_suggestion(&mut self, w: &mut Window, cx: &mut Cx) {
        let name = self.value("clone-name", cx);
        if name.is_empty() || name == self.setup.suggested {
            let suggestion = repository(&self.value("url", cx))
                .chars()
                .take(48)
                .collect::<String>();
            self.setup.suggested = suggestion.clone();
            self.fields["clone-name"].update(cx, |s, cx| s.set_value(suggestion, w, cx))
        }
    }
}
fn row_label(key: &str, c: Colors) -> Div {
    let style = if key == "defaultAgent" {
        ty::FIELD_TITLE
    } else {
        ty::FORM_LABEL
    };
    label(tr(key), style, c.text)
}
fn explain(error: &str) -> String {
    for (snippet, key) in [
        ("Invalid Git repository URL", "invalidRepository"),
        ("Git is not installed", "missingGit"),
        ("Git clone stalled", "cloneTimedOut"),
    ] {
        if error.contains(snippet) {
            return tr(key);
        }
    }
    error.into()
}
impl Cala {
    pub(crate) fn navigation_form_state(&self, state: &mut Value, cx: &App) {
        let f = &self.form;
        if self.panel != Some(Panel::Form) {
            return;
        }
        state["form_kind"] = json!(format!("{:?}", f.kind));
        if f.kind == Kind::Project {
            state["cloning"] = json!(f.setup.clone);
            state["name_len"] = json!(f.project_title(cx).chars().count());
            state["folder"] = json!(f.setup.folder().is_some())
        }
    }
    fn project_source(&mut self, clone: bool, w: &mut Window, cx: &mut Cx) {
        if self.busy || self.form.setup.clone == clone {
            return;
        }
        self.error.clear();
        self.form.setup.clone = clone;
        self.form.fields[if clone { "url" } else { "name" }].update(cx, |s, cx| s.focus(w, cx))
    }
    fn set_project_path(&mut self, path: Option<PathBuf>, w: &mut Window, cx: &mut Cx) {
        if self.form.kind != Kind::Project || self.busy {
            return;
        }
        self.error.clear();
        if self.form.setup.clone {
            self.form.setup.parent = path
        } else {
            let fallback = path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            self.form.setup.local = path;
            self.form.fields["name"].update(cx, |s, cx| s.set_placeholder(fallback, w, cx))
        }
        cx.notify()
    }
    fn project_field(&self, key: &str, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let input = &self.form.fields[key];
        let focused = input.focus_handle(cx).is_focused(w);
        row()
            .h(px(42.))
            .flex_1()
            .min_w_0()
            .bg(c.card)
            .rounded(px(9.))
            .border_1()
            .border_color(if focused { c.focus() } else { c.seam })
            .px(px(4.))
            .when(focused, |v| v.shadow(c.focus_ring(3., 0.11)))
            .child(
                Input::new(input)
                    .appearance(false)
                    .bordered(false)
                    .focus_bordered(false)
                    .readonly(self.busy)
                    .text_size(ty::BODY.size())
                    .flex_1(),
            )
    }
    fn project_directory(&self, cx: &Cx) -> Stateful<Div> {
        let folder = self.form.setup.folder();
        let c = self.colors;
        row()
            .id("workspace-directory")
            .flex_none()
            .h(px(42.))
            .rounded(px(9.))
            .gap(px(10.))
            .border_1()
            .border_color(c.seam)
            .bg(c.card)
            .pl(px(12.))
            .pr(px(8.))
            .on_drag_move(file_drag)
            .drag_over::<ExternalPaths>(move |s, _, _, _| s.border_color(c.info))
            .on_drop(cx.listener(|a, paths: &ExternalPaths, w, cx| {
                if let Some(dir) = paths.0.first() {
                    a.set_project_path(Some(dir.clone()), w, cx)
                }
            }))
            .child(icon("folder-open", 17., c.sub))
            .child(
                label(
                    folder
                        .map(|v| v.to_string_lossy().to_string())
                        .unwrap_or_else(|| tr("managedFolder")),
                    ty::FIELD,
                    c.text,
                )
                .flex_1()
                .truncate(),
            )
            .child(
                action("choose-folder", cx, |a, w, cx| {
                    if !a.busy {
                        a.choose_paths(PathChoice::Project, w, cx, |a, paths, w, cx| {
                            if let Some(path) = paths.into_iter().next() {
                                a.set_project_path(Some(path), w, cx)
                            }
                        })
                    }
                })
                .when_some(self.form.setup.folder_focus.as_ref(), |v, h| {
                    v.track_focus(h)
                        .when(self.form.setup.path_error(&self.error).is_some(), |v| {
                            v.focus(move |s| s.bg(c.card).shadow(c.focus_outline()))
                        })
                })
                .px(px(8.))
                .min_w(px(44.))
                .h(px(32.))
                .rounded(px(8.))
                .hover(move |s| s.bg(c.selected))
                .child(label(tr("changeFolder"), ty::DIRECTORY_LINK, c.text)),
            )
            .when(folder.is_some(), |v| {
                v.child(
                    tool("reset-path", "x", c, cx, |a, w, cx| {
                        a.set_project_path(None, w, cx)
                    })
                    .tool_label(tr("useDefaultFolder")),
                )
            })
    }
    pub(super) fn navigation_sheet(&self, w: &Window, cx: &Cx) -> Stateful<Div> {
        let f = &self.form;
        let c = self.colors;
        let project = f.kind == Kind::Project;
        let clone = f.setup.clone;
        let gap = || col().gap(px(8.)).flex_none();
        let mut fields = col()
            .id("project-fields")
            .overflow_y_scroll()
            .px(px(24.))
            .pt(px(24.))
            .pb(px(24.))
            .gap(px(20.))
            .max_h((w.viewport_size().height - px(144.)).max(px(84.)));
        if project {
            fields = fields.child(
                row()
                    .h(px(42.))
                    .flex_none()
                    .p(px(4.))
                    .rounded(px(11.))
                    .gap(px(4.))
                    .bg(c.lane_bg())
                    .border_1()
                    .border_color(c.seam)
                    .children(
                        ["extensionDirectory", "cloneFromUrl"]
                            .into_iter()
                            .enumerate()
                            .map(|(i, key)| {
                                let selected = clone == (i == 1);
                                action(key, cx, move |a, w, cx| a.project_source(i == 1, w, cx))
                                    .flex_1()
                                    .h_full()
                                    .justify_center()
                                    .rounded(px(8.))
                                    .hover(move |s| s.bg(c.selected))
                                    .when(selected, |v| v.bg(c.card).shadow_sm())
                                    .child(
                                        label(
                                            tr(key),
                                            ty::FIELD,
                                            if selected { c.text } else { c.sub },
                                        )
                                        .when(selected, |v| v.font_weight(ty::ACTION_WEIGHT)),
                                    )
                            }),
                    ),
            );
            if clone {
                fields = fields.child(
                    gap()
                        .child(row_label("repoUrl", c))
                        .child(row().child(self.project_field("url", w, cx))),
                )
            }
        }
        if f.kind == Kind::Rename {
            fields = fields.child(row().child(self.project_field("name", w, cx).h(px(44.))))
        } else {
            fields = fields.child(
                gap()
                    .when(project, |v| v.child(row_label("projectName", c)))
                    .child(
                        row()
                            .gap(px(10.))
                            .child(
                                trigger("project-icon", cx, |a, w, cx| {
                                    if !a.busy {
                                        a.open_emoji(a.form.icon.clone(), w, cx, |a, icon, _, _| {
                                            a.form.icon = icon
                                        })
                                    }
                                })
                                .aria_label(tr("chooseIconLabel"))
                                .aria_expanded(self.popup.emoji.is_some())
                                .size(px(42.))
                                .justify_center()
                                .rounded(px(9.))
                                .border_1()
                                .border_color(c.seam)
                                .bg(c.card)
                                .hover(move |s| s.bg(c.selected))
                                .child(label(
                                    f.icon.clone(),
                                    ty::PROJECT_ICON,
                                    c.text,
                                )),
                            )
                            .child(self.project_field(
                                if clone { "clone-name" } else { "name" },
                                w,
                                cx,
                            )),
                    ),
            );
        }
        let path_error = f.setup.path_error(&self.error);
        let alert = |message| {
            label(message, ty::CAPTION_VALUE, c.attention)
                .id("project-error")
                .role(gpui::Role::Alert)
        };
        if project {
            fields = fields
                .child(
                    gap()
                        .child(
                            row()
                                .justify_between()
                                .flex_wrap()
                                .gap_x(px(10.))
                                .gap_y(px(4.))
                                .child(row_label(
                                    if clone {
                                        "parentFolder"
                                    } else {
                                        "workspaceLocation"
                                    },
                                    c,
                                ))
                                .when_some(path_error, |v, key| v.child(alert(tr(key)))),
                        )
                        .child(self.project_directory(cx)),
                )
                .child(
                    gap()
                        .child(row_label("defaultAgent", c))
                        .child(self.choice_button(0, c, cx).h(px(42.)).px(px(16.))),
                );
        }
        let caption = match f.kind {
            Kind::Rename => "save",
            Kind::Space => "createSpaceItem",
            Kind::Group => "createGroup",
            _ if clone && self.busy => "cloning",
            _ if clone => "cloneProject",
            _ => "createProject",
        };
        let valid = self.available_choices(cx);
        if project && path_error.is_none() && !self.error.is_empty() {
            fields = fields.child(alert(explain(&self.error)).mt(px(-8.)))
        }
        let footer = row()
            .h(px(71.))
            .flex_none()
            .px(px(24.))
            .gap(px(8.))
            .border_t_1()
            .border_color(c.seam)
            .when(!project && !self.error.is_empty(), |v| {
                v.child(
                    label(explain(&self.error), ty::CONTROL, c.red)
                        .flex_1()
                        .truncate(),
                )
            })
            .child(spacer())
            .when(f.kind != Kind::Rename, |v| {
                v.child(
                    action("cancel", cx, Self::back)
                        .h(px(38.))
                        .px(px(16.))
                        .rounded(px(9.))
                        .hover(move |s| s.bg(c.selected))
                        .child(label(tr("cancelEdit"), ty::BUTTON, c.sub)),
                )
            })
            .child(
                ui::form::submit_button(
                    if self.busy && !clone {
                        "…".into()
                    } else {
                        tr(caption)
                    },
                    valid,
                    c,
                    cx,
                    Self::submit_form,
                )
                .min_w(px(if matches!(f.kind, Kind::Project | Kind::Space) {
                    106.
                } else {
                    96.
                }))
                .px(px(if clone { 24. } else { 12. }))
                .h(px(38.)),
            );
        dialog("project-sheet", 464., c)
            .child(heading(f.heading(), c, cx))
            .child(fields)
            .child(footer)
    }
}
#[cfg(test)]
mod tests {
    use super::repository;
    #[test]
    fn ssh_and_https_folder_names() {
        assert_eq!(repository("git@example.invalid:org/中文.git"), "中文");
        assert_eq!(repository(" https://example.invalid/org/app.git/ "), "app");
        assert_eq!(repository(""), "");
    }
}
