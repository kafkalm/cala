//! The turn clock and tool timeline share the chat's entity and scroll anchor.
//! Both inline and detached views point at the same immutable patch data.
use super::*;
use changes::Patch;
use gpui_component::label::Label;
use gpui_component::scroll::{ScrollableElement, ScrollbarAxis};
use session::Chat;
use std::sync::Arc;
use transcript::{Message, Role};

#[derive(Clone)]
pub struct FilePatch {
    path: SharedString,
    patch: Arc<Patch>,
}
impl FilePatch {
    pub fn storage(&self) -> usize {
        self.path.len() + self.patch.storage()
    }
    pub fn new(path: &str, text: String) -> Self {
        Self {
            path: path.to_owned().into(),
            patch: Arc::new(Patch::parse(text)),
        }
    }
}

pub fn split_patch(text: &str) -> Vec<FilePatch> {
    let mut files = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let end = rest.find("\ndiff --git ").map_or(rest.len(), |i| i + 1);
        let (section, tail) = rest.split_at(end);
        let target = section
            .lines()
            .find_map(|line| line.strip_prefix("+++ b/"))
            .or_else(|| {
                section
                    .strip_prefix("diff --git a/")?
                    .lines()
                    .next()?
                    .rsplit_once(" b/")
                    .map(|(_, name)| name)
            });
        files.push(FilePatch::new(
            target.unwrap_or(&tr("changes")),
            section.into(),
        ));
        rest = tail;
    }
    files
}

pub fn tool_title(command: &str, action: &Value) -> String {
    let path = action.s("path");
    match action.s("type") {
        "read" if !path.is_empty() || !action.s("name").is_empty() => {
            return format!(
                "{} {}",
                tr("toolRead"),
                first(
                    action.s("name"),
                    path.rsplit(['/', '\\']).next().unwrap_or("")
                )
            );
        }
        "search" if !action.s("query").is_empty() => {
            return format!("{} {}", tr("search"), action.s("query"));
        }
        "listFiles" if !path.is_empty() => return format!("{} {}", tr("toolList"), path),
        _ => (),
    }
    let unwrap = || {
        let (shell, rest) = command.split_once(char::is_whitespace)?;
        if !matches!(shell.rsplit('/').next()?, "sh" | "bash" | "zsh" | "fish") {
            return None;
        }
        let (opt, arg) = rest.trim_start().split_once(char::is_whitespace)?;
        if !opt
            .strip_prefix('-')?
            .strip_suffix('c')?
            .chars()
            .all(|c| matches!(c, 'i' | 'l'))
        {
            return None;
        }
        let arg = arg.trim();
        let quote = arg.chars().next().filter(|q| matches!(q, '\'' | '"'))?;
        arg.strip_prefix(quote)?.strip_suffix(quote)
    };
    let mut head = unwrap().unwrap_or(command).trim();
    for stop in ["\n", ";", "&&", "||"] {
        if let Some((s, _)) = head.split_once(stop) {
            head = s.trim_end()
        }
    }
    let name = head
        .split_whitespace()
        .next()
        .unwrap_or("")
        .rsplit('/')
        .next()
        .unwrap_or("");
    let end = name
        .find(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '-' | '.' | '_'))
        .unwrap_or(name.len());
    if end == 0 {
        return tr("toolCall");
    }
    let short = if head.encode_utf16().count() <= 60 && !head.contains(['<', '>', '{', '}']) {
        head
    } else {
        &name[..end]
    };
    format!("{} {short}", tr("toolRun"))
}

#[derive(Clone)]
struct File {
    path: SharedString,
    patches: Vec<Arc<Patch>>,
}
fn group(files: &[FilePatch]) -> Vec<File> {
    let mut index = HashMap::new();
    let mut rows = Vec::new();
    for f in files {
        let i = *index.entry(&f.path).or_insert_with(|| {
            rows.push(File {
                path: f.path.clone(),
                patches: Vec::new(),
            });
            rows.len() - 1
        });
        rows[i].patches.push(f.patch.clone());
    }
    rows
}

