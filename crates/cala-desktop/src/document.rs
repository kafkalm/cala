//! Files are opened through the task's Core. Edits are serialized against the
//! last acknowledged contents, including while the tab is not on screen.
use super::*;
use gpui_base::TextView;
use gpui_component::input::{Editor, EditorState, GutterStyle, Position, RopeExt};
use std::path::{Path, PathBuf};
use tools::Tab;
mod find;
mod pictures;
mod review;
mod source;
use review::Review;

type DocCx<'a> = Context<'a, Document>;

#[derive(PartialEq, Eq, Clone, Copy)]
enum Mode {
    Source,
    Edit,
    Preview,
    Diff,
}

mod patch;
use patch::Patch;
fn ext(path: &str) -> String {
    Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_lowercase()
}
fn language(path: &str) -> String {
    let ext = ext(path);
    if ext.is_empty()
        && Path::new(path)
            .file_name()
            .is_some_and(|p| p.eq_ignore_ascii_case("Dockerfile"))
    {
        return "dockerfile".to_owned();
    }
    match ext.as_str() {
        "rs" => "rust",
        "md" | "mdx" => "markdown",
        "ts" | "mts" | "cts" => "typescript",
        "py" | "pyi" => "python",
        "jsonl" => "json",
        "plist" => "xml",
        "h" => "c",
        "js" | "mjs" | "cjs" => "javascript",
        "sh" | "zsh" => "bash",
        "yml" => "yaml",
        "hpp" | "cc" | "cxx" => "cpp",
        "rb" => "ruby",
        "htm" => "html",
        "svg" => "xml",
        "cs" => "csharp",
        "kt" | "kts" => "kotlin",
        "txt" | "" => "text",
        s => s,
    }
    .to_string()
}
pub(crate) fn picture(path: &str) -> bool {
    matches!(ext(path).as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif")
}
pub(crate) fn raster(path: &str, typ: &str, bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.starts_with(b"\x89PNG") {
        return Some(ImageFormat::Png);
    }
    if bytes.starts_with(&[255, 216]) {
        return Some(ImageFormat::Jpeg);
    }
    if bytes.starts_with(b"GIF8") {
        return Some(ImageFormat::Gif);
    }
    if bytes.get(8..12) == Some(&b"WEBP"[..]) {
        return Some(ImageFormat::Webp);
    }
    if typ == "image/svg+xml" || ext(path) == "svg" {
        return Some(ImageFormat::Svg);
    }
    if bytes.starts_with(b"BM") && ext(path) == "bmp" {
        return Some(ImageFormat::Bmp);
    }
    None
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    Workspace,
    Commit,
    Local,
    Embedded(i64),
    Picture,
}

pub(super) enum Content {
    Image(rich::Photo),
    Pdf(asset::File),
    Download(asset::File),
    Text(Vec<u8>, Option<Page>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Page {
    index: u64,
    count: u64,
}

// Adjacent pages use the same cut. Prefer a line break in the preceding
// KiB, falling back to a UTF-8 boundary even on a single very long line.
fn text_page(file: &asset::Asset, index: u64) -> anyhow::Result<Content> {
    const PAGE: u64 = 256 * 1024;
    const OVERLAP: u64 = 1024;
    let count = file.size.div_ceil(PAGE);
    let index = index.min(count - 1);
    let start = (index * PAGE).saturating_sub(OVERLAP);
    let end = ((index + 1) * PAGE).min(file.size);
    let mut bytes = file.bytes(start, end - start)?;
    fn cut(slice: &[u8]) -> usize {
        if let Some(i) = slice.iter().rposition(|&b| b == b'\n') {
            return i + 1;
        }
        let last = slice.iter().rposition(|b| b & 0xc0 != 0x80).unwrap_or(0);
        match std::str::from_utf8(&slice[last..]) {
            Err(e) if e.error_len().is_none() => last + e.valid_up_to(),
            _ => slice.len(),
        }
    }
    if index + 1 < count {
        let last = bytes.len() - OVERLAP as usize;
        bytes.truncate(last + cut(&bytes[last..]));
    }
    if index > 0 {
        bytes.drain(..cut(&bytes[..OVERLAP as usize]));
    }
    Ok(Content::Text(bytes, Some(Page { index, count })))
}

fn downloads() -> std::io::Result<PathBuf> {
    dirs::download_dir()
        .or_else(|| dirs::home_dir().map(|p| p.join("Downloads")))
        .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))
}

// The Electron client hands octet streams to the download manager. Use
// only the basename and reserve a new name even for simultaneous clicks.
fn save_download(
    folder: &Path,
    path: &str,
    mut input: impl std::io::Read,
) -> std::io::Result<PathBuf> {
    let file = Path::new(path.rsplit('\\').next().unwrap_or(path));
    let stem = file
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("download");
    let extension = file
        .extension()
        .and_then(|s| s.to_str())
        .map_or_else(String::new, |ext| format!(".{ext}"));
    fs::create_dir_all(folder)?;
    for n in 0u64.. {
        let name = if n == 0 {
            format!("{stem}{extension}")
        } else {
            format!("{stem} ({n}){extension}")
        };
        let target = folder.join(name);
        match fs::File::create_new(&target) {
            Ok(mut out) => {
                let result = std::io::copy(&mut input, &mut out).map(|_| target.clone());
                if result.is_err() {
                    let _ = fs::remove_file(target);
                }
                return result;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    unreachable!()
}

impl Content {
    pub(super) fn read(
        core: &Core,
        task: &str,
        path: &str,
        event: Option<i64>,
        local: bool,
        svg: SvgRenderer,
    ) -> anyhow::Result<Self> {
        Self::read_page(core, task, path, event, local, svg, 0)
    }
    fn read_page(
        core: &Core,
        task: &str,
        path: &str,
        event: Option<i64>,
        local: bool,
        svg: SvgRenderer,
        index: u64,
    ) -> anyhow::Result<Self> {
        let file = if local {
            asset::Asset::local(path)?
        } else {
            asset::Asset::fetch(core, task, path, event)?
        };
        if file.mime == "application/pdf" || local && file.bytes(0, 5)? == b"%PDF-" {
            return Ok(Self::Pdf(file.file()?));
        }
        if file.mime == "application/octet-stream" {
            return Ok(Self::Download(file.file()?));
        }
        if picture(path) || file.mime.starts_with("image/") {
            return rich::Photo::from_file(file, path, svg, (u32::MAX, u32::MAX)).map(Self::Image);
        }
        // The editor saves a complete file with an optimistic content check.
        // Larger files use read-only pages and never send a partial edit.
        if file.size > 16 * 1024 * 1024 {
            return text_page(&file, index);
        }
        let bytes = file.bytes(0, file.size)?;
        if let Some(format) = raster(path, &file.mime, &bytes)
            .filter(|format| *format != ImageFormat::Svg || file.mime.starts_with("image/"))
        {
            Ok(Self::Image(rich::Photo::decode(format, bytes, svg)?))
        } else {
            Ok(Self::Text(bytes, None))
        }
    }
}

pub(crate) struct Document {
    parent: WeakEntity<Cala>,
    core: Core,
    task: String,
    pub path: String,
    event: Option<i64>,
    address: String,
    origin: Origin,
    scope: Option<String>,
    pdf: Option<std::rc::Rc<pdf::Pdf>>,
    page: Option<Page>,
    binary: bool,
    pdf_controls: bool,
    loading: bool,
    loaded: bool,
    pub(super) refresh_pending: bool,
    writable: bool,
    mode: Mode,
    line: usize,
    end_line: Option<usize>,
    reveal: Option<usize>,
    target: Option<gpui_component::input::LineDecorationCollection>,
    editor: Option<Entity<EditorState>>,
    image: Option<Entity<rich::Photo>>,
    image_scroll: ScrollHandle,
    zoom: u16,
    patch: Patch,
    comparison: Option<Task<()>>,
    patch_view: patch::Viewport,
    source: source::View,
    original: SharedString,
    preview_source: Option<SharedString>,
    revision: u64,
    pub(super) saving: bool,
    pub(super) moving: bool,
    dirty: bool,
    closing: bool,
    saved: bool,
    error: String,
    diff_error: String,
    copied: bool,
    review: Review,
    focus: FocusHandle,
    find: find::Find,
    pictures: pictures::Cache,
}
impl Document {
    fn new(
        parent: WeakEntity<Cala>,
        core: Core,
        (task, path): (String, String),
        origin: Origin,
        scope: Option<String>,
        focus: FocusHandle,
        writable: bool,
    ) -> Self {
        let writable = writable
            && origin != Origin::Local
            && scope.is_none()
            && !links::absolute(&path)
            && !path.contains("://");
        let mode = if scope.is_some() {
            Mode::Diff
        } else if language(&path) == "markdown" {
            Mode::Preview
        } else if writable {
            Mode::Edit
        } else {
            Mode::Source
        };
        Self {
            parent,
            core,
            task,
            focus,
            find: find::Find::default(),
            pictures: pictures::Cache::default(),
            event: None,
            address: path.clone(),
            path,
            origin,
            scope,
            pdf: None,
            page: None,
            binary: false,
            pdf_controls: false,
            loading: false,
            loaded: false,
            refresh_pending: false,
            writable,
            mode,
            line: 0,
            end_line: None,
            reveal: None,
            target: None,
            editor: None,
            image: None,
            image_scroll: ScrollHandle::new(),
            zoom: 100,
            patch: Patch::default(),
            comparison: None,
            patch_view: patch::Viewport::default(),
            source: Default::default(),
            original: SharedString::default(),
            preview_source: None,
            revision: 0,
            moving: false,
            saving: false,
            dirty: false,
            closing: false,
            saved: false,
            error: String::new(),
            diff_error: String::new(),
            copied: false,
            review: Review::default(),
        }
    }
    fn key(&self) -> (String, String) {
        (self.task.clone(), self.path.clone())
    }
    pub fn hide(&self) {
        if let Some(pdf) = &self.pdf {
            pdf.frame(Bounds::default())
        }
    }
    fn persistent(&self) -> bool {
        self.origin != Origin::Local
            && self.scope.is_none()
            && !links::absolute(&self.path)
            && !self.path.contains("://")
    }
    pub(crate) fn details(&self, cx: &App) -> Value {
        let (match_ix, matches) = self.find_position();
        let edge_line = |bottom: bool| {
            if self.mode == Mode::Edit
                && let Some(editor) = self.editor.as_ref()
            {
                let editor = editor.read(cx);
                let bounds = editor.input_bounds();
                let y = if bottom {
                    bounds.bottom() - px(1.)
                } else {
                    bounds.top() + px(1.)
                };
                let at = editor
                    .index_for_mouse_position(point(bounds.center().x, y))
                    .0;
                return editor.text().offset_to_point(at).row + 1;
            }
            self.source.visible(bottom)
        };
        let list = self.find.preview.as_ref().map(|v| v.read(cx).list_state());
        let file_scroll = list.map_or(0, |s| {
            f32::from(s.scroll_px_offset_for_scrollbar().y) as i32
        });
        let mut values = json!({"notes":self.review.count(),"note_items":self.review.notes.len(),"note_editor":self.review.editor.is_some(),"file_menu":self.review.selected.is_some(),"find_file":self.find.open,"file_hits":matches,"file_hit":match_ix,"file_scroll":file_scroll,"inline_file":matches!(self.origin,Origin::Embedded(_)),"editable":self.writable&&self.page.is_none()&&self.editor.is_some(),
            "file_bytes":self.original.len(),"document_diff":self.mode==Mode::Diff,"diff_scope":self.scope,"diff_hunks":self.patch.count(),"diff_current":self.patch.active(),"diff_folded":self.patch.folded,"diff_selection":self.patch_view.selected().len(),"diff_bytes":self.patch.text.len(),"diff_y":self.patch_view.y(),"diff_scrolled":self.patch_view.y()>0,"diff_bottom":self.patch_view.at_bottom(),"diff_all":!self.patch.text.is_empty() && self.patch_view.selected()==(0..self.patch.text.len()),"diff_added":self.patch.additions,"diff_removed":self.patch.removals,"binary":self.binary,
            "pdf_controls":self.pdf_controls,"pdf_pages":self.pdf.as_ref().map(|p|p.status(0)),
            "pdf_page":self.pdf.as_ref().map(|p|p.status(1)),
            "pdf_zoom":self.pdf.as_ref().map(|p|p.status(2)),
            "pdf_visible":self.pdf.as_ref().is_some_and(|p|p.status(3)>0),
            "file_edit":self.mode==Mode::Edit,"source_colored":self.source.colored(),
            "source_top":edge_line(false),"source_bottom":edge_line(true),
            "edit_center":self.editor.as_ref().filter(|_|self.mode==Mode::Edit).map(|e|{
                let s=e.read(cx);
                let at=s.index_for_mouse_position(s.input_bounds().center()).0;
                s.text().offset_to_point(at).row+1
            }),
            "loaded":self.loaded&&self.error.is_empty(),"preview":self.mode==Mode::Preview,"image":self.image.is_some(),
            "cursor":self.editor.as_ref().map(|e|e.read(cx).cursor_position().line+1),
            "centered_line":self.editor.as_ref().and_then(|e| {
                let s = e.read(cx);
                let row = s.cursor_position().line as usize;
                if self.mode==Mode::Source{return Some(self.source.centered(row))}
                s.row_bounds(row).map(|b| (b.center().y-s.input_bounds().center().y).abs()<=b.size.height)
            }),
            "selection":self.editor.as_ref().map(|e|e.read(cx).selected_range().len())});
        values["file_part"] = self.page.map(|p| p.index + 1).into();
        if let Some(list) = list {
            let (photos, diagrams, failed) = self.pictures.count();
            values["doc_diagrams"] = diagrams.into();
            values["doc_photos"] = photos.into();
            values["doc_failed"] = failed.into();
            values["preview_scrolled"] = (file_scroll != 0).into();
            values["preview_blocks"] = list.item_count().into();
            values["preview_end"] = list.is_scrolled_to_end().into();
        }
        if self.image.is_some() {
            values["image_zoom"] = self.zoom.into();
            let max = self.image_scroll.max_offset().x;
            let offset = self.image_scroll.offset().x;
            values["image_right"] = (max > px(0.) && (max + offset).abs() <= px(1.)).into();
            values["image_left"] = (offset.abs() <= px(1.)).into();
            values["image_overflow"] = (self.image_scroll.max_offset().x > px(0.)).into();
        }
        values
    }
    pub(crate) fn conflict(&self) -> bool {
        self.error == tr("fileConflict")
    }
    pub fn dirty(&self, _: &App) -> bool {
        self.saving || self.dirty
    }
    pub fn tab(&self, _: &App) -> (&'static str, String) {
        let name = self.path.rsplit(['/', '\\']).next().unwrap_or(&self.path);
        let icon = if self.saving || self.loading {
            "loader-circle"
        } else if self.saved {
            "check"
        } else if !self.error.is_empty() {
            "circle-alert"
        } else if self.dirty {
            "circle-dot"
        } else if self.scope.is_some() {
            "git-compare"
        } else if self.image.is_some() {
            "image"
        } else {
            "file-text"
        };
        (
            icon,
            if self.origin == Origin::Commit {
                format!("{name} · {}", &self.scope.as_ref().unwrap()[..8])
            } else if self.scope.is_some() {
                format!("{name} · Diff")
            } else {
                name.into()
            },
        )
    }
    fn source_mode(&self) -> Mode {
        if self.writable && self.page.is_none() {
            Mode::Edit
        } else {
            Mode::Source
        }
    }
    pub(super) fn relocate(&mut self, path: String, address: String, cx: &mut DocCx) {
        self.path = path;
        self.address = address;
        self.event = None;
        self.revision += 1;
        self.comparison = None;
        self.loading = false;
        self.loaded = false;
        self.editor = None;
        self.pictures.clear();
        self.preview_source = None;
        if self.mode == Mode::Preview && language(&self.path) != "markdown" {
            self.mode = self.source_mode()
        }
        cx.notify()
    }
    fn active_field(&self) -> Option<&Entity<EditorState>> {
        match self.mode {
            Mode::Edit | Mode::Source => self.editor.as_ref(),
            _ => None,
        }
    }
    pub fn focus(&mut self, w: &mut Window, cx: &mut DocCx) {
        self.focus.focus(w, cx);
        if self.find.open
            && let Some(field) = &self.find.field
        {
            field.update(cx, |s, cx| s.focus(w, cx));
            return;
        }
        if !self.loaded && !self.loading {
            self.reload(w, cx);
            // The link's mouse-up handler can also set focus. Finish the
            // transfer after dispatch, even if the window has no display link.
            cx.defer_in(w, |d, w, cx| {
                let Some(parent) = d.parent.upgrade() else { return };
                let root = parent.read(cx);
                if root.panel.is_none() && root.tools_visible()
                    && matches!(root.desk().selected(), Some(Tab::File(doc)) if doc.entity_id() == cx.entity_id())
                {
                    d.focus.focus(w, cx)
                }
            });
            return;
        }
        if let Some(editor) = self.active_field().cloned() {
            let line = std::mem::take(&mut self.line);
            let end = self.end_line.take();
            if line > 0
                && let Some(old) = self.target.take()
            {
                old.dispose(cx)
            }
            if self.mode == Mode::Source {
                if line == 0 {
                    return;
                }
                let row = (line - 1).min(editor.read(cx).text().lines_len().saturating_sub(1));
                self.source.target = row..end.unwrap_or(line).max(line);
            }
            editor.update(cx, |s, cx| {
                if line == 0 {
                    s.focus(w, cx);
                    return;
                }
                s.set_cursor_position(Position::new((line - 1) as u32, 0), w, cx);
                self.reveal = Some(s.cursor());
                let bands = TargetLines(line - 1..end.unwrap_or(line).max(line));
                self.target =
                    Some(s.create_line_decorations_collection(std::rc::Rc::new(bands), cx));
                if let Some(last) = end.filter(|n| *n >= line) {
                    let text = s.value();
                    let start = s.cursor();
                    let stop = start
                        + text[start..]
                            .split_inclusive('\n')
                            .take(last - line + 1)
                            .map(str::len)
                            .sum::<usize>();
                    s.set_selected_range_with_direction(start..stop, true, cx);
                }
            });
            if self.mode == Mode::Source {
                self.focus.focus(w, cx)
            }
        }
    }
    fn notify_parent(&self, w: &mut Window, cx: &mut DocCx) {
        cx.defer_in(w, |d, _, cx| {
            let _ = d.parent.update(cx, |_, cx| cx.notify());
        });
        cx.notify()
    }
    fn install(&mut self, text: String, w: &mut Window, cx: &mut DocCx) {
        let lang = language(&self.path);
        self.original = text.into();
        self.pictures.clear();
        self.preview_source = None;
        let editor = cx.new(|cx| {
            let mut editor = EditorState::new(w, cx)
                .language(lang.clone())
                .line_number(true)
                .indent_guides(false)
                .folding(false)
                .scroll_beyond_last_line(Some(0))
                .searchable(false)
                .soft_wrap(true)
                .default_value(self.original.clone());
            self.source.syntax.attach(&lang, &mut editor, cx);
            editor
        });
        cx.observe(&editor, |_, _, cx| cx.notify()).detach();
        if self.writable && self.page.is_none() {
            cx.subscribe_in(&editor, w, |d, input, event, w, cx| {
                if d.editor.as_ref() != Some(input) {
                    return;
                }
                match event {
                    InputEvent::Change => d.changed(w, cx),
                    InputEvent::Blur => d.flush_pending(w, cx),
                    _ => (),
                }
            })
            .detach()
        }
        self.source.reset(editor.read(cx).text().lines_len());
        self.editor = Some(editor);
        self.apply_query(cx);
    }
    pub(super) fn refresh(&mut self, w: &mut Window, cx: &mut DocCx) {
        if !self.refresh_pending || self.loading || self.saving || self.dirty {
            return;
        }
        if !self.loaded {
            return self.reload(w, cx);
        }
        self.refresh_pending = false;
        if self.origin == Origin::Workspace {
            self.read_file(true, w, cx)
        }
    }
    fn reload(&mut self, w: &mut Window, cx: &mut DocCx) {
        self.refresh_pending = false;
        self.read_file(false, w, cx)
    }
    fn read_file(&mut self, background: bool, w: &mut Window, cx: &mut DocCx) {
        self.read_page(self.page.map_or(0, |p| p.index), background, w, cx)
    }
    fn read_page(&mut self, index: u64, background: bool, w: &mut Window, cx: &mut DocCx) {
        if self.saving || self.dirty || self.loading {
            return;
        }
        if self.scope.is_some() {
            self.diff(w, cx);
            return;
        }
        self.revision += 1;
        let revision = self.revision;
        if !background {
            self.loading = true;
            self.error.clear();
            self.notify_parent(w, cx);
        }
        let core = self.core.clone();
        let path = self.path.clone();
        let task = self.task.clone();
        let event = self.event;
        let local = self.origin == Origin::Local;
        let svg = cx.svg_renderer();
        let read = cx.background_spawn(async move {
            Content::read_page(&core, &task, &path, event, local, svg, index)
        });
        cx.spawn_in(w, async move |weak, cx| {
            let result = read.await;
            let _ = weak.update_in(cx, |d, w, cx| {
                if revision != d.revision || background && (d.loading || result.is_err()) {
                    return;
                }
                d.loading = false;
                d.loaded = true;
                if d.dirty || d.saving {
                    return;
                }
                match result {
                    Ok(data) => d.present(data, background, w, cx),
                    Err(e) => d.error = e.to_string(),
                }
                d.notify_parent(w, cx)
            });
        })
        .detach()
    }
    fn present(&mut self, content: Content, background: bool, w: &mut Window, cx: &mut DocCx) {
        if background
            && self.editor.is_some()
            && let Content::Text(bytes, page) = &content
            && *page == self.page
            && bytes == self.original.as_bytes()
        {
            if self.mode == Mode::Diff {
                self.diff(w, cx)
            }
            return;
        }
        self.error.clear();
        if self.origin != Origin::Local {
            self.origin = Origin::Workspace
        }
        self.image = None;
        self.pdf = None;
        self.binary = false;
        let paged = self.page.take().is_some();
        let bytes = match content {
            Content::Image(photo) => {
                self.editor = None;
                self.image = Some(photo.view(cx));
                return;
            }
            Content::Pdf(file) => {
                self.editor = None;
                self.pdf = pdf::Pdf::new(w, file);
                if self.pdf.is_none() {
                    self.error = "Unable to open PDF".into();
                }
                return;
            }
            Content::Download(_) => {
                self.editor = None;
                self.binary = true;
                return;
            }
            Content::Text(bytes, page) => {
                self.page = page;
                if page.is_some() {
                    self.mode = Mode::Source;
                } else if paged {
                    self.mode = self.source_mode();
                }
                bytes
            }
        };
        if let Ok(text) = String::from_utf8(bytes)
            && !text.contains('\0')
        {
            let previous = self.editor.as_ref().filter(|_| background).map(|e| {
                let state = e.read(cx);
                (
                    state.focus_handle(cx).is_focused(w),
                    state.cursor_position(),
                    state.scroll_offset(),
                )
            });
            self.install(text, w, cx);
            if let Some((focused, position, scroll)) = previous
                && let Some(field) = &self.editor
            {
                field.update(cx, |s, cx| {
                    if focused {
                        s.set_cursor_position(position, w, cx)
                    }
                    s.set_scroll_offset(scroll, cx)
                })
            }
            if self.line > 0 {
                self.mode = self.source_mode();
                self.focus(w, cx)
            } else if !background && self.mode == Mode::Edit && self.focus.is_focused(w) {
                self.focus(w, cx)
            }
            if self.mode == Mode::Diff {
                self.diff(w, cx)
            }
        } else {
            self.editor = None;
            self.binary = true
        }
    }
    pub(super) fn follows_scope(&self, path: &str) -> bool {
        self.origin != Origin::Commit && self.scope.is_some() && self.path == path
    }
    fn set_scope(&mut self, scope: &str, active: bool, w: &mut Window, cx: &mut DocCx) {
        let Some(current) = &mut self.scope else {
            return;
        };
        if current == scope || self.origin == Origin::Commit {
            return;
        }
        *current = scope.into();
        self.comparison = None;
        self.loading = false;
        self.loaded = false;
        self.patch = Patch::default();
        self.patch_view = patch::Viewport::default();
        if active {
            self.reload(w, cx)
        }
    }
    fn diff(&mut self, w: &mut Window, cx: &mut DocCx) {
        self.diff_error.clear();
        self.loading = true;
        self.notify_parent(w, cx);
        let core = self.core.clone();
        let scope = self.scope.clone();
        let tail = match (&scope, self.origin) {
            (Some(sha), Origin::Commit) => format!("git-graph?commit={sha}"),
            (Some(s), _) => format!("changes?scope={s}"),
            _ => "changes?head=true".into(),
        };
        let route = resource(
            "tasks",
            &self.task,
            &format!("{tail}&path={}", enc(&self.path)),
        );
        let body = self
            .editor
            .as_ref()
            .map(|e| e.read(cx).value())
            .unwrap_or_default();
        let request = cx.background_spawn(async move {
            let response = core.get(&route)?;
            if scope.is_some() {
                Ok(Patch::parse(response.s("diff").to_owned(), true))
            } else {
                Patch::between(response.s("text"), &body)
            }
        });
        self.comparison = Some(cx.spawn_in(w, async move |d, cx| {
            let result = request.await;
            let _ = d.update_in(cx, |d, w, cx| {
                d.loading = false;
                d.loaded = true;
                match result {
                    Ok(patch) => {
                        if d.mode != Mode::Diff {
                            d.notify_parent(w, cx);
                            return;
                        }
                        if !d.patch.same_content(&patch) {
                            d.patch_view = patch::Viewport::default();
                            d.patch = patch;
                            d.apply_query(cx);
                        }
                    }
                    Err(e) => d.diff_error = e.to_string(),
                }
                d.notify_parent(w, cx)
            });
        }))
    }
    fn change_mode(&mut self, mode: Mode, w: &mut Window, cx: &mut DocCx) {
        if self.mode == Mode::Edit {
            self.flush(false, w, cx)
        }
        if let Some(bands) = self.target.take() {
            bands.dispose(cx)
        }
        self.source.target = 0..0;
        self.source.drag = None;
        if self.mode == Mode::Source && mode == Mode::Edit {
            self.reveal = self
                .editor
                .as_ref()
                .and_then(|e| self.source.reading_anchor(e.read(cx).text().len()));
            self.source.reset(0);
        } else if self.mode == Mode::Edit
            && let Some(e) = &self.editor
        {
            let s = e.read(cx);
            self.source.reset(s.text().lines_len());
            let viewport = s.input_bounds();
            let end = s.text().len();
            self.reveal = Some(if s.scroll_offset().y >= px(0.) {
                0
            } else if s.line_height().is_some_and(|line| {
                let rows = s.display_map().offset_to_display_row(end, false) + 1;
                line * rows as f32 + s.scroll_offset().y <= viewport.size.height
            }) {
                end
            } else {
                s.index_for_mouse_position(viewport.center()).0
            })
        }
        self.mode = mode;
        self.apply_query(cx);
        if mode == Mode::Diff {
            self.focus(w, cx);
            self.diff(w, cx)
        } else {
            self.focus(w, cx)
        }
    }
    fn changed(&mut self, w: &mut Window, cx: &mut DocCx) {
        let Some(field) = &self.editor else { return };
        let value = field.read(cx).value();
        self.update_find_after_edit(&value);
        self.pictures.clear();
        self.preview_source = None;
        #[cfg(target_os = "macos")]
        if !self.dirty && value != self.original {
            application::watch_edits(true)
        }
        self.dirty = value != self.original;
        self.closing = false;
        self.saved = false;
        self.revision += 1;
        let revision = self.revision;
        if !self.dirty && !self.saving {
            self.error.clear()
        }
        // Continuing to type while a slow write is in flight cancels closing,
        // but not the write or the next revision queued behind it.
        cx.defer_in(w, |d, _, cx| {
            let _ = d.parent.update(cx, |a, cx| {
                a.pending_exit = None;
                cx.notify()
            });
        });
        cx.notify();
        if !self.dirty || !self.error.is_empty() {
            return;
        }
        cx.spawn_in(w, async move |weak, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(550))
                .await;
            let _ = weak.update_in(cx, |d, w, cx| {
                if d.revision == revision {
                    d.flush_pending(w, cx)
                }
            });
        })
        .detach()
    }
    fn flush_pending(&mut self, w: &mut Window, cx: &mut DocCx) {
        if self.dirty && !self.saving && self.error.is_empty() {
            self.flush(false, w, cx)
        }
    }
    fn settled(&mut self, w: &mut Window, cx: &mut DocCx) {
        let close = std::mem::take(&mut self.closing);
        let key = self.key();
        let id = cx.entity_id();
        let saved = self.saved;
        let error = !self.error.is_empty();
        let parent = self.parent.clone();
        w.defer(cx, move |w, cx| {
            let _ = parent.update(cx, |a, cx| {
                if !error {
                    a.unsaved.remove(&key);
                    #[cfg(target_os = "macos")]
                    application::watch_edits(a.dirty_files(cx).next().is_some());
                }
                if let Some(exit) = a.pending_exit {
                    if a.request_exit(exit, w, cx) {
                        w.remove_window()
                    }
                    return;
                }
                let Some(i) = a.document_index(id) else {
                    return;
                };
                if saved {
                    a.refresh_explorer(w, cx)
                }
                if close {
                    if error {
                        a.show(Panel::Discard(id), w, cx)
                    } else {
                        a.finish_close(i, w, cx)
                    }
                }
                cx.notify()
            });
        });
        cx.notify()
    }
    pub fn flush(&mut self, close: bool, w: &mut Window, cx: &mut DocCx) {
        let Some(field) = self.editor.as_ref() else {
            return;
        };
        if !self.writable || self.page.is_some() {
            return;
        }
        self.closing |= close;
        if self.saving {
            return;
        }
        if !self.dirty || close && !self.error.is_empty() {
            self.settled(w, cx);
            return;
        }
        self.saving = true;
        self.error.clear();
        let body = field.read(cx).value();
        let payload =
            json!({"path":self.path,"expected":self.original.as_ref(),"text":body.as_ref()});
        let route = resource("tasks", &self.task, "file");
        let core = self.core.clone();
        let write = cx.background_spawn(async move { core.request("PUT", &route, payload) });
        self.notify_parent(w, cx);
        cx.spawn_in(w, async move |d, cx| {
            let result = write.await;
            let _ = d.update_in(cx, |d, w, cx| {
                d.saving = false;
                match result {
                    Ok(_) => {
                        d.origin = Origin::Workspace;
                        d.original = body;
                        d.dirty = d
                            .editor
                            .as_ref()
                            .is_some_and(|e| e.read(cx).value() != d.original);
                        if d.dirty {
                            d.flush(false, w, cx);
                            return;
                        }
                        d.saved_feedback(w, cx)
                    }
                    Err(e) => {
                        d.dirty = true;
                        let msg = e.to_string();
                        d.error = if msg.contains("file_changed") || msg.contains("409") {
                            tr("fileConflict")
                        } else {
                            msg
                        }
                    }
                }
                d.settled(w, cx);
            });
        })
        .detach()
    }
}

struct TargetLines(std::ops::Range<usize>);
impl gpui_component::input::LineDecorationProvider for TargetLines {
    fn line_decorations(
        &self,
        range: std::ops::Range<usize>,
        cx: &App,
    ) -> Vec<gpui_component::input::LineDecoration> {
        let marker = Colors::new(Theme::global(cx).is_dark())
            .focus()
            .opacity(0.12);
        range
            .filter(|row| self.0.contains(row))
            .map(|row| gpui_component::input::LineDecoration::new(row).with_background(marker))
            .collect()
    }
}
impl Cala {
    pub(crate) fn open_original(
        &self,
        task: String,
        path: String,
        event: Option<i64>,
        checkout: Option<links::Checkout>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        self.job(
            w,
            cx,
            move |core| {
                let path =
                    checkout.map_or_else(|| path.clone(), |c| c.resolve(&core, &task, &path));
                let source = asset::Asset::fetch(&core, &task, &path, event)?;
                if let Some(file) = source.local_path() {
                    return Ok((file.to_owned(), true));
                }
                let file = source.file()?;
                Ok((
                    save_download(&downloads()?, &path, fs::File::open(file.path())?)?,
                    false,
                ))
            },
            |a, result, _, cx| match result {
                Ok((path, true)) => cx.open_with_system(&path),
                Ok((path, false)) => cx.reveal_path(&path),
                Err(e) => {
                    a.error = e.to_string();
                    cx.notify()
                }
            },
        )
    }
}
impl Cala {
    pub(super) fn sync_change_scope(&self, w: &mut Window, cx: &mut Cx) {
        let tools = self.desk();
        let scope = if tools
            .explorer
            .as_ref()
            .is_some_and(|e| e.changes.uncommitted)
        {
            "uncommitted"
        } else {
            "all"
        };
        for (i, tab) in tools.tabs.iter().enumerate() {
            if let Tab::File(doc) = tab {
                doc.update(cx, |d, cx| d.set_scope(scope, i == tools.active, w, cx))
            }
        }
    }
    pub(super) fn document_index(&self, id: EntityId) -> Option<usize> {
        self.desk()
            .tabs
            .iter()
            .position(|t| matches!(t, Tab::File(e) if e.entity_id() == id))
    }
    fn dirty_files<'a>(&'a self, cx: &'a App) -> impl Iterator<Item = &'a Entity<Document>> {
        // Open panes keep their own tools. Detached sessions retain only dirty files.
        self.chat
            .iter()
            .chain(self.split.iter().map(|s| &s.held))
            .chain(self.race.iter().flat_map(|r| r.held.values()))
            .flat_map(|chat| &chat.tools.tabs)
            .filter_map(|tab| match tab {
                Tab::File(doc) => Some(doc),
                _ => None,
            })
            .chain(self.unsaved.values())
            .filter(|doc| doc.read(cx).dirty(cx))
    }
    pub(super) fn flush_edits(&self, w: &mut Window, cx: &mut Cx) -> Vec<Entity<Document>> {
        let edits: Vec<_> = self.dirty_files(cx).cloned().collect();
        for doc in &edits {
            doc.update(cx, |d, cx| d.flush_pending(w, cx));
        }
        edits
    }
    pub(super) fn show_failed_edit(
        &mut self,
        edits: &[Entity<Document>],
        w: &mut Window,
        cx: &mut Cx,
    ) -> bool {
        let Some(doc) = edits.iter().find(|e| !e.read(cx).error.is_empty()) else {
            return false;
        };
        let task = doc.read(cx).task.clone();
        if !self.chat.as_ref().is_some_and(|ch| ch.id == task) {
            self.open_session(&task, true, w, cx);
        }
        self.reveal_tools(w, cx);
        let id = doc.entity_id();
        if let Some(i) = self.document_index(id) {
            self.select_tool(i, w, cx);
        } else {
            self.desk_mut().push(Tab::File(doc.clone()), cx);
        }
        self.show(Panel::Discard(id), w, cx);
        true
    }
    pub(crate) fn retain_edits(&mut self, t: &tools::Tools, cx: &App) {
        for item in &t.tabs {
            if let Tab::File(e) = item
                && e.read(cx).dirty(cx)
            {
                self.unsaved.insert(e.read(cx).key(), e.clone());
            }
        }
    }
    pub(crate) fn forget_document(&mut self, e: &Entity<Document>, cx: &App) {
        let key = e.read(cx).key();
        if self.unsaved.get(&key) == Some(e) {
            self.unsaved.remove(&key);
        }
        #[cfg(target_os = "macos")]
        application::watch_edits(self.dirty_files(cx).next().is_some());
    }
    pub(crate) fn save_tabs(&mut self, cx: &mut Cx) {
        if self.collect_tabs(cx) {
            self.prefs.save()
        }
    }
    pub(crate) fn collect_tabs(&mut self, cx: &App) -> bool {
        let Some(ch) = &self.chat else { return false };
        if ch.tools.explorer.is_none() {
            return false;
        }
        if ch.tools.tabs.iter().any(|tab| matches!(tab, Tab::Side)) {
            self.prefs.side_tabs.insert(ch.id.clone());
        } else {
            self.prefs.side_tabs.remove(&ch.id);
        }
        let mut paths = vec![];
        self.prefs.active_file.remove(&ch.id);
        for (i, item) in ch.tools.tabs.iter().enumerate() {
            if let Tab::File(doc) = item
                && doc.read(cx).persistent()
            {
                let path = doc.read(cx).path.clone();
                if i == ch.tools.active {
                    self.prefs.active_file.insert(ch.id.clone(), path.clone());
                }
                paths.push(path)
            }
        }
        if paths.is_empty() {
            self.prefs.tabs.remove(&ch.id);
        } else {
            self.prefs.tabs.insert(ch.id.clone(), paths);
        }
        true
    }
    fn new_doc(
        &self,
        path: String,
        origin: Origin,
        scope: Option<String>,
        cx: &mut Cx,
    ) -> Option<Entity<Document>> {
        let task = self.chat.as_ref()?.id.clone();
        if origin != Origin::Local
            && scope.is_none()
            && let Some(doc) = self.unsaved.get(&(task.clone(), path.clone()))
        {
            return Some(doc.clone());
        }
        let core = self.core.clone()?;
        let parent = cx.weak_entity();
        let writable = self.board.task(&task).s("race_state") != "inactive";
        Some(cx.new(|cx| {
            Document::new(
                parent,
                core,
                (task, path),
                origin,
                scope,
                cx.focus_handle(),
                writable,
            )
        }))
    }
    pub(crate) fn restore_tabs(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(ch) = &self.chat else { return };
        let Some(paths) = self.prefs.tabs.get(&ch.id).cloned() else {
            return;
        };
        let active = self
            .prefs
            .active_file
            .get(&ch.id)
            .and_then(|p| paths.iter().position(|it| it == p))
            .unwrap_or(paths.len().saturating_sub(1));
        let first = self.desk().tabs.len();
        for path in paths {
            if let Some(e) = self.new_doc(path, Origin::Workspace, None, cx) {
                self.desk_mut().push(Tab::File(e), cx)
            }
        }
        if self.desk().tabs.len() > first {
            self.select_tool(first + active, w, cx)
        }
    }
    pub(crate) fn save_file(&mut self, w: &mut Window, cx: &mut Cx) {
        if let Some(Tab::File(doc)) = self.desk().selected() {
            doc.update(cx, |d, cx| d.flush(false, w, cx))
        }
    }
    /// Workspace file entries and in-message snapshots share one tab.
    /// Never replace a pending write or a conflicted draft with an older copy.
    fn file_slot(
        &mut self,
        path: &str,
        origin: Origin,
        scope: Option<&str>,
        cx: &mut Cx,
    ) -> Option<(usize, Entity<Document>)> {
        let old = self.desk().tabs.iter().enumerate().find_map(|(i, tab)| {
            let Tab::File(doc) = tab else { return None };
            let d = doc.read(cx);
            (d.path == path
                && d.scope.as_deref() == scope
                && (d.origin == Origin::Local) == (origin == Origin::Local))
                .then(|| (i, doc.clone()))
        });
        if let Some((i, doc)) = old.as_ref() {
            let d = doc.read(cx);
            if d.origin == origin || d.dirty(cx) {
                return Some((*i, doc.clone()));
            }
        }
        let new = self.new_doc(path.to_string(), origin, scope.map(str::to_owned), cx)?;
        let tab = Tab::File(new.clone());
        let i = if let Some((i, old)) = old {
            old.read(cx).hide();
            self.desk_mut().tabs[i] = tab;
            i
        } else {
            self.desk_mut().push(tab, cx);
            self.desk().active
        };
        Some((i, new))
    }
    pub(super) fn open_commit_diff(&mut self, path: &str, sha: &str, w: &mut Window, cx: &mut Cx) {
        if let Some(slot) = self.file_slot(path, Origin::Commit, Some(sha), cx) {
            self.select_section(slot, 0, None, None, w, cx)
        }
    }
    pub(crate) fn open_snapshot(
        &mut self,
        path: &str,
        event: i64,
        text: &str,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        self.reveal_tools(w, cx);
        let Some((index, doc)) = self.file_slot(path, Origin::Embedded(event), None, cx) else {
            return;
        };
        doc.update(cx, |d, cx| {
            if !d.loaded {
                d.install(text.into(), w, cx);
                d.loaded = true;
            }
        });
        self.select_tool(index, w, cx);
        self.save_tabs(cx)
    }
    pub(crate) fn open_file(&mut self, path: &str, w: &mut Window, cx: &mut Cx) {
        if path.contains("#L")
            && let Some(link) = links::file(path, "")
        {
            return self.show_section(link, None, w, cx);
        }
        let (path, line) = path
            .rsplit_once(':')
            .and_then(|(p, n)| Some((p, n.split('-').next()?.parse::<usize>().ok()?)))
            .unwrap_or((path, 0));
        self.load_document(path, line, None, w, cx)
    }
    pub(crate) fn local_document(&mut self, path: PathBuf, w: &mut Window, cx: &mut Cx) {
        self.reveal_tools(w, cx);
        if let Some(slot) = self.file_slot(&path.to_string_lossy(), Origin::Local, None, cx) {
            self.select_section(slot, 0, None, None, w, cx)
        }
    }
    pub(crate) fn load_document(
        &mut self,
        path: &str,
        line: usize,
        scope: Option<&str>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if scope.is_none() {
            return self.show_section(
                links::FileLink {
                    path: path.into(),
                    line,
                    end: None,
                },
                None,
                w,
                cx,
            );
        }
        self.reveal_tools(w, cx);
        if let Some(slot) = self.file_slot(path, Origin::Workspace, scope, cx) {
            self.select_section(slot, line, None, None, w, cx)
        }
    }
    pub(super) fn show_section(
        &mut self,
        link: links::FileLink,
        event: Option<i64>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let (Some(core), Some(ch)) = (self.core.clone(), &self.chat) else {
            return;
        };
        // A click on an open tab should keep the local edits, even offline.
        if let Some((i, doc)) = ch.tools.tabs.iter().enumerate().find_map(|(i, t)| {
            let Tab::File(doc) = t else { return None };
            let d = doc.read(cx);
            (d.path == link.path
                && d.scope.is_none()
                && d.origin == Origin::Workspace
                && d.loaded
                && d.error.is_empty())
            .then(|| (i, doc.clone()))
        }) {
            self.reveal_tools(w, cx);
            self.select_section((i, doc), link.line, link.end, event, w, cx);
            return;
        }
        let task = ch.id.clone();
        let field = ch.input.entity_id();
        let svg = cx.svg_renderer();
        let read = cx.background_spawn(async move {
            let data = Content::read(&core, &task, &link.path, event, false, svg);
            (link, data)
        });
        // The latest user navigation owns focus. Refresh, restore and automatic
        // opens must not initiate downloads.
        self.desk_mut().opening = Some(cx.spawn_in(w, async move |weak, cx| {
            let (link, result) = read.await;
            let _ = weak.update_in(cx, |a, w, cx| {
                if a.chat
                    .as_ref()
                    .is_some_and(|ch| ch.input.entity_id() == field)
                {
                    a.show_link(link, result, event, w, cx)
                }
            });
        }));
    }
    pub(super) fn show_link(
        &mut self,
        link: links::FileLink,
        result: anyhow::Result<Content>,
        event: Option<i64>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if let Ok(Content::Download(file)) = result {
            self.job(
                w,
                cx,
                move |_| {
                    Ok(save_download(
                        &downloads()?,
                        &link.path,
                        fs::File::open(file.path())?,
                    )?)
                },
                |a, result, _, cx| {
                    if let Err(err) = result {
                        a.error = err.to_string();
                        cx.notify()
                    }
                },
            );
            return;
        }
        if !self.tools_visible() {
            self.reveal_tools(w, cx)
        }
        let Some((i, doc)) = self.file_slot(&link.path, Origin::Workspace, None, cx) else {
            return;
        };
        doc.update(cx, |d, cx| {
            if (!d.loaded || !d.error.is_empty()) && !d.dirty(cx) && !d.loading {
                d.loaded = true;
                d.event = event;
                match result {
                    Ok(content) => d.present(content, false, w, cx),
                    Err(err) => d.error = err.to_string(),
                }
            }
        });
        self.select_section((i, doc), link.line, link.end, event, w, cx)
    }
    fn select_section(
        &mut self,
        (i, doc): (usize, Entity<Document>),
        line: usize,
        end: Option<usize>,
        event: Option<i64>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        doc.update(cx, |d, cx| {
            if event.is_some() {
                d.event = event
            }
            if line > 0 {
                d.line = line;
                d.end_line = end;
                d.mode = d.source_mode();
            }
            cx.notify()
        });
        self.select_tool(i, w, cx);
        self.save_tabs(cx)
    }
}

impl Document {
    fn copy_path(&mut self, w: &mut Window, cx: &mut DocCx) {
        copy_string(self.address.clone(), cx);
        self.copied = true;
        cx.spawn_in(w, async move |d, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1600))
                .await;
            let _ = d.update(cx, |d, cx| {
                d.copied = false;
                cx.notify()
            });
        })
        .detach()
    }
    fn saved_feedback(&mut self, w: &mut Window, cx: &mut DocCx) {
        self.saved = true;
        let revision = self.revision;
        cx.spawn_in(w, async move |weak, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1500))
                .await;
            let _ = weak.update_in(cx, |d, w, cx| {
                if d.revision == revision {
                    d.saved = false;
                    d.notify_parent(w, cx)
                }
            });
        })
        .detach()
    }
    fn download(&mut self, w: &mut Window, cx: &mut DocCx) {
        let home = std::env::home_dir().unwrap_or_default();
        let folder = downloads().unwrap_or_else(|_| home.clone());
        let name = Path::new(&self.path).file_name().and_then(|s| s.to_str());
        let dialog = cx.prompt_for_new_path(if folder.is_dir() { &folder } else { &home }, name);
        let core = self.core.clone();
        let local = self.origin == Origin::Local;
        let path = self.path.clone();
        let task = self.task.clone();
        let event = self.event;
        cx.spawn_in(w, async move |weak, cx| {
            let result = async {
                let Some(target) = dialog.await?? else {
                    return Ok::<_, anyhow::Error>(false);
                };
                cx.background_spawn(async move {
                    let source = if local {
                        asset::Asset::local(&path)?
                    } else {
                        asset::Asset::fetch(&core, &task, &path, event)?
                    }
                    .file()?;
                    if source.path() != target {
                        fs::copy(source.path(), target)?;
                    }
                    Ok::<_, anyhow::Error>(true)
                })
                .await
            }
            .await;
            let _ = weak.update_in(cx, |d, w, cx| {
                match result {
                    Ok(false) => return,
                    Ok(true) => d.saved_feedback(w, cx),
                    Err(e) => d.error = e.to_string(),
                }
                d.notify_parent(w, cx)
            });
        })
        .detach()
    }
    fn controls(&self, c: Colors, width: f32, git: bool, w: &Window, cx: &DocCx) -> Div {
        let narrow = self.editor.is_some() && width <= 490.;
        let mut addr = row()
            .h(px(32.))
            .gap(px(2.))
            .flex_none()
            .child(
                label(self.address.clone(), ty::CONTROL, c.sub)
                    .when(!narrow, |v| v.ml(px(6.)))
                    .font_family(MONO)
                    .flex_1()
                    .text_ellipsis_start()
                    .text_right(),
            )
            .when(self.origin != Origin::Picture, |v| {
                v.child(
                    tool_sized(
                        "copy-path",
                        if self.copied { "check" } else { "copy" },
                        if self.copied { 15. } else { 14. },
                        if self.copied {
                            Colors { sub: c.done, ..c }
                        } else {
                            c
                        },
                        cx,
                        Self::copy_path,
                    )
                    .w(px(30.))
                    .h(px(32.))
                    .tool_label(tr(if self.copied {
                        "copied"
                    } else {
                        "copyFullPath"
                    })),
                )
            });
        if self.origin != Origin::Picture
            && (!matches!(self.origin, Origin::Embedded(_)) || self.persistent())
            && !self.dirty
            && !self.saving
        {
            addr = addr.child(
                tool_sized(
                    "reload-file",
                    if self.loading {
                        "loader-circle"
                    } else {
                        "refresh-cw"
                    },
                    15.,
                    c,
                    cx,
                    Self::reload,
                )
                .w(px(31.))
                .h(px(32.))
                .tool_label(tr("refresh")),
            )
        }
        if self.image.is_some() {
            let change = |larger: bool| {
                let (icon, name, enabled) = if larger {
                    ("plus", "zoomIn", self.zoom < 300)
                } else {
                    ("minus", "zoomOut", self.zoom > 25)
                };
                if enabled {
                    tool_sized(icon, icon, 14., c, cx, move |d, _, _| {
                        d.zoom = if larger { d.zoom + 25 } else { d.zoom - 25 }
                    })
                    .tool_label(tr(name))
                    .w(px(30.))
                    .h(px(32.))
                } else {
                    row()
                        .id(icon)
                        .justify_center()
                        .opacity(0.4)
                        .w(px(30.))
                        .h(px(32.))
                        .flex_none()
                        .child(ui::icon(icon, 14., c.sub))
                }
            };
            addr = addr
                .child(change(false))
                .child(
                    action("reset-zoom", cx, |d, _, _| d.zoom = 100)
                        .tool_label(tr("resetZoom"))
                        .h(px(32.))
                        .flex_none()
                        .px(px(8.))
                        .rounded(px(6.))
                        .hover(move |v| v.bg(c.selected))
                        .child(
                            label(format!("{}%", self.zoom), ty::META, c.sub)
                                .font_features(tabular_numbers()),
                        ),
                )
                .child(change(true));
        }
        let mut out = col()
            .pl(px(16.))
            .pr(px(8.))
            .pt(px(4.))
            .pb(px(4.))
            .bg(c.card)
            .border_b_1()
            .border_color(c.seam)
            .flex_none();
        if let Some(page) = self.page {
            let names = pdf::controls();
            for (i, symbol) in ["chevron-left", "chevron-right"].into_iter().enumerate() {
                let target = if i == 0 {
                    page.index.checked_sub(1)
                } else {
                    (page.index + 1 < page.count).then_some(page.index + 1)
                };
                if i == 1 {
                    addr = addr.child(
                        label(
                            format!("{} / {}", page.index + 1, page.count),
                            ty::CONTROL,
                            c.sub,
                        )
                        .font_features(tabular_numbers()),
                    );
                }
                addr = addr.child(
                    tool_sized(("text-page", i), symbol, 15., c, cx, move |d, w, cx| {
                        if let Some(n) = target {
                            d.read_page(n, false, w, cx)
                        }
                    })
                    .tool_label(names[i + 2])
                    .when(target.is_none(), |v| v.opacity(0.35)),
                );
            }
            out = out.child(addr);
        } else if self.editor.is_some() {
            let mut modes = row()
                .flex_none()
                .when(!narrow, |v| v.ml(px(4.)))
                .gap(px(2.))
                .rounded(px(9.))
                .border_1()
                .border_color(c.seam)
                .bg(c.surface)
                .p(px(2.));
            for (i, (mode, symbol)) in [
                (Mode::Preview, "eye"),
                (self.source_mode(), "code"),
                (Mode::Diff, "git-compare"),
            ]
            .into_iter()
            .enumerate()
            {
                if mode == Mode::Preview && language(&self.path) != "markdown"
                    || mode == Mode::Diff && !self.persistent()
                    || mode == Mode::Diff && !git
                {
                    continue;
                }
                modes = modes.child(
                    tool_sized(
                        ("mode", i),
                        symbol,
                        15.,
                        if mode == self.mode {
                            Colors { sub: c.text, ..c }
                        } else {
                            c
                        },
                        cx,
                        move |d, w, cx| d.change_mode(mode, w, cx),
                    )
                    .tool_label(tr(["preview", "sourceCode", "fileDiffHint"][i]))
                    .w(px(31.))
                    .h(px(25.))
                    .when(mode == self.mode, |v| {
                        v.bg(c.selected).border_1().border_color(c.seam)
                    }),
                );
            }
            let mut diff = None;
            if self.mode == Mode::Diff
                && !self.loading
                && self.diff_error.is_empty()
                && self.patch.count() > 0
            {
                let mut hops = row()
                    .flex_none()
                    .gap(px(4.))
                    .when(width > 355., |v| v.px(px(4.)));
                if self.patch.count() > 1 {
                    for (i, symbol) in ["arrow-up", "arrow-down"].into_iter().enumerate() {
                        hops = hops.child(
                            tool_sized(("hop", i), symbol, 15., c, cx, move |d, _, cx| {
                                d.patch.step(i == 0, &d.patch_view);
                                cx.notify()
                            })
                            .tool_label(tr(if i == 0 {
                                "previousChange"
                            } else {
                                "nextChange"
                            })),
                        )
                    }
                }
                if width > 395. || self.patch.count() == 1 {
                    hops = hops
                        .font_features(tabular_numbers())
                        .child(label(
                            format!("+{}", self.patch.additions),
                            ty::CONTROL,
                            c.done,
                        ))
                        .child(label(
                            format!("−{}", self.patch.removals),
                            ty::CONTROL,
                            c.red,
                        ));
                }
                diff = Some(hops);
            }
            let mut buttons = if narrow {
                if width <= 355. {
                    addr = row().gap(px(2.)).children(diff.take()).child(addr.flex_1());
                }
                out = out.child(addr);
                row()
                    .h(px(32.))
                    .mt(px(2.))
                    .gap(px(2.))
                    .flex_none()
                    .child(modes)
                    .when_some(diff, |v, hops| v.child(spacer()).child(hops))
                    .child(spacer())
            } else {
                addr.children(diff).child(modes)
            };
            buttons = buttons.child(
                tool_sized("find-file", "search", 15., c, cx, |d, w, cx| {
                    if d.find.open {
                        d.end_find(w, cx)
                    } else {
                        d.begin_find(w, cx)
                    }
                })
                .w(px(31.))
                .h(px(32.))
                .tool_label(tr("findInFile"))
                .when(self.find.open, |v| v.bg(c.selected)),
            );
            if !self.review.notes.is_empty() {
                buttons = buttons.child(
                    action("notes", cx, |d, _, cx| {
                        let _ = d.parent.update(cx, |a, cx| {
                            a.panel = Some(Panel::FileReview);
                            cx.notify()
                        });
                    })
                    .gap(px(6.))
                    .px(px(8.))
                    .h(px(32.))
                    .rounded(px(6.))
                    .hover(move |v| v.bg(c.selected))
                    .tool_label(tr("reviewNotes"))
                    .child(icon("message-square", 15., c.sub))
                    .child(label(tr("notes"), ty::META, c.sub))
                    .child(
                        label(self.review.count().to_string(), ty::COUNT_BADGE, c.sub)
                            .font_features(tabular_numbers())
                            .text_center()
                            .min_w(px(22.))
                            .px(px(6.))
                            .rounded_full()
                            .bg(c.text.opacity(0.045)),
                    ),
                );
            }
            out = out.child(buttons);
            if self.error == tr("fileConflict") {
                out = out.child(
                    label(self.error.clone(), ty::NOTE, c.red)
                        .mt(px(2.))
                        .id("write-conflict")
                        .role(gpui::Role::Alert),
                );
            }
        } else {
            out = out.child(addr)
        }
        if self.editor.is_some() && self.find.open {
            out = out.child(self.find_bar(c, w, cx))
        }
        out
    }
}

