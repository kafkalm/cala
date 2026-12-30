//! Device monitor. The Core owns process controls, only an explicit second
//! confirmation passes its force ticket. RSS follows the desktop UI's units.
use super::*;
use gpui_component::scroll::ScrollableElement;
use std::time::Instant;
const TYPES: [&str; 4] = ["cala", "agent", "terminal", "browser"];
fn name(kind: &str) -> String {
    match kind {
        "cala" => "Cala".to_owned(),
        "agent" => tr("agentLabel"),
        "terminal" => tr("terminal"),
        "browser" => tr("toolsBrowser"),
        _ => tr("resourceOther"),
    }
}
fn shade(kind: &str, c: Colors) -> Hsla {
    match kind {
        "cala" => rgb(0x5098f1).into(),
        "agent" => rgb(0x21b99d).into(),
        "terminal" => rgb(0xa08aea).into(),
        "browser" => rgb(0xe4a04d).into(),
        _ => c.sub,
    }
}
fn memory(kib: i64) -> String {
    if kib >= 1048576 {
        format!("{} GB", ((kib as f64 / 1048576.) * 10.).round() / 10.)
    } else {
        format!("{} MB", (kib + 512) / 1024)
    }
}
#[derive(Default, Copy, Clone)]
struct Sample {
    cpu: f64,
    kib: i64,
}
impl Sample {
    fn add(&mut self, v: Self) {
        self.cpu += v.cpu;
        self.kib += v.kib
    }
    fn val(self, ram: bool) -> f64 {
        if ram { self.kib as f64 } else { self.cpu }
    }
    fn of(r: &Value) -> Self {
        Self {
            cpu: r["cpu"].as_f64().unwrap_or(0.),
            kib: r.n("rss_kib"),
        }
    }
    fn columns(self, c: Colors, small: bool) -> Div {
        let style = if small { ty::CAPTION } else { ty::FIELD };
        let text = if small { c.sub } else { c.text };
        row()
            .flex_none()
            .child(
                label(format!("{:.1}%", self.cpu), style, text)
                    .w(px(66.))
                    .text_right(),
            )
            .child(label(memory(self.kib), style, text).w(px(88.)).text_right())
    }
}
struct ClientProcess {
    pid: i64,
    started: u64,
    name: &'static str,
    group: &'static str,
    cpu: f64,
    ram: i64,
}

