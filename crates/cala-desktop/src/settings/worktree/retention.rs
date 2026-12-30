use super::*;
use chrono::{Local, TimeZone};

const ROW_HEIGHT: f32 = 68.;

#[derive(Default)]
pub(super) struct Retention {
    policy: Value,
    search: Option<Entity<InputState>>,
    rows: Vec<usize>,
    scroll: UniformListScrollHandle,
    expanded: bool,
    pending: Option<i64>,
    purge: Option<String>,
    busy: bool,
    error: String,
}

fn affected(policy: &Value, days: i64, now: i64) -> usize {
    policy["sessions"]
        .items()
        .iter()
        .filter(|s| s.n("deleted_at") + days * 86400 <= now)
        .count()
}

impl Retention {
    fn filter(&mut self, cx: &App) {
        let query = self
            .search
            .as_ref()
            .map(|q| q.read(cx).value().trim().to_lowercase())
            .unwrap_or_default();
        self.rows = self.policy["sessions"]
            .items()
            .iter()
            .enumerate()
            .filter(|(_, v)| {
                query.is_empty()
                    || format!("{} {}", v.s("title"), v.s("topic"))
                        .to_lowercase()
                        .contains(&query)
            })
            .map(|(i, _)| i)
            .collect();
    }
}

impl Cala {
    pub(crate) fn trash_count(&self) -> i64 {
        let t = &self.preferences.worktree.retention;
        if t.busy || !t.error.is_empty() {
            -1
        } else {
            t.policy["trashed"].as_i64().unwrap_or(-1)
        }
    }

    pub(super) fn load_retention(&mut self, w: &mut Window, cx: &mut Cx) {
        let input = cx.new(|cx| InputState::new(w, cx).placeholder(tr("searchSessions")));
        cx.subscribe(&input, |a, field, event: &InputEvent, cx| {
            let t = &mut a.preferences.worktree.retention;
            if matches!(event, InputEvent::Change) && t.search.as_ref() == Some(&field) {
                t.filter(cx);
                t.scroll.scroll_to_item(0, ScrollStrategy::Top);
                t.purge = None;
                cx.notify()
            }
        })
        .detach();
        self.preferences.worktree.retention = Retention {
            search: Some(input),
            ..Default::default()
        };
        self.retention_request("GET", "session-retention", Value::Null, w, cx)
    }
    fn retention_request(
        &mut self,
        method: &'static str,
        route: &str,
        body: Value,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let path = self.setting_path(route);
        let t = &mut self.preferences.worktree.retention;
        if t.busy {
            return;
        }
        let field = t.search.clone();
        t.busy = true;
        t.error.clear();
        cx.notify();
        self.job(
            w,
            cx,
            move |api| api.request(method, &path, body),
            move |a, r, w, cx| {
                let t = &mut a.preferences.worktree.retention;
                if t.search != field {
                    return;
                }
                t.busy = false;
                match r {
                    Err(e) => t.error = e.to_string(),
                    Ok(v) => {
                        t.pending = None;
                        t.purge = None;
                        if method == "POST" {
                            t.policy = Value::Null;
                            t.rows.clear();
                            a.poll_board(true, w, cx);
                            a.retention_request("GET", "session-retention", Value::Null, w, cx);
                        } else {
                            t.policy = v;
                            t.filter(cx)
                        }
                    }
                }
                cx.notify()
            },
        )
    }
    pub(in crate::settings) fn retention_days(&self) -> i64 {
        let t = &self.preferences.worktree.retention;
        t.pending.unwrap_or_else(|| t.policy.n("trash_days"))
    }

    pub(in crate::settings) fn retention_options(&self) -> Vec<SharedString> {
        let current = self.preferences.worktree.retention.policy.n("trash_days");
        let mut days = vec![1, 7, 14, 30, 60, 90];
        if let Err(index) = days.binary_search(&current) {
            days.insert(index, current);
        }
        days.into_iter().map(|d| d.to_string().into()).collect()
    }

