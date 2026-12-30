//! Animate the live first row between the compact grid and the session list.
//! Keep coordinates relative to the card so scrolling can continue during a fold.
use super::*;
use gpui_base::animation::cubic_bezier;
use std::{cell::Cell, rc::Rc, time::Instant};

#[derive(Clone, Default)]
pub(super) struct RosterScroll {
    pub handle: ScrollHandle,
    #[cfg(target_os = "linux")]
    last_step: Rc<Cell<Option<Instant>>>,
}

#[cfg(target_os = "linux")]
impl RosterScroll {
    // Linux reports three lines per notch. The desktop reference scrolls
    // 120 logical pixels and keeps the same gesture inside the roster, even
    // if the last few ticks arrive after the final row becomes visible.
    pub fn wheel(&self, event: &ScrollEvent, owner: EntityId, cx: &mut App) {
        let ScrollDelta::Lines(lines) = event.delta else {
            return;
        };
        if lines.y == 0. {
            return;
        }
        let pos = self.handle.offset();
        let next = (pos.y + px(40. * lines.y)).clamp(-self.handle.max_offset().y, px(0.));
        if next != pos.y {
            self.handle.set_offset(point(pos.x, next));
            cx.notify(owner);
        } else if !self
            .last_step
            .get()
            .is_some_and(|last| last.elapsed() < Duration::from_millis(500))
        {
            return;
        }
        self.last_step.set(Some(Instant::now()));
        cx.stop_propagation();
    }
}

#[derive(Clone, Copy, Default)]
struct Layout {
    panel: Bounds<Pixels>,
    marks: [Option<Point<Pixels>>; 5],
}

pub(crate) struct RosterMotion {
    key: String,
    start: Instant,
    from: Layout,
    target_height: Rc<Cell<Option<Pixels>>>,
    opening: bool,
}

fn travel(opening: bool, elapsed: f32, delay: f32) -> f32 {
    let duration = if opening { 410. } else { 285. };
    let t = ((elapsed - delay) / (duration - delay)).clamp(0., 1.);
    cubic_bezier(0.22, 1., 0.36, 1.)(t)
}

pub(super) struct Roster<'a> {
    current: Rc<Cell<Layout>>,
    motion: Option<&'a RosterMotion>,
    elapsed: f32,
    expanded: bool,
    columns: usize,
}
impl<'a> Roster<'a> {
    pub fn new(app: &'a Cala, key: &str, expanded: bool, columns: usize, cx: &Cx) -> Self {
        let motion = app
            .roster_motion
            .as_ref()
            .filter(|m| m.key == key && m.opening == expanded && !cx.reduce_motion());
        let elapsed = motion.map_or(0., |m| m.start.elapsed().as_secs_f32() * 1000.);
        let motion = motion.filter(|_| elapsed < if expanded { 410. } else { 285. });
        Self {
            current: Rc::default(),
            motion,
            elapsed,
            expanded,
            columns,
        }
    }

    pub fn toggle(
        &self,
        key: String,
        topic: String,
    ) -> impl Fn(&mut Cala, &mut Window, &mut Cx) + use<> {
        let frame = self.current.clone();
        let opening = !self.expanded;
        move |a, _, cx| {
            // A second click starts at the last painted height and badge positions.
            a.roster_motion = (!cx.reduce_motion()).then(|| RosterMotion {
                key: key.clone(),
                start: Instant::now(),
                from: frame.get(),
                target_height: Rc::default(),
                opening,
            });
            a.selected_race.remove(&key);
            a.toggle_expanded(&key, &topic);
        }
    }

    pub fn detail_opacity(&self) -> f32 {
        if self.motion.is_none() {
            return 1.;
        }
        let (delay, duration) = if self.expanded {
            (145., 180.)
        } else {
            (90., 150.)
        };
        let t = ((self.elapsed - delay) / duration).clamp(0., 1.);
        1. - (1. - t).powi(2)
    }

