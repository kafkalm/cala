use super::*;
use crate::preview::FileInput;

pub(super) async fn open_file(
    State(app): State<Arc<App>>,
    Path(task): Path<String>,
    Json(input): Json<FileInput>,
) -> ApiResult {
    Ok(Json(app.open_file(&task, input).await?))
}
pub(super) async fn file(
    State(app): State<Arc<App>>,
    Path(task): Path<String>,
    Query(input): Query<FileInput>,
) -> Result<Response, ApiError> {
    let (bytes, mime) = app.preview_file(&task, &input.path).await?;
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
