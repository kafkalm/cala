//! UTF-8 completion shared by the session and new-topic composers.
use super::*;
use gpui_component::Sizable;
use std::path::PathBuf;
#[derive(Clone, Debug, PartialEq, Eq)]
struct Token {
    start: usize,
    end: usize,
    mark: char,
    query: String,
}
// Keep the user's exact spelling. Case-equivalent UTF-8 prefixes can have
// different byte lengths (for example, K and K).
fn continuation<'a>(draft: &str, prediction: &'a str) -> Option<&'a str> {
    if let Some(rest) = prediction.strip_prefix(draft) {
        return (!rest.is_empty()).then_some(rest);
    }
    let mut chars = prediction.chars();
    for typed in draft.chars() {
        if !typed.to_lowercase().eq(chars.next()?.to_lowercase()) {
            return None;
        }
    }
    (!chars.as_str().is_empty()).then_some(chars.as_str())
}
fn suggestion_tail<'a>(
    ch: &'a session::Chat,
    field: &TextareaState,
    draft: &str,
) -> Option<&'a str> {
    if ch.dismissed
        || field.is_composing()
        || !field.selected_range().is_empty()
        || field.cursor() != draft.len()
    {
        return None;
    }
    continuation(draft, &ch.suggestion)
}
fn token_at(value: &str, caret: usize) -> Option<Token> {
    let suffix = value.get(caret..)?;
    if suffix
        .chars()
        .next()
        .is_some_and(|c| c.is_alphanumeric() || "_.:-".contains(c))
    {
        return None;
    }
    let before = &value[..caret];
    for (start, mark) in before.char_indices().rev() {
        if mark == '\n' {
            break;
        }
        if !"/$@".contains(mark) {
            continue;
        }
        let prev = before[..start].chars().next_back();
        if prev.is_some_and(|p| {
            !p.is_whitespace()
                && !"（(，。；：".contains(p)
                && !matches!(p,'\u{3040}'..='\u{30ff}'|'\u{3400}'..='\u{9fff}')
        }) {
            continue;
        }
        let query = &before[start + 1..];
        let valid = if mark == '@' {
            if let Some(rest) = query.strip_prefix('"') {
                !rest.contains('"')
            } else {
                !query
                    .chars()
                    .any(|c| c.is_whitespace() || "@\"，。；：".contains(c))
            }
        } else {
            query
                .chars()
                .all(|c| c.is_alphanumeric() || "_.:-".contains(c))
        };
        if valid {
            return Some(Token {
                start,
                end: caret,
                mark,
                query: query.into(),
            });
        }
    }
    None
}
#[derive(Clone)]
struct Choice {
    name: String,
    detail: String,
    insert: String,
    glyph: &'static str,
}
#[derive(Default)]
struct Commands {
    task: String,
    agent: String,
    thread: String,
    announcement: i64,
}
struct SkillCache {
    route: String,
    loaded: std::time::Instant,
    rows: SkillIndex,
}