#[cfg(target_os = "linux")]
fn webkit_process(stat: &str, ticks: f64, page_kib: i64) -> Option<ClientProcess> {
    // Linux comm is limited to 15 bytes on older kernels. Only the desktop
    // client's WebKitGTK helpers belong here. Core reports its own subtree.
    let (pid, rest) = stat.split_once(" (")?;
    let (command, fields) = rest.rsplit_once(") ")?;
    let (name, group) = match command {
        "WebKitWebProces" | "WebKitWebProcess" => ("WebView", "browser"),
        "WebKitNetworkPr" | "WebKitNetworkProcess" => ("WebKit Network", "cala"),
        "WebKitGPUProces" | "WebKitGPUProcess" => ("WebKit GPU", "cala"),
        _ => return None,
    };
    // /proc/PID/stat fields 14, 15, 22 and 24, after removing PID and comm.
    let parts: Vec<_> = fields.split_ascii_whitespace().collect();
    let field = |i: usize| parts.get(i)?.parse::<u64>().ok();
    Some(ClientProcess {
        pid: pid.parse().ok()?,
        started: field(19)?,
        name,
        group,
        cpu: (field(11)? + field(12)?) as f64 / ticks,
        ram: field(21)? as i64 * page_kib,
    })
}
struct Local {
    processes: Vec<ClientProcess>,
    total: i64,
    at: Instant,
}
impl Local {
    fn new(cpu: f64, ram: i64, total: i64) -> Self {
        Self {
            processes: vec![ClientProcess {
                pid: std::process::id().into(),
                started: 0,
                name: "Cala",
                group: "cala",
                cpu,
                ram,
            }],
            total,
            at: Instant::now(),
        }
    }
    #[cfg(target_os = "macos")]
    fn read() -> Self {
        unsafe extern "C" {
            fn cala_memory(cpu: *mut f64, rss: *mut i64, total: *mut i64);
        }
        let (mut cpu, mut ram, mut total) = (0., 0i64, 0i64);
        unsafe { cala_memory(&mut cpu, &mut ram, &mut total) };
        Self::new(cpu, ram, total)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    fn read() -> Self {
        Self::new(0., 0, 0)
    }
    #[cfg(target_os = "linux")]
    fn read() -> Self {
        let field = |file: &str, key: &str| {
            std::fs::read_to_string(file)
                .ok()
                .and_then(|s| {
                    s.lines()
                        .find_map(|s| s.strip_prefix(key)?.split_whitespace().next()?.parse().ok())
                })
                .unwrap_or_default()
        };
        let ram = field("/proc/self/status", "VmRSS:");
        let total = field("/proc/meminfo", "MemTotal:");
        let mut ts = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // Include every GPUI and worker thread in the process.
        unsafe {
            libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &mut ts);
        }
        let cpu = ts.tv_sec as f64 + ts.tv_nsec as f64 / 1e9;
        let mut local = Self::new(cpu, ram, total);
        // GTK launches these on the main thread. Read that thread's direct
        // children rather than scanning every process on each monitor tick.
        let children = format!("/proc/self/task/{}/children", std::process::id());
        if let Ok(ids) = std::fs::read_to_string(children) {
            let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as f64;
            let page_kib = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as i64 / 1024;
            local
                .processes
                .extend(ids.split_ascii_whitespace().filter_map(|pid| {
                    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
                    webkit_process(&stat, ticks, page_kib)
                }));
        }
        local
    }
}
#[derive(Default)]
struct Group {
    id: String,
    marker: String,
    label: String,
    space: String,
    usage: Sample,
    indices: Vec<usize>,
    pids: Vec<i64>,
}
struct Choice {
    row: Value,
    force: Option<String>,
}
struct Menu {
    anchor: Bounds<Pixels>,
    process: Option<Value>,
    previous: Option<WeakFocusHandle>,
    items: Vec<FocusHandle>,
}
#[derive(Default)]
pub(crate) struct Monitor {
    data: Value,
    local: Option<Local>,
    history: Vec<(Instant, Sample)>,
    grouped: bool,
    expanded: HashSet<String>,
    sections: Vec<Group>,
    share: [i64; 4],
    ram: bool,
    ascending: bool,
    pinned: bool,
    reading: bool,
    dirty: bool,
    error: String,
    stop_error: String,
    selection: Option<Choice>,
    stopping: bool,
    menu: Option<Menu>,
    scroll: ScrollHandle,
    pub jump: Option<(String, String)>,
}
impl Monitor {
    pub fn close(&mut self) {
        self.expanded.clear();
        self.pinned = false;
        self.selection = None;
        self.stop_error.clear();
        self.scroll = ScrollHandle::new();
        self.menu = None;
    }
    fn open_menu(
        &mut self,
        anchor: Bounds<Pixels>,
        process: Option<Value>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let count = if process.is_some() { 1 } else { 2 };
        let previous = w.focused(cx).map(|f| f.downgrade());
        let items: Vec<_> = (0..count)
            .map(|_| cx.focus_handle().tab_stop(true))
            .collect();
        items[0].focus(w, cx);
        self.menu = Some(Menu {
            anchor,
            process,
            previous,
            items,
        });
        cx.notify()
    }
    pub fn back(&mut self, w: &mut Window, cx: &mut Cx) -> bool {
        let Some(menu) = self.menu.take() else {
            return false;
        };
        if let Some(previous) = menu.previous.and_then(|f| f.upgrade()) {
            previous.focus(w, cx)
        }
        true
    }
    pub fn menu_key(&self, key: &Keystroke, w: &mut Window, cx: &mut Cx) -> bool {
        let Some(menu) = &self.menu else { return false };
        let items = &menu.items;
        let next = match key.key.as_str() {
            "home" => 0,
            "end" => items.len() - 1,
            // The grouping menu has two items. A process only has Stop.
            "up" | "down" | "tab" => usize::from(items.len() == 2 && items[0].is_focused(w)),
            _ => return false,
        };
        items[next].focus(w, cx);
        true
    }
    fn current(&self) -> Sample {
        self.history.last().map_or(Sample::default(), |(_, p)| *p)
    }
    pub fn hot(&self) -> bool {
        let total = self.data.n("total_kib");
        self.error.is_empty()
            && (self.current().cpu >= 80. || total > 0 && self.current().kib * 5 >= total * 4)
    }
    fn sample(&mut self, mut response: Value, local: Local) {
        let n = std::thread::available_parallelism().map_or(1., |n| n.get() as f64);
        response["total_kib"] = json!(local.total);
        if let Some(rows) = response["processes"].as_array_mut() {
            rows.retain(|row| !local.processes.iter().any(|p| p.pid == row.n("pid")));
            for row in rows.iter_mut() {
                row["cpu"] = json!(Sample::of(row).cpu / n)
            }
            for p in local.processes.iter().filter(|p| p.ram > 0) {
                // Do not ascribe CPU time from an earlier owner of this PID.
                let rate = self
                    .local
                    .as_ref()
                    .and_then(|last| {
                        let old = last
                            .processes
                            .iter()
                            .find(|q| q.pid == p.pid && q.started == p.started)?;
                        let dt = local.at.duration_since(last.at).as_secs_f64();
                        Some((p.cpu - old.cpu).max(0.) * 100. / dt.max(0.001) / n)
                    })
                    .unwrap_or_default();
                rows.push(
                    json!({"pid":p.pid,"group":p.group,"name":p.name,"cpu":rate,"rss_kib":p.ram}),
                );
            }
        }
        let mut total = Sample::default();
        self.share = [0; 4];
        for row in response["processes"].items() {
            let item = Sample::of(row);
            total.add(item);
            if let Some(i) = TYPES.iter().position(|k| *k == row.s("group")) {
                self.share[i] += item.kib
            }
        }
        self.history
            .retain(|(at, _)| local.at.duration_since(*at) < Duration::from_secs(60));
        self.history.push((local.at, total));
        self.data = response;
        self.local = Some(local);
        self.rebuild()
    }
    fn rebuild(&mut self) {
        let rows = self.data["processes"].items();
        let mut groups = Vec::new();
        let mut group_ids = HashMap::new();
        let mut prior = HashMap::new();
        let mut pids = HashMap::new();
        if self.pinned {
            for (i, g) in self.sections.iter().enumerate() {
                prior.insert(g.id.clone(), i);
                for (j, pid) in g.pids.iter().enumerate() {
                    pids.insert(*pid, j);
                }
            }
        }
        if self.grouped {
            for (i, key) in TYPES.iter().enumerate() {
                group_ids.insert(*key, i);
                groups.push(Group {
                    id: key.to_string(),
                    label: name(key),
                    marker: key.to_string(),
                    ..Default::default()
                })
            }
        }
        for (i, p) in rows.iter().enumerate() {
            let kind = p.s("group");
            let session = &self.data["sessions"][p.s("owner")];
            let key = if self.grouped {
                kind
            } else if !session.is_null() {
                p.s("owner")
            } else if kind == "cala" {
                "cala"
            } else {
                "other"
            };
            let idx = *group_ids.entry(key).or_insert_with(|| {
                let owner = &self.data["sessions"][key];
                groups.push(Group {
                    id: key.into(),
                    marker: if owner.is_null() { key } else { "terminal" }.into(),
                    label: first(owner.s("title"), first(owner.s("topic"), &name(key))).to_owned(),
                    space: owner.s("space").into(),
                    ..Default::default()
                });
                groups.len() - 1
            });
            let g = &mut groups[idx];
            if !self.grouped && kind == "agent" && !session.is_null() {
                g.marker = "agent".into()
            }
            g.usage.add(Sample::of(p));
            g.indices.push(i)
        }
        let order = |m: Sample, n: Sample| {
            let ord = m.val(self.ram).total_cmp(&n.val(self.ram));
            if self.ascending { ord } else { ord.reverse() }
        };
        let pos = |p: Option<&usize>| p.copied().unwrap_or(usize::MAX);
        groups.sort_by(|a, b| {
            pos(prior.get(&a.id))
                .cmp(&pos(prior.get(&b.id)))
                .then_with(|| order(a.usage, b.usage))
        });
        for g in &mut groups {
            g.indices.sort_by(|a, b| {
                pos(pids.get(&rows[*a].n("pid")))
                    .cmp(&pos(pids.get(&rows[*b].n("pid"))))
                    .then_with(|| order(Sample::of(&rows[*a]), Sample::of(&rows[*b])))
            });
            g.pids = g.indices.iter().map(|i| rows[*i].n("pid")).collect()
        }
        self.sections = groups;
    }
}