fn summary(n: usize) -> String {
    format!(
        "{} · {n} {}",
        tr("changes"),
        tr(if n == 1 { "fileUnit" } else { "filesUnit" })
    )
}
fn activity_label(m: &Message) -> String {
    if m.role == Role::Diff {
        if let [file] = &m.files[..] {
            return format!(
                "{} · {}",
                tr("changes"),
                file.path.rsplit('/').next().unwrap_or("")
            );
        }
        return summary(m.files.len());
    }
    first(&m.heading, &tr("toolCall")).to_owned()
}
fn clock(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|d| {
            d.with_timezone(&chrono::Local)
                .format("%H:%M:%S")
                .to_string()
        })
        .unwrap_or_default()
}

impl Cala {
    pub(crate) fn toggle_activity(
        &mut self,
        field: EntityId,
        event: i64,
        i: usize,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(ch) = self.chat_by_field(field) else {
            return;
        };
        // A disclosure grows under the pointer. Keep its header in place,
        // including when it is the last step of a completed turn.
        ch.list.pause_following_tail();
        let opening = ch.expanded.insert(event);
        if !opening {
            ch.expanded.remove(&event);
        }
        ch.list.remeasure_items(i..i + 1);
        if opening
            && !ch.paging
            && ch.earlier.is_none()
            && ch.transcript.older
            && ch
                .transcript
                .rows
                .get(i.saturating_sub(ch.prefix()))
                .is_some_and(|m| m.event == event && m.role == Role::Agent && m.interval.is_none())
        {
            let id = ch.id.clone();
            self.fetch_for(id, true, w, cx)
        }
    }

    pub(crate) fn execution(
        &self,
        ch: &Chat,
        m: &Message,
        i: usize,
        width: f32,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let c = self.colors;
        let mut view = col()
            .ml(px(8.))
            .pl(px(16.))
            .border_l_1()
            .border_color(c.seam)
            .mb(px(16.))
            .text_size(px(12.))
            .line_height(px(18.6))
            .text_color(c.sub);
        if let Some((a, b)) = m.interval {
            view = view.child(
                row()
                    .gap(px(6.))
                    .h(px(25.05))
                    .flex_none()
                    .child(label(format!("{}  {}", tr("start"), clock(a)), 11., c.sub))
                    .child(label("→", 11., c.sub))
                    .child(label(
                        format!("{}  {}", tr("boardDone"), clock(b)),
                        11.,
                        c.sub,
                    )),
            );
        }
        for msg in &m.steps {
            view = view.child(if msg.role == Role::Agent {
                col().py(px(6.)).text_color(c.text).child(self.rich_answer(
                    ch,
                    msg,
                    width - 25.,
                    None,
                    w,
                    cx,
                ))
            } else if msg.role == Role::Receipt {
                self.receipt_view(msg, true)
            } else if msg.activity() {
                self.step(ch, msg, i, Some(m), w, cx)
            } else {
                let text = if msg.role == Role::Plan {
                    msg.text
                        .lines()
                        .filter_map(|s| s.split_once(' ').map(|p| p.1))
                        .collect::<Vec<_>>()
                        .join(" · ")
                } else {
                    msg.heading.clone()
                };
                row()
                    .py(px(4.))
                    .gap(px(6.))
                    .child(icon("file-text", 14., c.sub))
                    .child(
                        label(text, 12., c.sub)
                            .whitespace_normal()
                            .line_height(px(18.)),
                    )
            })
        }
        view
    }

