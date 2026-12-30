use super::*;
use gpui_component::{
    Sizable,
    button::Button,
    menu::{DropdownMenu, PopupMenuItem},
};

const CONDITIONS: [&str; 6] = ["all", "pending", "checking", "passed", "failed", "review"];

pub(crate) fn check_text(state: &str) -> String {
    tr(match state {
        "" => "spaceQueued",
        "checking" => "criteriaChecking",
        "passed" => "criteriaPassed",
        "failed" => "criteriaFailed",
        "review" => "criteriaInsufficient",
        "stale" => "criteriaStale",
        "interrupted" => "interrupted",
        _ => "criteriaReview",
    })
}

pub(super) fn warning(reply: &Value) -> String {
    let reason = reply.s("acceptance");
    let mut parts = Vec::new();
    if reason.is_empty() || reply.yes("original_changed") {
        parts.push(tr("raceChangesNotice"))
    }
    if !reason.is_empty() {
        parts.push(check_text(reason))
    }
    parts.join(" · ")
}

fn failures(data: &Value) -> String {
    data["criteria"]
        .items()
        .iter()
        .zip(data["results"].items())
        .filter(|(_, result)| matches!(result.s("state"), "failed" | "review"))
        .map(|(item, result)| format!("{}\n{}", item.s("description"), result.s("evidence")))
        .collect::<Vec<_>>()
        .join("\n\n")
}

pub(crate) fn check_state<'a>(plan: &'a Value, root: &str) -> &'a str {
    first(plan["checks"][native_id(root)].s("state"), "checking")
}

pub(super) fn matches_condition(condition: usize, state: &str) -> bool {
    match CONDITIONS[condition] {
        "all" => true,
        "pending" => state != "passed",
        expected => state == expected,
    }
}

fn route(key: &str, id: &str) -> String {
    resource("races", key, &format!("checks/{}", enc(&native_id(id))))
}

fn color(state: &str, c: Colors) -> Hsla {
    match state {
        "passed" => c.done,
        "failed" => c.red,
        "review" | "stale" => c.attention,
        _ => c.sub,
    }
}

