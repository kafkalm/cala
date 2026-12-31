//! Freeze the destination and draft for a Bot send, including explicit retries.
use super::{native_id, zone};
use crate::{
    Cala, Cx,
    api::{Fields, owner, routed},
    ui::{first, tr},
};
use gpui::Window;
use serde_json::{Value, json};

// Drafts are shared on a device, but identical text in a different project or
// session must neither replay the original post nor be cleared by its receipt.
#[derive(PartialEq)]
struct DraftTarget {
    space: String,
    project: String,
    task: Option<String>,
    quote: Value,
}
pub(super) struct BotPost {
    host: String,
    body: Value,
    draft: Option<DraftTarget>,
}
impl BotPost {
    fn matches(&self, text: &str, target: &DraftTarget) -> bool {
        self.draft.as_ref() == Some(target) && self.body.s("text") == text
    }
}

impl Cala {
    fn bot_draft_target(&self) -> DraftTarget {
        DraftTarget {
            space: self.prefs.space.clone(),
            project: self.prefs.project.clone(),
            task: self.chat.as_ref().map(|chat| chat.id.clone()),
            quote: self.assistant.quote.clone(),
        }
    }
    pub(crate) fn send_bot(&mut self, w: &mut Window, cx: &mut Cx) {
        let bot = &self.assistant;
        let Some(input) = &bot.draft else { return };
        if !self.bot || bot.sending || input.read(cx).is_composing() {
            return;
        }
        let text = input.read(cx).value().to_string();
        if text.trim().is_empty() {
            return;
        }
        if let Some(post) = &bot.failed
            && post.matches(&text, &self.bot_draft_target())
        {
            self.retry_bot(w, cx);
            return;
        }
        self.submit_bot(&text, bot.quote.clone(), false, true, w, cx)
    }
    pub(crate) fn submit_bot(
        &mut self,
        text: &str,
        quote: Value,
        voice: bool,
        clear: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if self.assistant.sending || text.trim().is_empty() {
            return;
        }
        let flow = quote.s("flow");
        let reference = quote.s("reference");
        let project = &self.prefs.project;
        let host = owner(first(flow, first(reference, project)));
        let mut body = json!({"id":uuid::Uuid::new_v4().to_string(),"text":text,"voice":voice,"home":flow.is_empty(),"zone":zone()});
        if let Some(selection) = self.data("bot-agent")["selection"].as_object() {
            body.as_object_mut().unwrap().extend(selection.clone());
        } else {
            body["agent"] = json!("codex")
        }
        if flow.is_empty() {
            body["space"] = json!(self.prefs.space);
            if !project.is_empty() {
                body["project"] = json!(native_id(project));
                let project_host = owner(project);
                if project_host != host {
                    body["host"] = json!(first(&project_host, &self.assistant.feed.home));
                }
            }
        } else {
            body["flow"] = json!(native_id(flow))
        }
        if !reference.is_empty() {
            body["reference"] = json!(native_id(reference))
        }
        if !quote.s("appendTo").is_empty() {
            body["appendTo"] = json!(native_id(quote.s("appendTo")))
        }
        if quote["retryOf"].is_number() {
            body["retryOf"] = quote["retryOf"].clone()
        }
        body["client"] = self.bot_context();
        let draft = clear.then(|| self.bot_draft_target());
        self.post_bot(BotPost { host, body, draft }, w, cx);
    }
    fn post_bot(&mut self, post: BotPost, w: &mut Window, cx: &mut Cx) {
        if self.assistant.sending {
            return;
        }
        if self.assistant.feed.offline(&post.host) {
            self.assistant.error = tr("deviceOffline");
            self.assistant.failed = Some(post);
            cx.notify();
            return;
        }
        self.assistant.failed = None;
        self.assistant.error.clear();
        self.assistant.sending = true;
        let route = routed(&post.host, "bot/send");
        let key = post.body.s("id").to_owned();
        let payload = post.body.clone();
        let draft_host = post
            .draft
            .as_ref()
            .map(|target| owner(&target.project))
            .unwrap_or_else(|| self.assistant.agent_host.clone());
        self.job(
            w,
            cx,
            move |api| api.send("POST", &route, payload, Some(&key)),
            move |a, res, w, cx| {
                a.assistant.sending = false;
                match res {
                    Ok(_) => {
                        let current = post
                            .draft
                            .as_ref()
                            .is_none_or(|target| *target == a.bot_draft_target());
                        if let Some(target) = &post.draft {
                            let bot = &mut a.assistant;
                            let draft = if bot.agent_host == draft_host {
                                bot.draft
                                    .as_ref()
                                    .filter(|_| current)
                                    .map(|input| (input, &mut bot.quote))
                            } else {
                                bot.host_drafts
                                    .get_mut(&draft_host)
                                    .map(|(input, quote)| (&*input, quote))
                            };
                            if let Some((input, quote)) = draft
                                && *quote == target.quote
                                && input.read(cx).value() == post.body.s("text")
                            {
                                input.update(cx, |s, cx| s.set_value("", w, cx));
                                *quote = Value::Null;
                            }
                        }
                        a.wake_bot_client(post.host, w, cx);
                        a.refresh_bot(w, cx);
                        if current && a.bot && a.assistant.agent_host == draft_host {
                            a.bot_latest(w, cx);
                            a.focus_bot(w, cx)
                        }
                    }
                    Err(e) => {
                        a.assistant.failed = Some(post);
                        a.assistant.error = e.to_string();
                    }
                }
                cx.notify()
            },
        );
        cx.notify();
    }
    pub(super) fn retry_bot(&mut self, w: &mut Window, cx: &mut Cx) {
        self.assistant.error.clear();
        if let Some(post) = self.assistant.failed.take() {
            self.post_bot(post, w, cx)
        } else {
            self.refresh_bot(w, cx);
            self.refresh_bot_panel(true, w, cx)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bot_retry_belongs_to_the_original_draft() {
        let target = || DraftTarget {
            space: "personal".into(),
            project: "a".into(),
            task: Some("session".into()),
            quote: json!({"flow":"job"}),
        };
        let mut post = BotPost {
            host: String::new(),
            body: json!({"id":"first", "text":"hello"}),
            draft: Some(target()),
        };
        assert!(post.matches("hello", &target()));
        assert!(!post.matches("edited", &target()));
        for other in [
            DraftTarget {
                project: "b".into(),
                ..target()
            },
            DraftTarget {
                space: "team".into(),
                ..target()
            },
            DraftTarget {
                task: None,
                ..target()
            },
            DraftTarget {
                quote: json!({"flow":"other"}),
                ..target()
            },
        ] {
            assert!(!post.matches("hello", &other));
        }
        // An overview action or voice request does not own the text field.
        post.draft = None;
        assert!(!post.matches("hello", &target()));
    }
}
