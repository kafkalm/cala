//! Connection, snapshot updates and UI events driven by Core.
use super::*;

#[derive(Default)]
pub(crate) struct SyncState {
    pub(crate) connected: bool,
    pub(crate) loading: bool,
    pub(crate) error: String,
    pub(crate) details: bool,
    pub(super) preview: startup::Preview,
    focused_project: Option<(String, String)>,
    last_dispatch: Option<std::time::Instant>,
}

impl SyncState {
    // Invalidate on activation even when no poll ran while the window was away.
    pub(crate) fn invalidate_git_focus(&mut self) {
        self.focused_project = None;
    }

    fn append_git_focus(&mut self, route: &mut String, space: &str, project: &str, active: bool) {
        if !active {
            self.invalidate_git_focus();
            return;
        }
        if self.error.is_empty()
            && self
                .focused_project
                .as_ref()
                .is_some_and(|(s, p)| s == space && p == project)
        {
            return;
        }
        self.focused_project = Some((space.into(), project.into()));
        let focus = if project.is_empty() {
            "ALL".to_owned()
        } else {
            forms::native_id(project)
        };
        route.push_str("&git_focus=");
        route.push_str(&enc(&focus));
    }

    // Any successful response restores connectivity, even "unchanged".
    pub(crate) fn clear_failure(&mut self) -> bool {
        if self.error.is_empty() {
            return false;
        }
        self.error.clear();
        self.details = false;
        true
    }
}

enum Update {
    Unchanged,
    Progress(Value),
    Snapshot(Box<Board>, Vec<u8>),
}

impl Update {
    fn decode(mut body: Value, space: &Value) -> Self {
        if body.yes("unchanged") {
            Self::Unchanged
        } else if !body["progress"].is_null() {
            Self::Progress(body["progress"].take())
        } else {
            let board = Box::new(Board::index(body));
            let preview = startup::headings(space, &board);
            Self::Snapshot(board, preview)
        }
    }
}

fn snapshot_route(space: &str, board: &Value, force: bool) -> String {
    let mut route = format!("workspace/spaces/{}/snapshot?cards=true", enc(space));
    if !force {
        for key in ["revision", "progress_key"] {
            let value = board.s(key);
            if !value.is_empty() {
                route += &format!("&{key}={}", enc(value));
                break;
            }
        }
    }
    route
}

