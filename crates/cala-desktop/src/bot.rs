//! Native workspace assistant. The full sheet covers the current workspace.
//! Docking keeps the same draft, read position, inspector and active session.
use super::*;
use forms::{native_id, qualified};

mod collections;
mod feed;
use collections::Filter;
use conversation::{job_icon, step};
mod client;
mod connect;
mod conversation;
mod deliveries;
mod history;
mod markup;
mod overview;
mod preferences;
mod schedules;
mod surface;

#[derive(Default, Clone, Copy, PartialEq, Debug)]
enum Pane {
    #[default]
    Pulse,
    Search,
    Settings,
    Jobs,
    Files,
    Schedules,
    Memory,
}
impl Pane {
    fn parent(self) -> Option<Self> {
        match self {
            Self::Jobs | Self::Files | Self::Schedules => Some(Self::Pulse),
            Self::Memory => Some(Self::Settings),
            _ => None,
        }
    }
}
#[derive(Clone, Debug)]
enum Detail {
    File(String),
    Plan(String),
    Edit(Value),
    Entry(Value),
}
#[derive(Default)]
struct Navigation {
    pane: Pane,
    hidden: bool,
    side: bool,
    auxiliary: bool,
    stack: Vec<Detail>,
}
impl Navigation {
    fn shown(&self) -> Option<Pane> {
        if (self.side && !self.auxiliary) || self.hidden {
            None
        } else {
            Some(self.pane)
        }
    }
    fn active(&self) -> Option<Pane> {
        self.shown().map(|p| p.parent().unwrap_or(p))
    }
    fn show_chat(&mut self) {
        self.auxiliary = false
    }
    fn hide(&mut self) {
        if self.side {
            self.show_chat()
        } else {
            self.hidden = true
        }
    }
}
#[derive(Default)]
pub struct Assistant {
    pub(crate) draft: Option<Entity<TextareaState>>,
    nav: Navigation,
    feed: feed::Feed,
    list: Option<ListState>,
    rows: Vec<conversation::Row>,
    previous_prefix: usize,
    pub(crate) page_changed: bool,
    highlight: Option<(String, std::time::Instant)>,
    quote: Value,
    error: String,
    failed: Option<(String, Value)>,
    pub(crate) sending: bool,
    agent_host: String,
    host_drafts: HashMap<String, (Entity<TextareaState>, Value)>,
    expanded: Option<String>,
    focus: Option<FocusHandle>,
    overview: overview::Overview,
    find: collections::Find,
    collections: HashMap<&'static str, collections::Results>,
    files: deliveries::Files,
    schedules: schedules::Schedules,
    history: history::History,
    settings: preferences::Settings,
    pub(crate) forms: surface::Forms,
    client: client::Client,
}
impl Assistant {
    fn chat_visible(&self) -> bool {
        !self.nav.side || self.nav.shown().is_none()
    }
    fn first(&self) -> bool {
        self.feed.loaded() && self.feed.entries.is_empty()
    }
    fn dock(&mut self, side: bool) {
        self.nav.side = side;
        if side {
            self.nav.show_chat();
            if let Some(view) = self.files.view() {
                view.frame(Bounds::default())
            }
        }
        if let Some(list) = &self.list {
            list.remeasure()
        }
    }
}
fn mark(size: f32, c: Colors, cx: &App) -> impl IntoElement {
    use std::{cell::RefCell, sync::Arc};
    thread_local! {static ICONS:RefCell<[Option<Arc<RenderImage>>;2]>=const{RefCell::new([None,None])};}
    let image = ICONS.with_borrow_mut(|v| {
        v[usize::from(c.dark)]
            .get_or_insert_with(|| {
                let data = Assets
                    .load(if c.dark {
                        "puffin-dark.svg"
                    } else {
                        "puffin.svg"
                    })
                    .unwrap()
                    .unwrap();
                Image::from_bytes(ImageFormat::Svg, data.into_owned())
                    .to_image_data(cx.svg_renderer())
                    .unwrap()
            })
            .clone()
    });
    img(image).size(px(size)).flex_none()
}
fn tint(c: Colors) -> Hsla {
    rgb(if c.dark { 0x163736 } else { 0xeaedf5 }).into()
}

