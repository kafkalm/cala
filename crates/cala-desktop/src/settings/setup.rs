use super::*;
use std::sync::Arc;

pub(super) struct Backdrop {
    clear: Arc<RenderImage>,
    soft: Arc<RenderImage>,
}
pub(super) fn texture(mut data: image::RgbaImage) -> Arc<RenderImage> {
    for pixel in data.as_flat_samples_mut().samples.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2)
    }
    Arc::new(RenderImage::new([image::Frame::new(data)]))
}
impl Backdrop {
    fn decode(dark: bool) -> anyhow::Result<Self> {
        let source = Assets
            .load(if dark { "night.jpg" } else { "day.png" })?
            .unwrap();
        let data = image::load_from_memory(source.as_ref())?.into_rgba8();
        // Both surfaces share the same crop. A 1/8-scale blur needs only a
        // small second texture and does not run when a user scrolls the list.
        let small = image::RgbaImage::from_fn(data.width() / 8, data.height() / 8, |x, y| {
            *data.get_pixel(8 * x + 4, 8 * y + 4)
        });
        Ok(Self {
            clear: texture(data),
            soft: texture(image::imageops::blur(&small, 3.)),
        })
    }
}
fn tint(top: u32, bottom: u32) -> Background {
    linear_gradient(
        180.,
        linear_color_stop(rgba(top), 0.),
        linear_color_stop(rgba(bottom), 1.),
    )
}
fn wash(colors: &[(f32, u32)]) -> Div {
    let mut layers = col().absolute().inset_0();
    for pair in colors.windows(2) {
        layers = layers.child(
            div()
                .flex_none()
                .w_full()
                .h(relative(pair[1].0 - pair[0].0))
                .bg(tint(pair[0].1, pair[1].1)),
        )
    }
    layers
}
impl Cala {
    // Setup uses the desktop palette, without the workspace's translucent edges.
    pub(super) fn setup_or_workspace_colors(&self) -> Colors {
        let mut c = self.colors;
        if matches!(self.page, Page::Setup(_)) {
            c.seam = if c.dark {
                rgb(0x3c3c40).into()
            } else {
                Hsla::from(rgb(0x1c1c24)).opacity(0.16)
            };
        }
        c
    }
    pub(crate) fn release_backdrop(&mut self) {
        self.preferences.background_theme = None;
        self.preferences.backdrop = None;
    }
    pub(crate) fn ensure_backdrop(&mut self, w: &mut Window, cx: &mut Cx) {
        let dark = self.colors.dark;
        if self.preferences.background_theme == Some(dark) {
            return;
        }
        self.preferences.background_theme = Some(dark);
        let task = cx.background_spawn(async move { Backdrop::decode(dark) });
        cx.spawn_in(w, async move |this, cx| {
            if let Ok(result) = task.await {
                let _ = this.update(cx, |a, cx| {
                    if !matches!(a.page, Page::Setup(_)) || a.colors.dark != dark {
                        return;
                    }
                    a.preferences.backdrop = Some(cx.new(|cx| {
                        cx.on_release(|b: &mut Backdrop, cx| {
                            cx.drop_image(b.clear.clone(), None);
                            cx.drop_image(b.soft.clone(), None);
                        })
                        .detach();
                        result
                    }));
                    cx.notify()
                });
            }
        })
        .detach();
    }
    pub(super) fn setup_data(&mut self, w: &mut Window, cx: &mut Cx) {
        self.ensure_backdrop(w, cx);
        self.inspect_software(false, w, cx);
        if self.page == Page::Setup(1) {
            self.account_data(w, cx)
        }
        if self.page == Page::Setup(2) && cfg!(target_os = "macos") {
            self.check_permissions(w, cx)
        }
    }
    pub(super) fn setup_tab(&mut self, step: usize, tab: usize, w: &mut Window, cx: &mut Cx) {
        if step != 1 && self.preferences.accounts.edit.is_some() {
            self.cancel_account(w, cx)
        }
        self.page = Page::Setup(step);
        self.panel = None;
        self.preferences.tab = tab;
        self.error.clear();
        self.focus.focus(w, cx);
        if step == 1 {
            self.account_data(w, cx)
        }
        if step == 2 && cfg!(target_os = "macos") {
            self.check_permissions(w, cx)
        }
        cx.notify()
    }
    fn setup_nav(&self, step: usize, w: &Window, cx: &Cx) -> Div {
        let c = self.setup_or_workspace_colors();
        let mut left = col()
            .relative()
            .h_full()
            .flex_none()
            .w(relative(0.35))
            .border_r_1()
            .border_color(c.seam)
            .overflow_hidden();
        let theme = if c.dark {
            [0x263c5626, 0x55749030, 0x7193ab40, 0x152738ad, 0x101d2aeb]
        } else {
            [0xf7f8fb12, 0xf7f8fb08, 0xf3f7fa10, 0xf7f8faad, 0xf7f8faeb]
        };
        let text = rgb(if c.dark { 0xe9f3fc } else { 0x30353a });
        left = left
            .child(wash(&[
                (0., theme[0]),
                (0.35, theme[1]),
                (0.55, theme[2]),
                (0.81, theme[3]),
                (1., theme[4]),
            ]))
            .child(
                col()
                    .px(px(32.))
                    .pt(px(38.))
                    .gap(px(12.))
                    .child(
                        svg()
                            .path("brand.svg")
                            .w(px(125.))
                            .h(px(80.))
                            .text_color(text),
                    )
                    .child(
                        label(tr("setUpYourWorkspace"), ty::CAPTION, text.into())
                            .pl(px(4.))
                            .pt(px(1.)),
                    ),
            )
            .child(spacer());
        let mut nav = col()
            .id("setup-steps")
            .role(gpui::Role::Navigation)
            .aria_label(tr("setupProgress"))
            .flex_none()
            .px(px(20.))
            .gap(px(8.));
        for (i, key) in ["setupEnvironment", "accountsAPI", "desktopPermissions"]
            .into_iter()
            .enumerate()
        {
            let active = i == step;
            let color = if active {
                c.text
            } else if c.dark {
                rgb(0xc2c8cc).into()
            } else {
                rgb(0x626971).into()
            };
            let number = row()
                .size(px(26.))
                .justify_center()
                .rounded_full()
                .border_1()
                .border_color(rgba(0x9ba1a977))
                .when(active, |v| {
                    v.bg(if c.dark { rgb(0x43556b) } else { rgb(0xd7e7e8) })
                        .border_color(transparent_black())
                })
                .when(i < step, |v| v.child(icon("check", 15., color)))
                .when(i >= step, |v| {
                    v.child(label((i + 1).to_string(), ty::CAPTION, color))
                });
            nav = nav.child(
                action(("step", i), cx, move |a, w, cx| {
                    a.setup_tab(i, a.preferences.tab, w, cx)
                })
                .aria_label(tr(key))
                .aria_selected(active)
                .h(px(if i == 2 { 62. } else { 56. }))
                .rounded(px(10.))
                .gap(px(12.))
                .px(px(16.))
                .border_1()
                .border_color(transparent_black())
                .when(!active, |v| v.hover(move |v| v.bg(c.card.opacity(0.28))))
                .when(active, |v| {
                    v.bg(rgba(if c.dark { 0x30353be6 } else { 0xf3fafac7 }))
                        .border_color(rgba(if c.dark { 0x4b5058ff } else { 0xffffffed }))
                })
                .child(number)
                .child(
                    col()
                        .gap(px(2.))
                        .child(label(tr(key), ty::FIELD, color))
                        .when(i == 2, |v| {
                            v.child(label(tr("optional"), ty::FINE_NOTE, color))
                        }),
                ),
            );
        }
        let lang = language(&self.prefs.locale);
        let locale = trigger("language", cx, |a, w, cx| a.open_choices("language", w, cx))
            .aria_label(format!("{} · {}", tr("language"), lang))
            .aria_expanded(matches!(&self.panel, Some(Panel::Preference(key)) if key == "language"))
            .h(px(32.))
            .min_w(px(118.))
            .rounded_full()
            .gap(px(8.))
            .px(px(10.))
            .border_1()
            .border_color(c.seam.opacity(0.7))
            .bg(c.card.opacity(0.29))
            .hover(move |v| v.bg(c.card.opacity(0.6)))
            .child(flag(&self.prefs.locale))
            .child(label(lang, ty::CAPTION, c.text))
            .child(icon("chevron-up", 12., c.sub));
        left.child(nav).child(
            row()
                .flex_none()
                .h(px(72.))
                .px(px(28.))
                .gap(px(12.))
                .child(self.sky(w, cx))
                .child(locale),
        )
    }
    fn setup_header(&self, step: usize, cx: &Cx) -> Div {
        let c = self.setup_or_workspace_colors();
        let refresh = tool("setup-reload", "refresh-cw", c, cx, move |a, w, cx| {
            if step == 2 && cfg!(target_os = "macos") {
                a.check_permissions(w, cx)
            } else {
                a.inspect_software(true, w, cx)
            }
        })
        .tool_label(tr("refresh"))
        .size(px(32.));
        let head = row().px(px(36.)).flex_none().gap(px(12.));
        if step != 0 {
            return head
                .h(px(93.))
                .pt(px(32.))
                .pb(px(20.))
                .child(
                    label(
                        tr(if step == 1 {
                            "accountsAPI"
                        } else {
                            "desktopPermissions"
                        }),
                        ty::SETUP_HEADING,
                        c.text,
                    )
                    .pt(px(10.)),
                )
                .child(spacer())
                .when(step == 2, |v| v.child(refresh));
        }
        let mut tabs = row()
            .h(px(45.))
            .flex_1()
            .gap(px(24.))
            .border_b_1()
            .border_color(c.seam);
        for (i, key) in ["agentLabel", "tools", "connectors"].iter().enumerate() {
            let on = i == self.preferences.tab;
            tabs = tabs.child(
                action(("setup-tab", i), cx, move |a, w, cx| {
                    a.setup_tab(0, i, w, cx)
                })
                .relative()
                .h_full()
                .gap(px(8.))
                .px(px(4.))
                .child(label(
                    tr(key),
                    ty::SETUP_TAB,
                    if on { c.text } else { c.sub },
                ))
                .when(i == 2, |v| {
                    v.child(
                        label(tr("optional"), ty::BADGE, c.sub)
                            .bg(c.text.opacity(0.08))
                            .px(px(8.))
                            .py(px(2.))
                            .rounded_full(),
                    )
                })
                .when(on, |v| {
                    v.child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom(px(-1.))
                            .h(px(2.))
                            .bg(c.text),
                    )
                }),
            );
        }
        head.h(px(77.))
            .pt(px(24.))
            .pb(px(8.))
            .child(tabs)
            .child(refresh)
    }
    fn setup_footer(&self, step: usize, cx: &Cx) -> Div {
        let c = self.setup_or_workspace_colors();
        let tab = self.preferences.tab;
        let last = step == 2;
        let pending = self.pending_installs();
        let selected = pending.len();
        row()
            .flex_none()
            .h(px(78.))
            .px(px(36.))
            .gap(px(16.))
            .border_t_1()
            .border_color(c.seam)
            .bg(rgba(if c.dark { 0x161d2533 } else { 0xffffff20 }))
            .when(step > 0 || tab > 0, |v| {
                v.child(
                    action("setup-back", cx, move |a, w, cx| match step {
                        0 => a.setup_tab(0, tab - 1, w, cx),
                        1 => a.setup_tab(0, 2, w, cx),
                        _ => a.setup_tab(1, tab, w, cx),
                    })
                    .gap(px(6.))
                    .h(px(36.))
                    .child(icon("arrow-left", 15., c.sub))
                    .child(label(tr("previousStep"), ty::CAPTION, c.sub)),
                )
            })
            .child(spacer())
            .when(step == 0 && tab == 0 && selected > 0, |v| {
                let commands = pending
                    .iter()
                    .map(|a| first(a.s("install_command"), a.s("id")))
                    .collect::<Vec<_>>()
                    .join("\n");
                v.child(
                    row()
                        .gap(px(4.))
                        .child({
                            let caption = format!("{} ({selected})", tr("installSelected"));
                            action("install-selected", cx, Self::install_selected)
                                .aria_label(caption.clone())
                                .px(px(10.))
                                .h(px(30.))
                                .rounded(px(7.))
                                .border_1()
                                .border_color(c.seam)
                                .bg(c.card.opacity(0.38))
                                .hover(move |s| s.bg(c.selected))
                                .child(label(caption, ty::META, c.text))
                        })
                        .child(self.software_info("pending", String::new(), commands, cx)),
                )
            })
            .child(
                button(
                    "continue",
                    tr(if last { "enterWorkspace" } else { "continue" }),
                    true,
                    c,
                    cx,
                    move |a, w, cx| {
                        if step == 0 && tab < 2 {
                            a.setup_tab(0, tab + 1, w, cx)
                        } else if !last {
                            a.setup_tab(step + 1, tab, w, cx)
                        } else {
                            a.prefs.installed = true;
                            if let Err(e) = a.prefs.try_save() {
                                a.prefs.installed = false;
                                a.error = e.to_string();
                                return;
                            }
                            a.go(Page::Board, w, cx)
                        }
                    },
                )
                .typography(ty::CAPTION)
                .font_weight(FontWeight::NORMAL)
                .min_w(px(if last { 132. } else { 96. }))
                .h(px(40.))
                .gap(px(16.))
                .child(icon("arrow-right", 16., c.ink)),
            )
    }
    pub(crate) fn setup(&self, step: usize, w: &mut Window, cx: &mut Cx) -> Div {
        let c = self.setup_or_workspace_colors();
        let tab = self.preferences.tab;
        let size = w.viewport_size();
        let background = self.preferences.backdrop.as_ref().map(|v| v.read(cx));
        let mut layout = row().relative().size_full().bg(c.bg);
        if let Some(b) = background {
            layout = layout.child(
                img(b.clear.clone())
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            );
            layout = layout.child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right_0()
                    .w(relative(0.65))
                    .overflow_hidden()
                    .child(
                        img(b.soft.clone())
                            .absolute()
                            .top_0()
                            .right_0()
                            .w(size.width)
                            .h(size.height)
                            .object_fit(ObjectFit::Cover),
                    ),
            );
        }
        let gradient = if c.dark {
            [0x20272fa6, 0x202a3280, 0x1a283566, 0x20272f99]
        } else {
            [0xffffffa6, 0xf9fbfb80, 0xf1f8f966, 0xfbfbfc99]
        };
        let mut content = col()
            .id(("setup", step * 4 + tab))
            .flex_1()
            .overflow_y_scroll()
            .px(px(36.))
            .pb(px(24.));
        content = content.child(match step {
            0 => match tab {
                1 => self.software_tools(true, cx),
                2 => self.software_connectors(true, cx),
                _ => self.software_list(true, cx),
            },
            1 => self.account_list(true, f32::from(size.width) * 0.65 - 72., w, cx),
            _ if cfg!(target_os = "macos") => self.permissions_view(cx),
            _ => col().child(label(tr("workspaceAvailable"), ty::LARGE, c.text)),
        });
        if step == 0 && tab == 1 && self.preferences.software.git_notice {
            content = content.child(
                label(tr("finishSystemSetup"), ty::BODY, c.sub)
                    .mt(px(12.))
                    .whitespace_normal(),
            )
        }
        layout.child(self.setup_nav(step, w, cx)).child(
            col()
                .relative()
                .flex_1()
                .min_h_0()
                .h_full()
                .child(wash(&[
                    (0., gradient[0]),
                    (0.30, gradient[1]),
                    (0.67, gradient[2]),
                    (1., gradient[3]),
                ]))
                .child(self.setup_header(step, cx))
                .child(content)
                .child(self.setup_footer(step, cx)),
        )
    }
}
