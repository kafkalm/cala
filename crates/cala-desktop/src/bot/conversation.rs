use super::*;
use gpui_component::scroll::ScrollableElement;

#[derive(Default, Debug)]
pub(super) struct Row {
    pub(super) id: String,
    work: Vec<String>,
    plan: Option<String>,
    source: bool,
    compact: bool,
    end: bool,
    gap: bool,
}
impl Row {
    fn spacing(&self, index: usize, prefix: usize) -> Pixels {
        px(if index == 0 {
            16.
        } else if index == prefix {
            0.
        } else if self.compact {
            8.
        } else {
            24.
        })
    }

    // Jumping to a fourth (or later) child must expose it without
    // increasing the height of the three-chip preview.
    fn visible_work<'a>(
        &'a self,
        expanded: Option<&'a String>,
    ) -> impl Iterator<Item = &'a String> {
        let replacement = expanded.filter(|id| self.work.iter().skip(3).any(|item| item == *id));
        self.work.iter().take(3).enumerate().map(move |(i, id)| {
            if i == 2 {
                replacement.unwrap_or(id)
            } else {
                id
            }
        })
    }
}
fn needs_chip(j: &Value, late: &HashSet<String>) -> bool {
    !j["tasks"].items().is_empty()
        || !j["progress"].is_null()
        || matches!(
            j.s("state"),
            "running" | "stopping" | "stopped" | "error" | "interrupted"
        )
        || late.contains(j.s("result"))
}
// Only reorder a caption immediately following its own delivery. A result
// arriving after a newer user message stays at its actual position.
fn index(feed: &feed::Feed) -> Vec<Row> {
    let entries = feed.ordered();
    let jobs = &feed.jobs;
    let mut work: HashMap<String, Vec<String>> = HashMap::new();
    for j in jobs.values().filter(|j| !j.s("parent").is_empty()) {
        work.entry(j.s("anchor").into())
            .or_default()
            .push(j.s("id").into());
    }
    for group in work.values_mut() {
        group.sort_by_key(|id| jobs[id].n("seq"))
    }
    let mut last = HashMap::new();
    let mut current = "";
    let mut late = HashSet::new();
    for e in &entries {
        let job = jobs.get(e.s("flow"));
        if e.s("kind") == "user" {
            current = e.s("id");
            if let Some(j) = job
                && e["data"].s("dispatch").is_empty()
            {
                last.insert(j.s("id"), current);
            }
        } else if let Some(j) = job
            && (!j.s("parent").is_empty() || last.get(j.s("id")).copied() != Some(current))
        {
            late.insert(e.s("id").to_string());
        }
    }
    for (id, anchor) in last {
        let j = &jobs[id];
        if !j.s("forward").is_empty() || (j.s("parent").is_empty() && j.s("anchor") != anchor) {
            continue;
        }
        if j.yes("split")
            && let Some(items) = work.get_mut(anchor)
        {
            if matches!(j.s("state"), "waiting" | "error" | "interrupted") {
                items.insert(0, id.into())
            }
        } else if needs_chip(j, &late) {
            work.insert(anchor.into(), vec![id.into()]);
        }
    }
    let mut sorted: Vec<&Value> = vec![];
    let mut plans = HashMap::new();
    for e in entries {
        let mut at = sorted.len();
        if e.s("kind") == "show" && !e.s("flow").is_empty() {
            if let Some(prev) = sorted.last()
                && prev.s("kind") == "user"
                && prev.s("flow") == e.s("flow")
                && work
                    .get(prev.s("id"))
                    .is_some_and(|v| v.iter().any(|id| !jobs[id].s("parent").is_empty()))
                && !plans.contains_key(prev.s("id"))
                && e.n("at") - prev.n("at") < 60_000
            {
                plans.insert(prev.s("id"), e.s("id").to_owned());
                continue;
            }
            while at > 0 {
                let before = sorted[at - 1];
                if before.s("kind") != "file"
                    || before.s("flow") != e.s("flow")
                    || e.n("at") - before.n("at") >= 60_000
                {
                    break;
                }
                at -= 1
            }
        }
        sorted.insert(at, e);
    }
    let mut rows: Vec<Row> = Vec::with_capacity(sorted.len());
    for (i, e) in sorted.iter().enumerate() {
        let prev = i.checked_sub(1).map(|i| sorted[i]);
        let gap = prev.is_none_or(|p| e.n("at") - p.n("at") > 900_000);
        let compact = e.s("kind") != "user"
            && !gap
            && !e.s("flow").is_empty()
            && prev.is_some_and(|p| {
                p.s("flow") == e.s("flow")
                    && (p.s("kind") != "user" || rows.last().is_some_and(|r| !r.work.is_empty()))
            });
        let end = sorted.get(i + 1).is_none_or(|n| {
            n.s("flow") != e.s("flow") || n.s("kind") == "user" || n.n("at") - e.n("at") > 900_000
        });
        let id = e.s("id").to_owned();
        rows.push(Row {
            source: !compact && late.contains(&id),
            gap,
            compact,
            end,
            work: work.remove(&id).unwrap_or_default(),
            plan: plans.remove(id.as_str()),
            id,
        })
    }
    rows
}
impl Assistant {
    pub(super) fn job_visible(&self, job: &Value) -> bool {
        self.rows
            .iter()
            .find(|r| r.id == job.s("anchor"))
            .is_some_and(|r| {
                r.visible_work(self.expanded.as_ref())
                    .any(|id| id == job.s("id"))
            })
    }
    fn prefix(&self) -> usize {
        usize::from(self.feed.has_more(true))
    }
    fn live(&self) -> impl Iterator<Item = (&String, &String)> {
        self.feed.drafts.iter().filter(|(id, text)| {
            !self.feed.reading_past()
                && !text.is_empty()
                && self
                    .feed
                    .jobs
                    .get(*id)
                    .is_some_and(|j| j.s("state") == "running")
        })
    }
    fn total(&self) -> usize {
        self.prefix()
            + self.rows.len()
            + self.live().count()
            + usize::from(self.feed.has_more(false))
    }
    // Keep an active job within one click when its prompt has scrolled
    // above the conversation or is no longer in the loaded history page.
    pub(super) fn summary(&self) -> Option<(&Value, usize)> {
        if !self.chat_visible() || matches!(self.nav.shown(), Some(Pane::Pulse | Pane::Jobs)) {
            return None;
        }
        let list = self.list.as_ref()?;
        let mut jobs = self.feed.active();
        let first = jobs.next()?;
        let top = list.logical_scroll_top().item_ix;
        let above = |job: &Value| {
            self.position(job.s("anchor")).is_none_or(|i| {
                i < top
                    || i == top
                        && list.bounds_for_item(i).is_some_and(|bounds| {
                            bounds.bottom() <= list.viewport_bounds().top() + px(2.)
                        })
            })
        };
        let mut show = above(first);
        let mut count = 1;
        for job in jobs {
            count += 1;
            show = show || above(job);
        }
        show.then_some((first, count))
    }

