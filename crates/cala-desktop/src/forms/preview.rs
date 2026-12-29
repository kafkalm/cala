//! Same 5× layout and 256 KiB limit as the desktop attachment tray.
//! Only one offline WebKit page exists at a time. After the first frame
//! GPUI owns a 220 × 162 texture, released with the draft.
use super::*;
use std::{io::Read, path::Path, sync::Arc};

#[derive(Default, Clone)]
pub(super) struct Preview {
    pub text: SharedString,
    pub image: Option<Arc<RenderImage>>,
}

fn document(source: &str) -> (String, Vec<u8>) {
    use html5ever::{parse_document, serialize, tendril::TendrilSink};
    use markup5ever_rcdom::{NodeData, RcDom, SerializableHandle};
    let dom = parse_document(RcDom::default(), Default::default()).one(source);
    let mut nodes = vec![(dom.document.clone(), true)];
    let mut text = String::new();
    while let Some((node, mut visible)) = nodes.pop() {
        match &node.data {
            NodeData::Text { contents } if visible && text.len() < 1024 => {
                for word in contents.borrow().split_whitespace() {
                    if !text.is_empty() && !text.ends_with('\n') {
                        text.push(' ')
                    }
                    text.push_str(word);
                    if text.len() >= 1024 {
                        break;
                    }
                }
            }
            NodeData::Element { name, attrs, .. } => {
                attrs.borrow_mut().retain(|attr| {
                    let key = attr.name.local.as_ref();
                    !key.starts_with("on")
                        && !matches!(
                            key,
                            "href" | "srcset" | "action" | "formaction" | "autofocus" | "ping"
                        )
                        && (key != "src" || attr.value.starts_with("data:"))
                });
                match name.local.as_ref() {
                    "head" | "style" | "title" => visible = false,
                    "h1" | "h2" | "h3" | "p" | "br" | "li" | "div" | "pre"
                        if !text.ends_with('\n') =>
                    {
                        text.push('\n')
                    }
                    _ => (),
                }
            }
            _ => (),
        }
        let mut children = node.children.borrow_mut();
        children.retain(|n| match &n.data {
            NodeData::Element { name, .. } => !matches!(
                name.local.as_ref(),
                "meta"
                    | "base"
                    | "link"
                    | "script"
                    | "template"
                    | "iframe"
                    | "frame"
                    | "object"
                    | "embed"
                    | "svg"
                    | "math"
                    | "video"
                    | "audio"
            ),
            NodeData::Doctype { .. } => false,
            _ => true,
        });
        nodes.extend(children.iter().rev().map(|n| (n.clone(), visible)));
    }
    let mut page=br#"<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'">"#.to_vec();
    let tree = SerializableHandle::from(dom.document);
    let _ = serialize(&mut page, &tree, Default::default());
    (text.trim().chars().take(512).collect(), page)
}

#[cfg(any(target_os = "macos", cala_gtk))]
async fn snapshot(
    html: Vec<u8>,
    owner: WeakEntity<Preview>,
    cx: &mut AsyncWindowContext,
) -> Option<Arc<RenderImage>> {
    use std::{
        ffi::{CString, c_char, c_void},
        ptr::NonNull,
        time::Instant,
    };
    unsafe extern "C" {
        fn cala_tile_new(html: *const c_char) -> *mut c_void;
        fn cala_tile_read(tile: *mut c_void, bgra: *mut u8) -> i32;
        fn cala_tile_release(tile: *mut c_void);
    }
    struct Tile(NonNull<c_void>);
    impl Drop for Tile {
        fn drop(&mut self) {
            unsafe { cala_tile_release(self.0.as_ptr()) }
        }
    }
    static QUEUE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _permit = QUEUE.lock().await;
    owner.upgrade()?;
    let html = CString::new(html).ok()?;
    // The platform copies the markup synchronously. Creation, polling
    // and disposal all run on the window thread.
    let tile = Tile(NonNull::new(unsafe { cala_tile_new(html.as_ptr()) })?);
    let start = Instant::now();
    let mut pixels = image::RgbaImage::new(220, 162);
    while start.elapsed() < Duration::from_secs(5) {
        cx.background_executor()
            .timer(Duration::from_millis(35))
            .await;
        owner.upgrade()?;
        match unsafe { cala_tile_read(tile.0.as_ptr(), pixels.as_mut_ptr()) } {
            0 => (),
            1 => return Some(Arc::new(RenderImage::new([image::Frame::new(pixels)]))),
            _ => break,
        }
    }
    None
}

pub(super) fn preview(path: &Path, page: bool, w: &mut Window, cx: &mut Cx) -> Preview {
    let source = w.use_keyed_state(
        format!("excerpt-{}", path.display()),
        cx,
        |w, cx: &mut Context<Preview>| {
            cx.on_release(|v, cx| {
                if let Some(image) = v.image.take() {
                    cx.drop_image(image, None)
                }
            })
            .detach();
            let file = path.to_owned();
            let load = cx.background_spawn(async move {
                let mut bytes = vec![];
                fs::File::open(file)
                    .ok()?
                    .take(if page { 256 * 1024 } else { 2048 })
                    .read_to_end(&mut bytes)
                    .ok()?;
                let src = String::from_utf8_lossy(&bytes);
                Some(if page {
                    document(&src)
                } else {
                    (src.trim().to_owned(), vec![])
                })
            });
            cx.spawn_in(w, async move |weak, cx| {
                let Some((text, html)) = load.await else {
                    return;
                };
                let _ = weak.update_in(cx, |v, w, cx| {
                    v.text = text.into();
                    cx.notify();
                    w.refresh()
                });
                #[cfg(any(target_os = "macos", cala_gtk))]
                if page && let Some(image) = snapshot(html, weak.clone(), cx).await {
                    let _ = weak.update_in(cx, |v, w, cx| {
                        v.image = Some(image);
                        cx.notify();
                        w.refresh()
                    });
                }
                #[cfg(not(any(target_os = "macos", cala_gtk)))]
                let _ = html;
            })
            .detach();
            Preview::default()
        },
    );
    source.read(cx).clone()
}

#[cfg(test)]
mod tests {
    use super::document;
    #[test]
    fn tiles_have_local_styles_and_no_active_content() {
        let (text, page) = document(
            r#"<title>title</title><meta http-equiv=refresh content="0;url=https://bad.invalid"><link rel=stylesheet href="bad.css"><style>h1{color:red}</style><h1 onclick="open()">设计 &amp; 方案</h1><script>no()</script><p>正文</p><img src="https://bad.invalid"><img src="data:image/png;base64,AA">"#,
        );
        assert_eq!(text, "设计 & 方案\n正文");
        let markup = String::from_utf8(page).unwrap();
        assert!(
            markup.contains("default-src 'none'")
                && markup.contains("h1{color:red}")
                && markup.contains("data:image/png")
        );
        for blocked in ["bad.invalid", "<script", "onclick", "bad.css", "refresh"] {
            assert!(!markup.contains(blocked))
        }
    }
}
