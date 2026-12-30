use super::*;
use gpui_component::label::Label;
#[derive(Default)]
pub(super) struct History {
    pub previous: Option<(String, Pixels)>,
    pub query: String,
    pub target: String,
}

fn excerpt(text: &str, query: &str) -> StyledText {
    let Ok(re) = regex::RegexBuilder::new(&regex::escape(query))
        .case_insensitive(true)
        .build()
    else {
        return StyledText::new(text.to_string());
    };
    let Some(hit) = re.find(text) else {
        return StyledText::new(text.to_string());
    };
    let prefix = &text[..hit.start()];
    let content = if prefix.chars().count() > 24 {
        let start = prefix.char_indices().rev().nth(11).map_or(0, |v| v.0);
        format!("…{}", &text[start..])
    } else {
        text.to_string()
    };
    let snippet = content.chars().take(128).collect::<String>();
    let style = HighlightStyle {
        color: Some(rgb(0x302407).into()),
        background_color: Some(rgb(0xffed8a).into()),
        ..Default::default()
    };
    let ranges = re
        .find_iter(&snippet)
        .map(|m| (m.range(), style))
        .collect::<Vec<_>>();
    StyledText::new(snippet).with_highlights(ranges)
}
fn caption(e: &Value, detail: bool) -> String {
    if detail && e["data"].s("actor") == "bot" {
        return "Cala Bot".into();
    }
    if detail && e.yes("decision") {
        return tr("botYou");
    }
    tr(match e.s("kind") {
        "user" => "botYou",
        "project" => "newProject",
        "topic" => "createTopic",
        "rename" => "botRename",
        "archive" => "archived",
        "restore" => "restore",
        "started" => "botStarted",
        "completed" => "boardDone",
        "failed" => "botFailed",
        "interrupted" => "botInterrupted",
        "request.pending" => "boardNeedsYou",
        "request.answered" => "answered",
        "race" => "botDecision",
        "notice" if e["data"].s("status") == "done" => "boardDone",
        "notice" => "boardNeedsYou",
        "follow" => "botFollow",
        "message.steered" => "botSend",
        "session.agent_switched" => "agentLabel",
        "session.compact" => return "Session".into(),
        _ => return "Cala Bot".into(),
    })
}
fn metadata(e: &Value, detail: bool, c: Colors) -> Div {
    let actor = caption(e, detail);
    row()
        .gap(px(8.))
        .h(px(18.))
        .when(!detail, |v| {
            v.child(label(actor.clone(), ty::CONTROL, c.sub))
        })
        .when(!e.s("projectName").is_empty(), |v| {
            v.child(deliveries::project(e.s("projectName"), c))
        })
        .when(detail && !e.s("topicTitle").is_empty(), |v| {
            v.child(label(e.s("topicTitle").to_owned(), ty::CONTROL, c.sub))
        })
        .when(detail, |v| v.child(label(actor, ty::CONTROL, c.sub)))
        .child(label(stamp(e.n("at")), ty::CONTROL, c.sub))
}
impl Cala {
    pub(super) fn load_bot_record(&mut self, e: &Value, w: &mut Window, cx: &mut Cx) {
        if e.s("kind") == "notice" && w.is_visible() && w.is_window_active() {
            self.mark_bot_seen(vec![e.s("id").into()], w, cx)
        }
        if !e.s("flow").is_empty() {
            self.bot_query("operations", false, w, cx)
        }
    }
    fn watch_bot_topic(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(Detail::Entry(e)) = self.assistant.nav.stack.last() else {
            return;
        };
        let id = e.s("topic").to_owned();
        let enabled = !e.yes("watching");
        let route = routed(&owner(&id), "bot/watches");
        let body = json!({"enabled":enabled,"topic":native_id(&id)});
        self.mutate("POST", route, body, w, cx, move |a, _, w, cx| {
            if let Some(Detail::Entry(current)) = a.assistant.nav.stack.last_mut()
                && current.s("topic") == id
            {
                current["watching"] = json!(enabled)
            }
            a.refresh_bot(w, cx)
        });
    }
    pub(super) fn bot_record_detail(&self, e: &Value, _: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let questions = surface::interaction(e)["questions"].items();
        let mut details = col().gap(px(8.)).py(px(16.)).w_full();
        if questions.is_empty() {
            details = details.child(
                div()
                    .typography(ty::BOT_PROMPT)
                    .mb(px(10.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(Label::new(e.s("text").to_owned()).selectable(true)),
            );
            if !e["answer"].is_null() {
                details = details.child(
                    row()
                        .gap(px(8.))
                        .child(icon("circle-check", 16., c.done))
                        .child(label(surface::decision_text(e), ty::BODY, c.text)),
                )
            }
        }
        for (i, q) in questions.iter().enumerate() {
            let answer = e["answer"]["answers"]
                .items()
                .iter()
                .find(|v| v["question_id"] == q["id"]);
            details = details.child(
                div()
                    .typography(ty::BOT_PROMPT)
                    .mb(px(10.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(
                        Label::new(q.s("text").to_owned())
                            .id(("prompt", i))
                            .selectable(true),
                    ),
            );
            for option in q["options"].items() {
                let picked =
                    answer.is_some_and(|reply| reply["option_ids"].items().contains(&option["id"]));
                details = details.child(
                    row()
                        .gap(px(8.))
                        .child(
                            div()
                                .w(px(17.))
                                .when(picked, |v| v.child(icon("circle-check", 17., c.done))),
                        )
                        .child(
                            col()
                                .gap(px(4.))
                                .child(label(
                                    option.s("label").to_string(),
                                    ty::BODY,
                                    if picked { c.done } else { c.text },
                                ))
                                .when(!option.s("description").is_empty(), |v| {
                                    v.child(label(
                                        option.s("description").to_string(),
                                        ty::CONTROL,
                                        c.sub,
                                    ))
                                }),
                        ),
                )
            }
            if let Some(value) = answer.filter(|v| !v.s("text").is_empty() && !q.yes("secret")) {
                details = details.child(
                    row().gap(px(8.)).child(icon("check", 16., c.done)).child(
                        Label::new(value.s("text").to_string())
                            .id(("answer", i))
                            .selectable(true),
                    ),
                )
            }
        }
        let id = e.s("id").to_string();
        let key = id.clone();
        let title = surface::decision_title(e);
        let mut actions = row().gap(px(12.)).my(px(16.)).flex_wrap();
        if !e.s("flow").is_empty() || e.s("kind") == "notice" {
            actions = actions.child(
                bot_button(
                    "original",
                    "history",
                    "botOriginal",
                    false,
                    c,
                    cx,
                    move |a, w, cx| a.bot_locate(&key, w, cx),
                )
                .flex_1()
                .h(px(38.)),
            )
        }
        let mut body = col().child(metadata(e, true, c)).child(details).child(
            actions.child(
                bot_button(
                    "quote",
                    "reply",
                    "botQuote",
                    false,
                    c,
                    cx,
                    move |a, w, cx| a.quote_bot(&title, "", &id, w, cx),
                )
                .flex_1()
                .h(px(38.)),
            ),
        );
        if !e.s("project").is_empty() {
            let target = e.clone();
            body = body.child(bot_line(
                "source",
                "arrow-up-right",
                "botOpen",
                c,
                cx,
                move |a, w, cx| {
                    a.reveal_bot(&target, w, cx);
                },
            ))
        }
        if !e.s("topic").is_empty() {
            let watch = e.yes("watching");
            body = body.child(bot_line(
                "watch",
                if watch { "bell-off" } else { "bell" },
                if watch { "botUnwatch" } else { "botWatch" },
                c,
                cx,
                Self::watch_bot_topic,
            ))
        }
        let operations = self.results("operations");
        if !e.s("flow").is_empty() && !operations.is_empty() {
            body = body
                .child(separator(c))
                .child(label(tr("botOperations"), ty::TITLE, c.text));
            for (i, op) in operations.iter().enumerate() {
                let status = if op.n("status") > 0 {
                    op.n("status").to_string()
                } else {
                    tr("botUnconfirmed")
                };
                body = body.child(
                    col()
                        .gap(px(4.))
                        .py(px(5.))
                        .child(label(
                            first(op.s("reason"), op.s("method")).to_owned(),
                            ty::ACTION,
                            c.text,
                        ))
                        .child(
                            Label::new(format!("{} {} · {status}", op.s("method"), op.s("path")))
                                .id(("operation", i))
                                .text_size(ty::CONTROL.size())
                                .text_color(c.sub)
                                .selectable(true),
                        ),
                )
            }
            body = body.child(self.collect_end("operations", false, cx))
        }
        body
    }
    pub(super) fn recent_bot_entries(&self, key: &'static str, cx: &Cx) -> Option<Div> {
        let rows = self.results(key);
        if rows.is_empty() {
            return None;
        }
        let c = self.colors;
        let title = if key == "following" {
            "botFollow"
        } else {
            "botRecentDecisions"
        };
        let mut section = col()
            .flex_none()
            .mt(px(20.))
            .pt(px(16.))
            .border_t_1()
            .border_color(c.line)
            .child(label(tr(title), ty::BOT_SUBTITLE, c.text).mb(px(10.)));
        for entry in rows.iter().take(3) {
            let mut text = surface::decision_title(entry);
            if !entry["answer"].is_null() {
                let answer = surface::decision_text(entry);
                if !answer.is_empty() {
                    text.push_str(" · ");
                    text.push_str(&answer)
                }
            }
            let id = entry.s("id").to_owned();
            let glyph = if entry.yes("decision") {
                "bookmark-check"
            } else {
                "bell"
            };
            section = section.child(
                action(format!("recent-{key}-{id}"), cx, move |a, w, cx| {
                    if let Some(e) = a.results(key).iter().find(|e| e.s("id") == id) {
                        a.inspect_bot(Detail::Entry(e.clone()), w, cx);
                    }
                })
                .h(px(39.))
                .flex_none()
                .gap(px(10.))
                .rounded(px(9.))
                .hover(move |s| s.bg(c.selected))
                .role(gpui::Role::Button)
                .aria_label(text.clone())
                .child(icon(glyph, 16., c.sub))
                .child(label(text, ty::BODY, c.text).flex_1())
                .child(label(stamp(entry.n("at")), ty::CONTROL, c.sub).max_w(relative(0.48))),
            );
        }
        Some(section)
    }
    pub(super) fn bot_history(&self, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let query = self.assistant.find.text(cx);
        let lower = query.to_lowercase();
        let mut body = col().child(self.bot_search_box(w, cx).mb(px(8.)));
        let mut count = 0;
        for e in self.results("history").iter().filter(|e| {
            matches!(e.s("kind"), "user" | "ask" | "show")
                && (lower.is_empty() || e.s("text").to_lowercase().contains(&lower))
        }) {
            let id = e.s("id").to_owned();
            let detail = e.yes("decision") || e.s("flow").is_empty();
            let color = if self.assistant.feed.is_unread(&id) {
                c.accent
            } else {
                c.text
            };
            let mut lines = col().flex_1().gap(px(4.));
            if !query.is_empty() {
                lines = lines.child(
                    div()
                        .max_h(px(40.))
                        .overflow_hidden()
                        .line_height(ty::TEXT_ROW.leading())
                        .text_color(color)
                        .child(excerpt(e.s("text"), &query)),
                )
            } else {
                lines = lines.child(label(surface::decision_title(e), ty::FIELD_ACTION, color));
                if !e["answer"].is_null() {
                    lines = lines.child(label(surface::decision_text(e), ty::CONTROL, c.sub))
                }
            }
            body = body.child(
                action(format!("history-{id}"), cx, move |a, w, cx| {
                    if detail {
                        if let Some(e) = a.results("history").iter().find(|e| e.s("id") == id) {
                            a.inspect_bot(Detail::Entry(e.clone()), w, cx)
                        }
                    } else {
                        a.assistant.history.query = a.assistant.find.text(cx);
                        a.assistant.history.target = id.clone();
                        a.bot_locate(&id, w, cx)
                    }
                })
                .py(px(10.))
                .gap(px(12.))
                .rounded(px(9.))
                .hover(move |s| s.bg(c.selected))
                .child(icon(
                    if e["data"].s("schedule").is_empty() {
                        "history"
                    } else {
                        "calendar-clock"
                    },
                    16.,
                    c.sub,
                ))
                .child(lines.child(metadata(e, false, c)))
                .child(icon("chevron-right", 14., c.sub)),
            );
            count += 1;
        }
        body.child(self.collect_end("history", count == 0, cx))
    }
}