impl Render for Document {
    fn render(&mut self, w: &mut Window, cx: &mut DocCx) -> impl IntoElement {
        let Some(app) = self.parent.upgrade() else {
            return col();
        };
        let parent = app.read(cx);
        let c = parent.colors;
        if self.persistent()
            && let Some(tree) = &parent.desk().explorer
            && !tree.root.is_null()
            && !links::absolute(&self.path)
        {
            self.address = tree.absolute(&self.path);
        }
        let width = parent.file_pane_width(w);
        let content_width = (width - 56.).max(1.);
        let mut body = col()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::patch_key))
            .on_key_down(cx.listener(Self::source_key))
            .on_key_down(cx.listener(Self::preview_key))
            .flex_1()
            .relative()
            .overflow_hidden()
            .bg(c.surface);
        if self.scope.is_none() {
            body = body.child(
                self.controls(
                    c,
                    width,
                    parent
                        .desk()
                        .explorer
                        .as_ref()
                        .is_none_or(|tree| tree.root["git"] != false),
                    w,
                    cx,
                ),
            )
        }
        if !self.error.is_empty() && (self.editor.is_none() || self.error != tr("fileConflict")) {
            body = body.child(
                row()
                    .p(px(8.))
                    .gap(px(4.))
                    .child(label(self.error.clone(), ty::CONTROL, c.red).flex_1())
                    .when(self.editor.is_none() && self.scope.is_none(), |v| {
                        v.child(button(
                            "open-original",
                            tr("toolsOpenFile"),
                            false,
                            c,
                            cx,
                            |d, w, cx| {
                                if d.origin == Origin::Local {
                                    cx.open_with_system(Path::new(&d.path));
                                    return;
                                }
                                let _ = d.parent.update(cx, |a, cx| {
                                    a.open_original(
                                        d.task.clone(),
                                        d.path.clone(),
                                        d.event,
                                        None,
                                        w,
                                        cx,
                                    )
                                });
                            },
                        ))
                    })
                    .when(self.error != tr("fileConflict"), |v| {
                        v.child(button("retry", tr("retry"), false, c, cx, |d, w, cx| {
                            if d.dirty {
                                d.flush(false, w, cx)
                            } else {
                                d.reload(w, cx)
                            }
                        }))
                    }),
            )
        }
        if let Some(pdf) = &self.pdf {
            if parent.resize.is_none() && !parent.full_bot() && parent.tools_visible() {
                let view = pdf.clone();
                let visible = parent.panel.is_none();
                let mut tone = Colors::new(true);
                tone.sub = rgb(0xf4f4f4).into();
                let mut bar = row()
                    .h(px(56.))
                    .px(px(14.))
                    .gap(px(4.))
                    .flex_none()
                    .bg(rgb(0x3c3c3c));
                let labels = crate::pdf::controls();
                if self.pdf_controls {
                    for (i, name) in ["minus", "plus", "chevron-left", "chevron-right", "maximize"]
                        .into_iter()
                        .enumerate()
                    {
                        bar = bar.child(
                            tool(("pdf", i), name, tone, cx, move |d, _, cx| {
                                if let Some(view) = &d.pdf {
                                    view.command(i as i32);
                                    cx.notify()
                                }
                            })
                            .tool_label(labels[i])
                            .size(px(28.)),
                        )
                    }
                }
                bar = bar
                    .child(spacer())
                    .when(!self.pdf_controls, |bar| {
                        bar.child(
                            tool("pdf-save", "download", tone, cx, Self::download)
                                .tool_label(tr("downloadPDF"))
                                .size(px(32.)),
                        )
                        .child(
                            tool("pdf-print", "printer", tone, cx, |d, _, _| {
                                if let Some(pdf) = &d.pdf {
                                    pdf.command(5)
                                }
                            })
                            .tool_label(labels[5])
                            .size(px(32.)),
                        )
                    })
                    .child(
                        tool(
                            "pdf-more",
                            if self.pdf_controls {
                                "x"
                            } else {
                                "ellipsis-vertical"
                            },
                            tone,
                            cx,
                            |d, _, cx| {
                                d.pdf_controls = !d.pdf_controls;
                                cx.notify()
                            },
                        )
                        .tool_label(tr(if self.pdf_controls {
                            "close"
                        } else {
                            "actions"
                        }))
                        .size(px(32.)),
                    );
                body = body.child(
                    col()
                        .flex_1()
                        .w_full()
                        .p(px(28.))
                        .child(bar)
                        .child(view.panel(visible).w_full().flex_1()),
                )
            }
        } else if self.binary {
            body = body.child(
                row()
                    .flex_1()
                    .justify_center()
                    .gap(px(10.))
                    .child(label(tr("binary"), ty::BODY, c.sub))
                    .child(
                        tool("save-binary", "download", c, cx, Self::download)
                            .tool_label(tr("botDownload")),
                    ),
            )
        } else if let Some(image) = &self.image {
            let original = image.clone();
            let owner = self.parent.clone();
            let scroll = &self.image_scroll;
            let frame = &image.read(cx).frame;
            let natural = frame.size(0);
            let scale = f32::from(self.zoom) / 100.;
            let gutter = scrollbar_gutter(cx);
            // Test the unreserved width first. Zooming past fit can create a
            // horizontal track that in turn makes a vertical gutter necessary.
            let bottom = if scale > 1. { gutter } else { 0. };
            let desired = content_width * scale * natural.height.0 as f32 / natural.width.0 as f32;
            let height = scroll.bounds().size.height;
            let right = if desired + 56. > f32::from(height) {
                gutter
            } else {
                0.
            };
            let viewport = col()
                .id("image-scroll")
                .p(px(28.))
                .size_full()
                .overflow_scroll()
                .track_scroll(scroll)
                .on_mouse_down(MouseButton::Right, move |e, _, cx| {
                    let _ = owner.update(cx, |a, cx| a.copy_image_menu(original.clone(), e, cx));
                })
                .child(
                    img(frame.clone())
                        .w(px((content_width - right).max(1.) * scale))
                        .when(self.zoom < 100, |v| v.mx_auto())
                        .flex_none()
                        .object_fit(ObjectFit::Contain),
                );
            body = body.child(
                col()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .pr(px(right))
                    .pb(px(bottom))
                    .on_children_prepainted(move |children, w, _| {
                        if gutter > 0. && children[0].size.height != height {
                            w.request_animation_frame();
                        }
                    })
                    .child(viewport)
                    .child(viewport_tracks(scroll, right, bottom)),
            );
        } else if self.mode == Mode::Preview
            && let Some(e) = &self.editor
        {
            let parent = self.parent.clone();
            let path = self.path.clone();

            let text = self
                .preview_source
                .get_or_insert_with(|| {
                    let source = prepare_markdown(if self.dirty {
                        e.read(cx).value()
                    } else {
                        self.original.clone()
                    });
                    if links::frontmatter(&source).is_some() {
                        source
                    } else {
                        format!("<!---->\n\n{source}").into()
                    }
                })
                .clone();
            let header = links::frontmatter(&text);
            let mut view = self.preview_text(&text, c, cx);
            let mut gutter = 0.;
            let mut page = col()
                .id("markdown-doc")
                .relative()
                .overflow_hidden()
                .flex_1()
                .min_h_0()
                .pb(px(28.))
                .font_features(tabular_numbers())
                .typography(ty::DOCUMENT_TEXT)
                .font_weight(FontWeight::NORMAL)
                .when(cfg!(target_os = "macos"), |v| v.font(prose_font()));
            // A link definition occupies an invisible final block. Its
            // preceding paragraph already supplied 12px of the bottom inset.
            if let Some(model) = &self.find.preview {
                let list = model.read(cx).list_state();
                if list.max_offset_for_scrollbar().y > px(0.) {
                    gutter = scrollbar_gutter(cx);
                }
                if list.item_count() > 1
                    && list
                        .bounds_for_item(list.item_count() - 1)
                        .is_some_and(|b| b.size.height == px(0.))
                {
                    page = page.pb(px(16.));
                }
            }
            let content_width = (content_width - gutter).max(1.);
            // The leading inset is a list item, so it rolls out of the
            // viewport. An empty HTML comment in the display buffer supplies
            // an anchor when there is no real metadata header. It has no
            // rendered, selectable or searchable text.
            let mut extensions = if let Some((fields, _)) = header {
                metadata(fields, content_width, c)
            } else {
                gpui_base::MarkdownExtensions::default()
                    .block_parser(|node, _| {
                        let markdown::mdast::Node::Html(html) = node else {
                            return None;
                        };
                        (html.position.as_ref()?.start.offset == 0 && html.value == "<!---->").then(
                            || {
                                gpui_base::MarkdownNode::new("top-inset", ())
                                    .text("")
                                    .markdown("")
                            },
                        )
                    })
                    .block_renderer("top-inset", |_, _, _| div().h(px(28.)))
            };
            if text.contains("![") {
                extensions =
                    extensions.plugin(pictures::Pictures::new(cx.weak_entity(), content_width, c));
            }
            if text.contains("~~~") || text.contains("\u{60}\u{60}\u{60}") {
                extensions = pictures::Pictures::new(cx.weak_entity(), content_width, c)
                    .diagrams(extensions);
            }
            // Let the scrollbar reach the pane edge, outside the text inset.
            view = view
                .pl(px(28.))
                .pr(px(28. + gutter))
                .markdown_extensions(extensions);
            body = body.child(
                page.child(
                    view.code_block_actions(conversation::code_bar(
                        content_width,
                        cx.entity_id().as_u64() as usize,
                        c,
                        false,
                    ))
                    .on_link_click(links::on_click(parent, path, None)),
                )
                .children(self.find.center_hit()),
            );
        } else if self.mode == Mode::Diff
            && !self.loading
            && (!self.diff_error.is_empty() || self.patch.text.is_empty())
        {
            body = body.child(
                label(
                    first(&self.diff_error, &tr("noChanges")).to_owned(),
                    ty::BODY,
                    c.sub,
                )
                .p(px(12.)),
            )
        } else if self.mode == Mode::Diff {
            if !self.patch.text.is_empty() {
                body = body.child(self.patch_body(c, cx))
            }
        } else if self.mode == Mode::Source
            && let Some(e) = self.editor.clone()
        {
            body = body.child(self.source_body(&e, c, w, cx));
        } else if let Some(e) = self.active_field().cloned() {
            // Wrap positions depend on the pane width. Reveal once after the
            // layout has measured the target, without recentering on refresh.
            if let Some(byte) = self.reveal.take() {
                let field = e.clone();
                cx.defer(move |cx| {
                    field.update(cx, |s, cx| {
                        if let Some(height) = s.line_height() {
                            let visual = s
                                .display_map()
                                .offset_to_display_row(byte.min(s.text().len()), false);
                            let top =
                                s.input_bounds().size.height * 0.5 - height * (visual as f32 + 0.5);
                            s.set_scroll_y_f64(f64::from(f32::from(top.min(px(0.)))), cx);
                        }
                    });
                });
            }
            // Match the source pane's 10px number padding and 12px text inset.
            // GPUI reserves at least three digits, even for a one-line file.
            let digits = e.read(cx).text().lines_len().max(1).ilog10() + 1;
            let font = w.text_system().resolve_font(&gpui::font(MONO));
            let digit = w.text_system().layout_width(font, px(13.), '0');
            let width = digit * digits as f32 + px(20.);
            let extra = digit * 3u32.saturating_sub(digits) as f32;
            body = body.child(
                col()
                    .flex_1()
                    .relative()
                    .overflow_hidden()
                    .bg(c.surface)
                    .py(px(4.))
                    .child(
                        Editor::new(&e)
                            .ml(px(4.) - extra)
                            .gutter_style(
                                GutterStyle::default()
                                    .with_gap(px(23.))
                                    .with_line_number_color(c.sub)
                                    .with_active_line_number_color(c.sub),
                            )
                            .aria_label(self.path.clone())
                            .appearance(false)
                            .bordered(false)
                            .readonly(self.mode != Mode::Edit || self.moving)
                            .typography(ty::HISTORY_TEXT)
                            .text_color(c.text)
                            .font_weight(FontWeight::NORMAL)
                            .h(relative(1.0)),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(width)
                            .w(px(1.))
                            .bg(c.seam),
                    ),
            )
        }
        if let Some(marks) = self.source_marks() {
            body = body.child(marks)
        }
        if self.loading && (self.mode != Mode::Diff || self.patch.text.is_empty()) {
            body = body.child(col().flex_1().justify_center().items_center().child(icon(
                "loader-circle",
                18.,
                c.muted,
            )))
        }
        if self.editor.is_some() && self.scope.is_none() {
            return col().flex_1().min_h_0().child(
                body.capture_any_mouse_down(cx.listener(|d, e: &MouseDownEvent, w, cx| {
                    if e.button == MouseButton::Right {
                        d.open_file_menu(Some(e.position), w, cx);
                        w.prevent_default();
                        cx.stop_propagation()
                    }
                }))
                .id("document")
                .on_click(cx.listener(|d, e: &ClickEvent, w, cx| d.note_at(e.position(), w, cx))),
            );
        }
        let _ = w;
        body
    }
}

