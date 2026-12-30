//! Service tiers differ by account, even for the same public model ID.
use super::*;

#[derive(Default)]
pub(super) struct Speeds<'a> {
    pub tiers: Vec<&'a Value>,
    default: &'a str,
}
fn id(t: &Value) -> &str {
    t.as_str().unwrap_or_else(|| t.s("id"))
}
impl Speeds<'_> {
    pub fn supports(&self, tier: &str) -> bool {
        self.tiers
            .iter()
            .any(|t| tier == "default" || id(t) == tier)
    }
}
pub(super) fn available_speeds<'a>(model: &'a Value, effort: &str) -> Speeds<'a> {
    let (sources, levels, tiers) = if let Some(accounts) = model["accounts"].as_array() {
        (accounts.as_slice(), "reasoning_efforts", "service_tiers")
    } else if let Some(offers) = model["offers"].as_array() {
        (offers.as_slice(), "levels", "tiers")
    } else {
        return Speeds {
            tiers: model["service_tiers"].items().iter().collect(),
            default: model.s("default_service_tier"),
        };
    };
    let mut speeds = Speeds::default();
    let mut matching = sources
        .iter()
        .filter(|a| effort.is_empty() || a[levels].items().iter().any(|v| id(v) == effort))
        .peekable();
    speeds.default = matching.peek().map_or("", |a| a.s("default_service_tier"));
    for source in matching {
        for tier in source[tiers].items() {
            if !speeds.tiers.iter().any(|t| id(t) == id(tier)) {
                speeds.tiers.push(tier)
            }
        }
    }
    speeds
}

impl Cala {
    pub(super) fn current_model_info(&self, slot: usize) -> &Value {
        let choice = &self.form.choices[slot];
        let selected = choice.s("model");
        if self.form.kind == Kind::Session && matches!(selected, "" | "default") {
            if let Some(ch) = &self.chat {
                let current = ch.config.shown();
                let model = current.s("model");
                if current.s("agent") == choice.s("agent") && !matches!(model, "" | "default") {
                    let info = self.catalog_info(model);
                    if !info.is_null() {
                        return info;
                    }
                }
            }
            return self.catalog_info("");
        }
        self.catalog_info(selected)
    }
    pub(super) fn speed_options(&self, slot: usize) -> Vec<OptionRow> {
        let choice = &self.form.choices[slot];
        let speeds = available_speeds(self.current_model_info(slot), choice.s("reasoning_effort"));
        if speeds.tiers.is_empty() {
            return vec![];
        }
        let active = first(choice.s("service_tier"), first(speeds.default, "default"));
        let mut options = vec![OptionRow::new(
            "default",
            tr("standardSpeed"),
            "",
            active == "default",
        )];
        for t in speeds.tiers {
            let key = id(t);
            if key != "default" {
                options.push(OptionRow::new(
                    key,
                    first(t.s("name"), &speed_label(key)).to_owned(),
                    "",
                    active == key,
                ))
            }
        }
        options
    }
    pub(super) fn choose_speed(&mut self, slot: usize, key: &str, w: &mut Window, cx: &mut Cx) {
        if self.busy {
            return;
        }
        let model = self.current_model_info(slot)["id"].clone();
        let choice = &mut self.form.choices[slot];
        if choice.s("model").is_empty() {
            choice["model"] = model
        }
        choice["service_tier"] = json!(key);
        self.commit_agent_choice(slot, false, w, cx)
    }
    pub(super) fn speed_picker(&self, slot: usize, cx: &Cx) -> Option<Div> {
        let c = self.colors;
        let options = self.speed_options(slot);
        let selected = options
            .iter()
            .find(|o| o.selected)
            .or_else(|| options.first())?;
        let bar = row()
            .flex_none()
            .border_t_1()
            .border_color(c.seam)
            .pt(px(10.))
            .pb(px(2.))
            .pl(px(10.))
            .gap(px(12.))
            .child(label(tr("modelSpeed"), ty::CONTROL, c.sub));
        if options.len() > 3 || options.iter().any(|o| o.name.chars().count() > 10) {
            return Some(
                bar.child(
                    option_line("speed", None, selected.name.clone(), c, cx, |a, w, cx| {
                        a.form.detail_trigger = w.focused(cx).map(|h| h.downgrade());
                        a.form.cascade = None;
                        a.form.highlighted = None;
                        a.form.dropdown = Some(Pick::Speed)
                    })
                    .tool_label(tr("modelSpeed"))
                    .h(px(34.))
                    .flex_1()
                    .relative()
                    .child(self.form.target_view(Pick::Speed)),
                ),
            );
        }
        let mut strip = row()
            .flex_1()
            .h(px(36.))
            .bg(c.text.opacity(0.07))
            .p(px(3.))
            .rounded(px(10.));
        for (index, o) in options.into_iter().enumerate() {
            let tone = if o.selected { c.text } else { c.sub };
            let mark = matches!(o.id.as_str(), "fast" | "priority" | "ultrafast")
                .then(|| speed_mark(&o.id, tone))
                .flatten();
            strip = strip.child(
                action(("tier", index), cx, move |a, w, cx| {
                    a.choose_speed(slot, &o.id, w, cx)
                })
                .aria_label(o.name.clone())
                .aria_selected(o.selected)
                .flex_1()
                .h_full()
                .gap(px(4.))
                .justify_center()
                .rounded(px(7.))
                .when(o.selected, |v| {
                    v.bg(c.card).shadow_sm().font_weight(ty::ACTION_WEIGHT)
                })
                .children(mark)
                .child(label(o.name, ty::CONTROL, tone)),
            )
        }
        Some(bar.child(strip))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn service_tiers_follow_effort_and_account_order() {
        let model = json!({"service_tiers":["wrong"],"accounts":[
            {"id":"one","reasoning_efforts":["low"],"default_service_tier":"priority","service_tiers":[{"id":"priority","name":"Fast"}]},
            {"id":"two","reasoning_efforts":["high"],"service_tiers":["ultrafast","priority"]}]});
        let all = available_speeds(&model, "");
        assert_eq!(all.default, "priority");
        assert_eq!(
            all.tiers.iter().map(|t| id(t)).collect::<Vec<_>>(),
            ["priority", "ultrafast"]
        );
        let low = available_speeds(&model, "low");
        assert!(low.supports("default") && low.supports("priority") && !low.supports("ultrafast"));
        assert_eq!(available_speeds(&model, "high").default, "");
        assert!(!available_speeds(&model, "max").supports("default"));
        assert!(
            !available_speeds(
                &json!({"offers":[{"levels":["high"],"tiers":["priority"]}]}),
                "low"
            )
            .supports("priority")
        );
    }
}