impl Cala {
    pub(crate) fn space(&self) -> &Value {
        self.spaces
            .items()
            .iter()
            .find(|s| s.s("id") == self.prefs.space)
            .unwrap_or(&Value::Null)
    }
    pub(crate) fn connect(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.sync.loading {
            return;
        }
        self.sync.loading = true;
        self.error.clear();
        let exited = tr("coreExited");
        let timeout = tr("coreTimeout");
        let space = self.prefs.space.clone();
        let local_project = owner(&self.prefs.project).is_empty();
        let task = cx.background_spawn(async move {
            let core = Core::connect(&exited, &timeout)?;
            let mut spaces = core.get("spaces")?;
            // A saved remote selection needs its route before we can validate it.
            let local = local_project && spaces.items().iter().any(|s| s.s("id") == space);
            if !local {
                spaces = core.complete_spaces(spaces)?;
            }
            Ok::<_, anyhow::Error>((core, spaces, local))
        });
        cx.spawn_in(w, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |app, w, cx| {
                match result {
                    Ok((core, spaces, local)) => {
                        app.spaces = spaces;
                        if app.space().is_null() {
                            app.prefs.space = app.spaces[0].s("id").into();
                            app.board = Board::default();
                            app.reindex_from(None);
                        }
                        core.set_receipt_message(tr("operationUnknown"));
                        app.core = Some(core);
                        app.poll_board(true, w, cx);
                        if local {
                            app.start_local_workspace(w, cx);
                        }
                        app.load("agents", "agents", w, cx);
                        app.page_data(w, cx);
                        app.update_quota(false, w, cx);
                    }
                    Err(e) => {
                        app.sync.loading = false;
                        // Keep the action and the underlying error on separate
                        // lines. HTTP library wrappers obscure the useful cause.
                        app.sync.error = if e.is::<reqwest::Error>() && e.chain().len() > 1 {
                            format!("{e}\n{}", e.root_cause())
                        } else {
                            format!("{e:#}")
                        }
                    }
                }
                cx.notify()
            });
        })
        .detach()
    }
    // A new round can finish before any chat is open. Follow the first
    // responses on the shared 700 ms tick, including in a covered window.
    pub(crate) fn after_dispatch(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.sync.last_dispatch = Some(std::time::Instant::now());
        self.poll_board(true, w, cx);
    }
    pub(crate) fn poll_board_if_due(&mut self, tick: u32, w: &mut Window, cx: &mut Cx) {
        let receiving = self
            .main_chat()
            .is_some_and(session::Chat::receiving_output)
            || self
                .child_chat()
                .is_some_and(session::Chat::receiving_output);
        let dispatched = self
            .sync
            .last_dispatch
            .is_some_and(|t| t.elapsed() < Duration::from_millis(2500));
        if dispatched || tick.is_multiple_of(self.board.poll_ticks(w.is_visible(), receiving)) {
            self.poll_board(false, w, cx);
        }
    }
    pub(crate) fn poll_board(&mut self, force: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.sync.loading && !force {
            return;
        }
        let mut route = snapshot_route(&self.prefs.space, &self.board.data, force);
        if !self.sync.connected {
            route += "&initial=true";
        }
        self.sync.append_git_focus(
            &mut route,
            &self.prefs.space,
            &self.prefs.project,
            w.is_window_active(),
        );
        let space = self.space().clone();
        let reconnect = self.sync.connected && !self.sync.error.is_empty();
        self.sync.loading = true;
        self.latest_job(
            "board-snapshot",
            w,
            cx,
            move |core| {
                // After a Core restart, restore its relay table before asking
                // for a board that would otherwise omit indirect hosts.
                if reconnect {
                    core.refresh_routes();
                }
                core.get(&route).map(|body| Update::decode(body, &space))
            },
            move |app, result, w, cx| {
                app.sync.loading = false;
                if result.is_ok() && app.sync.clear_failure() {
                    cx.notify()
                }
                match result {
                    Ok(Update::Unchanged) => return,
                    Ok(Update::Progress(progress)) => {
                        app.board.progress(&progress);
                        // Clock ticks and previews are drawn by cards and race
                        // headers only. Keep the cached data current while hidden.
                        if app.page != Page::Board
                            || app.full_bot()
                            || app.race.is_none() && app.main_chat().is_some_and(|ch| ch.full)
                        {
                            return;
                        }
                    }
                    Ok(Update::Snapshot(mut board, preview)) => {
                        let retained = retain::unavailable(&mut board.data, &app.board.data);
                        if app.board.data == board.data {
                            return;
                        }
                        if retained {
                            *board = Board::index(std::mem::take(&mut board.data));
                        }
                        let previous = std::mem::replace(&mut app.board, *board);
                        app.sync.connected = true;
                        let initial = app.board.data.yes("initial");
                        if !initial {
                            app.remember_board(preview, cx);
                        }
                        if let Some(command) = app.deferred_command.take() {
                            app.native_command(command, w, cx)
                        }
                        if app.board.project(&app.prefs.project).is_null() {
                            app.prefs.project.clear();
                        }
                        app.refresh_card_details(w, cx);
                        app.reindex_from(Some(&previous));
                        app.refresh_creation_project(&previous, w, cx);
                        app.refresh_directory(w, cx);
                        app.consume_schedule_target(w, cx);
                        if let Some((space, id)) = app.monitor.jump.take()
                            && space == app.prefs.space
                            && !app.board.task(&id).is_null()
                        {
                            app.open_session(&id, false, w, cx)
                        }
                        if app.panel == Some(Panel::Search) {
                            app.rank_results()
                        }
                        app.reveal_created_round();
                        if app.page == Page::Board {
                            app.refresh_meter(w, cx)
                        }
                        app.predict(w, cx);
                        if initial {
                            // Navigation and history reads are live while metrics load.
                            app.poll_board(true, w, cx);
                        }
                    }
                    // Keep transport details on the connection screen. The
                    // inline notice sits over the retained workspace.
                    Err(e) if app.sync.connected && e.is::<reqwest::Error>() => {
                        app.sync.error = tr("connectionFailed");
                    }
                    Err(e) => app.sync.error = e.to_string(),
                }
                cx.notify();
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{SyncState, Update, snapshot_route};
    use ::core::prelude::v1::test;
    use serde_json::json;

    #[test]
    fn focus_follows_project_space_and_window_without_resetting_revision() {
        let mut sync = SyncState::default();
        let read = |sync: &mut SyncState, space: &str, project: &str, active: bool| {
            let mut route = snapshot_route(space, &json!({"revision":"v2"}), false);
            sync.append_git_focus(&mut route, space, project, active);
            route
        };
        let base = "workspace/spaces/a/snapshot?cards=true&revision=v2";
        let all = format!("{base}&git_focus=ALL");
        assert_eq!(read(&mut sync, "a", "", true), all);
        assert_eq!(read(&mut sync, "a", "", true), base);
        assert_eq!(
            read(&mut sync, "a", r#"["peer","p/q"]"#, true),
            format!("{base}&git_focus=p%2Fq")
        );
        assert_eq!(read(&mut sync, "a", "", true), all);
        // Switch away and back between polls, including during a pending read.
        sync.invalidate_git_focus();
        assert_eq!(read(&mut sync, "a", "", true), all);
        assert_eq!(read(&mut sync, "a", "", true), base);
        assert_eq!(read(&mut sync, "a", "", false), base);
        assert_eq!(read(&mut sync, "a", "", true), all);
        assert!(read(&mut sync, "b", "", true).ends_with("&git_focus=ALL"));
        sync.error = "offline".into();
        assert!(read(&mut sync, "b", "", true).ends_with("&git_focus=ALL"));
    }

    #[test]
    fn snapshots_prefer_revision_and_never_reuse_it_on_forced_refresh() {
        let fields = json!({"revision": "v2", "progress_key": "p1"});
        let base = "workspace/spaces/personal/snapshot?cards=true";
        assert_eq!(
            snapshot_route("personal", &fields, false),
            format!("{base}&revision=v2")
        );
        assert_eq!(snapshot_route("personal", &fields, true), base);
        assert_eq!(
            snapshot_route("personal", &json!({"progress_key":"p1"}), false),
            format!("{base}&progress_key=p1")
        );
    }

    #[test]
    fn progress_is_not_a_failed_snapshot() {
        assert!(matches!(
            Update::decode(json!({"unchanged":true}), &json!({})),
            Update::Unchanged
        ));
        assert!(
            matches!(Update::decode(json!({"progress":{"ticks":9}}), &json!({})), Update::Progress(v) if v["ticks"] == 9)
        );
        assert!(
            matches!(Update::decode(json!({"revision":"v2"}), &json!({})), Update::Snapshot(b, _) if b.data["revision"]=="v2")
        );
    }
}
