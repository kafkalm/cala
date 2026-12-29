//! Message snapshots and sent quotes. Only resolve the full message on click.
use super::Draft;
use crate::*;
use session::Chat;
use transcript::{Message, Role};

fn snapshot(task: &Value, topic: &Value, m: &Message, selection: Option<&str>) -> Draft {
    let excerpt = selection.map(str::trim).filter(|s| !s.is_empty());
    let text = match excerpt {
        Some(text) => text.to_owned(),
        None if m.text.trim().is_empty() => m
            .references
            .iter()
            .map(|r| r.s("text"))
            .collect::<Vec<_>>()
            .join("\n\n"),
        None => m.text.trim().to_owned(),
    };
    let mut reference = json!({
        "source_task_id": forms::native_id(task.s("id")),
        "source_topic_id": forms::native_id(task.s("topic_id")),
        "source_event_id": m.source,
        "source_title": first(task.s("title"),topic.s("title")),
        "source_topic_title": topic.s("title"),
        "source_role": if m.role == Role::User {"user"} else {"assistant"},
        "excerpt": excerpt.is_some(),
        "text": text,
    });
    let host = owner(task.s("id"));
    if !host.is_empty() {
        reference["source_host_id"] = json!(host);
    }
    let uploads = m
        .attachments
        .iter()
        .filter(|_| excerpt.is_none())
        .filter_map(|path| transcript::attachment_parts(path))
        .map(|(id, name)| json!({"id":id,"name":name}))
        .collect();
    Draft {
        reference,
        uploads,
        ..Default::default()
    }
}

fn reference_task<'a>(board: &'a Board, session: &str, reference: &Value) -> Option<&'a str> {
    // A quote made locally on another device has no explicit host. Look
    // relative to this session first, then try the unqualified local task.
    let raw = reference.s("source_task_id");
    let host = reference["source_host_id"]
        .as_str()
        .map_or_else(|| owner(session), str::to_owned);
    let qualified = forms::qualified(&host, raw);
    let task = board.task(&qualified);
    let task = if task.is_null() {
        board.task(raw)
    } else {
        task
    };
    let topic = board.topic(task.s("topic_id"));
    (!topic.is_null() && topic.s("status") != "archived").then(|| task.s("id"))
}

fn long_quote(text: &str) -> bool {
    let text = text.trim();
    text.lines().nth(2).is_some() || text.encode_utf16().nth(110).is_some()
}

fn message_source<'a>(board: &'a Board, id: &str, parent: bool) -> &'a Value {
    let task = board.task(id);
    if !parent {
        return task;
    }
    let parent_id = forms::qualified(&owner(id), &forms::native_id(task.s("fork_from")));
    board.task(&parent_id)
}

impl Message {
    fn carries_receipt(&self, event: i64) -> bool {
        // Completion may move a streamed commentary into the final answer's
        // disclosure. Show its receipt on the visible answer.
        self.event == event
            || self.receipt_event() == event
            || self
                .steps
                .iter()
                .any(|step| step.role == Role::Agent && step.event == event)
    }
}
impl Chat {
    pub(crate) fn message_receipt(&self, m: &Message) -> Option<i64> {
        let event = self.forward_receipt.as_ref()?.event;
        m.carries_receipt(event).then_some(event)
    }
}

impl Cala {
    pub(crate) fn forward_message(
        &mut self,
        id: &str,
        i: usize,
        event: i64,
        selection: Option<&str>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(ch) = self.entry(id) else { return };
        let Some(m) = ch
            .history_from(i)
            .and_then(|rows| rows.first())
            .filter(|m| m.event == event)
        else {
            return;
        };
        let task = message_source(&self.board, id, i < ch.prefix());
        let draft = snapshot(task, self.board.topic(task.s("topic_id")), m, selection);
        self.open_forward(id.to_owned(), event, draft, w, cx);
    }

