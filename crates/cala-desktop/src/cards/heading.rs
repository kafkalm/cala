//! Topic heading controls and the title's selection / click gestures.
use super::*;

impl Cala {
    pub(super) fn set_topic_folded(&mut self, id: &str, folded: bool, cx: &mut Cx) {
        let changed = if folded {
            self.collapsed.insert(id.to_owned())
        } else {
            self.collapsed.remove(id)
        };
        if changed {
            self.remeasure(id);
            cx.notify();
        }
    }

    pub(super) fn click_topic_title(
        &mut self,
        id: &str,
        motion: &Disclosure,
        event: &ClickEvent,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        cx.stop_propagation();
        if event.click_count() == 2 {
            // The OS double-click interval can exceed the disclosure delay.
            // Dropping the task cancels it, or restore the state if it fired.
            if let Some((folded, _)) = motion.title_click.take() {
                self.set_topic_folded(id, folded, cx);
            }
            gpui_base::TextSelection::clear(w, cx);
            self.open_topic_fullscreen(id, w, cx);
        } else if !gpui_base::TextSelection::has_selection(w, cx) {
            let folded = self.collapsed.contains(id);
            let id = id.to_owned();
            let task = cx.spawn(async move |a, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(280))
                    .await;
                let _ = a.update(cx, |a, cx| a.set_topic_folded(&id, !folded, cx));
            });
            motion.title_click.set(Some((folded, task)));
        }
    }

    pub(super) fn topic_buttons(&self, id: &str, compact: bool, cx: &Cx) -> Div {
        let c = self.colors;
        let add = id.to_owned();
        let menu = id.to_owned();
        let size = px(if compact { 24. } else { 28. });
        row()
            .absolute()
            .top(px(9.))
            .right(px(if compact { 4. } else { 8. }))
            .gap(px(if compact { 0. } else { 2. }))
            .child(
                tool("add-task", "plus", c, cx, move |a, w, cx| {
                    a.add_task(&add, w, cx)
                })
                .w(size)
                .tool_label(tr("addTask")),
            )
            .child(
                trigger("menu", cx, move |a, w, cx| {
                    a.show(Panel::Topic(menu.clone()), w, cx)
                })
                .aria_label(tr("topicActions"))
                .h(px(28.))
                .w(size)
                .justify_center()
                .rounded(px(7.))
                .hover(move |s| s.bg(c.selected))
                .child(icon("ellipsis", 16., c.sub)),
            )
    }
}

pub(super) fn project(project: &Value, c: Colors) -> Div {
    row().ml(px(-8.)).mt(px(-1.)).mb(px(8.)).pr(px(53.)).child(
        row()
            .overflow_hidden()
            .gap(px(8.))
            .h(px(24.))
            .px(px(8.))
            .rounded(px(6.))
            .bg(c.selected.opacity(0.7))
            .child(
                row()
                    .w(px(14.))
                    .flex_none()
                    .justify_center()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .child(
                        div()
                            .flex_none()
                            .child(first(project.s("icon"), "📁").to_owned()),
                    ),
            )
            .child(label(project.s("name").to_owned(), 12., c.sub).font_weight(FontWeight::MEDIUM)),
    )
}

pub(super) fn progress(tasks: &[&Value], compact: bool, c: Colors) -> Stateful<Div> {
    let done = tasks.iter().filter(|t| status(t) == "completed").count();
    let progress = format!("{done}/{}", tasks.len());
    let hint = format!("{progress} {}", tr("progressDone"));
    row()
        .id("progress")
        .flex_none()
        .gap(px(4.))
        .role(gpui::Role::Label)
        .aria_label(hint.clone())
        .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(hint.clone()).build(w, cx))
        .when(!compact, |v| v.child(icon("list-checks", 14., c.sub)))
        .child(label(progress, 12., c.sub))
}