    fn step(
        &self,
        ch: &Chat,
        m: &Message,
        i: usize,
        turn: Option<&Message>,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let c = self.colors;
        let field = ch.input.entity_id();
        let id = m.event;
        let open = ch.expanded.contains(&id);
        let expandable =
            m.role == Role::Diff || m.folded() || !m.text.is_empty() || !m.command.is_empty();
        let (glyph, tone) = match m.status.as_str() {
            _ if m.role == Role::Diff => ("file-text", c.sub),
            "failed" | "interrupted" => ("x", c.attention),
            "running" => ("loader-circle", c.work),
            _ => ("check", c.sub),
        };
        let name = activity_label(m);
        let mut header = row()
            .h(px(if turn.is_some() { 36.15 } else { 35.5 }))
            .gap(px(8.))
            .flex_none()
            .child(icon(glyph, 14., tone))
            .child(label(name.clone(), 13., c.sub).flex_1());
        if !expandable {
            return header;
        }
        header = header.child(icon(
            if open {
                "chevron-down"
            } else {
                "chevron-right"
            },
            14.,
            c.sub,
        ));
        let mut block = col().id(("step", id as usize)).flex_none().child(
            header
                .id("show")
                .key_button(c.focus())
                .aria_label(name)
                .aria_expanded(open)
                .cursor_pointer()
                .on_click(cx.listener(move |a, _, w, cx| {
                    cx.stop_propagation();
                    a.toggle_activity(field, id, i, w, cx);
                    cx.notify()
                })),
        );
        if open {
            // The final pre's bottom margin collapses into the space after the turn.
            if m.role != Role::Diff
                && !turn
                    .and_then(|t| t.steps.last())
                    .is_some_and(|s| s.event == id)
            {
                block = block.mb(px(8.));
            }
            if m.role == Role::Diff {
                block = block.child(self.patch_group(ch, m, i, true, cx))
            } else if m.folded() || m.text.len() > 2048 || m.text.lines().nth(24).is_some() {
                block = block.child(console(ch, m, i, c, w, cx));
            } else {
                let value = match (m.command.is_empty(), m.text.is_empty()) {
                    (true, _) => m.text.clone(),
                    (_, true) => m.command.clone(),
                    _ => format!("{}\n{}", m.command, m.text),
                };
                let detail = col()
                    .id("raw")
                    .ml(px(24.))
                    .py(px(4.))
                    .px(px(10.))
                    .border_l_1()
                    .border_color(c.seam)
                    .max_h(px(180.))
                    .overflow_scroll()
                    .font_family(MONO)
                    .text_size(px(12.))
                    .text_color(c.sub)
                    .line_height(px(18.))
                    .whitespace_nowrap();
                block = block.child(
                    detail.child(
                        div().flex_none().child(
                            Label::new(value)
                                .line_height(px(18.))
                                .text_color(c.sub)
                                .selectable(true),
                        ),
                    ),
                );
            }
        }
        col().child(block)
    }
}

impl File {
    fn len(&self) -> usize {
        self.patches.iter().map(|p| p.len().max(1)).sum()
    }
    fn header(
        &self,
        i: usize,
        open: bool,
        c: Colors,
        cx: &Cx,
        f: impl Fn(&mut Cala, &mut Window, &mut Cx) + 'static,
    ) -> Stateful<Div> {
        let (added, removed) = self
            .patches
            .iter()
            .map(|p| p.stats())
            .fold((0, 0), |(a, b), (x, y)| (a + x, b + y));
        let title = self.path.clone();
        action(("show-file", i), cx, f)
            .h(px(if i == 0 { 34. } else { 35. }))
            .w_full()
            .flex_none()
            .when(i > 0, |v| v.border_t_1().border_color(c.seam))
            .gap(px(8.))
            .px(px(12.))
            .child(icon(
                if open {
                    "chevron-down"
                } else {
                    "chevron-right"
                },
                13.,
                c.sub,
            ))
            .child(icon("file-text", 14., c.sub))
            .child(
                label(self.path.clone(), 12., c.text)
                    .flex_1()
                    .id("name")
                    .tooltip(move |w, cx| {
                        gpui_component::tooltip::Tooltip::new(title.clone()).build(w, cx)
                    }),
            )
            .when(self.patches.iter().any(|p| p.len() > 0), |x| {
                x.child(
                    label(format!("+{added}"), 12., c.done)
                        .w(px(31.))
                        .text_right(),
                )
                .child(
                    label(format!("−{removed}"), 12., rgb(0xc36f78).into())
                        .w(px(31.))
                        .text_right(),
                )
            })
    }
    fn line(&self, mut i: usize, c: Colors) -> Div {
        for p in &self.patches {
            if i < p.len() {
                return p.line(i, c);
            }
            if i == 0 {
                return unavailable(c);
            }
            i -= p.len().max(1);
        }
        div()
    }
}
fn unavailable(c: Colors) -> Div {
    label(tr("noPatchSuppliedByThisEvent"), 11., c.sub).p(px(12.))
}
fn diff_head(n: usize, c: Colors) -> Div {
    row()
        .h(px(35.))
        .w_full()
        .px(px(12.))
        .flex_none()
        .gap(px(8.))
        .bg(c.panel)
        .border_b_1()
        .border_color(c.seam)
        .child(label(summary(n), 12., c.sub).flex_1())
}

