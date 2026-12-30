//! ZLE keeps the actual insertion text in the Core PTY. OSC 633 gives the
//! client presentation rows. Accepting a row sends its 1-based index to ZLE.
use super::*;

pub(super) struct Item {
    icon: &'static str,
    name: String,
    description: String,
}
pub(super) fn parse(input: &[u8]) -> Vec<Item> {
    String::from_utf8_lossy(input)
        .split('␞')
        .take(32)
        .filter_map(|row| {
            let mut parts = row.splitn(3, '␟');
            let icon = match parts.next()? {
                "git" => "git-commit-horizontal",
                "branch" => "git-branch",
                "file" => "file",
                "option" => "minus",
                "folder" => "folder",
                _ => "terminal",
            };
            Some(Item {
                icon,
                name: parts.next()?.to_owned(),
                description: parts.next().unwrap_or_default().to_owned(),
            })
        })
        .collect()
}
#[derive(Default)]
pub(super) struct Suggestions {
    rows: Vec<Item>,
    index: usize,
    scroll: ScrollHandle,
    timer: Option<gpui::Task<()>>,
}
impl Suggestions {
    pub(super) fn close(&mut self) {
        self.rows.clear();
        self.timer = None;
        self.index = 0;
    }
    fn choose(&mut self, index: usize, cx: &mut ShellCx) {
        if self.index != index {
            self.index = index;
            self.scroll.scroll_to_item(index);
            cx.notify()
        }
    }
}
impl Shell {
    pub(super) fn next_suggestions(&mut self, rows: Vec<Item>, cx: &mut ShellCx) {
        self.suggestions.timer = None;
        if rows.is_empty() {
            self.suggestions.close();
            return;
        }
        if self.suggestions.rows.is_empty() {
            // ZLE redraws the current command *after* the OSC sequence.
            self.suggestions.timer = Some(cx.spawn(async move |shell, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(55))
                    .await;
                let _ = shell.update(cx, |s, cx| s.display_suggestions(rows, cx));
            }))
        } else {
            self.display_suggestions(rows, cx)
        }
    }
    fn display_suggestions(&mut self, rows: Vec<Item>, cx: &mut ShellCx) {
        self.suggestions.rows = rows;
        self.suggestions.scroll.set_offset(Point::default());
        self.suggestions.index = 0;
        cx.notify()
    }
    pub(super) fn input_suggestions(&mut self, bytes: &[u8], cx: &mut ShellCx) {
        if self.suggestions.rows.is_empty() || bytes.iter().any(|n| matches!(n, 3 | 10 | 13 | 27)) {
            self.suggestions.close();
            return;
        }
        self.suggestions.timer = Some(cx.spawn(async move |shell, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(180))
                .await;
            let _ = shell.update(cx, |s, cx| {
                s.suggestions.rows.clear();
                cx.notify()
            });
        }))
    }
    fn accept_suggestion(&mut self, index: usize, cx: &mut ShellCx) {
        self.suggestions.close();
        self.send(format!("\x1b[9;{:02}~", index + 1).as_bytes(), cx)
    }
    pub(super) fn suggest_key(&mut self, key: &Keystroke, cx: &mut ShellCx) -> bool {
        let Some(_) = self.suggest_rect() else {
            return false;
        };
        if key.modifiers.modified() {
            return false;
        }
        let state = &mut self.suggestions;
        let n = state.rows.len();
        match key.key.as_str() {
            "escape" => {
                state.close();
                cx.notify()
            }
            "tab" => {
                let index = state.index;
                self.accept_suggestion(index, cx)
            }
            "up" => state.choose((state.index + n - 1) % n, cx),
            "down" => state.choose((state.index + 1) % n, cx),
            _ => return false,
        }
        true
    }
    fn suggest_rect(&self) -> Option<(f32, f32, f32)> {
        let screen = &self.parser.screen;
        if self.suggestions.rows.is_empty()
            || !self.marked.is_empty()
            || screen.alternate_screen()
            || screen.scrollback() > 0
            || self.phase != Phase::Ready
        {
            return None;
        }
        let (y, x) = screen.cursor_position();
        let y = y as f32 * H;
        let below = screen.size().0 as f32 * H - y - H;
        let wanted = self.suggestions.rows.len().min(6) as f32 * 28. + 8.;
        let above = below < wanted + 4. && y > below;
        let height = wanted.min((if above { y } else { below }) - 4.);
        if height < 32. {
            return None;
        }
        let width = f32::from(self.bounds.size.width);
        let left = (x as f32 * self.graphics.cell - 12.)
            .min(width - 14. - 370.)
            .max(0.);
        Some((
            left,
            if above { y - height - 4. } else { y + H + 4. },
            height,
        ))
    }
    pub(super) fn suggest_view(
        &self,
        pal: Palette,
        w: &Window,
        cx: &ShellCx,
    ) -> Option<Stateful<Div>> {
        if !self.focus.is_focused(w) {
            return None;
        }
        let (x, y, height) = self.suggest_rect()?;
        let fg: Hsla = rgb(pal.0[1]).into();
        let bg: Hsla = rgb(pal.0[0]).into();
        let blue: Hsla = rgb(pal.0[8]).into();
        let m = &self.suggestions;
        let mut list = col()
            .id("terminal-options")
            .track_scroll(&m.scroll)
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        for (i, item) in m.rows.iter().enumerate() {
            let title = if item.description.is_empty() {
                item.name.clone()
            } else {
                format!("{} — {}", item.name, item.description)
            };
            list = list.child(
                action(("terminal-suggest", i), cx, move |s, w, cx| {
                    s.focus.focus(w, cx);
                    s.accept_suggestion(i, cx)
                })
                .flex_none()
                .h(px(28.))
                .rounded(px(6.))
                .pl(px(8.))
                .pr(px(10.))
                .gap(px(8.))
                .when(m.index == i, |v| v.bg(blue.opacity(0.25)))
                .on_mouse_move(cx.listener(move |s, _, _, cx| s.suggestions.choose(i, cx)))
                .tooltip(move |w, cx| {
                    gpui_component::tooltip::Tooltip::new(title.clone()).build(w, cx)
                })
                .child(icon(item.icon, 14., blue))
                .child(
                    label(item.name.clone(), ty::BODY, fg)
                        .min_w_0()
                        .font_family(MONO)
                        .text_ellipsis(),
                )
                .when(!item.description.is_empty(), |v| {
                    v.child(spacer()).child(
                        label(item.description.clone(), ty::CONTROL, fg.opacity(0.75))
                            .min_w_0()
                            .text_ellipsis(),
                    )
                }),
            );
        }
        Some(
            col()
                .id("zle-completion")
                .absolute()
                .top(px(y))
                .left(px(x))
                .w(px(370.))
                .max_w_full()
                .h(px(height))
                .bg(bg.blend(fg.opacity(0.05)))
                .border_1()
                .border_color(fg.opacity(0.18))
                .shadow_md()
                .rounded(px(10.))
                .p(px(3.))
                .overflow_hidden()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, w, cx| {
                    w.prevent_default();
                    cx.stop_propagation()
                })
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .child(list),
        )
    }
}
impl Panes {
    pub(crate) fn details(&self, cx: &App) -> Value {
        let Some(view) = self.shells.get(&self.selected) else {
            return Value::Null;
        };
        let s = view.read(cx);
        let m = &s.suggestions;
        let screen = &s.parser.screen;
        let (y, x) = screen.cursor_position();
        json!({"term_ready":s.phase==Phase::Ready,"term_link_error":s.phase==Phase::Ready&&!s.status.is_empty(),"term_options":m.rows.len(),
            "term_branches":m.rows.iter().any(|row| row.icon=="git-branch"),
            "term_rows":screen.size().0,"term_cols":screen.size().1,
            "term_scrolled":screen.scrollback()>0,
            "term_pane":self.selected,"term_width":f32::from(s.bounds.size.width).round()as i32,"term_height":f32::from(s.bounds.size.height).round()as i32,"term_left":f32::from(s.bounds.origin.x),"term_images":s.graphics.count(),"term_image_bytes":s.graphics.bytes,"term_scroll":screen.scrollback(),"term_hover":s.hover_link.is_some(),"term_cwd":s.session.s("cwd").rsplit('/').next().unwrap_or_default(),"term_index":m.index,"term_choice":m.rows.get(m.index).map(|r|r.name.as_str()),
            "term_row":y,"term_column":x,"term_selected":s.parser.selection_text().map(|t|t.len()).unwrap_or(0)})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn shell_rows_arrive_in_fragments() {
        let mut p = parser((20, 80));
        let payload = "\x1b]633;Cala;file␟账单.csv␟␞git␟status␟Show working tree\x07";
        let mut d = graphics::Decoder::default();
        for chunk in payload.as_bytes().chunks(3) {
            p.feed(&mut d, chunk)
        }
        let items = p.menu.take().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "账单.csv");
        assert_eq!(items[1].description, "Show working tree");
        p.feed(&mut d, b"\x1b]633;Cala;\x07");
        assert!(p.menu.take().unwrap().is_empty());
        assert_eq!(p.screen.contents(), "");
    }
}
