use super::*;

#[derive(Default)]
pub(crate) struct SessionDelete {
    id: String,
    name: String,
    loading: bool,
    preview: Value,
    error: String,
}

#[derive(Debug, PartialEq)]
pub(super) enum Scope {
    Single,
    Tree,
}

pub(super) fn scope(board: &Board, task: &Value) -> Option<Scope> {
    let topic = board.topic(task.s("topic_id"));
    let id = forms::native_id(task.s("id"));
    if id.is_empty()
        || topic["device"].s("state") == "offline"
        || !matches!(
            task.s("status"),
            "queued" | "completed" | "failed" | "interrupted"
        )
        || task.yes("orchestrate")
        || !task.s("orchestration_id").is_empty()
        || !task.s("race_state").is_empty()
        || directory::session_title(task, topic).0.is_some()
    {
        return None;
    }
    let tree = board.tasks(task.s("topic_id")).any(|row| {
        ["parent_task_id", "fork_from"]
            .iter()
            .any(|k| forms::native_id(row.s(k)) == id)
    });
    Some(if tree { Scope::Tree } else { Scope::Single })
}

impl SessionDelete {
    pub(crate) fn target_count(&self) -> i64 {
        if self.loading || !self.error.is_empty() || self.blocked().is_some() {
            -1
        } else {
            self.preview["sessions"].items().len().max(1) as i64
        }
    }

    fn blocked(&self) -> Option<&Value> {
        self.preview["sessions"]
            .items()
            .iter()
            .find(|v| !v.s("blocked").is_empty())
    }
    fn route(&self) -> String {
        let mut route = resource("tasks", &self.id, "");
        if self.preview["sessions"].items().len() > 1 {
            route.push_str(&format!(
                "?cascade=true&expected={}",
                enc(self.preview.s("revision"))
            ))
        }
        route
    }
}

