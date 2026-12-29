use super::*;
use gpui_component::scroll::ScrollableElement;
mod pages;
mod split;

const ISSUE_HEIGHT: f32 = 66.;
const REPORT_HEIGHT: f32 = 120.;
fn count_width() -> Pixels {
    px(if gpui_component::locale().starts_with("fr") {
        80.
    } else {
        55.
    })
}
const STATUSES: [&str; 5] = ["pending", "working", "needs_you", "done", "archived"];
fn status_name(state: &str) -> String {
    tr(match state {
        "pending" => "review",
        "working" => "boardWorking",
        "needs_you" => "boardNeedsYou",
        "done" => "boardDone",
        "archived" => "archived",
        _ => state,
    })
}
fn ago(ms: i64) -> String {
    if ms <= 0 {
        return "—".into();
    }
    let minutes = (chrono::Utc::now().timestamp_millis() - ms) / 60000;
    if minutes <= 0 {
        return tr("now");
    }
    let (n, zh, en) = if minutes < 60 {
        (minutes, "分钟前", "m")
    } else if minutes < 1440 {
        (minutes / 60, "小时前", "h")
    } else {
        (minutes / 1440, "天前", "d")
    };
    if tr("settings") == "设置" {
        format!("{n}{zh}")
    } else {
        format!("{n}{en}")
    }
}
fn counts(v: &Value, k: &str) -> String {
    let n = v.n(k);
    let key = match (k, n) {
        ("source_count", 1) => "sourceUnit",
        ("source_count", _) => "sourcesUnit",
        (_, 1) => "reportUnit",
        _ => "reportsUnit",
    };
    format!("{n} {}", tr(key))
}
pub(super) struct Pager {
    input: Option<Entity<InputState>>,
    pub items: Vec<Value>,
    cursor: Option<i64>,
    counts: Value,
    pub(super) busy: bool,
    error: String,
    list: ListState,
    search: String,
    path: String,
}
impl Default for Pager {
    fn default() -> Self {
        Self {
            input: None,
            items: vec![],
            cursor: None,
            counts: Value::Null,
            busy: false,
            error: String::new(),
            list: ListState::new(0, ListAlignment::Top, px(240.)),
            search: String::new(),
            path: String::new(),
        }
    }
}
impl Pager {
    fn clear(&mut self) {
        self.items.clear();
        self.cursor = None;
        self.busy = false;
        self.error.clear();
        self.list.reset(0);
    }
}
impl Cala {
    pub(super) fn feedback_inputs(&mut self, w: &mut Window, cx: &mut Cx) {
        for slot in 0..2 {
            let input = cx.new(|cx| InputState::new(w, cx).placeholder(tr("searchFeedback")));
            cx.subscribe_in(&input, w, move |a, h, event: &InputEvent, w, cx| {
                let page = &a.preferences.radar.pages[slot];
                if page.input.as_ref() != Some(h) || !matches!(event, InputEvent::Change) {
                    return;
                }
                let text = h.read(cx).value().trim().to_string();
                // Only the settled query belongs to the pager. A batch refresh
                // during typing must not swallow the pending search.
                let key = format!("radar-search-{slot}");
                cx.notify();
                let version = a.queries.begin(key);
                cx.spawn_in(w, async move |entity, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(300))
                        .await;
                    let _ = entity.update_in(cx, move |a, w, cx| {
                        if !a.queries.finish(version)
                            || text == a.preferences.radar.pages[slot].search
                        {
                            return;
                        }
                        a.preferences.radar.pages[slot].search = text;
                        if slot == 0 {
                            a.preferences.radar.pages[0].counts = Value::Null;
                            a.close_issue(w, cx)
                        }
                        a.load_feedback(slot, true, w, cx)
                    });
                })
                .detach()
            })
            .detach();
            self.preferences.radar.pages[slot].input = Some(input);
        }
    }
    fn close_issue(&mut self, w: &mut Window, cx: &mut Cx) {
        let r = &mut self.preferences.radar;
        r.reveal.clear();
        r.selected = Value::Null;
        r.searching = false;
        r.pages[1].clear();
        r.pages[1].search.clear();
        self.queries.remove("radar-query-1");
        self.queries.remove("radar-search-1");
        if let Some(input) = &r.pages[1].input {
            input.update(cx, |s, cx| s.set_value("", w, cx))
        }
        cx.notify()
    }
    fn select_finding(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        if self.preferences.radar.selected.s("id") == id {
            return;
        }
        self.close_issue(w, cx);
        let r = &mut self.preferences.radar;
        if let Some(item) = r.pages[0].items.iter().find(|v| v.s("id") == id) {
            r.selected = item.clone();
            self.load_feedback(1, true, w, cx)
        }
    }
    fn open_radar_topic(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let r = &mut self.preferences.radar;
        let topic = forms::qualified(&owner(&r.project), id);
        if self.board.topic(&topic).is_null() {
            r.reveal = topic;
            self.poll_board(true, w, cx)
        } else {
            self.reveal_topic(&topic, w, cx)
        }
    }
    pub(super) fn finding_change(
        &mut self,
        id: &str,
        action: &'static str,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let r = &self.preferences.radar;
        if action == "open" {
            let topic = r.selected.s("topic_id").to_owned();
            self.open_radar_topic(&topic, w, cx);
            return;
        }
        let project = r.project.clone();
        let path = self.radar_path(&format!("findings/{}/{action}", enc(id)));
        let id = id.to_string();
        self.mutate("POST", path, json!({}), w, cx, move |a, result, w, cx| {
            let r = &mut a.preferences.radar;
            if r.project != project {
                return;
            }
            if action == "restore" && r.archived.s("id") == id {
                r.archived = Value::Null
            }
            if r.selected.s("id") == id {
                if action == "archive" {
                    r.archived = r.selected.clone()
                }
                if action == "start" && !result.s("topic_id").is_empty() {
                    r.selected["topic_id"] = result["topic_id"].clone();
                    // mutate requests a fresh board on success. Wait for that
                    // snapshot instead of issuing a competing second request.
                    if !r.sources {
                        r.reveal = forms::qualified(&owner(&r.project), result.s("topic_id"));
                    }
                    return;
                }
                a.close_issue(w, cx)
            }
            a.load_feedback(0, true, w, cx)
        })
    }
    fn feed(&self, slot: usize, cx: &Cx) -> Div {
        let c = self.colors;
        let p = &self.preferences.radar.pages[slot];
        let mut view = col().relative().flex_1().min_h_0();
        if p.items.is_empty() && p.error.is_empty() {
            return view.child(
                label(
                    tr(if p.busy {
                        "loading"
                    } else {
                        "noMatchingResults"
                    }),
                    13.,
                    c.sub,
                )
                .h(px(82.))
                .line_height(px(82.))
                .text_center(),
            );
        }
        let list = list(
            p.list.clone(),
            cx.processor(move |a, i: usize, w, cx| {
                let p = &a.preferences.radar.pages[slot];
                if i + 5 >= p.items.len() && p.cursor.is_some() && p.error.is_empty() && !p.busy {
                    cx.defer_in(w, move |a, w, cx| a.load_feedback(slot, false, w, cx))
                }
                let Some(v) = p.items.get(i) else {
                    return div().into_any_element();
                };
                if slot == 0 {
                    a.feedback_row(v, cx).into_any_element()
                } else {
                    a.evidence_row(v, cx).id(("report", i)).into_any_element()
                }
            }),
        )
        .w_full()
        .flex_1();
        let height = if slot == 0 {
            ISSUE_HEIGHT
        } else {
            REPORT_HEIGHT
        };
        let gutter = if p.list.max_offset_for_scrollbar().y > px(0.) {
            scrollbar_gutter(cx)
        } else {
            0.
        };
        view = view
            .child(
                col()
                    .flex_1()
                    .min_h_0()
                    .mr(px(gutter))
                    .relative()
                    .child(list_height_hint(&p.list, px(height)))
                    .child(list),
            )
            .vertical_scrollbar(&p.list);
        if !p.error.is_empty() {
            view = view.child(
                row()
                    .p(px(12.))
                    .child(label(p.error.clone(), 12., c.red).flex_1())
                    .child(
                        tool("retry-page", "refresh-cw", c, cx, move |a, w, cx| {
                            a.load_feedback(
                                slot,
                                a.preferences.radar.pages[slot].items.is_empty(),
                                w,
                                cx,
                            )
                        })
                        .tool_label(tr("retry")),
                    ),
            )
        }
        view
    }
    fn feedback_search(&self, slot: usize, input: &Entity<InputState>, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let name = if slot == 0 {
            "searchFeedbackLabel"
        } else {
            "searchThisIssueFeedback"
        };
        files_field(input, 15., name, c, w, cx)
            .h(px(if slot == 0 { 34. } else { 32. }))
            .px(px(11.))
            .gap(px(8.))
            .rounded(px(10.))
            .when(!input.read(cx).value().is_empty(), |v| {
                let input = input.clone();
                v.child(
                    tool(("clear-feedback", slot), "x", c, cx, move |_, w, cx| {
                        input.update(cx, |s, cx| {
                            // Clearing is a user edit. set_value suppresses Change.
                            s.replace_all("", w, cx);
                            s.focus(w, cx)
                        })
                    })
                    .tool_label(tr("clearSearch"))
                    .size(px(24.)),
                )
            })
    }
    fn feedback_controls(&self, narrow: bool, w: &Window, cx: &Cx) -> Div {
        let r = &self.preferences.radar;
        let c = self.colors;
        let mut tabs = row()
            .h(px(34.))
            .rounded(px(9.))
            .bg(c.weak)
            .p(px(3.))
            .flex_none()
            .gap(px(2.));
        for (i, key) in STATUSES.into_iter().enumerate() {
            let active = r.filter == i;
            let n = r.pages[0].counts.n(key);
            tabs = tabs.child(
                action(key, cx, move |a, w, cx| {
                    if a.preferences.radar.filter == i {
                        return;
                    }
                    a.preferences.radar.filter = i;
                    a.close_issue(w, cx);
                    a.load_feedback(0, true, w, cx)
                })
                .aria_label(status_name(key))
                .gap(px(5.))
                .px(px(if narrow { 8. } else { 11. }))
                .h(px(28.))
                .rounded(px(7.))
                .when(active, |v| v.bg(c.card).shadow_sm())
                .when(!active, |v| v.hover(move |s| s.bg(c.selected)))
                .child(
                    label(status_name(key), 12., if active { c.text } else { c.sub })
                        .when(active, |v| v.font_weight(FontWeight(550.))),
                )
                .when(n > 0, |v| {
                    v.child(label(
                        n.to_string(),
                        12.,
                        if active { c.text } else { c.sub },
                    ))
                }),
            )
        }
        let search = row()
            .h(px(34.))
            .gap(px(8.))
            .min_w_0()
            .when_some(r.pages[0].input.as_ref(), |v, input| {
                v.child(self.feedback_search(0, input, w, cx).flex_1().min_w_0())
            })
            .child(
                tool("reload-issues", "refresh-cw", c, cx, |a, w, cx| {
                    a.refresh_radar(w, cx)
                })
                .tool_label(tr("refreshList"))
                .size(px(36.)),
            );
        if narrow {
            col()
                .flex_none()
                .gap(px(8.))
                .child(search.w_full())
                .child(tabs)
        } else {
            row()
                .flex_none()
                .justify_between()
                .gap(px(16.))
                .child(tabs)
                .child(search.w(relative(0.42)).max_w(px(360.)))
        }
    }
}
