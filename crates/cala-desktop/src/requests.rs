//! Core questions, approvals and non-blocking Codex questions share one
//! in-transcript surface. Only Core-issued identifiers go back to the adapter.
use super::*;
use gpui_component::{label::Label, scroll::ScrollableElement};

#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Draft {
    text: HashMap<String, String>,
    options: HashMap<String, HashSet<String>>,
}
#[derive(Clone, Copy)]
pub(crate) enum Slot {
    Session(usize),
    Bot(usize),
}
struct Confirmation {
    status: String,
    text: String,
}
pub(crate) struct Request {
    focus: FocusHandle,
    confirmed: Option<Confirmation>,
    pub(crate) id: String,
    turn: String,
    interaction: Value,
    fields: HashMap<String, Entity<InputState>>,
    choices: HashMap<String, HashSet<String>>,
    actions: Vec<FocusHandle>,
    pub(crate) submitted: Option<String>,
    expanded: bool,
    picker: Option<String>,
    error: String,
}
fn caption(label: &str) -> String {
    let prefix = label.split(" · ").next().unwrap_or(label);
    let key = match prefix {
        "Allow once" => "approvalOnce",
        "Allow for this turn" => "approvalTurn",
        "Allow for session" => "approvalSession",
        "Decline" | "Deny" => "approvalDecline",
        "Always allow" => "approvalAlways",
        "Always deny" => "approvalNever",
        "Cancel" => "cancelEdit",
        _ => return label.into(),
    };
    tr(key) + &label[prefix.len()..]
}
fn decision<'a>(q: &'a Value, action: &'a Value) -> &'a str {
    let id = action.s("id");
    if let Some(option) = id.strip_prefix("option:")
        && let Some(o) = q["detail"]["options"]
            .items()
            .iter()
            .find(|v| v.s("optionId") == option)
    {
        return match o.s("kind") {
            "allow_once" => "accept",
            "reject_once" => "decline",
            s => s,
        };
    }
    first(action.s("effect"), id)
}
fn actions(q: &Value) -> impl Iterator<Item = &Value> {
    let all = q["actions"].items();
    let extra = q["detail"].get("serverName").is_none()
        && !q["detail"]["availableDecisions"].is_array()
        && all.iter().any(|a| decision(q, a) == "decline");
    all.iter()
        .filter(move |a| !(extra && a.s("id") == "cancel"))
}
pub(crate) fn receipt(q: &Value, reply: &Value) -> (&'static str, String) {
    if q.s("kind") == "approval"
        && let Some(action) = q["actions"]
            .items()
            .iter()
            .find(|a| a.s("id") == reply.s("action_id"))
    {
        let name = match decision(q, action) {
            "cancel" => "cancelled",
            "decline" | "deny" | "reject_always" => "declined",
            "accept" | "acceptForSession" | "allow_always" | "allow" => "allowed",
            _ => "answered",
        };
        return (name, caption(action.s("label")));
    }
    let questions = q["questions"].items();
    if questions.iter().any(|item| item.yes("secret")) {
        return ("answered", String::new());
    }
    let text = reply["answers"]
        .items()
        .iter()
        .filter_map(|r| {
            let item = questions
                .iter()
                .find(|item| item["id"] == r["question_id"])?;
            let parts = r["option_ids"].items().iter().filter_map(|id| {
                item["options"]
                    .items()
                    .iter()
                    .find(|o| o["id"] == *id)
                    .map(|o| o.s("label"))
            });
            Some(
                parts
                    .chain(r["text"].as_str())
                    .filter(|x| !x.is_empty())
                    .collect::<Vec<_>>()
                    .join(", "),
            )
        })
        .collect::<Vec<_>>()
        .join(" · ");
    ("answered", text)
}
fn summary(d: &Value) -> (String, String) {
    let net = &d["networkApprovalContext"];
    let input = if d["input"].is_object() {
        &d["input"]
    } else {
        &d["toolCall"]["rawInput"]
    };
    let command = first(d.s("command"), input.s("command"));
    let access = d["permissions"]["network"].yes("enabled");
    let title = if !d.s("reason").trim().is_empty() {
        d.s("reason").to_owned()
    } else if !command.is_empty() {
        tr("approvalCommand")
    } else if access {
        tr("networkAccess")
    } else {
        String::new()
    };
    let mut lines = Vec::new();
    let mut line = |text: &str| {
        if !text.trim().is_empty() && !lines.iter().any(|s| s == text) {
            lines.push(text.to_owned())
        }
    };
    line(d.as_str().unwrap_or_default());
    if !net.s("host").is_empty() {
        line(
            &[net.s("protocol"), net.s("host")]
                .into_iter()
                .filter(|v| !v.is_empty())
                .collect::<Vec<_>>()
                .join(" · "),
        )
    }
    for value in [
        d["toolCall"].s("title"),
        d.s("serverName"),
        d.s("tool_name"),
        command,
        input.s("file_path"),
        d.s("grantRoot"),
    ] {
        line(value)
    }
    let params = &d["tool_params_display"];
    if let Some(text) = params.as_str() {
        line(text)
    } else if !params.is_null() {
        line(&serde_json::to_string_pretty(params).unwrap_or_default())
    }
    if access && title != tr("networkAccess") {
        line(&tr("networkAccess"))
    }
    for p in [&d["permissions"]["fileSystem"], &d["additionalPermissions"]] {
        if !p.is_null() {
            line(&serde_json::to_string_pretty(p).unwrap_or_default())
        }
    }
    (title, lines.join("\n"))
}
fn asynchronous(event: i64, p: &Value) -> Value {
    let questions=p["questions"].items().iter().enumerate().map(|(i,q)|{
        let opts=q["options"].items().iter().enumerate().map(|(index,label)|json!({"id":index.to_string(),"label":label})).collect::<Vec<_>>();
        json!({"id":i.to_string(),"text":q["title"],"allow_text":true,"mode":if opts.is_empty(){"text"}else{"single"},"options":opts})
    }).collect::<Vec<_>>();
    json!({"id":format!("message-{event}"),"turn":p["turn"],"interaction":{"kind":"question","blocking":false,"questions":questions}})
}
impl Request {
    pub fn is_async(&self, event: i64) -> bool {
        !self.turn.is_empty() && self.id == format!("message-{event}")
    }
    pub(crate) fn new(v: &Value, initial: Draft, w: &mut Window, cx: &mut Cx) -> Self {
        let id = v.s("id").to_owned();
        let interaction = v["interaction"].clone();
        let mut fields = HashMap::new();
        for item in interaction["questions"].items() {
            if !item.yes("allow_text") && item.s("mode") != "text" {
                continue;
            }
            let qid = item.s("id").to_owned();
            let single = item.s("mode") == "single";
            let placeholder = if item["options"].items().is_empty() {
                String::new()
            } else {
                tr("other")
            };
            let value = initial
                .text
                .get(&qid)
                .filter(|_| !item.yes("secret"))
                .cloned()
                .unwrap_or_default();
            let field = cx.new(|cx| {
                InputState::new(w, cx)
                    .masked(item.yes("secret"))
                    .placeholder(placeholder)
                    .default_value(value)
            });
            let key = id.clone();
            let text_id = qid.clone();
            cx.subscribe_in(&field, w, move |a, field, event, w, cx| {
                let slot = if let Some(i) = a.assistant.forms.items.iter().position(|s| s.id == key)
                {
                    Slot::Bot(i)
                } else if let Some(i) = a
                    .chat
                    .as_ref()
                    .and_then(|ch| ch.requests.iter().position(|s| s.id == key))
                {
                    Slot::Session(i)
                } else {
                    return;
                };
                match event {
                    InputEvent::Change => {
                        if single && !field.read(cx).value().is_empty() {
                            a.change_question(slot, |q| {
                                q.choices.remove(&text_id);
                            });
                        }
                        cx.notify()
                    }
                    InputEvent::PressEnter { .. } if !field.read(cx).is_composing() => {
                        a.send_response(slot, None, w, cx)
                    }
                    _ => (),
                }
            })
            .detach();
            fields.insert(qid, field);
        }
        let actions = actions(&interaction)
            .map(|_| cx.focus_handle().tab_stop(true))
            .collect();
        Self {
            focus: cx.focus_handle(),
            confirmed: None,
            id,
            interaction,
            fields,
            choices: initial.options,
            actions,
            turn: v.s("turn").into(),
            expanded: false,
            picker: None,
            error: String::new(),
            submitted: None,
        }
    }
    pub(crate) fn pending(&self) -> bool {
        self.confirmed.is_none()
    }
    pub(crate) fn closed(&self) -> bool {
        self.confirmed
            .as_ref()
            .is_some_and(|r| r.status == "unavailable")
    }
    fn confirm(&mut self, status: String, text: String) {
        self.confirmed = Some(Confirmation { status, text });
        self.fields.clear();
        self.actions.clear();
        self.interaction = Value::Null;
        self.choices.clear();
        self.submitted = None;
    }
    fn focus(&self, w: &mut Window, cx: &mut Cx) {
        if let Some(f) = self.interaction["questions"]
            .items()
            .iter()
            .find_map(|q| self.fields.get(q.s("id")))
        {
            f.update(cx, |s, cx| s.focus(w, cx))
        } else {
            // Focus the form itself. Landing on the first grant would make a stray
            // Enter approve it before a user has chosen a decision.
            self.focus.focus(w, cx)
        }
    }
    fn draft(&self, cx: &App) -> Draft {
        let mut d = Draft::default();
        for q in self.interaction["questions"]
            .items()
            .iter()
            .filter(|q| !q.yes("secret"))
        {
            let id = q.s("id");
            if let Some(field) = self.fields.get(id) {
                let text = field.read(cx).value();
                if !text.is_empty() {
                    d.text.insert(id.into(), text.into());
                }
            }
            if let Some(values) = self.choices.get(id) {
                d.options.insert(id.into(), values.clone());
            }
        }
        d
    }
    pub(crate) fn answers(&self, cx: &App) -> Option<Value> {
        let mut list = Vec::new();
        for question in self.interaction["questions"].items() {
            let id = question.s("id");
            let text = self
                .fields
                .get(id)
                .map(|f| f.read(cx).value().to_string())
                .unwrap_or_default();
            let selected = question["options"]
                .items()
                .iter()
                .map(|o| o.s("id"))
                .filter(|opt| self.choices.get(id).is_some_and(|set| set.contains(*opt)))
                .collect::<Vec<_>>();
            if selected.is_empty() && text.trim().is_empty() {
                return None;
            }
            let mut row = json!({"question_id":id});
            if !text.trim().is_empty() {
                row["text"] = json!(text)
            }
            if !selected.is_empty() {
                row["option_ids"] = json!(selected)
            }
            list.push(row)
        }
        (!list.is_empty()).then(|| json!({"kind":"question","answers":list}))
    }
    fn pick(&mut self, qid: &str, id: &str, multiple: bool, w: &mut Window, cx: &mut Cx) {
        if !multiple && let Some(f) = self.fields.get(qid) {
            f.update(cx, |s, cx| s.set_value("", w, cx))
        }
        let set = self.choices.entry(qid.into()).or_default();
        if !multiple {
            set.clear()
        }
        if !set.insert(id.into()) && multiple {
            set.remove(id);
        }
        self.picker = None;
    }
}
// Core can return an 'answering' snapshot before the reply has been persisted.
// The form is no longer actionable, but a local submission is still in flight.
fn confirmation(id: &str, submitting: bool, rows: &[transcript::Message]) -> Option<Confirmation> {
    if let Some(r) = rows
        .iter()
        .rev()
        .find(|r| r.reply_to.as_deref() == Some(id))
    {
        return Some(Confirmation {
            status: r.status.clone(),
            text: r.text.clone(),
        });
    }
    (!submitting).then(|| Confirmation {
        status: "unavailable".into(),
        text: String::new(),
    })
}

