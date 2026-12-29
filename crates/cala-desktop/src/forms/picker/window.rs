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
        let mut rows = vec![OptionRow::new(
            "",
            cap.filter(|v| v.auto > 0).map_or_else(
                || "Auto".to_owned(),
                |v| format!("Auto  ·  {}", amount(v.auto)),
            ),
            "",
            n == 0,
        )];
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
        let mut name = if n > 0 { amount(n) } else { "Auto".into() };
        if let Some(limit) = cap.filter(|v| v.auto > 0) {
            let usable = if n > 0 && n < limit.raw {
                n * limit.percent / 100
            } else {
                limit.auto
            };
            if usable != n {
                name.push_str(" · ");
                name.push_str(&if n == 0 {
                    amount(usable)
                } else {
                    tr("usableWindow").replace("{tokens}", &amount(usable))
                });
            }
        }
        let c = self.colors;
        Some(
            row()
                .flex_none()
                .pt(px(6.))
                .pl(px(10.))
                .border_t_1()
                .border_color(c.seam)
                .gap(px(8.))
                .child(label(tr("contextWindow"), 12., c.sub))
                .child(
                    option_line("context-window", None, name, c, cx, move |a, w, cx| {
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
                    .h(px(34.))
                    .flex_1()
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
    pub(super) fn custom_window(&self, slot: usize, cx: &Cx) -> Option<Div> {
        let field = self.form.fields.get("window")?;
        let cap = self.capacity_for(slot)?;
        let value = field.read(cx).value();
        let n = cap.parse(&value);
        let c = self.colors;
        Some(
            row()
                .gap(px(5.))
                .pt(px(6.))
                .flex_none()
                .border_t_1()
                .border_color(c.seam)
                .child(label(tr("customRange"), 12., c.sub))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .rounded(px(6.))
                        .when(!value.is_empty() && n.is_none(), |v| {
                            v.border_1().border_color(c.red)
                        })
                        .child(Input::new(field).text_center().h(px(30.))),
                )
                .child(label("k", 12., c.sub))
                .child(
                    tool(
                        "apply-window",
                        if n == Some(self.form.choices[slot].n("context_window")) {
                            "check"
                        } else {
                            "corner-down-left"
                        },
                        c,
                        cx,
                        move |a, w, cx| {
                            if n.is_some() {
                                a.choose_window(slot, n, w, cx)
                            }
                        },
                    )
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