fn destination_button(
    button: Stateful<Div>,
    caption: String,
    c: Colors,
    applied: bool,
) -> Stateful<Div> {
    button
        .aria_label(caption.clone())
        .py(px(8.))
        .px(px(12.))
        .gap(px(8.))
        .bg(tint(c))
        .hover(move |s| s.bg(c.selected))
        .rounded(px(9.))
        .child(strong(caption, 13., c.accent).line_height(px(18.2)))
        .child(icon(
            "arrow-up-right",
            14.,
            if applied { c.done } else { c.accent },
        ))
}

fn pane_bg(c: Colors) -> Hsla {
    rgb(if c.dark { 0x252527 } else { 0xf4f4f6 }).into()
}
fn stamp(at: i64) -> String {
    let Some(d) =
        chrono::DateTime::from_timestamp_millis(at).map(|d| d.with_timezone(&chrono::Local))
    else {
        return String::new();
    };
    let day = if d.date_naive() == chrono::Local::now().date_naive() {
        tr("today")
    } else if tr("today") == "今天" {
        d.format("%-m月%-d日").to_string()
    } else {
        d.format("%b %-d").to_string()
    };
    format!("{} {}", day, d.format("%H:%M"))
}
fn zone() -> String {
    iana_time_zone::get_timezone().unwrap_or_else(|_| "UTC".into())
}
impl Cala {
    pub(crate) fn restore_bot_after_tools(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.bot && self.assistant.nav.side {
            self.assistant.dock(true);
            self.focus_bot(w, cx)
        }
    }
    pub(crate) fn dock_on_reveal(&mut self) {
        // Selecting a job while already docked keeps the overview in place.
        if self.full_bot() {
            self.assistant.dock(true)
        }
    }
    pub(crate) fn full_bot(&self) -> bool {
        self.bot && !self.assistant.nav.side
    }
    pub(crate) fn bot_space(&self, w: &Window) -> f32 {
        if self.bot && self.assistant.nav.side && !self.tools_visible() {
            (f32::from(w.viewport_size().width) * 0.32)
                .round()
                .clamp(380., 500.)
        } else {
            0.
        }
    }
    pub(crate) fn bot_has_focus(&self, w: &Window, cx: &App) -> bool {
        self.full_bot()
            || self.bot
                && self
                    .assistant
                    .focus
                    .as_ref()
                    .is_some_and(|f| f.contains_focused(w, cx))
    }
    fn switch_bot_draft(&mut self, host: &str, w: &mut Window, cx: &mut Cx) {
        let b = &mut self.assistant;
        if b.agent_host != host
            && let Some(input) = b.draft.take()
        {
            b.host_drafts
                .insert(b.agent_host.clone(), (input, b.quote.take()));
            if let Some((input, quote)) = b.host_drafts.remove(host) {
                b.draft = Some(input);
                b.quote = quote;
            }
        }
        if self.assistant.draft.is_none() {
            let input = cx.new(|cx| {
                TextareaState::new(w, cx)
                    .auto_grow(1, 10)
                    .placeholder(tr("botAsk"))
            });
            cx.subscribe(&input, |a, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    a.voice.clear_bot_error()
                }
                cx.notify()
            })
            .detach();
            self.assistant.draft = Some(input)
        }
    }
    fn focus_bot(&self, w: &mut Window, cx: &mut Cx) {
        if let Some(input) = &self.assistant.draft {
            input.update(cx, |s, cx| s.focus(w, cx))
        }
    }
    pub(crate) fn close_bot(&mut self, w: &mut Window, cx: &mut Cx) {
        if !self.bot {
            return;
        }
        self.bot = false;
        self.voice.clear();
        let bot = &mut self.assistant;
        bot.feed.reset();
        bot.schedules.leave();
        bot.settings = Default::default();
        bot.list = None;
        bot.rows = vec![];
        bot.previous_prefix = 0;
        bot.page_changed = false;
        bot.history = Default::default();
        bot.expanded = None;
        bot.nav.side = false;
        bot.nav.show_chat();
        bot.forms = Default::default();
        bot.files.release();
        self.queries.remove("bot-file");
        bot.overview = Default::default();
        bot.collections.clear();
        bot.find = Default::default();
        if let Some(ch) = &self.chat {
            ch.list.remeasure();
            ch.input.update(cx, |s, cx| s.focus(w, cx))
        } else {
            self.focus.focus(w, cx)
        }
        self.refresh_bot(w, cx);
        cx.notify();
    }
    pub(crate) fn leave_full_bot(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.full_bot() {
            self.close_bot(w, cx)
        }
    }
    pub(crate) fn toggle_bot(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.full_bot() {
            self.close_bot(w, cx);
            return;
        }
        self.dismiss(w, cx);
        if !self.bot {
            self.bot = true;
            self.assistant.feed.reset();
            self.assistant.focus = Some(cx.focus_handle());
            self.init_bot_list(cx);
            self.rebuild_bot(cx);
            self.load_bot_agent(w, cx);
            self.refresh_bot(w, cx);
            self.refresh_bot_panel(true, w, cx)
        }
        self.assistant.dock(false);
        self.focus_bot(w, cx);
        cx.notify()
    }
    pub(crate) fn show_bot_chat(&mut self, w: &mut Window, cx: &mut Cx) {
        if !self.full_bot() {
            self.toggle_bot(w, cx)
        }
        self.assistant.nav.show_chat();
        self.focus_bot(w, cx);
        cx.notify()
    }
    fn dock_bot(&mut self, w: &mut Window, cx: &mut Cx) {
        self.assistant.dock(!self.assistant.nav.side);
        if self.assistant.nav.side && self.page == Page::Board {
            // The board is visible again. Its cached counts and Git state
            // can predate a full-screen bot conversation or an idle window.
            self.poll_board(false, w, cx);
        }
        if let Some(ch) = &mut self.chat {
            if self.assistant.nav.side {
                ch.full = true;
            }
            ch.list.remeasure()
        }
    }
    fn open_bot_pane(&mut self, p: Pane, w: &mut Window, cx: &mut Cx) {
        if p != Pane::Jobs {
            self.assistant.overview.group.clear()
        }
        self.assistant.find = Default::default();
        let nav = &mut self.assistant.nav;
        nav.hidden = false;
        nav.auxiliary = true;
        nav.pane = p;
        nav.stack.clear();
        self.refresh_bot_panel(true, w, cx);
        cx.notify()
    }
    fn inspect_bot(&mut self, d: Detail, w: &mut Window, cx: &mut Cx) {
        let nav = &mut self.assistant.nav;
        if nav.shown().is_none() {
            nav.pane = match &d {
                Detail::File(_) => Pane::Files,
                Detail::Entry(_) => Pane::Search,
                _ => Pane::Schedules,
            };
            nav.stack.clear();
        }
        nav.hidden = false;
        nav.auxiliary = true;
        nav.stack.push(d);
        self.refresh_bot_panel(true, w, cx);
        cx.notify();
    }
    fn previous_bot(&mut self, w: &mut Window, cx: &mut Cx) {
        let nav = &mut self.assistant.nav;
        if nav.stack.pop().is_some() {
            self.refresh_bot_panel(true, w, cx)
        } else if let Some(parent) = nav.pane.parent() {
            self.open_bot_pane(parent, w, cx)
        } else {
            nav.hide();
            self.focus_bot(w, cx)
        }
    }
    pub(crate) fn bot_back(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.assistant.find.open.take().is_some() {
            return;
        }
        let bot = &mut self.assistant;
        if bot.nav.shown().is_some()
            && (bot.nav.side || !bot.nav.stack.is_empty() || bot.nav.pane.parent().is_some())
        {
            self.previous_bot(w, cx)
        } else if !bot.quote.is_null()
            && bot
                .draft
                .as_ref()
                .is_some_and(|s| s.focus_handle(cx).is_focused(w))
        {
            bot.quote = Value::Null
        } else if bot.nav.shown().is_some_and(|p| p != Pane::Pulse) {
            self.open_bot_pane(Pane::Pulse, w, cx)
        } else {
            self.close_bot(w, cx)
        }
    }
    fn quote_bot(&mut self, name: &str, flow: &str, reference: &str, w: &mut Window, cx: &mut Cx) {
        self.assistant.quote = json!({"name":name,"flow":flow,"reference":reference});
        self.assistant.nav.show_chat();
        self.focus_bot(w, cx)
    }
    pub(crate) fn send_bot(&mut self, w: &mut Window, cx: &mut Cx) {
        let bot = &self.assistant;
        let Some(input) = &bot.draft else { return };
        if !self.bot || bot.sending || input.read(cx).is_composing() {
            return;
        }
        let text = input.read(cx).value().to_string();
        if text.trim().is_empty() {
            return;
        }
        if let Some((host, body)) = &bot.failed
            && body.s("text") == text
            && body.s("flow") == native_id(bot.quote.s("flow"))
            && body.s("reference") == native_id(bot.quote.s("reference"))
            && *host
                == owner(first(
                    bot.quote.s("flow"),
                    first(bot.quote.s("reference"), &self.prefs.project),
                ))
        {
            self.post_bot(host.clone(), body.clone(), true, w, cx);
            return;
        }
        self.submit_bot(&text, bot.quote.clone(), false, true, w, cx)
    }
    pub(crate) fn submit_bot(
        &mut self,
        text: &str,
        quote: Value,
        voice: bool,
        clear: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if self.assistant.sending || text.trim().is_empty() {
            return;
        }
        let flow = quote.s("flow");
        let reference = quote.s("reference");
        let project = &self.prefs.project;
        let host = owner(first(flow, first(reference, project)));
        let mut body = json!({"id":uuid::Uuid::new_v4().to_string(),"text":text,"voice":voice,"home":flow.is_empty(),"zone":zone()});
        if let Some(selection) = self.data("bot-agent")["selection"].as_object() {
            body.as_object_mut().unwrap().extend(selection.clone());
        } else {
            body["agent"] = json!("codex")
        }
        if flow.is_empty() {
            body["space"] = json!(self.prefs.space);
            if !project.is_empty() {
                body["project"] = json!(native_id(project));
                let project_host = owner(project);
                if project_host != host {
                    body["host"] = json!(first(&project_host, &self.assistant.feed.home));
                }
            }
        } else {
            body["flow"] = json!(native_id(flow))
        }
        if !reference.is_empty() {
            body["reference"] = json!(native_id(reference))
        }
        if quote["retryOf"].is_number() {
            body["retryOf"] = quote["retryOf"].clone()
        }
        body["client"] = self.bot_context();
        self.post_bot(host, body, clear, w, cx);
    }
    fn post_bot(&mut self, host: String, body: Value, clear: bool, w: &mut Window, cx: &mut Cx) {
        if self.assistant.sending {
            return;
        }
        if self.assistant.feed.offline(&host) {
            self.assistant.error = tr("deviceOffline");
            self.assistant.failed = Some((host, body));
            cx.notify();
            return;
        }
        self.assistant.failed = None;
        self.assistant.error.clear();
        self.assistant.sending = true;
        let route = routed(&host, "bot/send");
        let key = body.s("id").to_owned();
        let payload = body.clone();
        let draft_host = self.assistant.agent_host.clone();
        let original_quote = self.assistant.quote.clone();
        self.job(
            w,
            cx,
            move |api| api.send("POST", &route, payload, Some(&key)),
            move |a, res, w, cx| {
                a.assistant.sending = false;
                match res {
                    Ok(_) => {
                        if clear {
                            let bot = &mut a.assistant;
                            let draft = if bot.agent_host == draft_host {
                                bot.draft.as_ref().map(|input| (input, &mut bot.quote))
                            } else {
                                bot.host_drafts
                                    .get_mut(&draft_host)
                                    .map(|(input, quote)| (&*input, quote))
                            };
                            if let Some((input, quote)) = draft
                                && *quote == original_quote
                                && input.read(cx).value() == body.s("text")
                                && native_id(quote.s("flow")) == body.s("flow")
                                && native_id(quote.s("reference")) == body.s("reference")
                            {
                                input.update(cx, |s, cx| s.set_value("", w, cx));
                                *quote = Value::Null;
                            }
                        }
                        a.wake_bot_client(host, w, cx);
                        a.refresh_bot(w, cx);
                        if a.bot && a.assistant.agent_host == draft_host {
                            a.bot_latest(w, cx);
                            a.focus_bot(w, cx)
                        }
                    }
                    Err(e) => {
                        a.assistant.failed = Some((host, body));
                        a.assistant.error = e.to_string();
                    }
                }
                cx.notify()
            },
        );
        cx.notify();
    }
    fn retry_bot(&mut self, w: &mut Window, cx: &mut Cx) {
        self.assistant.error.clear();
        if let Some((host, body)) = self.assistant.failed.take() {
            self.post_bot(host, body, true, w, cx)
        } else {
            self.refresh_bot(w, cx);
            self.refresh_bot_panel(true, w, cx)
        }
    }
}

