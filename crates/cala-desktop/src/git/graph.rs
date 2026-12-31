//! A graph belongs to its tool tab. Closing the tab drops its pending reads.
use crate::*;
use gpui_component::{
    Sizable,
    button::{Button, ButtonVariants},
    menu::{DropdownMenu, PopupMenuItem},
    scroll::ScrollableElement,
};
use tools::Tab;
mod lanes;

const ROW: f32 = 48.;
const SCOPES: [&str; 3] = ["related", "all", "mainline"];

#[derive(Deserialize)]
struct Commit {
    id: String,
    subject: String,
    author: String,
    time: i64,
    parents: Vec<String>,
    refs: Vec<String>,
    #[serde(skip)]
    lines: lanes::Lines,
}

#[derive(Deserialize)]
struct Page {
    #[serde(default)]
    commits: Vec<Commit>,
    next: Option<usize>,
    #[serde(default)]
    reset: bool,
}

pub(crate) struct Graph {
    parent: WeakEntity<Cala>,
    core: Core,
    task: String,
    pub(crate) focus: FocusHandle,
    query: Entity<InputState>,
    scope: usize,
    commits: Vec<Commit>,
    lanes: lanes::Lanes,
    list: ListState,
    next: Option<usize>,
    loading: Option<Task<()>>,
    error: String,
    selected: usize,
    files: Value,
    totals: (i64, i64),
    files_list: ListState,
    details: Option<Task<()>>,
    copied: Option<Task<()>>,
}

impl Cala {
    pub(crate) fn open_graph(&mut self, w: &mut Window, cx: &mut Cx) {
        if let Some(i) = self
            .desk()
            .tabs
            .iter()
            .position(|t| matches!(t, Tab::Graph(_)))
        {
            self.select_tool(i, w, cx);
            return;
        }
        let (Some(core), Some(chat)) = (self.core.clone(), &self.chat) else {
            return;
        };
        let task = chat.id.clone();
        let parent = cx.weak_entity();
        let graph = cx.new(|cx| Graph::new(parent, core, task, w, cx));
        self.desk_mut().push(Tab::Graph(graph), cx);
        self.focus_tool(w, cx);
        cx.notify()
    }
}

impl Graph {
    fn new(
        parent: WeakEntity<Cala>,
        core: Core,
        task: String,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query = cx.new(|cx| InputState::new(w, cx).placeholder(tr("searchCommits")));
        cx.subscribe_in(&query, w, |graph, _, event, w, cx| match event {
            InputEvent::Change => graph.reload(true, w, cx),
            InputEvent::PressEnter { .. } => graph.focus.focus(w, cx),
            _ => (),
        })
        .detach();
        let list =
            ListState::new(0, ListAlignment::Top, px(160.)).with_uniform_item_height(px(ROW));
        let mut graph = Self {
            parent,
            core,
            task,
            focus: cx.focus_handle().tab_stop(true),
            query,
            scope: 0,
            commits: Vec::new(),
            lanes: Default::default(),
            list,
            next: None,
            loading: None,
            error: String::new(),
            selected: 0,
            files: Value::Null,
            totals: (0, 0),
            files_list: ListState::new(0, ListAlignment::Top, px(90.)),
            details: None,
            copied: None,
        };
        graph.load(false, w, cx);
        graph
    }

    fn reload(&mut self, debounce: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.next = None;
        self.selected = 0;
        self.details = None;
        self.files = Value::Null;
        self.commits.clear();
        self.lanes = Default::default();
        self.list.reset_with_uniform_height(0, px(ROW));
        self.load(debounce, w, cx)
    }

