use super::*;
use gpui_component::{Sizable, scroll::ScrollableElement};
mod criteria;
mod submission;
pub(super) use criteria::Discussion;
use submission::{Created, Submission};

const AUTO_PROMPT: &str = "creation-auto-prompt";

// A mode keeps the same roster while editing and when serialized. Only the
// representation of its branch prompts changes between live inputs and disk.
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Entries<P = Entity<TextareaState>> {
    choices: Vec<Value>,
    prompts: Vec<P>,
}
impl<P> Default for Entries<P> {
    fn default() -> Self {
        Self {
            choices: Vec::new(),
            prompts: Vec::new(),
        }
    }
}
impl<P> Entries<P> {
    fn map_prompts<T>(self, map: impl FnMut(P) -> T) -> Entries<T> {
        Entries {
            choices: self.choices,
            prompts: self.prompts.into_iter().map(map).collect(),
        }
    }
}

fn no_entries(staged: &[Entries<String>; 3]) -> bool {
    staged
        .iter()
        .all(|mode| mode.choices.is_empty() && mode.prompts.is_empty())
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Receipt {
    key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    run_key: Option<String>,
    route: String,
    body: Value,
    files: Vec<PathBuf>,
    uploaded: Option<Vec<Value>>,
}

impl Receipt {
    pub(super) fn uploading(&self) -> bool {
        !self.files.is_empty() && self.uploaded.is_none()
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Creation {
    pub(super) text: String,
    project: String,
    host: String,
    branch: String,
    fork: String,
    // Forwarding is transient and must never replace a regular saved draft.
    #[serde(skip)]
    reference: Option<Value>,
    #[serde(skip)]
    uploads: Vec<Value>,
    files: Vec<PathBuf>,
    race: bool,
    collab: bool,
    choices: Vec<Value>,
    prompts: Vec<String>,
    #[serde(default, skip_serializing_if = "no_entries")]
    staged: [Entries<String>; 3],
    receipt: Option<Receipt>,
    #[serde(default)]
    discussion: Discussion,
}
impl Form {
    pub(super) fn project_available(&self, board: &Board) -> bool {
        let project = board.project(&self.project);
        !project.is_null() && project.s("hostId") == self.host
    }

    fn fork_available(&self, board: &Board) -> bool {
        if self.fork.is_empty() {
            return true;
        }
        let source = board.task(&self.fork);
        source.s("topic_id") == self.target
            && (self.turn_for(&self.fork).is_some() || source.s("status") == "completed")
    }

    fn restore_fields(
        &mut self,
        saved: Creation,
        mut prompt: impl FnMut(String) -> Entity<TextareaState>,
    ) {
        // The opening project scopes the draft key, but the user may have
        // selected a different executor. Keep that destination even offline.
        self.project = saved.project;
        self.host = saved.host;
        self.choices = saved.choices;
        self.collab = saved.collab;
        self.race = saved.race;
        self.branch = saved.branch;
        self.fork = saved.fork;
        self.staged = saved.staged.map(|mode| mode.map_prompts(&mut prompt));
        self.prompts = saved.prompts.into_iter().map(prompt).collect();
        self.receipt = saved.receipt;
        self.discussion = saved.discussion;
        let uploaded = self
            .receipt
            .as_ref()
            .is_some_and(|r| r.files == saved.files && r.uploaded.is_some());
        self.files = attachment::Selection::restore(saved.files, uploaded);
    }

    pub(crate) fn recipient(&self) -> Option<&Value> {
        self.choices.get(usize::from(self.collab))
    }
    fn snapshot(&self, cx: &App) -> Creation {
        Creation {
            text: self.prompt(cx),
            project: self.project.clone(),
            host: self.host.clone(),
            branch: self.branch.clone(),
            fork: self.fork.clone(),
            reference: self.reference().cloned(),
            uploads: self.uploads().to_vec(),
            files: self.files.paths().to_vec(),
            race: self.race,
            collab: self.collab,
            choices: self.choices[..self.choices.len() & !1].to_vec(),
            discussion: self.discussion.snapshot(cx),
            prompts: self
                .prompts
                .iter()
                .map(|p| p.read(cx).value().to_string())
                .collect(),
            staged: self
                .staged
                .clone()
                .map(|mode| mode.map_prompts(|p| p.read(cx).value().to_string())),
            receipt: self.receipt.clone(),
        }
    }
    fn entry_key(&self) -> usize {
        if !self.race {
            0
        } else {
            1 + usize::from(self.collab)
        }
    }
    fn switch_mode(&mut self, collab: bool, race: bool, alternative: Option<&str>) {
        let old = self.entry_key();
        self.race = race;
        self.collab = collab;
        let key = self.entry_key();
        if key == old {
            return;
        }
        self.staged[old] = Entries {
            choices: std::mem::take(&mut self.choices),
            prompts: std::mem::take(&mut self.prompts),
        };
        let next = std::mem::take(&mut self.staged[key]);
        self.prompts = next.prompts;
        self.choices = if next.choices.is_empty() {
            let base = if self.staged[0].choices.is_empty() {
                &self.staged[old].choices
            } else {
                &self.staged[0].choices
            };
            base[..2].to_vec()
        } else {
            next.choices
        };
        self.seed_race(alternative);
        self.roster.set_offset(Point::default());
    }
    fn seed_race(&mut self, alternative: Option<&str>) {
        if self.race && self.choices.len() == 2 {
            self.choices.extend_from_within(..2);
            if let Some(agent) = alternative.filter(|_| self.fork.is_empty()) {
                self.choices[2 + usize::from(self.collab)] = json!({"agent":agent});
            }
        }
    }
}
fn selection(source: &Value) -> Value {
    let mut v = json!({});
    for k in [
        "agent",
        "model",
        "provider_id",
        "permission_mode",
        "reasoning_effort",
        "service_tier",
    ] {
        if let Some(s) = source[k].as_str() {
            v[k] = json!(s)
        }
    }
    if source["context_window"].is_number() {
        v["context_window"] = source["context_window"].clone();
    }
    v
}
fn stage_prompt(initial: String, w: &mut Window, cx: &mut Cx) -> Entity<TextareaState> {
    let p = cx.new(|cx| {
        TextareaState::new(w, cx)
            .auto_grow(1, 5)
            .placeholder(tr("branchPrompt"))
            .default_value(initial)
    });
    cx.subscribe_in(&p, w, |a, _, ev, w, cx| {
        if matches!(ev, InputEvent::Change) {
            a.creation_changed(w, cx)
        }
    })
    .detach();
    p
}
// The classic macOS textarea track occupies 15px inside the field. The
// component scrollbar normally also spans the small field's 8 × 2px insets.
#[cfg(target_os = "macos")]
pub(super) fn draft_scrollbar(
    context: gpui_base::input::EditorScrollbarContext,
    _: &mut Window,
    cx: &mut App,
) -> AnyElement {
    use gpui_base::{Scrollbar, ScrollbarHandle};
    let mut bounds = context.viewport_bounds();
    let mut content = context.content_size();
    let bar = Scrollbar::vertical(&context);
    if cx.should_auto_hide_scrollbars() {
        return bar.into_any_element();
    }
    bounds.origin.y += px(2.);
    bounds.size.height -= px(4.);
    bounds.size.width -= px(3.);
    content.height -= px(4.);
    bar.viewport_bounds(bounds)
        .scroll_size(content)
        .styles(|s| {
            s.track(|s| s.width(px(15.)))
                .thumb(|s| s.width(px(8.)).inset(px(3.)).radius(px(4.)))
        })
        .into_any_element()
}

impl Cala {
    pub(crate) fn save_creation(&mut self, cx: &App) {
        if self.collect_creation(cx) {
            self.prefs.save()
        }
    }
    pub(crate) fn collect_creation(&mut self, cx: &App) -> bool {
        self.form.draft_save = None;
        let f = &self.form;
        if f.key.is_empty() {
            return false;
        }
        let draft = f.snapshot(cx);
        if draft.text.is_empty()
            && draft.files.is_empty()
            && draft
                .prompts
                .iter()
                .chain(draft.staged.iter().flat_map(|m| &m.prompts))
                .all(String::is_empty)
        {
            self.prefs.creations.remove(&f.key).is_some()
        } else {
            self.prefs.creations.insert(f.key.clone(), draft);
            true
        }
    }
    pub(super) fn creation_changed(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.form.prompt.is_none() {
            return;
        }
        // User edits supersede the pending default supplied by the source task.
        self.queries.remove(AUTO_PROMPT);
        if self
            .form
            .auto_prompt
            .as_ref()
            .is_some_and(|s| s != &self.form.prompt(cx))
        {
            self.form.auto_prompt = None
        }
        self.error.clear();
        if !self.form.key.is_empty() {
            self.form.draft_save = Some(Self::draft_timer(w, cx, 300, |a, cx| a.save_creation(cx)));
        }
        cx.notify()
    }
    pub(super) fn restore_creation(&mut self, saved: Creation, w: &mut Window, cx: &mut Cx) {
        self.form.restore_fields(saved, |s| stage_prompt(s, w, cx));
        self.load_project_options(w, cx);
        self.align_prompts(w, cx)
    }
    pub(crate) fn refresh_creation_project(
        &mut self,
        previous: &Board,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if self.form.prompt.is_some()
            && !self.form.project_available(previous)
            && self.form.project_available(&self.board)
        {
            self.load_project_options(w, cx);
        }
    }
    pub(super) fn load_execution(&mut self, w: &mut Window, cx: &mut Cx) {
        let from = self.board.task(&self.form.fork);
        if !from.is_null() {
            self.form.choices[0] = selection(&from["session"])
        }
        if self.form.race {
            let alternative = self.other_agent(self.form.collab);
            self.form.seed_race(alternative.as_deref());
        }
        self.form.commander_pending = !self.form.project.is_empty();
        if !self.form.commander_pending {
            return;
        }
        let project = self.form.project.clone();
        let input = self.form.prompt.as_ref().unwrap().entity_id();
        let route = routed(
            &self.form.host,
            &format!("projects/{}/orchestrator", native_id(&project)),
        );
        self.job(
            w,
            cx,
            move |core| core.get(&route),
            move |a, result, _, cx| {
                if a.form.project != project
                    || a.form.prompt.as_ref().map(Entity::entity_id) != Some(input)
                {
                    return;
                }
                a.form.commander_pending = false;
                match result {
                    Ok(v) if !v.s("agent").is_empty() => {
                        let default = Form::topic_choice(a.board.project(&project));
                        if a.form.choices[1] == default {
                            a.form.choices[1] = selection(&v)
                        }
                        if a.form.race && a.form.collab && a.form.choices[3] == default {
                            a.form.choices[3] = selection(&v)
                        }
                    }
                    Err(e) => a.error = e.to_string(),
                    _ => (),
                }
                cx.notify()
            },
        )
    }
    fn other_agent(&self, collab: bool) -> Option<String> {
        let f = &self.form;
        let base = if !f.staged[0].choices.is_empty() {
            &f.staged[0].choices
        } else {
            &f.choices
        };
        let first = base[usize::from(collab)].s("agent");
        self.data("installed-agents")["agents"]
            .items()
            .iter()
            .find(|v| v.yes("installed") && v.s("id") != first)
            .map(|a| a.s("id").into())
    }
    pub(super) fn align_prompts(&mut self, w: &mut Window, cx: &mut Cx) {
        let f = &mut self.form;
        if f.race && !f.fork.is_empty() {
            while f.prompts.len() < f.choices.len() / 2 {
                f.prompts.push(stage_prompt(String::new(), w, cx))
            }
        }
        if let Some(field) = &f.prompt {
            field.update(cx, |s, cx| {
                s.set_placeholder(
                    tr(if f.reference().is_some() {
                        "forwardNotePlaceholder"
                    } else if f.race && !f.fork.is_empty() {
                        "sharedTask"
                    } else {
                        "topicPromptPlaceholder"
                    }),
                    w,
                    cx,
                )
            })
        }
    }
    pub(super) fn choose_fork(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        self.clear_auto_prompt(w, cx);
        let f = &mut self.form;
        f.fork = id.into();
        let choice = if id.is_empty() {
            Form::topic_choice(self.board.project(&f.project))
        } else {
            selection(&self.board.task(id)["session"])
        };
        f.choices[0] = choice.clone();
        if f.race && f.staged[0].choices.len() >= 2 {
            f.staged[0].choices[0] = choice
        }
        self.align_prompts(w, cx);
        self.creation_changed(w, cx);
        self.back(w, cx)
    }
    fn clear_auto_prompt(&mut self, w: &mut Window, cx: &mut Cx) {
        if let Some(s) = self.form.auto_prompt.take()
            && s == self.form.prompt(cx)
        {
            self.form
                .prompt
                .as_ref()
                .unwrap()
                .update(cx, |s, cx| s.set_value("", w, cx))
        }
    }
    fn supply_prompt(&mut self, value: String, w: &mut Window, cx: &mut Cx) {
        if value.is_empty() {
            return;
        }
        self.form.auto_prompt = Some(value.clone());
        self.form
            .prompt
            .as_ref()
            .unwrap()
            .update(cx, |s, cx| s.set_value(value, w, cx));
    }
    pub(super) fn set_execution(&mut self, team: bool, race: bool, w: &mut Window, cx: &mut Cx) {
        if self.busy {
            return;
        }
        if !w.last_input_was_keyboard() {
            self.panel_focus.focus(w, cx);
        }
        let prior = self.form.race;
        let alternative = self.other_agent(team);
        self.form.switch_mode(team, race, alternative.as_deref());
        self.align_prompts(w, cx);
        self.creation_changed(w, cx);
        if self.form.kind != Kind::Task || race == prior {
            return;
        }
        if !race {
            self.clear_auto_prompt(w, cx);
            return;
        }
        if !self.form.fork.is_empty() || !self.form.prompt(cx).trim().is_empty() {
            return;
        }
        let topic = self.board.topic(&self.form.target);
        if topic.yes("prompt_from_entry") && !topic.s("entry_task_id").is_empty() {
            let url = routed(
                &self.form.host,
                &format!("tasks/{}", native_id(topic.s("entry_task_id"))),
            );
            let field = self.form.prompt.as_ref().unwrap().entity_id();
            self.latest_job(
                AUTO_PROMPT,
                w,
                cx,
                move |core| core.get(&url),
                move |a, ans, w, cx| {
                    if !a.form.race || a.form.prompt.as_ref().map(Entity::entity_id) != Some(field)
                    {
                        return;
                    }
                    match ans {
                        Ok(task) => a.supply_prompt(task.s("prompt").into(), w, cx),
                        Err(e) => a.error = e.to_string(),
                    }
                    cx.notify();
                },
            )
        } else {
            self.supply_prompt(first(topic.s("prompt"), title(topic)).into(), w, cx);
        }
    }
    pub(super) fn creation_files(&mut self, paths: Vec<PathBuf>, cx: &mut Cx) {
        if self.busy {
            return;
        }
        let previous = self.form.files.paths().len();
        let paths = paths.into_iter().filter(|p| p.is_file()).collect();
        let uploaded = self.form.uploads().len();
        if self.form.files.try_add(paths, None, uploaded) {
            self.error.clear();
            let count = self.form.files.paths().len();
            if count > previous {
                self.form.tray.scroll_to_item(uploaded + count - 1);
            }
            self.save_creation(cx);
        } else {
            self.error = tr("upTo8Attachments8MiBEach")
        }
        cx.notify();
    }
}

impl Cala {
    pub(super) fn available_choices(&self, cx: &App) -> bool {
        let f = &self.form;
        if !f.valid(cx) || self.busy {
            return false;
        }
        if f.prompt.is_none() {
            return true;
        }
        if !f.project_available(&self.board) || !f.fork_available(&self.board) {
            return false;
        }
        let installed = self.data("installed-agents")["agents"].items();
        !installed.is_empty()
            && f.choices.iter().enumerate().all(|(i, v)| {
                (i % 2 == 1 && !f.collab)
                    || installed
                        .iter()
                        .any(|row| row.yes("installed") && row.s("id") == v.s("agent"))
            })
    }
    fn track_creation(&mut self, receipt: Receipt, cx: &mut Cx) -> bool {
        // Persist only the receipt as the upload progresses. The draft was
        // captured at submit time, before any asynchronous callback ran.
        self.form.receipt = Some(receipt);
        if self.form.key.is_empty() {
            return true; // Transient forward. Never replace the regular creation draft.
        }
        if let Some(draft) = self.prefs.creations.get_mut(&self.form.key) {
            draft.receipt.clone_from(&self.form.receipt);
            if self.prefs.try_save().is_ok() {
                return true;
            }
        }
        self.busy = false;
        self.error = tr("draftSaveFailed");
        cx.notify();
        false
    }
    pub(super) fn submit_creation(&mut self, w: &mut Window, cx: &mut Cx) {
        let f = &self.form;
        if f.prompt.as_ref().is_some_and(|s| s.read(cx).is_composing())
            || f.prompts.iter().any(|s| s.read(cx).is_composing())
        {
            return;
        }
        let draft = f.snapshot(cx);
        let topic = (f.kind == Kind::Task).then_some(f.target.as_str());
        let Some(mut submission) = draft.submission(topic, &f.fork_event(self.board.task(&f.fork)))
        else {
            return;
        };
        if !f.key.is_empty() {
            self.prefs.creations.insert(f.key.clone(), draft);
        }
        self.form.draft_save = None;
        self.queries.remove(AUTO_PROMPT);
        if !self.track_creation(submission.receipt.clone(), cx) {
            return;
        }
        self.busy = true;
        self.error.clear();
        cx.notify();
        if !submission.receipt.uploading() {
            self.discuss_or_start(submission, w, cx);
            return;
        }
        let host = submission.host.clone();
        let files = submission.receipt.files.clone();
        self.job(
            w,
            cx,
            move |core| attachment::upload(&core, &host, &files),
            move |a, result, w, cx| match result {
                Ok(uploaded) => {
                    submission.receipt.uploaded = Some(uploaded);
                    if !a.track_creation(submission.receipt.clone(), cx) {
                        return;
                    }
                    cx.notify();
                    a.discuss_or_start(submission, w, cx)
                }
                Err(e) => {
                    a.busy = false;
                    a.error = e.to_string();
                    cx.notify()
                }
            },
        )
    }
    fn issue_creation(&mut self, submission: Submission, w: &mut Window, cx: &mut Cx) {
        let unknown = tr("operationUnknown").replace("{id}", &submission.receipt.key);
        self.job(
            w,
            cx,
            move |core| {
                let receipt = &submission.receipt;
                let answer = core.send(
                    "POST",
                    &receipt.route,
                    receipt.payload(),
                    Some(&receipt.key),
                )?;
                let created = submission
                    .created(&answer)
                    .ok_or_else(|| anyhow::anyhow!(unknown))?;
                // A failed run belongs to the created session. Recreating it
                // would duplicate the task, so still open it and surface the error.
                let failed = if let Created::Task { run, run_key, .. } = &created {
                    core.send("POST", run, json!({}), Some(run_key)).err()
                } else {
                    None
                };
                Ok((created, failed))
            },
            move |a, result, w, cx| {
                a.busy = false;
                match result {
                    Ok((created, failed)) => {
                        a.complete_form(w, cx);
                        match created {
                            Created::Task { id, fork, .. } => {
                                a.open_session(&id, false, w, cx);
                                // The first board snapshot with this child may still be in flight.
                                if let (Some((parent, cutoff)), Some(chat)) = (fork, &mut a.chat) {
                                    chat.parent = ancestry::Ancestry::fork(parent, cutoff);
                                }
                            }
                            Created::Topic { project, task } => {
                                a.project(&project, w, cx);
                                a.open_session(&task, false, w, cx)
                            }
                            Created::Race {
                                project,
                                topic,
                                round,
                            } => {
                                a.project(&project, w, cx);
                                a.reveal_round = Some((topic, round))
                            }
                        }
                        a.after_dispatch(w, cx);
                        if let Some(e) = failed {
                            a.error = e.to_string()
                        }
                    }
                    Err(e) => {
                        if crate::api::is_rejected(&e)
                            && let Some(mut receipt) = a.form.receipt.take()
                        {
                            receipt.renew_key();
                            if !a.track_creation(receipt, cx) {
                                return;
                            }
                        }
                        let message = e.to_string();
                        if !a.form.discussion.agent.is_null()
                            && message.contains("starting files changed")
                        {
                            a.form.discussion.base.clear();
                            a.save_creation(cx);
                            a.error = tr("criteriaRefresh")
                        } else {
                            a.error = message
                        }
                    }
                }
                cx.notify()
            },
        )
    }
    pub(crate) fn reveal_created_round(&mut self) {
        let Some((topic, key)) = self.reveal_round.take() else {
            return;
        };
        let target = self.board.topic(&topic);
        if target["races"]
            .items()
            .iter()
            .any(|r| native_id(r.s("id")) == native_id(&key) && r["roots"].items().len() > 3)
        {
            self.expanded.insert(key);
        }
        self.board_layout.reveal(&self.board, &topic);
    }
}

impl Cala {
    pub(super) fn branch_trigger(&self, cx: &Cx) -> Stateful<Div> {
        let f = &self.form;
        let c = self.colors;
        let branch = if !f.branch.is_empty() {
            f.branch
                .trim_start_matches("refs/heads/")
                .trim_start_matches("refs/remotes/")
                .into()
        } else if f.kind == Kind::Task {
            tr("useTopicTree")
        } else {
            first(self.data("branches").s("current"), &tr("currentBranch")).to_owned()
        };
        action("branch", cx, |a, w, cx| a.pick(Pick::Branch, w, cx))
            .role(gpui::Role::Button)
            .aria_label(tr("selectBranch"))
            .aria_expanded(f.picker == Some(Pick::Branch))
            .relative()
            .h(px(38.))
            .max_w(px(210.))
            .px(px(8.))
            .gap(px(6.))
            .rounded(px(8.))
            .when(self.busy, |v| v.opacity(0.45).cursor_default())
            .when(!self.busy, |v| v.hover(move |v| v.bg(c.selected)))
            .child(f.target_view(Pick::Branch))
            .child(icon("git-branch", 15., c.sub))
            .child(label(branch, ty::BRANCH_NAME, c.text))
            .child(icon("chevron-down", 14., c.sub))
    }
    pub(super) fn destination_choice(
        &self,
        which: Pick,
        key: &'static str,
        glyph: &'static str,
        name: String,
        c: Colors,
        cx: &Cx,
    ) -> Div {
        let f = &self.form;
        let place = which.clone();
        field(
            key,
            option_line(
                key,
                (!glyph.is_empty()).then(|| icon(glyph, 19., c.sub).into_any_element()),
                name,
                c,
                cx,
                move |a, w, cx| a.pick(place.clone(), w, cx),
            )
            .relative()
            .border_color(if f.picker.is_some() {
                c.seam
            } else {
                c.control_border()
            })
            .bg(c.control_surface())
            .when(f.picker.as_ref() == Some(&which), |v| {
                v.border_color(c.accent)
            })
            .child(f.target_view(which)),
            c,
        )
        .h(px(67.2))
    }
    pub(super) fn draft_fields(&self, w: &mut Window, cx: &mut Cx) -> Div {
        let c = self.colors;
        let f = &self.form;
        let project = self.board.project(&f.project);
        let name = if f.project.is_empty() {
            tr("project")
        } else if !f.project_available(&self.board) {
            tr("unavailable")
        } else {
            self.project_label(project)
        };
        let mut fields = col().flex_none().gap(px(20.));
        let topic = self.board.topic(&f.target);
        if f.kind == Kind::Topic {
            let host = if f.host.is_empty() {
                tr("thisDevice")
            } else {
                self.board.data["projects"]
                    .items()
                    .iter()
                    .find(|p| p.s("hostId") == f.host)
                    .map(|p| p.s("deviceName").to_string())
                    .unwrap_or_else(|| tr("unavailable"))
            };
            fields = fields.child(
                row()
                    .flex_none()
                    .gap(px(16.))
                    .child(self.destination_choice(Pick::Host, "device", "laptop", host, c, cx))
                    .child(self.destination_choice(
                        Pick::Project,
                        "project",
                        if project.is_null() { "" } else { "folder-open" },
                        name,
                        c,
                        cx,
                    )),
            );
        } else {
            fields = fields.child(
                row()
                    .mb(px(-4.))
                    .flex_none()
                    .h(px(16.))
                    .gap(px(8.))
                    .child(icon("folder-open", 15., c.sub))
                    .child(label(name, ty::BODY, c.sub).max_w(px(192.)))
                    .child(label("/", ty::BODY, c.muted))
                    .child(label(title(topic).to_owned(), ty::BODY, c.text).flex_1()),
            );
            if !f.fork.is_empty() || self.fork_candidates().next().is_some() {
                let parent = self.board.task(&f.fork);
                fields = fields.child(
                    row()
                        .flex_none()
                        .gap(px(12.))
                        .child(label(tr("forkFrom"), ty::FORK_LABEL, c.text))
                        .child(
                            option_line(
                                "fork",
                                (!f.fork.is_empty())
                                    .then(|| agent_mark(parent["session"].s("agent"), 16., c)),
                                if f.fork_available(&self.board) {
                                    f.fork_label(parent).to_owned()
                                } else {
                                    tr("unavailable")
                                },
                                c,
                                cx,
                                |a, w, cx| a.pick(Pick::Fork, w, cx),
                            )
                            .when(f.fork.is_empty(), |v| v.aria_label(tr("blankSession")))
                            .relative()
                            .when_some(f.fork_trigger.as_ref(), |v, button| v.track_focus(button))
                            .aria_expanded(f.picker == Some(Pick::Fork))
                            .flex_1()
                            .child(f.target_view(Pick::Fork))
                            .when(f.picker == Some(Pick::Fork), |v| v.border_color(c.accent)),
                        ),
                )
            }
        }
        let (tray, tools, attachment_focus) = self.creation_attachments(w, cx);
        let prompt = f.prompt.as_ref().unwrap();
        let limit = draft_limit(w);
        let visible = prompt.read(cx).display_map().wrap_row_count().max(3);
        let overflow = visible > draft_rows(w);
        let owner = cx.weak_entity();
        let editor = col()
            .id("create-input")
            .flex_none()
            .border_1()
            .border_color(c.seam)
            .rounded(px(14.))
            .bg(c.card.opacity(0.38))
            .px(px(8.))
            .pt(px(if tray.is_some() { 8. } else { 14. }))
            .pb(px(8.))
            .gap(px(4.))
            .children(tray)
            .when(self.has_completion(), |v| v.child(self.completion_menu(cx)))
            .when(
                attachment_focus || prompt.read(cx).focus_handle(cx).is_focused(w),
                |v| {
                    // GPUI also paints spread shadows beneath a translucent fill.
                    v.bg(c.surface.blend(c.card.opacity(0.38)))
                        .border_color(c.focus())
                        .shadow(vec![BoxShadow {
                            color: c.focus().opacity(0.16),
                            inset: false,
                            spread_radius: px(2.),
                            blur_radius: px(0.),
                            offset: point(px(0.), px(0.)),
                        }])
                },
            )
            .relative()
            .textarea(prompt, |area| {
                // The small editor contributes 8px on each side and 2px above
                // and below. Grow up to 14 lines or 40% of a short window.
                area.small()
                    .aria_label(tr("whatWouldYouLikeToDo"))
                    .disabled(self.busy)
                    .appearance(false)
                    .bordered(false)
                    .typography(ty::FIELD)
                    .when(cfg!(target_os = "macos"), |area| area.font(prose_font()))
                    // Linux's line metrics include extra space above CJK text.
                    // Keep the controls below the editor at the same position.
                    .when(cfg!(target_os = "linux"), |v| {
                        v.relative().bottom(px(if overflow { 2. } else { 1. }))
                    })
                    .items_start()
                    .min_h(px(3. * DRAFT_LINE + 4.))
                    .when(overflow, |v| {
                        let extra = if cfg!(target_os = "linux") { 3. } else { 0. };
                        v.h(limit + px(4. + extra)).mb(px(-extra)).when(
                            cfg!(target_os = "macos") && !cx.should_auto_hide_scrollbars(),
                            |v| {
                                // The component already reserves a 10px right margin.
                                v.pr(px(5.))
                            },
                        )
                    })
                    .on_paste(move |item, _, cx| {
                        owner
                            .update(cx, |a, cx| match completion::paste_files(item) {
                                Ok(files) if !files.is_empty() => {
                                    a.creation_files(files, cx);
                                    true
                                }
                                Err(e) => {
                                    a.error = e.to_string();
                                    cx.notify();
                                    true
                                }
                                _ => false,
                            })
                            .unwrap_or(false)
                    })
            })
            .child(tools)
            .child(drop_surface(14., c, cx, |a, files, _, cx| {
                a.creation_files(files, cx)
            }));
        fields = if let Some(reference) = f.reference() {
            fields.child(
                col()
                    .gap(px(6.))
                    .flex_none()
                    .child(self.reference_chips(
                        std::slice::from_ref(reference),
                        prompt.entity_id(),
                        self.busy,
                        Self::remove_creation_reference,
                        cx,
                    ))
                    .child(editor),
            )
        } else {
            fields.child(editor)
        };
        let show_switch = !topic["races"]
            .items()
            .iter()
            .any(|r| r["decision"].is_null() && r.s("commander").is_empty());
        let mode_control = |control: Stateful<Div>| {
            control.when(self.busy, |v| v.tab_stop(false).cursor_default())
        };
        let mode = row()
            .id("execution-mode")
            .role(gpui::Role::Group)
            .aria_label(tr("executionMode"))
            .flex_none()
            .h(px(42.))
            .gap(px(24.))
            .when(self.busy, |v| v.opacity(0.45))
            .child(
                row()
                    .flex_1()
                    .h_full()
                    .rounded(px(12.))
                    .p(px(4.))
                    .gap(px(4.))
                    .bg(c.text.opacity(0.05))
                    .border_1()
                    .border_color(c.line)
                    .child(mode_control(segment(
                        "solo",
                        tr("solo"),
                        !f.collab,
                        c,
                        cx,
                        |a, w, cx| a.set_execution(false, a.form.race, w, cx),
                    )))
                    .child(mode_control(segment(
                        "collab",
                        tr("collaborate"),
                        f.collab,
                        c,
                        cx,
                        |a, w, cx| a.set_execution(true, a.form.race, w, cx),
                    ))),
            )
            .when(show_switch, |v| {
                let change = |a: &mut Cala, w: &mut Window, cx: &mut Cx| {
                    a.set_execution(a.form.collab, !a.form.race, w, cx)
                };
                v.child(divider(c).h(px(20.))).child(
                    click_area("race-label", cx, change)
                        .gap(px(6.))
                        .when(self.busy, |v| v.cursor_default())
                        .child(label(tr("race"), ty::FIELD_ACTION, c.sub))
                        .child(
                            mode_control(tool("race-hint", "info", c, cx, |a, w, cx| {
                                a.pick(Pick::RaceInfo, w, cx)
                            }))
                            .tool_label(tr("aboutRace"))
                            .relative()
                            .size(px(22.))
                            .mr(px(7.))
                            .child(f.target_view(Pick::RaceInfo)),
                        )
                        .child(
                            mode_control(click_area("race", cx, change).tab_index(0))
                                .switch_label(tr("race"), f.race)
                                .rounded_full()
                                .focus_visible(move |s| s.shadow(c.focus_outline()))
                                .child(toggle(f.race, c)),
                        ),
                )
            });
        let mut choices = col().flex_none().gap(px(16.)).child(mode);
        if !f.race && !f.collab {
            choices = choices.child(self.choice_button(0, c, cx))
        } else {
            let n = f.choices.len() / 2;
            let fork = f.race && !f.fork.is_empty();
            let height = if !f.race {
                96.
            } else if f.collab {
                253.
            } else {
                103.
            };
            // Keep the border outside the scroll viewport so the entire
            // final row and its remove control are reachable at the bottom.
            let inset = if f.collab { 0. } else { 2. };
            let mut list = col()
                .id("creation-roster")
                .overflow_y_scroll()
                .track_scroll(&f.roster)
                .when(n > 2, |v| v.pr(px(scrollbar_gutter(cx))))
                .flex_none()
                .when(!fork, |v| v.h(px(height - inset)))
                .when(fork, |v| {
                    v.max_h(px(if f.collab { 375. } else { 240. } - inset))
                })
                .when(f.collab, |v| v.gap(px(8.)));
            let handles =
                w.use_keyed_state("race-entry-focus", cx, |_, _| Vec::<FocusHandle>::new());
            if handles.read(cx).len() != n {
                handles.update(cx, |rows, cx| {
                    rows.resize_with(n, || cx.focus_handle().tab_stop(true))
                });
            }
            for i in 0..n {
                let handle = &handles.read(cx)[i];
                let mut group = col()
                    .flex_none()
                    .gap(px(4.))
                    .relative()
                    .id(("race-team", i))
                    .role(gpui::Role::Group)
                    .aria_label(race::letter(i));
                if f.collab {
                    group = group
                        .rounded(px(12.))
                        .border_1()
                        .border_color(c.seam)
                        .px(px(12.))
                        .py(px(10.));
                    if f.race {
                        group =
                            group.child(label(race::letter(i), ty::FIELD_ACTION, c.text).pl(px(2.)))
                    }
                    for (k, role) in [(1, "commanderRole"), (0, "workerRole")] {
                        group = group.child(
                            row()
                                .flex_none()
                                .h(px(35.))
                                .child(
                                    label(tr(role), ty::CAPTION_VALUE, c.sub)
                                        .pl(px(2.))
                                        .w(px(88.)),
                                )
                                .child(
                                    self.choice_button(2 * i + k, c, cx)
                                        .when(k == 1, |v| v.track_focus(handle))
                                        .flex_1(),
                                ),
                        );
                    }
                } else {
                    group = group
                        .px(px(8.))
                        .py(px(4.))
                        .when(i > 0, |v| v.border_t_1().border_color(c.seam))
                        .child(
                            row()
                                .h(px(40.))
                                .gap(px(4.))
                                .pr(px(if n > 2 { 32. } else { 4. }))
                                .child(
                                    label(race::letter(i), ty::BODY, c.sub)
                                        .w(px(32.))
                                        .text_center(),
                                )
                                .child(
                                    self.choice_button(2 * i, c, cx)
                                        .track_focus(handle)
                                        .flex_1(),
                                ),
                        );
                }
                if n > 2 {
                    let target = handles.read(cx)[i.min(n - 2)].clone();
                    group = group.child(
                        tool(("remove", i), "x", c, cx, move |a, w, cx| {
                            if a.busy {
                                return;
                            }
                            target.focus(w, cx);
                            let f = &mut a.form;
                            f.choices.drain(i * 2..i * 2 + 2);
                            if i < f.prompts.len() {
                                f.prompts.remove(i);
                            }
                            a.creation_changed(w, cx);
                        })
                        .tool_label(format!("{}{}", tr("removePrefix"), race::letter(i)))
                        .absolute()
                        .right(px(8.))
                        .top(px(if f.collab { 4. } else { 11. })),
                    );
                }
                if fork && let Some(p) = f.prompts.get(i) {
                    group = group.child(
                        col()
                            .flex_none()
                            .mb(px(4.))
                            .when(!f.collab, |v| v.ml(px(36.)).mr(px(4.)))
                            .id(("race-branch", i))
                            .border_1()
                            .border_color(if p.focus_handle(cx).is_focused(w) {
                                c.seam
                            } else {
                                transparent_black()
                            })
                            .hover(move |s| s.border_color(c.seam))
                            .rounded(px(7.))
                            .textarea(p, |area| {
                                area.disabled(self.busy)
                                    .appearance(false)
                                    .bordered(false)
                                    .typography(ty::DETAIL_TEXT)
                                    // Small already adds 8 px horizontally and 2 px vertically.
                                    .with_size(gpui_component::Size::Small)
                                    .py(px(2.))
                            }),
                    );
                }
                list = list.child(group);
            }
            let mut roster = col()
                .gap(px(8.))
                .flex_none()
                .when(fork, |v| v.min_h(px(if f.collab { 235. } else { 218. })))
                .child(
                    col()
                        .relative()
                        .flex_none()
                        .when(!f.collab, |v| {
                            v.rounded(px(12.))
                                .border_1()
                                .border_color(c.seam)
                                .overflow_hidden()
                        })
                        .child(list)
                        .vertical_scrollbar(&f.roster),
                );
            if f.race {
                let add = tr("addEntry").replace("{value}", &race::letter(n));
                roster = roster.child(
                    row().child(
                        action("add-entry", cx, |a, w, cx| {
                            if a.busy {
                                return;
                            }
                            a.form.choices.extend_from_within(..2);
                            a.align_prompts(w, cx);
                            a.form.roster.scroll_to_bottom();
                            a.creation_changed(w, cx)
                        })
                        .aria_label(add.clone())
                        .h(px(30.7))
                        .px(px(8.))
                        .gap(px(6.))
                        .rounded(px(7.))
                        .hover(move |s| s.bg(c.selected))
                        .child(icon("plus", 16., c.sub))
                        .child(label(add, ty::BODY, c.sub)),
                    ),
                );
            }
            choices = choices.child(roster);
            if f.race {
                choices = choices.children(self.criteria_fields(cx))
            }
        }
        fields.child(choices)
    }
}

pub(crate) fn creation_state(a: &Cala, state: &mut Value, cx: &App) {
    let f = &a.form;
    state["form"] = json!(a.panel == Some(Panel::Form));
    state["effort_menu"] = json!(f.cascade.is_some());
    state["picker_index"] = json!(f.highlighted);
    if f.prompt.is_none() {
        return;
    }
    state["prompt"] = json!(f.prompt(cx).chars().count());
    if let Some(field) = &f.prompt {
        let input = field.read(cx);
        state["draft_height"] = json!(f32::from(input.input_bounds().size.height));
        state["draft_line"] = json!(input.line_height().map(f32::from));
        if let Some(caret) = input.prepaint_caret_geometry() {
            let line = caret.cursor_bounds();
            let bounds = caret.input_bounds();
            state["draft_caret"] = json!([
                f32::from(line.top() - bounds.top()),
                f32::from(bounds.bottom() - line.bottom())
            ]);
        }
    }
    if let Some(tile) = f.tray.bounds_for_item(0) {
        state["tray_size"] = json!([
            f32::from(f.tray.bounds().size.width),
            f32::from(tile.size.width)
        ]);
    }
    state["criteria_count"] = json!(f.discussion.criteria().len());
    state["criteria_pending"] = json!(f.drafting.is_some());
    state["teams"] = json!(f.collab);
    state["race_picker"] = json!(match &f.picker {
        Some(Pick::Agent(slot)) => Some(*slot),
        _ => None,
    });
    state["roster"] = json!(f.choices.len() / 2);
    state["racing"] = json!(f.race);
    state["fork"] = json!(!f.fork.is_empty());
    state["branch"] = json!(!f.branch.is_empty());
    state["staged"] = json!(f.files.paths().len() + f.uploads().len());
    state["staged_missing"] = json!(f.files.missing().len());
    state["tray_x"] = json!(f32::from(f.tray.offset().x) as i32);
    state["tray_end"] = json!(f.tray.offset().x + f.tray.max_offset().x <= px(1.));
    state["connection_failure"] = json!(a.error == tr("connectionFailed"));
    state["uploaded"] = json!(f.receipt.as_ref().is_some_and(|r| r.uploaded.is_some()));
    state["config"] = json!(f.picker.is_some());
    state["submit"] = json!(a.available_choices(cx));
}

#[cfg(test)]
mod tests {
    use super::{Form, json, qualified, selection};
    #[test]
    fn a_turn_has_its_own_draft_and_follows_only_its_source_across_modes() {
        let mut f = Form {
            target: "topic".into(),
            choices: vec![json!({"agent":"codex"}); 2],
            ..Default::default()
        };
        let blank = f.creation_key("project");
        f.fork = qualified("peer", "source");
        let latest = f.creation_key("project");
        let parent = json!({"id":f.fork,"status":"running","completed_event":99,"title":"source"});
        f.turn = Some(super::Turn {
            task: f.fork.clone(),
            event: 7,
            preview: "earlier answer".into(),
        });
        let pinned = f.creation_key("project");
        assert_ne!(pinned, blank);
        assert_ne!(pinned, latest);
        assert_eq!(f.fork_label(&parent), "earlier answer");
        assert_eq!(f.fork_event(&parent), 7);
        f.switch_mode(false, true, None);
        f.fork = "source".into();
        let other = json!({"id":"source","completed_event":31,"title":"another host"});
        assert_eq!(f.fork_label(&other), "another host");
        assert_eq!(f.fork_event(&other), 31);
        f.fork.clear();
        assert!(f.fork_event(&json!(null)).is_null());
        f.switch_mode(true, true, None);
        f.fork = qualified("peer", "source");
        assert_eq!(f.fork_event(&parent), 7);
        f.turn.as_mut().unwrap().event = 8;
        assert_ne!(f.creation_key("project"), pinned);
    }

    #[test]
    fn changing_host_hides_only_source_uploads_and_removing_the_chip_preserves_the_source() {
        let mut f = Form {
            forward: Some(super::Forward {
                host: "peer".into(),
                draft: crate::forward::Draft {
                    reference: json!({"text":"original"}),
                    uploads: vec![json!({"id":"remote"})],
                    ..Default::default()
                },
                removed: false,
            }),
            ..Default::default()
        };
        assert!(f.uploads().is_empty());
        assert_eq!(f.reference().unwrap()["text"], "original");
        f.host = "peer".into();
        assert_eq!(f.uploads()[0]["id"], "remote");
        f.forward.as_mut().unwrap().removed = true;
        assert!(f.reference().is_none());
        assert_eq!(f.forward.unwrap().draft.reference["text"], "original");
    }

    #[test]
    fn new_sessions_use_agent_defaults_without_overwriting_project_settings() {
        let project = json!({"default_agent":"claude","default_model":"project","agent_default":{"provider_id":"api","model":"custom","reasoning_effort":"high","service_tier":null}});
        assert_eq!(
            Form::topic_choice(&project),
            json!({"agent":"claude","provider_id":"api","model":"custom","reasoning_effort":"high"})
        );
        assert_eq!(Form::project_choice(&project)["model"], "project");
        assert_eq!(
            selection(&json!({"agent":"codex","context_window":1000000}))["context_window"],
            1000000
        );
    }
    #[test]
    fn switching_hosts_restores_the_opening_project_if_available() {
        let remote = qualified("peer", "b");
        let projects = [
            json!({"id":"a"}),
            json!({"id":"b"}),
            json!({"id":qualified("peer", "a"), "hostId":"peer"}),
            json!({"id":remote, "hostId":"peer"}),
        ];
        let mut form = Form {
            initial_project: "b".into(),
            ..Default::default()
        };
        assert_eq!(
            form.project_on_host("peer", &projects),
            qualified("peer", "a")
        );
        assert_eq!(form.project_on_host("", &projects), "b");
        assert_eq!(form.project_on_host("", &projects[..1]), "a");
        form.initial_project = remote.clone();
        assert_eq!(form.project_on_host("", &projects), "a");
        assert_eq!(form.project_on_host("peer", &projects), remote);
        assert_eq!(form.project_on_host("peer", &projects[..2]), "");
    }
    #[test]
    fn changing_mode_keeps_independent_rosters() {
        let mut f = Form {
            choices: vec![json!({"agent":"a"}), json!({"agent":"b"})],
            ..Default::default()
        };
        f.switch_mode(true, true, Some("c"));
        assert_eq!(f.choices[3]["agent"], "c");
        f.choices[0]["model"] = json!("fast");
        f.switch_mode(false, true, Some("d"));
        assert_eq!(f.choices[2]["agent"], "d");
        assert!(f.choices[0]["model"].is_null());
        f.choices.extend_from_within(..2);
        f.switch_mode(true, true, None);
        assert_eq!(f.choices[0]["model"], "fast");
        f.switch_mode(false, false, None);
        assert_eq!(f.choices.len(), 2);
        f.switch_mode(false, true, None);
        assert_eq!(f.choices.len(), 6);
    }
}