impl session::Chat {
    pub(super) fn pending_requests(&self) -> usize {
        self.requests.iter().filter(|q| q.pending()).count()
    }
    // A request seen in this open session turns into a receipt in its
    // original slot. Reopening the session renders the historical event.
    pub(super) fn live_receipt(&self, m: &transcript::Message) -> bool {
        m.reply_to
            .as_deref()
            .is_some_and(|id| self.requests.iter().any(|q| q.id == id))
    }
    fn focus_response(&self, id: &str, w: &mut Window, cx: &mut Cx) {
        if let Some(next) = self
            .requests
            .iter()
            .find(|q| q.pending())
            .or_else(|| self.requests.iter().find(|q| q.id == id))
        {
            next.focus(w, cx)
        }
    }
    pub(crate) fn requests_changed(
        &mut self,
        page: &Value,
        changed: usize,
        prefs: &mut Preferences,
        focus: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let mut incoming = Vec::new();
        if !self.later {
            if !self.transcript.ended
                && let Some(m) = self
                    .transcript
                    .rows
                    .iter()
                    .rev()
                    .take_while(|m| m.role != transcript::Role::User)
                    .find(|m| m.question.is_some())
            {
                incoming.push(asynchronous(m.event, m.question.as_ref().unwrap()))
            }
            incoming.extend(
                page["requests"]
                    .items()
                    .iter()
                    .filter(|q| q.s("status") == "pending")
                    .cloned(),
            );
        }
        // A reply from another device can also arrive a page after its form
        // disappeared. Only inspect rows updated by this page.
        let start = self.prefix() + self.transcript.rows.len();
        for (i, q) in self.requests.iter_mut().enumerate() {
            if q.closed()
                && let Some(done) = confirmation(&q.id, true, &self.transcript.rows[changed..])
            {
                q.confirmed = Some(done);
                self.list.remeasure_items(start + i..start + i + 1);
                cx.notify();
            }
        }
        let pending = self.requests.iter().filter(|r| r.pending());
        if incoming.len() == pending.clone().count()
            && incoming
                .iter()
                .zip(pending)
                .all(|(v, q)| v.s("id") == q.id && v["interaction"] == q.interaction)
        {
            return;
        }
        let existing = self.requests.len();
        let mut completed = None;
        for mut q in std::mem::take(&mut self.requests) {
            if let Some(i) = incoming.iter().position(|v| v.s("id") == q.id) {
                let v = incoming.remove(i);
                if q.pending() && q.interaction != v["interaction"] {
                    q = Request::new(&v, Default::default(), w, cx)
                }
            } else if q.pending() {
                if !q.turn.is_empty() {
                    continue;
                }
                let Some(outcome) =
                    confirmation(&q.id, q.submitted.is_some(), &self.transcript.rows)
                else {
                    self.requests.push(q);
                    continue;
                };
                if q.submitted.is_some() {
                    completed = Some(q.id.clone())
                }
                q.confirm(outcome.status, outcome.text);
                prefs.answers.remove(&format!("{}:{}", self.id, q.id));
            }
            self.requests.push(q)
        }
        for v in incoming {
            self.requests.push(Request::new(
                &v,
                // A comparison can preload another session without ever activating
                // its editor. Reading that session must not consume its answer.
                prefs
                    .answers
                    .get(&format!("{}:{}", self.id, v.s("id")))
                    .cloned()
                    .unwrap_or_default(),
                w,
                cx,
            ))
        }
        let pinned = self.list.is_following_tail();
        self.list
            .splice(start..start + existing, self.requests.len());
        if start > 0 {
            self.list.remeasure_items(start - 1..start)
        }
        if pinned {
            self.list.scroll_to_end();
            if !focus {
                cx.notify();
                return;
            }
            if let Some(id) = self.target_request.take()
                && let Some(index) = self.requests.iter().position(|q| q.id == id)
            {
                self.list.scroll_to_reveal_item(start + index);
                self.requests[index].focus(w, cx)
            } else if let Some(id) = completed {
                self.focus_response(&id, w, cx)
            } else if let Some(first) = self.requests.iter().find(|q| q.pending()) {
                if self.input.read(cx).value().is_empty() && !self.find.open {
                    first.focus(w, cx)
                }
            } else if !self.find.open {
                self.input.update(cx, |s, cx| s.focus(w, cx))
            }
        }
        cx.notify()
    }
    fn measure_requests(&self) {
        let start = self.prefix() + self.transcript.rows.len();
        self.list
            .remeasure_items(start..start + self.requests.len())
    }
}
impl Cala {
    pub(crate) fn collect_answers(&mut self, cx: &App) {
        if let Some(ch) = &self.chat {
            for q in ch.requests.iter().filter(|r| r.pending()) {
                let key = format!("{}:{}", ch.id, q.id);
                let d = q.draft(cx);
                self.prefs.answers.remove(&key);
                if !d.text.is_empty() || !d.options.is_empty() {
                    self.prefs.answers.insert(key, d);
                }
            }
        }
    }
    fn question(&self, slot: Slot) -> Option<&Request> {
        match slot {
            Slot::Session(i) => self.chat.as_ref()?.requests.get(i),
            Slot::Bot(i) => self.assistant.forms.items.get(i),
        }
    }
    fn change_question(&mut self, slot: Slot, change: impl FnOnce(&mut Request)) {
        match slot {
            Slot::Session(i) => {
                if let Some(ch) = &mut self.chat
                    && let Some(q) = ch.requests.get_mut(i)
                {
                    change(q);
                    ch.measure_requests();
                }
            }
            Slot::Bot(i) => {
                if let Some(q) = self.assistant.forms.items.get_mut(i) {
                    change(q);
                    self.measure_bot_request(i);
                }
            }
        }
    }
    fn send_response(&mut self, slot: Slot, decision: Option<&str>, w: &mut Window, cx: &mut Cx) {
        let i = match slot {
            Slot::Session(i) => i,
            Slot::Bot(i) => return self.bot_respond(i, decision, false, w, cx),
        };
        let Some(ch) = self.chat.as_mut() else { return };
        let Some(q) = ch
            .requests
            .get_mut(i)
            .filter(|q| q.pending() && q.submitted.is_none())
        else {
            return;
        };
        let reply = if let Some(action) = decision {
            json!({"kind":"approval","action_id":action})
        } else if let Some(value) = q.answers(cx) {
            value
        } else {
            return;
        };
        let confirmation = q.turn.is_empty().then(|| receipt(&q.interaction, &reply));
        let (path, body) = if q.turn.is_empty() {
            (
                format!("requests/{}/respond", enc(&q.id)),
                json!({"response":reply}),
            )
        } else {
            (
                "steer".into(),
                json!({"expected_turn_id":q.turn,"prompt":receipt(&q.interaction,&reply).1,"attachments":[]}),
            )
        };
        let id = q.id.clone();
        let task = ch.id.clone();
        let uri = resource("tasks", &task, &path);
        q.error.clear();
        q.submitted = Some(decision.unwrap_or("submit").to_owned());
        cx.notify();
        self.job(
            w,
            cx,
            move |api| api.request("POST", &uri, body),
            move |a, r, w, cx| {
                if r.is_ok() {
                    a.prefs.answers.remove(&format!("{task}:{id}"));
                    a.prefs.save();
                }
                let focus = a.chat.as_ref().is_some_and(|ch| {
                    ch.id == task
                        && !ch.find.open
                        && !ch.input.read(cx).focus_handle(cx).is_focused(w)
                });
                if let Some(ch) = a.chat_mut(&task) {
                    if let Some(q) = ch.requests.iter_mut().find(|v| v.id == id && v.pending()) {
                        if let Err(e) = r {
                            q.error = e.to_string();
                            q.submitted = None;
                            ch.measure_requests();
                        } else if let Some((status, text)) = confirmation {
                            q.confirm(status.into(), text);
                            ch.measure_requests();
                            if focus {
                                ch.focus_response(&id, w, cx)
                            }
                        }
                    }
                    a.poll_session(w, cx)
                }
                a.poll_board(true, w, cx);
                cx.notify()
            },
        )
    }
}

