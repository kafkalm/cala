use super::*;
use gpui_component::{input::InputEvent, scroll::ScrollableElement};
use std::path::PathBuf;
mod attachments;
pub(crate) use attachments::ComposerFiles;
mod creation;
mod navigation;
mod picker;
mod preview;
mod provider;
use creation::Entries;
pub(crate) use creation::{Creation, creation_state};
pub(crate) use picker::effort;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    #[default]
    Topic,
    Task,
    Project,
    Group,
    Space,
    Rename,
    EditProject,
    Session,
    DefaultModel,
    BotAgent,
    Provider,
}
impl Kind {
    /// These pickers are the entire panel. Other pickers return to a sheet.
    pub(crate) fn picker_only(self) -> bool {
        matches!(
            self,
            Self::Session | Self::DefaultModel | Self::BotAgent | Self::EditProject
        )
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Pick {
    Host,
    Project,
    Agent(usize),
    Branch,
    Fork,
    RaceInfo,
    Provider,
    Speed,
    WindowSize,
    ApiSource,
    ApiProtocol,
    Effort(String),
}
// Match the Electron max-height rule (14lh or 40dvh). Reserve only
// complete rows for the minimum. The rest of the cap is still scrollable.
use ty::DRAFT_LINE;
fn draft_limit(w: &Window) -> Pixels {
    px((f32::from(w.viewport_size().height) * 0.4).clamp(3. * DRAFT_LINE, 14. * DRAFT_LINE))
}

fn draft_rows(w: &Window) -> usize {
    (f32::from(draft_limit(w)) / DRAFT_LINE) as usize
}

fn form_width(w: &Window) -> Pixels {
    (w.viewport_size().width - px(32.)).clamp(px(0.), px(540.))
}

struct Turn {
    task: String,
    event: i64,
    preview: String,
}

struct Forward {
    host: String,
    draft: crate::forward::Draft,
    removed: bool,
}

#[derive(Default)]
pub struct Form {
    pub kind: Kind,
    pub picker: Option<Pick>,
    pub target: String,
    pub project: String,
    initial_project: String,
    pub(crate) host: String,
    icon: String,
    branch: String,
    fork: String,
    turn: Option<Turn>,
    forward: Option<Forward>,
    key: String,
    draft_save: Option<Task<()>>,
    auto_prompt: Option<String>,
    staged: [Entries; 3],
    prompts: Vec<Entity<TextareaState>>,
    body_scroll: ScrollHandle,
    roster: ScrollHandle,
    targets: std::rc::Rc<std::cell::RefCell<HashMap<Pick, Bounds<Pixels>>>>,
    picker_focus: Option<FocusHandle>,
    detail_trigger: Option<WeakFocusHandle>,
    destination_trigger: Option<WeakFocusHandle>,
    fork_trigger: Option<FocusHandle>,
    picker_search: Option<Entity<InputState>>,
    dropdown: Option<Pick>,
    highlighted: Option<usize>,
    pub(super) cascade: Option<String>,
    picker_scroll: ScrollHandle,
    agent_strip: ScrollHandle,
    detail_scroll: ScrollHandle,
    submenu_timer: Option<std::time::Instant>,
    commander_pending: bool,
    receipt: Option<creation::Receipt>,
    forward_dialog: Option<EntityId>,
    discussion: creation::Discussion,
    discussion_scroll: ScrollHandle,
    drafting: Option<String>,
    setup: navigation::ProjectSetup,
    collab: bool,
    race: bool,
    pub choices: Vec<Value>, // each pair is the main agent and the optional commander
    fields: HashMap<&'static str, Entity<InputState>>,
    pub prompt: Option<Entity<TextareaState>>,
    files: attachment::Selection,
    tray: ScrollHandle,
}
impl Form {
    // A trip back to the chooser keeps the operation alive. A new chooser,
    // even for the same message, represents a separate send.
    fn reset_for_forward(&mut self, dialog: EntityId) -> Self {
        Self {
            forward_dialog: Some(dialog),
            receipt: self
                .receipt
                .take()
                .filter(|_| self.forward_dialog == Some(dialog)),
            ..Default::default()
        }
    }

    fn creation_key(&self, project: &str) -> String {
        let key = format!("new:{project}:{}:{}", self.target, self.fork);
        match &self.turn {
            Some(turn) => format!("{key}:{}", turn.event),
            None => key,
        }
    }
    fn turn_for(&self, task: &str) -> Option<&Turn> {
        self.turn.as_ref().filter(|turn| turn.task == task)
    }
    fn fork_label<'a>(&'a self, task: &'a Value) -> &'a str {
        self.turn_for(task.s("id"))
            .map(|t| t.preview.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| title(task))
    }
    fn fork_event(&self, parent: &Value) -> Value {
        self.turn_for(&self.fork)
            .map_or_else(|| parent["completed_event"].clone(), |t| json!(t.event))
    }
    fn reference(&self) -> Option<&Value> {
        self.forward
            .as_ref()
            .filter(|f| !f.removed)
            .map(|f| &f.draft.reference)
    }
    fn uploads(&self) -> &[Value] {
        self.forward
            .as_ref()
            .filter(|f| f.host == self.host)
            .map_or(&[], |f| f.draft.uploads.as_slice())
    }
    fn body_gutter(&self, cx: &App) -> Pixels {
        if self.body_scroll.max_offset().y > px(0.) {
            px(scrollbar_gutter(cx))
        } else {
            px(0.)
        }
    }
    fn value(&self, k: &str, cx: &App) -> String {
        self.fields
            .get(k)
            .map(|s| s.read(cx).value().trim().to_owned())
            .unwrap_or_default()
    }
    fn prompt(&self, cx: &App) -> String {
        self.prompt
            .as_ref()
            .map(|s| s.read(cx).value().to_string())
            .unwrap_or_default()
    }
    fn project_on_host(&self, host: &str, projects: &[Value]) -> String {
        // Project IDs include their host. Prefer the opening project if it
        // still exists, otherwise keep the first project in board order.
        projects
            .iter()
            .filter(|p| p.s("hostId") == host)
            .min_by_key(|p| p.s("id") != self.initial_project)
            .map(|p| p.s("id").to_owned())
            .unwrap_or_default()
    }
    pub(crate) fn project_choice(p: &Value) -> Value {
        let mut v = json!({"agent":first(p.s("default_agent"),"codex")});
        for k in ["provider_id", "model", "reasoning_effort", "service_tier"] {
            if let Some(s) = p[format!("default_{k}")].as_str() {
                v[k] = json!(s)
            }
        }
        v
    }
    pub(crate) fn topic_choice(project: &Value) -> Value {
        let inherited = &project["agent_default"];
        if !inherited.is_object() {
            return Self::project_choice(project);
        }
        let mut choice = json!({"agent":first(project.s("default_agent"),"codex")});
        for key in ["provider_id", "model", "reasoning_effort", "service_tier"] {
            if let Some(value) = inherited[key].as_str() {
                choice[key] = json!(value);
            }
        }
        choice
    }
    fn heading(&self) -> String {
        tr(match self.kind {
            Kind::Group => "newProjectGroup",
            Kind::Space => "newSpace",
            Kind::Rename => "renameTopic",
            Kind::EditProject => "projectSettings",
            Kind::Project => "newProject",
            Kind::Task => "addTask",
            Kind::Topic => "newTopic",
            Kind::Session | Kind::BotAgent => "agentLabel",
            Kind::DefaultModel => "defaultModel",
            Kind::Provider => "addAPI",
        })
    }
}
pub(crate) fn prompt_title(prompt: &str) -> String {
    let text = prompt.trim();
    let prefix = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let marker = if prefix.len() < text.len() {
        prefix.strip_prefix(['.', ')', '、'])
    } else {
        text.strip_prefix(['-', '*', '+'])
    };
    let body = marker
        .filter(|m| m.starts_with(char::is_whitespace) && !m.trim().is_empty())
        .map_or(text, str::trim_start);
    let mut end = false;
    body.chars()
        .take_while(|c| {
            if *c == '\n' || end && c.is_whitespace() {
                return false;
            }
            end = ".!?。！？".contains(*c);
            true
        })
        .take(64)
        .collect()
}
pub(crate) fn native_id(id: &str) -> String {
    if id.starts_with('[')
        && let Ok([_, local]) = serde_json::from_str::<[String; 2]>(id)
    {
        return local;
    }
    id.to_string()
}
pub(crate) fn qualified(host: &str, id: &str) -> String {
    if host.is_empty() {
        id.into()
    } else {
        json!([host, id]).to_string()
    }
}
impl Cala {
    pub(crate) fn new_topic(&mut self, project: Option<String>, w: &mut Window, cx: &mut Cx) {
        self.begin_form(Kind::Topic, "", project, Form::default(), w, cx)
    }
    pub(crate) fn add_task(&mut self, topic: &str, w: &mut Window, cx: &mut Cx) {
        self.form_for(Kind::Task, topic, w, cx)
    }
    pub(crate) fn run_topic(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let host = self.board.topic(id).s("hostId").to_string();
        self.mutate(
            "POST",
            routed(&host, &format!("topics/{}/run", native_id(id))),
            json!({}),
            w,
            cx,
            move |a, v, w, cx| a.open_session(&qualified(&host, v.s("id")), false, w, cx),
        )
    }
    pub(crate) fn show_form(&mut self, kind: Kind, w: &mut Window, cx: &mut Cx) {
        self.form_for(kind, "", w, cx)
    }
    pub(crate) fn form_for(&mut self, kind: Kind, id: &str, w: &mut Window, cx: &mut Cx) {
        if kind == Kind::EditProject {
            return self.open_project_settings(id, 0, w, cx);
        }
        self.begin_form(kind, id, None, Form::default(), w, cx)
    }
    pub(crate) fn fork_task(&mut self, topic: &str, fork: &str, w: &mut Window, cx: &mut Cx) {
        self.begin_form(
            Kind::Task,
            topic,
            None,
            Form {
                fork: fork.into(),
                ..Default::default()
            },
            w,
            cx,
        )
    }
    pub(crate) fn fork_turn(
        &mut self,
        topic: &str,
        task: &str,
        event: i64,
        preview: String,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let form = Form {
            fork: task.into(),
            turn: Some(Turn {
                task: task.into(),
                event,
                preview: preview
                    .split_whitespace()
                    .flat_map(|word| word.chars().chain(std::iter::once(' ')))
                    .take(120)
                    .collect::<String>()
                    .trim_end()
                    .to_owned(),
            }),
            ..Default::default()
        };
        self.begin_form(Kind::Task, topic, None, form, w, cx)
    }
    pub(crate) fn forward_creation(
        &mut self,
        project: &str,
        mut draft: crate::forward::Draft,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(dialog) = &self.popup.forward else {
            return;
        };
        let form = Form {
            files: attachment::Selection::restore(std::mem::take(&mut draft.files), false),
            forward: Some(Forward {
                host: crate::api::owner(project),
                draft,
                removed: false,
            }),
            ..self.form.reset_for_forward(dialog.note.entity_id())
        };
        self.begin_form(Kind::Topic, "", Some(project.into()), form, w, cx)
    }
    fn return_to_forward(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.busy {
            return;
        }
        // The chooser still needs its original source if the chip was removed here.
        if let Some(Forward { mut draft, .. }) = self.form.forward.take()
            && let Some(dialog) = &self.popup.forward
        {
            draft.prompt = self.form.prompt(cx);
            draft.files = self.form.files.paths().to_vec();
            self.form = self.form.reset_for_forward(dialog.note.entity_id());
            self.back_to_forward(draft, w, cx)
        }
    }
    fn remove_creation_reference(&mut self, _: usize, w: &mut Window, cx: &mut Cx) {
        if !self.busy
            && let Some(forward) = &mut self.form.forward
        {
            forward.removed = true;
            self.align_prompts(w, cx);
            self.creation_changed(w, cx);
        }
    }
    fn bind_form_field(
        field: &Entity<InputState>,
        kind: Kind,
        key: &'static str,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        ui::form::bind(
            field,
            w,
            cx,
            move |a, s, w, cx| {
                if a.form.fields.get(key) != Some(s) {
                    return;
                }
                if key == "url" {
                    match kind {
                        Kind::Project => a.form.update_suggestion(w, cx),
                        Kind::Provider if !a.form.target.is_empty() => a.update_key_hint(w, cx),
                        _ => (),
                    }
                }
                a.error.clear();
            },
            move |a, s, w, cx| {
                if a.form.fields.get(key) == Some(s)
                    && a.form.picker.is_none()
                    && a.popup.emoji.is_none()
                {
                    a.submit_form(w, cx)
                }
            },
        );
    }
    fn begin_form(
        &mut self,
        kind: Kind,
        id: &str,
        initial: Option<String>,
        seed: Form,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if kind == Kind::Provider {
            return self.start_provider(id, w, cx);
        }
        let project = match kind {
            Kind::Task => self.board.topic(id).s("project_id").into(),
            Kind::Space | Kind::Group | Kind::Project => String::new(),
            Kind::Session => self
                .board
                .topic(self.board.task(id).s("topic_id"))
                .s("project_id")
                .into(),
            _ => initial.unwrap_or_else(|| self.prefs.project.clone()),
        };
        let mut form = Form {
            kind,
            target: id.into(),
            fork_trigger: (kind == Kind::Task).then(|| cx.focus_handle().tab_stop(true)),
            icon: match kind {
                Kind::Space => "🏝️",
                _ => "📁",
            }
            .into(),
            ..seed
        };
        if kind == Kind::Project {
            form.setup.folder_focus = Some(cx.focus_handle().tab_stop(true));
        }
        let fields: &[(&str, &str)] = match kind {
            Kind::Topic | Kind::Task | Kind::Session => &[],
            Kind::Group => &[("name", "groupName")],
            Kind::Space => &[("name", "spaceName")],
            Kind::Rename => &[("name", "rename")],
            Kind::Project => &[
                ("name", "projectName"),
                ("clone-name", ""),
                ("url", "repoUrl"),
            ],
            Kind::DefaultModel | Kind::EditProject | Kind::BotAgent => &[],
            Kind::Provider => unreachable!(),
        };
        for &(key, hint) in fields {
            let initial = match (kind, key) {
                (Kind::Rename, _) => self.board.topic(id).s("title"),
                _ => "",
            };
            let hint = match (kind, key) {
                (Kind::Project, "url") => "https://github.com/owner/repo.git".to_owned(),
                (Kind::Project, _) => String::new(),
                _ => tr(hint),
            };
            let field = cx.new(|cx| {
                let field = InputState::new(w, cx)
                    .placeholder(hint)
                    .default_value(initial.to_owned());
                if matches!(kind, Kind::Group | Kind::Project) && key != "url" {
                    field.validate(|value, _| value.encode_utf16().count() <= 48)
                } else {
                    field
                }
            });
            Self::bind_form_field(&field, kind, key, w, cx);
            form.fields.insert(key, field);
        }
        let mut saved_creation = None;
        if matches!(kind, Kind::Topic | Kind::Task) {
            form.initial_project = project.clone();
            let draft = if let Some(forward) = &mut form.forward {
                std::mem::take(&mut forward.draft.prompt)
            } else {
                form.key = form.creation_key(&project);
                saved_creation = self.prefs.creations.get(&form.key).cloned();
                saved_creation
                    .as_mut()
                    .map(|saved| std::mem::take(&mut saved.text))
                    .unwrap_or_default()
            };
            let prompt = cx.new(|cx| {
                let mut cap = draft_rows(w);
                cx.observe_window_bounds(w, move |input: &mut TextareaState, w, cx| {
                    let rows = draft_rows(w);
                    if rows != cap {
                        cap = rows;
                        input.set_auto_grow(2, rows, cx);
                    }
                })
                .detach();
                let input = TextareaState::new(w, cx)
                    .placeholder(tr("topicPromptPlaceholder"))
                    .auto_grow(2, cap)
                    .default_value(draft);
                #[cfg(target_os = "macos")]
                let input = {
                    let mut input = input;
                    input.set_scrollbar_renderer(Some(std::rc::Rc::new(creation::draft_scrollbar)));
                    input
                };
                input
            });
            cx.subscribe_in(&prompt, w, |a, s, event, w, cx| {
                if matches!(event, InputEvent::Change) && a.form.prompt.as_ref() == Some(s) {
                    a.composer_changed(w, cx);
                    a.creation_changed(w, cx)
                }
            })
            .detach();
            form.prompt = Some(prompt)
        }
        self.form = form;
        self.show(Panel::Form, w, cx);
        if let Some(prompt) = &self.form.prompt {
            prompt.update(cx, |s, cx| s.focus(w, cx));
        } else if kind != Kind::Rename
            && let Some(name) = self
                .form
                .fields
                .get("name")
                .or(self.form.fields.get("code"))
        {
            name.update(cx, |s, cx| s.focus(w, cx));
        }
        if let Some(saved) = saved_creation {
            self.restore_creation(saved, w, cx);
        } else {
            self.select_project(&project, w, cx);
            if self.form.forward.is_some() {
                self.align_prompts(w, cx)
            }
        }
        if matches!(kind, Kind::Rename) {
            self.form.host = self.board.topic(id).s("hostId").to_string()
        }
        if kind == Kind::Session
            && let Some(ch) = &self.chat
        {
            self.form.choices[0] = ch.config.value["selected"].clone();
            self.pick(Pick::Agent(0), w, cx);
        }
    }
    pub(crate) fn load_pickable_agents(&mut self, w: &mut Window, cx: &mut Cx) {
        self.load_agents_for(self.form.host.clone(), w, cx);
    }
    pub(crate) fn load_agents_for(&mut self, host: String, w: &mut Window, cx: &mut Cx) {
        let key = "installed-agents";
        let retry = !self.data(key).s("error").is_empty();
        self.queries.remove(key);
        self.latest_job(
            key,
            w,
            cx,
            move |core| core.get(&routed(&host, "agents/installations?executables_only=true")),
            move |a, result, w, cx| {
                let data = result.unwrap_or_else(|e| json!({"error":e.to_string()}));
                if a.form.kind == Kind::Project && a.form.picker.is_none() {
                    let mut available =
                        data["agents"].items().iter().filter(|v| v.yes("installed"));
                    if let Some(first) = available.clone().next()
                        && !available.any(|v| v.s("id") == a.form.choices[0].s("agent"))
                    {
                        a.form.choices[0] = json!({"agent":first["id"]})
                    }
                }
                a.queries.insert(key.into(), data);
                if a.form.kind != Kind::DefaultModel
                    && let Some(Pick::Agent(slot)) = a.form.picker
                {
                    a.prepare_catalog(slot, w, cx);
                    if retry && let Some(parent) = &a.form.picker_focus {
                        parent.focus(w, cx)
                    }
                }
                cx.notify()
            },
        )
    }
    fn select_project(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        self.form.project = id.into();
        let project = self.board.project(id);
        self.form.host = project.s("hostId").into();
        self.form.branch.clear();
        self.form.discussion = Default::default();
        let initial = if matches!(self.form.kind, Kind::Topic | Kind::Task) {
            Form::topic_choice(project)
        } else {
            Form::project_choice(project)
        };
        self.form.choices = vec![initial; 2];
        self.form.staged = Default::default();
        self.form.prompts.clear();
        self.load_project_options(w, cx);
        if self.form.prompt.is_some() {
            self.load_execution(w, cx)
        }
    }
    fn load_project_options(&mut self, w: &mut Window, cx: &mut Cx) {
        let id = &self.form.project;
        self.queries.remove("branches");
        if !id.is_empty() && matches!(self.form.kind, Kind::Topic | Kind::Task) {
            if !self.form.project_available(&self.board) {
                self.queries.remove("installed-agents");
                self.queries.remove("task-agents");
                return;
            }
            self.load(
                "branches",
                &routed(
                    &self.form.host,
                    &format!("projects/{}/branches", native_id(id)),
                ),
                w,
                cx,
            )
        }
        if !self.form.host.is_empty() {
            self.load("task-agents", &routed(&self.form.host, "agents"), w, cx)
        }
        if matches!(
            self.form.kind,
            Kind::Task | Kind::Topic | Kind::Project | Kind::EditProject | Kind::Session
        ) {
            self.load_pickable_agents(w, cx);
        }
    }
}

impl Form {
    fn valid(&self, cx: &App) -> bool {
        let filled = |key| !self.value(key, cx).is_empty();
        match self.kind {
            Kind::Session | Kind::EditProject | Kind::BotAgent => true,
            Kind::Topic | Kind::Task => {
                !self.project.is_empty()
                    && self.files.missing().is_empty()
                    && !(self.collab && self.commander_pending)
                    && self.files.paths().len() + self.uploads().len() <= attachment::MAX_FILES
                    && (self.reference().is_some()
                        || !self.uploads().is_empty()
                        || !self.files.paths().is_empty()
                        || !self.prompt(cx).trim().is_empty()
                        || (self.race
                            && !self.fork.is_empty()
                            && self.prompts.len() >= 2
                            && self
                                .prompts
                                .iter()
                                .all(|s| !s.read(cx).value().trim().is_empty())))
                    && self.choices.len() >= if self.race { 4 } else { 2 }
            }
            Kind::DefaultModel => true,
            Kind::Project => self.valid_project(cx),
            Kind::Provider => self.valid_provider(cx),
            _ => filled("name"),
        }
    }
}
impl Cala {
    pub(crate) fn close_form(&mut self, cx: &App) {
        self.save_creation(cx);
        self.form = Form::default();
    }
    pub(crate) fn complete_form(&mut self, w: &mut Window, cx: &mut Cx) {
        if !self.form.key.is_empty() && self.prefs.creations.remove(&self.form.key).is_some() {
            self.prefs.save()
        }
        self.form = Form::default();
        self.dismiss(w, cx)
    }
    pub(crate) fn change_space(&mut self, id: String, w: &mut Window, cx: &mut Cx) {
        self.prefs.space = id;
        self.navigation = Default::default();
        self.board = Board::default();
        self.sync.clear_failure();
        self.selected_race.clear();
        self.project("", w, cx);
        self.poll_board(true, w, cx);
    }
    pub(crate) fn submit_form(&mut self, w: &mut Window, cx: &mut Cx) {
        if !self.available_choices(cx) {
            return;
        }
        let f = &self.form;
        let kind = f.kind;
        let host = f.host.clone();
        let target = native_id(&f.target);
        let name = f.value("name", cx);
        let (method, route, body) = match kind {
            Kind::Topic | Kind::Task => {
                self.submit_creation(w, cx);
                return;
            }
            Kind::Group => {
                let project = f.target.clone();
                let icon = f.icon.clone();
                self.complete_form(w, cx);
                self.create_group(name, icon, &project, w, cx);
                return;
            }
            Kind::Space => ("POST", "spaces".into(), json!({"name":name,"icon":f.icon})),
            Kind::EditProject => {
                if let Some(Pick::Agent(slot)) = f.picker {
                    self.commit_agent_choice(slot, false, w, cx)
                }
                return;
            }
            Kind::Project => (
                "POST",
                "projects".into(),
                f.new_project(&self.prefs.space, cx),
            ),
            Kind::Rename => {
                let topic = self.board.topic(&f.target);
                (
                    "PATCH",
                    routed(&host, &format!("topics/{target}")),
                    json!({"title":name,"previous":topic["title"],"project_id":native_id(topic.s("project_id"))}),
                )
            }
            Kind::BotAgent | Kind::DefaultModel => {
                return self.commit_agent_choice(0, false, w, cx);
            }
            Kind::Session => return self.dismiss(w, cx),
            Kind::Provider => return self.save_provider(w, cx),
        };
        self.mutate_result(method, route, body, w, cx, move |a, result, w, cx| {
            let v = match result {
                Ok(v) => v,
                Err(e) => {
                    a.action_error(e.to_string());
                    if kind == Kind::Project
                        && a.form.setup.path_error(&a.error).is_some()
                        && let Some(button) = &a.form.setup.folder_focus
                    {
                        button.focus(w, cx);
                    }
                    return;
                }
            };
            a.complete_form(w, cx);
            match kind {
                Kind::Space => {
                    if let Some(list) = a.spaces.as_array_mut() {
                        list.push(v.clone())
                    }
                    a.change_space(v.s("id").into(), w, cx);
                    a.job(
                        w,
                        cx,
                        |core| core.spaces(),
                        |a, result, _, cx| {
                            if let Ok(v) = result {
                                a.spaces = v;
                                cx.notify()
                            }
                        },
                    )
                }
                Kind::Project => a.project(&qualified(&host, v.s("id")), w, cx),
                Kind::Provider => {
                    a.load("agents", "agents", w, cx);
                    a.page_data(w, cx)
                }
                _ => {}
            }
        });
    }
}
pub fn permission_text(v: &str) -> String {
    tr(match v {
        "full_access" => "fullAccess",
        "approve_for_me" => "approveForMe",
        "ask_for_approval" => "askForApproval",
        "" => "default",
        s => s,
    })
}

impl Cala {
    fn footer(
        &self,
        c: Colors,
        text: &str,
        valid: bool,
        cx: &Cx,
        submit: impl Fn(&mut Self, &mut Window, &mut Cx) + 'static,
    ) -> Div {
        let pending = if self
            .form
            .receipt
            .as_ref()
            .is_some_and(creation::Receipt::uploading)
            && matches!(self.form.kind, Kind::Topic | Kind::Task)
        {
            "uploading"
        } else if self.form.drafting.is_some() {
            "criteriaThinking"
        } else if self.form.race {
            "startingRace"
        } else if text == "save" {
            "saving"
        } else {
            "creating"
        };
        let submit = if self.busy {
            let status = tr(pending);
            row()
                .id("submit")
                .role(gpui::Role::Button)
                .aria_label(status.clone())
                .justify_center()
                .px(px(12.))
                .rounded(px(8.))
                .bg(c.accent)
                .child(icon("loader-circle", 16., c.ink))
                .child(
                    label(status, ty::ACTION, c.ink)
                        .id("progress")
                        .role(gpui::Role::Status),
                )
        } else {
            ui::form::submit_button(tr(text), valid, c, cx, submit)
        };
        row()
            .flex_none()
            .h(px(71.))
            .border_t_1()
            .border_color(if cfg!(target_os = "linux") && !c.dark {
                c.seam.opacity(0.72)
            } else {
                c.seam
            })
            .px(px(24.))
            .justify_end()
            .when(
                self.form.prompt.is_some()
                    && !self.form.project.is_empty()
                    && self.form.fork.is_empty(),
                |v| {
                    v.child(self.branch_trigger(cx))
                        .when(self.error.is_empty(), |v| v.child(spacer()))
                },
            )
            .when(!self.error.is_empty(), |v| {
                v.child(
                    div()
                        .id("form-error")
                        .role(gpui::Role::Alert)
                        .flex_1()
                        .min_w_0()
                        .mx(px(8.))
                        .typography(ty::CONTROL)
                        .text_color(c.attention)
                        .max_h(px(60.))
                        .overflow_y_scroll()
                        .child(self.error.clone()),
                )
            })
            .child(
                submit
                    .h(px(38.))
                    .min_w(px(if self.form.race { 184. } else { 128. }))
                    .gap(px(10.))
                    .when(!self.busy, |v| {
                        v.child(
                            row()
                                .h(px(18.))
                                .px(px(4.))
                                .gap(px(4.))
                                .rounded(px(4.))
                                .border_1()
                                .border_color(c.ink.opacity(0.13))
                                .when(cfg!(target_os = "macos"), |v| {
                                    v.child(icon("command", 11., c.ink.opacity(0.85)))
                                })
                                .when(!cfg!(target_os = "macos"), |v| {
                                    v.child(label("Ctrl", ty::META_ACTION, c.ink.opacity(0.85)))
                                })
                                .child(icon("corner-down-left", 14., c.ink.opacity(0.85))),
                        )
                    }),
            )
    }
    fn choice_button(&self, slot: usize, c: Colors, cx: &Cx) -> Stateful<Div> {
        let f = &self.form;
        let choice = &f.choices[slot];
        let flat = f.race || f.collab;
        let style = if flat { ty::BODY } else { ty::FIELD };
        let id = choice.s("agent");
        let agent = self.data(if f.host.is_empty() {
            "agents"
        } else {
            "task-agents"
        })["agents"]
            .items()
            .iter()
            .find(|v| v.s("id") == id)
            .unwrap_or(&Value::Null);
        let installed = &self.data("installed-agents")["agents"];
        let missing = installed.is_array() && !self.has_agent(slot);
        let mut parts = vec![
            if id == "claude" {
                "Claude".to_owned()
            } else {
                first(agent.s("name"), agent_name(id)).to_owned()
            },
            first(choice.s("model"), &tr("default")).to_owned(),
        ];
        if let Some(v) = choice["reasoning_effort"].as_str() {
            parts.push(picker::effort(v))
        }
        let mode = first(
            choice.s("permission_mode"),
            agent["defaults"].s("permission_mode"),
        );
        let model = parts.join(" · ");
        let permission = (!matches!(f.kind, Kind::Project | Kind::EditProject) && !mode.is_empty())
            .then(|| permission_text(mode));
        let tone = if mode == "full_access" {
            c.red
        } else if flat {
            c.sub
        } else {
            c.text
        };
        action(("agent", slot), cx, move |a, w, cx| {
            a.pick(Pick::Agent(slot), w, cx)
        })
        .aria_label(match &permission {
            Some(access) => format!("{model} · {access}"),
            None => model.clone(),
        })
        .h(px(40.))
        .px(px(12.))
        .gap(px(10.))
        .flex_none()
        .rounded(px(9.))
        .border_1()
        .border_color(if f.picker.is_some() {
            c.seam
        } else {
            c.control_border()
        })
        .bg(c.control_surface())
        .hover(move |s| {
            if flat {
                s.bg(c.selected)
            } else {
                s.border_color(c.muted)
            }
        })
        .when(f.race || f.collab, |v| {
            v.h(px(if f.collab { 35. } else { 40. }))
                .px(px(8.))
                .gap(px(8.))
                .bg(transparent_black())
                .border_color(transparent_black())
        })
        .relative()
        .child(f.target_view(Pick::Agent(slot)))
        .when(f.picker == Some(Pick::Agent(slot)), |v| {
            if flat {
                v.bg(c.selected)
            } else {
                v.border_color(c.focus()).shadow(c.focus_ring(2., 0.20))
            }
        })
        .when(missing, |v| {
            v.child(
                label(
                    tr(if installed.items().iter().any(|r| r.yes("installed")) {
                        "chooseAgent"
                    } else {
                        "noInstalledAgentsDetected"
                    }),
                    style,
                    c.text,
                )
                .flex_1(),
            )
        })
        .when(!missing, |v| {
            v.child(agent_mark(id, 20., c)).child(
                row()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .relative()
                    .top(px(-0.5))
                    .when(flat, |v| v.flex_wrap())
                    .child(model_label(model, style, c.text).min_w_0())
                    .children(speed_mark(choice.s("service_tier"), c.text))
                    .when_some(permission, |v, access| {
                        v.child(model_label(format!(" · {access}"), style, tone).flex_none())
                    }),
            )
        })
        .child(icon("chevron-down", 15., c.sub))
    }
    fn form_fields(&self, _cx: &Cx) -> Div {
        col()
            .flex_none()
            .when_some(self.form.fields.get("name"), |v, f| {
                v.child(Input::new(f).h(px(40.)))
            })
    }
    pub(crate) fn form_view(&self, w: &mut Window, cx: &mut Cx) -> Stateful<Div> {
        if let Some(page) = self.criteria_page(w, cx) {
            return page;
        }
        let c = self.colors;
        let f = &self.form;
        if matches!(
            f.kind,
            Kind::Group | Kind::Space | Kind::Project | Kind::Rename
        ) {
            return self.navigation_sheet(w, cx);
        }
        if f.kind == Kind::Provider {
            return self.provider_dialog(w, cx);
        }
        let fields = if f.prompt.is_some() {
            self.draft_fields(w, cx)
        } else {
            self.form_fields(cx)
        };
        let caption = match f.kind {
            _ if f.race => f.criteria_caption(),
            Kind::Rename | Kind::EditProject | Kind::Session | Kind::BotAgent => "save",
            Kind::Provider => "add",
            _ => "create",
        };
        let gutter = f.body_gutter(cx);
        let scroll = f.body_scroll.clone();
        let back = f.forward.as_ref().map(|_| {
            tool_sized(
                "back-to-forward",
                "chevron-left",
                18.,
                c,
                cx,
                Self::return_to_forward,
            )
            .size(px(30.))
            .tool_label(tr("backToSessions"))
            .when(self.busy, |v| {
                v.tab_stop(false).opacity(0.45).cursor_default()
            })
        });
        let header = heading_with_back(f.heading(), back, c, cx);
        dialog("form", f32::from(form_width(w)), c)
            // The native shadow is drawn under the entire sheet.
            .bg(if self.popup.frost.is_some() {
                c.card.opacity(0.96)
            } else {
                c.card
            })
            // Chromium rounds a centered half-device-pixel origin up. GPUI
            // rounds ties toward zero. A one-device-pixel leading margin
            // only shifts sheets whose centered origin falls between pixels.
            .when(f.kind == Kind::Task, |v| v.mt(px(1. / w.scale_factor())))
            .child(header)
            .child(
                col()
                    .relative()
                    .on_children_prepainted(move |_, w, cx| {
                        if scrollbar_gutter(cx) > 0.
                            && (scroll.max_offset().y > px(0.)) != (gutter > px(0.))
                        {
                            w.request_animation_frame();
                        }
                    })
                    .child(
                        col()
                            .id("form-body")
                            .track_scroll(&f.body_scroll)
                            .overflow_y_scroll()
                            .restrict_scroll_to_axis()
                            .max_h((w.viewport_size().height - px(159.)).max(px(90.)))
                            .pt(px(20.))
                            .pb(px(if f.race { 12. } else { 16. }))
                            .pl(px(24.))
                            .pr(px(24.) + gutter)
                            .child(fields),
                    )
                    .vertical_scrollbar(&f.body_scroll),
            )
            .child(self.footer(
                c,
                caption,
                self.available_choices(cx),
                cx,
                Self::submit_form,
            ))
    }
}
