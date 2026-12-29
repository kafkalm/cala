//! A display can wake before the login screen is dismissed.
#[derive(Default, Clone, Copy)]
struct Display {
    locked: bool,
    asleep: bool,
    previous_motion: bool,
}

impl Display {
    fn paused(self) -> bool {
        self.locked || self.asleep
    }

    fn update(&mut self, event: &str, reduced: bool) -> Option<bool> {
        let previous = self.paused();
        match event {
            "display:lock" => self.locked = true,
            "display:unlock" => self.locked = false,
            "display:sleep" => self.asleep = true,
            "display:wake" => self.asleep = false,
            _ => return None,
        }
        if self.paused() == previous {
            return None;
        }
        if self.paused() {
            self.previous_motion = reduced;
        }
        Some(self.paused() || self.previous_motion)
    }
}

#[cfg(target_os = "macos")]
impl gpui::Global for Display {}

#[cfg(target_os = "macos")]
pub(crate) fn paused(cx: &gpui::App) -> bool {
    cx.try_global::<Display>().is_some_and(|d| d.paused())
}

#[cfg(target_os = "macos")]
pub(super) fn change(event: &str, cx: &mut gpui::App) {
    let mut display = cx.try_global::<Display>().copied().unwrap_or_default();
    let motion = display.update(event, cx.reduce_motion());
    cx.set_global(display);
    if let Some(reduced) = motion {
        cx.set_reduce_motion(reduced);
        cx.refresh_windows();
    }
}

#[test]
fn waking_a_locked_mac_does_not_restart_polls_or_motion() {
    let mut d = Display::default();
    assert_eq!(d.update("display:sleep", false), Some(true));
    assert_eq!(d.update("display:wake", true), Some(false));
    assert_eq!(d.update("display:lock", false), Some(true));
    assert_eq!(d.update("display:sleep", true), None);
    assert_eq!(d.update("display:wake", true), None);
    assert!(d.paused());
    assert_eq!(d.update("display:unlock", true), Some(false));
    assert!(!d.paused());
    // Do not disable the user’s own Reduce Motion preference.
    assert_eq!(d.update("display:lock", true), Some(true));
    assert_eq!(d.update("display:unlock", true), Some(true));
}
