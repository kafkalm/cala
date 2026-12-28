//! One idle-sleep assertion for this Core, independent of connected clients.
use crate::App;
use std::sync::Mutex;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub(crate) use macos::watch;

#[derive(Default)]
pub(crate) struct KeepAwake(Mutex<State>);

#[derive(Default)]
struct State {
    enabled: bool,
    remote: bool,
    working: usize,
    #[cfg(target_os = "macos")]
    plugged_in: bool,
    #[cfg(target_os = "macos")]
    assertion: Option<macos::Assertion>,
}

impl State {
    #[cfg(any(target_os = "macos", test))]
    fn needed(&self, plugged_in: bool) -> bool {
        self.enabled && (self.working > 0 || (self.remote && plugged_in))
    }

    fn update(&mut self) {
        #[cfg(target_os = "macos")]
        if self.needed(self.plugged_in) {
            if self.assertion.is_none() {
                self.assertion = macos::Assertion::acquire();
            }
        } else {
            self.assertion = None;
        }
    }
}

impl App {
    pub(crate) fn refresh_keep_awake(&self) -> rusqlite::Result<()> {
        if !cfg!(target_os = "macos") {
            return Ok(());
        }
        let db = self.db.0.lock().unwrap();
        let (enabled, url): (bool, bool) = db.query_row(
            "SELECT keep_awake, remote_url IS NOT NULL FROM pairing_host WHERE singleton=1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let mut state = self.awake.0.lock().unwrap();
        drop(db);
        state.enabled = enabled;
        #[cfg(target_os = "macos")]
        {
            state.plugged_in = macos::plugged_in();
        }
        state.remote =
            url || self.remote.https.lock().unwrap().is_some() || self.remote.relay().is_some();
        state.update();
        Ok(())
    }
}

impl KeepAwake {
    pub(crate) fn status(&self) -> serde_json::Value {
        let state = self.0.lock().unwrap();
        #[cfg(target_os = "macos")]
        let failed = state.assertion.is_none() && state.needed(state.plugged_in);
        #[cfg(not(target_os = "macos"))]
        let failed = false;
        serde_json::json!({"enabled":state.enabled, "failed":failed})
    }

    pub(crate) fn work(&self) -> Work<'_> {
        let mut work = Work {
            owner: self,
            active: false,
        };
        work.set_active(true);
        work
    }
}

// The guard belongs to a running operation, not the lifetime of its Agent process.
pub(crate) struct Work<'a> {
    owner: &'a KeepAwake,
    active: bool,
}

impl Work<'_> {
    pub(crate) fn set_active(&mut self, active: bool) {
        if active == self.active || !cfg!(target_os = "macos") {
            return;
        }
        let mut state = self.owner.0.lock().unwrap();
        self.active = active;
        if active {
            state.working += 1;
        } else {
            state.working -= 1;
        }
        state.update();
    }
}

impl Drop for Work<'_> {
    fn drop(&mut self) {
        self.set_active(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_or_remote_on_external_power_only_while_enabled() {
        // Columns: battery, external power. Rows: local idle, remote idle, local work, remote work.
        for (working, remote, expected) in [
            (0, false, [false, false]),
            (0, true, [false, true]),
            (1, false, [true, true]),
            (20, true, [true, true]),
        ] {
            let mut state = State {
                enabled: true,
                remote,
                working,
                ..Default::default()
            };
            assert_eq!([state.needed(false), state.needed(true)], expected);
            state.enabled = false;
            assert!(!state.needed(false) && !state.needed(true));
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn pausing_one_session_does_not_release_another() {
        let power = KeepAwake::default();
        let mut first = power.work();
        let second = power.work();
        first.set_active(false);
        first.set_active(false);
        assert_eq!(power.0.lock().unwrap().working, 1);
        drop(second);
        assert_eq!(power.0.lock().unwrap().working, 0);
        first.set_active(true);
        drop(first);
        assert_eq!(power.0.lock().unwrap().working, 0);
    }
}