    fn load(&mut self, debounce: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.error.clear();
        let q = self.query.read(cx).value().trim().to_owned();
        let mut url = format!("git-graph?scope={}&q={}", SCOPES[self.scope], enc(&q));
        if let (Some(offset), Some(last)) = (self.next, self.commits.last()) {
            url.push_str(&format!("&offset={offset}&anchor={}", last.id));
        }
        let route = resource("tasks", &self.task, &url);
        let core = self.core.clone();
        self.loading = Some(cx.spawn_in(w, async move |this, cx| {
            if debounce {
                cx.background_executor()
                    .timer(Duration::from_millis(190))
                    .await;
            }
            let result = cx
                .background_spawn(async move {
                    core.get(&route)
                        .and_then(|v| Ok(serde_json::from_value::<Page>(v)?))
                })
                .await;
            let _ = this.update_in(cx, |g, w, cx| {
                g.loading = None;
                match result {
                    Err(e) => g.error = e.to_string(),
                    Ok(page) if page.reset => return g.reload(false, w, cx),
                    Ok(page) => {
                        let start = g.commits.len();
                        for mut commit in page.commits {
                            if q.is_empty() {
                                let parents = if g.scope == 2 {
                                    &commit.parents[..commit.parents.len().min(1)]
                                } else {
                                    &commit.parents
                                };
                                commit.lines = g.lanes.push(&commit.id, parents);
                            }
                            g.commits.push(commit)
                        }
                        g.next = page.next;
                        g.list.splice(start..start, g.commits.len() - start);
                        if start == 0 && !g.commits.is_empty() {
                            g.select(0, w, cx);
                        }
                    }
                }
                cx.notify()
            });
        }));
        cx.notify();
    }

    fn select(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(commit) = self.commits.get(index) else {
            return;
        };
        self.selected = index;
        self.copied = None;
        self.files = Value::Null;
        let core = self.core.clone();
        let route = resource(
            "tasks",
            &self.task,
            &format!("git-graph?commit={}", commit.id),
        );
        self.details = Some(cx.spawn_in(w, async move |this, cx| {
            let result = cx.background_spawn(async move { core.get(&route) }).await;
            let _ = this.update(cx, |g, cx| {
                g.details = None;
                g.files = result.unwrap_or_else(|e| json!({"error":e.to_string()}));
                let entries = g.files["entries"].items();
                g.totals = entries.iter().fold((0, 0), |(a, d), file| {
                    (a + file.n("added"), d + file.n("removed"))
                });
                g.files_list
                    .reset_with_uniform_height(entries.len(), px(28.));
                cx.notify()
            });
        }));
        cx.notify()
    }

    fn copy_sha(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some(commit) = self.commits.get(self.selected) else {
            return;
        };
        copy_string(commit.id.clone(), cx);
        self.copied = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1300))
                .await;
            let _ = this.update(cx, |g, cx| {
                g.copied = None;
                cx.notify()
            });
        }));
    }

    fn clear_search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.query.read(cx).value().is_empty() {
            self.query.update(cx, |s, cx| s.set_value("", w, cx));
            self.reload(false, w, cx);
        }
        self.focus.focus(w, cx);
    }

    fn key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let command = if cfg!(target_os = "macos") {
            key.modifiers.platform
        } else {
            key.modifiers.control
        };
        if command && key.key == "f" {
            self.query.update(cx, |s, cx| s.focus(w, cx));
        } else if self.query.focus_handle(cx).is_focused(w) {
            if key.key != "escape" || self.query.read(cx).is_composing() {
                return;
            }
            self.clear_search(w, cx);
        } else if !self.commits.is_empty() && matches!(key.key.as_str(), "up" | "down") {
            let i = if key.key == "up" {
                self.selected.saturating_sub(1)
            } else {
                (self.selected + 1).min(self.commits.len() - 1)
            };
            if self.selected != i {
                self.list.scroll_to_reveal_item(i);
                self.select(i, w, cx);
            }
        } else {
            return;
        }
        cx.stop_propagation();
    }

    pub(crate) fn inspect(&self, v: &mut Value) {
        v["graph_count"] = json!(self.commits.len());
        v["graph_scope"] = json!(SCOPES[self.scope]);
        v["graph_selected"] = json!(self.selected);
        v["graph_more"] = json!(self.next.is_some());
        v["graph_files"] = json!(self.files["entries"].items().len());
        v["graph_added"] = json!(self.totals.0);
        v["graph_removed"] = json!(self.totals.1);
        v["graph_error"] = json!(!self.error.is_empty() || !self.files.s("error").is_empty());
    }
}

