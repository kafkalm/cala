use super::*;
use gpui_component::scroll::ScrollableElement;
use radar::source_icon;

const ISSUE_HEIGHT: f32 = 80.;
const REPORT_HEIGHT: f32 = 95.;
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
    busy: bool,
    error: String,
    list: ListState,
    search: String,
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
                if text == page.search {
                    return;
                }
                a.preferences.radar.pages[slot].search = text;
                let key = format!("radar-query-{slot}");
                let version = a.queries.begin(key);
                cx.spawn_in(w, async move |entity, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(300))
                        .await;
                    let _ = entity.update_in(cx, move |a, w, cx| {
                        if !a.queries.finish(version) {
                            return;
                        }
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
    pub(super) fn load_feedback(&mut self, slot: usize, fresh: bool, w: &mut Window, cx: &mut Cx) {
        let r = &mut self.preferences.radar;
        if r.project.is_empty() || slot == 1 && r.selected.is_null() {
            return;
        }
        let page = &mut r.pages[slot];
        if !fresh && (page.busy || page.cursor.is_none()) {
            return;
        }
        let tail = if slot == 0 {
            format!("radar/findings?status={}", STATUSES[r.filter])
        } else {
            format!("radar/findings/{}/evidence?", enc(r.selected.s("id")))
        };
        let mut path = resource(
            "projects",
            &r.project,
            &format!("{tail}&limit=40&q={}", enc(&page.search)),
        );
        if fresh {
            page.clear()
        } else if let Some(cursor) = page.cursor {
            path += &format!("&before={cursor}")
        }
        page.busy = true;
        page.error.clear();
        let key = format!("radar-query-{slot}");
        self.latest_job(
            key,
            w,
            cx,
            move |core| core.get(&path),
            move |a, answer, _, cx| {
                let r = &mut a.preferences.radar;
                let page = &mut r.pages[slot];
                page.busy = false;
                match answer {
                    Err(e) => page.error = e.to_string(),
                    Ok(mut data) => {
                        if fresh {
                            page.counts = data["counts"].take()
                        }
                        let next = data["next_cursor"].as_i64();
                        page.cursor = next.filter(|value| Some(*value) != page.cursor);
                        let before = page.items.len();
                        if let Some(batch) =
                            data[if slot == 0 { "findings" } else { "evidence" }].as_array_mut()
                        {
                            for item in batch.drain(..) {
                                if page
                                    .items
                                    .last()
                                    .is_some_and(|v| v.n("cursor") <= item.n("cursor"))
                                {
                                    continue;
                                }
                                if slot == 0 && r.selected.s("id") == item.s("id") {
                                    r.selected = item.clone()
                                }
                                page.items.push(item)
                            }
                        }
                        if fresh {
                            let height = if slot == 0 {
                                ISSUE_HEIGHT
                            } else {
                                REPORT_HEIGHT
                            };
                            page.list
                                .reset_with_uniform_height(page.items.len(), px(height));
                            page.list.scroll_to(ListOffset {
                                item_ix: 0,
                                offset_in_item: px(0.),
                            })
                        } else {
                            page.list.splice(before..before, page.items.len() - before)
                        }
                    }
                }
                cx.notify()
            },
        );
        cx.notify()
    }
    fn close_issue(&mut self, w: &mut Window, cx: &mut Cx) {
        let r = &mut self.preferences.radar;
        r.selected = Value::Null;
        r.searching = false;
        r.pages[1].clear();
        r.pages[1].search.clear();
        self.queries.remove("radar-query-1");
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
                    a.open_radar_topic(result.s("topic_id"), w, cx);
                    return;
                }
                a.close_issue(w, cx)
            }
            a.load_feedback(0, true, w, cx)
        })
    }
    fn feedback_row(&self, v: &Value, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let id = v.s("id").to_string();
        let selected = self.preferences.radar.selected.s("id") == id;
        let sources = row()
            .h(px(16.))
            .gap(px(6.))
            .children(
                v["source_kinds"]
                    .items()
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|kind| source_icon(kind, 15., c, cx)),
            )
            .child(label(counts(v, "source_count"), 10., c.sub));
        action(id.clone(), cx, move |a, w, cx| a.select_finding(&id, w, cx))
            .relative()
            .h(px(ISSUE_HEIGHT))
            .w_full()
            .px(px(16.))
            .gap(px(10.))
            .border_b_1()
            .border_color(c.line)
            .when(selected, |s| {
                s.bg(c.selected).child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(13.))
                        .bottom(px(13.))
                        .rounded_full()
                        .w(px(3.))
                        .bg(c.accent),
                )
            })
            .when(!selected, |s| s.hover(move |h| h.bg(c.weak)))
            .child(
                col()
                    .gap(px(6.))
                    .flex_1()
                    .min_w_0()
                    .child(
                        strong(title(v).to_string(), 13., c.text)
                            .line_height(px(19.5))
                            .truncate(),
                    )
                    .child(sources),
            )
            .child(
                label(v.n("evidence_count").to_string(), 13., c.text)
                    .w(count_width())
                    .text_center(),
            )
            .child(
                label(ago(v.n("latest_at")), 11., c.sub)
                    .w(px(48.))
                    .text_center(),
            )
    }
    fn evidence_row(&self, v: &Value, cx: &Cx) -> Div {
        let c = self.colors;
        let link = v.s("url").to_owned();
        let heading = row()
            .gap(px(10.))
            .h(px(20.))
            .child(source_icon(v.s("source_kind"), 20., c, cx))
            .child(strong(v.s("target").to_owned(), 11., c.text))
            .child(label(ago(v.n("received_at")), 11., c.sub))
            .when(
                link.starts_with("https://") || link.starts_with("http://"),
                |v| {
                    v.child(
                        tool("original", "external-link", c, cx, move |_, _, cx| {
                            cx.open_url(&link)
                        })
                        .tool_label(tr("openOriginal")),
                    )
                },
            );
        col()
            .w_full()
            .p(px(20.))
            .gap(px(12.))
            .border_b_1()
            .border_color(c.seam)
            .child(heading)
            .child(
                div().ml(px(32.)).child(
                    gpui_component::label::Label::new(v.s("text").to_owned())
                        .text_size(px(12.))
                        .line_height(px(22.2))
                        .text_color(c.text)
                        .selectable(true),
                ),
            )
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
}