// In a pre-wrapped JSON value Chromium breaks at spaces and hyphens but
// does not break a path at every slash. If a component is longer than
// the entire row it can wrap anywhere. Keep byte ranges intact for copy.
fn path_parts(key: &str, mut path: &str, columns: usize) -> Vec<SharedString> {
    use unicode_segmentation::UnicodeSegmentation as _;
    use unicode_width::UnicodeWidthStr as _;
    let mut parts = vec![key.to_owned().into()];
    while !path.is_empty() {
        let mut used = 0;
        let mut end = path.len();
        for (at, cluster) in path.grapheme_indices(true) {
            used += cluster.width();
            if used > columns && at > 0 {
                end = path[..at].rfind([' ', '-']).map_or(at, |i| i + 1);
                break;
            }
        }
        parts.push(path[..end].to_owned().into());
        path = &path[end..];
    }
    parts
}

fn json_source(text: String, color: Hsla, w: &Window, width: f32) -> Div {
    let mut run = w.text_style().to_run(1);
    run.font = font(MONO);
    let cell = w
        .text_system()
        .shape_line("0".into(), px(12.), &[run], None)
        .width;
    let columns = (width / f32::from(cell)) as usize;
    // Keep ordinary JSON as one selectable block. Only isolate paths
    // that could break before a slash inside a property value.
    let mut block = col()
        .w_full()
        .min_w_0()
        .text_size(px(12.))
        .line_height(px(20.4))
        .text_color(color)
        .font_weight(FontWeight::NORMAL);
    let mut lines = text.lines().enumerate().peekable();
    while let Some((index, line)) = lines.next() {
        const PATH: &str = "\": \"/";
        let element = div().id(("property", index)).w_full().min_w_0();
        let row = if let Some(at) = line.find(PATH) {
            let (key, value) = line.split_at(at + 3);
            element
                .role(gpui::Role::Label)
                .aria_value(line.to_owned())
                .child(SelectableFragments(path_parts(key, value, columns)))
        } else {
            let mut group = line.to_owned();
            while let Some((_, next)) = lines.next_if(|(_, next)| !next.contains(PATH)) {
                group.push('\n');
                group.push_str(next);
            }
            element.child(plain(group, color))
        };
        block = block.child(row);
    }
    block
}
fn plain(text: String, color: Hsla) -> Label {
    Label::new(text)
        .text_size(px(12.))
        .line_height(px(20.4))
        .text_color(color)
        .font_weight(FontWeight::NORMAL)
        .selectable(true)
}

