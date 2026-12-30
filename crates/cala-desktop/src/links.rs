//! Map Markdown links into Core paths without relying on the viewer's local OS.
use super::*;
use percent_encoding::percent_decode_str;
use regex::Regex;
use std::sync::LazyLock;

/// Keep a single popover above the clipped message list. It must not steal
/// the draft focus when the pointer crosses the gap between link and menu.
pub(super) struct LinkPreview {
    // The text state watches its paint marker for removal. Keep that
    // observer alive even when a virtualized row drops its last handle.
    source: Entity<gpui_base::TextViewState>,
    href: SharedString,
    anchor: Bounds<Pixels>,
    interactive: bool,
    pub visible: bool,
    over_menu: bool,
    delay: Option<gpui::Task<()>>,
}
// Anchor popovers to the actual link, including when the pointer enters at
// the final letter. Limit Markdown work to the line under the pointer.
fn link_span(line: &str, at: usize) -> Option<std::ops::Range<usize>> {
    use markdown::mdast::Node;
    fn find(node: &Node, at: usize) -> Option<std::ops::Range<usize>> {
        let pos = node.position()?;
        if !(pos.start.offset..=pos.end.offset).contains(&at) {
            return None;
        }
        let children = node.children()?;
        if matches!(node, Node::Link(_) | Node::LinkReference(_)) {
            return Some(
                children.first()?.position()?.start.offset..children.last()?.position()?.end.offset,
            );
        }
        children.iter().find_map(|child| find(child, at))
    }
    find(
        &markdown::to_mdast(line, &markdown::ParseOptions::gfm()).ok()?,
        at,
    )
}
fn link_bounds(view: &gpui_base::TextViewState, point: Point<Pixels>) -> Option<Bounds<Pixels>> {
    use gpui_base::text::CaretAffinity::{Downstream, Upstream};
    let hit = view.source_offset_for_point(point)?;
    let at = hit.offset();
    let text = view.rendered_text();
    let source = text.source();
    let start = source.get(..at)?.rfind('\n').map_or(0, |p| p + 1);
    let line = source[start..].lines().next()?;
    let range = link_span(line, at - start)?;
    let left = view.bounds_for_source_offset(start + range.start, Downstream)?;
    let right = view.bounds_for_source_offset(start + range.end, Upstream)?;
    Some(left.union(&right))
}
pub(super) fn on_hover(
    owner: WeakEntity<Cala>,
    field: WeakEntity<gpui_base::TextViewState>,
) -> impl Fn(Option<&SharedString>, &mut Window, &mut App) + Send + Sync {
    move |url, w, cx| {
        let _ = owner.update(cx, |a, cx| {
            let Some(source) = field.upgrade() else {
                return;
            };
            let Some(url) = url else {
                if a.popup
                    .link
                    .as_ref()
                    .is_some_and(|link| link.source == source)
                {
                    a.leave_link(cx);
                }
                return;
            };
            let point = w.mouse_position();
            let anchor = link_bounds(source.read(cx), point)
                .unwrap_or_else(|| Bounds::new(point, size(px(0.), px(0.))));
            a.hover_link(source, url, anchor, cx)
        });
    }
}
pub(super) fn on_click(
    owner: WeakEntity<Cala>,
    doc: String,
    event: Option<i64>,
) -> impl Fn(&SharedString, &ClickEvent, &mut Window, &mut App) + Send + Sync {
    move |url, e, w, cx| {
        let _ = owner.update(cx, |a, cx| {
            a.follow(
                url,
                &doc,
                a.prefs.clicked("external", &e.modifiers()),
                event,
                w,
                cx,
            )
        });
    }
}
impl Cala {
    fn hover_link(
        &mut self,
        source: Entity<gpui_base::TextViewState>,
        url: &SharedString,
        anchor: Bounds<Pixels>,
        cx: &mut Cx,
    ) {
        if self.panel.is_some() {
            return;
        }
        if let Some(link) = &mut self.popup.link
            && link.visible
            && link.source == source
            && link.href == *url
            && link.anchor == anchor
        {
            link.delay = None;
            return;
        }
        let web = url.starts_with("https://") || url.starts_with("http://");
        let interactive = web && cfg!(any(target_os = "macos", cala_gtk));
        let delay = interactive.then(|| {
            cx.spawn(async move |a, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(240))
                    .await;
                let _ = a.update(cx, |a, cx| {
                    if let Some(link) = &mut a.popup.link {
                        link.visible = true;
                        cx.notify()
                    }
                });
            })
        });
        self.popup.link = Some(LinkPreview {
            source,
            href: url.clone(),
            anchor,
            interactive,
            visible: !interactive,
            over_menu: false,
            delay,
        });
        cx.notify()
    }
    fn leave_link(&mut self, cx: &mut Cx) {
        let Some(link) = &mut self.popup.link else {
            return;
        };
        if link.over_menu {
            return;
        }
        if !link.visible || !link.interactive {
            self.popup.link = None;
            cx.notify();
            return;
        }
        link.delay = Some(cx.spawn(async move |a, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(180))
                .await;
            let _ = a.update(cx, |a, cx| {
                a.popup.link = None;
                cx.notify()
            });
        }));
    }
    pub(super) fn link_preview(&self, w: &mut Window, cx: &mut Cx) -> Option<AnyElement> {
        let tip = self.popup.link.as_ref().filter(|tip| tip.visible)?;
        let c = self.colors;
        let place = if tip.interactive {
            anchored()
                .attach(tip.anchor, Anchor::BottomLeft)
                .offset(point(px(0.), px(1.)))
        } else {
            anchored()
                .anchor(Anchor::BottomLeft)
                .attach(tip.anchor, Anchor::TopLeft)
                .offset(point(px(0.), px(-3.)))
        };
        let href = tip.href.clone();
        if !tip.interactive {
            return Some(
                place
                    .child(
                        div()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(c.seam)
                            .bg(c.card)
                            .max_w((w.viewport_size().width * 0.85).min(px(440.)))
                            .max_h(w.viewport_size().height * 0.3)
                            .overflow_hidden()
                            .py(px(6.))
                            .px(px(10.))
                            .font_family(MONO)
                            .typography(ty::CAPTION)
                            .child(href),
                    )
                    .into_any_element(),
            );
        }
        let copied = w.use_keyed_state(format!("url-copied-{href}"), cx, |_, _| false);
        let done = *copied.read(cx);
        let value = href.clone();
        let hint = tr(if done { "copied" } else { "copyLink" });
        let copy = tool(
            "link-copy",
            if done { "check" } else { "copy" },
            c,
            cx,
            move |_, _, cx| {
                copy_string(value.to_string(), cx);
                copied.update(cx, |flag, cx| {
                    *flag = true;
                    cx.notify();
                    cx.spawn(async move |flag, cx| {
                        cx.background_executor()
                            .timer(Duration::from_millis(1800))
                            .await;
                        let _ = flag.update(cx, |flag, cx| {
                            *flag = false;
                            cx.notify()
                        });
                    })
                    .detach()
                })
            },
        )
        .size(px(32.))
        .tool_label(hint);
        let title = row()
            .gap(px(8.))
            .pt(px(4.))
            .pb(px(8.))
            .pl(px(8.))
            .mb(px(4.))
            .border_b_1()
            .border_color(c.seam)
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .overflow_hidden()
                    .font_family(MONO)
                    .typography(ty::INLINE)
                    .text_color(c.sub)
                    .line_clamp(2)
                    .text_ellipsis()
                    .child(href.clone()),
            )
            .child(copy);
        let action_row = |outside: bool, key: &'static str, symbol: &str| {
            let url = href.clone();
            let title = tr(key);
            let keycap = self.prefs.hint("external");
            menu_item(key, symbol, title.clone(), c, cx, move |a, w, cx| {
                a.popup.link = None;
                a.open_link(&url, outside, w, cx);
            })
            .h(px(37.))
            .px(px(8.))
            .gap(px(8.))
            .role(gpui::Role::Button)
            .aria_label(title)
            .when(outside && !keycap.is_empty(), |v| {
                v.child(hint_key(&keycap, c).mr(px(-4.)))
            })
            .when(!outside || !keycap.is_empty(), |v| {
                v.child(hint_key(&tr("click"), c))
            })
        };
        let menu = popup("link-actions", 336., c)
            .max_w(px(336.))
            .font_weight(FontWeight::NORMAL)
            .gap_0()
            .p(px(4.))
            .rounded(px(10.))
            .border_color(c.seam)
            .on_hover(cx.listener(|a, over: &bool, _, cx| {
                let Some(tip) = &mut a.popup.link else { return };
                tip.over_menu = *over;
                if *over {
                    tip.delay = None
                } else {
                    a.leave_link(cx)
                }
            }))
            .child(title)
            .child(action_row(false, "calaBrowser", "globe"))
            .child(action_row(true, "systemBrowser", "external-link"));
        Some(place.child(menu).into_any_element())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct FileLink {
    pub path: String,
    pub line: usize,
    pub end: Option<usize>,
}
pub fn absolute(path: &str) -> bool {
    let b = path.as_bytes();
    path.starts_with('/') || b.len() >= 3 && b[0].is_ascii_alphabetic() && &b[1..3] == b":/"
}
pub fn file(raw: &str, document: &str) -> Option<FileLink> {
    static ANCHOR: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^L([1-9]\d*)(?:C\d+)?(?:-L?([1-9]\d*)(?:C\d+)?)?$").unwrap()
    });
    static SCHEME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^[a-z][\w+.-]*:").unwrap());
    let mut href = raw;
    for scheme in ["file://localhost", "file://", "sandbox:"] {
        if raw
            .get(..scheme.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(scheme))
            && raw[scheme.len()..].starts_with('/')
        {
            href = &raw[scheme.len()..];
            break;
        }
    }
    if let Some(rest) = href.strip_prefix('/')
        && rest.get(1..3) == Some(":/")
    {
        href = rest
    }
    if href.starts_with('#') || href.starts_with("//") || !absolute(href) && SCHEME.is_match(href) {
        return None;
    }
    let (name, fragment) = href.split_once('#').unwrap_or((href, ""));
    let anchor = ANCHOR.captures(fragment);
    let row = |i| anchor.as_ref()?.get(i)?.as_str().parse::<usize>().ok();
    let mut path = percent_decode_str(name)
        .decode_utf8()
        .ok()
        .as_deref()
        .unwrap_or(name)
        .replace('\\', "/");
    if !absolute(&path) {
        let parent = document.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
        let mut parts = Vec::new();
        for component in parent.split('/').chain(path.split('/')) {
            match component {
                "" | "." => (),
                ".." if !matches!(parts.last(), None | Some(&"..")) => {
                    parts.pop();
                }
                _ => parts.push(component),
            }
        }
        path = parts.join("/");
        if document.starts_with('/') {
            path.insert(0, '/')
        }
    }
    (!path.is_empty()).then(|| FileLink {
        path,
        line: row(1).unwrap_or(0),
        end: row(2),
    })
}
pub fn workspace(path: &str, root: &Value) -> String {
    for key in ["path", "project_path"] {
        let base = root.s(key).replace('\\', "/");
        if !base.is_empty()
            && let Some(rel) = path
                .strip_prefix(base.trim_end_matches('/'))
                .and_then(|s| s.strip_prefix('/'))
        {
            return rel.to_string();
        }
    }
    path.to_string()
}

