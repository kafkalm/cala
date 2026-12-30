//! Keep the native controls, terminal and WebKit surfaces on one binding table.
//! Binding values use the same encoding as desktop/src/shared/shortcuts.ts.
use super::*;
const MAC: bool = cfg!(target_os = "macos");
macro_rules! primary {
    ($tail:literal) => {
        if MAC {
            concat!("Meta", $tail)
        } else {
            concat!("Control", $tail)
        }
    };
}
pub(crate) struct Binding {
    pub id: &'static str,
    pub label: &'static str,
    pub choices: &'static [&'static str],
}
macro_rules! binding {
    ($id:literal,$title:literal,$($value:expr),+)=>{ Binding{id:$id,label:$title,choices:&[$($value,)+ ""]} };
}

pub(crate) const GROUPS: &[(&str, &[Binding])] = &[
    (
        "workspace",
        &[
            binding!("newTopic", "newTopic", primary!("+N"), primary!("+Shift+N")),
            binding!(
                "settings",
                "openSettings",
                primary!("+,"),
                primary!("+Shift+I")
            ),
            binding!(
                "search",
                "shortcutSearch",
                primary!("+K"),
                primary!("+J"),
                primary!("+Shift+P")
            ),
            binding!(
                "bot",
                "shortcutBot",
                primary!("+Shift+K"),
                primary!("+Shift+J"),
                primary!("+Alt+K")
            ),
            binding!(
                "close",
                "shortcutClose",
                primary!("+W"),
                primary!("+Alt+W"),
                "Control+Shift+X"
            ),
        ],
    ),
    (
        "chatSession",
        &[
            binding!(
                "fullscreen",
                "fullscreenSessionShortcut",
                primary!(""),
                "Shift",
                "Alt"
            ),
            Binding {
                id: "send",
                label: "shortcutSend",
                choices: if MAC {
                    &["Enter", "Meta+Enter", "Control+Enter", ""]
                } else {
                    &["Enter", "Control+Enter", ""]
                },
            },
            binding!("dictate", "voiceInput", "Alt+D", "Alt+Shift+D"),
            binding!("external", "shortcutExternal", primary!(""), "Shift", "Alt"),
        ],
    ),
    (
        "tools",
        &[
            binding!(
                "tools",
                "toolsWorkspace",
                primary!("+Shift+B"),
                primary!("+Shift+U")
            ),
            binding!(
                "newTerminal",
                "newTerminal",
                primary!("+T"),
                primary!("+Shift+T")
            ),
            binding!(
                "newBrowserTab",
                "newBrowserTab",
                primary!("+B"),
                primary!("+Alt+T")
            ),
            binding!(
                "terminal",
                "shortcutTerminal",
                "Control+`",
                "Control+Shift+`",
                "Control+Shift+Y"
            ),
            binding!(
                "find",
                "find",
                primary!("+F"),
                primary!("+Alt+F"),
                "Control+Shift+G"
            ),
            binding!(
                "save",
                "shortcutSave",
                primary!("+S"),
                primary!("+Alt+S"),
                primary!("+Shift+S")
            ),
        ],
    ),
    (
        "terminal",
        &[
            binding!(
                "splitRight",
                "splitRight",
                if MAC { "Meta+D" } else { "Control+Alt+D" },
                primary!("+Alt+R")
            ),
            binding!(
                "splitDown",
                "splitDown",
                if MAC {
                    "Meta+Shift+D"
                } else {
                    "Control+Alt+Shift+D"
                },
                primary!("+Alt+B")
            ),
            binding!(
                "nextPane",
                "nextPane",
                primary!("+Alt+ArrowRight"),
                primary!("+Alt+N")
            ),
            binding!(
                "zoomPane",
                "zoomPane",
                primary!("+Shift+Enter"),
                primary!("+Alt+M")
            ),
        ],
    ),
];
pub(crate) fn find(id: &str) -> Option<&'static Binding> {
    GROUPS
        .iter()
        .flat_map(|(_, rows)| *rows)
        .find(|b| b.id == id)
}
pub(crate) fn click(id: &str) -> bool {
    matches!(id, "fullscreen" | "external")
}
pub(crate) fn symbol(binding: &str) -> String {
    if !MAC {
        return binding.replace("Control", "Ctrl");
    }
    binding
        .replace("Meta+Shift", "Shift+Meta")
        .split('+')
        .map(|s| match s {
            "Meta" => "⌘",
            "Control" => "⌃",
            "Shift" => "⇧",
            "Alt" => "⌥",
            _ => s,
        })
        .collect()
}
pub(crate) fn format_key(value: &str) -> String {
    if let Some(key) = value.strip_suffix("+Click") {
        let label = match key {
            "Shift" => "Shift".into(),
            "Alt" if MAC => "Option".into(),
            _ => symbol(key),
        };
        format!("{} + {}", label, tr("leftClick"))
    } else {
        symbol(value)
    }
}
pub(crate) fn display(id: &str, value: &str) -> String {
    if value.is_empty() {
        return tr("none");
    }
    if click(id) {
        format_key(&format!("{value}+Click"))
    } else {
        symbol(value)
    }
}
pub(crate) fn modifiers(m: &Modifiers) -> String {
    [
        (m.platform, "Meta"),
        (m.control, "Control"),
        (m.alt, "Alt"),
        (m.shift, "Shift"),
    ]
    .into_iter()
    .filter_map(|(yes, name)| yes.then_some(name))
    .collect::<Vec<_>>()
    .join("+")
}
pub(crate) fn chord(k: &Keystroke) -> String {
    let mut s = modifiers(&k.modifiers);
    if !s.is_empty() {
        s.push('+')
    }
    s.push_str(match k.key.as_str() {
        "up" => "ArrowUp",
        "down" => "ArrowDown",
        "left" => "ArrowLeft",
        "right" => "ArrowRight",
        "enter" => "Enter",
        "space" => " ",
        "~" => "`",
        key => {
            s.push_str(&key.to_uppercase());
            return s;
        }
    });
    s
}
impl Preferences {
    pub(crate) fn binding<'a>(&'a self, id: &str) -> &'a str {
        if let Some(key) = self.bindings.get(id) {
            return key;
        }
        find(id).map_or("", |row| row.choices[0])
    }
    pub(crate) fn hint(&self, id: &str) -> String {
        symbol(self.binding(id))
    }
    pub(crate) fn clicked(&self, id: &str, m: &Modifiers) -> bool {
        let binding = self.binding(id);
        !binding.is_empty() && modifiers(m) == binding
    }
    pub(crate) fn matches_key(&self, id: &str, key: &str) -> bool {
        let binding = self.binding(id);
        if binding.is_empty() {
            return false;
        }
        if key == binding {
            return true;
        }
        // Never make Ctrl+D / Ctrl+T aliases - these belong to the shell.
        MAC && !self.bindings.contains_key(id)
            && !matches!(
                id,
                "splitRight"
                    | "splitDown"
                    | "nextPane"
                    | "zoomPane"
                    | "tools"
                    | "terminal"
                    | "newTerminal"
                    | "newBrowserTab"
            )
            && key.starts_with("Control+")
            && binding.starts_with("Meta+")
            && key[8..] == binding[5..]
            && !GROUPS
                .iter()
                .flat_map(|(_, group)| *group)
                .any(|b| self.binding(b.id) == key)
    }
    pub(crate) fn search_key(&self, id: &str, key: &str) -> bool {
        if key.is_empty() {
            return true;
        }
        let binding = self.binding(id);
        if binding.is_empty() {
            return false;
        }
        if let Some(modifier) = key.strip_suffix("+Click") {
            return click(id) && modifier == binding;
        }
        if !key.contains('+') {
            return binding.split('+').any(|part| part == key);
        }
        !click(id) && self.matches_key(id, key)
    }
}
impl Cala {
    // X11 coalesces synthetic releases but GPUI 0.3 always reports is_held=false.
    // Remember actions at the window level: splitting or closing moves focus.
    pub(super) fn first_press(&mut self, event: &KeyDownEvent) -> bool {
        !event.is_held && (MAC || self.held_actions.insert(event.keystroke.key.clone()))
    }
    pub(super) fn repeated_tool_key(&mut self, event: &KeyDownEvent) -> bool {
        // Modifiers may be released before the action key. Do not send
        // the remaining repeats (e.g. Ctrl+D or d) into the newly focused pane.
        if self.held_actions.contains(&event.keystroke.key) {
            return true;
        }
        if (MAC && !event.is_held) || !event.keystroke.modifiers.modified() {
            return false;
        }
        let key = chord(&event.keystroke);
        ["close", "terminal", "tools", "newTerminal", "newBrowserTab"]
            .iter()
            .any(|id| self.prefs.matches_key(id, &key))
            && !self.first_press(event)
    }
    pub(crate) fn send_bound(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Cx) -> bool {
        if k.key != "enter" || self.panel.is_some() || !self.prefs.matches_key("send", &chord(k)) {
            return false;
        }
        let active = |input: &Entity<TextareaState>| {
            input.focus_handle(cx).is_focused(w) && !input.read(cx).is_composing()
        };
        if self.bot && self.assistant.draft.as_ref().is_some_and(active) {
            self.send_bot(w, cx)
        } else if let Some(ch) = &self.chat {
            if ch.side_input.as_ref().is_some_and(active) {
                self.ask_side("", w, cx)
            } else if active(&ch.input) {
                self.send_chat(w, cx)
            } else {
                return false;
            }
        } else {
            return false;
        }
        true
    }
    pub(crate) fn handle_binding(&mut self, key: &str, w: &mut Window, cx: &mut Cx) -> bool {
        let pressed = |id| self.prefs.matches_key(id, key);
        if pressed("close") {
            if self.panel == Some(Panel::Search) {
                self.back(w, cx)
            } else if self.panel.is_some() {
                return true;
            } else if self.bot_has_focus(w, cx) {
                self.close_bot(w, cx)
            } else if self.tools_visible() && self.desk().selected().is_some() {
                self.close_tool(w, cx)
            } else if self.bot || self.chat.is_some() || self.tools_visible() {
                self.back(w, cx)
            }
        } else if !self.sync.connected
            || matches!(self.page, Page::Setup(_))
            || self.panel.is_some()
        {
            return false;
        } else if pressed("find") && self.bot_has_focus(w, cx) {
            self.bot_search(w, cx)
        } else if pressed("find")
            && !self.global_tools
            && self.chat.is_some()
            && self.panel.is_none()
        {
            self.toggle_find(true, w, cx)
        } else if pressed("save") && !self.global_tools && self.chat.is_some() {
            self.save_file(w, cx)
        } else if pressed("bot") {
            self.bot_shortcut(w, cx)
        } else if pressed("search") {
            self.show(Panel::Search, w, cx)
        } else if pressed("settings") {
            self.go(Page::Settings(0), w, cx)
        } else if pressed("newTopic") {
            self.new_topic(None, w, cx)
        } else if pressed("newTerminal") {
            self.add_terminal(w, cx)
        } else if pressed("tools") {
            self.toggle_tools(w, cx)
        } else if pressed("newBrowserTab") {
            self.add_browser("", w, cx)
        } else if pressed("terminal") {
            self.toggle_terminal(w, cx)
        } else {
            return false;
        }
        true
    }
    pub(crate) fn shortcuts(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Cx) {
        let k = &e.keystroke;
        let cmd = if MAC {
            k.modifiers.platform
        } else {
            k.modifiers.control
        };
        match k.key.as_str() {
            "escape" => self.back(w, cx),
            "enter" if self.panel == Some(Panel::Pair) && self.pair_confirming() => {
                self.pair_submit(w, cx)
            }
            "enter"
                if self.panel == Some(Panel::Form)
                    && k.modifiers == Modifiers::secondary_key(cx) =>
            {
                self.submit_form(w, cx)
            }
            "q" if cmd => {
                self.request_exit(application::Exit::Quit, w, cx);
            }
            "l" if cmd
                && self.panel.is_none()
                && self.tools_visible()
                && self.current_browser().is_some() =>
            {
                self.surface_key("Meta+L", w, cx)
            }
            "c" if cmd && self.panel == Some(Panel::Lightbox) => self.copy_photo(cx),
            key if self.panel == Some(Panel::Lightbox) && self.zoom_key(key, w, cx) => (),
            _ if !k.modifiers.modified() || !self.handle_binding(&chord(k), w, cx) => return,
            _ => (),
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn bindings_and_aliases() {
        let mut p = Preferences::default();
        let mut ids = HashSet::new();
        for b in GROUPS.iter().flat_map(|(_, g)| *g) {
            assert!(ids.insert(b.id));
            for value in b.choices {
                p.bindings.insert(b.id.into(), value.to_string());
                assert_eq!(p.matches_key(b.id, value), !value.is_empty());
                assert_eq!(
                    p.search_key(b.id, &format!("{value}+Click")),
                    click(b.id) && !value.is_empty()
                );
            }
            p.bindings.remove(b.id);
        }
        assert_eq!(ids.len(), 19);
        assert!(p.matches_key("newTopic", "Control+N"));
        assert!(!p.matches_key("splitRight", "Control+D"));
        if MAC {
            assert!(!p.matches_key("newTerminal", "Control+T"))
        }
        p.bindings
            .insert("newTopic".into(), primary!("+Shift+N").to_string());
        assert!(!p.matches_key("newTopic", "Control+N"));
        assert!(p.search_key("newTopic", "Shift"));
        assert!(!p.search_key("newTopic", "N+Click"));
    }
}
