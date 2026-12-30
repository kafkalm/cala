//! Page transitions, dialog stack and focus restoration for the desktop window.
use super::*;

mod bootstrap;
mod poll;
mod render;
pub(super) use render::{BoardLayer, ChatLayer};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    #[default]
    Board,
    Settings(usize),
    Stats,
    Archive,
    Radar,
    Schedules,
    Setup(usize),
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Panel {
    Form,
    Forward,
    NewTool,
    SessionDelete,
    ProjectHistory,
    Lightbox,
    Context,
    Account,
    FileMenu,
    FileReview,
    RaceEntries,
    Discard(EntityId),
    RemoveAgent(String),
    Uninstall(&'static str),
    Search,
    Spaces,
    Notifications,
    StatProjects,
    StatRange,
    Resources,
    Quota,
    BoardMenu,
    Metrics,
    Preference(String),
    Route(String),
    SettingsHosts,
    RadarDialog,
    RadarSource(String),
    RadarHint,
    RadarChoice(bool),
    ExtensionInstall,
    ExtensionFilters,
    Destination(&'static str),
    Pair,
    Invite,
    Access,
    SwitchHost(String),
    Connector,
    Brand,
    Topic(String),
    Task(String),
    Project(String),
    Git(String),
    Changes(String),
    Sources(String),
    SourceMenu(String),
    Directory(String),
}
impl Cala {
    pub(crate) fn project_page_padding(&self, w: &Window) -> f32 {
        if self.stage_width(w) <= 740. {
            14.
        } else {
            34.
        }
    }
    pub(crate) fn project_page(&self, w: &Window) -> Div {
        col()
            .flex_1()
            .min_w_0()
            .h_full()
            .px(px(self.project_page_padding(w)))
            .py(px(34.))
            .gap(px(14.))
    }

    pub(crate) fn project(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.prefs.project = id.into();
        self.update_quota(false, w, cx);
        // Closing an open session also persists the selected project.
        if self.chat.is_none() {
            self.prefs.save_in_background(cx);
        }
        self.go(Page::Board, w, cx);
        self.filter_project();
    }
    // Tools and sessions bring their own content and focus, but leaving a
    // settings page must still release its device and any page-local queries.
    pub(crate) fn change_page(&mut self, page: Page, w: &mut Window, cx: &mut Cx) {
        self.global_tools = false;
        if matches!(self.page, Page::Setup(_) | Page::Settings(2..=4)) {
            self.leave_host(w, cx)
        }
        self.leave_project_settings();
        self.leave_radar();
        if self.page == Page::Schedules {
            self.leave_planner();
        }
        if page != Page::Archive {
            self.archived = None
        }
        if self.page == Page::Stats && page != Page::Stats {
            self.leave_stats()
        }
        self.brief = Default::default();
        self.preferences.detail.clear();
        self.preferences.tab = 0;
        self.page = page;
    }
    pub(crate) fn go(&mut self, page: Page, w: &mut Window, cx: &mut Context<Self>) {
        if self.panel == Some(Panel::Resources) {
            self.monitor.close()
        }
        if self.panel == Some(Panel::Search) {
            self.goto = Default::default()
        }
        if !self.receipts.is_empty() {
            self.receipts.clear();
            self.reindex()
        }
        self.close_chat(cx);
        self.clear_topic_rail();
        self.session_delete = Default::default();
        self.project_history = Default::default();
        self.popup.emoji = None;
        self.popup.directory = None;
        self.popup.project_picker = None;
        self.popup.forward = None;
        self.outbox.forward_key = None;
        self.popup.expanded_reference = None;
        self.change_page(page, w, cx);
        self.panel = None;
        if self.full_bot() || matches!(page, Page::Setup(_)) {
            self.close_bot(w, cx)
        } else if self.bot {
            self.load_bot_agent(w, cx)
        }
        self.error.clear();
        self.focus.focus(w, cx);
        self.page_data(w, cx);
        cx.notify()
    }
    pub(crate) fn dismiss(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.panel, Some(Panel::FileMenu | Panel::FileReview)) {
            self.close_review(w, cx);
            return;
        }
        if self.panel == Some(Panel::Resources) {
            self.monitor.close()
        }
        if self.panel == Some(Panel::Search) {
            self.goto = Default::default()
        }
        if matches!(
            self.panel,
            Some(Panel::Pair | Panel::Invite | Panel::Access)
        ) {
            self.close_access(w, cx)
        }
        if self.panel == Some(Panel::RadarDialog) {
            self.close_radar_dialog()
        }
        if self.panel == Some(Panel::Connector) {
            self.close_connector(w, cx)
        }
        if self.panel == Some(Panel::Account) {
            self.cancel_account(w, cx)
        }
        if matches!(self.panel, Some(Panel::Form | Panel::ProjectHistory)) {
            self.close_form(cx)
        }
        self.popup.emoji = None;
        self.popup.image = None;
        self.popup.selection = None;
        self.session_delete = Default::default();
        self.project_history = Default::default();
        self.popup.sources = Default::default();
        self.popup.changes = Default::default();
        self.popup.directory = None;
        self.popup.project_picker = None;
        self.popup.forward = None;
        self.outbox.forward_key = None;
        self.popup.expanded_reference = None;
        self.completions.clear();
        self.panel = None;
        self.error.clear();
        if let Some(previous) = self.popup.return_focus.take().and_then(|f| f.upgrade()) {
            previous.focus(w, cx)
        } else {
            self.focus.focus(w, cx)
        }
        cx.notify()
    }
    pub(crate) fn back(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.panel == Some(Panel::Forward) && self.busy {
            return;
        }
        if self.busy
            && matches!(
                self.panel,
                Some(Panel::SessionDelete | Panel::ProjectHistory)
            )
        {
            return;
        }
        if self.close_install_info(cx) {
            return;
        }
        if self.popup.emoji.is_some() {
            self.close_emoji(w, cx);
            return;
        }
        if matches!(self.panel, Some(Panel::RadarChoice(_))) {
            self.panel = Some(Panel::RadarDialog);
            cx.notify();
            return;
        }
        if self.panel == Some(Panel::Resources) && self.monitor.back(w, cx) {
            cx.notify();
            return;
        }
        if self.uninstalling_connector() || self.back_access(w, cx) {
            return;
        }
        if self.back_search(w, cx) {
            return;
        }
        if self.busy
            && matches!(
                self.panel,
                Some(
                    Panel::RadarDialog
                        | Panel::ExtensionInstall
                        | Panel::Form
                        | Panel::Account
                        | Panel::Connector
                        | Panel::RemoveAgent(_)
                )
            )
        {
            return;
        }
        if self.panel.is_none() && self.voice.has_audio() {
            self.voice.cancel();
            cx.notify();
            return;
        }
        if self.panel == Some(Panel::Form) && self.back_form_picker(w, cx) {
            return;
        }
        if self.panel == Some(Panel::Form) && self.form.prompt.is_some() {
            if self.close_race_discussion(w, cx) {
                return;
            }
            // Cancelling a new topic or task ends this draft. Only an
            // interrupted editor should offer it again on restart.
            self.complete_form(w, cx)
        } else if self.panel.is_some() {
            self.dismiss(w, cx)
        } else if self.global_tools {
            self.hide_tools(w, cx)
        } else if self.bot_has_focus(w, cx) {
            self.bot_back(w, cx)
        } else if self.has_pending_removal() {
            self.cancel_removal(w, cx)
        } else if self.chat.as_ref().is_some_and(|ch| ch.find.open) {
            self.toggle_find(false, w, cx)
        } else if self.empty_topic_visible() {
            self.close_topic_rail(w, cx)
        } else if self.bot && self.chat.is_none() {
            self.bot_back(w, cx)
        } else if self.split.is_some() {
            self.close_child(w, cx)
        } else if self
            .chat
            .as_mut()
            .is_some_and(|ch| ch.related.close_inspector())
        {
            cx.notify()
        } else if self.chat.is_some() {
            self.leave_session(w, cx)
        } else if self.back_project_settings(w, cx) {
            return;
        } else if !self.preferences.detail.is_empty() {
            self.voice.clear();
            self.preferences.detail.clear()
        } else if !matches!(self.page, Page::Setup(_)) {
            self.go(Page::Board, w, cx)
        }
        cx.notify();
    }
}