impl Cala {
    pub(crate) fn bot_trigger(&self, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let n = self.assistant.feed.unread();
        let hint = if n == 0 {
            format!("Cala Bot   {}", self.prefs.hint("bot"))
        } else {
            format!(
                "Cala Bot · {}",
                tr("botUnread").replace("{count}", &n.to_string())
            )
        };
        action("bot", cx, Self::toggle_bot)
            .aria_label(if n > 0 {
                hint.clone()
            } else {
                "Cala Bot".into()
            })
            .aria_expanded(self.bot)
            .relative()
            .size(px(36.))
            .flex_none()
            .rounded(px(10.))
            .justify_center()
            .hover(move |s| s.bg(c.selected))
            .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(hint.clone()).build(w, cx))
            .when_else(
                self.bot,
                |v| {
                    v.border_1()
                        .border_color(c.accent.opacity(0.55))
                        .bg(c.accent.opacity(0.08))
                        .child(mark(28., c, cx))
                },
                |v| v.child(icon("puffin", 19., c.sub)),
            )
            .when(n > 0, |v| {
                v.child(
                    row()
                        .absolute()
                        .top(px(-4.))
                        .right(px(-3.))
                        .min_w(px(16.))
                        .h(px(16.))
                        .px(px(3.))
                        .rounded_full()
                        .justify_center()
                        .bg(rgb(0x467eda))
                        .child(strong(
                            if n > 99 { "99+".into() } else { n.to_string() },
                            11.,
                            rgb(0xffffff).into(),
                        )),
                )
            })
    }
    fn bot_heading(&self, width: f32, cx: &Cx) -> Div {
        let nav = &self.assistant.nav;
        let c = self.colors;
        let side = nav.side;
        let shown = nav.shown().is_some();
        let mut header = row()
            .h(px(if side { 62. } else { 66. }))
            .flex_none()
            .when(side, |v| {
                v.px(px(10.)).gap(px(2.)).when(shown, |v| {
                    v.bg(pane_bg(c)).child(
                        tool("bot-nav-back", "chevron-left", c, cx, Self::previous_bot)
                            .tool_label(tr("back"))
                            .size(px(34.)),
                    )
                })
            })
            .child(
                strong("Cala Bot", if side { 17. } else { 19. }, c.text)
                    .font_weight(FontWeight(650.))
                    .pl(px(if side { 4. } else { 24. })),
            )
            .child(spacer());
        let mut menu = row()
            .h_full()
            .gap(px(if side { 2. } else { 4. }))
            .flex_none()
            .when(!side, |v| {
                v.w(px(width))
                    .px(px(12.))
                    .border_l_1()
                    .border_color(if shown {
                        c.seam.opacity(0.8)
                    } else {
                        transparent_black()
                    })
                    .when(shown, |v| v.bg(pane_bg(c)))
            });
        for (key, symbol, pane) in [
            ("botSearch", "search", Pane::Search),
            ("overview", "layers", Pane::Pulse),
            ("settings", "settings", Pane::Settings),
        ] {
            let active = nav.active() == Some(pane);
            menu = menu.child(
                action(key, cx, move |a, w, cx| {
                    if active {
                        a.assistant.nav.hide();
                        a.focus_bot(w, cx)
                    } else {
                        a.open_bot_pane(pane, w, cx)
                    }
                })
                .size(px(34.))
                .rounded(px(9.))
                .justify_center()
                .hover(move |s| s.bg(c.selected))
                .when(active, |v| v.bg(tint(c)))
                .tool_label(tr(key))
                .child(icon(symbol, 17., if active { c.accent } else { c.sub })),
            )
        }
        menu = menu
            .child(if side {
                div().w(px(1.)).h(px(16.)).mx(px(2.)).bg(c.seam)
            } else {
                spacer()
            })
            .child(
                tool(
                    "bot-dock",
                    if side { "maximize-2" } else { "panel-right" },
                    c,
                    cx,
                    Self::dock_bot,
                )
                .size(px(34.))
                .rounded(px(9.))
                .tool_label(tr(if side { "botExpand" } else { "botSide" })),
            )
            .child(
                tool("bot-close", "x", c, cx, Self::close_bot)
                    .tool_label(tr("close"))
                    .size(px(34.))
                    .rounded(px(9.)),
            );
        if shown && !side {
            menu = menu.relative().child(self.bot_rule())
        }
        header = header.child(menu);
        if shown && side {
            header = header.relative().child(self.bot_rule())
        }
        header
    }
    fn bot_rule(&self) -> Div {
        div()
            .absolute()
            .left(px(20.))
            .right(px(20.))
            .bottom_0()
            .h(px(1.))
            .bg(self.colors.seam.opacity(0.8))
    }
    fn bot_panel_width(&self, w: &Window) -> f32 {
        if self.assistant.nav.side {
            self.bot_space(w)
        } else {
            (self.stage_width(w) * 0.37).clamp(308., 378.).round()
        }
    }
    pub(crate) fn bot_view(&self, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let bot = &self.assistant;
        let side = bot.nav.side;
        let width = self.bot_panel_width(w);
        let mut sheet = col()
            .id("bot-sheet")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(c.surface)
            .track_focus(bot.focus.as_ref().unwrap())
            .text_size(px(14.))
            .line_height(px(21.))
            .child(self.bot_heading(width, cx));
        let mut body = row().flex_1().min_h_0().items_stretch();
        if bot.chat_visible() || self.schedule_open() {
            body = body.child(
                col()
                    .flex_1()
                    .h_full()
                    .children(self.bot_summary(cx))
                    .child(self.bot_messages(cx))
                    .child(self.bot_composer(w, cx)),
            )
        }
        if let Some(p) = bot.nav.shown()
            && !self.schedule_open()
        {
            body = body.child(
                col()
                    .bg(pane_bg(c))
                    .h_full()
                    .relative()
                    .overflow_hidden()
                    .when_else(
                        side,
                        |v| v.flex_1(),
                        |v| {
                            v.w(px(width))
                                .flex_none()
                                .border_l_1()
                                .border_color(c.seam.opacity(0.8))
                        },
                    )
                    .child(self.bot_panel(p, w, cx)),
            )
        }
        sheet = sheet.child(body);
        let error = if bot.error.is_empty() {
            bot.feed
                .sources
                .values()
                .find(|s| !s.error.is_empty())
                .map(|s| s.error.clone())
        } else {
            Some(bot.error.clone())
        };
        if let Some(error) = error {
            sheet = sheet.child(
                row()
                    .absolute()
                    .left(px(16.))
                    .right(px(16.))
                    .bottom(px(135.))
                    .justify_center()
                    .child(
                        row()
                            .bg(c.card)
                            .rounded(px(12.))
                            .px(px(12.))
                            .py(px(8.))
                            .border_1()
                            .border_color(c.seam)
                            .shadow_lg()
                            .gap(px(10.))
                            .child(label(error, 13., c.red))
                            .child(button(
                                "bot-retry",
                                tr("retry"),
                                false,
                                c,
                                cx,
                                Self::retry_bot,
                            ))
                            .child(
                                tool("bot-error-close", "x", c, cx, |a, _, _| {
                                    a.assistant.failed = None;
                                    a.assistant.error.clear();
                                    for s in a.assistant.feed.sources.values_mut() {
                                        s.error.clear()
                                    }
                                })
                                .tool_label(tr("dismiss")),
                            ),
                    ),
            )
        }
        row()
            .flex_1()
            .min_h_0()
            .h_full()
            .child(Entrance::Bot.reveal(sheet, cx))
    }
    fn bot_hello(&self, cx: &Cx) -> Div {
        let c = self.colors;
        let selection = &self.data("bot-agent")["selection"];
        let agent = first(selection.s("agent"), "codex");
        let name = if selection.s("model").is_empty() {
            agent_name(agent).to_string()
        } else {
            format!("{} · {}", agent_name(agent), selection.s("model"))
        };
        col()
            .items_center()
            .flex_1()
            .justify_center()
            .px(px(22.))
            .child(
                col()
                    .relative()
                    .w(px(128.))
                    .h(px(72.))
                    .items_center()
                    .child(
                        row()
                            .absolute()
                            .bottom(px(-5.))
                            .w_full()
                            .h(px(15.))
                            .rounded_full()
                            .justify_center()
                            .border_1()
                            .border_color(c.accent.opacity(0.10))
                            .child(
                                div()
                                    .h(px(6.))
                                    .w(px(62.))
                                    .rounded_full()
                                    .bg(c.accent.opacity(0.08)),
                            ),
                    )
                    .child(mark(72., c, cx)),
            )
            .child(
                strong("Cala Bot", 19., c.text)
                    .font_weight(FontWeight(620.))
                    .line_height(px(26.))
                    .mt(px(20.))
                    .mb(px(2.)),
            )
            .child(
                action("bot-hello", cx, |a, w, cx| {
                    a.open_bot_pane(Pane::Settings, w, cx)
                })
                .gap(px(6.))
                .h(px(30.))
                .max_w_full()
                .px(px(8.))
                .rounded(px(9.))
                .hover(move |s| s.bg(c.selected))
                .child(agent_mark(agent, 15., c))
                .child(label(name, 13., c.sub))
                .child(icon("chevron-right", 13., c.sub).ml(px(-4.))),
            )
    }
    fn bot_composer(&self, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let bot = &self.assistant;
        let draft = bot.draft.as_ref().unwrap();
        let target = first(
            bot.quote.s("flow"),
            first(bot.quote.s("reference"), &self.prefs.project),
        );
        let offline = bot.feed.offline(&owner(target));
        let empty = draft.read(cx).value().trim().is_empty() || offline;
        let focused = draft.focus_handle(cx).is_focused(w);
        let mut bar = row()
            .gap(px(6.))
            .h(px(32.))
            .pl(px(4.))
            .flex_none()
            .child(mark(22., c, cx))
            .child(strong("Cala Bot", 13., c.sub).flex_none())
            .when(offline, |v| {
                v.child(label(tr("deviceOffline"), 12., c.attention))
            });
        if !bot.quote.is_null() {
            bar = bar.child(
                action("bot-unquote", cx, |a, w, cx| {
                    a.assistant.quote = Value::Null;
                    a.focus_bot(w, cx)
                })
                .aria_label(tr("botClear"))
                .gap(px(4.))
                .ml(px(6.))
                .px(px(8.))
                .h(px(27.))
                .bg(tint(c))
                .rounded(px(9.))
                .max_w(relative(0.5))
                .child(icon("reply", 14., c.accent))
                .child(label(bot.quote.s("name").to_string(), 13., c.accent))
                .child(icon("x", 14., c.accent)),
            )
        }
        bar = bar
            .child(spacer())
            .child(self.voice_control(voice::Target::Bot, None, cx))
            .when(!self.voice.dictating(voice::Target::Bot), |v| {
                v.child(
                    action("bot-send", cx, Self::send_bot)
                        .aria_label(tr("botSend"))
                        .tab_stop(!empty && !bot.sending)
                        .size(px(32.))
                        .flex_none()
                        .rounded_full()
                        .justify_center()
                        .bg(if empty { c.selected } else { c.accent })
                        .child(icon(
                            if bot.sending {
                                "loader-circle"
                            } else {
                                "arrow-up"
                            },
                            19.,
                            if empty { c.sub } else { c.ink },
                        )),
                )
            });
        let compose = col()
            .min_h(px(102.))
            .flex_none()
            .rounded(px(22.))
            .border_1()
            .border_color(if focused { c.accent } else { c.seam })
            .bg(c.card)
            .shadow(vec![
                BoxShadow {
                    inset: false,
                    color: c.text.opacity(0.085),
                    offset: point(px(0.), px(3.)),
                    blur_radius: px(16.),
                    spread_radius: px(0.),
                },
                BoxShadow {
                    inset: false,
                    color: if focused {
                        c.accent.opacity(0.10)
                    } else {
                        transparent_black()
                    },
                    offset: Point::default(),
                    blur_radius: px(2.),
                    spread_radius: px(3.),
                },
            ])
            .p(px(8.))
            .gap(px(4.))
            .child(
                div()
                    .text_size(px(15.))
                    .line_height(px(23.))
                    .textarea(draft, |area| area.appearance(false).bordered(false)),
            )
            .children(self.voice_error(voice::Target::Bot))
            .child(spacer())
            .child(bar);
        row()
            .px(px(if bot.nav.side { 20. } else { 32. }))
            .justify_center()
            .flex_none()
            .child(
                col()
                    .w_full()
                    .max_w(px(704.))
                    .pt(px(8.))
                    .pb(px(20.))
                    .gap(px(10.))
                    .when(bot.first() && bot.nav.shown().is_none(), |v| {
                        v.child(self.bot_shortcuts(true, cx))
                    })
                    .children(self.bot_voice_notice(cx))
                    .child(compose),
            )
    }
}
pub(crate) fn state(a: &Cala, state: &mut Value, cx: &App) {
    let b = &a.assistant;
    a.bot_client_state(state);
    state["bot_unread"] = b.feed.unread().into();
    schedules::state(a, state, cx);
    if !a.bot {
        return;
    }
    state["bot_side"] = b.nav.side.into();
    state["bot_docked"] = json!(b.nav.side && !a.tools_visible());
    state["bot_pane"] = json!(b.nav.shown().map(|p| format!("{p:?}")).unwrap_or_default());
    state["bot_detail"] = b.nav.stack.len().into();
    state["bot_focus"] = b.feed.focused.into();
    state["bot_entries"] = b.feed.entries.len().into();
    if let Some(list) = &b.list {
        let offset = list.logical_scroll_top();
        state["bot_at_start"] = (offset.item_ix == 0 && offset.offset_in_item == px(0.)).into();
        state["bot_before_middle"] = (offset.item_ix < list.item_count() / 2).into();
        state["bot_window"] = json!([
            list.item_count(),
            offset.item_ix,
            f32::from(offset.offset_in_item),
            f32::from(list.viewport_bounds().size.height)
        ]);
        state["bot_following"] = list.is_following_tail().into();
        state["bot_top"] = offset.item_ix.into();
    }
    state["bot_questions"] = b.forms.items.len().into();
    state["bot_files"] = a.results("files").len().into();
    state["bot_watches"] = a.results("following").len().into();
    state["bot_decisions"] = a.results("decisions").len().into();
    state["bot_history"] = a.results("history").len().into();
    state["bot_memory"] = a.results("memories").len().into();
    state["bot_plans"] = a.results("plans").len().into();
    state["bot_versions"] = a.results("versions").len().into();
    state["bot_watching"] = b
        .nav
        .stack
        .last()
        .is_some_and(|d| matches!(d,Detail::Entry(e) if e.yes("watching")))
        .into();
    state["bot_rows"] = b.rows.len().into();
    state["bot_live"] = b.feed.drafts.len().into();
    if let Some(draft) = b.feed.drafts.values().next() {
        use sha2::{Digest, Sha256};
        state["bot_live_digest"] = json!(format!("{:x}", Sha256::digest(draft.as_bytes())));
    }
    state["bot_active"] = b.feed.active().count().into();
    state["bot_summary"] = b.summary().map_or(0, |(_, n)| n).into();
    state["bot_expanded"] = usize::from(b.expanded.is_some()).into();
    state["bot_past"] = b.feed.reading_past().into();
    state["bot_sent"] = (!b.sending).into();
    state["bot_error"] =
        (!b.error.is_empty() || b.feed.sources.values().any(|s| !s.error.is_empty())).into();
    state["bot_quote"] = (!b.quote.is_null()).into();
    state["bot_draft"] = b
        .draft
        .as_ref()
        .map_or(0, |s| s.read(cx).value().chars().count())
        .into();
}