#[derive(Default)]
pub struct Choices {
    token: Option<Token>,
    anchor: Option<Subscription>,
    rows: Vec<Choice>,
    selected: usize,
    revision: u64,
    loading: bool,
    error: String,
    cache: Option<SkillCache>,
    commands: Commands,
    scroll: ScrollHandle,
}
impl Choices {
    fn sync_commands(
        &mut self,
        task: &str,
        session: &Value,
        transcript: &transcript::Transcript,
    ) -> bool {
        let agent = session.s("agent");
        let thread = session.s("native_session_id");
        let announcement = transcript.command_revision(thread);
        let old = &self.commands;
        if old.task == task
            && old.agent == agent
            && old.thread == thread
            && old.announcement == announcement
        {
            return false;
        }
        self.commands = Commands {
            task: task.into(),
            agent: agent.into(),
            thread: thread.into(),
            announcement,
        };
        self.cache = None;
        true
    }
    pub fn clear(&mut self) {
        self.token = None;
        self.anchor = None;
        self.rows.clear();
        self.revision += 1;
        self.loading = false;
        self.error.clear();
    }
    fn files(api: &Core, route: String, q: &str) -> anyhow::Result<Vec<Choice>> {
        let q = q.trim_start_matches('"');
        let mut query = if q.is_empty() || q.ends_with('/') {
            format!("path={}", enc(q.trim_end_matches('/')))
        } else {
            format!("mode=name&q={}", enc(q))
        };
        let mut rows = vec![];
        loop {
            let page = api.get(&format!("{route}?{query}"))?;
            for v in page["entries"].items() {
                let path = v.s("path");
                let dir = v.yes("directory");
                let name = path.rsplit('/').next().unwrap_or(path);
                let detail = &path[..path.len() - name.len()];
                let mut target = if dir {
                    format!("{path}/")
                } else {
                    path.to_owned()
                };
                if target.chars().any(char::is_whitespace) {
                    target = json!(target).to_string();
                    if dir {
                        target.pop();
                    }
                }
                rows.push(Choice {
                    name: name.into(),
                    detail: detail.into(),
                    insert: format!("@{target}"),
                    glyph: if dir { "folder" } else { "file-text" },
                });
                if rows.len() == 200 {
                    break;
                }
            }
            let cursor = page.s("cursor");
            if cursor.is_empty() {
                break;
            }
            query = format!("cursor={}", enc(cursor));
            if rows.len() == 200 {
                let _ = api.get(&format!("{route}?{query}&cancel=true"));
                break;
            }
        }
        Ok(rows)
    }
    fn skills(&mut self, agent: &str) {
        let (Some(token), Some(cache)) = (&self.token, &self.cache) else {
            return;
        };
        let mut choices = cache.rows.matches(token, agent);
        choices.retain(|c| !self.rows.iter().any(|built_in| built_in.insert == c.insert));
        self.rows.extend(choices);
    }
}
fn save_clipboard_image(root: &std::path::Path, image: &gpui::Image) -> std::io::Result<PathBuf> {
    // Drafts need distinct paths, while both the composer and Core use the basename.
    let dir = root.join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("image.{}", image.format().extension()));
    std::fs::write(&path, image.bytes())?;
    Ok(path)
}

pub(crate) fn paste_files(item: &ClipboardItem) -> std::io::Result<Vec<PathBuf>> {
    let mut files = vec![];
    for entry in item.entries() {
        match entry {
            ClipboardEntry::ExternalPaths(paths) => {
                files.extend(paths.0.iter().filter(|p| p.is_file()).cloned())
            }
            ClipboardEntry::Image(image) => {
                files.push(save_clipboard_image(&data_dir().join("clipboard"), image)?)
            }
            _ => (),
        }
    }
    Ok(files)
}
#[derive(Default)]
struct SkillIndex {
    files: std::collections::BTreeMap<String, String>,
    commands: Vec<(String, String)>,
}

impl SkillIndex {
    fn read(data: &Value) -> Self {
        let mut index = Self::default();
        for header in data["headers"].items().iter().filter_map(|v| v.as_str()) {
            let field = |key: &str| {
                header
                    .lines()
                    .find_map(|s| s.strip_prefix(key))
                    .unwrap_or_default()
                    .trim()
                    .trim_matches(['\'', '"'])
            };
            let name = field("name:");
            if !name.is_empty() {
                index
                    .files
                    .entry(name.to_owned())
                    .or_insert_with(|| field("description:").to_owned());
            }
        }
        let mut seen = HashSet::new();
        for cmd in data["commands"].items() {
            let name = cmd.s("name");
            if name.is_empty() || !seen.insert(name) {
                continue;
            }
            let key = name.strip_prefix("skill:").unwrap_or(name);
            let fallback = index.files.get(key).map(String::as_str).unwrap_or_default();
            let detail = [cmd.s("hint"), first(cmd.s("description"), fallback)]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            index.commands.push((name.to_owned(), detail));
        }
        index
    }

