use super::*;
use crate::preview::{preview_content, FileInput, Read};

pub(super) async fn open_file(
    State(app): State<Arc<App>>,
    Path(task): Path<String>,
    Json(input): Json<FileInput>,
) -> ApiResult {
    Ok(Json(app.open_file(&task, input).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PreviewQuery {
    path: String,
    event: Option<i64>,
    #[serde(default)]
    existing_only: bool,
    #[serde(default)]
    stat: bool,
    offset: Option<u64>,
    length: Option<u64>,
}

pub(super) async fn file(
    State(app): State<Arc<App>>,
    super::collaboration::TaskPath(task): super::collaboration::TaskPath,
    Query(input): Query<PreviewQuery>,
) -> Result<Response, ApiError> {
    let read = match (input.stat, input.offset, input.length) {
        (true, None, None) => Read::Info,
        (false, None, None) => Read::Whole,
        (false, Some(offset), Some(length)) => Read::Part { offset, length },
        _ => {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Invalid file range".into(),
            ))
        }
    };
    let path = std::path::Path::new(&input.path);
    let (bytes, mime) = if crate::attachments::image_mime(&app.data, path).is_some() {
        let reference = format!("Cala attachment: {}", path.display());
        let linked: bool = app.db.0.lock().unwrap().query_row(
            "SELECT EXISTS(SELECT 1 FROM tasks WHERE id=?1 AND instr(prompt,?2))
                 OR EXISTS(SELECT 1 FROM events WHERE task_id=?1 AND kind IN ('started','message.steered')
                           AND instr(json_extract(payload,'$.prompt'),?2))",
            rusqlite::params![task, reference], |row| row.get(0),
        ).map_err(anyhow::Error::from)?;
        if !linked {
            return Err(ApiError(StatusCode::NOT_FOUND, "Unknown attachment".into()));
        }
        preview_content(path, read, false).await?
    } else if !path.is_absolute() {
        app.read_session_file(&task, &input.path, input.existing_only, read)
            .await
            .map_err(|err| {
                if err.to_string() == "checkout_absent" {
                    return ApiError(StatusCode::NOT_FOUND, "checkout_absent".into());
                }
                if err
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)
                {
                    ApiError(StatusCode::NOT_FOUND, "File not found".into())
                } else {
                    err.into()
                }
            })?
    } else if let Some(event) = input.event {
        let text = report(app, move |db| agent_reply(db, &task, event)).await?;
        reply_artifact(&text, &input.path, read).await?
    } else if crate::attachments::mime(path).is_some() {
        return Err(anyhow::anyhow!("Expected an image in an agent reply").into());
    } else {
        let session = app.db.tasks().get_task(&task)?.session;
        let home = crate::subscriptions::chatgpt::home(&app, &session.account)
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("CODEX_HOME").map(PathBuf::from))
            .or_else(|| std::env::home_dir().map(|p| p.join(".codex")));
        let thread = session
            .native_session_id
            .filter(|_| session.agent == "codex");
        let (Some(home), Some(thread)) = (home, thread) else {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Expected a workspace-relative path".into(),
            ));
        };
        let bytes = codex_visual(&home, &thread, path).await?;
        (bytes, "text/plain; charset=utf-8")
    };
    Ok((
        [
            ("content-type", mime),
            ("x-content-type-options", "nosniff"),
            ("cache-control", "no-store"),
        ],
        bytes,
    )
        .into_response())
}