    pub(in crate::settings) fn select_retention(
        &mut self,
        days: i64,
        confirmed: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let t = &mut self.preferences.worktree.retention;
        if t.busy {
            return;
        }
        t.error.clear();
        t.purge = None;
        let current = t.policy.n("trash_days");
        t.pending = (days != current).then_some(days);
        if days != current && (confirmed || days > current || t.policy.n("trashed") == 0) {
            self.retention_request(
                "PATCH",
                "session-retention",
                json!({"trash_days":days}),
                w,
                cx,
            )
        }
        cx.notify()
    }
    fn purge_actions(&self, id: &str, name: &str, cx: &Cx) -> Div {
        let t = &self.preferences.worktree.retention;
        let c = self.colors;
        let asking = t.purge.as_deref() == Some(id);
        let all = id.is_empty();
        let caption = if all {
            tr("emptySessionTrash")
        } else {
            tr("purgeSession")
        };
        let target = id.to_owned();
        let act = move |a: &mut Cala, w: &mut Window, cx: &mut Cx| {
            let t = &mut a.preferences.worktree.retention;
            if t.busy {
                return;
            }
            if t.purge.as_ref() != Some(&target) {
                t.purge = Some(target.clone());
                t.error.clear();
                cx.notify();
                return;
            }
            a.retention_request(
                "POST",
                "session-trash/purge",
                if all {
                    json!({"all":true})
                } else {
                    json!({"task_id":target})
                },
                w,
                cx,
            )
        };
        let mut controls = row().flex_none().gap(px(6.));
        if asking {
            controls = controls.child(button(
                format!("cancel-purge-{id}"),
                tr("cancelEdit"),
                false,
                c,
                cx,
                |a, _, cx| {
                    let t = &mut a.preferences.worktree.retention;
                    if !t.busy {
                        t.purge = None;
                        t.error.clear();
                        cx.notify()
                    }
                },
            ))
        }
        if !all && !asking {
            controls.child(
                tool_sized(format!("purge-{id}"), "trash", 15., c, cx, act)
                    .size(px(30.))
                    .tool_label(format!("{caption} · {name}")),
            )
        } else if !asking {
            controls.child(
                compact_button(
                    "empty-trash",
                    caption,
                    Colors {
                        text: c.red,
                        seam: c.red.opacity(0.38),
                        ..c
                    },
                    cx,
                    act,
                )
                .bg(c.card)
                .shadow_none(),
            )
        } else {
            controls.child(
                button(
                    format!("purge-{id}"),
                    if all {
                        format!("{caption} · {name}")
                    } else {
                        caption
                    },
                    true,
                    c.destructive(),
                    cx,
                    act,
                )
                .px(px(10.)),
            )
        }
    }
    fn trash_row(&self, i: usize, cx: &Cx) -> Div {
        let t = &self.preferences.worktree.retention;
        let c = self.colors;
        let s = &t.policy["sessions"][t.rows[i]];
        let id = s.s("id");
        let date = Local
            .timestamp_opt(s.n("deleted_at"), 0)
            .single()
            .map(|d| {
                d.format(match self.prefs.locale.as_str() {
                    "en" => "%-m/%-d/%Y",
                    "es" | "fr" => "%-d/%-m/%Y",
                    _ => "%Y/%-m/%-d",
                })
                .to_string()
            })
            .unwrap_or_default();
        let info = if s.s("title") == s.s("topic") {
            date
        } else {
            format!("{} · {date}", s.s("topic"))
        };
        let route = format!("tasks/{}/restore", enc(id));
        line(c)
            .w_full()
            .h(px(ROW_HEIGHT))
            .gap(px(16.))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.))
                    .child(label(s.s("title").to_string(), ty::ROW_ACTION, c.text).truncate())
                    .child(label(info, ty::CAPTION, c.sub).truncate()),
            )
            .when(t.purge.as_deref() != Some(id), |v| {
                v.child(
                    button(
                        format!("restore-{id}"),
                        tr("restore"),
                        false,
                        c,
                        cx,
                        move |a, w, cx| a.retention_request("POST", &route, Value::Null, w, cx),
                    )
                    .px(px(10.)),
                )
            })
            .child(self.purge_actions(id, s.s("title"), cx))
    }
    pub(super) fn retention_view(&self, cx: &Cx) -> Div {
        let c = self.colors;
        let t = &self.preferences.worktree.retention;
        let mut section =
            col()
                .flex_none()
                .gap(px(16.))
                .child(label(tr("sessionTrash"), ty::SECTION, c.text));
        if !t.error.is_empty() {
            section = section.child(
                row()
                    .gap(px(8.))
                    .child(label(t.error.clone(), ty::BODY, c.red).whitespace_normal())
                    .when(t.policy.is_null(), |v| {
                        v.child(button(
                            "retry-retention",
                            tr("retry"),
                            false,
                            c,
                            cx,
                            Self::load_retention,
                        ))
                    }),
            )
        }
        if t.policy.is_null() {
            return section.when(t.busy, |v| v.child(label(tr("loading"), ty::BODY, c.sub)));
        }
        let current = t.policy.n("trash_days");
        let value = self.retention_days();
        let count = t.policy.n("trashed");
        let days = duration_label(value as f32, 2, &self.prefs.locale);
        let open = matches!(&self.panel, Some(Panel::Preference(id)) if id == "sessionRetention");
        let mut body = box_view(c).px(px(16.)).child(
            line(c)
                .border_t_0()
                .gap(px(16.))
                .child(label(tr("sessionRetention"), ty::LARGE, c.text).flex_1())
                .when(t.busy, |v| {
                    v.child(label(tr("loading"), ty::CONTROL, c.sub))
                })
                .child(
                    trigger("retention-days", cx, |a, w, cx| {
                        if !a.preferences.worktree.retention.busy {
                            a.open_choices("sessionRetention", w, cx)
                        }
                    })
                    .aria_label(days.clone())
                    .aria_expanded(open)
                    .h(px(42.))
                    .px(px(12.))
                    .gap(px(10.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(if open { c.accent } else { c.seam })
                    .hover(move |s| s.border_color(c.muted))
                    .when(t.busy, |s| s.tab_stop(false).cursor_default().opacity(0.45))
                    .child(label(days, ty::CONTROL, c.text))
                    .child(icon("chevron-down", 17., c.sub)),
                ),
        );
        if let Some(d) = t.pending {
            let n = affected(&t.policy, d, Local::now().timestamp());
            body = body.child(
                line(c)
                    .justify_end()
                    .gap(px(8.))
                    .when(n > 0, |v| {
                        v.child(
                            label(format!("{} · {n}", tr("purgeSession")), ty::BODY, c.red)
                                .flex_1(),
                        )
                    })
                    .child(button(
                        "cancel-retention",
                        tr("cancelEdit"),
                        false,
                        c,
                        cx,
                        move |a, w, cx| a.select_retention(current, false, w, cx),
                    ))
                    .child(button(
                        "save-retention",
                        tr(if t.error.is_empty() { "save" } else { "retry" }),
                        true,
                        c,
                        cx,
                        move |a, w, cx| a.select_retention(d, true, w, cx),
                    )),
            )
        } else if count > 0 {
            body = body.child(
                line(c)
                    .gap(px(16.))
                    .flex_wrap()
                    .child(
                        action("expand-trash", cx, |a, _, cx| {
                            let t = &mut a.preferences.worktree.retention;
                            t.expanded = !t.expanded;
                            t.purge = None;
                            cx.notify()
                        })
                        .flex_none()
                        .gap(px(8.))
                        .aria_label(format!("{} · {count}", tr("trashedSessions")))
                        .aria_expanded(t.expanded)
                        .child(icon(
                            if t.expanded {
                                "chevron-down"
                            } else {
                                "chevron-right"
                            },
                            15.,
                            c.sub,
                        ))
                        .child(label(
                            format!("{} · {count}", tr("trashedSessions")),
                            ty::CONTROL,
                            c.sub,
                        )),
                    )
                    .child(self.purge_actions("", &count.to_string(), cx)),
            );
            if t.expanded {
                if let Some(q) = &t.search
                    && (count > 8 || !q.read(cx).value().is_empty())
                {
                    body = body.child(
                        line(c)
                            .h(px(50.))
                            .gap(px(6.))
                            .child(icon("search", 15., c.sub))
                            .child(
                                Input::new(q)
                                    .appearance(false)
                                    .bordered(false)
                                    .text_size(ty::BODY.size()),
                            ),
                    )
                }
                if t.rows.is_empty() {
                    body = body.child(label(tr("noHistory"), ty::BODY, c.sub).p(px(16.)))
                } else {
                    body = body.child(
                        uniform_list(
                            "trash-rows",
                            t.rows.len(),
                            cx.processor(|a, range: std::ops::Range<usize>, _, cx| {
                                range.map(|i| a.trash_row(i, cx)).collect::<Vec<_>>()
                            }),
                        )
                        .track_scroll(&t.scroll)
                        .w_full()
                        .h(px(t.rows.len().min(6) as f32 * ROW_HEIGHT))
                        .flex_none(),
                    )
                }
            }
        }
        section.child(body)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn shortening_counts_exact_expiry() {
        assert_eq!(
            affected(
                &json!({"sessions":[{"deleted_at":60},{"deleted_at":61}]}),
                1,
                86460
            ),
            1
        );
    }
}