    fn job_title(&self, job: &Value) -> String {
        let title = job.s("title");
        let name = job.s("projectName");
        if !name.is_empty()
            && !title.contains(name)
            && self
                .feed
                .jobs
                .values()
                .any(|j| j.s("title") == title && j.s("project") != job.s("project"))
        {
            format!("{name} · {title}")
        } else {
            title.to_owned()
        }
    }

    pub(super) fn position(&self, id: &str) -> Option<usize> {
        self.rows
            .iter()
            .position(|r| r.id == id || r.plan.as_deref() == Some(id))
            .map(|i| i + self.prefix())
    }
}
impl Cala {
    pub(super) fn init_bot_list(&mut self, cx: &mut Cx) {
        let list = ListState::new(0, ListAlignment::Top, px(240.));
        list.set_follow_mode(FollowMode::Tail);
        let weak = cx.weak_entity();
        list.set_scroll_handler(move |_, w, cx| {
            // Read the new offset after GPUI releases its mutable list borrow.
            // A single file card can be taller than the entire preload margin.
            let weak = weak.clone();
            w.defer(cx, move |w, cx| {
                let _ = weak.update(cx, |a, cx| {
                    let Some(list) = &a.assistant.list else {
                        return;
                    };
                    let top = -list.scroll_px_offset_for_scrollbar().y;
                    let distance = list.max_offset_for_scrollbar().y;
                    if top < px(110.) && distance > px(0.) {
                        a.bot_more(true, w, cx)
                    }
                    if distance - top < px(100.) {
                        a.bot_more(false, w, cx)
                    }
                    cx.notify();
                });
            });
        });
        self.assistant.list = Some(list);
    }
    pub(crate) fn rebuild_bot(&mut self, cx: &mut Cx) {
        let page = std::mem::take(&mut self.assistant.page_changed);
        self.assistant.forms.dirty = true;
        let bot = &mut self.assistant;
        let Some(list) = &bot.list else { return };
        let at = list.logical_scroll_top();
        let stick = list.is_following_tail() || bot.rows.is_empty();
        // The load-older button has no stable ID. If it is still visible,
        // anchor the first message below it, including its leading gap.
        let first = at.item_ix.saturating_sub(bot.previous_prefix);
        let anchor = bot.rows.get(first).map(|r| r.id.clone());
        let header = if page && at.item_ix < bot.previous_prefix {
            let clipped = std::mem::take(&mut bot.feed.clipped_scroll);
            list.bounds_for_item(0).map(|b| b.size.height + clipped)
        } else {
            None
        };
        let below_header = page && first == 0 && bot.previous_prefix > 0;
        let rows = index(&bot.feed);
        let prefix = bot.prefix();
        // Preserve the measured part of the feed. A wheel event may arrive
        // before the next frame. Replacing the whole list would then clamp
        // its scroll range to zero and re-enable tail following.
        let old_end = bot.previous_prefix + bot.rows.len();
        let new_end = prefix + rows.len();
        let head = if prefix == bot.previous_prefix {
            rows.iter()
                .zip(&bot.rows)
                .take_while(|(new, old)| new.id == old.id)
                .count()
        } else {
            0
        };
        // When older files arrive the existing caption can move before
        // them, while the entire trailing run of files stays in order.
        let tail = rows[head..]
            .iter()
            .rev()
            .zip(bot.rows[head..].iter().rev())
            .take_while(|(new, old)| new.id == old.id)
            .count();
        let start = if prefix == bot.previous_prefix {
            prefix + head
        } else {
            0
        };
        bot.rows = rows;
        bot.previous_prefix = prefix;
        list.splice(old_end..list.item_count(), bot.total() - new_end);
        list.splice(start..old_end - tail, new_end - tail - start);
        list.remeasure_items(0..new_end);
        if stick {
            list.scroll_to_end()
        } else if let Some(i) = anchor.as_ref().and_then(|id| bot.position(id)) {
            list.pause_following_tail();
            list.scroll_to(ListOffset {
                item_ix: i,
                offset_in_item: at.offset_in_item
                    + if below_header {
                        bot.rows[i - prefix].spacing(i, prefix)
                    } else {
                        px(0.)
                    },
            });
            if let Some(height) = header {
                // scroll_by needs the prepended rows' measured heights.
                let list = list.clone();
                let owner = cx.entity_id();
                cx.defer(move |cx| {
                    list.scroll_by(-height);
                    cx.notify(owner);
                });
            }
        }
    }
    pub(super) fn rebuild_live(&mut self) {
        let bot = &self.assistant;
        if let Some(list) = &bot.list {
            let first = (bot.rows.len() + bot.prefix()).min(list.item_count());
            let stick = list.is_following_tail();
            list.splice(first..list.item_count(), bot.total() - first);
            if stick {
                list.scroll_to_end()
            }
        }
    }
    pub(super) fn scroll_to_entry(&mut self, id: &str) -> bool {
        let bot = &mut self.assistant;
        let Some(i) = bot.position(id) else {
            return false;
        };
        let Some(list) = &bot.list else { return false };
        list.pause_following_tail();
        let offset = if bot
            .history
            .previous
            .as_ref()
            .is_some_and(|(key, _)| key == id)
        {
            bot.history.previous.take().unwrap().1
        } else {
            px(0.)
        };
        list.scroll_to(ListOffset {
            item_ix: i,
            offset_in_item: offset,
        });
        bot.highlight = Some((id.into(), std::time::Instant::now()));
        true
    }
    pub(super) fn bot_visible(&mut self, w: &mut Window, cx: &mut Cx) {
        let ids = self
            .assistant
            .feed
            .visible
            .borrow()
            .iter()
            .cloned()
            .collect();
        self.mark_bot_seen(ids, w, cx)
    }
    pub(super) fn open_bot_job(&mut self, id: &str, anchor: &str, w: &mut Window, cx: &mut Cx) {
        self.assistant.expanded = Some(id.to_owned());
        self.bot_locate(anchor, w, cx);
        if let Some(list) = &self.assistant.list {
            list.remeasure()
        }
    }
    pub(super) fn bot_summary(&self, cx: &Cx) -> Option<Div> {
        let bot = &self.assistant;
        let (last, count) = bot.summary()?;
        let c = self.colors;
        let anchor = last.s("anchor").to_owned();
        let id = last.s("id").to_owned();
        let caption = if count == 1 {
            bot.job_title(last)
        } else {
            tr("botActiveCount").replace("{count}", &count.to_string())
        };
        let bar = action("bot-summary", cx, move |a, w, cx| {
            if count == 1 {
                a.open_bot_job(&id, &anchor, w, cx);
            } else {
                a.assistant.overview.group.clear();
                a.open_bot_pane(Pane::Jobs, w, cx)
            }
        })
        .role(gpui::Role::Button)
        .aria_label(caption.clone())
        .w_full()
        .max_w(px(704.))
        .h(px(44.))
        .gap(px(10.))
        .border_b_1()
        .border_color(c.line)
        .child(job_icon(last, c))
        .child(label(caption, ty::ACTION, c.text).min_w_0())
        .when(count == 1, |v| {
            v.child(label(step(last), ty::BODY, c.sub).min_w_0())
        })
        .child(spacer())
        .child(icon("chevron-right", 15., c.sub));
        Some(
            row()
                .px(px(if bot.nav.side { 20. } else { 32. }))
                .justify_center()
                .flex_none()
                .child(bar),
        )
    }
    pub(super) fn bot_messages(&self, cx: &Cx) -> Div {
        let c = self.colors;
        let bot = &self.assistant;
        bot.feed.visible.borrow_mut().clear();
        if bot.first() {
            return self.bot_hello(cx);
        }
        let list_state = bot.list.as_ref().unwrap();
        let gutter = if list_state.max_offset_for_scrollbar().y > px(0.) {
            scrollbar_gutter(cx)
        } else {
            0.
        };
        let view = list(
            list_state.clone(),
            cx.processor(move |a, i: usize, w, cx| a.bot_row(i, gutter, w, cx)),
        )
        .w_full()
        .flex_1();
        let scroll = col().size_full().child(view).vertical_scrollbar(list_state);
        let scroll = scroll.when(bot.previous_prefix > 0, |el| {
            // The list clamps a wheel tick at the load-older button. Carry
            // only the part of the crossing tick that did not fit. Never
            // queue momentum while waiting, or scroll after reversing.
            let list = list_state.clone();
            let top = std::cell::Cell::new(-list.scroll_px_offset_for_scrollbar().y);
            el.on_scroll(cx.listener(move |a, event: &ScrollEvent, _, _| {
                let now = -list.scroll_px_offset_for_scrollbar().y;
                let before = top.replace(now);
                let delta = event.delta.pixel_delta(px(20.)).y;
                if now > px(0.) || delta < px(0.) {
                    a.assistant.feed.clipped_scroll = px(0.);
                } else if before > px(0.) {
                    a.assistant.feed.clipped_scroll = (delta - before).max(px(0.));
                }
            }))
        });
        let mut area = col().flex_1().relative().items_center().child(scroll);
        if bot.feed.reading_past()
            || bot.history.previous.is_some()
            || !list_state.is_following_tail() && list_state.item_count() > 0
        {
            let n = if list_state.is_following_tail() || bot.feed.reading_past() {
                0
            } else {
                bot.feed.unread()
            };
            let caption = if n > 0 {
                tr("botUnread").replace("{count}", &n.to_string())
            } else {
                tr("botLatest")
            };
            let mut buttons = row().absolute().bottom(px(12.)).gap(px(8.));
            if let Some((id, _)) = bot.history.previous.clone() {
                buttons = buttons.child(
                    bot_button(
                        "bot-return",
                        "arrow-left",
                        "back",
                        false,
                        c,
                        cx,
                        move |a, w, cx| a.bot_locate(&id, w, cx),
                    )
                    .border_1()
                    .border_color(c.seam)
                    .rounded_full()
                    .shadow_md(),
                )
            }
            area = area.child(
                buttons.child(
                    action("bot-latest", cx, Self::bot_latest)
                        .h(px(34.))
                        .gap(px(8.))
                        .px(px(12.))
                        .bg(c.card)
                        .border_1()
                        .border_color(c.seam)
                        .rounded_full()
                        .shadow_md()
                        .child(icon("arrow-down", 15., c.accent))
                        .child(label(caption, ty::ACTION, c.accent)),
                ),
            )
        }
        area
    }
    fn bot_row(&self, i: usize, gutter: f32, w: &mut Window, cx: &mut Cx) -> AnyElement {
        let bot = &self.assistant;
        let c = self.colors;
        let side = bot.nav.side;
        let size = self.prefs.chat_size as f32;
        let padding = if side { 20. } else { 32. };
        let outer = row()
            .w_full()
            .justify_center()
            .pl(px(padding))
            .pr(px(padding + gutter))
            .typography(ty::bot_message(size));
        let mut body = col()
            .w_full()
            .max_w(px(704.))
            .when(i + 1 == bot.total(), |v| v.pb(px(24.)));
        if i < bot.prefix() || i >= bot.prefix() + bot.rows.len() {
            if let Some((id, text)) = i
                .checked_sub(bot.rows.len() + bot.prefix())
                .and_then(|i| bot.live().nth(i))
            {
                let job = &bot.feed.jobs[id];
                let compact = job.s("parent").is_empty()
                    && bot
                        .rows
                        .last()
                        .is_some_and(|row| bot.feed.entries[&row.id].s("flow") == id);
                let content = div().max_w_full().child(markup::message(
                    format!("live-{id}"),
                    text,
                    None,
                    c,
                    w,
                    cx,
                ));
                let content =
                    rich::copyable_message(content, id.to_string(), text.clone().into(), cx);
                return outer
                    .id(format!("reply-{id}"))
                    .child(
                        body.pt(px(if compact { 8. } else { 24. }))
                            .child(self.bot_response(
                                compact,
                                (!compact).then_some(job),
                                content,
                                cx,
                            )),
                    )
                    .into_any_element();
            }
            let older = i == 0;
            return outer
                .id(("more", i))
                .child(
                    body.items_center()
                        .when(older, |v| v.pt(px(16.)).pb(px(20.)))
                        .child(
                            action("page", cx, move |a, w, cx| a.bot_more(older, w, cx))
                                .when(!older, |v| v.py(px(12.)))
                                .child(label(
                                    tr(if bot.feed.paging {
                                        "loading"
                                    } else {
                                        "botMore"
                                    }),
                                    ty::BOT_TIME,
                                    c.sub,
                                )),
                        ),
                )
                .into_any_element();
        }
        let r = &bot.rows[i - bot.prefix()];
        let e = &bot.feed.entries[&r.id];
        let job = bot.feed.jobs.get(e.s("flow"));
        let focus = bot
            .highlight
            .as_ref()
            .filter(|(id, _)| !cx.reduce_motion() && (*id == r.id || r.plan.as_ref() == Some(id)))
            .map(|(_, start)| start.elapsed().as_secs_f32() / 1.35)
            .filter(|t| *t < 1.);
        body = body.pt(r.spacing(i, bot.prefix()));
        if r.gap {
            body = body.child(
                row()
                    .when(i > bot.prefix(), |v| v.mt(px(36.)))
                    .mb(px(20.))
                    .gap(px(12.))
                    .child(separator(c).flex_1())
                    .child(label(stamp(e.n("at")), ty::BOT_TIME, c.sub))
                    .child(separator(c).flex_1()),
            )
        }
        let mut message = col().rounded(px(11.)).when_some(focus, |v, t| {
            w.request_animation_frame();
            let color = Hsla::from(rgb(if c.dark { 0x224c4b } else { 0xdce2f0 }));
            v.bg(color.opacity((1. - t) * (1. - t)))
        });
        if e.s("kind") == "user" {
            message = message.child(self.bot_request(e, job, w, cx));
            if !r.work.is_empty() {
                let mut work = col().flex_1().gap(px(8.)).items_start();
                if let Some(plan) = r.plan.as_ref().and_then(|key| bot.feed.entries.get(key)) {
                    work = work.child(self.bot_result(plan, w, cx))
                }
                for id in r.visible_work(bot.expanded.as_ref()) {
                    work = work.child(self.bot_chip(&bot.feed.jobs[id], cx))
                }
                if r.work.len() > 3 {
                    let id = r.id.clone();
                    work = work.child(
                        action("all-jobs", cx, move |a, w, cx| {
                            a.assistant.overview.group = id.clone();
                            a.open_bot_pane(Pane::Jobs, w, cx)
                        })
                        .gap(px(6.))
                        .child(label(
                            tr("botAllJobs").replace("{count}", &r.work.len().to_string()),
                            ty::ACTION,
                            c.accent,
                        ))
                        .child(icon("chevron-right", 14., c.accent)),
                    )
                }
                if let Some(job) = job.filter(|j| matches!(j.s("state"), "error" | "interrupted")) {
                    let text = e.s("text").to_owned();
                    let mut links = row().gap(px(8.));
                    if job.s("state") == "interrupted" {
                        links = links.child(self.bot_job_retry(job, cx))
                    }
                    work = work.child(
                        links.child(
                            action("edit", cx, move |a, w, cx| {
                                if let Some(s) = &a.assistant.draft {
                                    let prev = s.read(cx).value();
                                    s.update(cx, |s, cx| {
                                        s.set_value(
                                            if prev.is_empty() {
                                                text.clone()
                                            } else {
                                                format!("{prev}\n{text}")
                                            },
                                            w,
                                            cx,
                                        );
                                        s.focus(w, cx)
                                    })
                                }
                            })
                            .child(label(
                                tr("edit"),
                                ty::ACTION,
                                c.accent,
                            )),
                        ),
                    )
                }
                message = message.child(
                    row()
                        .mt(px(16.))
                        .items_start()
                        .gap(px(if side { 12. } else { 16. }))
                        .child(div().flex_none().when(side, |v| v.pt(px(4.))).child(mark(
                            if side { 28. } else { 34. },
                            c,
                            cx,
                        )))
                        .child(work),
                )
            }
        } else {
            let mut result = self.bot_result(e, w, cx).relative();
            if let Some(j) = job.filter(|_| !e.yes("pending") && r.end) {
                let (id, name) = (j.s("id").to_owned(), j.s("title").to_owned());
                let detail = e.clone();
                result = result.child(
                    row()
                        .id("bot-actions")
                        .absolute()
                        .bottom(px(-24.))
                        .right_0()
                        .gap(px(4.))
                        .bg(c.surface)
                        .rounded(px(7.))
                        .invisible()
                        .group_hover("response", |s| s.visible())
                        .child(
                            tool("quote", "reply", c, cx, move |a, w, cx| {
                                a.quote_bot(&name, &id, "", w, cx)
                            })
                            .tool_label(tr("botQuote"))
                            .size(px(25.)),
                        )
                        .child(
                            tool("detail", "chevron-right", c, cx, move |a, w, cx| {
                                a.inspect_bot(Detail::Entry(detail.clone()), w, cx)
                            })
                            .tool_label(tr("botDetails"))
                            .size(px(25.)),
                        ),
                )
            }
            message =
                message.child(self.bot_response(r.compact, job.filter(|_| r.source), result, cx));
        }
        outer
            .id(format!("entry-{}", r.id))
            .child(body.child(message))
            .into_any_element()
    }