    fn matches(&self, token: &Token, agent: &str) -> Vec<Choice> {
        let q = token.query.to_lowercase();
        let mut entries = Vec::new();
        let mut push = |name: &str, detail: &str, mark: char| {
            let lower = name.to_lowercase();
            let rank = if lower == q {
                0
            } else if lower.starts_with(&q) {
                1
            } else if lower.contains(&q) {
                2
            } else if detail.to_lowercase().contains(&q) {
                3
            } else {
                return;
            };
            entries.push((
                rank,
                Choice {
                    name: format!("{}{name}", token.mark),
                    detail: detail.to_owned(),
                    insert: format!("{mark}{name}"),
                    glyph: "sparkles",
                },
            ));
        };
        let mut provided = HashSet::new();
        if token.mark == '/' {
            for (name, detail) in &self.commands {
                provided.insert(name.strip_prefix("skill:").unwrap_or(name));
                push(name, detail, '/');
            }
        }
        for (name, detail) in &self.files {
            if !provided.contains(name.as_str()) {
                push(name, detail, if agent == "codex" { '$' } else { '/' });
            }
        }
        // Ties keep the agent’s order, then alphabetical file names.
        entries.sort_by_key(|(rank, _)| *rank);
        entries.into_iter().map(|(_, choice)| choice).collect()
    }
}