fn agent_reply(db: &crate::sqlite::Db, task: &str, event: i64) -> Result<String> {
    let (kind, payload): (String, String) = db.read_session(|db, _| {
        Ok(db.query_row(
            "SELECT kind,payload FROM expanded_events WHERE task_id=? AND id=?
             AND (kind IN ('agent.frame','completed') OR
                  (kind='session.external' AND payload->>'$.role'='assistant'))",
            rusqlite::params![task, event],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    })?;
    let frame: Value = serde_json::from_str(&payload)?;
    if kind == "session.external" {
        return Ok(frame["text"].as_str().unwrap_or_default().to_owned());
    }
    if kind == "completed" {
        return Ok(frame["summary"].as_str().unwrap_or_default().to_owned());
    }
    match crate::agents::history_item(&frame) {
        Some(("assistant", text)) => Ok(text),
        _ => anyhow::bail!("Expected an agent reply"),
    }
}

fn reply_links_to(text: &str, path: &str) -> bool {
    text.split('[').skip(1).any(|link| {
        let Some((_, destination)) = link.split_once("](") else {
            return false;
        };
        let destination = destination.trim_start();
        let (url, end) = match destination.strip_prefix('<') {
            Some(url) => (url, ">"),
            None => (destination, ""),
        };
        let url = url
            .strip_prefix("file://localhost")
            .or_else(|| url.strip_prefix("file://"))
            .or_else(|| url.strip_prefix("sandbox:"))
            .unwrap_or(url);
        let decoded = percent_encoding::percent_decode_str(url).decode_utf8_lossy();
        let Some(rest) = decoded.strip_prefix(path).and_then(|s| s.strip_prefix(end)) else {
            return false;
        };
        rest.trim_start().starts_with(')') || rest.starts_with(" \"") || rest.starts_with(" '")
    })
}

async fn reply_artifact(text: &str, path: &str, read: Read) -> Result<(Vec<u8>, &'static str)> {
    anyhow::ensure!(
        reply_links_to(text, path),
        "File not referenced by this reply"
    );
    let path = std::path::Path::new(path);
    preview_content(path, read, crate::attachments::mime(path).is_some()).await
}

// Only GET may read Codex's own response fragments outside the checkout.
// A reference is scoped to the native thread on this executor.
async fn codex_visual(
    home: &std::path::Path,
    thread: &str,
    path: &std::path::Path,
) -> Result<Vec<u8>> {
    use anyhow::ensure;
    use tokio::io::AsyncReadExt;
    let root = home.join("visualizations");
    ensure!(path.starts_with(&root), "Expected a Codex visualization");
    let root = tokio::fs::canonicalize(root).await?;
    let path = tokio::fs::canonicalize(path).await?;
    ensure!(
        path.starts_with(root)
            && path.parent().and_then(|p| p.file_name()) == Some(thread.as_ref())
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("html")),
        "Expected a visualization for this thread"
    );
    let file = tokio::fs::File::open(path).await?;
    let mut html = String::new();
    const LIMIT: u64 = 1024 * 1024;
    file.take(LIMIT + 1).read_to_string(&mut html).await?;
    ensure!(html.len() as u64 <= LIMIT, "Visualization exceeds 1 MiB");
    Ok(html.into_bytes())
}
pub(super) async fn action(
    State(app): State<Arc<App>>,
    Path((task, action)): Path<(String, String)>,
    Json(args): Json<Value>,
) -> ApiResult {
    Ok(Json(
        app.preview_tool(&task, &format!("browser_{action}"), args)
            .await?,
    ))
}
pub(super) async fn close(State(app): State<Arc<App>>, Path(task): Path<String>) -> ApiResult {
    app.db.tasks().get_task(&task)?;
    app.browsers.close(&task);
    Ok(Json(json!({"closed":true})))
}

#[derive(Deserialize)]
pub(super) struct Upload {
    name: String,
    data: String,
}
pub(super) async fn upload(State(app): State<Arc<App>>, Json(body): Json<Upload>) -> ApiResult {
    Ok(Json(json!(
        crate::attachments::store(&app.data, body.name, &body.data).await?
    )))
}

pub(super) async fn read_browser(
    State(app): State<Arc<App>>,
    Path((task, action)): Path<(String, String)>,
) -> ApiResult {
    if !matches!(action.as_str(), "snapshot" | "screenshot") {
        return Err(ApiError(
            StatusCode::NOT_FOUND,
            "Unknown browser view".into(),
        ));
    }
    Ok(Json(
        app.preview_tool(&task, &format!("browser_{action}"), json!({}))
            .await?,
    ))
}

pub(super) const EDIT_LIMIT: usize = 40 * 1024 * 1024;

#[derive(Deserialize)]
pub(super) struct Edit {
    path: String,
    expected: String,
    text: String,
}

pub(super) async fn save(
    State(app): State<Arc<App>>,
    Path(task): Path<String>,
    Json(edit): Json<Edit>,
) -> ApiResult {
    let (root, _, guard) = app.task_directory(&task).await?;
    let _guard = match guard {
        Some(lock) => lock,
        None => app.worktrees.gate(&root).lock_owned().await,
    };
    if app.db.tasks().get_task(&task)?.race_state.as_deref() == Some("inactive") {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "Inactive Race checkout".into(),
        ));
    }
    let saved = tokio::task::spawn_blocking(move || replace_text(&root, edit))
        .await
        .map_err(anyhow::Error::from)??;
    if !saved {
        return Err(ApiError(StatusCode::CONFLICT, "file_changed".into()));
    }
    Ok(Json(json!({"saved":true})))
}