    pub(crate) fn sent_quotes(&self, ch: &Chat, m: &Message, i: usize, cx: &Cx) -> Div {
        let c = self.colors;
        let mut quotes = col()
            .max_w_full()
            .gap(px(8.))
            .when(!m.text.is_empty(), |v| v.mb(px(8.)));
        for (index, reference) in m.references.iter().enumerate() {
            let key = (m.event, index);
            let expanded = ch.expanded_quotes.contains(&key);
            let title = first(
                reference.s("source_title"),
                reference.s("source_topic_title"),
            );
            let title = tr("quotedFrom").replace("{title}", first(title, &tr("chatSession")));
            let field = ch.input.entity_id();
            let source_label = row()
                .min_w_0()
                .gap(px(4.))
                .child(icon("forward", 13., c.accent))
                .child(
                    label(title, 11., c.accent)
                        .min_w_0()
                        .font_weight(FontWeight::MEDIUM),
                );
            let source = if let Some(id) = reference_task(&self.board, &ch.id, reference) {
                let id = id.to_owned();
                let event = reference.n("source_event_id");
                action(("quote-source", index), cx, move |a, w, cx| {
                    a.follow_reference(&id, event, w, cx)
                })
                .tool_label(tr("openSourceSession"))
                .min_w_0()
                .px(px(4.))
                .py(px(2.))
                .mx(px(-4.))
                .my(px(-2.))
                .rounded(px(6.))
                .hover(move |v| v.bg(c.selected))
                .child(source_label.child(icon("arrow-up-right", 13., c.accent)))
                .into_any_element()
            } else {
                source_label.into_any_element()
            };
            let text = reference.s("text");
            let header = row()
                .justify_between()
                .gap(px(8.))
                .mb(px(4.))
                .child(source)
                .when(long_quote(text), |v| {
                    v.child(
                        tool_sized(
                            ("quote-toggle", index),
                            if expanded {
                                "chevron-up"
                            } else {
                                "chevron-down"
                            },
                            14.,
                            c,
                            cx,
                            move |a, _, _| {
                                let Some(ch) = a.chat_by_field(field) else {
                                    return;
                                };
                                ch.list.pause_following_tail();
                                if !ch.expanded_quotes.insert(key) {
                                    ch.expanded_quotes.remove(&key);
                                }
                                ch.list.remeasure_items(i..i + 1);
                            },
                        )
                        .size(px(24.))
                        .tool_label(tr(if expanded {
                            "collapseQuote"
                        } else {
                            "expandQuote"
                        })),
                    )
                });
            let shown = if expanded {
                text.to_owned()
            } else {
                text.lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            let body = div()
                .id(("quote-body", index))
                .min_w_0()
                .whitespace_normal()
                .when(expanded, |v| v.max_h(px(280.)).overflow_y_scroll())
                .when(!expanded, |v| v.max_h(px(34.8)).overflow_hidden())
                .child(
                    gpui_component::label::Label::new(shown)
                        .selectable(true)
                        .text_size(px(12.))
                        .line_height(px(17.4))
                        .text_color(c.sub)
                        .when(!expanded, |v| v.line_clamp(2)),
                );
            quotes = quotes.child(
                col()
                    .relative()
                    .py(px(8.))
                    .pl(px(12.))
                    .pr(px(10.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(c.seam)
                    .bg(c.card)
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top(px(8.))
                            .bottom(px(8.))
                            .w(px(3.))
                            .rounded_r(px(3.))
                            .bg(c.info),
                    )
                    .child(header)
                    .child(body),
            );
        }
        quotes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;

    #[test]
    fn source_link_uses_the_execution_host_then_local_and_ignores_archived_tasks() {
        let remote = forms::qualified("mini", "same");
        let board = Board::index(json!({
            "topics":[{"id":"live"},{"id":"archived","status":"archived"}],
            "tasks":[{"id":remote,"topic_id":"live"},{"id":"same","topic_id":"live"},
                     {"id":"local","topic_id":"live"},{"id":"closed","topic_id":"archived"}]
        }));
        let lookup = |id: &str| reference_task(&board, &remote, &json!({"source_task_id":id}));
        assert_eq!(lookup("same"), Some(remote.as_str()));
        assert_eq!(lookup("local"), Some("local"));
        assert_eq!(lookup("closed"), None);
        assert_eq!(lookup("gone"), None);
        assert_eq!(
            reference_task(
                &board,
                "local",
                &json!({"source_task_id":"same","source_host_id":"mini"})
            ),
            Some(remote.as_str())
        );
    }

    #[test]
    fn forward_uses_native_source_and_only_reuses_whole_message_uploads() {
        let task = json!({"id":forms::qualified("remote","task"),"topic_id":forms::qualified("remote","topic")});
        let topic = json!({"title":"Topic"});
        let hash = "f".repeat(64);
        let mut m = Message::side(0, Role::User, " text ", "");
        m.event = 9;
        m.source = 6;
        m.attachments = vec![
            format!(r"C:\attachments\{hash}\photo.png"),
            "/tmp/no".into(),
        ];
        let draft = snapshot(&task, &topic, &m, None);
        assert_eq!(
            draft.reference,
            json!({"source_task_id":"task","source_topic_id":"topic","source_host_id":"remote","source_event_id":6,"source_title":"Topic","source_topic_title":"Topic","source_role":"user","excerpt":false,"text":"text"})
        );
        assert_eq!(draft.uploads, [json!({"id":hash,"name":"photo.png"})]);
        let part = snapshot(&task, &topic, &m, Some("  ex "));
        assert_eq!(part.reference["excerpt"], true);
        assert_eq!(part.reference["text"], "ex");
        assert!(part.uploads.is_empty());
    }

    #[test]
    fn fork_history_uses_the_parent_on_the_viewing_host() {
        let child = forms::qualified("mac", "child");
        let parent = forms::qualified("mac", "parent");
        let topic = forms::qualified("mac", "topic");
        let board = Board::index(json!({"tasks":[
            {"id":child,"topic_id":topic,"fork_from":"parent","title":"Child"},
            {"id":parent,"topic_id":topic,"title":"Parent"},
            {"id":"parent","title":"Local"}
        ]}));
        let source = message_source(&board, &child, true);
        let mut m = Message::side(0, Role::Agent, "Original", "");
        m.source = 18;
        let draft = snapshot(source, &json!({"title":"Topic"}), &m, Some("Orig"));
        assert_eq!(draft.reference["source_task_id"], "parent");
        assert_eq!(draft.reference["source_host_id"], "mac");
        assert_eq!(draft.reference["source_title"], "Parent");
        assert_eq!(draft.reference["source_event_id"], 18);
        assert_eq!(message_source(&board, &child, false).s("id"), child);
    }
    #[test]
    fn folded_commentary_receipt_stays_on_the_visible_reply() {
        let mut t = transcript::Transcript::default();
        t.apply(&transcript::EventPage::from(json!({"events":[
            {"id":1,"kind":"started","payload":{"prompt":"go"}},
            {"id":2,"kind":"agent.frame","payload":{"method":"item/agentMessage/delta","params":{"itemId":"a","delta":"thinking"}}},
            {"id":3,"kind":"agent.frame","payload":{"method":"item/agentMessage/delta","params":{"itemId":"b","delta":"done"}}},
            {"id":4,"kind":"completed","payload":{"summary":"done"}}
        ]})));
        let answer = t.rows.last().unwrap();
        assert!(answer.carries_receipt(2));
        assert!(answer.carries_receipt(3));
        assert!(answer.carries_receipt(4));
        assert!(!answer.carries_receipt(1));
    }
    #[test]
    fn quote_snapshots_and_disclosure_thresholds() {
        let mut m = Message::side(0, Role::User, "", "");
        m.references = vec![json!({"text":"one"}), json!({"text":"two"})];
        let draft = snapshot(
            &json!({"id":"task","topic_id":"topic"}),
            &json!({}),
            &m,
            None,
        );
        assert!(draft.reference.get("source_host_id").is_none());
        assert_eq!(draft.reference["text"], "one\n\ntwo");
        assert!(long_quote("一\n二\n三"));
        assert!(!long_quote(&"🦀".repeat(55)));
        assert!(long_quote(&"🦀".repeat(56)));
    }
}