pub fn frontmatter(text: &str) -> Option<(Vec<(String, String)>, &str)> {
    static HEADER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?s)^\x{feff}?---[ \t]*\r?\n(.*?)\r?\n(?:---|\.\.\.)[ \t]*(?:\r?\n|$)")
            .unwrap()
    });
    let hit = HEADER.captures(text)?;
    let meta = serde_yaml_ng::from_str::<serde_yaml_ng::Mapping>(hit.get(1)?.as_str()).ok()?;
    if meta.is_empty() {
        return None;
    }
    let mut fields = vec![];
    for (key, value) in meta {
        let key = key.as_str()?.to_owned();
        let content = if let Some(v) = value.as_str() {
            v.to_string()
        } else {
            serde_json::to_string(&value).ok()?
        };
        fields.push((key, content))
    }
    Some((fields, &text[hit.get(0)?.end()..]))
}

impl Cala {
    pub(crate) fn follow(
        &mut self,
        url: &str,
        doc: &str,
        external: bool,
        event: Option<i64>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        self.popup.link = None;
        if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("mailto:") {
            self.open_link(url, external, w, cx);
            return;
        }
        let Some(link) = file(url, doc) else { return };
        let inline = doc.is_empty();
        let root = self
            .desk()
            .explorer
            .as_ref()
            .map(|e| &e.root)
            .filter(|v| !v.is_null());
        if root.is_none()
            && absolute(&link.path)
            && let Some(ch) = &self.chat
        {
            let checkout = ch.paths.read(cx).root.clone();
            let id = ch.id.clone();
            let field = ch.input.entity_id();
            self.job(
                w,
                cx,
                move |api| {
                    let path = checkout.resolve(&api, &id, &link.path);
                    Ok(FileLink { path, ..link })
                },
                move |app, result, w, cx| {
                    if let Ok(link) = result
                        && app
                            .chat
                            .as_ref()
                            .is_some_and(|ch| ch.input.entity_id() == field)
                    {
                        app.follow_file(link, inline, external, event, w, cx);
                    }
                },
            );
            return;
        }
        let path = workspace(&link.path, root.unwrap_or(&Value::Null));
        self.follow_file(FileLink { path, ..link }, inline, external, event, w, cx)
    }
    fn follow_file(
        &mut self,
        link: FileLink,
        inline: bool,
        external: bool,
        event: Option<i64>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let path = link.path;
        if external
            && absolute(&path)
            && let Ok(url) = url::Url::from_file_path(&path)
        {
            cx.open_url(url.as_str());
            return;
        }
        if inline && link.line == 0 && event.is_some() && self.chat.is_some() {
            if cfg!(any(target_os = "macos", cala_gtk))
                && path.rsplit_once('.').is_some_and(|(_, ext)| {
                    ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm")
                })
            {
                self.open_html(path, event, w, cx);
                return;
            }
            if document::picture(&path) {
                self.open_picture(path, event, w, cx);
                return;
            }
        }
        self.show_section(FileLink { path, ..link }, event, w, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::{FileLink, file, frontmatter, workspace};
    use serde_json::json;
    #[test]
    fn link_anchor_tracks_the_label_under_the_pointer() {
        let line = "[第一笔](https://host/1) 和 [第二笔](https://host/1) 或 https://host/3";
        for label in ["第一笔", "第二笔", "https://host/3"] {
            let start = line.find(label).unwrap();
            for at in [start, start + label.len()] {
                assert_eq!(&line[super::link_span(line, at).unwrap()], label);
            }
        }
        assert!(super::link_span(line, line.find('和').unwrap()).is_none());
    }
    #[test]
    fn handles_encoded_names_and_ranges() {
        let link = file("../src/%E6%B5%8B%20%23+1.ts#L42-L45", "docs/INDEX.md").unwrap();
        assert_eq!(
            link,
            FileLink {
                path: "src/测 #+1.ts".into(),
                line: 42,
                end: Some(45)
            }
        );
        assert_eq!(file("deploy.ts#L7C11", "").unwrap().line, 7);
        assert_eq!(file("./README.md#section", "").unwrap().path, "README.md");
        assert_eq!(file("50%.txt#L10", "").unwrap().path, "50%.txt");
        assert_eq!(
            file("sandbox:/tmp/gv%20logo.png", "").unwrap().path,
            "/tmp/gv logo.png"
        );
        assert_eq!(
            file("file:///C:/data/hello%20file.ts#L99", "")
                .unwrap()
                .path,
            "C:/data/hello file.ts"
        );
        for url in [
            "#L2",
            "//example.org",
            "https://a.co/b#L3",
            "mailto:a@b.co",
            "file://remote/a",
            "sandbox://remote/logo.png",
        ] {
            assert!(file(url, "").is_none())
        }
    }
    #[test]
    fn canonical_tab_path() {
        let root = json!({"path":"/trees/cala","project_path":"/repo/cala"});
        for href in [
            "file:///trees/cala/src/a.ts#L32",
            "/repo/cala/src/a.ts#L2",
            "src/a.ts",
        ] {
            assert_eq!(workspace(&file(href, "").unwrap().path, &root), "src/a.ts");
        }
        assert_eq!(
            workspace("/repo/cala2/src/a.ts", &root),
            "/repo/cala2/src/a.ts"
        );
    }
    #[test]
    fn markdown_metadata_keeps_invalid_headers() {
        let (fields,body)=frontmatter("\u{feff}---\r\nname: \"Skill: A\"\r\ndescription: >-\r\n  one\r\n  two\r\n---\r\n# Heading\r\n").unwrap();
        assert_eq!(
            fields,
            [
                ("name".into(), "Skill: A".into()),
                ("description".into(), "one two".into())
            ]
        );
        assert_eq!(body, "# Heading\r\n");
        for raw in [
            "---\nheading\n---\n",
            "---\nname: [broken\n---\n",
            "---\nname: test",
            "text\n---\nname: value\n---",
        ] {
            assert!(frontmatter(raw).is_none())
        }
    }
}

// The list keeps only the visible paragraphs. Coalesce their lookups into one
// Core request per frame, including both absolute and project-relative paths.
// Positive results live with the session. A miss can be retried on a new mount.
#[derive(Default)]
pub struct Paths {
    pub root: Checkout,
    known: HashSet<String>,
    pending: HashSet<String>,
    checking: HashSet<String>,
}
// The executor's checkout may be on another host. Match absolute references
// to its roots before asking Core for an attachment or a reply artifact.
#[derive(Clone, Default)]
pub struct Checkout(std::sync::Arc<std::sync::OnceLock<Value>>);
impl Checkout {
    pub(crate) fn resolve(&self, api: &Core, task: &str, path: &str) -> String {
        if !absolute(path) || path.contains("/attachments/") {
            return path.to_owned();
        }
        if self.0.get().is_none()
            && let Ok(mut tree) = api.get(&resource("tasks", task, "files?path="))
        {
            let _ = self.0.set(tree["root"].take());
        }
        workspace(path, self.0.get().unwrap_or(&Value::Null))
    }
}
impl Paths {
    pub fn count(&self) -> usize {
        self.known.len()
    }
}
#[derive(Debug)]
struct Link {
    bytes: std::ops::Range<usize>,
    path: Option<String>,
    markdown: String,
}
fn github(href: &str, label: &str) -> Option<String> {
    static REF: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^https?://github\.com/([\w.-]+/[\w.-]+)/(?:((?:pull|issues))/(\d+)|(?:commit|pull/\d+/commits)/([a-f0-9]{7,40}))/?(?:[?#].*)?$").unwrap()
    });
    let group = REF.captures(href)?;
    if let Some(n) = group.get(3) {
        return (label == href).then(|| format!("{}#{}", &group[1], n.as_str()));
    }
    let commit = &group[4];
    if label == href || label.len() >= 7 && commit.get(..label.len())?.eq_ignore_ascii_case(label) {
        Some(commit[..7].into())
    } else {
        None
    }
}