pub(crate) struct DiffTab {
    field: EntityId,
    event: i64,
    files: Vec<File>,
    list: ListState,
    headers: Vec<usize>,
    folded: HashSet<usize>,
    width: f32,
}
impl DiffTab {
    fn new(field: EntityId, event: i64, files: Vec<File>) -> Self {
        let mut n = 1;
        let headers = files
            .iter()
            .map(|f| {
                let i = n;
                n += 1 + f.len();
                i
            })
            .collect();
        let width = files
            .iter()
            .flat_map(|f| f.patches.iter().map(|p| p.width()))
            .fold(0., f32::max);
        Self {
            files,
            field,
            event,
            headers,
            width,
            list: ListState::new(n, ListAlignment::Top, px(220.)),
            folded: HashSet::new(),
        }
    }
    fn toggle(&mut self, i: usize) {
        let first = self.headers[i] + 1;
        let n = self.files[i].len();
        let folding = self.folded.insert(i);
        if folding {
            self.list.splice(first..first + n, 0)
        } else {
            self.folded.remove(&i);
            self.list.splice(first..first, n)
        }
        for h in &mut self.headers[i + 1..] {
            if folding { *h -= n } else { *h += n }
        }
    }
    fn row(&self, ix: usize, c: Colors, cx: &Cx) -> Div {
        if ix == 0 {
            return diff_head(self.files.len(), c);
        }
        let i = self.headers.partition_point(|h| *h <= ix) - 1;
        let file = &self.files[i];
        let pos = ix - self.headers[i];
        if pos > 0 {
            return file.line(pos - 1, c);
        }
        col().w_full().child(
            file.header(i, !self.folded.contains(&i), c, cx, move |a, _, _| {
                let desk = a.desk_mut();
                if let Some(tools::Tab::Diff(tab)) = desk.tabs.get_mut(desk.active) {
                    tab.toggle(i)
                }
            }),
        )
    }
}

