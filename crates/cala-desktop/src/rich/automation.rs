use super::*;
use transcript::{Message, Role};

const PREFIX: &str = "\u{e200}genui\u{e202}";

pub(super) fn reference(line: &str) -> Option<(Embed, String)> {
    let raw = line.trim();
    if !raw.is_empty() && PREFIX.starts_with(raw) {
        return Some((Embed::PartialCard, String::new()));
    }
    let body = raw.strip_prefix(PREFIX)?;
    if !body.contains('\u{e201}') {
        return Some((Embed::PartialCard, String::new()));
    }
    let data: Value = serde_json::from_str(body.strip_suffix('\u{e201}')?).ok()?;
    let id = data["display_automation"].s("id");
    if id.is_empty() && matches!(data["list_automations"], Value::Null | Value::Bool(false)) {
        return None;
    }
    Some((Embed::Automation(id.into()), String::new()))
}
impl Message {
    pub(super) fn automation_title(&self, id: &str) -> String {
        self.automation_titles
            .as_ref()
            .and_then(|titles| titles.get(id))
            .filter(|s| !s.is_empty())
            .cloned()
            .unwrap_or_else(|| tr("botSchedules"))
    }
    // Only replace entire paragraph lines. Leave fenced examples, indentation,
    // unrelated Markdown and original line endings untouched.
    fn answer(&self, preview: bool) -> std::borrow::Cow<'_, str> {
        if self.role != Role::Agent
            || !(self.text.contains('\u{e200}') || preview && self.text.contains("visualize"))
        {
            return (&self.text[..]).into();
        }
        let mut out = String::new();
        let mut start = 0;
        for block in special(&self.text) {
            let title = match block.source {
                Embed::Automation(id) => self.automation_title(&id),
                Embed::PartialCard => String::new(),
                Embed::Html { .. } | Embed::Ref { .. } if preview => block.title,
                _ => continue,
            };
            out.push_str(&self.text[start..block.span.start]);
            out.push_str(&title);
            start = block.span.start + self.text[block.span].trim_end_matches(['\r', '\n']).len();
        }
        if start == 0 {
            return (&self.text[..]).into();
        }
        out.push_str(&self.text[start..]);
        out.into()
    }
    pub(crate) fn answer_preview(&self) -> std::borrow::Cow<'_, str> {
        self.answer(true)
    }
    pub(crate) fn copy_text(&self, w: &mut Window, cx: &mut App) -> SharedString {
        if self.event <= 0 {
            return self.answer(false).into_owned().into();
        }
        let locale = if self.automation_titles.is_some() {
            tr("botSchedules")
        } else {
            String::new()
        };
        let key = format!(
            "copy-body-{}-{}-{}-{locale}",
            self.event,
            self.source,
            self.text.len()
        );
        w.use_keyed_state(key, cx, |_, _| {
            SharedString::from(self.answer(false).into_owned())
        })
        .read(cx)
        .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn copy_only_standalone_cards() {
        let card = format!(
            "{PREFIX}{}\u{e201}",
            r#"{"display_automation":{"id":"daily"}}"#
        );
        let text = format!("**A**\n{card}\n\n```\n{card}\n```\n\n{PREFIX}{{");
        let mut m = Message::side(0, Role::Agent, &text, "");
        m.automation_titles = Some(Arc::new(HashMap::from([(
            "daily".into(),
            "Morning".into(),
        )])));
        assert_eq!(
            m.answer(false),
            format!("**A**\nMorning\n\n```\n{card}\n```\n\n")
        );
        m.role = Role::User;
        assert_eq!(m.answer(false), text);
    }
}
