use super::*;

#[derive(Clone, Copy)]
struct Capacity {
    raw: i64,
    percent: i64,
    auto: i64,
    standard: i64,
}
impl Capacity {
    fn read(v: &Value) -> Option<Self> {
        let raw = v["raw"].as_i64()?;
        Some(Self {
            raw,
            percent: v.n("percent"),
            auto: v.n("auto_tokens"),
            standard: v.n("standard"),
        })
    }
    fn presets(self) -> Vec<i64> {
        let mut sizes = vec![128000, 200000, 500000, 1000000, self.standard];
        sizes.retain(|n| *n > 0 && *n < self.raw);
        sizes.sort_unstable();
        sizes.dedup();
        sizes
    }
    fn parse(self, text: &str) -> Option<i64> {
        let digits = text.trim().replace(',', ".");
        let (whole, fraction) = match digits.split_once('.') {
            Some((a, b)) if (1..=3).contains(&b.len()) => (a, b),
            Some(_) => return None,
            None => (digits.as_str(), ""),
        };
        if whole.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
            return None;
        }
        let n = format!("{whole}{fraction:0<3}").parse::<i64>().ok()?;
        (n < self.raw && n * self.percent >= 100).then_some(n)
    }
}
fn capacity(model: &Value, effort: &str, tier: &str) -> Option<Capacity> {
    if !model["accounts"].is_array() || model["context_options"].is_object() {
        return Capacity::read(&model["context_options"]);
    }
    let mut eligible = model["accounts"].items().iter().filter(|a| {
        (effort.is_empty()
            || labels(a["reasoning_efforts"].items())
                .iter()
                .any(|s| s == effort))
            && (tier.is_empty() || available_speeds(a, effort).supports(tier))
    });
    let mut common = Capacity::read(&eligible.next()?["context_options"])?;
    for a in eligible {
        common.raw = common.raw.min(Capacity::read(&a["context_options"])?.raw);
        common.auto = 0;
    }
    Some(common)
}
fn amount(n: i64) -> String {
    if n >= 1000000 {
        format!("{}M", n as f64 / 1e6)
    } else {
        format!("{}k", n as f64 / 1e3)
    }
}
impl Cala {
    fn capacity_for(&self, slot: usize) -> Option<Capacity> {
        let v = &self.form.choices[slot];
        capacity(
            self.current_model_info(slot),
            v.s("reasoning_effort"),
            v.s("service_tier"),
        )
    }
    pub(super) fn window_rows(&self, slot: usize) -> Vec<OptionRow> {
        let n = self.form.choices[slot].n("context_window");
        let cap = self.capacity_for(slot);
        let mut rows = vec![OptionRow::new("", "Auto", "", n == 0)];
        if let Some(cap) = cap {
            rows.extend(
                cap.presets()
                    .into_iter()
                    .map(|v| OptionRow::new(&v.to_string(), amount(v), "", n == v)),
            );
        }
        rows
    }
    pub(super) fn has_window_control(&self, slot: usize) -> bool {
        let v = &self.form.choices[slot];
        matches!(self.form.kind, Kind::Session | Kind::Topic | Kind::Task)
            && !self.form.reviewing(slot)
            && v.s("agent") == "codex"
            && (v.n("context_window") > 0 || self.capacity_for(slot).is_some())
    }
    pub(super) fn window_picker(&self, slot: usize, cx: &Cx) -> Option<Div> {
        if !self.has_window_control(slot) {
            return None;
        }
        let n = self.form.choices[slot].n("context_window");
        let cap = self.capacity_for(slot);
        let name = if n > 0 { amount(n) } else { "Auto".into() };
        let mut detail = String::new();
        if let Some(limit) = cap.filter(|v| v.auto > 0) {
            let usable = if n > 0 && n < limit.raw {
                n * limit.percent / 100
            } else {
                limit.auto
            };
            if usable != n {
                detail = if n == 0 {
                    amount(usable)
                } else {
                    tr("usableWindow").replace("{tokens}", &amount(usable))
                };
            }
        }
        let title = if detail.is_empty() {
            name.clone()
        } else {
            format!("{name} · {detail}")
        };
        let c = self.colors;
        Some(
            row()
                .flex_none()
                .pt(px(6.))
                .border_t_1()
                .border_color(c.seam)
                .child(
                    action("context-window", cx, move |a, w, cx| {
                        a.form.detail_trigger = w.focused(cx).map(|h| h.downgrade());
                        a.form.cascade = None;
                        a.form.highlighted = None;
                        a.form.dropdown = Some(Pick::WindowSize);
                        a.form.fields.remove("window");
                        if let Some(limit) = cap {
                            let initial = if n > 0 && !limit.presets().contains(&n) {
                                (n as f64 / 1000.).to_string()
                            } else {
                                String::new()
                            };
                            let input = cx.new(|cx| {
                                InputState::new(w, cx)
                                    .placeholder(format!("< {}", limit.raw as f64 / 1000.))
                                    .default_value(initial)
                            });
                            ui::form::bind(
                                &input,
                                w,
                                cx,
                                |_, _, _, _| {},
                                move |a, field, w, cx| {
                                    if a.form.dropdown == Some(Pick::WindowSize)
                                        && a.form.fields.get("window") == Some(field)
                                        && let Some(n) = limit.parse(&field.read(cx).value())
                                    {
                                        a.choose_window(slot, Some(n), w, cx)
                                    }
                                },
                            );
                            a.form.fields.insert("window", input);
                        }
                        cx.notify()
                    })
                    .aria_label(title)
                    .h(px(34.))
                    .flex_1()
                    .px(px(10.))
                    .gap(px(6.))
                    .rounded(px(8.))
                    .hover(move |v| v.bg(c.selected))
                    .when(self.form.dropdown == Some(Pick::WindowSize), |v| {
                        v.bg(c.selected)
                    })
                    .child(label(tr("contextWindow"), ty::CONTROL, c.sub).flex_1())
                    .child(label(name, ty::CONTROL, c.text))
                    .when(!detail.is_empty(), |v| {
                        v.child(label(format!("· {detail}"), ty::CONTROL, c.sub))
                    })
                    .child(icon("chevrons-up-down", 15., c.sub))
                    .relative()
                    .child(self.form.target_view(Pick::WindowSize)),
                ),
        )
    }
    pub(super) fn choose_window(
        &mut self,
        slot: usize,
        n: Option<i64>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if self.busy {
            return;
        }
        if self.form.choices[slot]["context_window"].as_i64() == n {
            return self.collapse_detail(w, cx);
        }
        let pin = n.is_some()
            && self.catalog_info("").is_null()
            && matches!(self.form.choices[slot].s("model"), "" | "default");
        if pin {
            let model = self.current_model_info(slot)["id"].clone();
            self.form.choices[slot]["model"] = model;
        }
        self.form.choices[slot]["context_window"] = json!(n);
        self.collapse_detail(w, cx);
        self.commit_agent_choice(slot, false, w, cx)
    }
    pub(super) fn window_menu(
        &self,
        slot: usize,
        w: &Window,
        cx: &Cx,
    ) -> (Anchored, Stateful<Div>) {
        let f = &self.form;
        let c = self.colors;
        let bounds = f
            .targets
            .borrow()
            .get(&Pick::WindowSize)
            .copied()
            .unwrap_or_default();
        let rows = self.window_rows(slot);
        let custom = self.custom_window(slot, w, cx);
        let height = px(12.
            + 36. * rows.len() as f32
            + if rows.len() > 1 { 9. } else { 0. }
            + if custom.is_some() { 45. } else { 0. });
        let above = bounds.top() - px(17.);
        let below = w.viewport_size().height - bounds.bottom() - px(17.);
        let (from, to, offset, available) = if above >= height || above >= below {
            (Anchor::TopRight, Anchor::BottomRight, -5., above)
        } else {
            (Anchor::BottomRight, Anchor::TopRight, 5., below)
        };
        let place = anchored()
            .attach(bounds, from)
            .anchor(to)
            .offset(point(px(0.), px(offset)))
            .snap_to_window_with_margin(px(12.));
        let mut menu = popup("options-detail", 238., c)
            .max_w(w.viewport_size().width - px(24.))
            .max_h(available)
            .overflow_y_scroll()
            .track_scroll(&f.detail_scroll)
            .p(px(5.))
            .gap_0()
            .rounded(px(14.));
        let rule = || div().h(px(1.)).flex_none().my(px(4.)).mx(px(6.)).bg(c.seam);
        let auto = self.capacity_for(slot).filter(|v| v.auto > 0);
        for (i, row) in rows.into_iter().enumerate() {
            if i == 1 {
                menu = menu.child(rule());
            }
            menu = menu.child(
                action(("option-detail", i), cx, move |a, w, cx| {
                    a.choose_detail(slot, &row.id, w, cx)
                })
                .aria_label(row.name.clone())
                .aria_selected(row.selected)
                .flex_none()
                .h(px(36.))
                .px(px(10.))
                .gap(px(10.))
                .rounded(px(8.))
                .hover(move |v| v.bg(c.selected))
                .when(f.highlighted == Some(i), |v| v.bg(c.selected))
                .child(label(row.name, ty::CONTROL, c.text).flex_1())
                .when_some(auto.filter(|_| i == 0), |v, cap| {
                    v.child(label(amount(cap.auto), ty::CONTROL, c.sub))
                })
                .child(icon("check", 15., c.focus()).opacity(if row.selected { 1. } else { 0. })),
            );
        }
        if let Some(input) = custom {
            menu = menu.child(rule()).child(input);
        }
        (place, menu)
    }
    fn custom_window(&self, slot: usize, w: &Window, cx: &Cx) -> Option<Div> {
        let field = self.form.fields.get("window")?;
        let cap = self.capacity_for(slot)?;
        let value = field.read(cx).value();
        let n = cap.parse(&value);
        let c = self.colors;
        Some(
            row()
                .gap(px(6.))
                .pl(px(10.))
                .h(px(36.))
                .flex_none()
                .child(label(tr("customRange"), ty::CONTROL, c.sub).flex_1())
                .child(
                    row()
                        .w(px(77.))
                        .h(px(30.))
                        .px(px(7.))
                        .rounded(px(7.))
                        .bg(c.card)
                        .border_1()
                        .border_color(c.seam)
                        .when(field.focus_handle(cx).is_focused(w), |v| {
                            v.border_2().border_color(c.focus())
                        })
                        .when(!value.is_empty() && n.is_none(), |v| v.border_color(c.red))
                        .child(
                            Input::new(field)
                                .aria_label(tr("customRange"))
                                .appearance(false)
                                .bordered(false)
                                .p_0()
                                .text_center()
                                .text_size(ty::CONTROL.size())
                                .flex_1(),
                        ),
                )
                .child(label("k", ty::CONTROL, c.sub))
                .child(
                    tool_sized(
                        "apply-window",
                        if n == Some(self.form.choices[slot].n("context_window")) {
                            "check"
                        } else {
                            "corner-down-left"
                        },
                        15.,
                        c,
                        cx,
                        move |a, w, cx| {
                            if n.is_some() {
                                a.choose_window(slot, n, w, cx)
                            }
                        },
                    )
                    .size(px(36.))
                    .rounded(px(8.))
                    .tool_label(tr("applyRange"))
                    .when(n.is_none(), |v| v.cursor_default().opacity(0.4)),
                ),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn pooled_windows_and_custom_k() {
        let m = json!({"accounts":[{"reasoning_efforts":["high"],"context_options":{"raw":1050000,"standard":272000,"percent":95,"auto_tokens":999000}},{"reasoning_efforts":["low"],"context_options":{"raw":500000,"percent":95}}]});
        let all = capacity(&m, "", "").unwrap();
        assert_eq!(all.presets(), [128000, 200000, 272000]);
        assert_eq!(all.auto, 0);
        let one = capacity(&m, "high", "").unwrap();
        assert_eq!(one.presets(), [128000, 200000, 272000, 500000, 1000000]);
        assert_eq!(amount(1000000), "1M");
        assert_eq!(one.parse(" 128,023 "), Some(128023));
        for invalid in ["0.001", "1050", "2.0001", "1e2", "1.", "1.2.3"] {
            assert_eq!(one.parse(invalid), None)
        }
    }
}
