//! Match the 290 ms transitions of visible board and account rows.
//! The layout engine places a row at its destination. Prepaint translates
//! both its drawing and its hit targets. Normal scrolling never starts a move.
use super::*;
use gpui_base::animation::cubic_bezier;
use std::time::Instant;

pub(super) const BOARD: [f32; 4] = [0.22, 1., 0.36, 1.];

pub(crate) struct Row {
    pub key: SharedString,
    pub easing: [f32; 4],
    pub index: usize,
    pub receipt: bool,
    pub item: AnyElement,
}

#[derive(Clone, Copy)]
struct Change {
    from: Pixels,
    start: Instant,
}

fn sample(
    change: &mut Option<Change>,
    target: Pixels,
    now: Instant,
    [x1, y1, x2, y2]: [f32; 4],
) -> Pixels {
    let Some(motion) = *change else { return target };
    let t = now.duration_since(motion.start).as_secs_f32() / 0.290;
    if t >= 1. {
        *change = None;
        return target;
    }
    motion.from + (target - motion.from) * cubic_bezier(x1, y1, x2, y2)(t)
}

#[derive(Default)]
struct Frame {
    index: usize,
    receipt: bool,
    visible: bool,
    top: Pixels,
    height: Pixels,
    natural: Pixels,
    resize: Option<Change>,
    shift: Option<Change>,
}

impl Element for Row {
    type RequestLayoutState = LayoutId;
    type PrepaintState = Option<ContentMask<Pixels>>;
    fn id(&self) -> Option<ElementId> {
        Some(self.key.clone().into())
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        w: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, LayoutId) {
        let child = self.item.request_layout(w, cx);
        let height = w.with_element_state(id.unwrap(), |prev: Option<Frame>, w| {
            let mut f = prev.unwrap_or_default();
            if cx.reduce_motion() || !f.visible {
                f.resize = None;
            } else if self.receipt != f.receipt {
                f.resize = Some(Change {
                    from: f.height,
                    start: Instant::now(),
                });
                f.shift = None;
            }
            f.receipt = self.receipt;
            let size = sample(&mut f.resize, f.natural, Instant::now(), self.easing);
            if f.resize.is_some() {
                w.request_animation_frame();
            }
            (f.resize.map(|_| size), f)
        });
        let Some(height) = height else {
            return (child, child);
        };
        // Measure the replacement at its own height even when revealing it.
        let style = Style {
            flex_direction: FlexDirection::Column,
            size: size(relative(1.).into(), height.into()),
            ..Style::default()
        };
        (w.request_layout(style, [child], cx), child)
    }
    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        child: &mut LayoutId,
        w: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let (dy, clip) = w.with_element_state(id.unwrap(), |prev: Option<Frame>, w| {
            let mut f = prev.unwrap();
            let now = Instant::now();
            let visible = bounds.intersects(&w.content_mask().bounds);
            if !f.visible || !visible || cx.reduce_motion() {
                f.shift = None;
            } else if self.index != f.index && f.resize.is_none() {
                let from = f.top - bounds.top();
                f.shift = (from != px(0.)).then_some(Change { from, start: now });
            }
            let offset = sample(&mut f.shift, px(0.), now, self.easing);
            if f.shift.is_some() {
                w.request_animation_frame();
            }
            f.index = self.index;
            f.visible = visible;
            f.top = bounds.top() + offset;
            f.height = bounds.size.height;
            f.natural = w.layout_bounds(*child).size.height;
            ((offset, f.resize.map(|_| ContentMask { bounds })), f)
        });
        w.with_content_mask(clip, |w| {
            w.with_element_offset(point(px(0.), dy), |w| self.item.prepaint(w, cx))
        });
        clip
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut LayoutId,
        clip: &mut Self::PrepaintState,
        w: &mut Window,
        cx: &mut App,
    ) {
        w.with_content_mask(*clip, |w| self.item.paint(w, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{BOARD, Change, Duration, Instant, px, sample};
    #[test]
    fn lane_shift_can_reverse_from_its_painted_position() {
        let start = Instant::now();
        let mut change = Some(Change {
            from: px(-120.),
            start,
        });
        let later = start + Duration::from_millis(85);
        let halfway = sample(&mut change, px(0.), later, BOARD);
        assert!(px(-120.) < halfway && halfway < px(0.));
        let mut back = Some(Change {
            from: halfway,
            start: later,
        });
        assert_eq!(sample(&mut back, px(-120.), later, BOARD), halfway);
        assert_eq!(
            sample(
                &mut back,
                px(-120.),
                later + Duration::from_millis(290),
                BOARD
            ),
            px(-120.)
        );
        assert!(back.is_none());
    }
}