fn details(cx: &App, text: String, c: Colors, source: Option<(&Window, f32)>) -> impl IntoElement {
    // The pre uses the standard system gutter inside the thin chat scrollbar.
    let gutter = if cfg!(target_os = "macos") && !cx.should_auto_hide_scrollbars() {
        15.
    } else {
        scrollbar_gutter(cx)
    };
    let body = if let Some((w, width)) = source {
        json_source(text, c.sub, w, width - 24. - gutter).into_any_element()
    } else {
        plain(text, c.text).into_any_element()
    };
    col()
        .bg(c.bg)
        .px(px(12.))
        .when(source.is_some(), |s| s.pr(px(12. + gutter)))
        .py(px(8.))
        .rounded(px(8.))
        .max_h(px(260.))
        .font_family(MONO)
        .child(body)
        .overflow_y_scrollbar()
        .id(if source.is_some() {
            "original"
        } else {
            "detail-text"
        })
}
impl Cala {
    pub(crate) fn request_row(
        &self,
        index: usize,
        req: &Request,
        width: f32,
        w: &Window,
        cx: &Cx,
    ) -> Div {
        if let Some(done) = &req.confirmed {
            let inset = if self.chat.as_ref().is_some_and(|ch| ch.full) {
                16.
            } else {
                20.
            };
            let status = &done.status;
            let text = tr(if status == "unavailable" {
                "requestClosed"
            } else {
                status
            });
            let card = self
                .receipt_card(status, text, &done.text, false)
                .font_weight(FontWeight::NORMAL)
                .w_full();
            return col()
                .w_full()
                .px(px(inset))
                .pt(px(if index == 0 { 24. } else { 0. }))
                .pb(px(20.))
                .child(
                    div()
                        .id(("response", index))
                        .role(gpui::Role::Status)
                        .track_focus(&req.focus)
                        .relative()
                        .child(card)
                        .when(
                            req.focus.is_focused(w) && w.last_input_was_keyboard(),
                            |v| {
                                v.child(
                                    div()
                                        .absolute()
                                        .inset(px(-4.))
                                        .rounded(px(12.))
                                        .border_2()
                                        .border_color(self.colors.text),
                                )
                            },
                        ),
                );
        }
        self.request_body(Slot::Session(index), req, "", width, w, cx)
    }
    pub(crate) fn request_body(
        &self,
        index: Slot,
        req: &Request,
        submit: &str,
        width: f32,
        w: &Window,
        cx: &Cx,
    ) -> Div {
        let c = self.colors;
        let bot = matches!(index, Slot::Bot(_));
        let inset = if self.chat.as_ref().is_some_and(|ch| ch.full) {
            16.
        } else {
            20.
        };
        let q = &req.interaction;
        let busy = req.submitted.is_some();
        let mut card = settings::box_view(c)
            .rounded(px(if bot { 14. } else { 12. }))
            .when(!bot, |v| {
                v.border_color(c.seam).shadow(vec![BoxShadow {
                    color: rgba(0x18394708).into(),
                    offset: point(px(0.), px(1.)),
                    blur_radius: px(4.),
                    spread_radius: px(0.),
                    inset: false,
                }])
            });
        if q.s("kind") == "approval" {
            let d = &q["detail"];
            let (name, description) = summary(d);
            let raw = name.is_empty() && description.is_empty();
            let source_area = Some((w, width - if bot { 0. } else { 2. * inset } - 2. - 32.));
            let mut view = col()
                .gap(px(10.))
                .p(px(16.))
                .w_full()
                .text_size(px(13.))
                .line_height(px(20.));
            if !name.is_empty() {
                view = view.child(
                    div()
                        .text_size(px(15.))
                        .line_height(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name),
                )
            }
            if !description.is_empty() {
                view = view.child(details(cx, description, c, None))
            } else if raw {
                view = view.child(details(
                    cx,
                    serde_json::to_string_pretty(d).unwrap_or_default(),
                    c,
                    source_area,
                ))
            }
            let mut choices = col().gap(px(6.));
            for (i, item) in actions(q).enumerate() {
                let key = item.s("id").to_owned();
                let sending = req.submitted.as_ref() == Some(&key);
                let click = key.clone();

                choices = choices.child(
                    action(("approval", i), cx, move |a, w, cx| {
                        a.send_response(index, Some(&click), w, cx)
                    })
                    .role(gpui::Role::Button)
                    .aria_label(caption(item.s("label")))
                    .track_focus(&req.actions[i])
                    .on_key_down(cx.listener(move |a, e: &KeyDownEvent, w, cx| {
                        match e.keystroke.key.as_str() {
                            "up" | "down" => {
                                if let Some(items) = a.question(index).map(|q| &q.actions) {
                                    let next = if e.keystroke.key == "up" {
                                        i.saturating_sub(1)
                                    } else {
                                        (i + 1).min(items.len() - 1)
                                    };
                                    items[next].focus(w, cx);
                                }
                            }
                            "space" | "enter" if !e.is_held => {
                                a.send_response(index, Some(&key), w, cx)
                            }
                            _ => return,
                        }
                        cx.stop_propagation();
                        cx.notify()
                    }))
                    .gap(px(8.))
                    .px(px(12.))
                    .py(px(7.5))
                    .border_1()
                    .border_color(c.seam)
                    .focus_visible(move |v| v.border_color(c.info))
                    .rounded(px(8.))
                    .min_h(px(37.5))
                    .items_start()
                    .hover(move |s| s.bg(c.selected))
                    .when(busy && !sending, |v| v.tab_stop(false).opacity(0.5))
                    .when(sending, |v| v.child(icon("loader-circle", 16., c.sub)))
                    .child(div().text_color(c.sub).child(format!("{}.", i + 1)))
                    .child(div().flex_1().child(caption(item.s("label")))),
                )
            }
            view = view.child(choices);
            if !raw && d.is_object() {
                let source = col().child(
                    action("request-source", cx, move |a, _, _| {
                        if let Slot::Session(_) = index
                            && let Some(ch) = &a.chat
                        {
                            ch.list.pause_following_tail();
                        }
                        a.change_question(index, |q| q.expanded = !q.expanded)
                    })
                    .role(gpui::Role::DisclosureTriangle)
                    .aria_label(tr("originalDetails"))
                    .aria_expanded(req.expanded)
                    .focusable()
                    .gap(px(2.))
                    .h(px(18.))
                    .child(icon(
                        if req.expanded {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        },
                        12.,
                        c.sub,
                    ))
                    .child(label(tr("originalDetails"), 12., c.sub)),
                );
                view = view.child(source.when(req.expanded, |v| {
                    v.child(details(
                        cx,
                        serde_json::to_string_pretty(d).unwrap_or_default(),
                        c,
                        source_area,
                    ))
                }));
            }
            card = card.child(view)
        } else {
            for (ix, item) in q["questions"].items().iter().enumerate() {
                let id = item.s("id").to_owned();
                let multi = item.s("mode") == "multiple";
                let opts = item["options"].items();
                let mut section = col()
                    .py(px(16.))
                    .px(px(16.))
                    .gap(px(4.))
                    .flex_none()
                    .when(ix > 0, |v| v.border_t_1().border_color(c.seam))
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(21.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(item.s("text").to_owned()),
                    );
                let selected =
                    |o: &Value| req.choices.get(&id).is_some_and(|v| v.contains(o.s("id")));
                let picker = !item.s("picker").is_empty();
                let open = req.picker.as_ref() == Some(&id);
                if picker {
                    let key = id.clone();
                    let text = opts
                        .iter()
                        .find(|o| selected(o))
                        .map(|o| o.s("label").to_owned())
                        .unwrap_or_else(|| tr("select"));
                    section = section.child(
                        action(("picker", ix), cx, move |a, _, _| {
                            a.change_question(index, |q| q.picker = (!open).then(|| key.clone()))
                        })
                        .border_1()
                        .border_color(c.seam)
                        .rounded(px(8.))
                        .h(px(34.))
                        .px(px(10.))
                        .child(label(text, 13., c.text).flex_1())
                        .child(icon("chevron-down", 14., c.sub)),
                    );
                }
                if !picker || open {
                    let mut list = col()
                        .id(("opts", ix))
                        .flex_none()
                        .when(picker, |v| v.max_h(px(230.)).overflow_y_scroll());
                    for (n, opt) in opts.iter().enumerate() {
                        let key = id.clone();
                        let value = opt.s("id").to_owned();
                        let checked = selected(opt);
                        let glyph = if multi {
                            if checked { "square-check" } else { "square" }
                        } else if checked {
                            "circle-dot"
                        } else {
                            "circle"
                        };
                        let mut main = col()
                            .flex_1()
                            .text_size(px(13.))
                            .line_height(px(if bot { 26. } else { 21. }))
                            .when(bot && checked, |v| {
                                v.font_weight(FontWeight::SEMIBOLD).text_color(c.accent)
                            })
                            .child(opt.s("label").to_owned());
                        if !opt.s("description").is_empty() {
                            main = main.child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(c.sub)
                                    .child(opt.s("description").to_owned()),
                            )
                        }
                        if !opt.s("preview").is_empty() {
                            main = main.child(details(cx, opt.s("preview").to_owned(), c, None))
                        }
                        list = list.child(
                            action(("choice", n), cx, move |a, w, cx| {
                                if !busy {
                                    a.change_question(index, |q| q.pick(&key, &value, multi, w, cx))
                                }
                            })
                            .aria_label(opt.s("label").to_owned())
                            .aria_selected(checked)
                            .items_start()
                            .flex_none()
                            .py(px(7.))
                            .gap(px(9.))
                            .hover(move |v| v.bg(c.weak))
                            .rounded(px(6.))
                            .child(div().pt(px(3.)).child(icon(
                                glyph,
                                15.,
                                if checked { c.accent } else { c.sub },
                            )))
                            .child(main),
                        )
                    }
                    section = section.child(list)
                }
                if let Some(field) = req.fields.get(&id) {
                    let focused = field.read(cx).focus_handle(cx).is_focused(w);
                    section = section.child(
                        row()
                            .w_full()
                            .flex_none()
                            .h(px(38.))
                            .mt(px(4.))
                            .bg(c.bg)
                            .border_1()
                            .border_color(if focused { c.info } else { c.seam })
                            .rounded(px(8.))
                            .child(
                                Input::new(field)
                                    .appearance(false)
                                    .bordered(false)
                                    .disabled(busy),
                            ),
                    )
                }
                card = card.child(section)
            }
            let valid = req.answers(cx).is_some() && !busy;
            let submit_label = if submit.is_empty() {
                tr(if req.turn.is_empty() {
                    "submit"
                } else {
                    "send"
                })
            } else {
                submit.to_owned()
            };
            card = card.child(
                row()
                    .border_t_1()
                    .border_color(c.seam)
                    .justify_end()
                    .px(px(if bot { 12. } else { 16. }))
                    .py(px(if bot { 8. } else { 12. }))
                    .child(
                        action("submit-answer", cx, move |a, w, cx| {
                            if valid {
                                a.send_response(index, None, w, cx)
                            }
                        })
                        .aria_label(submit_label.clone())
                        .px(px(if bot { 16. } else { 13. }))
                        .rounded(px(8.))
                        .h(px(if bot { 32. } else { 36. }))
                        .gap(px(4.))
                        .justify_center()
                        .when(busy, |v| v.child(icon("loader-circle", 15., c.sub)))
                        .bg(if valid || bot { c.accent } else { c.selected })
                        .when(!valid, |v| v.tab_stop(false).opacity(0.55))
                        .child(label(
                            submit_label,
                            12.,
                            if valid || bot { c.ink } else { c.sub },
                        )),
                    ),
            )
        }
        if !req.error.is_empty() {
            card = card.child(
                div()
                    .text_size(px(12.))
                    .text_color(c.red)
                    .p(px(12.))
                    .child(req.error.clone()),
            )
        }
        if bot {
            return col().w_full().child(card);
        }
        col()
            .w_full()
            .px(px(inset))
            .pb(px(20.))
            .pt(px(if matches!(index, Slot::Session(0)) {
                2.
            } else {
                0.
            }))
            .child(
                col()
                    .id("request-form")
                    .relative()
                    .track_focus(&req.focus)
                    .role(gpui::Role::Form)
                    .aria_label(tr("boardNeedsYou"))
                    .on_key_down(cx.listener(move |a, e: &KeyDownEvent, w, cx| {
                        let Some(q) = a.question(index) else { return };
                        if q.focus.is_focused(w)
                            && e.keystroke.key == "tab"
                            && !e.keystroke.modifiers.shift
                            && let Some(first) = q.actions.first()
                        {
                            first.focus(w, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }))
                    .child(card)
                    .when(req.focus.is_focused(w), |v| {
                        v.child(
                            div()
                                .absolute()
                                .inset(px(-5.))
                                .rounded(px(17.))
                                .border_2()
                                .border_color(c.attention.opacity(0.5)),
                        )
                    }),
            )
    }
}
#[cfg(test)]
mod tests {
    use super::{actions, asynchronous, receipt, summary};
    use serde_json::json;
    #[test]
    fn long_path_wraps_without_inserting_characters() {
        let value = r#""/tmp/a/0123456789/cala-desktop/项目/🍋", "#;
        let parts = super::path_parts("  key: ", value, 14);
        assert_eq!(&*parts[1], &value[..14]);
        assert!(parts[2].ends_with("cala-"));
        assert_eq!(
            parts.iter().map(|s| s.as_str()).collect::<String>(),
            format!("  key: {value}")
        );
    }