fn path_target(label: &str) -> Option<(String, String)> {
    static LINE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r":([1-9][0-9]*)(?::[0-9]+)?$").unwrap());
    static NAME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)[/\\]|\.[a-z][\w+\-]*$|^(?:Makefile|Dockerfile|README|LICENSE)$").unwrap()
    });
    let href = LINE.replace(label, "#L$1");
    if !NAME.is_match(href.split('#').next()?) || label.contains(['<', '>', '\n', '\r']) {
        return None;
    }
    let f = file(&href, "")?;
    let href = href.replace('\\', "/").replace(' ', "%20");
    Some((href, f.path))
}

fn scan(node: &markdown::mdast::Node, src: &str, out: &mut Vec<Link>) {
    use markdown::mdast::Node;
    let Some(pos) = node.position() else { return };
    let span = pos.start.offset..pos.end.offset;
    let raw = &src[span.clone()];
    match node {
        Node::Text(_) => {
            static WORD: LazyLock<Regex> =
                LazyLock::new(|| Regex::new(r#"[^\s<>"'“”。，；：！？、（）\[\]{}()]+"#).unwrap());
            for token in WORD.find_iter(raw) {
                let label = token
                    .as_str()
                    .trim_end_matches(['.', ',', ';', ':', '!', '?']);
                if let Some((href, path)) = path_target(label) {
                    let start = span.start + token.start();
                    out.push(Link {
                        bytes: start..start + label.len(),
                        path: Some(path),
                        markdown: format!("[{label}](<{href}>)"),
                    })
                }
            }
        }
        Node::InlineCode(t) => {
            if let Some((href, path)) = path_target(&t.value) {
                out.push(Link {
                    bytes: span,
                    path: Some(path),
                    markdown: format!("[{raw}](<{href}>)"),
                })
            }
        }
        Node::Link(link) => {
            let (label, code) = match link.children.as_slice() {
                [Node::Text(t)] => (t.value.as_str(), false),
                [Node::InlineCode(t)] => (t.value.as_str(), true),
                _ => return,
            };
            if let Some(short) = github(&link.url, label) {
                let mark = if code { "\x60" } else { "" };
                out.push(Link {
                    bytes: span,
                    path: None,
                    markdown: format!("[{mark}{short}{mark}](<{}>)", link.url),
                })
            }
        }
        Node::Code(_)
        | Node::Html(_)
        | Node::Image(_)
        | Node::ImageReference(_)
        | Node::LinkReference(_)
        | Node::Definition(_) => (),
        _ => {
            for part in node.children().into_iter().flatten() {
                scan(part, src, out)
            }
        }
    }
}
fn anchors(text: &str) -> Vec<Link> {
    let mut out = Vec::new();
    if let Ok(root) = markdown::to_mdast(text, &markdown::ParseOptions::gfm()) {
        scan(&root, text, &mut out)
    }
    out
}
fn insert_links<'a>(
    src: &'a str,
    items: &[Link],
    known: &HashSet<String>,
) -> std::borrow::Cow<'a, str> {
    let mut output = String::new();
    let mut at = 0;
    for item in items {
        if item.path.as_ref().is_some_and(|p| !known.contains(p)) {
            continue;
        }
        output.push_str(&src[at..item.bytes.start]);
        output.push_str(&item.markdown);
        at = item.bytes.end;
    }
    if at == 0 {
        return std::borrow::Cow::Borrowed(src);
    }
    output.push_str(&src[at..]);
    std::borrow::Cow::Owned(output)
}

