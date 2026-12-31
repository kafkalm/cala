//! One timer per window. Each feature owns its refresh policy and data.
use super::*;

impl Cala {
    pub(super) fn start_polling(w: &mut Window, cx: &mut Cx) {
        cx.spawn_in(w, async move |this, cx| {
            let mut tick = 0u32;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(700))
                    .await;
                tick = tick.wrapping_add(1);
                if this
                    .update_in(cx, |app, w, cx| app.poll(tick, w, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn poll(&mut self, tick: u32, w: &mut Window, cx: &mut Cx) {
        if !self.sync.connected {
            return;
        }
        // Deliver already queued messages even when display updates are paused.
        if tick.is_multiple_of(2) {
            self.drain_queue(w, cx)
        }
        #[cfg(target_os = "macos")]
        if application::display::paused(cx) {
            return;
        }
        self.poll_board_if_due(tick, w, cx);
        self.poll_session(w, cx);
        if tick.is_multiple_of(2) && w.is_window_active() {
            self.poll_configuration(w, cx)
        }
        self.poll_radar(tick, w, cx);
        if self.page == Page::Setup(2) && cfg!(target_os = "macos") {
            self.poll_permissions(tick, w, cx)
        }
        if self.page == Page::Settings(3) {
            self.poll_devices(tick, w, cx)
        } else if tick.is_multiple_of(21) {
            self.sync_settings_host(w, cx)
        }
        if self.page == Page::Settings(2) {
            self.poll_connector(tick, w, cx)
        }
        self.poll_tools(w, cx);
        if tick.is_multiple_of(15) && w.is_visible() {
            self.read_meter(false, w, cx)
        }
        if tick.is_multiple_of(3) {
            self.poll_compact(w, cx);
            self.poll_software(w, cx)
        }
        self.poll_bot(tick, w, cx);
        if tick.is_multiple_of(5) && self.page == Page::Board && w.is_visible() {
            self.refresh_meter(w, cx);
        }
        if tick.is_multiple_of(43)
            && self.page == Page::Board
            && w.is_visible()
            && matches!(
                self.prefs.completed_time_format.as_str(),
                "relative" | "hybrid"
            )
        {
            cx.notify();
        }
        if w.is_visible() {
            self.poll_usage(w, cx);
            self.update_quota(false, w, cx)
        }
        if tick.is_multiple_of(if self.panel == Some(Panel::Resources) {
            3
        } else {
            22
        }) && w.is_visible()
        {
            self.sample_usage(w, cx)
        }
    }
}
