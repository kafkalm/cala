//! A compositor owns global accelerators on Wayland. Keep the local
//! shortcut available while permission is pending or unavailable.
use super::*;
use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut, Shortcut};
use futures_util::StreamExt;

fn trigger(binding: &str) -> Option<&'static str> {
    match binding {
        "Control+Shift+K" => Some("CTRL+SHIFT+k"),
        "Control+Shift+J" => Some("CTRL+SHIFT+j"),
        "Control+Alt+K" => Some("CTRL+ALT+k"),
        _ => None,
    }
}

impl Cala {
    pub(super) fn bind_portal(&mut self, cx: &mut Cx) {
        let key = self.prefs.binding("bot");
        if self.portal_key.as_ref().is_some_and(|(old, _)| old == key) {
            return;
        }
        self.portal_key = None;
        self.shortcut_conflict = false;
        if std::env::var("CALA_GLOBAL_SHORTCUTS").as_deref() == Ok("0") || key.is_empty() {
            return;
        }
        self.shortcut_conflict = true;
        let Some(preferred) = trigger(key) else {
            return;
        };
        let shortcut = NewShortcut::new("bot", tr("shortcutBot")).preferred_trigger(preferred);
        let task = cx.spawn(async move |weak, cx| {
            let _ = listen(shortcut, &weak, cx).await;
            let _ = weak.update(cx, |app, cx| {
                app.shortcut_conflict = true;
                cx.notify();
            });
        });
        self.portal_key = Some((key.to_owned(), task));
    }
}

async fn listen(
    shortcut: NewShortcut,
    app: &WeakEntity<Cala>,
    cx: &mut AsyncApp,
) -> anyhow::Result<()> {
    // One private connection per registration. Cancelling the task also
    // releases the old session and any in-flight permission request.
    let connection = ashpd::zbus::Connection::session().await?;
    let portal = GlobalShortcuts::with_connection(connection).await?;
    let session = portal.create_session(Default::default()).await?;
    // The portal signal can be broadcast. Match the object path as well as
    // the shortcut id, including when switching bindings mid-session.
    let path = serde_json::to_value(&session)?;
    let mut closed = session.receive_closed().await?;
    let mut pressed = portal.receive_activated().await?;
    let mut changed = portal.receive_shortcuts_changed().await?;
    let registration = portal
        .bind_shortcuts(&session, &[shortcut], None, Default::default())
        .await?
        .response()?;
    let sync = |shortcuts: &[Shortcut], cx: &mut AsyncApp| {
        let bound = shortcuts
            .iter()
            .any(|s| s.id() == "bot" && !s.trigger_description().is_empty());
        let _ = app.update(cx, |app, cx| {
            app.shortcut_conflict = !bound;
            cx.notify();
        });
        bound
    };
    let mut active = sync(registration.shortcuts(), cx);
    loop {
        tokio::select! {
            event = pressed.next() => {
                let Some(event) = event else { break };
                if active && event.shortcut_id() == "bot" && path == event.session_handle().as_str() {
                    cx.update(|cx| invoke(Command::Bot, cx));
                }
            },
            event = changed.next() => {
                let Some(event) = event else { break };
                if path == event.session_handle().as_str() {
                    active = sync(event.shortcuts(), cx);
                }
            },
            _ = closed.next() => break,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_bot_binding_has_a_portal_trigger() {
        let keys = super::shortcuts::find("bot").unwrap().choices;
        // The last menu choice deliberately turns the shortcut off.
        assert_eq!(
            keys.iter().copied().map(super::trigger).collect::<Vec<_>>(),
            [
                Some("CTRL+SHIFT+k"),
                Some("CTRL+SHIFT+j"),
                Some("CTRL+ALT+k"),
                None,
            ]
        );
        assert_eq!(keys.last(), Some(&""));
    }
}