fn bot_line(
    id: impl Into<ElementId>,
    glyph: &str,
    key: &str,
    c: Colors,
    cx: &Cx,
    f: impl Fn(&mut Cala, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    action(id, cx, f)
        .role(gpui::Role::Button)
        .aria_label(tr(key))
        .h(px(39.))
        .gap(px(10.))
        .rounded(px(8.))
        .hover(move |s| s.bg(c.selected))
        .child(icon(glyph, 16., c.sub))
        .child(strong(tr(key), 13., c.text))
}
fn bot_button(
    id: impl Into<ElementId>,
    glyph: &str,
    key: &str,
    primary: bool,
    c: Colors,
    cx: &Cx,
    f: impl Fn(&mut Cala, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    let fg = if primary {
        c.ink
    } else if matches!(key, "delete" | "confirmDelete" | "botForget") {
        c.red
    } else {
        c.text
    };
    action(id, cx, f)
        .role(gpui::Role::Button)
        .aria_label(tr(key))
        .h(px(37.5))
        .gap(px(8.))
        .px(px(12.))
        .rounded(px(10.))
        .justify_center()
        .bg(if primary { c.accent } else { c.surface })
        .when(!primary, |v| v.border_1().border_color(c.seam))
        .hover(move |s| s.opacity(0.85))
        .when(!glyph.is_empty(), |v| v.child(icon(glyph, 15., fg)))
        .child(strong(tr(key), 13., fg).font_weight(FontWeight(570.)))
}