impl Cala {
    pub(super) fn condition_picker(&self, r: &Comparison, cx: &Cx) -> Div {
        let c = self.colors;
        let app = cx.weak_entity();
        let selected = r.condition;
        let captions = CONDITIONS.map(|state| match state {
            "all" => tr("all"),
            "pending" => tr("review"),
            _ => check_text(state),
        });
        let picker = Button::new("check-condition")
            .small()
            .label(captions[selected].clone())
            .accessibility_label(format!("{} · {}", tr("acceptance"), captions[selected]))
            .dropdown_caret(true)
            .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                for (i, name) in captions.iter().enumerate() {
                    let app = app.clone();
                    menu = menu.item(
                        PopupMenuItem::new(name.clone())
                            .checked(selected == i)
                            .on_click(move |_, _, cx| {
                                let _ = app.update(cx, |a, cx| {
                                    if let Some(r) = a.race.as_mut() {
                                        r.condition = i;
                                        r.directory.set_offset(Default::default());
                                        cx.notify();
                                    }
                                });
                            }),
                    );
                }
                menu
            });
        row()
            .flex_none()
            .gap(px(8.))
            .justify_between()
            .child(label(tr("acceptance"), ty::CONTROL, c.sub))
            .child(picker)
    }

    // Only expanded reports follow board version changes. Closing a report
    // invalidates in-flight reads, including a read for an older turn.
    fn load_check(&mut self, path: String, check: Value, w: &mut Window, cx: &mut Cx) {
        let key = format!("check:{path}");
        self.queries.insert(key.clone(), json!({"check":check}));
        self.latest_job(
            key.clone(),
            w,
            cx,
            move |core| core.get(&path),
            move |a, result, _, cx| {
                if let Some(view) = a.queries.get_mut(&key) {
                    match result {
                        Ok(data) => view["report"] = data,
                        Err(error) => view["error"] = json!(error.to_string()),
                    }
                    cx.notify();
                }
            },
        );
    }
    pub(super) fn refresh_checks(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(chat) = &self.chat else { return };
        if !self
            .queries
            .iter()
            .any(|(key, _)| key.starts_with("check:"))
        {
            return;
        }
        let topic = self.board.topic(self.board.task(&chat.id).s("topic_id"));
        let mut updates = vec![];
        for record in topic["races"]
            .items()
            .iter()
            .filter(|v| v["acceptance"].is_object())
        {
            let key = member(&owner(topic.s("id")), record.s("id"));
            for root in record["roots"].items().iter().filter_map(Value::as_str) {
                let path = route(&key, root);
                let view = self.data(&format!("check:{path}"));
                let check = &record["acceptance"]["checks"][native_id(root)];
                if !view.is_null() && view["check"] != *check {
                    updates.push((path, check.clone()))
                }
            }
        }
        for (path, check) in updates {
            self.load_check(path, check, w, cx)
        }
    }

    pub(crate) fn race_session_actions(&self, ch: &Chat, cx: &Cx) -> Option<Div> {
        if self.comparing() || self.chat.as_ref()?.id != ch.id {
            return None;
        }
        let task = self.board.task(&ch.id);
        let topic = self.board.topic(task.s("topic_id"));
        for record in topic["races"]
            .items()
            .iter()
            .filter(|v| v["decision"].is_null())
        {
            let round = self.board.round(topic, record);
            let Some(i) = round
                .groups
                .iter()
                .position(|g| g.members().any(|t| t.s("id") == ch.id))
            else {
                continue;
            };
            let choice = self.race_choice(&round, i, true, cx);
            let notice = self.switch_notice(&round, i, cx);
            let checks = self.race_checks(&round, i, round.groups[i].root.s("id") == ch.id, cx);
            if choice.is_none() && checks.is_none() && notice.is_none() {
                return None;
            }
            return Some(
                col()
                    .w_full()
                    .max_w(px(720.))
                    .mx_auto()
                    .px(px(16.))
                    .gap(px(6.))
                    .flex_none()
                    .children(checks)
                    .children(choice)
                    .children(notice),
            );
        }
        None
    }

    pub(super) fn race_checks(
        &self,
        round: &Round,
        i: usize,
        respond: bool,
        cx: &Cx,
    ) -> Option<Div> {
        let plan = round.acceptance.as_ref()?;
        let root = round.groups[i].root.s("id").to_owned();
        let path = route(&round.key, &root);
        let key = format!("check:{path}");
        let view = self.data(&key);
        let open = !view.is_null();
        let check = &plan["checks"][native_id(&root)];
        let state = check.s("state");
        let caption = format!(
            "{} {}/{} · {}",
            tr("acceptance"),
            check.n("passed"),
            plan.n("total"),
            check_text(state)
        );
        let c = self.colors;
        let tone = color(state, c);
        let close = key.clone();
        let target = path.clone();
        let summary = check.clone();
        let mut panel = col()
            .flex_none()
            .w_full()
            .rounded(px(8.))
            .bg(c.selected.opacity(0.55))
            .child(
                action(("checks", i), cx, move |a, w, cx| {
                    if open {
                        a.queries.remove(&close)
                    } else {
                        a.load_check(target.clone(), summary.clone(), w, cx)
                    }
                })
                .aria_label(caption.clone())
                .aria_expanded(open)
                .px(px(8.))
                .h(px(32.))
                .gap(px(6.))
                .rounded(px(8.))
                .hover(move |s| s.bg(c.selected))
                .child(icon("list-checks", 16., tone))
                .child(label(caption, ty::CONTROL_ACTION, tone).flex_1())
                .child(icon(
                    if open {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    14.,
                    c.sub,
                )),
            );
        if !open {
            return Some(panel);
        }
        let mut content = col()
            .id(("check-report", i))
            .max_h(px(190.))
            .overflow_y_scroll()
            .px(px(10.))
            .pb(px(8.))
            .gap(px(8.))
            .typography(ty::LIST_DETAIL);
        let report = &view["report"];
        if !view.s("error").is_empty() {
            let summary = check.clone();
            content = content
                .child(div().text_color(c.red).child(view.s("error").to_owned()))
                .child(button(
                    "retry",
                    tr("retry"),
                    false,
                    c,
                    cx,
                    move |a, w, cx| a.load_check(path.clone(), summary.clone(), w, cx),
                ));
        } else if report.is_null() {
            content = content.child(label(tr("loading"), ty::CONTROL, c.sub))
        } else {
            let first_result = &report["results"][0];
            if !first_result.s("reason").is_empty() {
                let message = first(
                    first_result.s("evidence"),
                    &check_text(first_result.s("reason")),
                )
                .to_owned();
                content = content.child(div().text_color(c.red).child(message));
            }
            for (j, item) in report["criteria"].items().iter().enumerate() {
                let result = &report["results"][j];
                let status = first(result.s("state"), report.s("state"));
                content = content.child(
                    col()
                        .flex_none()
                        .gap(px(3.))
                        .child(
                            row()
                                .items_start()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(item.s("description").to_owned()),
                                )
                                .child(
                                    label(check_text(status), ty::META, color(status, c))
                                        .flex_none(),
                                ),
                        )
                        .when(!result.s("state").is_empty(), |v| {
                            v.child(div().text_color(c.sub).child(SelectableFragments(vec![
                                result.s("evidence").to_owned().into(),
                            ])))
                        }),
                );
            }
        }
        panel = panel.child(content);
        let text = failures(report);
        if respond && !text.is_empty() {
            panel = panel.child(button(
                ("feedback", i),
                tr("criteriaFeedback").replace("{value}", &letter(i)),
                false,
                c,
                cx,
                move |a, w, cx| {
                    a.activate_entry(i, w, cx);
                    if let Some(ch) = a.chat.as_ref().filter(|ch| ch.id == root) {
                        ch.input.update(cx, |s, cx| {
                            let mut draft = s.value().to_string();
                            if !draft.is_empty() {
                                draft.push_str("\n\n")
                            }
                            draft.push_str(&text);
                            s.set_value(draft, w, cx);
                            s.focus(w, cx);
                        });
                        a.queries.remove(&key);
                    }
                },
            ));
        }
        Some(panel)
    }
}