fn replace_text(root: &std::path::Path, edit: Edit) -> Result<bool> {
    use anyhow::ensure;
    use std::{fs, io::Write, path::Component};
    let relative = std::path::Path::new(&edit.path);
    ensure!(
        relative
            .components()
            .all(|part| matches!(part, Component::Normal(_))),
        "Invalid file path"
    );
    let path = root.join(relative).canonicalize()?;
    ensure!(
        !path
            .strip_prefix(root)?
            .components()
            .any(|p| p.as_os_str().eq_ignore_ascii_case(".git")),
        "Cannot edit Git metadata"
    );
    let meta = fs::metadata(&path)?;
    const LIMIT: u64 = 16 * 1024 * 1024;
    ensure!(
        meta.is_file() && meta.len() <= LIMIT && !meta.permissions().readonly(),
        "Expected writable text file"
    );
    ensure!(
        !edit.text.contains('\0') && !edit.expected.contains('\0'),
        "Expected text"
    );
    let original = fs::read_to_string(&path)?;
    let bom = original.starts_with('\u{feff}');
    let current = original.strip_prefix('\u{feff}').unwrap_or(&original);
    if current == edit.text {
        return Ok(true);
    }
    if current != edit.expected {
        return Ok(false);
    }
    ensure!(
        edit.text.len() as u64 + if bom { 3 } else { 0 } <= LIMIT,
        "File exceeds preview limit"
    );
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    if bom {
        tmp.write_all(b"\xef\xbb\xbf")?;
    }
    tmp.write_all(edit.text.as_bytes())?;
    tmp.as_file().set_permissions(meta.permissions())?;
    tmp.as_file().sync_all()?;
    if fs::read(&path)? != original.as_bytes() {
        return Ok(false);
    }
    tmp.persist(path)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn reply_image_accepts_links_and_embeds_only_for_the_referenced_file() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("design draft.jpg");
        let path = file.to_str().unwrap();
        let jpeg = b"\xff\xd8\xff";
        std::fs::write(&file, jpeg)?;
        let url = path.replace(' ', "%20");
        for text in [
            format!("[design.jpg](file://{url})"),
            format!("[design.jpg](file://localhost{url})"),
            format!("![design]({url})"),
            format!("![design](sandbox:{url})"),
        ] {
            assert_eq!(reply_artifact(&text, path, Read::Whole).await?.0, jpeg);
        }
        for text in [
            path.to_owned(),
            format!("[other]({url}.jpg)"),
            format!("![other](sandbox:{url}.jpg)"),
        ] {
            assert!(reply_artifact(&text, path, Read::Whole).await.is_err());
        }
        Ok(())
    }

    #[tokio::test]
    async fn large_reply_ranges_validate_both_the_link_and_image_header() -> Result<()> {
        use std::io::{Seek, SeekFrom, Write};
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("large.png");
        let path = file.to_str().unwrap();
        let reply = format!("![large]({path})");
        let offset = 19 * 1024 * 1024;
        let mut f = std::fs::File::create(&file)?;
        f.write_all(b"\x89PNG\r\n\x1a\n")?;
        f.seek(SeekFrom::Start(offset))?;
        f.write_all(b"tail")?;
        let (info, _) = reply_artifact(&reply, path, Read::Info).await?;
        let info: Value = serde_json::from_slice(&info)?;
        assert_eq!(info["size"], offset + 4);
        let tail = Read::Part {
            offset,
            length: 1024,
        };
        assert_eq!(reply_artifact(&reply, path, tail).await?.0, b"tail");
        assert!(reply_artifact("unrelated", path, tail).await.is_err());
        assert!(reply_artifact("unrelated", path, Read::Info).await.is_err());
        assert!(reply_artifact(
            &reply,
            path,
            Read::Part {
                offset,
                length: 1024 * 1024 + 1
            }
        )
        .await
        .is_err());
        f.rewind()?;
        f.write_all(b"bad")?;
        assert!(reply_artifact(&reply, path, tail).await.is_err());
        Ok(())
    }

    #[tokio::test]
    async fn reply_files_require_an_exact_link() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let html = dir.path().join("report.html");
        let zip = dir.path().join("logs.zip");
        let html = html.to_str().unwrap();
        let zip = zip.to_str().unwrap();
        std::fs::write(html, "<h1>Report</h1>")?;
        std::fs::write(zip, b"PK\x05\x06\0")?;
        let reply = format!("[Report]( {html} ) · [Logs]({zip})");
        assert_eq!(
            reply_artifact(&reply, html, Read::Whole).await?.0,
            b"<h1>Report</h1>"
        );
        assert_eq!(
            reply_artifact(&reply, zip, Read::Whole).await?.1,
            "application/octet-stream"
        );
        assert!(
            reply_artifact(&format!("[Other]({html}.bak)"), html, Read::Whole)
                .await
                .is_err()
        );
        assert!(reply_artifact(html, html, Read::Whole).await.is_err());
        Ok(())
    }

    #[tokio::test]
    async fn visualization_is_limited_to_thread_html() -> Result<()> {
        let home = tempfile::tempdir()?;
        let dir = home.path().join("visualizations/2026/12/18/thread");
        std::fs::create_dir_all(&dir)?;
        let file = dir.join("flow.html");
        std::fs::write(&file, "<svg/>")?;
        assert_eq!(codex_visual(home.path(), "thread", &file).await?, b"<svg/>");
        assert!(codex_visual(home.path(), "other", &file).await.is_err());
        let text = dir.join("notes.txt");
        std::fs::write(&text, "notes")?;
        assert!(codex_visual(home.path(), "thread", &text).await.is_err());
        let outside = home.path().join("thread");
        std::fs::create_dir(&outside)?;
        std::fs::write(outside.join("flow.html"), "outside")?;
        let escaped = dir.join("../../../../../thread/flow.html");
        assert!(codex_visual(home.path(), "thread", &escaped).await.is_err());
        Ok(())
    }

    #[test]
    fn edit_checks_original_and_preserves_text_format() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().canonicalize()?;
        let path = root.join("notes.md");
        std::fs::write(&path, "\u{feff}first\r\n")?;
        let edit = |name: &str, text: &str| Edit {
            path: name.into(),
            expected: "first\r\n".into(),
            text: text.into(),
        };
        assert!(replace_text(&root, edit("notes.md", "新行\r\n"))?);
        assert!(replace_text(&root, edit("notes.md", "新行\r\n"))?);
        assert!(!replace_text(&root, edit("notes.md", "stale"))?);
        assert_eq!(std::fs::read_to_string(path)?, "\u{feff}新行\r\n");
        assert!(replace_text(&root, edit("../other", "outside")).is_err());
        assert!(replace_text(&root, edit("notes.md", "binary\0")).is_err());
        std::fs::write(root.join(".git"), "first\r\n")?;
        assert!(replace_text(&root, edit(".git", "metadata")).is_err());
        Ok(())
    }
}
