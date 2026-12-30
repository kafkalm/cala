//! Window callback cadence only. A callback is not proof that Metal has presented.
use gpui::*;
use gpui_component::Root;
use std::time::Instant;
use tokio::sync::oneshot::Sender;

#[derive(serde::Serialize)]
pub struct Observation {
    pub intervals: Vec<f64>,
    active: bool,
    visible: bool,
}
struct Trace {
    operation: String,
    count: usize,
    last: Option<Instant>,
    log: Observation,
    done: Sender<Observation>,
}
pub fn start(w: &Window, operation: String, count: usize, done: Sender<Observation>) {
    let log = Observation {
        intervals: Vec::with_capacity(count),
        active: true,
        visible: true,
    };
    let trace = Trace {
        operation,
        count,
        last: None,
        log,
        done,
    };
    w.on_next_frame(move |w, cx| trace.tick(w, cx))
}
impl Trace {
    fn tick(mut self, w: &mut Window, cx: &mut App) {
        if self.operation == "board" {
            let root = w.root::<Root>().flatten().unwrap();
            if cala_desktop::workspace_state(root.read(cx), cx)["connected"] != true {
                w.on_next_frame(move |w, cx| self.tick(w, cx));
                return;
            }
        }
        let now = Instant::now();
        self.log.active &= w.is_window_active();
        self.log.visible &= w.is_visible();
        if let Some(last) = self.last.replace(now) {
            self.log.intervals.push((now - last).as_secs_f64() * 1000.);
        }
        if self.log.intervals.len() == self.count {
            let _ = self.done.send(self.log);
            return;
        }
        match self.operation.as_str() {
            "idle" | "board" => (),
            "up" | "down" => {
                let delta = if self.operation == "up" { 86. } else { -86. };
                w.dispatch_event(
                    PlatformInput::Scroll(ScrollEvent {
                        position: point(px(1180.), px(436.)),
                        delta: ScrollDelta::Pixels(point(px(0.), px(delta))),
                        ..Default::default()
                    }),
                    cx,
                );
            }
            "typing" => {
                let chars = ['核', '对', '第', '7', '行', 'C', 'a', 'l', 'a'];
                let value = chars[self.log.intervals.len() % chars.len()].to_string();
                let mut key = Keystroke::parse_with_os("a", cx.platform_info().os).unwrap();
                key.key_char = Some(value);
                if !w.dispatch_keystroke(key, cx) {
                    let _ = self.done.send(self.log);
                    return;
                }
            }
            _ => panic!("unknown trace"),
        }
        w.on_next_frame(move |w, cx| self.tick(w, cx))
    }
}