pub(crate) fn chat_text<'a>(
    ch: &session::Chat,
    key: &str,
    source: i64,
    text: &'a str,
    w: &mut Window,
    cx: &mut Cx,
) -> std::borrow::Cow<'a, str> {
    use std::{borrow::Cow, rc::Rc};
    static BARE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("(?i)makefile|dockerfile|readme|license").unwrap());
    if !text.contains(['.', '/', '\\']) && !BARE.is_match(text) {
        return Cow::Borrowed(text);
    }
    let mut mounted = false;
    let items = w
        .use_keyed_state(
            format!(
                "paths-{}-{key}-{source}-{}",
                ch.input.entity_id(),
                text.len()
            ),
            cx,
            |_, _| {
                mounted = true;
                Rc::new(anchors(text))
            },
        )
        .read(cx)
        .clone();
    if items.is_empty() {
        return Cow::Borrowed(text);
    }
    if mounted
        && ch.paths.update(cx, |index, _| {
            let first = index.pending.is_empty();
            for path in items.iter().filter_map(|item| item.path.as_ref()) {
                if !index.known.contains(path) && !index.checking.contains(path) {
                    index.pending.insert(path.clone());
                }
            }
            first && !index.pending.is_empty()
        })
    {
        let handle = ch.paths.downgrade();
        let url = resource("tasks", &ch.id, "files");
        cx.defer_in(w, move |a, w, cx| {
            let Ok(check) = handle.update(cx, |paths, _| {
                let batch = std::mem::take(&mut paths.pending);
                paths.checking.extend(batch.iter().cloned());
                batch
            }) else {
                return;
            };
            a.job(
                w,
                cx,
                move |api| {
                    let response = api.request("POST", &url, json!(&check));
                    Ok((check, response.unwrap_or_default()))
                },
                move |_, result, _, cx| {
                    if let Ok((checked, files)) = result {
                        let _ = handle.update(cx, |paths, cx| {
                            paths.checking.retain(|p| !checked.contains(p));
                            let before = paths.known.len();
                            paths.known.extend(
                                files
                                    .items()
                                    .iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_owned),
                            );
                            if paths.known.len() != before {
                                cx.notify()
                            }
                        });
                        cx.notify()
                    }
                },
            );
        })
    }
    insert_links(text, &items, &ch.paths.read(cx).known)
}