// A real block in the preview list, so large documents with metadata
// share the same scrolling, search and virtualization as plain Markdown.
// Keep the preview in one selectable text view. Blank only the fence
// markers, preserving source byte offsets used by notes and search.
fn prepare_markdown(mut text: SharedString) -> SharedString {
    use markdown::mdast::Node;
    let mut start = 0;
    if let Some((_, body)) = links::frontmatter(&text) {
        start = text.len() - body.len();
        // CommonMark requires matching frontmatter fences.
        if let Some(prefix) = text[..start].trim_end().strip_suffix("...") {
            let mut copy = text.to_string();
            copy.replace_range(prefix.len()..prefix.len() + 3, "---");
            text = copy.into();
        }
    }
    if !text.lines().any(|s| {
        let line = s.trim_start();
        let end = line.trim_start_matches(['~', '\u{60}']);
        let language = end.split_whitespace().next().unwrap_or("");
        line.len() - end.len() >= 3
            && (language.eq_ignore_ascii_case("md") || language.eq_ignore_ascii_case("markdown"))
    }) {
        return text;
    }
    let mut spans = vec![(start, text.len())];
    let mut copy = text.to_string();
    while let Some((begin, end)) = spans.pop() {
        let Ok(Node::Root(root)) =
            markdown::to_mdast(&text[begin..end], &markdown::ParseOptions::gfm())
        else {
            continue;
        };
        for block in root.children {
            let Node::Code(code) = block else { continue };
            let (Some(lang), Some(pos)) = (code.lang, code.position) else {
                continue;
            };
            if !(lang.eq_ignore_ascii_case("md") || lang.eq_ignore_ascii_case("markdown")) {
                continue;
            }
            let range = (begin + pos.start.offset)..(begin + pos.end.offset);
            let raw = &text[range.clone()];
            if let Some(body) = rich::fence_body(raw) {
                let start = range.start + body.start;
                let end = range.start + body.end;
                copy.replace_range(range.start..start, &" ".repeat(body.start));
                copy.replace_range(end..range.end, &" ".repeat(range.end - end));
                spans.push((start, end));
            }
        }
    }
    copy.into()
}

