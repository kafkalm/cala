use super::*;
mod layout;
pub(crate) mod motion;
use gpui_base::Scrollbar;
use gpui_component::scroll::{ScrollableElement, ScrollbarAxis};
use layout::Card;
pub(crate) use layout::Layout;

const LANES: [&str; 3] = ["boardNeedsYou", "boardWorking", "boardDone"];
const ICONS: [&str; 3] = ["diamond", "circle-dashed", "circle-check"];

// scrollbar-color on the board column is inherited by its nested roster.
pub(super) fn board_bar(bar: Scrollbar) -> Scrollbar {
    bar.viewport_from_layout().styles(|s| {
        s.track(|t| t.bg(transparent_black()).border_color(transparent_black()))
            .thumb(|t| t.bg(rgb(0x6e8694).opacity(0.4)))
    })
}

impl Cala {
    pub(crate) fn sidebar_width(&self, w: &Window) -> f32 {
        if self.prefs.compact {
            60.
        } else {
            (f32::from(w.viewport_size().width) * 0.18).clamp(220., 236.)
        }
    }
    pub(crate) fn sidebar(&self, w: &mut Window, cx: &mut Cx) -> Div {
        let c = self.colors;
        let rail = self.prefs.compact;
        let width = self.sidebar_width(w);
        let settings = matches!(self.page, Page::Settings(_)) && !self.full_bot();
        let logo = self.brand_theme(w, cx);
        let nav = col()
            .w(px(width))
            .flex_none()
            .h_full()
            .px(px(if rail { 8. } else { 12. }))
            .pb(px(12.));
        let space = self.space();
        let switch = row()
            .h(px(if rail { 70. } else { 40. }))
            .when(rail, |v| v.flex_col())
            .mt(px(4.))
            .mb(px(12.))
            .p(px(4.))
            .flex_none()
            .bg(c.surface)
            .border_1()
            .border_color(c.line)
            .rounded(px(10.))
            .child(
                trigger("spaces", cx, Self::open_spaces)
                    .flex_1()
                    .h_full()
                    .when(rail, |v| v.w(px(36.)).h(px(30.)).justify_center())
                    .when(!rail, |v| v.px(px(7.)))
                    .gap(px(5.))
                    .rounded(px(7.))
                    .when(self.panel == Some(Panel::Spaces), |v| v.bg(c.weak))
                    .hover(move |s| s.bg(c.selected))
                    .child(label(
                        first(space.s("icon"), "🏝️").to_string(),
                        ty::SPACE_NAME,
                        c.text,
                    ))
                    .when(!rail, |v| {
                        v.child(label(space.s("name").to_string(), ty::SPACE_NAME, c.text).flex_1())
                            .child(icon("chevrons-up-down@1.7", 14., c.sub))
                    }),
            )
            .child(
                tool("space-settings", "settings-2@1.7", c, cx, |a, w, cx| {
                    a.go(Page::Settings(5), w, cx)
                })
                .tool_label(tr("spaceSettings"))
                .size(px(30.))
                .when(!rail, |v| v.ml(px(4.)))
                .when(rail, |v| v.w(px(36.))),
            );
        let projects = self.project_tree(w, cx);
        nav.child(
            row()
                .px(px(2.))
                .h(px(if rail { 87. } else { 60. }))
                .when(rail, |v| v.flex_col().pt(px(8.)))
                .flex_none()
                .gap(px(4.))
                .child(logo)
                .when(!rail, |v| {
                    v.child(
                        svg()
                            .path("brand.svg")
                            .w(px(50.))
                            .h(px(32.))
                            .text_color(c.text),
                    )
                })
                .when(!rail, |v| v.child(spacer()))
                .child(
                    tool_sized(
                        "toggle-nav",
                        if rail {
                            "panel-left-open@1.7"
                        } else {
                            "panel-left-close@1.7"
                        },
                        17.,
                        c,
                        cx,
                        |a, _, _| {
                            a.prefs.compact = !a.prefs.compact;
                            a.prefs.save()
                        },
                    )
                    .tool_label(tr(if rail {
                        "expandNavigation"
                    } else {
                        "collapseNavigation"
                    }))
                    .size(px(30.)),
                ),
        )
        .child(switch)
        .child(projects)
        .when_some(self.move_notice(cx), |v, n| v.child(n))
        .when(rail, |v| v.child(div().h(px(8.)).flex_none()))
        .child(separator(c))
        .when(!rail, |v| v.children(self.quota_rows(false, cx)))
        .child(
            row()
                .when(rail, |v| {
                    v.flex_col().pt(px(8.)).children(self.quota_rows(true, cx))
                })
                .flex_none()
                .justify_around()
                .gap(px(4.))
                .child(self.statistics_button(cx))
                .child(
                    tool_sized(
                        "resources",
                        "activity@1.75",
                        17.,
                        if self.monitor.hot() {
                            Colors {
                                sub: c.attention,
                                ..c
                            }
                        } else {
                            c
                        },
                        cx,
                        |a, w, cx| a.show(Panel::Resources, w, cx),
                    )
                    .tool_label(tr("resourceMonitor"))
                    .size(px(36.)),
                )
                .child(
                    tool_sized(
                        "settings",
                        "settings@1.75",
                        17.,
                        if settings {
                            Colors { sub: c.info, ..c }
                        } else {
                            c
                        },
                        cx,
                        |a, w, cx| {
                            a.go(
                                if matches!(a.page, Page::Settings(_)) && !a.full_bot() {
                                    Page::Board
                                } else {
                                    Page::Settings(0)
                                },
                                w,
                                cx,
                            )
                        },
                    )
                    .tool_label(tr("userSettings"))
                    .size(px(36.))
                    .when(settings, |v| v.bg(statistics::selected(c))),
                ),
        )
    }
    pub(crate) fn project_item(
        &self,
        id: &str,
        name: &str,
        symbol: &str,
        counts: Counts,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Stateful<Div> {
        let rail = self.prefs.compact;
        let c = self.colors;
        let selected = matches!(self.page, Page::Board | Page::Archive | Page::Schedules)
            && self.prefs.project == id;
        let target = self.project_target(id, name, w, cx);
        let focused = target.handle.contains_focused(w, cx);
        let group = SharedString::from(format!("project-{id}"));
        let (pid, settings, add) = (id.to_owned(), id.to_owned(), id.to_owned());
        let active = !rail && !id.is_empty() && counts.badges() > 0;
        let mut line = row()
            .gap(px(8.))
            .h(px(22.))
            .w_full()
            .when(rail, |v| v.justify_center());
        let symbol_box = row().flex_none().justify_center().w(px(17.));
        line = line.child(match symbol {
            "layout-grid" => symbol_box.child(icon("layout-grid@1.7", 16., c.text)),
            "📁" => symbol_box.child(icon("folder@1.7", 16., c.sub)),
            "lightbulb" => symbol_box.child(icon("lightbulb@1.7", 16., c.text)),
            _ => symbol_box.child(
                label(symbol.to_owned(), ty::COMPACT_ITEM, c.text)
                    .when(selected, |v| v.font_weight(FontWeight::SEMIBOLD))
                    .flex_none(),
            ),
        });
        if !rail {
            line = line
                .child(
                    label(name.to_owned(), ty::BODY, c.text)
                        .min_w_0()
                        .truncate()
                        .when(selected, |v| v.font_weight(FontWeight::SEMIBOLD))
                        .flex_1(),
                )
                .child(
                    label(
                        navigation::badge(counts.total),
                        ty::META,
                        if selected { c.sub } else { c.muted },
                    )
                    .font_features(tabular_numbers())
                    .when(selected, |v| v.font_weight(FontWeight::MEDIUM))
                    .when(!id.is_empty(), |v| {
                        v.when(focused, |v| v.invisible())
                            .group_hover(group.clone(), |s| s.invisible())
                    }),
                );
            if !id.is_empty() {
                line = line.child(
                    row()
                        .absolute()
                        .right(px(-5.))
                        .when(!focused, |s| s.invisible())
                        .group_hover(group.clone(), |s| s.visible())
                        .child(
                            tool(
                                format!("project-menu-{id}"),
                                "ellipsis",
                                c,
                                cx,
                                move |a, w, cx| {
                                    a.project_menu(
                                        &settings,
                                        w.mouse_position() + point(px(-10.), px(17.)),
                                        w,
                                        cx,
                                    )
                                },
                            )
                            .tool_label(format!("{}{name}", tr("moreOptionsFor"))),
                        )
                        .child(
                            tool(
                                format!("project-new-{id}"),
                                "plus",
                                c,
                                cx,
                                move |a, w, cx| a.new_topic(Some(add.clone()), w, cx),
                            )
                            .tool_label(format!("{} · {name}", tr("newTopic"))),
                        ),
                )
            }
        }
        let entry = action(group.clone(), cx, move |a, w, cx| {
            a.select_project_row(&pid, w, cx)
        })
        .track_focus(&target.handle)
        .aria_label(name.to_owned())
        .relative()
        .group(group)
        .flex_col()
        .justify_center()
        .flex_none()
        .px(px(10.))
        .h(px(if active { 61. } else { 36. }))
        .rounded(px(9.))
        .gap(px(4.))
        .when(selected, |v| v.bg(c.selected))
        .hover(move |s| s.bg(c.selected))
        .child(line)
        .when(active, |v| v.child(super::navigation::badges(counts, c)))
        .when(
            rail && !id.is_empty() && counts.attention + counts.unread + counts.active > 0,
            |v| v.child(super::navigation::indicator(counts, c)),
        );
        self.enable_project(entry, id, name, target, cx)
    }

    pub(crate) fn toolbar(&self, _: &Window, cx: &Cx) -> Div {
        let c = self.colors;
        let count = self.board.activity.count;
        let mut tools_hint = tr("toolsWorkspace");
        if self.global_shortcuts() && !self.prefs.binding("tools").is_empty() {
            tools_hint.push_str(&format!(" ({})", self.prefs.hint("tools")));
        }
        row()
            .w_full()
            .flex_none()
            .h(px(60.))
            .gap(px(8.))
            .pl(px(16.))
            .pr(px(32.))
            .child(
                action("search", cx, |a, w, cx| a.show(Panel::Search, w, cx))
                    .aria_label(tr("goToOrStartWork"))
                    .aria_expanded(self.panel == Some(Panel::Search))
                    .flex_initial()
                    .w(px(600.))
                    .h(px(36.))
                    .rounded(px(10.))
                    .px(px(12.))
                    .gap(px(10.))
                    .border_1()
                    .border_color(c.line)
                    .bg(c.surface)
                    .hover(move |s| s.border_color(c.seam))
                    .child(icon("search", 15., c.sub))
                    .child(label(tr("goToOrStartWork"), ty::FIELD, c.sub).flex_1())
                    .when(!self.prefs.binding("search").is_empty(), |v| {
                        v.child(
                            label(self.prefs.hint("search"), ty::META, c.sub)
                                .font_family(MONO)
                                .bg(c.card)
                                .border_1()
                                .border_color(c.line)
                                .rounded(px(5.))
                                .py(px(2.))
                                .px(px(4.)),
                        )
                    }),
            )
            .child(spacer())
            .child(
                trigger("notifications", cx, |a, w, cx| {
                    a.show(Panel::Notifications, w, cx)
                })
                .aria_label(if count == 0 {
                    tr("activity")
                } else {
                    format!("{} · {count}", tr("activity"))
                })
                .aria_expanded(self.panel == Some(Panel::Notifications))
                .size(px(36.))
                .justify_center()
                .flex_none()
                .rounded(px(9.))
                .hover(move |s| s.bg(c.selected))
                .when(self.panel == Some(Panel::Notifications), |v| {
                    v.border_1()
                        .border_color(c.attention.opacity(0.28))
                        .bg(c.attention.opacity(0.07))
                })
                .child(icon(
                    "bell@1.75",
                    19.,
                    if self.panel == Some(Panel::Notifications) {
                        c.attention
                    } else {
                        c.sub
                    },
                ))
                .when(count > 0, |v| {
                    v.child(
                        row()
                            .absolute()
                            .top(px(-2.))
                            .right_0()
                            .h(px(16.))
                            .min_w(px(16.))
                            .justify_center()
                            .px(px(3.))
                            .rounded_full()
                            .bg(c.attention)
                            .child(label(navigation::badge(count), ty::META_HEADING, c.ink)),
                    )
                }),
            )
            .child(divider(c))
            .child(
                row()
                    .rounded(px(10.))
                    .when(self.voice.armed(), |v| v.bg(c.selected))
                    .child(self.bot_trigger(cx))
                    .children(self.bot_recording(cx)),
            )
            .child(
                tool_sized(
                    "tools",
                    "panels-top-left@1.75",
                    19.,
                    if self.global_tools {
                        Colors { sub: c.info, ..c }
                    } else {
                        c
                    },
                    cx,
                    Self::toggle_global_tools,
                )
                .tool_label(tools_hint)
                .aria_label(tr("toolsWorkspace"))
                .aria_expanded(self.global_tools)
                .size(px(36.))
                .rounded(px(10.))
                .when(self.global_tools, |v| {
                    v.bg(c.card.blend(c.info.opacity(0.1)))
                        .border_1()
                        .border_color(c.info.opacity(0.3))
                }),
            )
    }
    pub(crate) fn project_page_heading(
        &self,
        symbol: &str,
        title: &str,
        project: Option<&str>,
        cx: &Cx,
    ) -> Div {
        let c = self.colors;
        row()
            .gap(px(10.))
            .min_w_0()
            .flex_1()
            .child(
                tool_sized("back-to-board", "arrow-left", 17., c, cx, |a, w, cx| {
                    a.go(Page::Board, w, cx)
                })
                .tool_label(tr("backToBoard"))
                .size(px(32.))
                .ml(px(-6.)),
            )
            .child(icon(symbol, 19., c.sub))
            .child(label(tr(title), ty::BRAND, c.text).ml(px(-2.)).flex_none())
            .when_some(project, |v, id| {
                v.child(
                    row()
                        .gap(px(4.))
                        .min_w_0()
                        .rounded(px(7.))
                        .px(px(9.))
                        .py(px(3.))
                        .bg(c.text.opacity(0.05))
                        .child(icon("folder", 13.5, c.sub))
                        .child(
                            label(
                                self.project_label(self.board.project(id)),
                                ty::ITEM_HINT,
                                c.sub,
                            )
                            .min_w_0(),
                        ),
                )
            })
    }
    pub(crate) fn board_view(&self, w: &mut Window, cx: &Cx) -> Div {
        let c = self.colors;
        let pid = &self.prefs.project;
        let all = pid.is_empty();
        let heading = if all {
            tr("allProjects")
        } else if self.space().s("inspiration_id") == pid {
            tr("inspiration")
        } else {
            self.board.project(pid).s("name").to_owned()
        };
        let project_action = |id: &'static str, glyph: &str, title: &str, page| {
            tool_sized(id, glyph, 18., c, cx, move |a, w, cx| a.go(page, w, cx))
                .tool_label(tr(title))
                .size(px(36.))
                .rounded(px(8.))
        };
        let header = row()
            .flex_none()
            .h(px(34.))
            .mb(px(12.))
            .pb(px(2.))
            .px(px(6.))
            .gap(px(8.))
            .child(label(heading, ty::PAGE, c.text).pb(px(4.)))
            .when(!all, |v| {
                // The two button insets already provide the space between glyphs.
                v.child(
                    row()
                        .flex_none()
                        .ml(px(2.))
                        .child(project_action("radar", "radar", "radar", Page::Radar))
                        .child(project_action(
                            "project-schedules",
                            "calendar-clock",
                            "botSchedules",
                            Page::Schedules,
                        )),
                )
            })
            .child(spacer())
            .child(self.meter_bar(w, cx))
            .child(
                trigger("board-menu", cx, |a, w, cx| {
                    a.popup.option = None;
                    a.show(Panel::BoardMenu, w, cx)
                })
                .role(gpui::Role::Button)
                .aria_label(tr("boardMenu"))
                .aria_expanded(self.panel == Some(Panel::BoardMenu))
                .size(px(36.))
                .flex_none()
                .justify_center()
                .rounded(px(8.))
                .hover(move |s| s.bg(c.selected))
                .when(self.panel == Some(Panel::BoardMenu), |v| {
                    v.border_1()
                        .border_color(c.info.opacity(0.32))
                        .bg(c.info.opacity(0.12))
                })
                .child(icon(
                    "ellipsis",
                    18.,
                    if self.panel == Some(Panel::BoardMenu) {
                        c.accent
                    } else {
                        c.sub
                    },
                )),
            )
            .child(
                workspace_button("topic-create", "plus", "newTopic", c, cx, |a, w, cx| {
                    a.new_topic(None, w, cx)
                })
                .font_weight(FontWeight::SEMIBOLD),
            );
        // The session rail overlays the board. Keep lane widths and measured
        // card heights stable through both directions of the fullscreen slide.
        let column = ((self.workspace_width(w) - 44.) / 3.).max(248.);
        let narrow = column <= 248.;
        let grid_left = self.sidebar_width(w) + 11.;
        // Like the desktop stage wash, fade over 165 logical pixels regardless of window height.
        let lane_height = f32::from(w.viewport_size().height)
            - 129.
            - if narrow { scrollbar_gutter(cx) } else { 0. };
        let fade = (165. / lane_height.max(165.)).min(1.);
        let grid = row()
            .id(SharedString::from(format!("lanes-{pid}")))
            .overflow_x_scroll()
            .track_scroll(&self.board_layout.horizontal)
            .when(narrow, |v| v.pb(px(scrollbar_gutter(cx))))
            .flex_1()
            .min_h_0()
            .gap(px(12.))
            .children(self.board_layout.lanes.iter().enumerate().map(|(i, lane)| {
                let scroll = &lane.list;
                let tone = c.lane(i);
                let n = self.board_layout.topic_count(i);
                let filtered = i == 2 && self.board_layout.filtered();
                let unmerged = self.board_layout.unmerged;
                let gutter = if scroll.max_offset_for_scrollbar().y > px(0.) {
                    scrollbar_gutter(cx)
                } else {
                    0.
                };
                // Snap both grid boundaries, not three equal lengths. A
                // fractional sidebar can put the middle lane on a different
                // device pixel even at an integer window width.
                let left = grid_left + i as f32 * (column + 12.);
                let span = w.pixel_snap(px(left + column)) - w.pixel_snap(px(left));
                let width = f32::from(span) - 2. - gutter;
                let content = list(
                    scroll.clone(),
                    cx.processor(move |app, ix: usize, w, cx| {
                        let Some(index) = app.board_layout.card(i, ix) else {
                            return div().into_any_element();
                        };
                        let (id, row) = match index {
                            Card::Topic(k) => {
                                let topic = &app.board.data["topics"][k];
                                (
                                    topic.s("id"),
                                    app.card(
                                        topic,
                                        width,
                                        f32::from(w.viewport_size().height),
                                        w,
                                        cx,
                                    ),
                                )
                            }
                            Card::Undo(k) => (app.receipts[k].id.as_str(), app.receipt(k, cx)),
                        };
                        motion::Row {
                            key: format!("column-{i}-{filtered}-{id}").into(),
                            easing: motion::BOARD,
                            index: ix,
                            receipt: matches!(index, Card::Undo(_)),
                            item: col()
                                .w_full()
                                .flex_none()
                                .px(px(10.))
                                .pb(px(12.))
                                .child(row)
                                .into_any_element(),
                        }
                        .into_any_element()
                    }),
                )
                .flex_1()
                .w_full();
                let top = if c.dark {
                    [0x232120, 0x212124, 0x202222][i]
                } else {
                    [0xf6f3f1, 0xeff2f7, 0xf0f4f2][i]
                };
                self.review_lane(
                    col()
                        .flex_none()
                        .w(span)
                        .h_full()
                        .rounded(px(14.))
                        .overflow_hidden()
                        .bg(linear_gradient(
                            180.,
                            linear_color_stop(rgb(top), 0.),
                            linear_color_stop(c.lane_bg(), fade),
                        ))
                        .border_1()
                        .border_color(if c.dark {
                            gpui::white().opacity(0.03)
                        } else {
                            c.seam.opacity(0.52)
                        })
                        .child(
                            row()
                                .h(px(60.))
                                .flex_none()
                                .pb(px(4.))
                                .px(px(14.))
                                .gap(px(8.))
                                .child(icon(ICONS[i], 19., tone))
                                .child(label(tr(LANES[i]), ty::SECTION, c.text))
                                .child(spacer())
                                .when(i == 2 && unmerged > 0, |v| {
                                    let color = if filtered { c.text } else { c.sub };
                                    v.child(
                                        action("unmerged-filter", cx, |a, _, _| {
                                            a.board_layout.toggle_done(&a.board, &a.prefs.project);
                                        })
                                        .tool_label(tr("gitUnmerged"))
                                        .font_weight(FontWeight::MEDIUM)
                                        .font_features(tabular_numbers())
                                        .switch_label(
                                            format!("{} {unmerged}", tr("gitUnmerged")),
                                            filtered,
                                        )
                                        .min_w_0()
                                        .h(px(26.))
                                        .gap(px(4.))
                                        .px(px(8.))
                                        .rounded(px(7.))
                                        .border_1()
                                        .border_color(if filtered {
                                            c.seam
                                        } else {
                                            transparent_black()
                                        })
                                        .when(filtered, |v| v.bg(c.selected))
                                        .hover(move |v| v.bg(c.selected))
                                        .child(icon("git-branch", 14., color))
                                        .child(
                                            label(tr("gitUnmerged"), ty::CONTROL, color)
                                                .min_w_0()
                                                .truncate(),
                                        )
                                        .child(
                                            label(unmerged.to_string(), ty::CONTROL, color)
                                                .flex_none(),
                                        ),
                                    )
                                })
                                .child(
                                    div()
                                        .id(("lane-count", i))
                                        .when(filtered, |v| v.opacity(0.65))
                                        .child(RollingCount {
                                            value: n,
                                            color: c.text,
                                            stage: Some(tone),
                                        }),
                                ),
                        )
                        .child({
                            let lane = col()
                                .relative()
                                .flex_1()
                                .min_h_0()
                                .w_full()
                                .id(("lane-body", i))
                                .pr(px(gutter))
                                .child(content);
                            // .stage-cards extends 4px into the column’s 10px inset.
                            // Draw its tinted thin thumb inside that same scrollport.
                            let bar = board_bar(Scrollbar::vertical(scroll).id(("lane-scroll", i)));
                            Scrollbar::bind_scroll_parent(
                                lane,
                                std::rc::Rc::new(scroll.clone()),
                                ScrollbarAxis::Vertical,
                            )
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .right(px(6.))
                                    .top(px(-2.))
                                    .child(bar),
                            )
                        }),
                    i,
                    cx,
                )
            }));
        col()
            .flex_1()
            .h_full()
            .px(px(10.))
            .pt(px(12.))
            .pb(px(10.))
            .child(header)
            .child(
                col()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(grid)
                    .horizontal_scrollbar(&self.board_layout.horizontal),
            )
    }
}
