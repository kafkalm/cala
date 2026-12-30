//! Wire native window callbacks, per-window state and long-lived subscriptions.
use super::*;

impl Cala {
    pub(crate) fn new(mut prefs: Preferences, w: &mut Window, cx: &mut Context<Self>) -> Self {
        locale(&prefs.locale);
        prefs.recover_queue();
        let dark = render::is_dark(&prefs.theme, w);
        render::apply_appearance(dark, w, cx);
        let focus = cx.focus_handle();
        focus.focus(w, cx);
        // A retry button can disappear when a streamed reply replaces it.
        // Keep keyboard events on the nearest surviving pane or dialog.
        cx.on_focus_lost(w, |app, w, cx| {
            let container =
                gpui_base::active_focus_trap(w, cx).unwrap_or_else(|| app.focus.clone());
            let target = w
                .focus_lost_restore_target(cx)
                .filter(|handle| container.contains(handle, w))
                .unwrap_or(container);
            target.focus(w, cx);
        })
        .detach();
        let query = cx.new(|cx| InputState::new(w, cx).placeholder(tr("goToOrStartWork")));
        cx.subscribe_in(&query, w, |app, _, event, w, cx| match event {
            InputEvent::Change => {
                app.query_changed(w, cx);
                cx.notify()
            }
            InputEvent::PressEnter { .. } => app.enter(w, cx),
            _ => (),
        })
        .detach();
        cx.observe_window_activation(w, Self::voice_blur).detach();
        cx.observe_window_activation(w, |app, w, cx| {
            if !w.is_window_active() {
                app.held_actions.clear();
                app.flush_edits(w, cx);
            } else if app.sync.connected {
                app.sync.invalidate_git_focus();
                app.acknowledge_sessions(w, cx);
                if app.tools_visible()
                    && !app.full_bot()
                    && !app.comparing()
                    && matches!(app.desk().selected(), Some(tools::Tab::Side))
                {
                    app.refresh_side(w, cx);
                }
                app.poll_board(false, w, cx);
            }
        })
        .detach();
        cx.observe_window_activation(w, Self::refresh_setup_permissions)
            .detach();
        let weak = cx.weak_entity();
        w.observe_window_appearance(move |w, cx| {
            let _ = weak.update(cx, |a, cx| {
                if !matches!(a.prefs.theme.as_str(), "light" | "dark") {
                    a.theme("system", w, cx)
                }
            });
        })
        .detach();
        let weak = cx.weak_entity();
        let listener = cx.intercept_keystrokes(move |event, w, cx| {
            let _ = weak.update(cx, |a, cx| {
                let key = &event.keystroke;
                if a.popup.selection.is_some() && matches!(key.key.as_str(), "escape" | "enter") {
                    if key.key == "enter" {
                        a.copy_selected(cx)
                    } else {
                        a.popup.selection = None
                    }
                    w.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if a.alias_key(key, w, cx)
                    || a.preference_key(key, w, cx)
                    || a.cycle_tool(key, w, cx)
                    || a.document_key(key, w, cx)
                    || a.project_key(key, w, cx)
                    || a.goto_key(key, w, cx)
                    || a.forward_key(key, w, cx)
                    || a.directory_key(key, w, cx)
                    || a.git_key(key, w, cx)
                    || a.topic_key(key, w, cx)
                    || a.archive_key(key, w, cx)
                    || a.monitor.menu_key(key, w, cx)
                    || a.meter_key(key, w, cx)
                    || a.activity_key(key, w, cx)
                {
                    cx.stop_propagation();
                    w.prevent_default();
                    cx.notify();
                    return;
                }
                if matches!(
                    key.key.as_str(),
                    "tab" | "enter" | "escape" | "up" | "down" | "right" | "left" | "home" | "end"
                ) && !a.form_key(event, w, cx)
                    && !a.composer_key(event, w, cx)
                    && a.send_bound(key, w, cx)
                {
                    cx.stop_propagation();
                    w.prevent_default();
                    cx.notify();
                }
            });
        });
        let weak = cx.weak_entity();
        w.on_window_should_close(cx, move |w, cx| {
            weak.update(cx, |a, cx| a.request_exit(application::Exit::Window, w, cx))
                .unwrap_or(true)
        });
        // Native termination can bypass both the Quit action and windowShouldClose.
        let exit_observer = cx.on_app_quit(|a, cx| {
            a.save_for_exit(application::Exit::Quit, cx);
            async {}
        });
        let root = cx.entity();
        let mut this = Self {
            board_layer: cx.new(|cx| {
                cx.observe(&root, |_, _, cx| cx.notify()).detach();
                BoardLayer(root.downgrade())
            }),
            chat_layer: cx.new(|_| ChatLayer(root.downgrade())),
            session_motion: None,
            session_origin: None,
            rail: Default::default(),
            shortcut_conflict: false,
            #[cfg(target_os = "linux")]
            portal_key: None,
            deferred_command: None,
            _key_listener: listener,
            held_actions: HashSet::new(),
            page: if prefs.installed {
                Page::Board
            } else {
                Page::Setup(0)
            },
            prefs,
            side_questions: HashMap::new(),
            outbox: Default::default(),
            voice: Default::default(),
            colors: Colors::new(dark),
            focus,
            panel_focus: cx.focus_handle().tab_stop(false),
            core: None,
            error: String::new(),
            sync: Default::default(),
            spaces: Value::Null,
            board: Board::default(),
            details: Default::default(),
            board_layout: Default::default(),
            receipts: Vec::new(),
            stacks: HashMap::new(),
            collapsed: Default::default(),
            expanded: Default::default(),
            roster_motion: None,
            panel: None,
            bot: false,
            race: None,
            race_action: None,
            monitor: Default::default(),
            quota: Default::default(),
            stats: Default::default(),
            brief: Default::default(),
            reveal_round: None,
            selected_race: Default::default(),
            query,
            goto: Default::default(),
            meter: Default::default(),
            archived: None,
            session_delete: Default::default(),
            project_history: Default::default(),
            queries: Default::default(),
            navigation: Default::default(),
            popup: Default::default(),
            assistant: Default::default(),
            planner: Default::default(),
            preferences: Default::default(),
            global_tools: false,
            tools: Default::default(),
            parked_terminals: HashMap::new(),
            unsaved: HashMap::new(),
            pending_exit: None,
            exit_observer: Some(exit_observer),
            resize: None,
            form: forms::Form::default(),
            completions: Default::default(),
            chat: None,
            split: None,
            busy: false,
        };
        application::menus(&this.prefs, cx);
        this.sync_dock();
        this.sync_bindings(cx);
        this.restore_board();
        this.connect(w, cx);
        Self::start_polling(w, cx);
        this
    }
}