fn metadata(
    fields: Vec<(String, String)>,
    content_width: f32,
    c: Colors,
) -> gpui_base::MarkdownExtensions {
    use gpui_base::{MarkdownExtensions, MarkdownNode};
    let fields = std::sync::Arc::new(fields);
    MarkdownExtensions::default()
        .frontmatter()
        .block_parser(move |node, source| {
            if !matches!(node, markdown::mdast::Node::Yaml(_)) {
                return None;
            }
            let text = fields
                .iter()
                .map(|(k, v)| format!("{k}\n{v}"))
                .collect::<Vec<_>>()
                .join("\n");
            Some(
                MarkdownNode::new("metadata", fields.clone())
                    .text(text)
                    .markdown(source.node_source(node)?.to_owned()),
            )
        })
        .block_renderer("metadata", move |node, w, _| {
            let fields = node
                .data::<std::sync::Arc<Vec<(String, String)>>>()
                .unwrap();
            use unicode_width::UnicodeWidthStr;
            let digit = w.text_system().layout_width(
                w.text_system().resolve_font(&gpui::font(MONO)),
                px(12.),
                '0',
            );
            let widest = fields
                .iter()
                .map(|(k, _)| k.width())
                .max()
                .unwrap_or_default();
            // Round the grid track outwards, otherwise a fractional gap
            // at backing scale can wrap the widest key by one letter.
            let key_width =
                ((digit * widest as f32).ceil() + px(16.)).min(px(content_width * 0.32));
            let mut info = col()
                .flex_none()
                .mb(px(13.))
                .border_y_1()
                .border_color(c.seam);
            for (index, (key, value)) in fields.iter().enumerate() {
                info = info.child(
                    row()
                        .items_start()
                        .py(px(8.))
                        .when(index > 0, |v| v.border_t_1().border_color(c.seam))
                        .child(
                            div().w(key_width).flex_none().pr(px(16.)).child(
                                gpui_component::label::Label::new(key.clone())
                                    .id(("metadata-key", index))
                                    .selectable(true)
                                    .font_family(MONO)
                                    .typography(ty::SOURCE_TEXT)
                                    .text_color(c.sub),
                            ),
                        )
                        .child(
                            div().flex_1().min_w_0().child(
                                gpui_component::label::Label::new(value.clone())
                                    .id(("metadata", index))
                                    .selectable(true)
                                    .typography(ty::DESCRIPTION),
                            ),
                        ),
                );
            }
            div().pt(px(20.)).child(info)
        })
}

