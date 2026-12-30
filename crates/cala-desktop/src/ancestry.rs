//! A fork sees only the parent's events up to its fixed Core cutoff. Older
//! pages share the outer virtual list, but never count as turns in this task.
use super::*;
use session::Chat;
use transcript::Transcript;

#[derive(Default)]
pub(crate) struct Ancestry {
    id: String,
    cutoff: i64,
    open: bool,
    busy: bool,
    error: String,
    history: Transcript,
    pub visible: usize,
}
impl Ancestry {
    pub fn new(t: &Value) -> Self {
        if t.s("fork_from").is_empty() {
            return Self::default();
        }
        Self::fork(
            forms::qualified(&owner(t.s("id")), &forms::native_id(t.s("fork_from"))),
            t.n("fork_at"),
        )
    }
    pub(crate) fn fork(id: String, cutoff: i64) -> Self {
        Self {
            id,
            cutoff,
            ..Self::default()
        }
    }
}
impl Chat {
    pub(crate) fn history_from(&self, index: usize) -> Option<&[transcript::Message]> {
        if index < self.prefix() {
            self.parent.history.rows.get(index.checked_sub(1)?..)
        } else {
            self.transcript.rows.get(index - self.prefix()..)
        }
    }
    pub(super) fn message_turn(&self, index: usize) -> usize {
        if index < self.prefix() {
            self.parent.history.turn_at(index - 1)
        } else {
            self.transcript.turn_at(index - self.prefix())
        }
    }
    pub fn prefix(&self) -> usize {
        self.parent.visible
    }
    pub fn sync_parent(&mut self, board: &Board, compare: bool) {
        let p = &mut self.parent;
        let show = !compare
            && !self.transcript.older
            && !p.id.is_empty()
            && p.cutoff > 0
            && !board.task(&p.id).is_null();
        let count = if show {
            1 + if p.open { p.history.rows.len() } else { 0 }
        } else {
            0
        };
        if p.visible == count {
            return;
        }
        let at = self.list.logical_scroll_top();
        let pinned = self.list.is_following_tail();
        self.list.splice(0..p.visible, count);
        if pinned {
            self.list.scroll_to_end()
        } else if at.item_ix == 0 && p.visible != 0 && count != 0 {
            self.list.scroll_to(at)
        }
        p.visible = count;
        if self.list.item_count() > count {
            self.list.remeasure_items(count..count + 1)
        }
    }
}
impl Cala {
    pub(crate) fn parent_state(&self, state: &mut Value) {
        if let Some(chat) = &self.chat {
            let p = &chat.parent;
            state["ancestor"] = json!(p.visible > 0);
            state["parent_open"] = json!(p.open);
            state["parent_loading"] = json!(p.busy);
            state["parent_turns"] = json!(p.history.prompts.len());
            state["parent_more"] = json!(p.history.older);
            state["parent_cutoff"] = json!(p.history.last <= p.cutoff)
        }
    }
    pub(crate) fn older_parent(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = &mut self.chat else { return };
        let field = ch.input.entity_id();
        let p = &mut ch.parent;
        if !p.open || p.busy || p.visible == 0 || (!p.history.older && p.history.first != 0) {
            return;
        }
        let before = if p.history.first == 0 {
            p.cutoff + 1
        } else {
            p.history.first
        };
        let path = session::history_route(&p.id, &format!("before={before}"));
        p.busy = true;
        p.error.clear();
        ch.list.remeasure_items(0..1);
        self.job(
            w,
            cx,
            move |core| transcript::EventPage::read(&core, &path),
            move |a, value, _, cx| {
                let Some(chat) = a.chat_by_field(field) else {
                    return;
                };
                let p = &mut chat.parent;
                p.busy = false;
                match value {
                    Ok(page) => {
                        if p.history.first == 0 {
                            p.history.apply(&page);
                        } else if p.visible > 1 {
                            session::prepend_history(&chat.list, &mut p.history, 1, &page);
                            p.visible = 1 + p.history.rows.len()
                        } else {
                            p.history.prepend(&page);
                        }
                    }
                    Err(e) => p.error = e.to_string(),
                }
                if p.visible > 0 {
                    chat.list.remeasure_items(0..1)
                }
                cx.notify()
            },
        );
        cx.notify()
    }
    pub(crate) fn ancestry_row(
        &self,
        ch: &Chat,
        index: usize,
        width: f32,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let c = self.colors;
        let p = &ch.parent;
        let inset = if ch.full { 16. } else { 20. };
        let task = self.board.task(&p.id);
        let mut wrap = col().px(px(inset)).w_full();
        if index == 0 {
            let open = p.open;
            let id = p.id.clone();
            let label_text = format!("{} · {}", tr("forkFrom"), title(task));
            let summary = action("ancestor", cx, |a, w, cx| {
                let Some(ch) = &mut a.chat else { return };
                ch.parent.open = !ch.parent.open;
                ch.list.remeasure_items(0..1);
                if ch.parent.open && ch.parent.history.first == 0 {
                    a.older_parent(w, cx)
                }
                cx.notify()
            })
            .aria_label(label_text.clone())
            .aria_expanded(open)
            .flex_1()
            .min_w_0()
            .h(px(30.))
            .gap(px(2.))
            .child(label(if open { "▼" } else { "▶" }, ty::SYMBOL, c.sub))
            .child(label(label_text, ty::CONTROL, c.sub).flex_1());
            let jump = action("open-parent", cx, move |a, w, cx| {
                a.open_relative(&id, w, cx)
            })
            .h(px(30.))
            .gap(px(3.))
            .child(label(tr("forkParent"), ty::CONTROL, c.sub))
            .child(icon("arrow-up-right", 12., c.sub));
            wrap = wrap
                .pt(px(inset + 8.))
                .child(row().gap(px(12.)).child(summary).child(jump));
            if open && (p.busy || !p.error.is_empty() || p.history.older) {
                let text = if p.busy {
                    tr("loading")
                } else if p.error.is_empty() {
                    tr("loadMore")
                } else {
                    p.error.clone()
                };
                wrap = wrap.child(
                    action("parent-page", cx, Self::older_parent)
                        .py(px(6.))
                        .child(label(
                            text,
                            ty::CONTROL,
                            if p.error.is_empty() { c.sub } else { c.red },
                        )),
                )
            }
            return wrap.when(p.visible == 1, |v| v.pb(px(16.)));
        }
        let msg = &p.history.rows[index - 1];
        let last = index + 1 == p.visible;
        self.chat_message(ch, msg, index, width, w, cx)
            .pt(px(0.))
            .pb(px(if last { 16. } else { 0. }))
    }
}