impl Cala {
    pub(crate) fn full_diff(&self, tab: &DiffTab, cx: &Cx) -> Div {
        col().flex_1().pt(px(28.)).px(px(28.)).pb(px(16.)).child(
            row()
                .id(("full-diff", tab.event as usize))
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_x_scroll()
                .child(
                    list(
                        tab.list.clone(),
                        cx.processor(|a, i: usize, _, cx| {
                            if let Some(tools::Tab::Diff(t)) = a.desk().selected() {
                                t.row(i, a.colors, cx)
                                    .id(("diff-row", i))
                                    .into_any_element()
                            } else {
                                div().into_any_element()
                            }
                        }),
                    )
                    .h_full()
                    .w_full()
                    .min_w(px(tab.width)),
                ),
        )
    }
    fn open_turn_diff(&mut self, field: EntityId, event: i64, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = self.chat_by_field(field) else {
            return;
        };
        let task = ch.id.clone();
        let Some(m) = ch.transcript.rows.iter().find(|m| m.event == event) else {
            return;
        };
        let files = group(&m.files);
        self.input_focus(&task, w, cx);
        self.reveal_tools(w, cx);
        let desk = self.desk_mut();
        if let Some(i) = desk
            .tabs
            .iter()
            .position(|t| matches!(t,tools::Tab::Diff(tab) if tab.field==field&&tab.event==event))
        {
            self.select_tool(i, w, cx)
        } else {
            desk.push(tools::Tab::Diff(DiffTab::new(field, event, files)), cx)
        }
    }
    pub(crate) fn patch_group(
        &self,
        ch: &Chat,
        m: &Message,
        row_ix: usize,
        nested: bool,
        cx: &Cx,
    ) -> Div {
        let c = self.colors;
        let field = ch.input.entity_id();
        let event = m.event;
        let files = group(&m.files);
        if files.is_empty() {
            return col();
        }
        let head = diff_head(files.len(), c)
            .when(nested, |h| h.h(px(34.)))
            .when(!nested, |h| {
                h.child(
                    tool("expand-diff", "maximize-2", c, cx, move |a, w, cx| {
                        a.open_turn_diff(field, event, w, cx)
                    })
                    .tool_label(tr("expandDiff"))
                    .size(px(22.)),
                )
            });
        let mut rows = col()
            .id(("files", event as usize))
            .max_h(px(312.))
            .overflow_y_scroll();
        for (i, file) in files.into_iter().enumerate() {
            let key = (event, nested, i);
            let open = ch.patches.contains(&key);
            let header = file.header(i, open, c, cx, move |a, _, _| {
                if let Some(ch) = a.chat_by_field(field) {
                    ch.list.pause_following_tail();
                    if !ch.patches.remove(&key) {
                        ch.patches.insert(key);
                    }
                    ch.list.remeasure_items(row_ix..row_ix + 1)
                }
            });
            let mut body = col().id(("file-diff", i)).flex_none().child(header);
            if open {
                for (j, p) in file.patches.into_iter().enumerate() {
                    if p.len() == 0 {
                        body = body.child(unavailable(c));
                        continue;
                    }
                    let height = (22.75 * p.len() as f32).min(260.);
                    let widest = p.widest();
                    body = body.child(
                        uniform_list(
                            ("hunks", j),
                            p.len(),
                            move |range: std::ops::Range<usize>, _, _| {
                                range.map(|ix| p.line(ix, c)).collect::<Vec<_>>()
                            },
                        )
                        .with_width_from_item(Some(widest))
                        .with_horizontal_sizing_behavior(
                            ListHorizontalSizingBehavior::Unconstrained,
                        )
                        .w_full()
                        .flex_none()
                        .h(px(height)),
                    )
                }
            }
            rows = rows.child(body);
        }
        col()
            .flex_none()
            .border_1()
            .border_color(c.seam)
            .rounded(px(10.))
            .overflow_hidden()
            .child(head)
            .child(rows)
    }
}