fn pane(c: Colors) -> Div {
    col()
        .h_full()
        .min_h_0()
        .rounded(px(16.))
        .bg(c.card)
        .border_1()
        .border_color(c.seam)
        .overflow_hidden()
}
impl Cala {
    fn feedback_controls(&self, narrow: bool, w: &Window, cx: &Cx) -> Div {
        let r = &self.preferences.radar;
        let c = self.colors;
        let mut tabs = row()
            .h(px(if narrow { 32. } else { 36. }))
            .flex_none()
            .gap(px(4.));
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
                .gap(px(6.))
                .px(px(12.))
                .h(px(32.))
                .rounded(px(9.))
                .when(active, |v| v.bg(c.selected))
                .when(!active, |v| v.hover(move |s| s.bg(c.weak)))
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
            .h(px(36.))
            .gap(px(8.))
            .min_w_0()
            .when_some(r.pages[0].input.as_ref(), |v, input| {
                v.child(
                    files_field(input, 17., "searchFeedbackLabel", c, w, cx)
                        .h(px(36.))
                        .px(px(12.))
                        .gap(px(8.))
                        .rounded(px(12.))
                        .flex_1()
                        .min_w_0(),
                )
            })
            .child(
                tool("reload-issues", "refresh-cw", c, cx, |a, w, cx| {
                    a.read_radar(w, cx);
                    a.load_feedback(0, true, w, cx)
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
                .child(search.w(relative(0.42)))
        }
    }
    pub(super) fn feedback_view(&self, narrow: bool, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let r = &self.preferences.radar;
        let header = row()
            .h(px(50.))
            .flex_none()
            .px(px(16.))
            .gap(px(10.))
            .border_b_1()
            .border_color(c.line)
            .child(label(tr("issue"), 11., c.sub).flex_1())
            .child(
                label(tr("reports"), 11., c.sub)
                    .w(count_width())
                    .text_center(),
            )
            .child(label(tr("latest"), 11., c.sub).w(px(48.)).text_center());
        let left = pane(c)
            .flex_1()
            .flex_grow(1.08)
            .min_w_0()
            .child(header)
            .child(self.feed(0, cx));
        let right = if r.selected.is_null() {
            pane(c)
                .items_center()
                .justify_center()
                .gap(px(14.))
                .child(icon("radio", 28., c.muted.opacity(0.42)))
                .child(label(tr("selectAnIssue"), 13., c.sub))
        } else {
            self.feedback_detail(w, cx)
        };
        col()
            .flex_1()
            .min_h_0()
            .gap(px(16.))
            .child(self.feedback_controls(narrow, w, cx))
            .child(row().flex_1().min_h_0().gap(px(16.)).child(left).child({
                let detail = right.flex_1().min_w_0();
                if r.selected.is_null() {
                    detail.into_any_element()
                } else {
                    Entrance::Finding(r.selected.s("id")).reveal(detail, cx)
                }
            }))
    }
    fn feedback_detail(&self, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let r = &self.preferences.radar;
        let issue = &r.selected;
        let state = issue.s("status");
        let color = match state {
            "pending" | "needs_you" => c.attention,
            "working" => c.work,
            "done" => c.done,
            _ => c.sub,
        };
        let top = row()
            .items_start()
            .gap(px(10.))
            .child(
                col()
                    .gap(px(6.))
                    .flex_1()
                    .min_w_0()
                    .child(
                        strong(title(issue).to_string(), 17., c.text)
                            .line_height(px(24.))
                            .whitespace_normal(),
                    )
                    .child(
                        label(
                            format!(
                                "{} · {}",
                                counts(issue, "evidence_count"),
                                counts(issue, "source_count")
                            ),
                            11.,
                            c.sub,
                        )
                        .line_height(px(16.)),
                    ),
            )
            .child(
                tool("close-issue", "x", c, cx, Self::close_issue)
                    .tool_label(tr("closeDetail"))
                    .size(px(34.))
                    .border_1()
                    .border_color(c.seam),
            );
        let mut summary = col()
            .pt(px(24.))
            .pb(px(14.))
            .gap(px(10.))
            .border_b_1()
            .border_color(c.seam)
            .child(top)
            .child(
                row()
                    .gap(px(10.))
                    .child(
                        label(status_name(state), 11., color)
                            .px(px(8.))
                            .rounded(px(7.))
                            .line_height(px(21.))
                            .bg(color.opacity(0.08)),
                    )
                    .when(!issue.s("start_error").is_empty(), |v| {
                        v.child(
                            label(issue.s("start_error").to_owned(), 12., c.red)
                                .whitespace_normal()
                                .flex_1(),
                        )
                    }),
            );
        let linked = !issue.s("topic_id").is_empty();
        if linked {
            let id = issue.s("topic_id").to_string();
            summary = summary.child(
                action("topic", cx, move |a, w, cx| a.open_radar_topic(&id, w, cx))
                    .h(px(36.))
                    .px(px(10.))
                    .gap(px(8.))
                    .rounded(px(8.))
                    .bg(c.weak)
                    .child(
                        label(
                            first(issue.s("topic_title"), title(issue)).to_string(),
                            13.,
                            c.text,
                        )
                        .flex_1(),
                    )
                    .child(icon("arrow-up-right", 16., c.sub)),
            )
        }
        let mut evidence = col().border_b_1().border_color(c.seam).child(
            row()
                .h(px(58.))
                .gap(px(7.))
                .child(strong(tr("feedback"), 13., c.text))
                .child(label(issue.n("evidence_count").to_string(), 12., c.sub))
                .child(spacer())
                .child(
                    tool("search-in", "search", c, cx, |a, w, cx| {
                        let r = &mut a.preferences.radar;
                        r.searching = !r.searching;
                        if !r.searching {
                            r.pages[1].search.clear()
                        }
                        if let Some(input) = &r.pages[1].input {
                            input.update(cx, |s, cx| {
                                if r.searching {
                                    s.focus(w, cx)
                                } else {
                                    s.set_value("", w, cx)
                                }
                            })
                        }
                        if !r.searching {
                            a.focus.focus(w, cx);
                            a.load_feedback(1, true, w, cx)
                        }
                    })
                    .tool_label(tr("searchThisIssue"))
                    .size(px(34.))
                    .border_1()
                    .border_color(c.seam),
                ),
        );
        if r.searching
            && let Some(input) = &r.pages[1].input
        {
            evidence = evidence.child(
                files_field(input, 15., "searchThisIssueFeedback", c, w, cx)
                    .h(px(42.))
                    .px(px(12.))
                    .gap(px(8.))
                    .rounded(px(12.))
                    .my(px(10.)),
            )
        }
        let mut actions = row()
            .h(px(71.))
            .px(px(20.))
            .gap(px(10.))
            .flex_none()
            .border_t_1()
            .border_color(c.seam)
            .child(spacer());
        if !linked {
            let verb = if state == "archived" {
                "restore"
            } else {
                "archive"
            };
            let key = issue.s("id").to_string();
            actions = actions.child(
                action("archive", cx, move |a, w, cx| {
                    a.finding_change(&key, verb, w, cx)
                })
                .h(px(38.))
                .px(px(16.))
                .gap(px(7.))
                .rounded(px(8.))
                .hover(move |s| s.bg(c.weak))
                .child(icon("archive", 15., c.sub))
                .child(label(tr(verb), 12., c.sub)),
            )
        }
        if linked || state == "pending" {
            let key = issue.s("id").to_string();
            actions = actions.child(
                action("run", cx, move |a, w, cx| {
                    a.finding_change(&key, if linked { "open" } else { "start" }, w, cx)
                })
                .h(px(38.))
                .px(px(18.))
                .gap(px(6.))
                .rounded(px(8.))
                .bg(c.selected)
                .hover(move |s| s.bg(c.seam))
                .child(strong(
                    tr(if self.busy {
                        "loading"
                    } else if linked {
                        "openTopic"
                    } else {
                        "startTopic"
                    }),
                    13.,
                    c.text,
                ))
                .child(icon("arrow-up-right", 15., c.text)),
            )
        }
        pane(c)
            .child(col().mx(px(20.)).flex_none().child(summary).child(evidence))
            .child(self.feed(1, cx))
            .child(actions)
    }
}