#[cfg(test)]
mod tests {
    use super::{check_state, failures, matches_condition, qualified, route, tr, warning};
    use serde_json::json;
    #[test]
    fn warning_keeps_both_original_changes_and_stale_evidence() {
        let original = tr("raceChangesNotice");
        let stale = tr("criteriaStale");
        assert_eq!(warning(&json!({"changed":true})), original);
        assert_eq!(
            warning(&json!({"changed":true,"acceptance":"stale"})),
            stale
        );
        assert_eq!(
            warning(&json!({"changed":true,"acceptance":"stale","original_changed":true})),
            format!("{original} · {stale}")
        );
    }

    #[test]
    fn feedback_includes_only_unresolved_evidence_in_order() {
        let report = json!({"criteria":[{"description":"A"},{"description":"B"},{"description":"C"},{"description":"D"}],"results":[{"state":"failed","evidence":"one"},{"state":"passed"},{"state":"review","evidence":"three"}]});
        assert_eq!(failures(&report), "A\none\n\nC\nthree");
    }
    #[test]
    fn peer_reports_and_pending_filter_use_native_root() {
        let root = qualified("host", "r/a");
        assert_eq!(
            route(&qualified("host", "race"), &root),
            "hosts/host/races/race/checks/r%2Fa"
        );
        let plan = json!({"checks":{"r/a":{"state":"passed"}}});
        assert!(!matches_condition(1, check_state(&plan, &root)));
        assert!(matches_condition(2, check_state(&plan, "missing")));
        assert!(matches_condition(1, "review"));
    }
}
