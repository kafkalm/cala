use super::*;
mod retention;
#[derive(Default)]
pub(super) struct Tree {
    data: Value,
    retention: retention::Retention,
    root: Option<Entity<InputState>>,
    saved: bool,
    query: Option<Entity<InputState>>,
    rows: Vec<usize>,
    max: i64,
    scroll: UniformListScrollHandle,
    expanded: bool,
    usage: Value,
    progress: Option<i64>,
    error: String,
    receipts: HashSet<String>,
    archiving: HashSet<String>,
    archive_errors: HashMap<String, String>,
    advanced: bool,
    reveal: bool,
    scanners: Vec<Scanner>,
    failures: String,
}
struct Scanner {
    name: String,
    input: Entity<InputState>,
    version: u64,
    saved: u16,
    pending: bool,
    error: String,
}
impl Scanner {
    fn value(&self, cx: &App) -> Option<u16> {
        self.input
            .read(cx)
            .value()
            .trim()
            .parse()
            .ok()
            .filter(|n| *n != 0)
    }
}
impl Tree {
    fn filter(&mut self, cx: &App) {
        let q = self
            .query
            .as_ref()
            .map(|i| i.read(cx).value().trim().to_lowercase())
            .unwrap_or_default();
        self.rows.clear();
        self.max = 1;
        for (i, row) in self.usage["topics"].items().iter().enumerate() {
            self.max = self.max.max(row.n("bytes"));
            if q.is_empty()
                || format!("{} {}", row.s("title"), row.s("project"))
                    .to_lowercase()
                    .contains(&q)
            {
                self.rows.push(i)
            }
        }
    }
    // Keep an undo action at the same index after an archived directory is removed.
    fn scanned(&mut self, mut data: Value, cx: &App) {
        if !self.receipts.is_empty()
            && let Some(rows) = data["topics"].as_array_mut()
        {
            for (i, topic) in self.usage["topics"].items().iter().enumerate() {
                let id = topic.s("id");
                if self.receipts.contains(id) {
                    let mut next = if let Some(j) = rows.iter().position(|r| r.s("id") == id) {
                        rows.remove(j)
                    } else {
                        let mut t = topic.clone();
                        t["count"] = json!(0);
                        t["bytes"] = json!(0);
                        t
                    };
                    next["status"] = topic["status"].clone();
                    rows.insert(i.min(rows.len()), next);
                }
            }
        }
        self.usage = data;
        self.filter(cx);
    }
}
fn disk(bytes: i64) -> String {
    let mut n = bytes as f64;
    let mut units = ["B", "KB", "MB", "GB", "TB"].into_iter();
    let mut unit = units.next().unwrap();
    while n >= 1000. {
        let Some(u) = units.next() else { break };
        n /= 1000.;
        unit = u
    }
    format!("{} {unit}", format!("{n:.1}").trim_end_matches(".0"))
}
fn count(n: i64) -> String {
    tr(if n == 1 {
        "worktreeSingle"
    } else {
        "worktreeCount"
    })
    .replace("{count}", &n.to_string())
}
fn cleanup(minutes: i64, locale: &str) -> String {
    if minutes == 0 {
        return tr("cleanupArchiveOnly");
    }
    let (n, i) = if minutes < 60 {
        (minutes as f32, 0)
    } else if minutes < 1440 {
        (minutes as f32 / 60., 1)
    } else {
        (minutes as f32 / 1440., 2)
    };
    tr("cleanupAfter").replace("{time}", &duration_label(n, i, locale))
}
pub(super) fn duration_label(n: f32, i: usize, locale: &str) -> String {
    let units = match locale {
        "zh-CN" => ["分钟", "小时", "天"],
        "zh-TW" => ["分鐘", "小時", "天"],
        "ja" => ["分", "時間", "日"],
        "ko" => ["분", "시간", "일"],
        "es" if n == 1. => ["minuto", "hora", "día"],
        "es" => ["minutos", "horas", "días"],
        "fr" if n == 1. => ["minute", "heure", "jour"],
        "fr" => ["minutes", "heures", "jours"],
        _ if n == 1. => ["minute", "hour", "day"],
        _ => ["minutes", "hours", "days"],
    };
    format!(
        "{} {}",
        format!("{n:.3}")
            .trim_end_matches('0')
            .trim_end_matches('.'),
        units[i]
    )
}
fn line(c: Colors) -> Div {
    row()
        .flex_none()
        .h(px(68.))
        .gap(px(12.))
        .px(px(4.))
        .border_t_1()
        .border_color(c.line)
}
impl Cala {
    pub(super) fn worktree_state(&self, s: &mut Value) {
        let t = &self.preferences.worktree;
        s["trees"] = json!(t.usage.n("count"));
        s["disk"] = json!(t.expanded);
        s["disk_rows"] = json!(t.rows.len());
        s["archived_disk"] = json!(
            t.usage["topics"]
                .items()
                .iter()
                .filter(|r| r.s("status") == "archived")
                .count()
        );
        s["concurrency"] = json!(t.advanced);
        s["concurrency_saved"] = json!(
            t.scanners
                .iter()
                .filter(|r| r.version > 0 && !r.pending && r.error.is_empty())
                .count()
        );
        s["fetch"] = json!(t.data.yes("fetch_before_create"));
        s["cleanup"] = json!(t.data.n("cleanup_minutes"));
        s["tree_saved"] = json!(t.saved);
    }
    pub(super) fn worktree_data(&mut self, w: &mut Window, cx: &mut Cx) {
        let host = self.preferences_host().to_owned();
        self.load_retention(w, cx);
        let cache = self.data(&self.setting_path("git/worktrees/usage")).clone();
        if !cache.is_null() && self.preferences.worktree.usage.is_null() {
            self.preferences.worktree.scanned(cache, cx)
        }
        let path = self.setting_path("git/worktrees");
        self.job(
            w,
            cx,
            move |api| api.get(&path),
            move |a, result, w, cx| {
                if a.page != Page::Settings(3) || host != a.preferences_host() {
                    return;
                }
                let settings = result.unwrap_or_else(|e| json!({"error":e.to_string()}));
                let root = cx.new(|cx| {
                    InputState::new(w, cx)
                        .default_value(settings.s("root").to_owned())
                        .placeholder(settings.s("default_root").to_owned())
                });
                cx.subscribe_in(&root, w, |a, _, ev: &InputEvent, w, cx| {
                    match ev {
                        InputEvent::PressEnter { .. } => a.save_root(w, cx),
                        InputEvent::Change | InputEvent::Blur => {
                            a.preferences.worktree.saved = false
                        }
                        _ => (),
                    }
                    cx.notify()
                })
                .detach();
                let tree = &mut a.preferences.worktree;
                tree.root = Some(root);
                tree.data = settings;
                if tree.query.is_none() {
                    let q = cx.new(|cx| InputState::new(w, cx).placeholder(tr("searchDiskTopics")));
                    cx.subscribe(&q, |a, _, e: &InputEvent, cx| {
                        if matches!(e, InputEvent::Change) {
                            let state = &mut a.preferences.worktree;
                            state.filter(cx);
                            state.scroll.scroll_to_item(0, ScrollStrategy::Top);
                            cx.notify()
                        }
                    })
                    .detach();
                    tree.query = Some(q);
                }
                if !tree.data["cleanup_minutes"].is_null() {
                    a.scan_disk(false, true, w, cx)
                }
                cx.notify()
            },
        );
        let host = self.preferences_host().to_string();
        let path = self.setting_path("radar/scanners");
        self.job(
            w,
            cx,
            move |core| core.get(&path),
            move |a, result, w, cx| {
                if a.page != Page::Settings(3) || host != a.preferences_host() {
                    return;
                }
                let t = &mut a.preferences.worktree;
                t.scanners.clear();
                let data = match result {
                    Ok(v) => v,
                    Err(e) => {
                        t.failures = e.to_string();
                        cx.notify();
                        return;
                    }
                };
                t.failures.clear();
                for (idx, item) in data["scanners"].items().iter().enumerate() {
                    let value = item.n("concurrency") as u16;
                    let input =
                        cx.new(|cx| InputState::new(w, cx).default_value(value.to_string()));
                    cx.subscribe_in(&input, w, move |a, i, ev: &InputEvent, w, cx| {
                        a.scanner_input(idx, i, ev, w, cx)
                    })
                    .detach();
                    t.scanners.push(Scanner {
                        name: item.s("channel").into(),
                        input,
                        version: 0,
                        saved: value,
                        pending: false,
                        error: String::new(),
                    })
                }
                cx.notify()
            },
        );
    }
    fn scanner_input(
        &mut self,
        idx: usize,
        input: &Entity<InputState>,
        ev: &InputEvent,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(row) = self
            .preferences
            .worktree
            .scanners
            .get_mut(idx)
            .filter(|r| r.input == *input)
        else {
            return;
        };
        match ev {
            InputEvent::Change => {
                row.error.clear();
                row.version += 1;
                let version = row.version;
                let key = input.entity_id();
                cx.spawn_in(w, async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(450))
                        .await;
                    let _ = this.update_in(cx, |a, w, cx| {
                        if a.preferences
                            .worktree
                            .scanners
                            .get(idx)
                            .is_some_and(|r| r.version == version && r.input.entity_id() == key)
                        {
                            a.save_scanner(idx, w, cx)
                        }
                    });
                })
                .detach()
            }
            InputEvent::PressEnter { .. } | InputEvent::Blur => self.save_scanner(idx, w, cx),
            _ => (),
        }
        cx.notify()
    }
    fn save_scanner(&mut self, idx: usize, w: &mut Window, cx: &mut Cx) {
        let Some(row) = self.preferences.worktree.scanners.get_mut(idx) else {
            return;
        };
        let Some(value) = row.value(cx) else { return };
        if row.pending || value == row.saved {
            return;
        }
        let key = row.input.entity_id();
        row.pending = true;
        row.error.clear();
        let name = enc(&row.name);
        let path = self.setting_path(&format!("radar/scanners/{name}"));
        self.job(
            w,
            cx,
            move |core| core.request("PATCH", &path, json!({"concurrency":value})),
            move |a, result, w, cx| {
                let Some(row) = a
                    .preferences
                    .worktree
                    .scanners
                    .get_mut(idx)
                    .filter(|r| r.input.entity_id() == key)
                else {
                    return;
                };
                row.pending = false;
                match result {
                    Ok(_) => row.saved = value,
                    Err(e) => row.error = e.to_string(),
                }
                if row.value(cx) != Some(value) {
                    a.save_scanner(idx, w, cx)
                }
                cx.notify()
            },
        );
    }
    fn scan_disk(&mut self, poll: bool, cached: bool, w: &mut Window, cx: &mut Cx) {
        let cache = self.setting_path("git/worktrees/usage");
        let path = format!("{cache}?poll={poll}&cached={cached}");
        let t = &mut self.preferences.worktree;
        let Some(input) = t.root.as_ref() else { return };
        let key = input.entity_id();
        if !poll {
            t.progress = Some(0);
            t.error.clear()
        }
        self.latest_job(
            "tree-disk",
            w,
            cx,
            move |core| core.get(&path),
            move |a, result, w, cx| {
                let tree = &mut a.preferences.worktree;
                if !tree.root.as_ref().is_some_and(|r| r.entity_id() == key) {
                    return;
                }
                tree.progress = None;
                match result {
                    Ok(v) if v.yes("scanning") => {
                        tree.progress = Some(v["entries"].as_i64().unwrap_or_else(|| v.n("count")));
                        a.scan_disk(true, cached, w, cx)
                    }
                    Ok(data) => {
                        a.queries.insert(cache, data.clone());
                        tree.scanned(data, cx)
                    }
                    Err(e) => tree.error = e.to_string(),
                }
                cx.notify()
            },
        )
    }
    pub(crate) fn cancel_tree_edit(&mut self, w: &mut Window, cx: &mut Cx) -> bool {
        if self.page != Page::Settings(3) || self.panel.is_some() {
            return false;
        }
        let t = &self.preferences.worktree;
        let Some(i) = t.root.as_ref() else {
            return false;
        };
        let input = i.read(cx);
        if !input.focus_handle(cx).is_focused(w)
            || input.is_composing()
            || input.value().as_str() == t.data.s("root")
        {
            return false;
        }
        i.update(cx, |s, cx| s.set_value(t.data.s("root").to_owned(), w, cx));
        self.error.clear();
        true
    }
    fn save_root(&mut self, w: &mut Window, cx: &mut Cx) {
        let t = &self.preferences.worktree;
        let Some(root) = &t.root else { return };
        let path = root.read(cx).value().to_string();
        if path == t.data.s("root") {
            return;
        }
        self.save_tree(json!({"root":path}), w, cx)
    }
    fn save_tree(&mut self, data: Value, w: &mut Window, cx: &mut Cx) {
        let root = data.get("root").is_some();
        let id = self
            .preferences
            .worktree
            .root
            .as_ref()
            .map(|e| e.entity_id());
        self.mutate(
            "PATCH",
            self.setting_path("git/worktrees"),
            data,
            w,
            cx,
            move |a, value, w, cx| {
                let t = &mut a.preferences.worktree;
                if t.root.as_ref().map(|e| e.entity_id()) != id {
                    return;
                }
                t.data = value;
                if root && let Some(input) = &t.root {
                    input.update(cx, |s, cx| s.set_value(t.data.s("root").to_owned(), w, cx));
                    t.saved = true;
                }
                a.scan_disk(false, true, w, cx)
            },
        );
    }
    pub(super) fn cleanup_menu(&self, cx: &Cx) -> Div {
        let c = self.colors;
        let mut list = col().gap(px(2.)).flex_none();
        let n = self.preferences.worktree.data.n("cleanup_minutes");
        let options = [30, 120, 1440, 10080, 0];
        for m in (!options.contains(&n))
            .then_some(n)
            .into_iter()
            .chain(options)
        {
            list = list.child(menu_item(
                format!("tree:{m}"),
                if n == m { "check" } else { "" },
                cleanup(m, &self.prefs.locale),
                c,
                cx,
                move |a, w, cx| {
                    a.dismiss(w, cx);
                    if n != m {
                        a.save_tree(json!({"cleanup_minutes":m}), w, cx)
                    }
                },
            ))
        }
        list
    }
    fn disk_archive(&mut self, id: String, archive: bool, w: &mut Window, cx: &mut Cx) {
        let path = self.setting_path(&format!("topics/{}/archive", enc(&id)));
        let t = &mut self.preferences.worktree;
        if !t.archiving.insert(id.clone()) {
            return;
        }
        t.archive_errors.remove(&id);
        let root = t.root.clone();
        cx.notify();
        self.job(
            w,
            cx,
            move |api| api.request(if archive { "POST" } else { "DELETE" }, &path, Value::Null),
            move |a, result, w, cx| {
                if result.is_ok() {
                    a.poll_board(true, w, cx)
                }
                let t = &mut a.preferences.worktree;
                if t.root != root {
                    return;
                }
                t.archiving.remove(&id);
                cx.notify();
                let v = match result {
                    Ok(v) => v,
                    Err(e) => {
                        t.archive_errors.insert(id, e.to_string());
                        return;
                    }
                };
                if let Some(item) = t.usage["topics"]
                    .as_array_mut()
                    .and_then(|rows| rows.iter_mut().find(|r| r.s("id") == id))
                {
                    item["status"] = v["status"].clone();
                    t.receipts.insert(id);
                    a.scan_disk(false, true, w, cx);
                }
            },
        );
    }
}