fn action_summary(entries: &[&Message]) -> Option<String> {
    if entries.len() < 2 {
        return None;
    }
    let key = if entries.iter().all(|m| m.action == "read") {
        "readFiles"
    } else if entries.iter().all(|m| m.action == "search") {
        "ranSearches"
    } else if entries
        .iter()
        .all(|m| !m.command.is_empty() && matches!(m.action.as_str(), "" | "unknown"))
    {
        "ranCommands"
    } else {
        return None;
    };
    Some(tr(key).replace("{count}", &entries.len().to_string()))
}
impl Cala {
    pub(crate) fn action_group(
        &self,
        ch: &Chat,
        m: &Message,
        row_ix: usize,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let Some(i) = row_ix.checked_sub(ch.prefix()) else {
            return self.step(ch, m, row_ix, None, w, cx);
        };
        if i > 0 && ch.transcript.rows[i - 1].activity() {
            return col();
        }
        let entries = ch.transcript.rows[i..]
            .iter()
            .take_while(|r| r.activity())
            .filter(|r| r.status != "replaced")
            .collect::<Vec<_>>();
        let Some(last) = entries.last() else {
            return col();
        };
        let running = self.board.task(&ch.id).s("status") == "running";
        let since = if running {
            ch.transcript
                .working()
                .filter(|(ix, _)| ch.transcript.rows[*ix].event == last.event)
                .map(|(_, t)| t)
        } else {
            None
        };
        let active = entries
            .iter()
            .rfind(|m| running && m.status == "running")
            .copied();
        let latest = active.unwrap_or(last);
        let summary = if active.is_none() && latest.status == "completed" {
            action_summary(&entries)
        } else {
            None
        };
        let show_count = entries.len() > 1 && summary.is_none();
        let event = m.event;
        let open = ch.groups.contains(&event);
        let field = ch.input.entity_id();
        let c = self.colors;
        let mut head = action("open-group", cx, move |a, _, _| {
            if let Some(ch) = a.chat_by_field(field) {
                let tail = ch.list.is_following_tail();
                if !ch.groups.remove(&event) {
                    ch.groups.insert(event);
                }
                ch.list.remeasure_items(row_ix..row_ix + 1);
                if tail {
                    ch.list.scroll_to_end()
                }
            }
        })
        .h(px(31.5))
        .gap(px(6.))
        .flex_none()
        .when(active.is_some(), |v| {
            v.child(icon("loader-circle", 14., c.work))
        })
        .child(
            label(
                summary.unwrap_or_else(|| activity_label(latest)),
                13.,
                if active.is_some() { c.text } else { c.sub },
            )
            .flex_shrink_1(),
        )
        .when(show_count, |v| {
            v.child(
                label(
                    tr("sessionSteps").replace("{count}", &entries.len().to_string()),
                    11.,
                    c.sub,
                )
                .flex_none(),
            )
        });
        if latest.status == "interrupted"
            && let Some(ms) = latest.elapsed
        {
            head = head.child(
                label(
                    if ms < 1000 {
                        format!("<{}", duration(1000))
                    } else {
                        duration(ms)
                    },
                    11.,
                    c.sub,
                )
                .flex_none(),
            )
        }
        if let Some(since) = since {
            let span = (chrono::Utc::now().timestamp_millis() - since).max(0);
            head = head.child(
                label(
                    tr("workedFor").replace("{duration}", &duration(span)),
                    11.,
                    c.sub,
                )
                .flex_none(),
            )
        }
        let mut view = col().child(head.child(icon(
            if open {
                "chevron-down"
            } else {
                "chevron-right"
            },
            14.,
            c.sub,
        )));
        if open {
            let end = entries.len() - 1;
            let mut list = col().py(px(2.));
            for (j, entry) in entries.into_iter().enumerate() {
                list = list.child(self.step(ch, entry, row_ix, None, w, cx).relative().when(
                    j < end,
                    |item| {
                        item.child(
                            div()
                                .absolute()
                                .left(px(6.5))
                                .top(px(26.))
                                .bottom(px(-7.))
                                .w(px(1.))
                                .bg(c.seam),
                        )
                    },
                ));
            }
            view = view.child(list)
        }
        view
    }
    pub(crate) fn plan_view(&self, ch: &Chat, m: &Message) -> Div {
        let c = self.colors;
        let n = m.text.lines().count();
        let done = m.text.lines().filter(|s| s.starts_with('✓')).count();
        let running = session::active(self.board.task(&ch.id));
        let mut view = col().gap(px(8.)).child(
            label(format!("{done} / {n}"), 12., c.sub)
                .h(px(18.))
                .line_height(px(18.)),
        );
        for step in m.text.lines() {
            let (status, text) = step.split_once(' ').unwrap_or(("", step));
            let mark = match status {
                "✓" => icon("check", 14., c.done).into_any_element(),
                "◉" if running => icon("loader-circle", 14., c.work).into_any_element(),
                _ => div()
                    .size(px(12.))
                    .rounded_full()
                    .border_1()
                    .border_color(c.seam)
                    .flex_none()
                    .into_any_element(),
            };
            view = view.child(
                row().gap(px(8.)).child(mark).child(
                    label(text.to_owned(), 13., c.text)
                        .line_height(px(19.5))
                        .whitespace_normal(),
                ),
            )
        }
        view
    }
    pub(crate) fn receipt_view(&self, m: &Message, nested: bool) -> Div {
        self.receipt_card(&m.status, m.heading.clone(), &m.text, nested)
    }
    pub(crate) fn receipt_card(
        &self,
        status: &str,
        caption: String,
        body: &str,
        nested: bool,
    ) -> Div {
        let c = self.colors;
        let ok = !matches!(status, "declined" | "cancelled" | "unavailable");
        let color = if ok { c.done } else { c.sub };
        let text = label(body.to_string(), 12., c.sub)
            .line_height(px(18.))
            .whitespace_normal();
        let title = label(caption, 11., color).line_height(px(17.));
        let content = if nested {
            row().gap(px(6.))
        } else {
            col().gap(px(4.))
        };
        row()
            .gap(px(8.))
            .when(nested, |v| v.py(px(6.)))
            .when(!nested, |v| {
                v.px(px(12.))
                    .py(px(10.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(if ok { color.opacity(0.2) } else { c.seam })
                    .bg(if ok { color.opacity(0.06) } else { c.panel })
            })
            .child(icon(if ok { "check" } else { "x" }, 14., color))
            .child(
                content
                    .child(title)
                    .when(!body.is_empty(), |v| v.child(text)),
            )
    }
}

// Release decoded text and byte offsets with the disclosure. Plain/live
// output borrows the original, and only visible lines are shaped.
#[derive(Default)]
struct ConsoleLines {
    decoded: Option<String>,
    starts: Vec<usize>,
    command_lines: usize,
    widest: usize,
}
impl ConsoleLines {
    fn index(m: &Message) -> Self {
        let mut index = Self {
            decoded: m.unfold(),
            ..Default::default()
        };
        let mut widest = 0;
        for (i, part) in [
            m.command.as_str(),
            index.decoded.as_deref().unwrap_or(&m.text),
        ]
        .into_iter()
        .enumerate()
        {
            let mut pos = 0;
            for line in part.split_inclusive('\n') {
                if line.len() > widest {
                    widest = line.len();
                    index.widest = index.starts.len()
                }
                index.starts.push(pos);
                pos += line.len()
            }
            if i == 0 {
                index.command_lines = index.starts.len()
            }
        }
        index
    }
    fn line<'a>(&'a self, m: &'a Message, i: usize) -> &'a str {
        let s = if i < self.command_lines {
            &m.command
        } else {
            self.decoded.as_deref().unwrap_or(&m.text)
        };
        let end = if i + 1 == self.command_lines {
            s.len()
        } else {
            self.starts.get(i + 1).copied().unwrap_or(s.len())
        };
        s[self.starts[i]..end].trim_end_matches(['\r', '\n'])
    }
}
fn console(ch: &Chat, m: &Message, row_ix: usize, c: Colors, w: &mut Window, cx: &mut Cx) -> Div {
    let id = m.event;
    let source = m.source;
    let key = format!("console-{}-{id}-{source}", ch.input.entity_id());
    let index = w
        .use_keyed_state(key, cx, |_, _| std::rc::Rc::new(ConsoleLines::index(m)))
        .read(cx)
        .clone();
    let widest = index.widest;
    let count = index.starts.len();
    let task = ch.id.clone();
    let draw = cx.processor(move |a, range: std::ops::Range<usize>, _, _| {
        let entry = a
            .entry(&task)
            .and_then(|ch| {
                let rows = ch.history_from(row_ix)?;
                if rows.first()?.activity() {
                    rows.iter()
                        .take_while(|m| m.activity())
                        .find(|m| m.event == id)
                } else {
                    rows[0].steps.iter().find(|m| m.event == id)
                }
            })
            .filter(|m| m.source == source);
        range
            .map(|i| {
                let line = entry
                    .map(|msg| index.line(msg, i))
                    .unwrap_or_default()
                    .to_owned();
                div()
                    .h(px(18.))
                    .whitespace_nowrap()
                    .when(cfg!(target_os = "macos"), |v| v.relative().top(px(0.5)))
                    .child(
                        Label::new(line)
                            .id(("log-line", i))
                            .text_color(c.sub)
                            .line_height(px(18.))
                            .selectable(true),
                    )
            })
            .collect::<Vec<_>>()
    });
    let scroll = w
        .use_keyed_state(("log-scroll", id as usize), cx, |_, _| {
            UniformListScrollHandle::default()
        })
        .read(cx)
        .clone();
    let watch = scroll.0.borrow().base_handle.clone();
    let limit = (w.viewport_size().height * 0.28).min(px(180.));
    let height = px(count as f32 * 18. + 8.);
    col()
        .relative()
        .ml(px(24.))
        .when(height > limit, |v| v.pr(px(scrollbar_gutter(cx))))
        .border_l_1()
        .border_color(c.seam)
        .on_scroll(move |e, _, cx| {
            let delta = e.delta.pixel_delta(px(18.));
            let offset = watch.offset();
            let max = watch.max_offset();
            if delta.y > px(0.) && offset.y < px(0.)
                || delta.y < px(0.) && offset.y > -max.y
                || delta.x > px(0.) && offset.x < px(0.)
                || delta.x < px(0.) && offset.x > -max.x
            {
                cx.stop_propagation()
            }
        })
        .font_family(MONO)
        .text_size(px(12.))
        .line_height(px(18.))
        .flex_none()
        .child(
            uniform_list("command-log", count, draw)
                .track_scroll(&scroll)
                .with_width_from_item(Some(widest))
                .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
                .w_full()
                .px(px(10.))
                .py(px(4.))
                .h(height.min(limit)),
        )
        .scrollbar(&scroll, ScrollbarAxis::Both)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn multiple_edits_and_delete_are_grouped_and_headers_not_counted() {
        let mut files = split_patch(
            "diff --git a/甲.rs b/甲.rs\n--- a/甲.rs\n+++ b/甲.rs\n@@ -1,1 +1,2 @@\n A\n+B\ndiff --git a/b.rs b/b.rs\n--- a/b.rs\n+++ /dev/null\n@@ -3 +0,0 @@\n-C\n",
        );
        files.push(FilePatch::new("甲.rs", "-A\n+D\n".into()));
        let rows = group(&files);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].path.as_ref(), "甲.rs");
        assert_eq!(rows[0].patches[0].stats(), (1, 0));
        assert_eq!(rows[0].patches[1].stats(), (1, 1));
        assert_eq!(rows[1].path.as_ref(), "b.rs");
        assert_eq!(rows[1].patches[0].stats(), (0, 1));
    }
    #[test]
    fn folded_command_preserves_utf8_crlf_and_last_line() {
        let mut m = Message::default();
        m.role = Role::Tool;
        m.command = "cargo test".into();
        m.text = "🦀 检查\r\n".repeat(10000) + "最后一行";
        let original = m.text.clone();
        m.packed = transcript::compress_log(&m.text);
        m.text.clear();
        m.text.shrink_to_fit();
        assert!(m.bytes() < original.len() / 10);
        let index = ConsoleLines::index(&m);
        assert_eq!(index.decoded.as_deref(), Some(original.as_str()));
        assert_eq!(index.line(&m, 0), "cargo test");
        assert_eq!(index.line(&m, 10000), "🦀 检查");
        assert_eq!(index.line(&m, 10001), "最后一行");
    }
    #[test]
    fn short_action_keeps_raw_output_out_of_summary() {
        assert_eq!(
            tool_title(
                "/bin/zsh -lc 'cargo test returns && echo ready'",
                &Value::Null
            ),
            format!("{} cargo test returns", tr("toolRun"))
        );
        assert_eq!(
            tool_title(
                "cat src/test.rs",
                &json!({"type":"read","path":"src/test.rs"})
            ),
            format!("{} test.rs", tr("toolRead"))
        );
        assert_eq!(
            tool_title("rg > output", &Value::Null),
            format!("{} rg", tr("toolRun"))
        );
    }
}
