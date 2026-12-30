use super::*;
use forms::Kind;
use gpui_component::label::Label;

pub(super) struct Receipt {
    pub(super) id: String,
    title: String,
    pub(super) lane: usize,
    pub(super) position: usize,
    focus: FocusHandle,
    _blur: Subscription,
    hover: bool,
    busy: bool,
    error: String,
    timer: Option<Task<()>>,
}
impl Cala {
    fn archive_card(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let id = id.to_owned();
        let topic = self.board.topic(&id);
        let Some((lane, position)) = self.board_layout.position(&self.board, &id) else {
            return;
        };
        let title = title(topic).to_owned();
        let space = self.prefs.space.clone();
        let project = self.prefs.project.clone();
        self.dismiss(w, cx);
        self.mutate(
            "POST",
            resource("topics", &id, "archive"),
            Value::Null,
            w,
            cx,
            move |a, _, w, cx| {
                if a.chat
                    .as_ref()
                    .is_some_and(|s| a.board.task(&s.id).s("topic_id") == id)
                {
                    a.close_chat(cx)
                }
                if a.page != Page::Board || a.prefs.space != space || a.prefs.project != project {
                    return;
                }
                let focus = cx.focus_handle();
                let key = id.clone();
                let blur = cx.on_blur(&focus, w, move |a, w, cx| a.schedule_dismiss(&key, w, cx));
                focus.focus(w, cx);
                a.receipts.push(Receipt {
                    id,
                    title,
                    lane,
                    position,
                    focus,
                    _blur: blur,
                    hover: false,
                    busy: false,
                    error: String::new(),
                    timer: None,
                });
                a.reindex();
            },
        );
    }
    fn schedule_dismiss(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let Some(r) = self.receipts.iter_mut().find(|r| r.id == id) else {
            return;
        };
        r.timer = None;
        if r.busy || r.hover || r.focus.is_focused(w) || !r.error.is_empty() {
            return;
        }
        let id = id.to_string();
        r.timer = Some(cx.spawn_in(w, async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(8)).await;
            let _ = this.update_in(cx, move |a, w, cx| a.forget_receipt(&id, w, cx));
        }));
    }
    fn forget_receipt(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        if let Some(i) = self.receipts.iter().position(|r| r.id == id && !r.busy) {
            let r = self.receipts.remove(i);
            if r.focus.is_focused(w) {
                self.focus.focus(w, cx)
            }
            for row in &mut self.receipts {
                if row.lane == r.lane && row.position > r.position {
                    row.position -= 1
                }
            }
            self.reindex();
            cx.notify();
        }
    }
    fn undo_archive(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let Some(r) = self.receipts.iter_mut().find(|r| r.id == id && !r.busy) else {
            return;
        };
        r.busy = true;
        r.error.clear();
        r.timer = None;
        let id = id.to_string();
        let route = resource("topics", &id, "archive");
        self.job(
            w,
            cx,
            move |core| core.request("DELETE", &route, Value::Null),
            move |a, result, w, cx| {
                if let Some(i) = a.receipts.iter().position(|r| r.id == id) {
                    if let Err(e) = result {
                        a.receipts[i].busy = false;
                        a.receipts[i].error = e.to_string();
                        cx.notify();
                        return;
                    }
                    if a.receipts.remove(i).focus.is_focused(w) {
                        a.focus.focus(w, cx)
                    }
                    a.reindex();
                }
                a.poll_board(true, w, cx);
                cx.notify();
            },
        )
    }
    pub(super) fn receipt(&self, i: usize, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let r = &self.receipts[i];
        let key = r.id.clone();
        let undo = r.id.clone();
        let dismiss = r.id.clone();
        row()
            .id(r.id.clone())
            .track_focus(&r.focus)
            .w_full()
            .min_h(px(64.))
            .rounded(px(12.))
            .bg(c.card)
            .border_1()
            .border_color(c.seam)
            .pl(px(16.))
            .pr(px(8.))
            .py(px(12.))
            .gap(px(6.))
            .shadow(vec![BoxShadow {
                color: c.text.opacity(0.05),
                offset: point(px(0.), px(1.)),
                blur_radius: px(3.),
                spread_radius: px(0.),
                inset: false,
            }])
            .on_hover(cx.listener(move |a, over: &bool, w, cx| {
                if let Some(r) = a.receipts.iter_mut().find(|r| r.id == key) {
                    r.hover = *over
                }
                a.schedule_dismiss(&key, w, cx)
            }))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_color(c.text)
                            .text_size(px(13.))
                            .font_weight(FontWeight(550.))
                            .line_height(px(16.))
                            .line_clamp(2)
                            .child(Label::new(r.title.clone()).selectable(true)),
                    )
                    .child(
                        if r.error.is_empty() {
                            label(tr("archived"), 11., c.sub)
                        } else {
                            label(r.error.clone(), 11., c.attention)
                        }
                        .line_height(px(14.)),
                    ),
            )
            .child(
                action("undo", cx, move |a, w, cx| a.undo_archive(&undo, w, cx))
                    .role(gpui::Role::Button)
                    .aria_label(format!("{} · {}", tr("undoMove"), r.title))
                    .min_w(px(58.))
                    .justify_center()
                    .h(px(38.))
                    .rounded(px(9.))
                    .border_1()
                    .border_color(c.seam)
                    .hover(move |v| v.bg(c.selected))
                    .child(label(
                        if r.busy { "…".into() } else { tr("undoMove") },
                        12.,
                        c.text,
                    )),
            )
            .child(
                tool("dismiss", "x", c, cx, move |a, w, cx| {
                    a.forget_receipt(&dismiss, w, cx)
                })
                .tool_label(tr("close"))
                .size(px(32.)),
            )
    }
    fn topic_options(&self, id: &str) -> Vec<(&'static str, &'static str)> {
        let mut v = vec![("maximize-2", "openTopicFullscreen")];
        if activity::git_session(&self.board, self.board.topic(id)).is_some() {
            v.push(("file-diff", "gitViewChanges"))
        }
        v.extend([
            ("link-2", "linkedSources"),
            ("calendar-clock", "botSchedules"),
            ("pencil", "rename"),
        ]);
        if self.board.tasks(id).next().is_none()
            || self.board.tasks(id).any(|t| t.s("status") == "queued")
        {
            v.push(("play", "start"))
        }
        v.push(("archive", "archive"));
        v
    }
    fn select_topic_option(&mut self, id: &str, key: &str, w: &mut Window, cx: &mut Cx) {
        match key {
            "openTopicFullscreen" => self.open_topic_fullscreen(id, w, cx),
            "gitViewChanges" => self.show(Panel::Changes(id.into()), w, cx),
            "linkedSources" => self.show(Panel::Sources(id.into()), w, cx),
            "rename" => self.form_for(Kind::Rename, id, w, cx),
            "start" => {
                self.dismiss(w, cx);
                self.run_topic(id, w, cx)
            }
            "botSchedules" => {
                self.dismiss(w, cx);
                self.show_scope(id.into(), true, w, cx)
            }
            "archive" => self.archive_card(id, w, cx),
            _ => (),
        }
    }
    pub(super) fn topic_menu(&self, id: &str, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        popup("topic-options", 208., c)
            .p(px(4.))
            .gap_0()
            .max_w(px(208.))
            .rounded(px(10.))
            .children(
                self.topic_options(id)
                    .into_iter()
                    .enumerate()
                    .map(|(i, (glyph, key))| {
                        let target = id.to_owned();
                        action(key, cx, move |a, w, cx| {
                            a.select_topic_option(&target, key, w, cx)
                        })
                        .h(px(36.))
                        .flex_none()
                        .gap(px(10.))
                        .px(px(10.))
                        .rounded(px(6.))
                        .when(self.popup.option == Some(i), |v| v.bg(c.selected))
                        .hover(move |s| s.bg(c.selected))
                        .child(icon(glyph, 15., c.text))
                        .child(label(tr(key), 12., c.text))
                    }),
            )
    }
    pub(super) fn topic_key(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Cx) -> bool {
        if let Some(Panel::Topic(id)) = &self.panel {
            let opts = self.topic_options(id);
            let n = opts.len();
            let option = &mut self.popup.option;
            *option = Some(match k.key.as_str() {
                "home" => 0,
                "end" => n - 1,
                "up" => option.map_or(n - 1, |i| (i + n - 1) % n),
                "down" => option.map_or(0, |i| (i + 1) % n),
                "enter" | "space" => {
                    if let Some((_, key)) = option.and_then(|i| opts.get(i)) {
                        self.select_topic_option(&id.clone(), key, w, cx)
                    }
                    return true;
                }
                _ => return false,
            });
            return true;
        }
        if self.panel.is_none()
            && matches!(k.key.as_str(), "enter" | "space")
            && let Some(r) = self.receipts.iter().find(|r| r.focus.is_focused(w))
        {
            self.undo_archive(&r.id.clone(), w, cx);
            return true;
        }
        false
    }
}
