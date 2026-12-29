//! Connection, snapshot updates and UI events driven by Core.
use super::*;

#[derive(Default)]
pub(crate) struct SyncState {
    pub(crate) connected: bool,
    pub(crate) loading: bool,
    pub(crate) error: String,
    pub(crate) details: bool,
    last_dispatch: Option<std::time::Instant>,
}

impl SyncState {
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
    Snapshot(Box<Board>),
}

impl Update {
    fn decode(mut body: Value) -> Self {
        if body.yes("unchanged") {
            Self::Unchanged
        } else if !body["progress"].is_null() {
            Self::Progress(body["progress"].take())
        } else {
            Self::Snapshot(Box::new(Board::index(body)))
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
        let task = cx.background_spawn(async move {
            let core = Core::connect(&exited, &timeout)?;
            let spaces = core.spaces()?;
            Ok::<_, anyhow::Error>((core, spaces))
        });
        cx.spawn_in(w, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |app, w, cx| {
                match result {
                    Ok((core, spaces)) => {
                        app.spaces = spaces;
                        if app.space().is_null() {
                            app.prefs.space = app.spaces[0].s("id").into()
                        }
                        core.set_receipt_message(tr("operationUnknown"));
                        app.core = Some(core);
                        app.poll_board(true, w, cx);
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
        let route = snapshot_route(&self.prefs.space, &self.board.data, force);
        self.sync.loading = true;
        self.latest_job(
            "board-snapshot",
            w,
            cx,
            move |core| core.get(&route).map(Update::decode),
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
                    Ok(Update::Snapshot(board)) => {
                        if app.board.data == board.data {
                            return;
                        }
                        let previous = std::mem::replace(&mut app.board, *board);
                        app.sync.connected = true;
                        if let Some(command) = app.deferred_command.take() {
                            app.native_command(command, w, cx)
                        }
                        if app.board.project(&app.prefs.project).is_null() {
                            app.prefs.project.clear();
                        }
                        app.refresh_card_details(w, cx);
                        app.reindex_from(Some(&previous));
                        app.refresh_directory(w, cx);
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
    use super::{Update, snapshot_route};
    use serde_json::json;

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
            Update::decode(json!({"unchanged":true})),
            Update::Unchanged
        ));
        assert!(
            matches!(Update::decode(json!({"progress":{"ticks":9}})), Update::Progress(v) if v["ticks"] == 9)
        );
        assert!(
            matches!(Update::decode(json!({"revision":"v2"})), Update::Snapshot(b) if b.data["revision"]=="v2")
        );
    }
}