impl Cala {
    fn composer_field(&self) -> Option<Entity<TextareaState>> {
        match &self.panel {
            Some(Panel::Form) if self.form.picker.is_none() => self.form.prompt.clone(),
            Some(Panel::Forward) => self.popup.forward.as_ref().map(|v| v.note.clone()),
            None => self.chat.as_ref().map(|ch| ch.input.clone()),
            _ => None,
        }
    }
    // Called after history has been applied, including a board-only thread
    // switch. A closed menu stays closed and revalidates on its next lookup.
    pub(crate) fn refresh_commands(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.panel.is_none()
            && self
                .completions
                .token
                .as_ref()
                .is_some_and(|t| matches!(t.mark, '/' | '$'))
            && let Some(ch) = &self.chat
            && self.completions.sync_commands(
                &ch.id,
                &self.board.task(&ch.id)["session"],
                &ch.transcript,
            )
        {
            self.update_completions(false, w, cx);
        }
    }
    pub(crate) fn composer_changed(&mut self, w: &mut Window, cx: &mut Cx) {
        self.update_completions(true, w, cx);
    }
    fn update_completions(&mut self, edited: bool, w: &mut Window, cx: &mut Cx) {
        self.completions.clear();
        let Some(input) = self.composer_field() else {
            return;
        };
        let field = input.read(cx);
        if !field.selected_range().is_empty() || field.is_composing() {
            return;
        }
        let value = field.value();
        let project = self.panel == Some(Panel::Form);
        if edited
            && self.panel.is_none()
            && let Some(ch) = self.chat.as_mut()
        {
            ch.dismissed = false;
        }
        let Some(token) = token_at(&value, input.read(cx).cursor()) else {
            return;
        };
        let (kind, id, agent, provider) = if project {
            let f = &self.form;
            let Some(choice) = f.recipient() else { return };
            (
                "projects",
                f.project.clone(),
                choice.s("agent").to_string(),
                choice.s("provider_id").to_string(),
            )
        } else if self.panel == Some(Panel::Forward) {
            let Some(id) = self.forward_completion_target() else {
                return;
            };
            let session = &self.board.task(id)["session"];
            (
                "tasks",
                id.to_owned(),
                session.s("agent").to_string(),
                String::new(),
            )
        } else {
            let Some(ch) = &self.chat else { return };
            let session = &self.board.task(&ch.id)["session"];
            if token.mark != '@' {
                self.completions
                    .sync_commands(&ch.id, session, &ch.transcript);
            }
            (
                "tasks",
                ch.id.clone(),
                session.s("agent").to_string(),
                String::new(),
            )
        };
        if id.is_empty() {
            return;
        }
        let state = &mut self.completions;
        state.token = Some(token.clone());
        // set_value (including send), selection changes and IME preedit notify
        // the field without emitting Change. Only watch while a menu is open.
        let end = token.end;
        state.anchor = Some(cx.observe(&input, move |a, input, cx| {
            let field = input.read(cx);
            if field.cursor() != end || !field.selected_range().is_empty() || field.is_composing() {
                a.completions.clear();
                cx.notify();
            }
        }));
        state.selected = 0;
        state.scroll = ScrollHandle::new();
        if self.panel.is_none()
            && self
                .chat
                .as_ref()
                .is_some_and(|ch| ch.references.is_empty())
            && token.mark == '/'
            && token.start == 0
        {
            for (name, key, glyph) in [
                ("side", "sideChat", "git-branch"),
                ("clear", "clearContext", "eraser"),
                ("compact", "compact", "arrow-right-to-line"),
            ] {
                if name.starts_with(&token.query) && (name == "side" || token.end == value.len()) {
                    state.rows.push(Choice {
                        name: format!("/{name}"),
                        detail: tr(key),
                        insert: format!("/{name}"),
                        glyph,
                    })
                }
            }
        }
        let files = token.mark == '@';
        let route = if files {
            resource(kind, &id, "files")
        } else if project {
            let mut route = resource(kind, &id, &format!("skills?agent={}", enc(&agent)));
            if !provider.is_empty() {
                route += &format!("&provider_id={}", enc(&provider))
            }
            route
        } else {
            resource(kind, &id, "skills")
        };
        if !files
            && state
                .cache
                .as_ref()
                .is_some_and(|cache| cache.route == route && cache.loaded.elapsed().as_secs() < 30)
        {
            state.skills(&agent);
            return;
        }
        let revision = state.revision;
        state.loading = true;
        cx.spawn_in(w, async move |this, cx| {
            if files && !token.query.is_empty() {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await
            }
            let _ = this.update_in(cx, |a, w, cx| {
                if a.completions.revision != revision {
                    return;
                }
                let key = route.clone();
                a.job(
                    w,
                    cx,
                    move |api| {
                        if files {
                            Choices::files(&api, route, &token.query).map(Ok)
                        } else {
                            api.get(&route).map(|v| Err(SkillIndex::read(&v)))
                        }
                    },
                    move |a, result, _, cx| {
                        let state = &mut a.completions;
                        if state.revision != revision {
                            return;
                        }
                        state.loading = false;
                        match result {
                            Ok(Ok(rows)) => state.rows = rows,
                            Ok(Err(rows)) => {
                                state.cache = Some(SkillCache {
                                    route: key,
                                    loaded: std::time::Instant::now(),
                                    rows,
                                });
                                state.skills(&agent);
                            }
                            Err(e) => state.error = e.to_string(),
                        }
                        cx.notify()
                    },
                )
            });
        })
        .detach();
    }
    fn accept_completion(&mut self, index: usize, submit: bool, w: &mut Window, cx: &mut Cx) {
        let Some(input) = self.composer_field() else {
            return;
        };
        let state = &mut self.completions;
        let Some(choice) = state.rows.get(index).cloned() else {
            return;
        };
        let Some(token) = state.token.take() else {
            return;
        };
        state.clear();
        let text = input.read(cx).value();
        if !text.is_char_boundary(token.start) || !text.is_char_boundary(token.end) {
            return;
        }
        if self.panel.is_none()
            && self
                .chat
                .as_ref()
                .is_some_and(|ch| ch.references.is_empty())
            && token.start == 0
            && token.end == text.len()
        {
            if choice.insert == "/side" {
                self.open_side(Some(""), w, cx);
                return;
            } else if submit
                && matches!(choice.insert.as_str(), "/clear" | "/compact")
                && *text == choice.insert
            {
                self.send_chat(w, cx);
                return;
            }
        }
        let tail = &text[token.end..];
        let mut value = format!("{}{}", &text[..token.start], choice.insert);
        if choice.glyph != "folder" && !tail.starts_with(char::is_whitespace) {
            value.push(' ')
        }
        let caret = value.len();
        value += tail;
        input.update(cx, |s, cx| {
            s.set_value(value, w, cx);
            s.set_selected_range(caret..caret, cx);
            s.focus(w, cx)
        });
        self.composer_changed(w, cx);
        cx.notify()
    }
    fn apply_ghost(&mut self, w: &mut Window, cx: &mut Cx) {
        if let Some(ch) = self.chat.as_mut() {
            let field = ch.input.read(cx);
            let value = field.value();
            let Some(rest) = suggestion_tail(ch, field, &value) else {
                return;
            };
            let next = format!("{value}{rest}");
            ch.input.update(cx, |s, cx| {
                let end = next.len();
                s.set_value(next, w, cx);
                s.set_selected_range(end..end, cx);
                s.focus(w, cx)
            });
            ch.dismissed = true;
        }
        cx.notify()
    }
    pub(crate) fn composer_key(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Cx) -> bool {
        let Some(input) = self.composer_field() else {
            return false;
        };
        let field = input.read(cx);
        let k = &e.keystroke;
        if !field.focus_handle(cx).is_focused(w) || field.is_composing() || k.modifiers.modified() {
            return false;
        }
        let value = field.value();
        let state = &mut self.completions;
        if state.token.is_some() {
            let len = state.rows.len();
            match k.key.as_str() {
                "escape" => state.clear(),
                "down" | "up" if len > 0 => {
                    state.selected =
                        (state.selected + if k.key == "up" { len - 1 } else { 1 }) % len;
                    state.scroll.scroll_to_item(state.selected);
                }
                "tab" | "enter" | "right"
                    if len > 0 && (k.key != "right" || field.cursor() == value.len()) =>
                {
                    let index = state.selected;
                    self.accept_completion(index, k.key == "enter", w, cx)
                }
                "enter" if !state.error.is_empty() => self.composer_changed(w, cx),
                "enter" if state.loading => (),
                _ => return false,
            }
        } else if let Some(ch) = self.chat.as_mut().filter(|_| self.panel.is_none()) {
            let has_ghost = suggestion_tail(ch, field, &value).is_some();
            match k.key.as_str() {
                "tab" | "right" if has_ghost => self.apply_ghost(w, cx),
                "escape" if has_ghost => {
                    ch.dismissed = true;
                }
                "up" if value.is_empty() => {
                    if let Some(last) = ch
                        .transcript
                        .rows
                        .iter()
                        .rev()
                        .find(|m| m.role == transcript::Role::User)
                    {
                        input.update(cx, |s, cx| s.set_value(last.text.clone(), w, cx))
                    } else {
                        let query = routed(
                            &owner(&ch.id),
                            &format!(
                                "events?task_id={}&latest_prompt=true",
                                enc(&forms::native_id(&ch.id))
                            ),
                        );
                        self.job(
                            w,
                            cx,
                            move |core| core.get(&query),
                            move |a, r, w, cx| {
                                if a.chat.as_ref().is_some_and(|ch| ch.input == input)
                                    && input.read(cx).value().is_empty()
                                    && let Ok(v) = r
                                    && let Some(p) = v["events"]
                                        .items()
                                        .iter()
                                        .rev()
                                        .find(|e| !e["payload"].s("prompt").is_empty())
                                {
                                    input.update(cx, |s, cx| {
                                        s.set_value(p["payload"].s("prompt").to_owned(), w, cx)
                                    });
                                }
                            },
                        )
                    }
                }
                _ => return false,
            }
        } else {
            return false;
        }
        cx.stop_propagation();
        w.prevent_default();
        cx.notify();
        true
    }
    pub(crate) fn completion_menu(&self, cx: &Cx) -> Stateful<Div> {
        let state = &self.completions;
        let c = self.colors;
        let mut menu = col()
            .id("completions")
            .w(px(384.))
            .max_w(relative(1.))
            .max_h(px(260.))
            .flex_none()
            .rounded(px(12.))
            .shadow_lg()
            .border_1()
            .border_color(c.line)
            .bg(c.card)
            .p(px(6.))
            .overflow_y_scroll()
            .track_scroll(&state.scroll);
        for (i, item) in state.rows.iter().enumerate() {
            menu = menu.child(
                action(("option", i), cx, move |a, w, cx| {
                    a.accept_completion(i, true, w, cx)
                })
                .on_hover(cx.listener(move |a, over: &bool, _, cx| {
                    if *over {
                        a.completions.selected = i;
                        cx.notify()
                    }
                }))
                .h(px(34.))
                .px(px(8.))
                .gap(px(8.))
                .rounded(px(6.))
                .flex_none()
                .when(i == state.selected, |v| v.bg(c.selected))
                .child(icon(item.glyph, 16., c.sub))
                .child(label(item.name.clone(), ty::ACTION, c.text).max_w(relative(0.72)))
                .child(label(item.detail.clone(), ty::CONTROL, c.muted).flex_1())
                .when(i == state.selected, |v| {
                    v.child(icon("corner-down-left", 13., c.muted))
                }),
            );
        }
        if state.rows.is_empty() {
            menu = menu.child(
                action("retry", cx, Self::composer_changed)
                    .p(px(10.))
                    .child(label(
                        tr(if state.loading {
                            "loading"
                        } else if state.error.is_empty() {
                            "noResults"
                        } else {
                            "retry"
                        }),
                        ty::BODY,
                        c.sub,
                    )),
            );
        }
        menu
    }
    pub(crate) fn has_completion(&self) -> bool {
        self.completions.token.is_some()
    }
    pub(super) fn composer_style(
        &self,
        field: &TextareaState,
        comparing: bool,
        w: &Window,
    ) -> (impl FnOnce(Textarea) -> Textarea + use<>, f32) {
        let size = self.prefs.chat_size as f32;
        let line = f32::from(ty::content(size).leading());
        let rows = if comparing {
            4.
        } else {
            (f32::from(w.viewport_size().height) * 0.24 / line)
                .floor()
                .clamp(1., 11.)
        };
        // A multi-line editor lays out a whole number of pixels per row.
        // Keep the outer height aligned with the desktop's 1.5em line box.
        let visible = (field.display_map().wrap_row_count() as f32).min(rows);
        let inset = (10. - (line.round() - line) * visible) * 0.5;
        // Textarea adds internal editor insets even with the outer border
        // disabled. XSmall supplies the 4px horizontal inset and no vertical one.
        let text = move |input: Textarea| {
            input
                .xsmall()
                .appearance(false)
                .bordered(false)
                .typography(ty::content(size))
                .font_weight(FontWeight::NORMAL)
                .max_h(px(rows * line + 10.))
                .px(px(0.))
                .py(px(inset))
        };
        (text, inset)
    }
    pub(crate) fn chat_textarea(
        &self,
        ch: &session::Chat,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Stateful<Div> {
        let c = self.colors;
        let field = ch.input.read(cx);
        let value = field.value();
        let ghost = if self.has_completion() || self.board.task(&ch.id).s("status") == "queued" {
            None
        } else {
            suggestion_tail(ch, field, &value)
        };
        // Both the session and comparison panes use this field. Derive its
        // hint from the visible prediction and quote chips, including when
        // the user restores a queued message without changing the text.
        if value.is_empty() {
            let hint = if ghost.is_some() {
                String::new()
            } else if ch.references.is_empty() {
                tr("chatMessage")
            } else {
                tr("composeOrForwardQuote")
            };
            if field.presentation().placeholder().as_str() != hint {
                ch.input.update(cx, |s, cx| s.set_placeholder(hint, w, cx));
            }
        }
        let owner = cx.weak_entity();
        let comparing = self.comparing();
        let size = self.prefs.chat_size as f32;
        let line = f32::from(ty::content(size).leading());
        let (style, inset) = self.composer_style(ch.input.read(cx), comparing, w);
        let text = |input: Textarea| {
            style(input)
                .disabled(self.board.task(&ch.id).s("status") == "queued")
                .on_paste(move |item, _, cx| {
                    owner
                        .update(cx, |a, cx| {
                            if a.chat.is_none() {
                                return false;
                            }
                            match paste_files(item) {
                                Ok(files) if !files.is_empty() => {
                                    a.stage_files(files, cx);
                                    true
                                }
                                Err(e) => {
                                    a.error = e.to_string();
                                    cx.notify();
                                    true
                                }
                                _ => false,
                            }
                        })
                        .unwrap_or(false)
                })
        };
        let mut area = col()
            .id("compose-text")
            .relative()
            .min_h(px(if comparing { 32. } else { 46. }))
            .flex_none()
            .textarea(&ch.input, text);
        if let Some(rest) = ghost {
            let ghost = row()
                .absolute()
                .top(px(inset))
                .left(px(4.))
                .right(px(2.))
                .h(px(line))
                .font_weight(FontWeight::NORMAL)
                .when(!value.is_empty(), |v| {
                    v.child(
                        label(value.to_string(), ty::content(size), c.text.opacity(0.)).flex_none(),
                    )
                })
                .child(
                    action("prediction", cx, Self::apply_ghost)
                        .min_w_0()
                        .gap(px(6.))
                        .child(label(rest.to_string(), ty::content(size), c.muted))
                        .child(
                            label("Tab", ty::META_VALUE, c.sub)
                                .px(px(5.))
                                .py(px(1.))
                                .border_1()
                                .border_color(c.seam)
                                .rounded(px(4.)),
                        ),
                );
            area = area.child(ghost);
        }
        area
    }
}
#[cfg(test)]
mod tests {
    use super::{SkillIndex, continuation, token_at};
    #[test]
    fn pasted_images_keep_readable_names_and_independent_draft_paths() {
        use gpui::{Image, ImageFormat};
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let paste = |format, byte| {
            super::save_clipboard_image(&root, &Image::from_bytes(format, vec![byte])).unwrap()
        };
        let first = paste(ImageFormat::Png, 1);
        let second = paste(ImageFormat::Png, 2);
        let jpeg = paste(ImageFormat::Jpeg, 3);
        assert!(first.ends_with("image.png") && second.ends_with("image.png"));
        assert!(jpeg.ends_with("image.jpg"));
        assert_ne!(first, second);
        assert_eq!(std::fs::read(&first).unwrap(), [1]);
        std::fs::remove_file(&first).unwrap();
        let mut files = crate::attachment::Selection::restore(vec![first, second.clone()], false);
        let replacement = paste(ImageFormat::Png, 4);
        assert!(files.try_add(vec![replacement.clone()], None, 0));
        assert_eq!(files.paths(), [replacement, second]);
        assert!(files.missing().is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn command_announcements_invalidate_only_the_current_thread() {
        use super::{
            Choices, SkillCache,
            transcript::{EventPage, Transcript},
        };
        use serde_json::{Value, json};
        let acp = |id, list: Value| {
            json!({"id":id,"kind":"agent.frame","payload":{"method":"acp/event","params":{"threadId":"t","event":{
                "method":"session/update","params":{"update":{"sessionUpdate":"available_commands_update","availableCommands":list}}
            }}}})
        };
        let claude = |id, parent: Value| {
            json!({"id":id,"kind":"agent.frame","payload":{"method":"claude/event","params":{"threadId":"other","event":{
                "type":"system","subtype":"init","parent_tool_use_id":parent,"slash_commands":[]
            }}}})
        };
        let mut history = Transcript::default();
        let mut choices = Choices::default();
        let session = json!({"agent":"pi","native_session_id":"t"});
        choices.sync_commands("task", &session, &history);
        for (id, list) in [
            (1, json!([])),
            (2, json!([{"name":"zoom"}])),
            (3, json!([])),
        ] {
            history.apply(&EventPage::from(json!({"events":[acp(id,list.clone())]})));
            assert!(choices.sync_commands("task", &session, &history));
            assert!(choices.cache.is_none());
            let old = choices.revision;
            choices.clear();
            assert_ne!(old, choices.revision);
            choices.token = token_at("/", 1);
            choices.cache = Some(SkillCache {
                route: "tasks/task/skills".into(),
                loaded: std::time::Instant::now(),
                rows: SkillIndex::read(&json!({"commands":list})),
            });
            choices.skills("pi");
            assert_eq!(choices.rows.len(), usize::from(id == 2));
            assert!(!choices.sync_commands("task", &session, &history));
        }
        history.apply(&EventPage::from(
            json!({"events":[claude(4,Value::Null),claude(5,json!("nested"))]}),
        ));
        assert_eq!(history.command_revision("other"), 4);
        assert!(!choices.sync_commands("task", &session, &history));
        assert!(choices.cache.is_some());
        assert!(choices.sync_commands(
            "task",
            &json!({"agent":"pi","native_session_id":"other"}),
            &history
        ));
        assert!(choices.cache.is_none());
    }
    #[test]
    fn native_commands_keep_order_and_only_shadow_slash_skills() {
        let index = SkillIndex::read(&serde_json::json!({
            "headers":["name: check\ndescription: 检查","name: alpha"],
            "commands":[{"name":"zoom"},{"name":"skill:check","hint":"file"},{"name":"zoom"}]
        }));
        let token = |s: &str| token_at(s, s.len()).unwrap();
        let rows = index.matches(&token("/"), "claude");
        assert_eq!(
            rows.iter().map(|c| c.insert.as_str()).collect::<Vec<_>>(),
            ["/zoom", "/skill:check", "/alpha"]
        );
        assert_eq!(rows[1].detail, "file · 检查");
        assert_eq!(
            index.matches(&token("/skill:ch"), "claude")[0].insert,
            "/skill:check"
        );
        assert_eq!(index.matches(&token("$ch"), "codex")[0].insert, "$check");
        assert!(token_at("/skill:check", 6).is_none());
    }
    #[test]
    fn accepting_a_suggestion_preserves_typed_prefix() {
        assert_eq!(continuation("GPui", "gpui 文档"), Some(" 文档"));
        assert_eq!(continuation("检查", "检查提交"), Some("提交"));
        assert_eq!(continuation("K", "Köln"), Some("öln"));
        assert_eq!(continuation("K", "Kelvin"), Some("elvin"));
        assert_eq!(continuation("写入", "写入"), None);
        assert_eq!(continuation("print", "push"), None);
        assert_eq!(continuation("print", "pr"), None);
    }
    #[test]
    fn utf8_token_boundaries() {
        for s in [
            "联系foo@example.test",
            "https://cala.dev",
            "/tmp/x",
            "$hello world",
        ] {
            assert!(token_at(s, s.len()).is_none())
        }
        for (v, want) in [
            ("请看@src/lib.rs", "src/lib.rs"),
            ("打开@\"文件 A", "\"文件 A"),
            ("试试$review", "review"),
            ("/cl", "cl"),
        ] {
            assert_eq!(token_at(v, v.len()).unwrap().query, want);
        }
        assert!(token_at("光标@中文", 10).is_none())
    }
}
