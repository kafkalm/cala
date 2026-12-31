//! A streamed reply can revise its last Markdown block. Commit only complete
//! top-level blocks and reparse from the last unambiguous boundary.
use super::*;

#[derive(Default)]
pub(super) struct Document {
    source: SharedString,
    pub(super) blocks: Rc<Vec<Block>>,
    pub(super) resume: usize,
    pub(super) visible: bool,
}

impl Document {
    pub(super) fn load(
        ch: &session::Chat,
        message: &transcript::Message,
        copy: &SharedString,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Entity<Self> {
        let state = w.use_keyed_state(
            format!("rich-{}-{}", ch.input.entity_id(), message.receipt_event()),
            cx,
            |_, _| Self::default(),
        );
        if state.read(cx).source.as_str() != message.text {
            // Usually the copy buffer already contains the exact source.
            let source = if copy.as_str() == message.text {
                copy.clone()
            } else {
                SharedString::from(message.text.clone())
            };
            state.update(cx, |s, _| s.update(source));
        }
        state
    }

    fn update(&mut self, source: SharedString) {
        // Reference definitions can change the interpretation of earlier links.
        // A provider may also correct arbitrary text in its final snapshot.
        let references = source.contains("]:");
        let start = if self.resume > 0 && source.starts_with(self.source.as_str()) && !references {
            self.resume
        } else {
            0
        };
        let blocks = Rc::make_mut(&mut self.blocks);
        blocks.truncate(blocks.partition_point(|block| block.span.end <= start));
        let mut shown = HashSet::new();
        let suffix = &source[start..];
        if suffix.contains("](") {
            for block in blocks.iter() {
                if let Embed::Image(uri, _) = &block.source {
                    shown.insert(markdown_source(uri));
                }
            }
        }
        let (tail, resume) = parse_blocks(suffix, shown);
        blocks.extend(tail.into_iter().map(|mut block| {
            block.span = block.span.start + start..block.span.end + start;
            block
        }));
        self.resume = if references { 0 } else { start + resume };
        self.source = source;
    }
}

// A blank line inside a list, block quote or fence is not a safe split.
// Use the parser's top-level positions, retaining indentation on the next line.
pub(super) fn boundary(text: &str, nodes: &[Node]) -> usize {
    for node in nodes.iter().rev() {
        let Some(pos) = node.position() else { continue };
        let before = &text[..pos.start.offset];
        let Some((previous, indent)) = before.rsplit_once('\n') else {
            break;
        };
        if indent.trim().is_empty()
            && previous
                .split('\n')
                .next_back()
                .is_none_or(|s| s.trim().is_empty())
        {
            return previous.len() + 1;
        }
    }
    0
}

// Offsets in the original and displayed Markdown can differ (inserted links,
// hard breaks). Save both, so an append need only normalize the open suffix.
#[derive(Default)]
struct Prose {
    input: String,
    output: SharedString,
    known: usize,
    prefix: (usize, usize),
}

impl Prose {
    fn prepare(
        &mut self,
        text: &str,
        boundary: usize,
        known: usize,
        mut format: impl FnMut(&str) -> String,
    ) {
        let (start, keep) =
            if known == self.known && boundary >= self.prefix.0 && text.starts_with(&self.input) {
                self.prefix
            } else {
                (0, 0)
            };
        let mut output = String::with_capacity(text.len());
        output.push_str(&self.output[..keep]);
        if boundary > start {
            output.push_str(&format(&text[start..boundary]));
        }
        self.prefix = (boundary, output.len());
        output.push_str(&format(&text[boundary..]));
        self.output = output.into();
        self.known = known;
        self.input.clear();
        self.input.push_str(text);
    }
}

pub(super) fn prose(
    ch: &session::Chat,
    key: &str,
    text: &str,
    boundary: usize,
    w: &mut Window,
    cx: &mut Cx,
) -> SharedString {
    let state = w.use_keyed_state(format!("prepared-{key}"), cx, |_, _| Prose::default());
    let known = ch.paths.read(cx).count();
    let previous = state.read(cx);
    if previous.input != text || previous.known != known {
        let mut next = state.update(cx, |s, _| std::mem::take(s));
        next.prepare(text, boundary, known, |part| {
            chat_breaks(&links::chat_text(ch, part, w, cx))
        });
        state.update(cx, |s, _| *s = next);
    }
    state.read(cx).output.clone()
}

#[cfg(test)]
mod tests {
    use super::{Document, Embed, Prose, chat_breaks, special};
    use std::sync::Arc;

