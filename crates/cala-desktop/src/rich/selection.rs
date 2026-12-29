//! GPUI joins participants with a newline, including every individual
//! table cell. Restore the block boundaries only when the selected strings
//! match a contiguous range in the message where the drag started.
use super::*;

#[derive(Default)]
struct Lines {
    rows: Vec<(String, String)>,
    gap: String,
}

impl Lines {
    fn push(&mut self, text: &str, after: &str) {
        if !text.trim().is_empty() {
            self.rows
                .push((std::mem::take(&mut self.gap), text.to_owned()));
        }
        self.gap.push_str(after);
    }

    fn visit(&mut self, node: &Node, tight: bool) {
        match node {
            Node::TableRow(row) => {
                for (i, cell) in row.children.iter().enumerate() {
                    self.push(
                        &cell.to_string(),
                        if i + 1 == row.children.len() {
                            "\n"
                        } else {
                            "\t"
                        },
                    );
                }
            }
            Node::Paragraph(_) | Node::Heading(_) | Node::Code(_) => {
                if let Node::Code(code) = node
                    && code.lang.as_ref().is_some_and(|s| {
                        matches!(s.to_ascii_lowercase().as_str(), "markdown" | "md")
                    })
                    && let Ok(nested) =
                        markdown::to_mdast(&code.value, &markdown::ParseOptions::gfm())
                {
                    self.visit(&nested, false);
                    return;
                }
                let text = if let Some(children) = node.children() {
                    children
                        .iter()
                        .map(|part| match part {
                            Node::Break(_) => "\n".to_owned(),
                            _ => part.to_string(),
                        })
                        .collect()
                } else {
                    node.to_string()
                };
                for line in text.split('\n') {
                    self.push(line, "\n");
                }
                if matches!(node, Node::Paragraph(_)) && !tight {
                    self.gap.push('\n');
                }
            }
            _ => {
                if let Some(children) = node.children() {
                    let tight = matches!(node, Node::ListItem(item) if !item.spread);
                    for part in children {
                        self.visit(part, tight);
                    }
                }
            }
        }
    }
}

fn format_body(source: &str, selected: &str) -> String {
    // A TextView contributes an extra terminator, even for a fragment.
    // Never trim the start of the first line: it may be indented code.
    let text = selected
        .strip_suffix("\n\n")
        .or_else(|| selected.strip_suffix('\n'))
        .unwrap_or(selected);
    if !text.contains('\n') {
        return text.to_owned();
    }
    let Ok(root) = markdown::to_mdast(source, &markdown::ParseOptions::gfm()) else {
        return text.to_owned();
    };
    let mut layout = Lines::default();
    layout.visit(&root, false);
    let lines: Vec<_> = text.lines().filter(|s| !s.trim().is_empty()).collect();
    let n = lines.len();
    if n < 2 {
        return text.to_owned();
    }
    for rows in layout.rows.windows(n) {
        if rows[0].1.ends_with(lines[0])
            && rows[n - 1].1.starts_with(lines[n - 1])
            && (1..n - 1).all(|i| rows[i].1 == lines[i])
        {
            let mut result = String::with_capacity(text.len());
            result.push_str(lines[0]);
            for i in 1..n {
                result.push_str(&rows[i].0);
                result.push_str(lines[i]);
            }
            result.push_str(&text[text.trim_end_matches('\n').len()..]);
            return result;
        }
    }
    text.to_owned()
}

impl Cala {
    pub(crate) fn selected_body(&self, text: &str) -> Option<String> {
        let (task, event, source) = self.popup.selection_origin.as_ref()?;
        let ch = self
            .chat
            .as_ref()
            .filter(|ch| &ch.id == task)
            .or_else(|| self.peer(task))?;
        let m = ch
            .transcript
            .rows
            .iter()
            .rev()
            .find(|m| (m.event, m.source) == (*event, *source))?;
        Some(format_body(&m.text, text))
    }
}

// A cell's padding belongs to that column during a drag. Keep the selection
// run at the actual glyph origin, including centered and right-aligned cells,
// but let the endpoint land anywhere in the cell.
pub(super) struct CellText {
    pub text: gpui_base::SelectableText,
    pub width: Pixels,
    pub align: markdown::mdast::AlignKind,
}
impl Element for CellText {
    type RequestLayoutState = gpui_base::TextSelectionHandle;
    type PrepaintState = Hitbox;
    fn id(&self) -> Option<ElementId> {
        self.text.id()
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
    ) -> (LayoutId, Self::RequestLayoutState) {
        self.text.request_layout(id, inspector, w, cx)
    }
    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        handle: &mut Self::RequestLayoutState,
        w: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        use markdown::mdast::AlignKind;
        self.text.prepaint(id, inspector, bounds, handle, w, cx);
        let left = match self.align {
            AlignKind::Center => bounds.center().x - self.width * 0.5,
            AlignKind::Right => bounds.right() + px(10.) - self.width,
            _ => bounds.left() - px(10.),
        };
        let area = Bounds::new(
            point(left, bounds.top() - px(8.)),
            size(self.width, bounds.size.height + px(16.)),
        );
        w.insert_hitbox(area, HitboxBehavior::Normal)
    }
    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        handle: &mut Self::RequestLayoutState,
        hitbox: &mut Hitbox,
        w: &mut Window,
        cx: &mut App,
    ) {
        self.text
            .paint(id, inspector, bounds, handle, hitbox, w, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::format_body;
    #[test]
    fn preserve_code_and_inline_text_across_cells() {
        let source = "# 结果\n\n**金额**\n\n| A | B | C |\n|---|---|---|\n| 一 | | 2 |\n\n~~~js\n  x\n\n    y\n~~~";
        assert_eq!(
            format_body(source, "果\n\n金额\n\nA\nB\nC\n一\n2\n  x\n\n    y\n"),
            "果\n金额\n\nA\tB\tC\n一\t\t2\n  x\n\n    y"
        );
        assert_eq!(format_body(source, "    y\n"), "    y");
        assert_eq!(format_body(source, "A\nB\nC"), "A\tB\tC");
        assert_eq!(format_body(source, "B\nC\n一"), "B\tC\n一");
        assert_eq!(format_body(source, "跨消息\nA\nB"), "跨消息\nA\nB");
    }
}
