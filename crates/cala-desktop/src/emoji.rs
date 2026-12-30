use super::*;
use flate2::read::GzDecoder;
use std::io::Read;

const GROUPS: [&str; 10] = ["🙂", "👋", "🧑‍🦰", "🌿", "🍋", "⛵", "🎯", "💡", "🔣", "🏳️"];
const COLUMNS: usize = 8;
// 1.2rem × 1.5 at 16px, with 8px of padding and a 2px row gap.
const CELL: f32 = 38.804_688;
struct Emoji {
    icon: String,
    category: usize,
    label: String,
    search: String,
}
struct Catalog {
    choices: Vec<Emoji>,
    groups: Vec<String>,
}
fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> anyhow::Result<T> {
    let mut raw = Vec::new();
    GzDecoder::new(bytes).read_to_end(&mut raw)?;
    Ok(serde_json::from_slice(&raw)?)
}
fn catalog(locale: &str) -> anyhow::Result<Catalog> {
    macro_rules! resource {
        ($key:literal) => {
            include_bytes!(concat!(env!("OUT_DIR"), "/", $key, ".json.gz"))
        };
    }
    let icons: Vec<(String, usize, String, String)> = decode(resource!("icons"))?;
    let groups: Value = decode(resource!("groups"))?;
    let translations: Vec<Option<[String; 2]>> = match locale {
        "zh-CN" => decode(resource!("zh-CN"))?,
        "zh-TW" => decode(resource!("zh-TW"))?,
        "ko" => decode(resource!("ko"))?,
        "ja" => decode(resource!("ja"))?,
        "es" => decode(resource!("es"))?,
        "fr" => decode(resource!("fr"))?,
        _ => vec![],
    };
    let choices = icons
        .into_iter()
        .enumerate()
        .map(|(i, (icon, category, label, tags))| {
            let terms = translations.get(i).and_then(|t| t.as_ref());
            let mut search = format!("{icon} {label} {tags}");
            let label = if let Some([name, keywords]) = terms {
                search += &format!(" {name} {keywords}");
                name.clone()
            } else {
                label
            };
            Emoji {
                icon,
                category,
                label,
                search: search.to_lowercase(),
            }
        })
        .collect();
    Ok(Catalog {
        choices,
        groups: groups[locale]
            .items()
            .iter()
            .map(|v| v.s("message").to_owned())
            .collect(),
    })
}
type Pick = Box<dyn FnOnce(&mut Cala, String, &mut Window, &mut Cx)>;
pub(crate) struct Palette {
    query: Entity<InputState>,
    data: Option<Catalog>,
    group: usize,
    value: String,
    pub scroll: ScrollHandle,
    pub matches: Vec<usize>,
    hover: Option<usize>,
    choose: Pick,
}
impl Palette {
    // A skin-tone sequence not yet supported by the OS can shape as two
    // glyphs. Only the final column can extend the horizontal scroll range.
    fn last_column_width(&self, w: &Window) -> f32 {
        let Some(data) = &self.data else { return 0. };
        self.matches
            .iter()
            .skip(COLUMNS - 1)
            .step_by(COLUMNS)
            .map(|&index| {
                let icon = &data.choices[index].icon;
                let run = w.text_style().to_run(icon.len());
                let shaped =
                    w.text_system()
                        .shape_line(icon.clone().into(), px(19.2), &[run], None);
                f32::from(shaped.width)
            })
            .fold(0., f32::max)
    }
    fn filter(&mut self, cx: &App) {
        self.hover = None;
        self.scroll.set_offset(point(px(0.), px(0.)));
        let Some(catalog) = &self.data else { return };
        let query = self.query.read(cx).value().trim().to_lowercase();
        self.matches = catalog
            .choices
            .iter()
            .enumerate()
            .filter_map(|(index, item)| {
                (if query.is_empty() {
                    self.group == item.category
                } else {
                    item.search.contains(&query)
                })
                .then_some(index)
            })
            .collect();
    }
}
impl Cala {
    pub(crate) fn open_emoji(
        &mut self,
        value: String,
        w: &mut Window,
        cx: &mut Cx,
        choose: impl FnOnce(&mut Cala, String, &mut Window, &mut Cx) + 'static,
    ) {
        if self.busy {
            return;
        }
        let query = cx.new(|cx| InputState::new(w, cx).placeholder(tr("emojiSearch")));
        cx.subscribe(&query, |a, _, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change)
                && let Some(p) = &mut a.popup.emoji
            {
                p.filter(cx);
                cx.notify()
            }
        })
        .detach();
        query.update(cx, |s, cx| s.focus(w, cx));
        let id = query.entity_id();
        self.popup.emoji = Some(Palette {
            query,
            data: None,
            group: 0,
            value,
            scroll: ScrollHandle::new(),
            matches: Vec::new(),
            hover: None,
            choose: Box::new(choose),
        });
        let locale = self.prefs.locale.clone();
        let task = cx.background_spawn(async move { catalog(&locale) });
        cx.spawn(async move |this, cx| {
            let data = task.await;
            let _ = this.update(cx, move |a, cx| {
                if let Some(p) = &mut a.popup.emoji
                    && p.query.entity_id() == id
                {
                    match data {
                        Ok(data) => {
                            p.data = Some(data);
                            p.filter(cx)
                        }
                        Err(e) => a.error = e.to_string(),
                    }
                    cx.notify()
                }
            });
        })
        .detach();
    }
    pub(crate) fn close_emoji(&mut self, w: &mut Window, cx: &mut Cx) {
        self.popup.emoji = None;
        self.focus.focus(w, cx);
        cx.notify()
    }
    fn choose_emoji(&mut self, slot: usize, w: &mut Window, cx: &mut Cx) {
        if let Some(p) = self.popup.emoji.take()
            && let Some(i) = p.matches.get(slot)
            && let Some(catalog) = p.data
        {
            self.focus.focus(w, cx);
            (p.choose)(self, catalog.choices[*i].icon.clone(), w, cx);
            cx.notify()
        }
    }
    pub(crate) fn emoji_key(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Cx) -> bool {
        let Some(p) = &mut self.popup.emoji else {
            return false;
        };
        if p.query.read(cx).is_composing() {
            return false;
        }
        match k.key.as_str() {
            "escape" => self.close_emoji(w, cx),
            // Enter in the search field confirms input. Only an explicit grid
            // selection should change the current space or project icon.
            "enter" => {
                if let Some(i) = p.hover {
                    self.choose_emoji(i, w, cx)
                }
            }
            "down" | "up" | "left" | "right" if !p.matches.is_empty() => {
                if p.hover.is_none() && matches!(k.key.as_str(), "left" | "right") {
                    return false;
                }
                let last = p.matches.len() - 1;
                let slot = match (p.hover, k.key.as_str()) {
                    (Some(i), "down") => (i + COLUMNS).min(last),
                    (Some(i), "up") => i.saturating_sub(COLUMNS),
                    (Some(i), "right") => (i + 1).min(last),
                    (Some(i), "left") => i.saturating_sub(1),
                    (None, "up") => last,
                    _ => 0,
                };
                p.hover = Some(slot);
                let item = px((slot / COLUMNS) as f32 * CELL);
                let height = p.scroll.bounds().size.height;
                let top = -p.scroll.offset().y;
                let reveal = if item < top {
                    item
                } else {
                    top.max(item + px(CELL - 2.) - height)
                };
                p.scroll.set_offset(point(px(0.), -reveal));
                cx.notify()
            }
            _ => return false,
        }
        true
    }
    pub(crate) fn emoji_view(&self, w: &mut Window, cx: &mut Cx) -> Option<Stateful<Div>> {
        let p = self.popup.emoji.as_ref()?;
        let c = self.colors;
        let query = p.query.read(cx);
        let focus = query.focus_handle(cx).is_focused(w);
        let browsing = query.value().trim().is_empty();
        let mut view = popup("emoji", 336., c)
            .max_w(px(336.).min(w.viewport_size().width - px(24.)))
            .p(px(10.4))
            .rounded(px(16.))
            .gap(px(7.))
            .child(
                row()
                    .h(px(35.2))
                    .flex_none()
                    .relative()
                    .bg(c.card)
                    .border_1()
                    .border_color(c.seam)
                    .rounded(px(9.))
                    .when(focus, |s| {
                        s.child(
                            div()
                                .absolute()
                                .inset(px(-5.))
                                .rounded(px(12.))
                                .border_2()
                                .border_color(c.accent),
                        )
                    })
                    .child(
                        div().flex_1().child(
                            Input::new(&p.query)
                                .aria_label(tr("emojiSearch"))
                                .appearance(false)
                                .bordered(false)
                                .text_size(ty::BODY.size()),
                        ),
                    )
                    .when(!query.value().is_empty(), |v| {
                        v.child(
                            tool("clear-emoji", "x", c, cx, |a, w, cx| {
                                if let Some(p) = &a.popup.emoji {
                                    p.query.update(cx, |s, cx| {
                                        s.set_value("", w, cx);
                                        s.focus(w, cx)
                                    })
                                }
                            })
                            .tool_label(tr("clearSearch")),
                        )
                    }),
            );
        let mut tabs = row()
            .mt(px(1.))
            .bg(c.bg)
            .rounded(px(10.))
            .h(px(32.))
            .flex_none();
        for (i, icon) in GROUPS.into_iter().enumerate() {
            let label = p
                .data
                .as_ref()
                .and_then(|d| d.groups.get(i))
                .cloned()
                .unwrap_or_default();
            tabs = tabs.child(
                action(("category", i), cx, move |a, w, cx| {
                    if let Some(p) = &mut a.popup.emoji {
                        p.group = i;
                        p.query.update(cx, |s, cx| s.set_value("", w, cx));
                        p.filter(cx);
                        a.focus.focus(w, cx)
                    }
                })
                .role(gpui::Role::Button)
                .aria_label(label.clone())
                .aria_selected(browsing && p.group == i)
                .rounded(px(8.))
                .h_full()
                .flex_1()
                .justify_center()
                .text_size(ty::ITEM.size())
                .hover(move |s| s.bg(c.selected))
                .when(browsing && p.group == i, |v| v.bg(c.card).shadow_sm())
                .child(icon)
                .tooltip(move |w, cx| {
                    gpui_component::tooltip::Tooltip::new(label.clone()).build(w, cx)
                }),
            )
        }
        let n = p.matches.len().div_ceil(COLUMNS);
        view = view.child(tabs);
        if n == 0 {
            view = view.child(
                label(
                    tr(if p.data.is_some() {
                        "emojiEmpty"
                    } else {
                        "loading"
                    }),
                    ty::BODY,
                    c.sub,
                )
                .p(px(14.))
                .text_center(),
            )
        } else {
            let height = (CELL * n as f32 - 2.)
                .min(192.)
                .min(f32::from(w.viewport_size().height) * 0.30);
            let gutter = if !cx.should_auto_hide_scrollbars() && CELL * n as f32 - 2. > height {
                15.
            } else {
                0.
            };
            let key = format!("emoji-width-{}-{}", p.group, query.value());
            let widest = *w
                .use_keyed_state(key, cx, |w, _| p.last_column_width(w))
                .read(cx);
            let panel = 336f32.min(f32::from(w.viewport_size().width) - 24.);
            let width = (panel - 22.8 - gutter).round();
            let cell = (width + 2.) / COLUMNS as f32 - 2.;
            let overflow = (widest - cell).ceil().max(0.);
            let bottom = if overflow > 0. && !cx.should_auto_hide_scrollbars() {
                15.
            } else {
                0.
            };
            // UniformList rounds the measured row height before multiplying.
            // Position only visible rows against one fractional origin instead.
            let first = (f32::from(-p.scroll.offset().y) / CELL).floor() as usize;
            let end = (first + (height / CELL).ceil() as usize + 2).min(n);
            let grid = div()
                .id("emoji-grid")
                .overflow_scroll()
                .track_scroll(&p.scroll)
                .size_full()
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .w(px(width + overflow))
                        .h(px(CELL * n as f32 - 2.))
                        .children((first.saturating_sub(1)..end).map(|i| {
                            self.emoji_row(i, w, cx)
                                .w(px(width))
                                .absolute()
                                .top(px(i as f32 * CELL))
                        })),
                );
            view = view.child(
                col()
                    .relative()
                    .overflow_hidden()
                    .flex_none()
                    .w_full()
                    .pr(px(gutter))
                    .pb(px(bottom))
                    .h(px(height))
                    .child(grid)
                    .child(viewport_tracks(&p.scroll, gutter, bottom)),
            );
        }
        let place = anchored()
            .attach(self.popup.trigger, Anchor::BottomLeft)
            .anchor(Anchor::TopLeft)
            .offset(point(px(0.), px(6.)))
            .snap_to_window_with_margin(px(12.));
        Some(
            click_area("close-emoji", cx, Self::close_emoji)
                .absolute()
                .inset_0()
                .cursor_default()
                .occlude()
                .child(place.child(view)),
        )
    }
    fn emoji_row(&self, index: usize, w: &Window, cx: &Cx) -> Div {
        let mut line = div()
            .grid()
            .grid_cols(COLUMNS as u16)
            .items_center()
            .w_full()
            .h(px(CELL - 2.))
            .flex_none()
            .gap(px(2.));
        let Some(p) = &self.popup.emoji else {
            return line;
        };
        let Some(d) = &p.data else { return line };
        let c = self.colors;
        for slot in index * COLUMNS..((index + 1) * COLUMNS).min(p.matches.len()) {
            let item = &d.choices[p.matches[slot]];
            let hint = item.label.clone();
            let run = w.text_style().to_run(item.icon.len());
            let shaped =
                w.text_system()
                    .shape_line(item.icon.clone().into(), px(19.2), &[run], None);
            // New Unicode releases can precede the system's color emoji font.
            let missing = shaped
                .runs
                .iter()
                .flat_map(|r| r.glyphs.iter())
                .any(|g| g.id.0 == 0)
                || cfg!(target_os = "macos")
                    && item.icon.chars().count() == 1
                    && item.icon.len() == 4
                    && !shaped
                        .runs
                        .iter()
                        .any(|r| r.glyphs.iter().any(|g| g.is_emoji));
            line = line.child(
                action(("emoji", slot), cx, move |a, w, cx| {
                    a.choose_emoji(slot, w, cx)
                })
                .justify_center()
                .rounded(px(8.))
                .role(gpui::Role::Button)
                .aria_label(hint.clone())
                .aria_selected(item.icon == p.value)
                .w_full()
                .h(px(CELL - 2.))
                .typography(ty::EMOJI)
                .when(item.icon == p.value, |s| s.bg(c.selected))
                .when(p.hover == Some(slot), |s| s.bg(c.accent.opacity(0.14)))
                .hover(move |s| s.bg(c.weak))
                .when(missing, |s| {
                    s.child(label(hint.clone(), ty::FINE_PRINT, c.sub))
                })
                .when(!missing, |s| s.child(item.icon.clone()))
                .tooltip(move |w, cx| {
                    gpui_component::tooltip::Tooltip::new(hint.clone()).build(w, cx)
                }),
            )
        }
        line
    }
}
#[cfg(test)]
mod tests {
    use super::catalog;
    #[test]
    fn same_glyphs_across_translations() {
        let zh = catalog("zh-CN").unwrap();
        let en = catalog("en").unwrap();
        assert!(zh.choices.len() > 3900);
        assert_eq!(zh.choices.len(), en.choices.len());
        assert_eq!(zh.groups.len(), 10);
        assert!(
            zh.choices
                .iter()
                .any(|e| e.icon == "🐳" && e.search.contains("鲸") && e.search.contains("whale"))
        );
        assert!(zh.choices.iter().any(|e| e.icon == "👨🏿‍🏭"));
    }
}