impl Cala {
    pub(super) fn begin_session_delete(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let task = self.board.task(id);
        let Some(kind) = scope(&self.board, task) else {
            return;
        };
        self.session_delete = SessionDelete {
            id: id.into(),
            name: directory::session_title(task, self.board.topic(task.s("topic_id"))).1,
            ..Default::default()
        };
        self.show(Panel::SessionDelete, w, cx);
        if kind == Scope::Tree {
            self.preview_session_delete(w, cx)
        }
    }
    fn preview_session_delete(&mut self, w: &mut Window, cx: &mut Cx) {
        let d = &mut self.session_delete;
        d.loading = true;
        d.error.clear();
        d.preview = Value::Null;
        let id = d.id.clone();
        let route = format!("{}?delete_preview=true", resource("tasks", &id, ""));
        self.latest_job(
            "session-delete",
            w,
            cx,
            move |api| api.get(&route),
            move |a, result, _, cx| {
                let d = &mut a.session_delete;
                if a.panel != Some(Panel::SessionDelete) || d.id != id || !d.loading {
                    return;
                }
                d.loading = false;
                match result {
                    Ok(v) if !v.s("revision").is_empty() && !v["sessions"].items().is_empty() => {
                        d.preview = v
                    }
                    Ok(_) => {
                        d.error = tr("unsupportedOperation").replace("{name}", &tr("deleteSession"))
                    }
                    Err(e) => d.error = e.to_string(),
                }
                cx.notify()
            },
        );
        cx.notify()
    }
    fn confirm_session_delete(&mut self, w: &mut Window, cx: &mut Cx) {
        let d = &self.session_delete;
        if self.busy || d.loading {
            return;
        }
        let kind = scope(&self.board, self.board.task(&d.id));
        if !d.error.is_empty()
            || d.blocked().is_some()
            || kind == Some(Scope::Tree) && d.preview.is_null()
        {
            return self.preview_session_delete(w, cx);
        }
        if kind.is_none() {
            return;
        }
        let id = d.id.clone();
        self.mutate_result(
            "DELETE",
            d.route(),
            Value::Null,
            w,
            cx,
            move |a, r, w, cx| match r {
                Ok(answer) => {
                    let mut ids = vec![id.clone()];
                    for row in answer["sessions"].items() {
                        let child = forms::qualified(&owner(&id), row.s("id"));
                        if child != id {
                            ids.push(child)
                        }
                    }
                    a.dismiss(w, cx);
                    a.after_session_delete(&ids, w, cx)
                }
                Err(e) => a.session_delete.error = e.to_string(),
            },
        )
    }
    pub(crate) fn session_delete_dialog(&self, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let d = &self.session_delete;
        let rows = d.preview["sessions"].items();
        let schedules = if rows.is_empty() {
            self.board.task(&d.id).n("schedule_count")
        } else {
            rows.iter().map(|v| v.n("schedule_count")).sum()
        };
        let heading = if rows.len() > 1 {
            tr("trashSessions").replace("{count}", &rows.len().to_string())
        } else {
            tr("deleteSession")
        };
        let retry = d.blocked().is_some() || !d.error.is_empty();
        let disabled = self.busy
            || d.loading
            || !retry && scope(&self.board, self.board.task(&d.id)).is_none();
        let mut content = col()
            .id("delete-targets")
            .overflow_y_scroll()
            .max_h(px(380.))
            .px(px(24.))
            .pt(px(12.))
            .pb(px(24.))
            .child(
                label(d.name.clone(), 15., c.text)
                    .line_height(px(22.5))
                    .whitespace_normal()
                    .flex_none(),
            );
        for (index, child) in rows.iter().skip(1).enumerate() {
            content = content.child(
                row()
                    .items_start()
                    .flex_none()
                    .when(index == 0, |v| v.mt(px(8.)))
                    .py(px(3.))
                    .child(
                        div()
                            .w(px(20.))
                            .h(px(19.5))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(div().size(px(4.)).rounded_full().bg(c.sub)),
                    )
                    .when(child.yes("fork"), |v| {
                        v.child(
                            label(format!("{} ·", tr("forkSession")), 13., c.sub)
                                .font_weight(FontWeight::BOLD)
                                .line_height(px(19.5))
                                .mr(px(4.))
                                .flex_none(),
                        )
                    })
                    .child(
                        label(child.s("title").to_owned(), 13., c.sub)
                            .line_height(px(19.5))
                            .whitespace_normal()
                            .min_w_0(),
                    ),
            )
        }
        let fields = content
            .when(d.loading, |v| {
                v.child(label(tr("loading"), 13., c.sub).mt(px(8.)).flex_none())
            })
            .when(schedules > 0, |v| {
                v.child(
                    label(format!("{} · {schedules}", tr("botSchedules")), 13., c.sub)
                        .mt(px(8.))
                        .line_height(px(19.5))
                        .flex_none(),
                )
            })
            .when_some(d.blocked(), |v, t| {
                v.child(
                    label(
                        format!("{} · {}", t.s("title"), t.s("blocked")),
                        12.,
                        c.attention,
                    )
                    .mt(px(12.))
                    .line_height(px(18.))
                    .whitespace_normal()
                    .flex_none(),
                )
            })
            .when(!d.error.is_empty(), |v| {
                v.child(
                    label(d.error.clone(), 12., c.attention)
                        .mt(px(12.))
                        .line_height(px(18.))
                        .whitespace_normal()
                        .flex_none(),
                )
            });

        let footer_action =
            |id: &'static str,
             text: String,
             destructive: bool,
             disabled: bool,
             click: fn(&mut Cala, &mut Window, &mut Cx)| {
                let tint = if destructive { c.red } else { c.sub };
                action(id, cx, click)
                    .aria_label(text.clone())
                    .flex_none()
                    .justify_center()
                    .h(px(38.))
                    .px(px(16.))
                    .rounded(px(8.))
                    .when(destructive, |v| {
                        // CSS mixes 28% danger with a translucent seam using premultiplied alpha.
                        let alpha = 0.28 + 0.72 * c.seam.a;
                        let outline = c.seam.blend(c.red.opacity(0.28 / alpha)).alpha(alpha);
                        v.border_1().border_color(outline)
                    })
                    .when(!disabled, |v| {
                        v.hover(move |s| {
                            s.bg(if destructive {
                                c.red.opacity(0.08)
                            } else {
                                c.bg
                            })
                        })
                        .active(move |s| s.bg(tint.opacity(0.14)))
                    })
                    .when(disabled, |v| {
                        v.opacity(0.45).tab_stop(false).cursor_default()
                    })
                    .child(strong(text, 12., tint).line_height(px(18.)))
            };
        dialog("delete-session", 464., c)
            .max_h(relative(0.92))
            .bg(c.card.opacity(0.94))
            .child(
                row().flex_none().px(px(24.)).pt(px(24.)).child(
                    strong(heading, 22., c.text)
                        .line_height(px(26.))
                        .whitespace_normal(),
                ),
            )
            .child(fields)
            .child(
                row()
                    .flex_none()
                    .flex_wrap()
                    .justify_end()
                    .border_t_1()
                    .border_color(c.seam)
                    .px(px(24.))
                    .py(px(16.))
                    .gap(px(8.))
                    .child(footer_action(
                        "cancel-session-delete",
                        tr("cancelEdit"),
                        false,
                        self.busy,
                        Self::back,
                    ))
                    .child(footer_action(
                        "confirm-session-delete",
                        tr(if self.busy {
                            "loading"
                        } else if retry {
                            "retry"
                        } else {
                            "confirmDelete"
                        }),
                        !retry,
                        disabled,
                        Self::confirm_session_delete,
                    )),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn excludes_active_and_race_roots_and_previews_dependent_forks() {
        let b = Board::index(
            json!({"topics":[{"id":"x","races":[{"roots":["r"]}]}],"tasks":[
              {"id":"r","topic_id":"x","status":"completed"},
              {"id":"a","topic_id":"x","status":"failed"},
              {"id":"b","topic_id":"x","status":"queued","fork_from":"a"},
              {"id":"c","topic_id":"x","status":"running"},
              {"id":"d","topic_id":"x","status":"interrupted","orchestrate":true}
            ]}),
        );
        for id in ["r", "c", "d"] {
            assert_eq!(scope(&b, b.task(id)), None)
        }
        assert_eq!(scope(&b, b.task("a")), Some(Scope::Tree));
        assert_eq!(scope(&b, b.task("b")), Some(Scope::Single));
    }
    #[test]
    fn only_cascade_with_preview_revision() {
        let mut d = SessionDelete {
            id: "a".into(),
            ..Default::default()
        };
        assert_eq!(d.route(), "tasks/a");
        d.preview =
            json!({"revision":"x+y","sessions":[{"id":"a"},{"id":"b","blocked":"running"}]});
        assert!(d.blocked().is_some());
        assert_eq!(d.route(), "tasks/a?cascade=true&expected=x%2By");
    }
}
