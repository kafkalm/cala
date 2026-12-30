//! Markdown in bot replies and file previews is read-only. Only structured message
//! fields may create controls. Images show their alt text, links go to the web.
use super::*;
use gpui_base::{TextView, TextViewStyle};
use markdown::mdast::Node;

fn web(url: &str) -> bool {
    url.split_once("://").is_some_and(|(scheme, _)| {
        scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http")
    })
}

fn literal(text: &str) -> String {
    let mut result = String::new();
    for ch in text.chars() {
        if ch.is_ascii_punctuation() {
            result.push('\\');
        }
        result.push(ch);
    }
    result
}

// Definitions can follow their uses. CommonMark resolves the first one.
fn collect_definitions<'a>(node: &'a Node, links: &mut HashMap<&'a str, bool>) {
    if let Node::Definition(link) = node {
        links
            .entry(&link.identifier)
            .or_insert_with(|| web(&link.url));
    } else if let Some(children) = node.children() {
        for child in children {
            collect_definitions(child, links);
        }
    }
}

// Use the parser's UTF-8 byte ranges so fenced code, escaped punctuation,
// inline code, and nested link labels don't get rewritten by a regex.
pub(super) fn source(text: &str) -> String {
    let value = rich::chat_breaks(text);
    if !value.contains('[') {
        return value;
    }
    let Ok(root) = markdown::to_mdast(&value, &markdown::ParseOptions::gfm()) else {
        return value;
    };
    let mut definitions = HashMap::new();
    if value.contains("]:") {
        collect_definitions(&root, &mut definitions);
    }
    let mut edits = vec![];
    let mut stack = vec![&root];
    while let Some(node) = stack.pop() {
        let Some(p) = node.position() else { continue };
        let span = p.start.offset..p.end.offset;
        match node {
            Node::Image(image) => edits.push((span, literal(&image.alt))),
            Node::ImageReference(image) => edits.push((span, literal(&image.alt))),
            Node::Link(link) if !web(&link.url) => {
                edits.push((span, literal(&node.to_string())));
                continue;
            }
            Node::LinkReference(link)
                if definitions.get(link.identifier.as_str()) == Some(&false) =>
            {
                edits.push((span, literal(&node.to_string())));
                continue;
            }
            Node::Definition(link) if !web(&link.url) => {
                edits.push((span, String::new()));
            }
            Node::ListItem(item) if item.checked.is_some() => {
                let end = item
                    .children
                    .first()
                    .and_then(Node::position)
                    .map_or(span.end, |p| p.start.offset);
                if let Some(at) = value[span.start..end].find('[') {
                    let at = span.start + at;
                    edits.push((
                        at..at + 3,
                        if item.checked == Some(true) {
                            "☑"
                        } else {
                            "☐"
                        }
                        .to_owned(),
                    ));
                }
            }
            _ => {}
        }
        if let Some(children) = node.children() {
            stack.extend(children.iter().rev());
        }
    }
    if edits.is_empty() {
        return value;
    }
    let mut result = String::with_capacity(value.len());
    let mut cursor = 0;
    for (span, replacement) in edits {
        result.push_str(&value[cursor..span.start]);
        result.push_str(&replacement);
        cursor = span.end;
    }
    result.push_str(&value[cursor..]);
    result
}

pub(super) fn open_web(url: &SharedString, _: &ClickEvent, _: &mut Window, cx: &mut App) {
    if web(url) {
        cx.open_url(url)
    }
}

pub(super) fn message(
    key: String,
    text: &str,
    query: Option<&str>,
    c: Colors,
    w: &mut Window,
    cx: &mut Cx,
) -> TextView {
    let source = rich::cached_source(&key, text, source, w, cx);
    let field = rich::find_field(&key, &source, query.map(|s| (s, None)), w, cx);
    let view = match field {
        Some(field) => TextView::new(&field)
            .on_link_hover(links::on_hover(cx.weak_entity(), field.downgrade())),
        None => TextView::markdown(key, source),
    };
    let style = TextViewStyle::from_theme(&gpui_base::Theme::global(cx))
        .with_paragraph_gap(rems(8. / 16.))
        .with_link(c.text)
        .with_link_hover(c.accent)
        .with_list_style(StyleRefinement::default().text_color(c.accent))
        .with_block_style("li", StyleRefinement::default().pt_0());
    view.markdown_extensions(gpui_base::MarkdownExtensions::default().raw_html(false))
        .selectable(true)
        .scrollable(false)
        .on_link_click(open_web)
        .style(style)
}

#[cfg(test)]
mod tests {
    use super::{source, web};

    #[test]
    fn images_are_text_and_only_web_links_can_open() {
        assert_eq!(
            source("中文 ![图](file:///x.png) ![预览][id]\n\n[id]: /a"),
            "中文 图 预览\n\n"
        );
        assert_eq!(
            source("[任务](cala://task) 和 [网页](https://example.com)"),
            "任务 和 [网页](https://example.com)"
        );
        assert_eq!(
            source("[本地][Readme] 和 [网页][web]\n\n[readme]: /a\n[web]: https://example.com"),
            "本地 和 [网页][web]\n\n\n[web]: https://example.com"
        );
        assert!(web("HTTPS://example.com"));
        assert!(!web("mailto:bot@example.com"));
        assert!(!web("file:///local"));
    }

    #[test]
    fn task_boxes_are_text_and_code_is_preserved() {
        assert_eq!(source("- [x] 记得\n- [ ] 稍后"), "- ☑ 记得\n- ☐ 稍后");
        let code = "~~~md\n![图](x)\n- [ ] 原样\n~~~";
        assert_eq!(source(code), code);
    }
}
