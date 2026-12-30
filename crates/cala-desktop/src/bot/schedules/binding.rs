//! The owner controls lifetime. Only the execution target can be allocated on first run.
use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Owner {
    Project,
    Topic,
    Session,
}

pub(super) struct Binding {
    owner: Owner,
    topic: String,
    session: String,
    fresh: bool,
    agent: String,
}

impl Binding {
    pub(super) fn initial(item: &Value, topic: Option<&str>, task: &str) -> Self {
        let owner = if !task.is_empty() {
            Owner::Session
        } else if topic.is_some() || item.s("owner") == "topic" {
            Owner::Topic
        } else {
            Owner::Project
        };
        Self {
            owner,
            topic: topic
                .unwrap_or_else(|| first(item.s("topic"), item.s("target_topic")))
                .into(),
            session: first(task, item.s("target_task")).into(),
            fresh: owner != Owner::Session && item.s("execution") != "continue_session",
            agent: item["choice"].s("agent").into(),
        }
    }
    fn change_owner(&mut self, owner: Owner) {
        if owner == self.owner {
            return;
        }
        self.owner = owner;
        self.topic.clear();
        self.session.clear();
        if owner == Owner::Session {
            self.fresh = false;
        }
    }
    pub(super) fn select(&mut self, key: Filter, id: &str) {
        match key {
            Filter::PlanTopic => {
                if self.topic != id {
                    self.session.clear();
                    self.topic = id.into()
                }
            }
            Filter::PlanSession => self.session = id.into(),
            Filter::PlanAgent => self.agent = id.into(),
            _ => {}
        }
    }
    fn new_agent(&self) -> bool {
        self.owner != Owner::Session && (self.fresh || self.session.is_empty())
    }
    pub(super) fn apply(&self, body: &mut Value, item: &Value, project: &str) -> Option<()> {
        if project.is_empty() {
            return None;
        }
        body["project"] = json!(project);
        body["owner"] = json!(match self.owner {
            Owner::Project => "project",
            Owner::Topic => {
                if self.topic.is_empty() {
                    return None;
                }
                body["topic"] = json!(self.topic);
                "topic"
            }
            Owner::Session => {
                if self.session.is_empty() {
                    return None;
                }
                body["task"] = json!(self.session);
                "session"
            }
        });
        body["execution"] = json!(if self.fresh {
            "new_session"
        } else {
            "continue_session"
        });
        let target = if self.fresh && self.owner == Owner::Project {
            Some(("target_topic", &self.topic))
        } else if !self.fresh && self.owner != Owner::Session {
            Some(("target_task", &self.session))
        } else {
            None
        };
        if let Some((key, id)) = target
            && (item.s(key) != id
                || item["owner"] != body["owner"]
                || item["execution"] != body["execution"]
                || body["topic"] != item["topic"])
        {
            body[key] = json!((!id.is_empty()).then_some(id));
        }
        if self.new_agent() && self.agent != item["choice"].s("agent") {
            body["agent"] = json!((!self.agent.is_empty()).then_some(&self.agent));
            for k in ["model", "provider_id", "service_tier", "reasoning_effort"] {
                body[k] = Value::Null
            }
        }
        Some(())
    }
}

