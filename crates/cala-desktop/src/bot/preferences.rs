use super::*;
use gpui_component::label::Label;

#[derive(Default)]
pub(super) struct Settings {
    editing: Option<String>,
    edit: Option<Entity<TextareaState>>,
}
impl Cala {
    pub(crate) fn load_bot_agent(&mut self, w: &mut Window, cx: &mut Cx) {
        let host = owner(&self.prefs.project);
        self.switch_bot_draft(&host, w, cx);
        if host != self.assistant.agent_host {
            self.queries.remove("bot-agent");
            self.assistant.agent_host = host.clone()
        }
        self.load("bot-agent", &routed(&host, "bot/agent"), w, cx)
    }
    fn edit_bot_agent(&mut self, w: &mut Window, cx: &mut Cx) {
        let mut form = forms::Form::default();
        form.kind = forms::Kind::BotAgent;
        form.host = self.assistant.agent_host.clone();
        form.project = self.prefs.project.clone();
        let value = &self.data("bot-agent")["selection"];
        form.choices = vec![if value.is_null() {
            json!({"agent":"codex"})
        } else {
            value.clone()
        }];
        self.form = form;
        self.show(Panel::Form, w, cx);
        self.load_pickable_agents(w, cx);
        if !self.form.host.is_empty() {
            self.load("task-agents", &routed(&self.form.host, "agents"), w, cx)
        }
        self.pick(forms::Pick::Agent(0), w, cx)
    }
    pub(crate) fn save_bot_agent(&mut self, w: &mut Window, cx: &mut Cx) {
        let mut choice = self.form.choices[0].clone();
        choice.as_object_mut().unwrap().retain(|key, v| {
            v.is_string()
                && !v.as_str().unwrap().is_empty()
                && matches!(
                    key.as_str(),
                    "agent" | "provider_id" | "model" | "reasoning_effort" | "service_tier"
                )
        });
        self.mutate(
            "PUT",
            routed(&self.form.host, "bot/agent"),
            json!({"selection":choice}),
            w,
            cx,
            |a, data, w, cx| {
                a.queries.insert("bot-agent".into(), data);
                a.dismiss(w, cx);
            },
        );
    }
    fn edit_bot_memory(&mut self, item: &Value, erase: bool, w: &mut Window, cx: &mut Cx) {
        let input = if erase {
            None
        } else {
            let field = cx.new(|cx| {
                TextareaState::new(w, cx)
                    .auto_grow(4, 10)
                    .default_value(item.s("value").to_owned())
            });
            field.update(cx, |s, cx| s.focus(w, cx));
            cx.subscribe(&field, |_, _, _: &InputEvent, cx| cx.notify())
                .detach();
            Some(field)
        };
        self.assistant.settings = Settings {
            editing: Some(item.s("id").to_owned()),
            edit: input,
        };
    }
    fn save_bot_memory(
        &mut self,
        item: &Value,
        selected: Option<&Value>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let revise = self
            .assistant
            .settings
            .edit
            .as_ref()
            .map(|s| s.read(cx).value().trim().to_string());
        let revision = item.n("revision");
        let host = item.s("source");
        let (method, route, body) = if selected.is_some() || revise.is_some() {
            let kind = selected.map_or(item.s("kind"), |v| v[0].as_str().unwrap_or_default());
            let text = selected
                .map(|v| v[1].as_str().unwrap_or_default().to_string())
                .or(revise)
                .unwrap_or_default();
            if text.trim().is_empty() || text.encode_utf16().count() > 600 {
                return;
            }
            (
                "PUT",
                routed(host, "bot/memory"),
                json!({"expected":revision,"scope":item["scope"],"owner":item["owner"],"key":item["key"],"kind":kind,"value":text}),
            )
        } else {
            (
                "DELETE",
                routed(host, &format!("bot/memory/{revision}")),
                Value::Null,
            )
        };
        self.mutate(method, route, body, w, cx, |a, _, w, cx| {
            a.assistant.settings = Settings::default();
            a.bot_query("memories", false, w, cx);
            a.refresh_bot(w, cx)
        })
    }
    pub(super) fn bot_memory(&self, w: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let bot = &self.assistant;
        let b = &bot.settings;
        let rows = self.results("memories");
        let mut body = col()
            .child(
                row()
                    .h(px(30.))
                    .mb(px(12.))
                    .child(strong(tr("botMemory"), 17., c.text))
                    .child(spacer())
                    .child(
                        self.bot_choice(
                            Filter::Project,
                            self.bot_projects("botSpace"),
                            &bot.find.project,
                            cx,
                        )
                        .bg(transparent_black()),
                    ),
            )
            .child(self.bot_search_box(w, cx));
        for (i, item) in rows.iter().enumerate() {
            let editing = b.editing.as_deref() == Some(item.s("id"));
            let owner = match item.s("scope") {
                "global" => tr("botGlobal"),
                "space" => tr("botSpace"),
                _ => {
                    let p = self
                        .board
                        .project(&qualified(item.s("source"), item.s("owner")));
                    first(p.s("name"), item.s("owner")).into()
                }
            };
            let owner = if item.s("scope") != "project"
                && let Some(source) = bot
                    .feed
                    .sources
                    .get(item.s("source"))
                    .filter(|s| !s.name.is_empty())
            {
                format!("{owner} · {}", source.name)
            } else {
                owner
            };
            let mut section = col()
                .id(("memory", i))
                .flex_none()
                .when(i > 0, |v| {
                    v.mt(px(16.)).pt(px(12.)).border_t_1().border_color(c.seam)
                })
                .child(
                    row()
                        .h(px(30.))
                        .gap(px(8.))
                        .child(strong(item.s("key").to_string(), 13., c.text).flex_1())
                        .child(label(owner, 12., c.sub)),
                );
            if editing && let Some(field) = &b.edit {
                section = section.child(
                    div()
                        .mt(px(8.))
                        .mb(px(31.))
                        .rounded(px(10.))
                        .bg(c.card)
                        .border_1()
                        .border_color(if field.focus_handle(cx).is_focused(w) {
                            c.focus()
                        } else {
                            c.seam
                        })
                        .p(px(4.))
                        .textarea(field, |area| {
                            area.appearance(false)
                                .bordered(false)
                                .text_size(px(14.))
                                .line_height(px(21.7))
                                .min_h(px(103.))
                        }),
                )
            } else if !item["choices"].items().is_empty() {
                let mut choices = row().flex_wrap().gap(px(8.)).my(px(12.));
                for (n, choice) in item["choices"].items().iter().enumerate() {
                    let key = item.clone();
                    let pick = choice.clone();
                    choices = choices.child(bot_button(
                        ("value", n),
                        "check",
                        choice[1].as_str().unwrap_or_default(),
                        false,
                        c,
                        cx,
                        move |a, w, cx| a.save_bot_memory(&key, Some(&pick), w, cx),
                    ))
                }
                section = section.child(choices)
            } else {
                section = section.child(
                    div()
                        .my(px(16.))
                        .text_size(px(14.))
                        .line_height(px(24.))
                        .child(Label::new(item.s("value").to_string()).selectable(true)),
                )
            }
            let mut links = row().gap(px(8.));
            if editing {
                let data = item.clone();
                let erase = b.edit.is_none();
                let valid = b.edit.as_ref().is_none_or(|input| {
                    let value = input.read(cx).value();
                    !value.trim().is_empty() && value.encode_utf16().count() <= 600
                });
                links = links
                    .gap(px(12.))
                    .child(
                        bot_button(
                            "cancel-memory",
                            "",
                            "cancelEdit",
                            false,
                            c,
                            cx,
                            |a, _, _| a.assistant.settings = Settings::default(),
                        )
                        .flex_1(),
                    )
                    .child(
                        bot_button(
                            "store-memory",
                            if self.busy { "loader-circle" } else { "check" },
                            if erase { "botForget" } else { "save" },
                            false,
                            c,
                            cx,
                            move |a, w, cx| a.save_bot_memory(&data, None, w, cx),
                        )
                        .flex_1()
                        .when(!valid, |v| v.tab_stop(false).opacity(0.52)),
                    )
            } else {
                if !item.s("flow").is_empty() {
                    let key = item.s("flow").to_string();
                    links = links.child(
                        action("source", cx, move |a, w, cx| a.bot_locate(&key, w, cx))
                            .child(label(tr("botOriginal"), 13., c.accent)),
                    )
                }
                links = links.child(spacer());
                for (id, glyph, erase) in [("edit", "pencil", false), ("forget", "trash-2", true)] {
                    let data = item.clone();
                    links = links.child(
                        tool(id, glyph, c, cx, move |a, w, cx| {
                            a.edit_bot_memory(&data, erase, w, cx)
                        })
                        .tool_label(tr(if erase {
                            "botForget"
                        } else {
                            "edit"
                        })),
                    )
                }
            }
            body = body.child(section.child(links))
        }
        body.child(self.collect_end("memories", rows.is_empty(), cx))
    }
    pub(super) fn bot_preferences(&self, cx: &Cx) -> Div {
        let c = self.colors;
        let value = &self.data("bot-agent")["selection"];
        let agent = first(value.s("agent"), "codex");
        let mut name = format!(
            "{} · {}",
            agent_name(agent),
            first(value.s("model"), &tr("default"))
        );
        for key in ["reasoning_effort", "service_tier"] {
            if !value.s(key).is_empty() {
                name.push_str(&format!(
                    " · {}",
                    if key == "service_tier" {
                        speed_label(value.s(key))
                    } else {
                        forms::effort(value.s(key))
                    }
                ))
            }
        }
        col()
            .gap(px(16.))
            .child(strong(tr("settings"), 17., c.text).line_height(px(26.)))
            .child(
                row()
                    .gap(px(20.))
                    .h(px(37.))
                    .child(label(tr("agentLabel"), 13., c.text).flex_none())
                    .child(spacer())
                    .child(
                        trigger("bot-agent", cx, Self::edit_bot_agent)
                            .h(px(34.))
                            .rounded(px(10.))
                            .gap(px(8.))
                            .px(px(10.))
                            .max_w(relative(0.76))
                            .bg(c.card)
                            .border_1()
                            .border_color(c.seam)
                            .hover(move |s| s.bg(c.weak))
                            .child(agent_mark(agent, 20., c))
                            .child(label(name, 13., c.text))
                            .child(icon("chevron-down", 15., c.text)),
                    ),
            )
            .child(
                bot_line("bot-memory", "bookmark", "botMemory", c, cx, |a, w, cx| {
                    a.open_bot_pane(Pane::Memory, w, cx)
                })
                .child(spacer())
                .child(icon("chevron-right", 15., c.sub)),
            )
    }
}