#[cfg(test)]
mod chat_tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn only_turn_real_files_into_links() {
        let raw = "读取：references/mock-workflow.md，见 src/a.ts:42:5。 \x60docs/a b.md\x60 https://example.com/a.md v1.2.3\n\n~~~js\nsrc/skip.rs\n~~~";
        let items = anchors(raw);
        assert_eq!(
            items.iter().map(|l| l.path.as_deref()).collect::<Vec<_>>(),
            [
                Some("references/mock-workflow.md"),
                Some("src/a.ts"),
                Some("docs/a b.md")
            ]
        );
        let linked = insert_links(
            raw,
            &items,
            &HashSet::from(["src/a.ts".into(), "docs/a b.md".into()]),
        );
        assert!(linked.contains("[src/a.ts:42:5](<src/a.ts#L42>)"));
        assert!(linked.contains("[\x60docs/a b.md\x60](<docs/a%20b.md>)"));
        assert!(!linked.contains("[references"))
    }
    #[test]
    fn short_refs_keep_destination_and_custom_labels() {
        let raw = "https://github.com/owner/repo/pull/23#files [定制](https://github.com/o/r/issues/4) [\x609492f2ecc\x60](https://github.com/o/r/commit/9492f2eccd12)";
        let links = anchors(raw);
        let out = insert_links(raw, &links, &HashSet::new());
        assert_eq!(
            out,
            "[owner/repo#23](<https://github.com/owner/repo/pull/23#files>) [定制](https://github.com/o/r/issues/4) [\x609492f2e\x60](<https://github.com/o/r/commit/9492f2eccd12>)"
        );
        assert_eq!(
            github("https://github.com.example.org/o/r/issues/2", ""),
            None
        )
    }
}