#[cfg(test)]
mod tests {
    use super::Patch;
    #[test]
    fn text_pages_join_exactly_across_lines_and_utf8_characters() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let path = file.path().to_str().unwrap();
        for data in ["段落與金額🦀\r\n".repeat(44000), "字🦀".repeat(120000)] {
            std::fs::write(path, &data).unwrap();
            let source = crate::asset::Asset::local(path).unwrap();
            let mut full = String::new();
            for i in 0.. {
                let super::Content::Text(bytes, Some(page)) = super::text_page(&source, i).unwrap()
                else {
                    unreachable!()
                };
                assert_eq!(page.index, i);
                full.push_str(std::str::from_utf8(&bytes).unwrap());
                if i + 1 == page.count {
                    break;
                }
            }
            assert_eq!(full, data);
        }
    }

    #[test]
    fn concurrent_downloads_keep_both_files_and_drop_directory_prefixes() {
        let root = std::env::temp_dir().join(format!("cala-downloads-{}", uuid::Uuid::new_v4()));
        std::thread::scope(|scope| {
            scope.spawn(|| super::save_download(&root, "report/raw.bin", &b"one"[..]).unwrap());
            scope.spawn(|| super::save_download(&root, r"reports\raw.bin", &b"two"[..]).unwrap());
        });
        let mut outputs =
            ["raw.bin", "raw (1).bin"].map(|name| std::fs::read(root.join(name)).unwrap());
        outputs.sort();
        assert_eq!(outputs, [b"one", b"two"]);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn embedded_markdown_retains_source_offsets_and_literal_code() {
        let input = "---\nname: 订单\n...\n\n~~~~MD\r\n~~~markdown\r\n**确认**\r\n~~~\r\n~~~~\n\n~~~~text\n~~~md\n*源码*\n~~~\n~~~~\n~~~mermaid\nflowchart LR\n~~~";
        let text = super::prepare_markdown(input.into());
        assert_eq!(input.len(), text.len());
        assert!(text.starts_with("---\nname: 订单\n---"));
        assert_eq!(text.find("**确认**"), input.find("**确认**"));
        assert!(!text.contains("~~~markdown"));
        assert!(text.contains("~~~~text\n~~~md\n*源码*\n~~~\n~~~~\n~~~mermaid"));
    }
    #[test]
    fn patch_rows_exclude_headers_and_preserve_utf8() {
        let before = "开头\nA\nB\n---\n结束\n";
        let p = Patch::between(before, &before.replace("A", "🧵").replace("---", "+++")).unwrap();
        assert_eq!((p.additions, p.removals, p.count()), (2, 2, 1));
        assert!(p.text.contains("🧵"));
        assert!(Patch::between(before, before).unwrap().text.is_empty());
    }
}
