//! A lane is a pending parent. Keep its column through intervening commits and
//! across page boundaries. Children join at their common parent, so even if
//! the side branch is visited first the main line keeps its original color.
use super::*;

#[derive(Default)]
pub(super) struct Lanes {
    pending: Vec<Option<String>>,
    pub width: usize,
}

#[derive(Default, Clone)]
pub(super) struct Lines {
    column: usize,
    incoming: Vec<usize>,
    through: Vec<usize>,
    outgoing: Vec<usize>,
}

impl Lanes {
    fn vacant(&mut self) -> usize {
        if let Some(i) = self.pending.iter().position(Option::is_none) {
            return i;
        }
        self.pending.push(None);
        self.width = self.width.max(self.pending.len());
        self.pending.len() - 1
    }

    pub fn push(&mut self, id: &str, parents: &[String]) -> Lines {
        let mut incoming = Vec::new();
        for (i, slot) in self.pending.iter_mut().enumerate() {
            if slot.as_deref() == Some(id) {
                incoming.push(i);
                *slot = None;
            }
        }
        let column = incoming.first().copied().unwrap_or_else(|| self.vacant());
        let through = self
            .pending
            .iter()
            .enumerate()
            .filter_map(|(i, p)| p.as_ref().map(|_| i))
            .collect();
        let mut outgoing = Vec::new();
        for (n, parent) in parents.iter().enumerate() {
            let slot = if n == 0 { column } else { self.vacant() };
            self.pending[slot] = Some(parent.clone());
            outgoing.push(slot);
        }
        Lines {
            column,
            incoming,
            through,
            outgoing,
        }
    }
}

impl Lines {
    pub fn draw(
        &self,
        columns: usize,
        max_width: f32,
        selected: bool,
        c: Colors,
    ) -> impl IntoElement {
        let lines = self.clone();
        let intervals = columns.saturating_sub(1) as f32;
        let step = ((max_width - 32.) / intervals.max(1.)).min(15.);
        canvas(
            |_, _, _| (),
            move |b, _, w, _| {
                let colors = [c.info, c.done, c.attention, c.accent, c.red];
                let color = |i: usize| colors[i % colors.len()];
                let pos = |i: usize, y: f32| {
                    b.origin + point(px(16. + step * i as f32), b.size.height * y)
                };
                let mut stroke = |from, y, to, end, ink: Hsla| {
                    let mut path = PathBuilder::stroke(px(1.75));
                    path.move_to(pos(from, y));
                    if from == to {
                        path.line_to(pos(to, end));
                    } else {
                        let mid = (y + end) * 0.5;
                        path.cubic_bezier_to(pos(to, end), pos(from, mid), pos(to, mid))
                    }
                    if let Ok(p) = path.build() {
                        w.paint_path(p, ink);
                    }
                };
                let i = lines.column;
                for &lane in &lines.through {
                    stroke(lane, 0., lane, 1., color(lane));
                }
                for &from in &lines.incoming {
                    stroke(from, 0., i, 0.5, color(from));
                }
                for &to in &lines.outgoing {
                    stroke(i, 0.5, to, 1., color(to));
                }
                let mut dot = |r: f32, ink: Hsla| {
                    let bounds = Bounds::new(
                        pos(i, 0.5) - point(px(r), px(r)),
                        size(px(2. * r), px(2. * r)),
                    );
                    w.paint_quad(fill(bounds, ink).corner_radii(px(r)));
                };
                if selected {
                    dot(8., color(i).opacity(0.20));
                }
                dot(4.5, color(i));
                if lines.outgoing.len() > 1 {
                    dot(2.3, c.surface);
                }
            },
        )
        .w(px(32. + intervals * step))
        .h_full()
        .flex_none()
    }
}

#[cfg(test)]
mod tests {
    use super::Lanes;
    #[test]
    fn merge_and_divergence_keep_lanes_continuous() {
        let mut lanes = Lanes::default();
        let merge = lanes.push("m", &["a".into(), "b".into()]);
        assert_eq!(merge.outgoing, [0, 1]);
        let side = lanes.push("b", &["base".into()]);
        assert_eq!(side.through, [0]);
        assert_eq!(side.outgoing, [1]);
        let main = lanes.push("a", &["base".into()]);
        assert_eq!(main.through, [1]);
        assert_eq!(main.outgoing, [0]);
        let base = lanes.push("base", &["root".into()]);
        assert_eq!(base.incoming, [0, 1]);
        assert_eq!(base.outgoing, [0]);
        assert!(base.through.is_empty());
        let other = lanes.push("other", &[]);
        assert!(other.incoming.is_empty());
        assert_eq!(other.column, 1);
        assert_eq!(lanes.width, 2);
    }
}