impl Cala {
    pub(super) fn monitor_state(&self, v: &mut Value) {
        let m = &self.monitor;
        v["resources"] = json!(self.panel == Some(Panel::Resources));
        if self.panel != Some(Panel::Resources) {
            return;
        }
        v["resource_types"] = json!(m.grouped);
        v["resource_menu"] = json!(m.menu.is_some());
        v["resource_sections"] = json!(m.sections.len());
        v["resource_stoppable"] = json!(
            m.data["processes"]
                .items()
                .iter()
                .any(|p| p.s("group") == "terminal" && !p.s("stop").is_empty())
        );
        v["resource_groups"] = json!(m.expanded.len());
        v["resource_cala"] = json!(m.expanded.contains("cala"));
        v["resource_points"] = json!(m.history.len());
        v["resource_ready"] = json!(m.current().kib > 0 && m.data.n("total_kib") > 0);
        v["resource_ram"] = json!(m.ram);
        v["resource_asc"] = json!(m.ascending);
        v["resource_pinned"] = json!(m.pinned);
        v["resource_confirm"] = json!(m.selection.is_some());
        v["resource_force"] = json!(m.selection.as_ref().is_some_and(|s| s.force.is_some()));
        v["resource_target"] = json!(m.selection.as_ref().map(|s| s.row.s("name")));
        v["resource_error"] = json!(!m.error.is_empty() || !m.stop_error.is_empty())
    }
    pub(super) fn sample_usage(&mut self, w: &mut Window, cx: &mut Cx) {
        // A pending ports refresh can run after the display went to sleep.
        #[cfg(target_os = "macos")]
        if application::display::paused(cx) {
            return;
        }
        // Explicit opens and refreshes can precede the window's visibility
        // notification. The timer in shell::poll only samples visible windows.
        let m = &mut self.monitor;
        if m.reading {
            m.dirty = true;
            return;
        }
        m.reading = true;
        let ports = self.panel == Some(Panel::Resources) && !m.expanded.is_empty();
        self.job(
            w,
            cx,
            move |core| {
                let data = core.get(if ports {
                    "device/processes?ports=true"
                } else {
                    "device/processes"
                })?;
                Ok((data, Local::read()))
            },
            |a, result, w, cx| {
                let m = &mut a.monitor;
                m.reading = false;
                let hot = m.hot();
                match result {
                    Ok((response, local)) => {
                        m.error.clear();
                        m.sample(response, local)
                    }
                    Err(e) => m.error = e.to_string(),
                }
                if a.panel == Some(Panel::Resources) || hot != m.hot() {
                    cx.notify()
                }
                if std::mem::take(&mut m.dirty) && w.is_visible() {
                    a.sample_usage(w, cx)
                }
            },
        );
        cx.notify()
    }
    fn stop_resource(&mut self, w: &mut Window, cx: &mut Cx) {
        let m = &mut self.monitor;
        if m.stopping {
            return;
        }
        let Some(choice) = &m.selection else { return };
        let p = &choice.row;
        let body = json!({"owner":p["owner"],"request":{"pid":p["pid"],"target":p["stop"],"tree":false,"force":choice.force}});
        m.stopping = true;
        m.stop_error.clear();
        self.job(
            w,
            cx,
            move |core| core.request("POST", "device/processes/stop", body),
            |a, result, w, cx| {
                let m = &mut a.monitor;
                m.stopping = false;
                if let Some(mut choice) = m.selection.take() {
                    match result {
                        Ok(v) if !v.s("force").is_empty() => {
                            choice.force = Some(v.s("force").into());
                            m.selection = Some(choice)
                        }
                        Err(e) => {
                            let s = e.to_string();
                            m.stop_error = if s.contains("409") {
                                tr("processChanged")
                            } else {
                                s
                            }
                        }
                        _ => (),
                    }
                }
                a.sample_usage(w, cx)
            },
        );
        cx.notify()
    }
    fn toggle_resource(&mut self, key: &str, w: &mut Window, cx: &mut Cx) {
        let set = &mut self.monitor.expanded;
        let old = set.is_empty();
        if !set.remove(key) {
            set.insert(key.into());
        }
        if old != set.is_empty() {
            self.sample_usage(w, cx)
        }
        cx.notify()
    }
    fn resource_jump(&mut self, key: &str, space: &str, w: &mut Window, cx: &mut Cx) {
        self.dismiss(w, cx);
        if space == self.prefs.space && !self.board.task(key).is_null() {
            self.open_session(key, false, w, cx);
        } else {
            self.change_space(space.into(), w, cx);
            self.monitor.jump = Some((space.into(), key.into()));
        }
    }
    fn sort_resource(&self, ram: bool, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let title = tr(if ram { "processMemory" } else { "processCpu" });
        let selected = self.monitor.ram == ram;
        let color = if selected { c.text } else { c.sub };
        action(
            if ram { "sort-ram" } else { "sort-cpu" },
            cx,
            move |a, _, _| {
                let m = &mut a.monitor;
                m.ascending = m.ram == ram && !m.ascending;
                m.ram = ram;
                m.pinned = false;
                m.rebuild()
            },
        )
        .aria_label(title.clone())
        .aria_selected(selected)
        .justify_end()
        .gap(px(4.))
        .w(px(if ram { 88. } else { 66. }))
        .flex_none()
        .h(px(26.))
        .when(selected, |v| {
            v.child(icon(
                if self.monitor.ascending {
                    "arrow-up"
                } else {
                    "arrow-down"
                },
                13.,
                color,
            ))
        })
        .child(label(title, ty::CAPTION, color))
    }
    fn resource_head(&self, g: &Group, open: bool, cx: &Cx) -> Div {
        let c = self.colors;
        let key = g.id.clone();
        let id = key.clone();
        let space = g.space.clone();
        let none = g.indices.is_empty();
        let color = if none { c.sub } else { c.text };
        let session = !space.is_empty();
        row()
            .h(px(34.))
            .flex_none()
            .pl(px(10.))
            .pr(px(16.))
            .child(
                action(format!("expand-{id}"), cx, move |a, w, cx| {
                    if !none {
                        a.toggle_resource(&id, w, cx)
                    }
                })
                .size(px(26.))
                .justify_center()
                .flex_none()
                .rounded(px(7.))
                .when(none, |v| v.tab_stop(false).cursor_default())
                .when(!none, |v| {
                    v.aria_expanded(open)
                        .aria_label(format!("{} · {}", g.label, tr("processName")))
                        .hover(move |s| s.bg(c.selected))
                        .child(icon(
                            if open {
                                "chevron-down"
                            } else {
                                "chevron-right"
                            },
                            14.,
                            c.sub,
                        ))
                }),
            )
            .child(
                div()
                    .w(px(8.))
                    .h(px(8.))
                    .rounded_full()
                    .bg(shade(&g.marker, c))
                    .flex_none(),
            )
            .child(
                action(format!("name-{key}"), cx, move |a, w, cx| {
                    if session {
                        a.resource_jump(&key, &space, w, cx)
                    } else if !none {
                        a.toggle_resource(&key, w, cx)
                    }
                })
                .ml(px(4.))
                .px(px(8.))
                .h(px(26.))
                .rounded(px(7.))
                .min_w_0()
                .when(!none, |v| {
                    v.aria_label(g.label.clone()).hover(move |s| s.bg(c.weak))
                })
                .when(none, |v| v.tab_stop(false).cursor_default())
                .child(label(g.label.clone(), ty::FIELD_LABEL, color).min_w_0()),
            )
            .child(
                label(format!("({})", g.indices.len()), ty::NOTE, c.sub)
                    .flex_none()
                    .ml(px(4.)),
            )
            .child(spacer())
            .child(g.usage.columns(c, false))
    }
    fn resource_process(&self, p: &Value, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let pid = p.n("pid");
        let ports = p["ports"]
            .items()
            .iter()
            .map(|v| format!(":{v}"))
            .collect::<Vec<_>>()
            .join(" ");
        let hint = [p.s("name"), &ports, &format!("PID {pid}")]
            .into_iter()
            .filter(|v| !v.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let selected = self
            .monitor
            .menu
            .as_ref()
            .and_then(|m| m.process.as_ref())
            .is_some_and(|r| r.n("pid") == pid);
        row()
            .id(("pid", pid as usize))
            .pl(px(64.))
            .pr(px(16.))
            .h(px(30.))
            .flex_none()
            .hover(move |s| s.bg(c.selected))
            .when(selected, |v| v.bg(c.selected))
            .child(label(p.s("name").to_owned(), ty::CONTROL, c.sub).min_w_0())
            .when(!ports.is_empty(), |v| {
                v.child(
                    label(ports, ty::CONTROL, c.text)
                        .max_w(relative(0.43))
                        .ml(px(8.)),
                )
            })
            .child(
                label(pid.to_string(), ty::META, c.sub)
                    .flex_none()
                    .ml(px(8.)),
            )
            .child(spacer())
            .child(Sample::of(p).columns(c, true))
            .when(!p.s("stop").is_empty(), |v| {
                let proc = std::rc::Rc::new(p.clone());
                let keyboard = proc.clone();
                let anchor = std::rc::Rc::new(std::cell::Cell::new(Bounds::default()));
                let bounds = anchor.clone();
                v.relative()
                    .role(gpui::Role::ListItem)
                    .aria_label(hint.clone())
                    .tab_index(0)
                    .focus_visible(move |s| s.bg(c.selected))
                    .child(
                        canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .on_key_down(cx.listener(move |a, e: &KeyDownEvent, w, cx| {
                        let k = &e.keystroke;
                        if k.key == "contextmenu" || k.key == "f10" && k.modifiers.shift {
                            a.monitor
                                .open_menu(anchor.get(), Some((*keyboard).clone()), w, cx);
                            w.prevent_default();
                            cx.stop_propagation()
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |a, e: &MouseDownEvent, w, cx| {
                            a.monitor.open_menu(
                                Bounds::new(e.position, Size::default()),
                                Some((*proc).clone()),
                                w,
                                cx,
                            );
                            cx.stop_propagation()
                        }),
                    )
            })
            .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(hint.clone()).build(w, cx))
    }
}

fn trend(history: &[(Instant, Sample)], ram: bool) -> impl IntoElement + 'static {
    let color = Hsla::from(rgb(if ram { 0x20ad90 } else { 0x478beb }));
    let max = history
        .iter()
        .map(|(_, v)| v.val(ram))
        .fold(if ram { 1. } else { 5. }, f64::max)
        * 1.15;
    let end = history.last().map_or_else(Instant::now, |v| v.0);
    let span = history
        .first()
        .map_or(1., |v| end.duration_since(v.0).as_secs_f32().max(0.001));
    let points = history
        .iter()
        .map(|(at, v)| {
            (
                1. - end.duration_since(*at).as_secs_f32() / span,
                39. - 36. * (v.val(ram) / max) as f32,
            )
        })
        .collect::<Vec<_>>();
    canvas(
        |_, _, _| (),
        move |b, _, w, _| {
            let pos = |x: f32, y: f32| b.origin + point(b.size.width * x, px(y));
            let mut grid = PathBuilder::stroke(px(1.)).dash_array(&[px(2.), px(3.)]);
            for y in [13., 26., 39.] {
                grid.move_to(pos(0., y));
                grid.line_to(pos(1., y));
            }
            if let Ok(path) = grid.build() {
                w.paint_path(path, color.opacity(0.15))
            }
            if let Some(&(x, y)) = points.last() {
                if points.len() > 1 {
                    let mut shape = PathBuilder::fill();
                    let mut line = PathBuilder::stroke(px(1.6));
                    shape.move_to(pos(points[0].0, 39.));
                    for (i, &(u, v)) in points.iter().enumerate() {
                        shape.line_to(pos(u, v));
                        if i == 0 {
                            line.move_to(pos(u, v))
                        } else {
                            line.line_to(pos(u, v))
                        }
                    }
                    shape.line_to(pos(x, 39.));
                    shape.close();
                    if let Ok(path) = shape.build() {
                        w.paint_path(path, color.opacity(0.12))
                    }
                    if let Ok(path) = line.build() {
                        w.paint_path(path, color)
                    }
                }
                w.paint_quad(
                    fill(
                        Bounds::new(pos(x, y) - point(px(2.4), px(2.4)), size(px(4.8), px(4.8))),
                        color,
                    )
                    .corner_radii(px(2.4)),
                )
            }
        },
    )
    .w_full()
    .h(px(42.))
    .flex_none()
}

impl Cala {
    fn resource_charts(&self, cx: &Cx) -> Div {
        let m = &self.monitor;
        let c = self.colors;
        let total = m.current();
        let mut charts = row()
            .h(px(119.))
            .flex_none()
            .pt(px(4.))
            .pb(px(14.))
            .gap(px(24.))
            .px(px(16.));
        for ram in [false, true] {
            charts = charts.child(
                col()
                    .flex_1()
                    .child(
                        row()
                            .h(px(18.))
                            .gap(px(6.))
                            .child(icon(if ram { "memory-stick" } else { "cpu" }, 15., c.sub))
                            .child(label(
                                tr(if ram { "processMemory" } else { "processCpu" }),
                                ty::CAPTION,
                                c.sub,
                            )),
                    )
                    .child(
                        row()
                            .h(px(30.))
                            .mt(px(3.))
                            .mb(px(8.))
                            .gap(px(3.))
                            .child(label(
                                if ram {
                                    memory(total.kib)
                                } else {
                                    format!("{:.1}%", total.cpu)
                                },
                                ty::METRIC_TOTAL,
                                c.text,
                            ))
                            .when(ram, |v| {
                                v.child(
                                    label(
                                        format!("/ {}", memory(m.data.n("total_kib"))),
                                        ty::CAPTION,
                                        c.sub,
                                    )
                                    .mt(px(5.)),
                                )
                            }),
                    )
                    .child(trend(&m.history, ram)),
            )
        }
        let mut bar = row()
            .h(px(5.))
            .mx(px(16.))
            .mb(px(14.))
            .rounded_full()
            .overflow_hidden()
            .flex_none();
        let first = m.share.iter().position(|&n| n > 0);
        let last = m.share.iter().rposition(|&n| n > 0);
        for (i, group) in TYPES.iter().enumerate() {
            let amount = m.share[i];
            if amount == 0 {
                continue;
            }
            let hint = format!("{} · {}", name(group), memory(amount));
            bar = bar.child(
                div()
                    .id(("mem-group", i))
                    .when(first == Some(i), |v| v.rounded_l(px(2.5)))
                    .when(last == Some(i), |v| v.rounded_r(px(2.5)))
                    .h_full()
                    .w(relative(amount as f32 / total.kib.max(1) as f32))
                    .bg(shade(group, c))
                    .tooltip(move |w, cx| {
                        gpui_component::tooltip::Tooltip::new(hint.clone()).build(w, cx)
                    }),
            )
        }
        col().flex_none().child(charts).child(bar).child(
            row()
                .h(px(34.))
                .flex_none()
                .border_t_1()
                .border_b_1()
                .border_color(c.seam)
                .pl(px(16.))
                .pr(px(16. + scrollbar_gutter(cx)))
                .child(
                    label(
                        tr(if m.grouped {
                            "processName"
                        } else {
                            "chatSession"
                        }),
                        ty::CAPTION,
                        c.sub,
                    )
                    .flex_1(),
                )
                .child(self.sort_resource(false, cx))
                .child(self.sort_resource(true, cx)),
        )
    }
    fn resource_footer(&self, cx: &Cx) -> Div {
        let c = self.colors;
        let m = &self.monitor;
        let bottom = row()
            .h(px(47.))
            .flex_none()
            .pl(px(16.))
            .pr(px(12.))
            .border_t_1()
            .border_color(c.seam)
            .gap(px(8.));
        if let Some(selection) = &m.selection {
            let stop = tr(if selection.force.is_some() {
                "forceProcess"
            } else {
                "stopProcess"
            });
            return bottom
                .child(label(selection.row.s("name").to_string(), ty::CONTROL, c.text).min_w_0())
                .child(label(selection.row.n("pid").to_string(), ty::META, c.sub))
                .child(spacer())
                .child(
                    action("cancel", cx, |a, _, _| {
                        if !a.monitor.stopping {
                            a.monitor.selection = None
                        }
                    })
                    .aria_label(tr("cancelEdit"))
                    .h(px(26.))
                    .px(px(9.))
                    .rounded(px(7.))
                    .hover(move |s| s.bg(c.selected))
                    .child(label(tr("cancelEdit"), ty::CONTROL, c.sub)),
                )
                .child(
                    action("stop", cx, Self::stop_resource)
                        .aria_label(stop.clone())
                        .h(px(26.))
                        .px(px(9.))
                        .gap(px(5.))
                        .rounded(px(7.))
                        .bg(c.red.opacity(0.09))
                        .when(m.stopping, |v| v.child(icon("loader", 13., c.red)))
                        .child(label(stop, ty::CONTROL, c.red)),
                );
        }
        let mode = tr(if m.grouped {
            "resourceByType"
        } else {
            "resourceBySession"
        });
        let summary = tr("resourceTotals")
            .replace(
                "{sessions}",
                &m.data["sessions"]
                    .as_object()
                    .map_or(0, |v| v.len())
                    .to_string(),
            )
            .replace(
                "{processes}",
                &m.data["processes"].items().len().to_string(),
            );
        bottom
            .child(label(summary, ty::CAPTION, c.sub).flex_1())
            .child(
                trigger("mode", cx, |a, w, cx| {
                    a.monitor.open_menu(a.popup.trigger, None, w, cx)
                })
                .aria_label(mode.clone())
                .aria_expanded(m.menu.as_ref().is_some_and(|m| m.process.is_none()))
                .h(px(26.))
                .px(px(9.))
                .gap(px(5.))
                .rounded(px(7.))
                .hover(move |s| s.bg(c.selected))
                .child(label(mode, ty::CAPTION, c.sub))
                .child(icon("chevron-down", 13., c.sub)),
            )
    }
    pub(super) fn resources(&self, w: &Window, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let m = &self.monitor;
        let mut view = popup("processes", 396., c)
            .p_0()
            .gap_0()
            .rounded(px(16.))
            .absolute()
            .left(px(12.))
            .bottom(px(if self.prefs.compact { 106. } else { 58. }))
            .max_h(
                (w.viewport_size().height - px(130.))
                    .min(px(580.))
                    .max(px(230.)),
            )
            .child(
                row()
                    .h(px(46.))
                    .flex_none()
                    .pl(px(16.))
                    .pr(px(12.))
                    .gap(px(8.))
                    .child(icon("activity", 16., c.text))
                    .child(label(tr("resourceMonitor"), ty::GROUP_TITLE, c.text).flex_1())
                    .child(
                        tool("refresh", "refresh-cw", c, cx, Self::sample_usage)
                            .tool_label(tr("refresh"))
                            .size(px(26.))
                            .when(m.reading, |v| v.opacity(0.55)),
                    )
                    .child(
                        tool("close", "x", c, cx, Self::dismiss)
                            .tool_label(tr("close"))
                            .size(px(26.)),
                    ),
            );
        if !m.error.is_empty() {
            view = view.child(label(m.error.clone(), ty::CONTROL, c.red).p(px(16.)))
        }
        if !m.data.is_null() {
            let mut lines = col()
                .id("process-list")
                .w_full()
                .overflow_y_scroll()
                .track_scroll(&m.scroll)
                .min_h_0()
                .pt(px(4.))
                .pb(px(14.))
                .pr(px(scrollbar_gutter(cx)))
                .on_hover(cx.listener(|a, hover: &bool, _, cx| {
                    let m = &mut a.monitor;
                    m.pinned = *hover || m.menu.is_some();
                    if !m.pinned {
                        m.rebuild();
                        cx.notify()
                    }
                }));
            for g in &m.sections {
                let open = m.expanded.contains(&g.id);
                lines = lines.child(self.resource_head(g, open, cx));
                if open {
                    for index in &g.indices {
                        lines = lines.child(self.resource_process(&m.data["processes"][*index], cx))
                    }
                }
            }
            view = view
                .child(self.resource_charts(cx))
                .child(
                    col()
                        .relative()
                        .min_h_0()
                        .child(lines)
                        .vertical_scrollbar(&m.scroll),
                )
                .when(!m.stop_error.is_empty(), |v| {
                    v.child(label(m.stop_error.clone(), ty::CONTROL, c.red).p(px(10.)))
                })
                .child(self.resource_footer(cx))
        } else if m.error.is_empty() {
            view = view.child(label(tr("loading"), ty::CONTROL, c.sub).p(px(16.)))
        }
        let mut wrap = div()
            .id("resource-overlay")
            .absolute()
            .inset_0()
            .child(view);
        if let Some(menu) = &m.menu {
            let mut choices = popup("resource-options", 208., c)
                .max_w(w.viewport_size().width - px(24.))
                .gap_0()
                .p(px(4.))
                .rounded(px(10.))
                .border_color(c.seam)
                .role(gpui::Role::Menu);
            for (i, focus) in menu.items.iter().enumerate() {
                let proc = menu.process.clone();
                let stop = proc.is_some();
                let grouped = i == 1;
                let checked = !stop && grouped == m.grouped;
                let text = tr(if stop {
                    "stopProcess"
                } else if grouped {
                    "resourceByType"
                } else {
                    "resourceBySession"
                });
                choices = choices.child(
                    action(("resource-menu", i), cx, move |a, w, cx| {
                        let m = &mut a.monitor;
                        m.back(w, cx);
                        if let Some(row) = &proc {
                            if !m.stopping {
                                m.stop_error.clear();
                                m.selection = Some(Choice {
                                    row: row.clone(),
                                    force: None,
                                })
                            }
                        } else {
                            m.close();
                            m.grouped = grouped;
                            m.rebuild()
                        }
                    })
                    .track_focus(focus)
                    .role(gpui::Role::MenuItem)
                    .aria_label(text.clone())
                    .when(!stop, |v| v.aria_selected(checked))
                    .h(px(36.))
                    .w_full()
                    .px(px(8.))
                    .gap(px(10.))
                    .rounded(px(6.))
                    .hover(move |s| s.bg(c.selected))
                    .when(stop, |v| v.child(icon("square", 12., c.text)))
                    .child(label(text, ty::CONTROL, c.text))
                    .when(checked, |v| v.child(icon("check", 14., c.text))),
                )
            }
            let place = if menu.process.is_some() {
                anchored()
                    .attach(menu.anchor, Anchor::BottomLeft)
                    .anchor(Anchor::TopLeft)
            } else {
                anchored()
                    .attach(menu.anchor, Anchor::TopRight)
                    .anchor(Anchor::BottomRight)
                    .offset(point(px(0.), px(-4.)))
            };
            wrap = wrap.child(
                click_area("close-resource-menu", cx, Self::back)
                    .absolute()
                    .inset_0()
                    .occlude()
                    .cursor_default()
                    .child(place.snap_to_window_with_margin(px(12.)).child(choices)),
            )
        }
        wrap
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[cfg(target_os = "linux")]
    #[test]
    fn webkit_uses_rss_pages_and_cpu_ticks() {
        let stat =
            "391 (WebKitWebProces) S 120 0 0 0 0 0 0 0 0 0 15 35 0 0 0 0 0 0 810 51200 101 0";
        let item = webkit_process(stat, 100., 4).unwrap();
        assert_eq!(
            (item.pid, item.started, item.group, item.cpu, item.ram),
            (391, 810, "browser", 0.5, 404)
        );
        assert_eq!(
            webkit_process(&stat.replace("WebKitWebProces", "WebKitNetworkPr"), 100., 4)
                .unwrap()
                .group,
            "cala"
        );
        assert!(webkit_process(&stat.replace("WebKitWebProces", "cala-core"), 100., 4).is_none());
        assert!(webkit_process("39 (WebKitGPUProces) X", 100., 4).is_none());
    }

    #[test]
    fn one_entry_per_process_and_reset_rate_when_pid_changes_owner() {
        let start = Instant::now();
        let mut m = Monitor::default();
        for (elapsed, birth) in [(0, 1), (1, 1), (2, 2)] {
            m.sample(
                json!({"processes":[{"pid":71,"rss_kib":33,"group":"cala"}]}),
                Local {
                    at: start + Duration::from_secs(elapsed),
                    total: 1000,
                    processes: vec![ClientProcess {
                        pid: 71,
                        started: birth,
                        name: "WebView",
                        group: "browser",
                        cpu: elapsed as f64 / 2.,
                        ram: 115,
                    }],
                },
            );
            assert_eq!(m.current().cpu > 0., elapsed == 1);
            assert_eq!(m.share, [0, 0, 0, 115]);
            assert_eq!(m.current().kib, 115);
        }
        m.sample(
            json!({"processes":[]}),
            Local {
                at: start + Duration::from_secs(3),
                total: 1000,
                processes: vec![],
            },
        );
        assert_eq!(m.current().kib, 0);
    }

    #[test]
    fn memory_alert_combines_core_and_client_once() {
        let mut m = Monitor::default();
        let local = Local::new(0., 300, 1000);
        m.sample(
            json!({"processes":[
                {"pid":std::process::id(),"rss_kib":300,"group":"cala"},
                {"pid":-1,"rss_kib":499,"group":"agent"}
            ]}),
            local,
        );
        assert_eq!(m.current().kib, 799);
        assert!(!m.hot());
        m.sample(
            json!({"processes":[{"pid":-1,"rss_kib":500,"group":"agent"}]}),
            Local::new(0., 300, 1000),
        );
        assert!(m.hot());
        assert_eq!(m.share, [300, 500, 0, 0]);
    }

    #[test]
    fn freeze_order_on_hover_and_trim_history() {
        let sample = |x: i64| {
            json!({"processes":[
            {"pid":111111,"group":"agent","owner":"x","rss_kib":x},
            {"pid":222222,"group":"terminal","owner":"y","rss_kib":500}
        ],"sessions":{"x":{"title":"x"},"y":{"title":"y"}}})
        };
        let start = Instant::now();
        let local = |sec| Local {
            processes: vec![],
            total: 2000,
            at: start + Duration::from_secs(sec),
        };
        let mut m = Monitor {
            ram: true,
            ..Default::default()
        };
        m.sample(sample(900), local(0));
        assert_eq!(m.sections[0].label, "x");
        m.pinned = true;
        m.sample(sample(100), local(45));
        assert_eq!(m.history.len(), 2);
        assert_eq!(m.sections[0].label, "x");
        m.pinned = false;
        m.sample(sample(110), local(62));
        assert_eq!(m.sections[0].label, "y");
        assert_eq!(m.history.len(), 2);
        assert_eq!(m.current().kib, 610);
    }
}
