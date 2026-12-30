use super::*;
impl Cala {
    pub(crate) fn task_action(
        &mut self,
        id: &str,
        action: &str,
        payload: Value,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        self.mutate(
            "POST",
            resource("tasks", id, action),
            payload,
            w,
            cx,
            |a, _, w, cx| {
                a.dismiss(w, cx);
                a.poll_session(w, cx)
            },
        )
    }
    pub(crate) fn review(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let t = self.board.task(id);
        let r = &t["attention"];
        let payload = if !r["id"].is_null() && r.s("kind") != "checking" {
            json!({"review":r["id"],"dismissed":!r.yes("dismissed")})
        } else {
            json!({"completed_event":t["completed_event"]})
        };
        self.task_action(id, "reply-review", payload, w, cx)
    }
    pub(crate) fn mark_read(&mut self, task: Option<&str>, w: &mut Window, cx: &mut Cx) {
        let mut groups = HashMap::<String, serde_json::Map<String, Value>>::new();
        for t in self.board.data["tasks"].items().iter().filter(|t| {
            unread(t)
                && task.map_or_else(
                    || self.board.activity.eligible(t.s("id")),
                    |id| id == t.s("id"),
                )
        }) {
            let id = t.s("id");
            groups
                .entry(owner(id))
                .or_default()
                .insert(forms::native_id(id), t["unread_event"].clone());
        }
        let receipt = task.map(|id| (id.to_owned(), self.board.task(id).n("unread_event")));
        let all = task.is_none();
        if groups.is_empty() || all && self.popup.alerts.reading {
            return;
        }
        if all {
            self.popup.alerts.reading = true;
            cx.notify()
        }
        self.job(
            w,
            cx,
            move |api| {
                for (host, g) in groups {
                    api.request("POST", &routed(&host, "tasks/read"), Value::Object(g))?;
                }
                Ok(())
            },
            move |a, r, w, cx| {
                if all {
                    a.popup.alerts.reading = false
                }
                match r {
                    Ok(()) => a.poll_board(true, w, cx),
                    Err(e) => {
                        if let Some((id, event)) = receipt
                            && let Some(ch) = a.chat_mut(&id)
                        {
                            ch.retry_read(event);
                        }
                        a.error = e.to_string();
                    }
                }
                cx.notify()
            },
        )
    }
}
