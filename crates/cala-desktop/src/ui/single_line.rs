//! Hit-testing and copying must use the same string. GPUI's text-overflow
//! substitutes an ellipsis before selection. Keep the full line for byte
//! offsets and clip the visible glyphs at a cluster boundary instead.
use super::*;
use gpui_base::{TextSelectionHandle, TextSelectionRegistration, TextSelectionRun};

pub(super) struct SingleLine {
    text: SharedString,
    line: StyledText,
}

impl SingleLine {
    pub(super) fn new(text: SharedString) -> Self {
        Self {
            line: StyledText::new(text.clone()),
            text,
        }
    }
}

struct Selection {
    text: SharedString,
    handle: TextSelectionHandle,
    _refresh: Subscription,
}

impl Element for SingleLine {
    type RequestLayoutState = TextSelectionHandle;
    type PrepaintState = (Hitbox, Pixels);

    fn id(&self) -> Option<ElementId> {
        Some("selection".into())
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        w: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, TextSelectionHandle) {
        let handle = w.with_element_state(id.unwrap(), |previous: Option<Selection>, w| {
            let state = previous.filter(|s| s.text == self.text).unwrap_or_else(|| {
                let handle = TextSelectionHandle::new(self.text.clone(), cx);
                let refresh = handle.refresh_window_on_change(w, cx);
                Selection {
                    text: self.text.clone(),
                    handle,
                    _refresh: refresh,
                }
            });
            (state.handle.clone(), state)
        });
        let (layout, ()) = self.line.request_layout(id, inspector, w, cx);
        (layout, handle)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut TextSelectionHandle,
        w: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        // Align the Noto CJK baseline with the Latin UI without shifting
        // either the selection rectangle or its pointer hit area.
        let mut glyphs = bounds;
        if cfg!(target_os = "linux") && contains_han(&self.text) {
            glyphs.origin.y -= px(2.);
        }
        self.line.prepaint(id, inspector, glyphs, &mut (), w, cx);
        (
            w.insert_hitbox(bounds, HitboxBehavior::Normal),
            glyphs.top(),
        )
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        handle: &mut TextSelectionHandle,
        (hitbox, glyph_y): &mut Self::PrepaintState,
        w: &mut Window,
        cx: &mut App,
    ) {
        let layout = self.line.layout();
        let Some(first) = layout.line_layout_for_index(0) else {
            return;
        };
        let line = &first.unwrapped_layout;
        let reg = TextSelectionRegistration::new(hitbox.clone(), bounds)
            .with_text_bounds(vec![bounds])
            .with_rendered_element(handle, w, cx)
            .in_paint_order();
        handle.register(reg, w, cx);
        let selection = handle.update_runs(
            &[TextSelectionRun::new(
                self.text.clone(),
                layout.clone(),
                bounds,
            )],
            cx,
        );
        let style = w.text_style();
        let font_size = style.font_size.to_pixels(w.rem_size());
        let mut clip = bounds;
        if line.width > bounds.size.width {
            let dots =
                w.text_system()
                    .shape_line("…".into(), font_size, &[style.to_run("…".len())], None);
            let limit = bounds.size.width - dots.width;
            let end = line.index_for_x(limit).unwrap_or(line.len);
            clip.size.width = line.x_for_index(end);
            let _ = dots.paint(
                point(clip.right(), *glyph_y),
                bounds.size.height,
                TextAlign::Left,
                None,
                w,
                cx,
            );
        }
        w.with_content_mask(Some(ContentMask { bounds: clip }), |w| {
            let highlight = selection.ranges()[0].as_ref().map(|range| {
                let x = line.x_for_index(range.start);
                Bounds::new(
                    bounds.origin + point(x, px(0.)),
                    size(line.x_for_index(range.end) - x, bounds.size.height),
                )
            });
            if let Some(selected) = highlight {
                w.paint_quad(fill(selected, selection_fill(cx)));
            }
            #[cfg(target_os = "linux")]
            if let Some(range) = selection.ranges()[0].as_ref() {
                // Paint the selected text once, in white. Drawing it over
                // dark glyphs leaves a dark edge on antialiased pixels.
                let mut runs = Vec::with_capacity(3);
                if range.start > 0 {
                    runs.push(style.to_run(range.start));
                }
                let mut selected = style.to_run(range.len());
                selected.color = white();
                runs.push(selected);
                if range.end < self.text.len() {
                    runs.push(style.to_run(self.text.len() - range.end));
                }
                let ink = w
                    .text_system()
                    .shape_line(self.text.clone(), font_size, &runs, None);
                let _ = ink.paint(
                    point(bounds.left(), *glyph_y),
                    bounds.size.height,
                    TextAlign::Left,
                    None,
                    w,
                    cx,
                );
                return;
            }
            let _ = layout.paint_foreground(w, cx);
        });
    }
}