    fn bot_response(&self, compact: bool, source: Option<&Value>, content: Div, cx: &Cx) -> Div {
        let c = self.colors;
        let side = self.assistant.nav.side;
        let mut result = col()
            .flex_1()
            .min_w_0()
            .gap(px(8.))
            .min_h(px(33.))
            .line_height(px(
                self.prefs.chat_size as f32 * ty::bot_response_leading(side)
            ))
            .items_start();
        if let Some(job) = source {
            let anchor = job.s("anchor").to_owned();
            result = result.child(
                action("bot-origin", cx, move |a, w, cx| {
                    a.bot_locate(&anchor, w, cx)
                })
                .gap(px(8.))
                .py(px(2.))
                .child(icon("reply", 14., c.sub))
                .child(label(self.assistant.job_title(job), ty::BOT_JOB, c.sub)),
            )
        }
        row()
            .group("response")
            .items_start()
            .child(
                div()
                    .w(px(if side { 40. } else { 50. }))
                    .flex_none()
                    .when(!compact, |v| {
                        v.when(side, |v| v.pt(px(4.))).child(mark(
                            if side { 28. } else { 34. },
                            c,
                            cx,
                        ))
                    }),
            )
            .child(result.child(content))
    }

    fn bot_request(&self, e: &Value, job: Option<&Value>, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let size = self.prefs.chat_size as f32;
        let data = &e["data"];
        let mut body = col().items_end().gap(px(6.));
        if !data.s("schedule").is_empty() {
            let id = data.s("schedule").to_owned();
            body = body.child(
                action("plan", cx, move |a, w, cx| {
                    a.inspect_bot(Detail::Plan(id.clone()), w, cx)
                })
                .gap(px(8.))
                .py(px(2.))
                .child(icon("calendar-clock", 14., c.sub))
                .child(label(data.s("name").to_owned(), ty::BOT_JOB, c.sub)),
            )
        }
        let linked = first(
            data.s("forward"),
            job.filter(|j| !data.yes("home") && j["id"] != e["id"])
                .map_or("", |j| j.s("id")),
        );
        let parent = self.assistant.feed.jobs.get(linked);
        if parent.is_some() || !data.s("reference").is_empty() {
            let id = first(data.s("reference"), parent.map_or("", |j| j.s("anchor"))).to_owned();
            let name = first(data.s("name"), parent.map_or("", |j| j.s("title"))).to_owned();
            body = body.child(
                action("reference", cx, move |a, w, cx| a.bot_locate(&id, w, cx))
                    .gap(px(8.))
                    .py(px(2.))
                    .child(icon("reply", 14., c.sub))
                    .child(label(name, ty::BOT_JOB, c.sub)),
            )
        }
        let text = e.s("text").to_owned().into();
        body = body.child(
            rich::copyable_message(row(), e.s("id").to_owned(), text, cx)
                .bg(if c.dark {
                    c.selected
                } else {
                    rgb(0xe8eaf0).into()
                })
                .rounded(px(17.))
                .rounded_br(px(5.))
                .px(px(16.))
                .py(px(10.))
                .when(data.yes("voice"), |v| v.gap(px(8.)))
                .max_w(relative(if self.assistant.nav.side { 0.9 } else { 0.82 }))
                .when(data.yes("voice"), |v| {
                    v.child(icon("audio-lines", 19., c.accent))
                })
                .child(
                    self.bot_label(e, e.s("text"))
                        .when(
                            cfg!(target_os = "macos") && contains_han(e.s("text")),
                            |v| {
                                v.font_family(cjk_family()).relative().top(han_baseline(
                                    w,
                                    size,
                                    ty::bot_message(size).leading().into(),
                                ))
                            },
                        )
                        .text_color(c.text)
                        .font_weight(FontWeight::NORMAL)
                        .typography(ty::bot_message(size)),
                ),
        );
        if !data.s("dispatch").is_empty() {
            let key = match data.s("dispatch") {
                "delivered" => "botDeliveredToJob",
                "unsent" => "botUnsent",
                "next" => "botNextTurn",
                _ => "botQueued",
            };
            body = body.child(label(tr(key), ty::CONTROL, c.sub))
        }
        body
    }
    pub(super) fn bot_job_retry(&self, j: &Value, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let quote = json!({"flow":j["id"],"name":j["title"],"retryOf":j["latest"]});
        action("job-retry", cx, move |a, w, cx| {
            a.submit_bot(&tr("botRetryPrompt"), quote.clone(), false, false, w, cx)
        })
        .gap(px(8.))
        .child(icon("rotate-ccw", 15., c.accent))
        .child(label(tr("retry"), ty::ACTION, c.accent))
    }
    fn bot_chip(&self, j: &Value, cx: &Cx) -> Div {
        let bot = &self.assistant;
        let c = self.colors;
        let id = j.s("id").to_owned();
        let name = bot.job_title(j);
        let running = j.s("state") == "running";
        let opened = bot.expanded.as_ref() == Some(&id);
        let progress = &j["progress"];
        let automatic = running && progress.is_null();
        let actions = bot
            .feed
            .reads
            .get(&id)
            .map(|v| v.items())
            .unwrap_or_default()
            .iter()
            .filter_map(|v| {
                let key = match v[0].as_str()? {
                    "search" => "botReadSearch",
                    "history" => "botReadHistory",
                    "changes" => "botReadChanges",
                    "files" => "botReadFiles",
                    "sessions" => "botReadSessions",
                    "board" => "botReadBoard",
                    "race" => "botReadRace",
                    "requests" => "botReadRequests",
                    _ => return None,
                };
                Some(tr(key))
            })
            .collect::<Vec<_>>();
        let target = if matches!(j.s("state"), "running" | "stopping" | "stopped") {
            String::new()
        } else {
            j.s("result").to_owned()
        };
        let dest = !target.is_empty();
        let headline = if automatic && j.s("parent").is_empty() && j.s("schedule").is_empty() {
            actions.last().cloned().unwrap_or_else(|| step(j))
        } else {
            name.clone()
        };
        let status = if automatic {
            duration(chrono::Utc::now().timestamp_millis() - j.n("at"))
        } else {
            step(j)
        };
        let mut body = col().items_start().gap(px(8.)).w_full();
        let key = id.clone();
        if j["tasks"].items().is_empty() || j.s("state") != "idle" {
            body = body.child(
                action(format!("chip-{id}"), cx, move |a, w, cx| {
                    if dest {
                        a.bot_locate(&target, w, cx)
                    } else if running {
                        a.assistant.expanded = (!opened).then(|| key.clone());
                        if let Some(list) = &a.assistant.list {
                            list.remeasure()
                        }
                    }
                })
                .aria_label(headline.clone())
                .when(running, |v| v.aria_expanded(opened))
                .max_w_full()
                .h(px(38.))
                .gap(px(if bot.nav.side { 6. } else { 8. }))
                .px(px(if bot.nav.side { 8. } else { 10. }))
                .border_1()
                .border_color(if opened {
                    c.info.opacity(0.4)
                } else {
                    c.seam.opacity(0.8)
                })
                .bg(if opened { tint(c) } else { c.card })
                .rounded(px(12.))
                .hover(move |s| s.bg(c.weak))
                .child(job_icon(j, c))
                .child(
                    label(
                        headline,
                        if bot.nav.side {
                            ty::ACTION
                        } else {
                            ty::ITEM_ACTION
                        },
                        c.text,
                    )
                    .mr(px(if bot.nav.side { 2. } else { 10. })),
                )
                .child(
                    label(
                        status,
                        if bot.nav.side { ty::CONTROL } else { ty::BODY },
                        tone(j, c),
                    )
                    .max_w(relative(0.5)),
                )
                .when(dest || running, |v| {
                    v.child(icon(
                        if dest {
                            "arrow-down"
                        } else if opened {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        },
                        14.,
                        tone(j, c),
                    ))
                }),
            )
        }
        for item in j["tasks"].items() {
            let task = item.s("id").to_owned();
            let device = bot
                .feed
                .sources
                .get(&owner(&task))
                .filter(|_| bot.feed.sources.len() > 1);
            let approval = self
                .board
                .activity
                .pending_tasks()
                .any(|(id, key)| id == task && key == "pendingApproval");
            body = body.child(
                action(format!("linked-{task}"), cx, move |a, w, cx| {
                    a.reveal_bot_task(&task, w, cx)
                })
                .h(px(35.))
                .gap(px(7.))
                .child(icon("message-square", 14., c.sub))
                .when_some(device, |v, d| {
                    v.child(label(d.name.clone(), ty::CONTROL, c.sub))
                })
                .child(label(item.s("title").to_owned(), ty::BODY, c.text))
                .child(label(
                    tr(if approval {
                        "botApprove"
                    } else {
                        "openSession"
                    }),
                    ty::CONTROL_ACTION,
                    c.accent,
                ))
                .child(icon("chevron-right", 14., c.accent)),
            )
        }
        if opened && matches!(j.s("state"), "running" | "stopping") {
            let mut box_view = col()
                .w_full()
                .max_w(px(387.))
                .bg(c.card)
                .rounded(px(14.))
                .border_1()
                .border_color(c.seam.opacity(0.8))
                .px(px(12.))
                .pt(px(12.))
                .pb(px(8.))
                .gap(px(10.));
            let stage = |more: bool| {
                row().relative().items_start().gap(px(10.)).when(more, |v| {
                    v.child(
                        div()
                            .absolute()
                            .left(px(8.))
                            .top(px(20.))
                            .bottom(px(-10.))
                            .w(px(1.))
                            .bg(c.seam),
                    )
                })
            };
            let text = |part: &str, color: Hsla| {
                div()
                    .typography(ty::BOT_MESSAGE)
                    .text_color(color)
                    .whitespace_normal()
                    .flex_1()
                    .min_w_0()
                    .child(part.to_owned())
            };
            for part in progress["past"]
                .items()
                .iter()
                .filter_map(Value::as_str)
                .chain(actions.iter().filter(|_| automatic).map(String::as_str))
            {
                box_view = box_view.child(
                    stage(true)
                        .child(icon("circle-check", 16., c.done).w(px(17.)).mt(px(4.)))
                        .child(text(part, c.text)),
                );
            }
            let next = progress["next"].items();
            let current = if progress.s("step").is_empty() {
                step(j)
            } else {
                progress.s("step").to_owned()
            };
            box_view = box_view.child(
                stage(!next.is_empty())
                    .child(div().size(px(17.)).mt(px(4.)).child(job_icon(j, c)))
                    .child(text(&current, c.text).font_weight(FontWeight::BOLD))
                    .when(progress.n("total") > 0, |v| {
                        v.child(
                            label(
                                format!("{} / {}", progress.n("completed"), progress.n("total")),
                                ty::BOT_MESSAGE,
                                c.info,
                            )
                            .flex_none(),
                        )
                    }),
            );
            for (index, part) in next.iter().filter_map(Value::as_str).enumerate() {
                box_view = box_view.child(
                    stage(index + 1 < next.len())
                        .child(icon("circle", 14., c.sub).w(px(17.)).mt(px(4.)))
                        .child(text(part, c.sub)),
                )
            }
            let key = id.clone();
            let anchor = j.s("anchor").to_owned();
            let stop_anchor = native_id(&anchor);
            let selected = bot.quote.s("flow") == id && bot.quote.s("appendTo") == anchor;
            body = body.child(
                box_view.child(
                    row()
                        .border_t_1()
                        .border_color(c.line)
                        .pt(px(8.))
                        .child(
                            action("extra", cx, move |a, w, cx| {
                                if running {
                                    a.quote_bot(&name, &key, "", w, cx);
                                    a.assistant.quote["appendTo"] = json!(anchor)
                                }
                            })
                            .gap(px(8.))
                            .h(px(32.))
                            .px(px(8.))
                            .rounded(px(8.))
                            .hover(move |s| s.bg(tint(c)))
                            .child(icon(if selected { "check" } else { "reply" }, 15., c.sub))
                            .child(label(
                                tr(if selected { "botQuoted" } else { "botAdd" }),
                                ty::ACTION,
                                c.sub,
                            )),
                        )
                        .child(spacer())
                        .child(
                            action("stop-job", cx, move |a, w, cx| {
                                if running {
                                    a.mutate(
                                        "POST",
                                        resource("bot/jobs", &id, "stop"),
                                        json!({"anchor":stop_anchor}),
                                        w,
                                        cx,
                                        |a, _, w, cx| a.refresh_bot(w, cx),
                                    )
                                }
                            })
                            .aria_label(tr("stop"))
                            .gap(px(8.))
                            .h(px(32.))
                            .px(px(8.))
                            .rounded(px(8.))
                            .hover(move |s| s.bg(tint(c)))
                            .child(icon(
                                if running {
                                    "circle-stop"
                                } else {
                                    "loader-circle"
                                },
                                15.,
                                c.sub,
                            ))
                            .child(label(
                                tr("stop"),
                                ty::ACTION,
                                c.sub,
                            )),
                        ),
                ),
            )
        }
        body
    }
}
pub(super) fn tone(job: &Value, c: Colors) -> Hsla {
    match job.s("state") {
        "waiting" => c.attention,
        "idle" => c.done,
        "error" | "interrupted" => c.red,
        _ => c.sub,
    }
}
pub(super) fn job_icon(job: &Value, c: Colors) -> impl IntoElement {
    if job["request"].s("kind") == "pendingApproval" {
        return icon("shield-question-mark", 16., c.attention).into_any_element();
    }
    let state = job.s("state");
    if matches!(state, "running" | "stopping") {
        let p = &job["progress"];
        let fraction = if p.n("total") > 0 {
            p.n("completed") as f32 / p.n("total") as f32
        } else {
            0.38
        };
        return canvas(
            |_, _, _| (),
            move |bounds, _, w, _| {
                for (portion, color) in [(1., c.info.opacity(0.18)), (fraction, c.info)] {
                    let mut path = PathBuilder::stroke(px(1.8));
                    for i in 0..=48 {
                        let r = (portion * i as f32 / 48. - 0.25) * std::f32::consts::TAU;
                        let p = bounds.center() + point(px(r.cos() * 7.), px(r.sin() * 7.));
                        if i == 0 {
                            path.move_to(p)
                        } else {
                            path.line_to(p)
                        }
                    }
                    if let Ok(p) = path.build() {
                        w.paint_path(p, color)
                    }
                }
            },
        )
        .size(px(16.))
        .flex_none()
        .into_any_element();
    }
    icon(
        match state {
            "waiting" => "message-circle-question-mark",
            "idle" => "circle-check",
            "stopped" => "circle-stop",
            _ => "circle-alert",
        },
        16.,
        tone(job, c),
    )
    .into_any_element()
}
pub(super) fn step(j: &Value) -> String {
    let p = &j["progress"];
    if j.s("state") == "running" && !p.s("step").is_empty() {
        return if p.n("total") > 0 {
            format!("{} {}/{}", p.s("step"), p.n("completed"), p.n("total"))
        } else {
            p.s("step").into()
        };
    }
    tr(match j.s("state") {
        "idle" if j.yes("delivered") => "botDelivered",
        "idle" => "botDone",
        "waiting" => "botPending",
        "stopped" => "botStopped",
        "stopping" => "botStopping",
        "error" => "botFailed",
        "interrupted" => "botInterrupted",
        _ => "botWorking",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn jump_to_a_hidden_job_preserves_the_two_leading_chips() {
        let row = Row {
            work: ["a", "b", "c", "d", "e"].map(String::from).to_vec(),
            ..Default::default()
        };
        let visible = |id: Option<&String>| row.visible_work(id).cloned().collect::<Vec<_>>();
        assert_eq!(visible(None), ["a", "b", "c"]);
        assert_eq!(visible(Some(&row.work[1])), ["a", "b", "c"]);
        assert_eq!(visible(Some(&row.work[4])), ["a", "b", "e"]);
        assert_eq!(visible(Some(&"other".into())), ["a", "b", "c"]);
    }
    #[test]
    fn bot_titles_only_use_project_to_resolve_an_ambiguous_job() {
        let mut b = Assistant::default();
        let job = json!({"title":"复核","project":"one","projectName":"Tide"});
        assert_eq!(b.job_title(&job), "复核");
        b.feed.jobs.insert(
            "j".into(),
            json!({"title":"复核","project":"two","projectName":"Checkout"}),
        );
        assert_eq!(b.job_title(&job), "Tide · 复核");
    }
    #[test]
    fn delivery_captions_do_not_pull_a_delayed_answer_before_a_new_message() {
        let mut f = feed::Feed::default();
        for (i, (id, kind, flow)) in [
            ("a", "user", "a"),
            ("b", "user", "b"),
            ("c", "file", "b"),
            ("d", "show", "b"),
            ("e", "show", "a"),
        ]
        .into_iter()
        .enumerate()
        {
            f.add_test(json!({"id":id,"kind":kind,"flow":flow,"seq":i,"at":i}));
        }
        for (id, result) in [("a", "e"), ("b", "d")] {
            f.jobs.insert(
                id.into(),
                json!({"id":id,"anchor":id,"state":"idle","result":result}),
            );
        }
        let rows = index(&f);
        assert_eq!(
            rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            ["a", "b", "d", "c", "e"]
        );
        assert!(rows[4].source && rows[3].compact);
        assert_eq!(rows[0].work, ["a"]);
    }
}