impl Cala {
    pub(super) fn plan_binding(&self, edit: &Editor, b: &Binding, locked: bool, cx: &Cx) -> Div {
        let c = self.colors;
        let line = |name: String, field: Div| {
            row()
                .gap(px(6.))
                .child(label(name, ty::CONTROL, c.sub).w(px(76.)).flex_none())
                .child(field.flex_1())
        };
        let segmented = |opts: &[(&'static str, bool)]| {
            let mut bar = row().rounded(px(9.)).bg(c.weak).p(px(3.));
            for &(key, on) in opts {
                bar = bar.child(
                    action(key, cx, move |a, _, cx| {
                        if locked || on {
                            return;
                        }
                        if let Some(b) = a
                            .assistant
                            .schedules
                            .editing
                            .as_mut()
                            .and_then(|e| e.binding.as_mut())
                        {
                            match key {
                                "project" => b.change_owner(Owner::Project),
                                "topics" => b.change_owner(Owner::Topic),
                                "planSession" => b.change_owner(Owner::Session),
                                _ => {
                                    b.fresh = key == "planNewSession";
                                    b.session.clear();
                                    if b.owner == Owner::Project {
                                        b.topic.clear()
                                    }
                                }
                            }
                            cx.notify()
                        }
                    })
                    .aria_label(tr(key))
                    .flex_1()
                    .justify_center()
                    .rounded(px(7.))
                    .h(px(29.))
                    .when(on, |v| v.bg(c.card).shadow_sm())
                    .when(locked && !on, |v| v.opacity(0.45).tab_stop(false))
                    .child(label(
                        tr(key),
                        ty::CONTROL_ACTION,
                        if on { c.text } else { c.sub },
                    )),
                );
            }
            bar
        };
        let pick = |key, mut items: Vec<(String, String)>, value: &str, placeholder: &str| {
            if !value.is_empty() && !items.iter().any(|(id, _)| id == value) {
                items.push((value.to_owned(), tr("planUnavailable")));
            }
            items.insert(0, (String::new(), placeholder.to_string()));
            if locked && key != Filter::PlanAgent {
                return row().h(px(32.)).child(label(
                    items.iter().find(|(id, _)| id == value).unwrap().1.clone(),
                    ty::BODY,
                    c.sub,
                ));
            }
            row().child(
                self.bot_choice(key, items, value, cx)
                    .flex_1()
                    .max_w_full()
                    .h(px(32.))
                    .justify_between()
                    .bg(c.card)
                    .border_1()
                    .border_color(c.seam),
            )
        };
        let mut panel = col().gap(px(8.)).child(line(
            tr("planOwner"),
            segmented(&[
                ("project", b.owner == Owner::Project),
                ("topics", b.owner == Owner::Topic),
                ("planSession", b.owner == Owner::Session),
            ]),
        ));
        let topics = || {
            self.board.data["topics"]
                .items()
                .iter()
                .filter(|t| t.s("project_id") == edit.project && t.s("status") != "archived")
                .map(|v| (v.s("id").to_owned(), title(v).to_owned()))
                .collect::<Vec<_>>()
        };
        if b.owner == Owner::Topic {
            panel = panel.child(line(
                tr("topics"),
                pick(
                    Filter::PlanTopic,
                    topics(),
                    &b.topic,
                    &tr("planChooseTopic"),
                ),
            ))
        }
        if b.owner != Owner::Session {
            panel = panel.child(line(
                tr("planExecution"),
                segmented(&[("planNewSession", b.fresh), ("planContinue", !b.fresh)]),
            ));
        }
        if b.owner == Owner::Project && b.fresh {
            panel = panel.child(line(
                tr("topics"),
                pick(Filter::PlanTopic, topics(), &b.topic, &tr("planFirst")),
            ))
        }
        if !b.fresh && (b.owner != Owner::Topic || !b.topic.is_empty()) {
            let items = self.board.data["tasks"]
                .items()
                .iter()
                .filter_map(|t| {
                    let topic = self.board.topic(t.s("topic_id"));
                    if topic.s("project_id") != edit.project
                        || topic.s("status") == "archived"
                        || t.s("race_state") == "inactive"
                        || b.owner == Owner::Topic && topic.s("id") != b.topic
                    {
                        return None;
                    }
                    let text = if b.owner == Owner::Topic {
                        title(t).to_owned()
                    } else {
                        format!("{} / {}", title(topic), title(t))
                    };
                    Some((t.s("id").to_owned(), text))
                })
                .collect();
            panel = panel.child(line(
                tr("planSession"),
                pick(
                    Filter::PlanSession,
                    items,
                    &b.session,
                    &tr(if b.owner == Owner::Session {
                        "schedulePick"
                    } else {
                        "planFirst"
                    }),
                ),
            ))
        }
        if b.new_agent() {
            let agents = self.data("schedule-agents")["agents"]
                .items()
                .iter()
                .filter(|v| v.yes("installed"))
                .map(|a| (a.s("id").to_string(), agent_name(a.s("id")).to_string()))
                .collect();
            panel = panel.child(line(
                "Agent".into(),
                pick(Filter::PlanAgent, agents, &b.agent, &tr("planDefault")),
            ));
        }
        if b.owner != Owner::Session {
            let first = match (b.owner, b.fresh, b.topic.is_empty(), b.session.is_empty()) {
                (Owner::Project, true, true, _) | (Owner::Project, false, _, true) => "planBoth",
                (_, false, _, false) => "planContinue",
                _ => "planNewSession",
            };
            let next = if b.fresh {
                "planSameTopic"
            } else {
                "planSameSession"
            };
            panel = panel.child(prose_preview(
                format!(
                    "{}  {}   →   {}  {}",
                    tr("planInitial"),
                    tr(first),
                    tr("planLater"),
                    tr(next)
                ),
                c,
            ));
        }
        panel
    }
}
fn prose_preview(text: String, c: Colors) -> Div {
    div()
        .rounded(px(8.))
        .px(px(8.))
        .py(px(7.))
        .bg(c.accent.opacity(0.08))
        .text_size(ty::CONTROL.size())
        .text_color(c.accent)
        .child(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;

    fn body(binding: &Binding, old: &Value) -> Option<Value> {
        let mut value = json!({});
        binding.apply(&mut value, old, "p")?;
        Some(value)
    }

    #[test]
    fn owner_limits_execution_and_targets() {
        let mut b = Binding::initial(&Value::Null, None, "");
        let current = body(&b, &Value::Null).unwrap();
        assert_eq!(current["execution"], "new_session");
        assert!(current["target_topic"].is_null());
        b.change_owner(Owner::Topic);
        assert!(body(&b, &Value::Null).is_none());
        b.select(Filter::PlanTopic, "o");
        b.fresh = false;
        b.select(Filter::PlanSession, "t");
        let current = body(&b, &Value::Null).unwrap();
        assert_eq!(current["owner"], "topic");
        assert_eq!(current["target_task"], "t");
        b.select(Filter::PlanTopic, "other");
        assert!(body(&b, &Value::Null).unwrap()["target_task"].is_null());
        b.change_owner(Owner::Session);
        assert!(body(&b, &Value::Null).is_none());
        b.select(Filter::PlanSession, "s");
        assert_eq!(
            body(&b, &Value::Null).unwrap(),
            json!({"owner":"session","task":"s","project":"p","execution":"continue_session"})
        );
    }

    #[test]
    fn editing_timing_keeps_first_run_binding() {
        for old in [
            json!({"owner":"project","execution":"new_session","target_topic":"o"}),
            json!({"owner":"project","execution":"continue_session","target_task":"s"}),
            json!({"owner":"topic","topic":"o","execution":"continue_session","target_task":"s"}),
        ] {
            let b = Binding::initial(&old, None, "");
            let patch = body(&b, &old).unwrap();
            assert!(patch.get("target_task").is_none());
            assert!(patch.get("target_topic").is_none());
        }
    }
}
