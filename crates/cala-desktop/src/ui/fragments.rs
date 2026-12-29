//! Keep a path or URL together when it fits the next line. Flex wraps
//! between fragments, selection and copy still see the original string.
use super::*;

#[derive(IntoElement)]
pub struct SelectableFragments(pub Vec<SharedString>);
impl RenderOnce for SelectableFragments {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        use gpui_base::{TextSelectionHandle, TextSelectionRegistration, TextSelectionRun};
        let handle = w
            .use_state(cx, |w, cx| {
                let selection = TextSelectionHandle::new("", cx);
                let subscription = selection.refresh_window_on_change(w, cx);
                (selection, subscription)
            })
            .read(cx)
            .0
            .clone();
        let mut pieces = Vec::with_capacity(self.0.len());
        let children = self
            .0
            .into_iter()
            .map(|value| {
                let element = StyledText::new(value.clone());
                pieces.push((value, element.layout().clone()));
                div().flex_none().max_w_full().child(element)
            })
            .collect::<Vec<_>>();
        let row = div()
            .flex()
            .flex_wrap()
            .w_full()
            .min_w_0()
            .relative()
            .cursor_text();
        let layer = canvas(
            |b, w, _| w.insert_hitbox(b, HitboxBehavior::Normal),
            move |bounds, hitbox, w, cx| {
                let runs: Vec<_> = pieces
                    .into_iter()
                    .map(|(value, layout)| {
                        let area = layout.bounds();
                        TextSelectionRun::new(value, layout, area)
                    })
                    .collect();
                let registration = TextSelectionRegistration::new(hitbox, bounds)
                    .with_text_bounds(runs.iter().map(|run| run.bounds()).collect())
                    .with_rendered_element(&handle, w, cx)
                    .in_paint_order();
                handle.register(registration, w, cx);
                let projection = handle.update_runs(&runs, cx);
                for (run, range) in runs.iter().zip(projection.ranges()) {
                    let Some(range) = range else { continue };
                    let layout = run.layout();
                    let (Some(a), Some(b)) = (
                        layout.position_for_index(range.start),
                        layout.position_for_index(range.end),
                    ) else {
                        continue;
                    };
                    let h = layout.line_height();
                    let mut y = a.y;
                    while y <= b.y {
                        let x = if y == a.y { a.x } else { run.bounds().left() };
                        let right = if y + h > b.y {
                            b.x
                        } else {
                            run.bounds().right()
                        };
                        if right > x {
                            let bounds = Bounds::new(point(x, y), size(right - x, h));
                            w.paint_quad(fill(bounds, selection_fill(cx)));
                            #[cfg(target_os = "linux")]
                            paint_selected(run, bounds, w, cx);
                        }
                        y += h;
                    }
                }
            },
        )
        .absolute()
        .inset_0();
        if cfg!(target_os = "linux") {
            row.children(children).child(layer)
        } else {
            row.child(layer).children(children)
        }
    }
}

// Chromium's opaque blue selection on Linux replaces the foreground as well.
#[cfg(target_os = "linux")]
fn paint_selected(
    run: &gpui_base::TextSelectionRun,
    bounds: Bounds<Pixels>,
    w: &mut Window,
    cx: &mut App,
) {
    let style = w.text_style();
    let mut white_text = style.to_run(run.text().len());
    white_text.color = white();
    let rect = run.bounds();
    let height = run.layout().line_height();
    if let Ok(lines) = w.text_system().shape_text(
        run.text().clone(),
        style.font_size.to_pixels(w.rem_size()),
        &[white_text],
        Some(rect.size.width),
        None,
    ) && let Some(line) = lines.first()
    {
        w.with_content_mask(Some(ContentMask { bounds }), |w| {
            let _ = line.paint(rect.origin, height, TextAlign::Left, None, w, cx);
        });
    }
}