impl Cala {
    pub(super) fn worktree_settings(&self, cx: &Cx) -> Div {
        let c = self.colors;
        let t = &self.preferences.worktree;
        let section =
            col()
                .flex_none()
                .gap(px(16.))
                .child(label(tr("worktreeLabel"), ty::SECTION, c.text));
        if !t.data.s("error").is_empty() {
            let message = t.data.s("error");
            let unsupported = message.contains("Unsupported peer route");
            return col()
                .flex_none()
                .gap(px(24.))
                .child(
                    section.child(
                        row()
                            .gap(px(10.))
                            .child(label(
                                if unsupported {
                                    tr("systemActionUnavailable")
                                } else {
                                    message.to_owned()
                                },
                                ty::BODY,
                                if unsupported { c.sub } else { c.red },
                            ))
                            .when(!unsupported, |v| {
                                v.child(button(
                                    "retry-tree",
                                    tr("retry"),
                                    false,
                                    c,
                                    cx,
                                    Self::worktree_data,
                                ))
                            }),
                    ),
                )
                .child(self.retention_view(cx))
                .child(self.scanner_view(cx));
        }
        let Some(root) = &t.root else {
            return section.child(label(tr("loading"), ty::BODY, c.sub));
        };
        let on = t.data.yes("fetch_before_create");
        let dirty = root.read(cx).value().as_str() != t.data.s("root");
        let directory = row()
            .w(relative(0.62))
            .min_w(px(145.))
            .h(px(46.))
            .border_1()
            .border_color(c.seam)
            .rounded(px(12.))
            .pl(px(12.))
            .pr(px(5.))
            .child(icon("folder-open", 16., c.sub))
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(root)
                        .appearance(false)
                        .bordered(false)
                        .readonly(self.busy)
                        .text_size(ty::ITEM.size()),
                ),
            )
            .when(self.preferences_host().is_empty(), |v| {
                v.child(
                    action("change-dir", cx, |a, w, cx| {
                        let saved = &a.preferences.worktree.data;
                        let initial = first(saved.s("root"), saved.s("default_root"));
                        a.choose_paths(
                            PathChoice::Worktree(initial.into()),
                            w,
                            cx,
                            |a, paths, w, cx| {
                                if let (Some(p), Some(root)) =
                                    (paths.first(), a.preferences.worktree.root.as_ref())
                                {
                                    root.update(cx, |s, cx| {
                                        s.set_value(p.to_string_lossy().to_string(), w, cx);
                                        s.focus(w, cx)
                                    })
                                }
                            },
                        )
                    })
                    .aria_label(tr("changeFolder"))
                    .px(px(12.))
                    .h(px(32.))
                    .rounded(px(7.))
                    .hover(move |s| s.bg(c.weak))
                    .child(label(tr("changeFolder"), ty::CONTROL, c.text)),
                )
            });
        let mut config = box_view(c)
            .px(px(16.))
            .child(
                line(c)
                    .border_t_0()
                    .h(px(70.))
                    .child(label(tr("worktreeRoot"), ty::BODY, c.text).flex_1())
                    .child(directory)
                    .when(dirty, |v| {
                        v.child(button("save-dir", tr("save"), true, c, cx, Self::save_root))
                    })
                    .when(!dirty && t.saved, |v| v.child(icon("check", 17., c.done))),
            )
            .child(
                line(c)
                    .child(label(tr("fetchBeforeCreatingWorktrees"), ty::BODY, c.text).flex_1())
                    .child(
                        action("tree-fetch", cx, move |a, w, cx| {
                            a.save_tree(json!({"fetch_before_create":!on}), w, cx)
                        })
                        .switch_label(tr("fetchBeforeCreatingWorktrees"), on)
                        .child(toggle(on, c)),
                    ),
            );
        if let Some(minutes) = t.data["cleanup_minutes"].as_i64() {
            config = config
                .child(
                    line(c)
                        .child(
                            col()
                                .flex_1()
                                .gap(px(4.))
                                .child(label(tr("worktreeCleanup"), ty::BODY, c.text))
                                .child(label(tr("cleanupSnapshot"), ty::CONTROL, c.sub)),
                        )
                        .child(
                            action("tree-cleanup", cx, |a, w, cx| {
                                a.show(Panel::Preference("cleanup".into()), w, cx)
                            })
                            .aria_label(tr("worktreeCleanup"))
                            .w(px(135.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(c.seam)
                            .px(px(10.))
                            .h(px(36.))
                            .hover(move |s| s.bg(c.weak))
                            .child(
                                label(cleanup(minutes, &self.prefs.locale), ty::BODY, c.text)
                                    .flex_1(),
                            )
                            .child(icon("chevron-down", 15., c.sub)),
                        ),
                )
                .child(self.disk_details(cx));
        }
        col()
            .gap(px(24.))
            .flex_none()
            .child(section.child(config))
            .child(self.retention_view(cx))
            .child(self.scanner_view(cx))
    }
    fn disk_details(&self, cx: &Cx) -> Div {
        let t = &self.preferences.worktree;
        let c = self.colors;
        let text = match t.progress {
            Some(n) if n > 0 => tr("scanningWorktrees").replace("{count}", &n.to_string()),
            _ if !t.usage.is_null() => count(t.usage.n("count")),
            Some(_) => tr("loading"),
            None => tr("usageUnavailable"),
        };
        let mut result = col().flex_none().child(
            line(c)
                .h(px(69.))
                .border_color(c.seam)
                .pr(px(0.))
                .gap(px(6.))
                .child(
                    action("disk-summary", cx, |a, _, _| {
                        let t = &mut a.preferences.worktree;
                        t.expanded = !t.expanded;
                    })
                    .aria_label(tr("worktreeDisk"))
                    .aria_expanded(t.expanded)
                    .gap(px(10.))
                    .flex_1()
                    .h_full()
                    .child(label(tr("worktreeDisk"), ty::BODY, c.text))
                    .child(icon(
                        if t.expanded {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        },
                        15.,
                        c.sub,
                    ))
                    .child(spacer())
                    .child(label(text, ty::CONTROL, c.sub))
                    .when(!t.usage.is_null(), |v| {
                        v.child(label(disk(t.usage.n("bytes")), ty::ITEM_ACTION, c.text).ml(px(4.)))
                    }),
                )
                .child(
                    tool(
                        "refresh-disk",
                        if t.progress.is_some() {
                            "loader"
                        } else {
                            "refresh-cw"
                        },
                        c,
                        cx,
                        |a, w, cx| {
                            if a.preferences.worktree.progress.is_none() {
                                a.preferences.worktree.receipts.clear();
                                a.scan_disk(false, false, w, cx)
                            }
                        },
                    )
                    .tool_label(tr("refresh")),
                ),
        );
        if !t.error.is_empty() {
            result = result.child(label(t.error.clone(), ty::BODY, c.red).p(px(8.)))
        }
        if !t.expanded || t.usage.is_null() {
            return result;
        }
        if t.usage["topics"].items().is_empty() {
            return result.child(label(tr("noWorktrees"), ty::BODY, c.sub).p(px(12.)));
        }
        result = result.child(
            line(c)
                .h(px(59.))
                .border_color(c.seam)
                .child(label(tr("worktreeBreakdown"), ty::ACTION, c.text).flex_1())
                .when_some(t.query.as_ref(), |v, q| {
                    v.child(
                        row()
                            .pl(px(10.))
                            .w(relative(0.49))
                            .max_w(px(270.))
                            .min_w(px(110.))
                            .h(px(34.))
                            .border_1()
                            .border_color(c.seam)
                            .rounded(px(8.))
                            .child(icon("search", 15., c.sub))
                            .child(
                                div().flex_1().child(
                                    Input::new(q)
                                        .px(px(8.))
                                        .appearance(false)
                                        .bordered(false)
                                        .text_size(ty::BODY.size()),
                                ),
                            ),
                    )
                }),
        );
        if t.rows.is_empty() {
            return result.child(label(tr("noResults"), ty::BODY, c.sub).p(px(15.)));
        }
        result.pb(px(10.)).child(
            uniform_list(
                "usage-rows",
                t.rows.len(),
                cx.processor(|a, range: std::ops::Range<usize>, _, cx| {
                    range.map(|i| a.disk_row(i, cx)).collect::<Vec<_>>()
                }),
            )
            .track_scroll(&t.scroll)
            .h(px((t.rows.len().min(5) * 62) as f32))
            .w_full()
            .flex_none(),
        )
    }
    fn disk_row(&self, i: usize, cx: &Cx) -> Div {
        let t = &self.preferences.worktree;
        let c = self.colors;
        let v = &t.usage["topics"][t.rows[i]];
        let id = v.s("id").to_owned();
        let failure = t.archive_errors.get(&id);
        let mut project = v.s("project").to_string();
        if v.n("count") > 1 {
            project += &format!(" · {}", count(v.n("count")))
        }
        let undo = v.s("status") == "archived";
        let bytes = v.n("bytes");
        let trailing = row().w(px(90.)).justify_end().flex_none();
        let trailing = match v.s("status") {
            _ if t.archiving.contains(&id) => {
                trailing.child(label(tr("loading"), ty::CONTROL, c.sub))
            }
            "working" | "needs_you" => trailing.child(label(
                tr(if v.s("status") == "working" {
                    "sessionsWorking"
                } else {
                    "sessionsAttention"
                }),
                ty::CONTROL,
                c.sub,
            )),
            _ => trailing.child(
                action(format!("archive:{id}"), cx, move |a, w, cx| {
                    a.disk_archive(id.clone(), !undo, w, cx)
                })
                .aria_label(format!(
                    "{} · {}",
                    tr(if undo { "undoArchive" } else { "archive" }),
                    v.s("title")
                ))
                .h(px(32.))
                .px(px(10.))
                .gap(px(6.))
                .rounded(px(8.))
                .hover(move |v| v.bg(c.weak))
                .when(!undo, |v| {
                    v.border_1()
                        .border_color(c.seam)
                        .child(icon("archive", 14., c.text))
                })
                .child(label(
                    tr(if undo { "undoArchive" } else { "archive" }),
                    ty::CONTROL_ACTION,
                    if undo { c.info } else { c.text },
                )),
            ),
        };
        line(c)
            .w_full()
            .h(px(62.))
            .border_color(c.seam)
            .child(
                col()
                    .w(relative(0.32))
                    .gap(px(4.))
                    .child(label(v.s("title").to_owned(), ty::BODY, c.text))
                    .child(label(project, ty::CONTROL, c.sub))
                    .when_some(failure, |v, e| v.child(label(e.clone(), ty::META, c.red))),
            )
            .child(
                div()
                    .flex_1()
                    .h(px(8.))
                    .rounded_full()
                    .bg(c.accent.opacity(0.12))
                    .child(
                        div()
                            .h_full()
                            .w(relative(bytes as f32 / t.max as f32))
                            .rounded_full()
                            .bg(c.accent),
                    ),
            )
            .child(label(disk(bytes), ty::BODY, c.text).w(px(84.)).text_right())
            .child(trailing)
    }
    fn scanner_view(&self, cx: &Cx) -> Div {
        let c = self.colors;
        let t = &self.preferences.worktree;
        let mut body = box_view(c).px(px(16.)).child(
            action("advanced", cx, |a, _, _| {
                let t = &mut a.preferences.worktree;
                t.advanced = !t.advanced;
                t.reveal = t.advanced
            })
            .aria_label(tr("advanced"))
            .aria_expanded(t.advanced)
            .h(px(52.))
            .gap(px(10.))
            .px(px(4.))
            .flex_none()
            .child(icon("sliders-horizontal", 17., c.sub))
            .child(label(tr("advanced"), ty::ITEM_ACTION, c.text))
            .child(spacer())
            .child(icon(
                if t.advanced {
                    "chevron-down"
                } else {
                    "chevron-right"
                },
                15.,
                c.sub,
            )),
        );
        if !t.advanced {
            return body;
        }
        body = body
            .pb(px(6.))
            .child(separator(c).bg(c.seam))
            .children(self.keep_awake_row(cx))
            .child(
                label(tr("radarScannerConcurrency"), ty::BUTTON, c.sub)
                    .pt(px(16.))
                    .pb(px(4.))
                    .px(px(4.)),
            );
        for (idx, s) in t.scanners.iter().enumerate() {
            let value = s.value(cx);
            let title = match s.name.as_str() {
                "feishu" => tr("feishuAndLark"),
                "gmail" => "Gmail".into(),
                "imap" => "IMAP".into(),
                "x" => "X".into(),
                "reddit" => "Reddit".into(),
                "github" => "GitHub".into(),
                _ => s.name.clone(),
            };
            let mut control = line(c)
                .when(idx == 0, |v| v.border_t_0())
                .child(label(title.clone(), ty::BODY, c.text).flex_1());
            if !s.error.is_empty() {
                control = control
                    .child(label(s.error.clone(), ty::CONTROL, c.red))
                    .child(button(
                        ("scanner-retry", idx),
                        tr("retry"),
                        false,
                        c,
                        cx,
                        move |a, w, cx| a.save_scanner(idx, w, cx),
                    ))
            } else if s.pending {
                control = control.child(icon("loader", 15., c.sub))
            } else if value == Some(s.saved) && s.version != 0 {
                control = control.child(icon("check", 15., c.done))
            }
            control = control.child(
                Input::new(&s.input)
                    .aria_label(title.clone())
                    .w(px(80.))
                    .h(px(32.))
                    .flex_none()
                    .rounded(px(8.))
                    .bg(c.bg)
                    .px(px(8.))
                    .text_size(ty::BODY.size())
                    .when(value.is_none(), |e| e.border_color(c.red)),
            );
            if idx == 0 && t.reveal {
                let handle = self.preferences.devices.scroll.clone();
                let entity = cx.weak_entity();
                control = control.relative().child(
                    canvas(
                        move |bounds, w, cx| {
                            let shift =
                                (bounds.bottom() - handle.bounds().bottom() + px(10.)).max(px(0.));
                            w.defer(cx, move |_, cx| {
                                let _ = entity.update(cx, |a, cx| {
                                    if !a.preferences.worktree.reveal {
                                        return;
                                    }
                                    a.preferences.worktree.reveal = false;
                                    if shift > px(0.) {
                                        handle.set_offset(handle.offset() - point(px(0.), shift));
                                        cx.notify()
                                    }
                                });
                            });
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                );
            }
            body = body.child(control)
        }
        body.when(!t.failures.is_empty(), |v| {
            v.child(label(t.failures.clone(), ty::BODY, c.red))
        })
    }
}
#[cfg(test)]
mod tests {
    use super::disk;
    #[test]
    fn decimal_units_match_statistics() {
        assert_eq!(disk(0), "0 B");
        assert_eq!(disk(49152), "49.2 KB");
        assert_eq!(disk(15000000), "15 MB")
    }
}
