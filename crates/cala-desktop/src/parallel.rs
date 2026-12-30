//! The input that owns focus is the delivery target. Both panes retain their
//! own transcript, requests, drafts and position while sharing one Core.
use super::*;
use session::Chat;

pub(super) struct Split {
    pub held: Chat,
    pub main: String,
}
impl Cala {
    pub(crate) fn peer(&self, id: &str) -> Option<&Chat> {
        self.split
            .as_ref()
            .map(|p| &p.held)
            .filter(|ch| ch.id == id)
            .or_else(|| self.race.as_ref()?.held.get(id))
    }
    pub(crate) fn peer_mut(&mut self, id: &str) -> Option<&mut Chat> {
        self.split
            .as_mut()
            .map(|p| &mut p.held)
            .filter(|ch| ch.id == id)
            .or_else(|| self.race.as_mut()?.held.get_mut(id))
    }
    pub(crate) fn chat_mut(&mut self, id: &str) -> Option<&mut Chat> {
        if self.chat.as_ref().is_some_and(|ch| ch.id == id) {
            self.chat.as_mut()
        } else {
            self.peer_mut(id)
        }
    }
    pub(super) fn parallel_state(&self, state: &mut Value, cx: &App) {
        state["split_session"] = json!(self.split.is_some());
        if let Some(main) = self.main_chat()
            && (self.split.is_some() || main.related.inspecting())
        {
            state["split_ratio"] = json!((main.side_share * 100.).round() as u32);
        }
        if let Some(split) = &self.split
            && let Some(ch) = &self.chat
        {
            state["split_main"] = json!(ch.id == split.main);
            state["other_draft"] = json!(split.held.input.read(cx).value().chars().count());
            state["other_turns"] = json!(split.held.transcript.prompts.len());
            state["other_status"] = self.board.task(&split.held.id)["status"].clone()
        }
    }
    pub(super) fn main_chat(&self) -> Option<&Chat> {
        self.split
            .as_ref()
            .filter(|p| p.main == p.held.id)
            .map(|p| &p.held)
            .or(self.chat.as_ref())
    }
    pub(super) fn main_chat_mut(&mut self) -> Option<&mut Chat> {
        self.split
            .as_mut()
            .filter(|p| p.main == p.held.id)
            .map(|p| &mut p.held)
            .or(self.chat.as_mut())
    }
    pub(super) fn child_chat(&self) -> Option<&Chat> {
        let p = self.split.as_ref()?;
        if p.main == p.held.id {
            self.chat.as_ref()
        } else {
            Some(&p.held)
        }
    }
    fn save_pane(&mut self, cx: &mut Cx) {
        self.save_session_state(cx);
        self.voice.clear();
        self.completions.clear();
        if let Some(chat) = self.chat.as_mut() {
            chat.tools.hide(cx)
        }
    }
    pub(crate) fn activate_pane(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        if !self.split.as_ref().is_some_and(|p| p.held.id == id) {
            return;
        }
        self.save_pane(cx);
        if let (Some(ch), Some(split)) = (&mut self.chat, &mut self.split) {
            std::mem::swap(ch, &mut split.held);
            self.read_meter(true, w, cx);
            self.poll_configuration(w, cx);
            self.predict(w, cx);
            cx.notify()
        }
    }
    pub(crate) fn release_child(&mut self, cx: &mut Cx) {
        let Some(mut p) = self.split.take() else {
            return;
        };
        if p.held.id == p.main {
            self.save_pane(cx);
            std::mem::swap(self.chat.as_mut().unwrap(), &mut p.held)
        }
        self.retain_session_tools(p.held, cx);
        if let Some(ch) = &self.chat {
            ch.list.remeasure()
        }
    }
    pub(super) fn close_child(&mut self, w: &mut Window, cx: &mut Cx) {
        self.resize_session(w, cx);
        self.release_child(cx);
        if let Some(ch) = &self.chat {
            ch.input.update(cx, |s, cx| s.focus(w, cx));
            self.read_meter(true, w, cx);
            self.poll_configuration(w, cx)
        }
        cx.notify()
    }
    pub(super) fn open_child(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = &self.chat else { return };
        if !ch.full
            || self.stage_width(w) < 720.
            || self.comparing()
            || self.child_chat().is_some_and(|child| child.id == ch.id)
        {
            return self.open_relative(id, w, cx);
        }
        if self.child_chat().is_some_and(|child| child.id == id) {
            self.activate_pane(id, w, cx);
            if let Some(ch) = &self.chat {
                ch.input.update(cx, |s, cx| s.focus(w, cx))
            }
            return;
        }
        self.resize_session(w, cx);
        self.release_child(cx);
        // The held parent won't receive layout updates until it becomes active again.
        self.sync_default_explorer(false, w, cx);
        self.save_pane(cx);
        let next = self.make_chat(id, true, w, cx);
        let mut parent = self.chat.replace(next).unwrap();
        parent.tools.opening = None;
        parent.show_tools = false;
        parent.list.remeasure();
        self.split = Some(Split {
            main: parent.id.clone(),
            held: parent,
        });
        self.start_chat(id, w, cx);
        if let Some(ch) = &self.chat {
            ch.input.update(cx, |s, cx| s.focus(w, cx))
        }
        cx.notify()
    }
    pub(crate) fn poll_pair(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(p) = &self.split else { return };
        let ch = &p.held;
        let task = self.board.task(&ch.id);
        if ch.needs_events(task) {
            self.fetch_for(ch.id.clone(), false, w, cx)
        }
    }
    pub(super) fn sync_pair(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(p) = &self.split else { return };
        if self.stage_width(w) < 720.
            || self.board.task(&p.held.id).is_null()
            || self
                .chat
                .as_ref()
                .is_some_and(|ch| !ch.full || self.board.task(&ch.id).is_null())
            || self.comparing()
        {
            self.close_child(w, cx);
            return;
        }
        let ch = &mut self.split.as_mut().unwrap().held;
        ch.apply_slice(&mut self.prefs, false, w, cx);
        ch.sync_parent(&self.board, false);
    }
}