    pub fn panel(&self, content: Div) -> Div {
        let frame = self.current.clone();
        let mut panel = col().relative().flex_none().child(
            canvas(
                move |bounds, _, _| {
                    frame.set(Layout {
                        panel: bounds,
                        ..Default::default()
                    });
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        );
        let mut content = content.flex_none();
        if let Some(motion) = self.motion {
            let height = motion.target_height.clone();
            let from = motion.from.panel.size.height;
            let to = height.get().unwrap_or(from);
            let h = from + (to - from) * travel(self.expanded, self.elapsed, 0.);
            panel = panel.h(h).overflow_hidden();
            // Children lay out at their natural height, including capped scroll
            // lists, previews and follow-up sessions. Only the outer clip resizes.
            content = content.relative().child(
                canvas(
                    move |bounds, w, _| {
                        height.set(Some(bounds.size.height));
                        w.request_animation_frame();
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            );
        }
        panel.child(content)
    }

    pub fn badge(&self, i: usize, item: Div) -> AnyElement {
        if i >= self.columns {
            return item.into_any_element();
        }
        let flight = self.motion.and_then(|motion| {
            let from = motion.from.marks[i]?;
            let delay = if self.expanded {
                i * 17
            } else {
                (self.columns - i - 1) * 9
            };
            Some((from, travel(self.expanded, self.elapsed, delay as f32)))
        });
        Badge {
            index: i,
            frame: self.current.clone(),
            flight,
            item: item.into_any_element(),
        }
        .into_any_element()
    }
}

// Moving the element at prepaint keeps its intrinsic width, typography, clip
// and hit boxes. No bitmap copy of the source or destination is retained.
struct Badge {
    index: usize,
    frame: Rc<Cell<Layout>>,
    flight: Option<(Point<Pixels>, f32)>,
    item: AnyElement,
}
impl Element for Badge {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        w: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.item.request_layout(w, cx), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        w: &mut Window,
        cx: &mut App,
    ) {
        let mut frame = self.frame.get();
        let to = bounds.origin - frame.panel.origin;
        let delta = self
            .flight
            .map_or(Point::default(), |(start, t)| (start - to) * (1. - t));
        frame.marks[self.index] = Some(to + delta);
        self.frame.set(frame);
        w.with_element_offset(delta, |w| self.item.prepaint(w, cx));
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        w: &mut Window,
        cx: &mut App,
    ) {
        self.item.paint(w, cx)
    }
}

impl Cala {
    pub(crate) fn race_check_summary(
        &self,
        race: &Value,
        round: &race::Round,
        cx: &Cx,
    ) -> Option<Stateful<Div>> {
        let plan = race.get("acceptance").filter(|v| v.is_object())?;
        let id = round.groups.first()?.root.s("id").to_owned();
        let passed = round
            .groups
            .iter()
            .filter(|g| race::check_state(plan, g.root.s("id")) == "passed")
            .count();
        let name = format!(
            "{} · {} {passed}/{}",
            tr("acceptance"),
            tr("criteriaPassed"),
            round.groups.len()
        );
        let c = self.colors;
        Some(
            action("race-check-summary", cx, move |a, w, cx| {
                a.open_race_checks(&id, w, cx)
            })
            .aria_label(name.clone())
            .h(px(28.))
            .px(px(6.))
            .gap(px(6.))
            .rounded(px(8.))
            .hover(move |s| s.bg(c.selected))
            .child(label(name, ty::CONTROL, c.sub).font_features(tabular_numbers()))
            .child(icon("chevron-right", 14., c.sub)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::travel;
    #[test]
    fn opening_and_closing_retarget_from_the_current_height() {
        let at =
            |open, start: f32, end: f32, ms, delay| start + (end - start) * travel(open, ms, delay);
        let mid = at(true, 176., 480., 60., 0.);
        assert!((176.0..480.0).contains(&mid));
        assert_eq!(at(false, mid, 176., 0., 0.), mid);
        assert!(at(false, mid, 176., 42., 0.) < mid);
        assert_eq!(at(true, 0., 1., 68., 68.), 0.);
        assert_eq!(at(true, 0., 1., 410., 68.), 1.);
        assert_eq!(at(false, 0., 1., 285., 36.), 1.);
    }
}