impl Commit {
    fn labels(&self) -> Vec<String> {
        self.refs
            .iter()
            .map(|name| {
                if let Some(tag) = name.strip_prefix("refs/tags/") {
                    format!("tag: {tag}")
                } else {
                    name.trim_start_matches("refs/heads/")
                        .trim_start_matches("refs/remotes/")
                        .to_string()
                }
            })
            .collect()
    }
    fn date(&self) -> String {
        extensions::format_completed(
            self.time.saturating_mul(1000),
            None,
            "hybrid",
            chrono::Local::now(),
        )
        .map(|v| v.0)
        .unwrap_or_default()
    }
}
impl Graph {
    fn toolbar(&self, c: Colors, w: &Window, cx: &Context<Self>) -> Div {
        let owner = cx.weak_entity();
        let selected = self.scope;
        let captions = ["graphRelated", "graphAll", "graphMainline"].map(tr);
        let picker = Button::new("graph-scope")
            .small()
            .ghost()
            .label(captions[selected].clone())
            .accessibility_label(captions[selected].clone())
            .dropdown_caret(true)
            .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                for (i, name) in captions.iter().enumerate() {
                    let owner = owner.clone();
                    menu = menu.item(
                        PopupMenuItem::new(name.clone())
                            .checked(i == selected)
                            .on_click(move |_, w, cx| {
                                let _ = owner.update(cx, |g, cx| {
                                    if g.scope != i {
                                        g.scope = i;
                                        g.reload(false, w, cx)
                                    }
                                });
                            }),
                    );
                }
                menu
            });
        row()
            .h(px(46.))
            .px(px(8.))
            .gap(px(4.))
            .flex_none()
            .border_b_1()
            .border_color(c.line)
            .child(
                files_field(&self.query, 14., "searchCommits", c, w, cx)
                    .flex_1()
                    .pl(px(8.))
                    .pr(px(4.))
                    .gap(px(5.))
                    .h(px(29.))
                    .when(!self.query.read(cx).value().is_empty(), |v| {
                        v.child(
                            tool_sized("clear-graph-query", "x", 12., c, cx, Self::clear_search)
                                .size(px(20.))
                                .tool_label(tr("clearSearch")),
                        )
                    }),
            )
            .child(picker)
            .child(
                tool_sized(
                    "graph-refresh",
                    if self.loading.is_some() {
                        "loader-circle"
                    } else {
                        "refresh-cw"
                    },
                    14.,
                    c,
                    cx,
                    |g, w, cx| g.reload(false, w, cx),
                )
                .tool_label(tr("refreshList"))
                .size(px(25.)),
            )
    }

    fn row(&self, i: usize, c: Colors, width: f32, cx: &Context<Self>) -> Stateful<Div> {
        let item = &self.commits[i];
        let selected = i == self.selected;
        let labels = item.labels();
        let refs = labels.join(" · ");
        let date = item.date();
        let summary = format!(
            "{}\n{} · {}\n{} {}",
            item.subject,
            item.author,
            date,
            &item.id[..8],
            refs
        );
        let info = row()
            .gap(px(6.))
            .w_full()
            .when(!labels.is_empty(), |v| {
                let shown = if labels[0] == "HEAD" || width >= 490. {
                    labels.len().min(2)
                } else {
                    1
                };
                let text = labels[..shown].join(" · ");
                let tone = if labels[0] == "HEAD" {
                    c.info
                } else if labels[0].starts_with("tag: ") {
                    c.attention
                } else {
                    c.done
                };
                v.child(
                    label(text, ty::META_ACTION, tone)
                        .max_w(px((width * 0.42).min(220.)))
                        .px(px(5.))
                        .h(px(16.))
                        .rounded(px(4.))
                        .bg(tone.opacity(0.11)),
                )
                .when(labels.len() > shown, |v| {
                    v.child(
                        label(format!("+{}", labels.len() - shown), ty::META, c.sub).flex_none(),
                    )
                })
            })
            .child(
                label(
                    if !labels.is_empty() && width < 335. {
                        String::new()
                    } else if !labels.is_empty() && width < 410. {
                        date
                    } else {
                        format!("{} · {date}", item.author)
                    },
                    ty::META,
                    c.sub,
                )
                .flex_1(),
            )
            .child(
                label(item.id[..8].to_string(), ty::META, c.sub)
                    .font_family(MONO)
                    .flex_none(),
            );
        action(("graph-row", i), cx, move |g, w, cx| {
            g.focus.focus(w, cx);
            if i != g.selected {
                g.select(i, w, cx)
            }
        })
        .aria_label(item.subject.clone())
        .aria_selected(selected)
        .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(summary.clone()).build(w, cx))
        .w_full()
        .h(px(ROW))
        .pr(px(12.))
        .overflow_hidden()
        .when(selected, |v| v.bg(c.info.opacity(0.105)))
        .when(!selected, |v| v.hover(move |s| s.bg(c.selected)))
        .child(
            item.lines
                .draw(self.lanes.width, (width * 0.27).max(48.), selected, c),
        )
        .child(
            col()
                .flex_1()
                .gap(px(4.))
                .child(label(
                    first(&item.subject, &item.id).to_string(),
                    if selected {
                        ty::CONTROL_TITLE
                    } else {
                        ty::CONTROL_VALUE
                    },
                    c.text,
                ))
                .child(info),
        )
    }

    fn counts((added, removed): (i64, i64), c: Colors) -> Div {
        row()
            .gap(px(6.))
            .flex_none()
            .child(label(format!("+{added}"), ty::META_ACTION, c.done))
            .child(label(format!("−{removed}"), ty::META_ACTION, c.red))
    }

    fn file(&self, i: usize, c: Colors, cx: &Context<Self>) -> Stateful<Div> {
        let file = &self.files["entries"][i];
        let path = file.s("path").to_string();
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", &path));
        let (glyph, tone) = match file.s("status") {
            "A" => ("square-plus", c.done),
            "D" => ("square-minus", c.red),
            _ => ("square-dot", c.info),
        };
        let name = name.to_string();
        let dir = dir.to_string();
        let full = path.clone();
        let sha = self.commits[self.selected].id.clone();
        action(("graph-file", i), cx, move |g, w, cx| {
            let _ = g
                .parent
                .update(cx, |a, cx| a.open_commit_diff(&path, &sha, w, cx));
        })
        .tool_label(full)
        .w_full()
        .h(px(28.))
        .px(px(12.))
        .gap(px(6.))
        .hover(move |s| s.bg(c.selected))
        .child(icon(glyph, 13., tone))
        .child(label(name, ty::CONTROL, c.text).max_w(relative(0.57)))
        .child(label(dir, ty::META, c.sub).flex_1())
        .when(file["added"].is_number(), |v| {
            v.child(Self::counts((file.n("added"), file.n("removed")), c))
        })
        .when(file["added"].is_null(), |v| {
            v.child(label(tr("binary"), ty::META, c.sub))
        })
    }

    fn detail(&self, commit: &Commit, width: f32, c: Colors, cx: &Context<Self>) -> Div {
        let entries = self.files["entries"].items();
        let refs = commit.labels().join(" · ");
        let detail = format!(
            "{} · {}",
            commit.author,
            chrono::DateTime::from_timestamp(commit.time, 0)
                .map(|dt| dt
                    .with_timezone(&chrono::Local)
                    .format("%Y-%m-%d %H:%M")
                    .to_string())
                .unwrap_or_default()
        );
        let copy = action("graph-sha", cx, Self::copy_sha)
            .tool_label(tr("copyCommitSha"))
            .h(px(24.))
            .px(px(4.))
            .gap(px(5.))
            .flex_none()
            .rounded(px(5.))
            .hover(move |s| s.bg(c.selected))
            .child(label(commit.id[..8].to_string(), ty::META, c.sub).font_family(MONO))
            .child(icon(
                if self.copied.is_some() {
                    "check"
                } else {
                    "copy"
                },
                12.,
                c.sub,
            ));
        let info = col()
            .px(px(12.))
            .py(px(8.))
            .gap(px(3.))
            .flex_none()
            .child(
                row()
                    .gap(px(5.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .typography(ty::CONTROL_TITLE)
                            .text_color(c.text)
                            .line_clamp(2)
                            .text_ellipsis()
                            .child(first(&commit.subject, &commit.id).to_owned()),
                    )
                    .child(copy),
            )
            .child(label(detail, ty::META, c.sub))
            .when(!refs.is_empty(), |v| {
                v.child(label(refs, ty::META_ACTION, c.info))
            })
            .child(
                row()
                    .mt(px(5.))
                    .gap(px(7.))
                    .child(
                        label(
                            if self.details.is_some() || !self.files.s("error").is_empty() {
                                tr("changedFiles")
                            } else {
                                format!("{} {}", tr("changedFiles"), entries.len())
                            },
                            ty::META_TITLE,
                            c.sub,
                        )
                        .flex_1(),
                    )
                    .when(commit.parents.len() > 1 && width >= 340., |v| {
                        v.child(icon("git-merge", 13., c.sub)).child(
                            label(commit.parents[0][..8].to_string(), ty::META, c.sub)
                                .font_family(MONO),
                        )
                    })
                    .when(entries.len() > 1 && self.totals != (0, 0), |v| {
                        v.child(Self::counts(self.totals, c))
                    }),
            );
        let panel = col()
            .h(relative(0.36))
            .min_h(px(158.))
            .flex_none()
            .border_t_1()
            .border_color(c.line)
            .overflow_hidden()
            .child(info);
        if entries.is_empty() {
            return panel.child(self.status(
                self.files.s("error"),
                self.details.is_some(),
                "noChanges",
                c,
                cx,
                true,
            ));
        }
        panel.child(
            col()
                .flex_1()
                .relative()
                .overflow_hidden()
                .child(
                    list(
                        self.files_list.clone(),
                        cx.processor(move |g, i: usize, _, cx| g.file(i, c, cx).into_any_element()),
                    )
                    .flex_1()
                    .w_full(),
                )
                .vertical_scrollbar(&self.files_list),
        )
    }

    fn status(
        &self,
        error: &str,
        busy: bool,
        key: &str,
        c: Colors,
        cx: &Context<Self>,
        detail: bool,
    ) -> Div {
        let msg = if !error.is_empty() {
            error.to_owned()
        } else if busy {
            tr("loading")
        } else {
            tr(key)
        };
        row()
            .flex_1()
            .justify_center()
            .px(px(12.))
            .gap(px(6.))
            .when(busy, |v| v.child(icon("loader-circle", 14., c.sub)))
            .child(label(msg, ty::CONTROL, c.sub))
            .when(!error.is_empty(), |v| {
                v.child(
                    tool_sized("retry-graph", "rotate-cw", 14., c, cx, move |g, w, cx| {
                        if detail {
                            g.select(g.selected, w, cx)
                        } else {
                            g.load(false, w, cx)
                        }
                    })
                    .tool_label(tr("retry")),
                )
            })
    }
}