    #[test]
    fn every_stream_prefix_matches_a_fresh_parse() {
        for text in [
            "第一行\n第二行\n\n# 标题\n\n文字\n\n![图](x.png)\n\n[下载](x.png)\n\n![图](y.png)",
            "# Report\n\n```visualize test\n<div>\n\n![no](x.png)\n</div>\n```\n\n解释\n\n~~~mermaid\nflowchart LR\n~~~",
            "开头\n\n> 1. A\n>\n>    ![B](b.png)\n\n- Foo\n\n  - ![C](c.png)\n\n继续\n\n末尾",
            "列表\n\n1. 示例\n\n2. ![图](a.png)\n\n    缩进\n\n表格\n===\n\n| A | B |\n|---|---|\n| 1 | 2 |",
            "正文\n\n    indented code\n    ![no](x.png)\n\n下一行",
            "一\r\n二\r\n\r\n# 标题\r\n\r\n最后",
            "[previous][id]\n\n![example](x.png)\n\n[id]: ./page.md\n\n添加",
        ] {
            let mut doc = Document::default();
            let mut prose = Prose::default();
            for (at, c) in text.char_indices() {
                let part = &text[..at + c.len_utf8()];
                doc.update(part.to_owned().into());
                assert_eq!(*doc.blocks, special(part), "{part:?}");
                assert!(part.is_char_boundary(doc.resume));
                prose.prepare(part, doc.resume, 0, chat_breaks);
                assert_eq!(prose.output.as_str(), chat_breaks(part), "{part:?}");
            }
        }
    }

    #[test]
    fn appends_keep_the_closed_image_but_corrected_snapshots_replace_it() {
        let mut doc = Document::default();
        let first = "![图](a.png)\n\n";
        doc.update(format!("{first}解释").into());
        assert_eq!(doc.resume, first.len());
        let Embed::Image(old, _) = doc.blocks[0].source.clone() else {
            panic!()
        };
        doc.update(format!("{first}解释…").into());
        let Embed::Image(new, _) = &doc.blocks[0].source else {
            panic!()
        };
        assert!(Arc::ptr_eq(&old, new));
        for replacement in ["![图](b.png)\n\n解释…", "更正", "", "# 新标题"] {
            doc.update(replacement.to_owned().into());
            assert_eq!(*doc.blocks, special(replacement));
        }
    }

    #[test]
    fn only_normalize_new_prose_until_link_resolution_or_replacement() {
        let mut prose = Prose::default();
        let prefix = "第一行\n第二行\n\n".repeat(600);
        let mut text = format!("{prefix}尾部");
        prose.prepare(&text, prefix.len(), 0, chat_breaks);
        text.push_str("说明\n更新\n\n结论");
        let boundary = text.find("结论").unwrap();
        let mut parsed = 0;
        prose.prepare(&text, boundary, 0, |part| {
            parsed += part.len();
            chat_breaks(part)
        });
        assert_eq!(parsed, text.len() - prefix.len());
        assert_eq!(prose.output.as_str(), chat_breaks(&text));
        prose.prepare(&text, boundary, 1, |part| part.replace("第一", "修订"));
        assert!(prose.output.starts_with("修订"));
        prose.prepare("新答案", 0, 1, chat_breaks);
        assert_eq!(prose.output.as_str(), "新答案");
    }
}