    #[test]
    fn preserved_approval_scope() {
        let mut q = json!({"kind":"approval","actions":[{"id":"cancel"},{"id":"option:no","label":"Deny"},{"id":"option:ok","label":"Allow once · example.org"}],"detail":{"options":[{"optionId":"ok","kind":"allow_once"},{"optionId":"no","kind":"reject_once"}],"networkApprovalContext":{"host":"example.org","protocol":"https"}}});
        assert_eq!(actions(&q).count(), 2);
        assert!(summary(&q["detail"]).1.contains("https · example.org"));
        let (status, caption) = receipt(&q, &json!({"action_id":"option:ok"}));
        assert_eq!(status, "allowed");
        assert!(caption.ends_with(" · example.org"));
        q["detail"]["availableDecisions"] = json!(["cancel"]);
        assert_eq!(actions(&q).count(), 3)
    }
    #[test]
    fn approval_in_flight_is_distinct_from_expiry() {
        use super::{confirmation, transcript::Message};
        let mut row = Message::default();
        row.reply_to = Some("r1".into());
        row.status = "declined".into();
        row.text = "拒绝".into();
        assert!(confirmation("r1", true, &[]).is_none());
        let rows = [row];
        assert!(confirmation("r2", true, &rows).is_none());
        assert_eq!(
            confirmation("r2", false, &rows).unwrap().status,
            "unavailable"
        );
        for sending in [true, false] {
            let done = confirmation("r1", sending, &rows).unwrap();
            assert_eq!(
                (done.status.as_str(), done.text.as_str()),
                ("declined", "拒绝")
            );
        }
    }
    #[test]
    fn computer_use_decisions_and_private_provider_receipt() {
        let q = json!({"kind":"approval","detail":{"serverName":"computer-use","tool_name":"click","reason":"Confirm","tool_params_display":{"app":"Finder"}},"actions":[
            {"id":"once","effect":"accept"},{"id":"session","effect":"acceptForSession"},{"id":"always","effect":"allow_always"},{"id":"decline","effect":"decline"},{"id":"cancel","effect":"cancel"}
        ]});
        let (name, body) = summary(&q["detail"]);
        assert_eq!(name, "Confirm");
        assert!(body.contains("Finder") && body.contains("click"));
        assert_eq!(actions(&q).count(), 5);
        assert_eq!(receipt(&q, &json!({"action_id":"session"})).0, "allowed");
        assert_eq!(receipt(&q, &json!({"action_id":"cancel"})).0, "cancelled");
        let secret =
            json!({"kind":"question","questions":[{"id":"q0","mode":"text","secret":true}]});
        assert_eq!(
            receipt(
                &secret,
                &json!({"answers":[{"question_id":"q0","text":"private"}]})
            ),
            ("answered", String::new())
        );
    }
    #[test]
    fn question_reply() {
        let mut q = asynchronous(
            4,
            &json!({"turn":"t1","questions":[{"title":"如何","options":["A","B"]},{"title":"日期"}]}),
        );
        let a = json!({"answers":[{"question_id":"0","option_ids":["1"]},{"question_id":"1","text":"明天"}]});
        assert_eq!(receipt(&q["interaction"], &a).1, "B · 明天");
        q["interaction"]["questions"][1]["secret"] = json!(true);
        assert!(receipt(&q["interaction"], &a).1.is_empty())
    }
}