impl Render for Graph {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(parent) = self.parent.upgrade() else {
            return col();
        };
        let app = parent.read(cx);
        let c = app.colors;
        let width = app.file_pane_width(w);
        let mut body = col()
            .flex_1()
            .bg(c.surface)
            .overflow_hidden()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(self.toolbar(c, w, cx));
        let Some(commit) = self.commits.get(self.selected) else {
            let empty = if self.query.read(cx).value().is_empty() {
                "noCommits"
            } else {
                "noResults"
            };
            return body.child(self.status(
                &self.error,
                self.loading.is_some(),
                empty,
                c,
                cx,
                false,
            ));
        };
        body = body.child(
            col()
                .flex_1()
                .relative()
                .overflow_hidden()
                .child(
                    list(
                        self.list.clone(),
                        cx.processor(move |g, i: usize, w, cx| {
                            // Also prefetch after a scrollbar jump or keyboard navigation.
                            if i + 10 >= g.commits.len()
                                && g.next.is_some()
                                && g.loading.is_none()
                                && g.error.is_empty()
                            {
                                g.load(false, w, cx);
                            }
                            g.row(i, c, width, cx).into_any_element()
                        }),
                    )
                    .flex_1()
                    .w_full(),
                )
                .vertical_scrollbar(&self.list),
        );
        if !self.error.is_empty() {
            body = body.child(row().h(px(32.)).flex_none().child(self.status(
                &self.error,
                false,
                "",
                c,
                cx,
                false,
            )))
        }
        body.child(self.detail(commit, width, c, cx))
    }
}
