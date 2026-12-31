//! Keep one Markdown state per live prose block. GPUI parses appended text and
//! fades its rendered ranges. A short, paint-only soft edge follows those ranges
//! without creating duplicate selectable text or relaying out the document.
use super::*;
use gpui_base::{
    motion::Easing,
    text::{CaretAffinity, TextViewMotion},
};
use std::time::Instant;

const SOFT: Duration = Duration::from_millis(240);
#[derive(Clone)]
struct Batch {
    range: Range<usize>,
    start: Instant,
}
#[derive(Default)]
struct Tail {
    source: SharedString,
    batches: Vec<Batch>,
}
impl Tail {
    fn change(&mut self, source: SharedString, now: Instant) {
        self.batches.retain(|b| now.duration_since(b.start) < SOFT);
        if source == self.source {
            return;
        }
        if !self.source.is_empty() && source.starts_with(self.source.as_str()) {
            let start = self.source.trim_end().len();
            let end = source.trim_end().len();
            if end > start {
                self.batches.push(Batch {
                    range: start..end,
                    start: now,
                });
            }
        } else {
            self.batches.clear();
        }
        self.source = source;
    }
}

pub(super) fn stream(
    ch: &session::Chat,
    key: String,
    text: &str,
    font: f32,
    w: &mut Window,
    cx: &mut Cx,
) -> (TextView, Option<AnyElement>) {
    let source = cached_source(&key, text, chat_breaks, w, cx);
    let state = w.use_keyed_state(format!("live-{key}"), cx, |_, cx| {
        TextViewState::markdown(&source, cx)
            .hit_testable(true)
            .motion(
                TextViewMotion::default()
                    .with_stream_fade(Duration::from_millis(400))
                    .with_stream_fade_easing(Easing::cubic_bezier(0., 0., 0.2, 1.).unwrap()),
            )
    });
    let tail = w.use_keyed_state(format!("soft-{key}"), cx, |_, _| Tail::default());
    let now = Instant::now();
    if source != tail.read(cx).source {
        state.update(cx, |s, cx| s.set_text(&source, cx));
        tail.update(cx, |t, _| t.change(source, now));
    }
    measure_prose(ch, state.read(cx));
    let view =
        TextView::new(&state).on_link_hover(links::on_hover(cx.weak_entity(), state.downgrade()));
    if tail
        .read(cx)
        .batches
        .last()
        .is_none_or(|b| now.duration_since(b.start) >= SOFT)
    {
        return (view, None);
    }
    let edge = canvas(
        |_, _, _| (),
        move |_, _, w, cx| {
            let t = tail.read(cx);
            let now = Instant::now();
            let s = state.read(cx);
            let mut lines = Vec::new();
            let mut budget = 256;
            for b in t.batches.iter().rev().take(12) {
                let age = now.duration_since(b.start).as_secs_f32() / SOFT.as_secs_f32();
                if age >= 1. || budget == 0 {
                    break;
                }
                // Match the actual baseline and wrap points. Styled spans and
                // complex Markdown keep the native fade when geometry differs.
                let radius = px(font * 0.09 * (1. - age).powi(2));
                let alpha = 0.095 * (age * std::f32::consts::PI).sin();
                let raw = &t.source[b.range.clone()];
                let n = raw.floor_char_boundary(raw.len().min(budget));
                budget -= n;
                let raw = &raw[..n];
                if raw.trim().is_empty() || raw.contains(['\n', '`', '*', '[', ']', '_']) {
                    continue;
                }
                let Some(start) =
                    s.bounds_for_source_offset(b.range.start, CaretAffinity::Downstream)
                else {
                    continue;
                };
                let Some(end) =
                    s.bounds_for_source_offset(b.range.start + n, CaretAffinity::Upstream)
                else {
                    continue;
                };
                if start.origin.y != end.origin.y {
                    continue;
                }
                let mut run = w.text_style().to_run(n);
                run.color = run.color.opacity(alpha);
                let line =
                    w.text_system()
                        .shape_line(raw.to_owned().into(), px(font), &[run], None);
                if (line.width - (end.origin.x - start.origin.x)).abs() > px(1.) {
                    continue;
                }
                lines.push((line, start, radius));
            }
            // Painting needs exclusive access to the app. Finish all reads
            // from the text state and the batch tracker before this pass.
            for (line, start, radius) in lines {
                for (x, y) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
                    let origin = start.origin + point(radius * x, radius * y);
                    let _ = line.paint(origin, start.size.height, TextAlign::Left, None, w, cx);
                }
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element();
    (view, Some(edge))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn history_corrections_and_expired_batches_do_not_replay() {
        let mut t = Tail::default();
        let now = Instant::now();
        t.change("历史".into(), now);
        assert!(t.batches.is_empty());
        t.change("历史新增".into(), now);
        t.change("历史新增 🦀".into(), now + Duration::from_millis(30));
        assert_eq!(t.batches.len(), 2);
        assert_eq!(&t.source[t.batches[1].range.clone()], " 🦀");
        t.change("历史新增 🦀".into(), now + Duration::from_secs(1));
        assert!(t.batches.is_empty());
        t.change("历史新增 🦀!".into(), now + Duration::from_secs(1));
        t.change("修正".into(), now + Duration::from_secs(1));
        assert!(t.batches.is_empty());
    }
}
