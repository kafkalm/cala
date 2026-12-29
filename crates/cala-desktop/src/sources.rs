use super::*;
use gpui_component::label::Label;
use settings::source_icon;

#[derive(Default)]
pub(super) struct Sources {
    topic: String,
    target: String,
    field: Option<Entity<InputState>>,
    items: Vec<Value>,
    next: Option<u64>,
    targets: i64,
    evidence: i64,
    busy: bool,
    saving: bool,
    error: String,
    mutation_error: String,
    expanded: HashSet<String>,
    copied: String,
    scroll: ScrollHandle,
}
fn web(s: &str) -> bool {
    s.starts_with("http://") || s.starts_with("https://")
}
fn source_path(id: &str, offset: u64, target: &str) -> String {
    let host = owner(id);
    let mut path = format!(
        "workspace/topics/{}/sources?offset={offset}",
        enc(&forms::native_id(id))
    );
    if !host.is_empty() {
        path += &format!("&host_id={}", enc(&host))
    }
    if !target.is_empty() {
        path += &format!("&target={}", enc(target))
    }
    path
}
impl Cala {
    pub(super) fn source_state(&self, state: &mut Value) {
        let s = &self.popup.sources;
        state["links_open"] = json!(matches!(
            self.panel,
            Some(Panel::Sources(_) | Panel::SourceMenu(_))
        ));
        state["source_count"] = json!(s.items.len());
        state["source_reports"] = json!(!s.target.is_empty());
        state["source_more"] = json!(s.next.is_some());
        state["source_error"] = json!(!s.error.is_empty() || !s.mutation_error.is_empty());
        state["adding_source"] = json!(s.field.is_some())
    }
    pub(super) fn open_sources(
        &mut self,
        topic: String,
        target: String,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        self.popup.sources = Sources {
            topic,
            target,
            next: Some(0),
            ..Default::default()
        };
        self.source_page(w, cx)
    }
    fn source_page(&mut self, w: &mut Window, cx: &mut Cx) {
        let s = &mut self.popup.sources;
        let Some(offset) = s.next else { return };
        if s.busy {
            return;
        }
        s.busy = true;
        s.error.clear();
        let path = source_path(&s.topic, offset, &s.target);
        self.latest_job(
            "sources",
            w,
            cx,
            move |core| core.get(&path),
            move |a, result, _, cx| {
                if a.popup.sources.topic.is_empty() {
                    return;
                }
                let s = &mut a.popup.sources;
                s.busy = false;
                match result {
                    Ok(page) => {
                        s.targets = page.n("target_count");
                        s.evidence = page.n("evidence_count");
                        s.next = page["next_offset"].as_u64();
                        s.items.extend(page["items"].items().iter().cloned());
                    }
                    Err(e) => s.error = e.to_string(),
                }
                cx.notify()
            },
        );
    }
    fn source_form(&mut self, w: &mut Window, cx: &mut Cx) {
        let s = &mut self.popup.sources;
        if s.saving {
            return;
        }
        if s.field.take().is_some() {
            self.panel_focus.focus(w, cx);
            return;
        }
        let field = cx.new(|cx| InputState::new(w, cx).placeholder("https://…"));
        cx.subscribe_in(&field, w, |a, input, event, w, cx| {
            let s = &mut a.popup.sources;
            if s.field.as_ref() != Some(input) {
                return;
            }
            match event {
                InputEvent::PressEnter { .. } if !input.read(cx).is_composing() => {
                    a.edit_source(None, w, cx)
                }
                InputEvent::Change => {
                    s.mutation_error.clear();
                    cx.notify()
                }
                _ => (),
            }
        })
        .detach();
        field.update(cx, |f, cx| f.focus(w, cx));
        s.field = Some(field);
    }
    fn edit_source(&mut self, remove: Option<&str>, w: &mut Window, cx: &mut Cx) {
        let s = &mut self.popup.sources;
        if s.saving {
            return;
        }
        let topic = s.topic.clone();
        let (verb, route, payload) = if let Some(id) = remove {
            (
                "DELETE",
                resource("topics", &topic, &format!("sources/{}", enc(id))),
                Value::Null,
            )
        } else {
            let Some(field) = s.field.as_ref() else {
                return;
            };
            let text = field.read(cx).value();
            if text.trim().is_empty() {
                field.update(cx, |f, cx| f.focus(w, cx));
                return;
            }
            (
                "POST",
                resource("topics", &topic, "sources"),
                json!({"url":text.trim()}),
            )
        };
        s.saving = true;
        s.mutation_error.clear();
        self.job(
            w,
            cx,
            move |core| core.request(verb, &route, payload),
            move |a, result, w, cx| {
                if result.is_ok() {
                    a.poll_board(true, w, cx)
                }
                let s = &mut a.popup.sources;
                if s.topic != topic || !s.saving {
                    return;
                }
                s.saving = false;
                match result {
                    Ok(_) => {
                        a.panel_focus.focus(w, cx);
                        a.open_sources(topic, String::new(), w, cx);
                    }
                    Err(e) => s.mutation_error = e.to_string(),
                }
                cx.notify()
            },
        );
    }
    pub(super) fn topic_source_line(&self, topic: &Value, cx: &Cx) -> Option<Div> {
        let c = self.colors;
        let summary = &topic["source_summary"];
        let primary = &summary["primary"];
        if primary.is_null() {
            return None;
        }
        let kind = primary.s("platform");
        let id = topic.s("id").to_owned();
        let open = primary.s("open_url").to_string();
        let url = web(&open);
        let key = id.clone();
        let count = summary.n("target_count");
        let more = trigger("more-links", cx, move |a, w, cx| {
            a.show(Panel::SourceMenu(id.clone()), w, cx)
        })
        .h(px(28.))
        .px(px(8.))
        .gap(px(4.))
        .flex_none()
        .rounded(px(6.))
        .hover(move |s| s.bg(c.selected))
        .when(matches!(self.panel, Some(Panel::SourceMenu(_))), |v| {
            v.bg(c.selected)
        })
        .when(count <= 1, |v| v.child(icon("link-2", 13., c.sub)))
        .when(count > 1, |v| {
            v.children(
                summary["platforms"]
                    .items()
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|p| *p != kind)
                    .take(2)
                    .map(|p| source_icon(p, 14., c, cx)),
            )
            .child(label(format!("+{}", count - 1), 12., c.sub))
            .child(icon(
                if matches!(self.panel, Some(Panel::SourceMenu(_))) {
                    "chevron-up"
                } else {
                    "chevron-down"
                },
                12.,
                c.sub,
            ))
        });
        Some(
            row()
                .gap(px(12.))
                .h(px(28.))
                .max_w(px(440.))
                .child(
                    trigger("first-link", cx, move |a, w, cx| {
                        if url {
                            cx.open_url(&open)
                        } else {
                            a.show(Panel::SourceMenu(key.clone()), w, cx)
                        }
                    })
                    .h(px(28.))
                    .min_w_0()
                    .ml(px(-8.))
                    .px(px(8.))
                    .gap(px(6.))
                    .rounded(px(6.))
                    .hover(move |s| s.bg(c.selected))
                    .child(source_icon(kind, 14., c, cx))
                    .child(label(primary.s("label").to_owned(), 12., c.sub))
                    .when(url, |v| v.child(icon("arrow-up-right", 12., c.sub))),
                )
                .child(spacer())
                .child(more),
        )
    }
    fn source_item(&self, i: usize, item: &Value, cx: &Cx) -> Stateful<Div> {
        let c = self.colors;
        let s = &self.popup.sources;
        let key = item.s("item_id");
        let url = item.s("open_url").to_string();
        let linked = web(&url);
        let fallback = item.s("fallback_url").to_string();
        let quote = item.s("excerpt");
        let title = label(item.s("label").to_owned(), 13., c.text)
            .line_height(px(18.))
            .font_weight(FontWeight::MEDIUM)
            .whitespace_normal();
        let mut body = col().flex_1().min_w_0();
        if linked {
            body = body.child(
                action("link", cx, move |_, _, cx| cx.open_url(&url))
                    .gap(px(10.))
                    .justify_between()
                    .hover(|v| v.underline())
                    .child(title)
                    .child(icon("arrow-up-right", 15., c.sub)),
            )
        } else {
            body = body.child(title)
        }
        if !quote.is_empty() {
            let expanded = s.expanded.contains(key);
            let full = quote
                .chars()
                .map(|ch| if ch.is_ascii() { 1 } else { 2 })
                .sum::<usize>()
                > 80
                || quote.lines().count() > 2;
            let key = key.to_owned();
            body = body
                .child(
                    div()
                        .mt(px(10.))
                        .pl(px(10.))
                        .border_l_2()
                        .border_color(c.seam)
                        .text_size(px(13.))
                        .line_height(px(20.))
                        .text_color(c.text)
                        .when(!expanded, |v| v.line_clamp(2))
                        .child(Label::new(quote.to_owned()).selectable(true)),
                )
                .when(full, |v| {
                    v.child(
                        action("expand", cx, move |a, _, _| {
                            let expanded = &mut a.popup.sources.expanded;
                            if !expanded.remove(&key) {
                                expanded.insert(key.clone());
                            }
                        })
                        .h(px(24.))
                        .mt(px(6.))
                        .child(label(
                            tr(if expanded { "collapse" } else { "readMore" }),
                            11.,
                            c.sub,
                        )),
                    )
                })
        }
        let group = s.target.is_empty() && item.n("evidence_count") > 1;
        let manual = item.s("manual_id").to_string();
        if group || !manual.is_empty() || !linked && (web(&fallback) || !quote.is_empty()) {
            let target = item.s("id").to_string();
            let key = key.to_string();
            let copied = s.copied == key;
            let text = quote.to_string();
            body = body.child(
                row()
                    .mt(px(8.))
                    .h(px(24.))
                    .gap(px(12.))
                    .when(group, |v| {
                        v.child(
                            action("reports", cx, move |a, w, cx| {
                                a.open_sources(a.popup.sources.topic.clone(), target.clone(), w, cx)
                            })
                            .h_full()
                            .child(label(
                                format!("{} {}", item.n("evidence_count"), tr("reportsUnit")),
                                11.,
                                c.sub,
                            )),
                        )
                    })
                    .when(!linked && web(&fallback), |v| {
                        v.child(
                            action("chat", cx, move |_, _, cx| cx.open_url(&fallback))
                                .h_full()
                                .gap(px(4.))
                                .child(label(tr("openChat"), 11., c.sub))
                                .child(icon("arrow-up-right", 12., c.sub)),
                        )
                    })
                    .when(!linked && !quote.is_empty(), |v| {
                        v.child(
                            action("copy", cx, move |a, _, cx| {
                                copy_string(text.clone(), cx);
                                a.popup.sources.copied = key.clone();
                            })
                            .tool_label(tr("copyOriginalText"))
                            .h_full()
                            .gap(px(4.))
                            .child(icon("copy", 12., c.sub))
                            .when(copied, |v| v.child(label(tr("copied"), 11., c.sub))),
                        )
                    })
                    .when(!manual.is_empty(), |v| {
                        v.child(spacer()).child(
                            action("remove", cx, move |a, w, cx| {
                                a.edit_source(Some(&manual), w, cx)
                            })
                            .tool_label(tr("removeLink"))
                            .w(px(32.))
                            .mr(px(-10.))
                            .justify_center()
                            .h_full()
                            .hover(move |v| v.bg(c.selected))
                            .child(icon("trash", 12., c.sub)),
                        )
                    }),
            );
        }
        row()
            .id(("source", i))
            .w_full()
            .items_start()
            .flex_none()
            .gap(px(12.))
            .py(px(20.))
            .when(i + 1 < s.items.len(), |v| {
                v.border_b_1().border_color(c.seam)
            })
            .child(
                div()
                    .mt(px(2.))
                    .size(px(20.))
                    .flex_none()
                    .child(source_icon(item.s("platform"), 20., c, cx)),
            )
            .child(body)
    }
    pub(super) fn sources_view(&self, w: &Window, cx: &Cx) -> Stateful<Div> {
        let s = &self.popup.sources;
        let c = self.colors;
        let targets = s.target.is_empty();
        let mut head = row()
            .h(px(41.))
            .pb(px(12.))
            .flex_none()
            .gap(px(8.))
            .border_b_1()
            .border_color(c.line);
        if targets {
            head = head
                .child(strong(tr("linkedSources"), 17., c.text))
                .child(label(s.targets.to_string(), 17., c.sub).ml(px(4.)))
                .child(spacer())
                .child(
                    action("add-link", cx, Self::source_form)
                        .rounded(px(6.))
                        .px(px(8.))
                        .gap(px(4.))
                        .h(px(28.))
                        .hover(move |v| v.bg(c.selected))
                        .child(icon("plus", 14., c.sub))
                        .child(label(tr("add"), 12., c.sub)),
                )
        } else {
            head = head
                .child(
                    tool("back", "arrow-left", c, cx, |a, w, cx| {
                        a.open_sources(a.popup.sources.topic.clone(), String::new(), w, cx)
                    })
                    .tool_label(tr("backToSources")),
                )
                .child(strong(tr("originalFeedback"), 17., c.text))
                .child(spacer())
        }
        let empty = s.items.is_empty();
        let more = s.next.is_some() && !s.busy && s.error.is_empty();
        let list = col()
            .id("links")
            .overflow_y_scroll()
            .track_scroll(&s.scroll)
            // Share the fractional part of the 29.5 px footer with the
            // last row. Its divider sits on the lower edge of the viewport.
            .when(targets && s.targets > 0, |v| v.pb(px(0.5)))
            .w_full()
            .max_h((w.viewport_size().height * 0.6).min(px(440.)))
            .on_scroll(cx.listener(move |a, _, w, cx| {
                let h = &a.popup.sources.scroll;
                if more && h.max_offset().y + h.offset().y < px(100.) {
                    a.source_page(w, cx)
                }
            }))
            .children(
                s.items
                    .iter()
                    .enumerate()
                    .map(|(i, item)| self.source_item(i, item, cx)),
            )
            .when(s.busy || empty && s.error.is_empty(), |v| {
                v.child(row().h(px(66.)).flex_none().child(label(
                    tr(if s.busy { "loading" } else { "noLinkedSources" }),
                    12.,
                    c.sub,
                )))
            })
            .when(more, |v| {
                v.child(
                    action("more", cx, Self::source_page)
                        .h(px(40.))
                        .flex_none()
                        .justify_center()
                        .child(label(tr("loadMore"), 12., c.sub)),
                )
            });
        dialog("sources", 360., c)
            .max_w(px(360.))
            .bg(c.card)
            .border_color(c.seam)
            .rounded(px(16.))
            .p(px(16.))
            .max_h(w.viewport_size().height - px(24.))
            .child(
                head.child(
                    tool("close", "x", c, cx, Self::back)
                        .tool_label(tr("close"))
                        .w(px(32.)),
                ),
            )
            .when_some(s.field.as_ref(), |v, field| {
                v.child(
                    col()
                        .pt(px(12.))
                        .gap(px(6.))
                        .flex_none()
                        .child(label(tr("sourceLink"), 12., c.text).line_height(px(18.)))
                        .child(
                            row()
                                .gap(px(8.))
                                .h(px(38.))
                                .child(
                                    row()
                                        .flex_1()
                                        .min_w_0()
                                        .h_full()
                                        .border_1()
                                        .border_color(c.seam)
                                        .rounded(px(8.))
                                        .bg(c.card)
                                        .child(
                                            Input::new(field)
                                                .text_size(px(13.))
                                                .appearance(false)
                                                .bordered(false)
                                                .focus_bordered(false)
                                                .readonly(s.saving)
                                                .flex_1(),
                                        ),
                                )
                                .child(
                                    action("submit", cx, |a, w, cx| a.edit_source(None, w, cx))
                                        .h_full()
                                        .rounded(px(8.))
                                        .px(px(10.))
                                        .bg(c.selected)
                                        .child(label(
                                            if s.saving { "…".into() } else { tr("add") },
                                            12.,
                                            c.text,
                                        )),
                                ),
                        ),
                )
            })
            .child(list)
            .when(!s.mutation_error.is_empty(), |v| {
                v.child(
                    label(s.mutation_error.clone(), 12., c.red)
                        .whitespace_normal()
                        .py(px(6.)),
                )
            })
            .when(!s.error.is_empty(), |v| {
                v.child(
                    row()
                        .gap(px(8.))
                        .child(
                            label(s.error.clone(), 12., c.red)
                                .whitespace_normal()
                                .flex_1(),
                        )
                        .child(
                            tool("retry", "refresh-cw", c, cx, Self::source_page)
                                .tool_label(tr("retry")),
                        ),
                )
            })
            .when(targets && s.targets > 0, |v| {
                v.child(
                    row()
                        .h(px(29.))
                        .pt(px(12.))
                        .flex_none()
                        .border_t_1()
                        .border_color(c.line)
                        .child(label(
                            format!(
                                "{} {}   ·   {} {}",
                                s.targets,
                                tr("sourcesUnit"),
                                s.evidence,
                                tr("reportsUnit")
                            ),
                            11.,
                            c.sub,
                        )),
                )
            })
    }
}
#[cfg(test)]
mod tests {
    use super::source_path;
    #[test]
    fn source_query_is_aggregated_at_workspace_owner() {
        assert_eq!(
            source_path("local", 0, ""),
            "workspace/topics/local/sources?offset=0"
        );
        assert_eq!(
            source_path(r#"["host","id"]"#, 20, "a&b"),
            "workspace/topics/id/sources?offset=20&host_id=host&target=a%26b"
        );
    }
}
