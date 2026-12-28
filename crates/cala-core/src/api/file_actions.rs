//! File-tree edits run on the checkout's executor, under the same lock as text saves.
use super::*;
use anyhow::{ensure, Context};
use std::{
    fs,
    io::Write,
    path::{Component, Path as FsPath},
    sync::{LazyLock, Mutex},
};
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
enum Action {
    File { data: Option<String> },
    Folder,
    Move { to: String },
    Copy { to: String },
    Trash,
    Restore { ticket: Uuid },
}
#[derive(Deserialize)]
pub(super) struct Edit {
    path: String,
    #[serde(flatten)]
    action: Action,
}

pub(super) async fn edit(
    State(app): State<Arc<App>>,
    Path(task): Path<String>,
    Json(edits): Json<Vec<Edit>>,
) -> ApiResult {
    let (root, _, guard) = app.task_directory(&task).await?;
    let guard = match guard {
        Some(lock) => lock,
        None => app.worktrees.gate(&root).lock_owned().await,
    };
    if app.db.tasks().get_task(&task)?.race_state.as_deref() == Some("inactive") {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "Inactive Race checkout".into(),
        ));
    }
    let result = tokio::task::spawn_blocking(move || {
        let _guard = guard;
        // Report the committed prefix, including undo information, on a partial failure.
        let mut changes = Vec::new();
        for edit in edits {
            match apply(&root, &edit) {
                Ok(change) => changes.push(change),
                Err(e) => return json!({"changes":changes,"error":format!("{}: {e:#}",edit.path)}),
            }
        }
        json!({"changes":changes})
    })
    .await
    .map_err(anyhow::Error::from)?;
    Ok(Json(result))
}

// Resolve the parent only. Moving or trashing a symlink acts on the link.
fn entry(root: &FsPath, relative: &str) -> Result<PathBuf> {
    let path = FsPath::new(relative);
    ensure!(
        !relative.is_empty()
            && path.components().all(
                |part| matches!(part, Component::Normal(name) if !name.eq_ignore_ascii_case(".git"))
            ),
        "Invalid workspace path"
    );
    let parent = root.join(path.parent().unwrap()).canonicalize()?;
    ensure!(
        parent.starts_with(root)
            && !parent
                .strip_prefix(root)?
                .components()
                .any(|p| p.as_os_str().eq_ignore_ascii_case(".git")),
        "Invalid workspace directory"
    );
    Ok(parent.join(path.file_name().unwrap()))
}

fn vacant(path: &FsPath) -> Result<()> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
        Ok(_) => anyhow::bail!(
            "{} already exists",
            path.file_name().unwrap().to_string_lossy()
        ),
    }
}

fn copy_tree(from: &FsPath, to: &FsPath) -> Result<()> {
    let meta = from.symlink_metadata()?;
    if meta.is_dir() {
        fs::create_dir(to)?;
        for item in fs::read_dir(from)? {
            let item = item?;
            if item.file_name() != ".git" {
                copy_tree(&item.path(), &to.join(item.file_name()))?;
            }
        }
    } else if meta.is_file() {
        fs::copy(from, to)?;
    } else {
        #[cfg(unix)]
        if meta.is_symlink() {
            std::os::unix::fs::symlink(fs::read_link(from)?, to)?;
            return Ok(());
        }
        anyhow::bail!("Unsupported file type");
    }
    Ok(())
}

fn apply(root: &FsPath, edit: &Edit) -> Result<Value> {
    let path = &edit.path;
    let from = entry(root, path)?;
    match &edit.action {
        Action::File { data } => {
            let bytes = data
                .as_ref()
                .map(base64::decode)
                .transpose()?
                .unwrap_or_default();
            let mut temp = tempfile::NamedTempFile::new_in(from.parent().unwrap())?;
            temp.write_all(&bytes)?;
            temp.persist_noclobber(&from)?;
        }
        Action::Folder => fs::create_dir(&from)?,
        Action::Move { to } | Action::Copy { to } => {
            let mut dest = entry(root, to)?;
            let copy = matches!(edit.action, Action::Copy { .. });
            if copy && dest == from {
                let (base, ext) = if from.is_dir() {
                    (path.as_str(), String::new())
                } else {
                    let ext = from
                        .extension()
                        .map(|s| format!(".{}", s.to_string_lossy()))
                        .unwrap_or_default();
                    (&path[..path.len() - ext.len()], ext)
                };
                for n in 1.. {
                    let suffix = if n == 1 {
                        String::new()
                    } else {
                        format!(" {n}")
                    };
                    dest = entry(root, &format!("{base} copy{suffix}{ext}"))?;
                    if dest.symlink_metadata().is_err() {
                        break;
                    }
                }
            }
            ensure!(!dest.starts_with(&from), "Cannot move or copy into itself");
            vacant(&dest)?;
            if copy {
                let temp = tempfile::tempdir_in(dest.parent().unwrap())?;
                let staged = temp.path().join("copy");
                copy_tree(&from, &staged)?;
                move_new(&staged, &dest)?;
            } else {
                move_new(&from, &dest)?;
            }
            return Ok(
                json!({"path":path,"to":dest.strip_prefix(root)?.to_string_lossy().replace(std::path::MAIN_SEPARATOR,"/")}),
            );
        }
        Action::Trash => {
            let trashed = trash(&from)?;
            let ticket = Uuid::new_v4();
            let mut undo = TRASH.lock().unwrap();
            undo.insert(ticket, (from, trashed));
            if undo.len() > 4096 {
                undo.pop_front();
            }
            return Ok(json!({"path":path,"ticket":ticket}));
        }
        Action::Restore { ticket } => {
            vacant(&from)?;
            let (_, src) = TRASH
                .lock()
                .unwrap()
                .get(ticket)
                .filter(|(original, _)| original == &from)
                .cloned()
                .context("Undo unavailable")?;
            move_new(&src, &from)?;
            #[cfg(target_os = "linux")]
            let _ = fs::remove_file(trash_info(&src));
            TRASH.lock().unwrap().remove(ticket);
        }
    }
    Ok(json!({"path":path}))
}

fn move_new(from: &FsPath, to: &FsPath) -> Result<()> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        use std::{ffi::CString, os::unix::ffi::OsStrExt};
        let from = CString::new(from.as_os_str().as_bytes())?;
        let to = CString::new(to.as_os_str().as_bytes())?;
        // Atomic no-replace, including if an agent created the target during a copy.
        #[cfg(target_os = "macos")]
        let rc = unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) };
        #[cfg(target_os = "linux")]
        let rc = unsafe {
            libc::renameat2(
                libc::AT_FDCWD,
                from.as_ptr(),
                libc::AT_FDCWD,
                to.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        };
        if rc != 0 {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    fs::rename(from, to)?;
    Ok(())
}

type Trash = hashlink::LinkedHashMap<Uuid, (PathBuf, PathBuf)>;
static TRASH: LazyLock<Mutex<Trash>> = LazyLock::new(Default::default);

#[cfg(target_os = "macos")]
fn trash(path: &FsPath) -> Result<PathBuf> {
    // The system chooses a unique name and the appropriate volume's Trash.
    let output = std::process::Command::new("/usr/bin/trash")
        .arg("-v")
        .arg(path)
        .env("LC_ALL", "C")
        .output()?;
    ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let log = String::from_utf8(output.stdout)?;
    let dest = log
        .trim_end()
        .strip_prefix(&format!("# Moved \"{}\" to \"", path.display()))
        .and_then(|s| s.strip_suffix('"'))
        .context("Moved to Trash, undo unavailable")?;
    Ok(PathBuf::from(dest))
}

#[cfg(target_os = "linux")]
fn trash_info(path: &FsPath) -> PathBuf {
    path.parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("info")
        .join(format!(
            "{}.trashinfo",
            path.file_name().unwrap().to_string_lossy()
        ))
}
#[cfg(target_os = "linux")]
fn trash(path: &FsPath) -> Result<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|p| p.join(".local/share")))
        .context("Missing home")?
        .join("Trash");
    fs::create_dir_all(base.join("files"))?;
    fs::create_dir_all(base.join("info"))?;
    let dest = base.join("files").join(Uuid::new_v4().to_string());
    let url = url::Url::from_file_path(path).map_err(|_| anyhow::anyhow!("Invalid path"))?;
    let info = trash_info(&dest);
    fs::write(
        &info,
        format!(
            "[Trash Info]\nPath={}\nDeletionDate={}\n",
            url.path(),
            chrono::Local::now().format("%Y-%m-%dT%H:%M:%S")
        ),
    )?;
    if let Err(e) = move_new(path, &dest) {
        let _ = fs::remove_file(info);
        return Err(e);
    }
    Ok(dest)
}
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn trash(_: &FsPath) -> Result<PathBuf> {
    anyhow::bail!("Trash unavailable")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(root: &FsPath, path: &str, action: Action) -> Result<Value> {
        apply(
            root,
            &Edit {
                path: path.into(),
                action,
            },
        )
    }
    #[test]
    fn edits_preserve_existing_files_and_copy_nested_contents() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        run(&root, "docs", Action::Folder)?;
        run(
            &root,
            "docs/test.md",
            Action::File {
                data: Some(base64::encode("hello")),
            },
        )?;
        let copy = || {
            run(
                &root,
                "docs/test.md",
                Action::Copy {
                    to: "docs/test.md".into(),
                },
            )
        };
        assert_eq!(copy()?["to"], "docs/test copy.md");
        assert_eq!(copy()?["to"], "docs/test copy 2.md");
        assert!(run(&root, "docs/test.md", Action::File { data: None }).is_err());
        assert!(run(
            &root,
            "docs/test.md",
            Action::Move {
                to: "docs/test copy.md".into()
            }
        )
        .is_err());
        assert!(run(
            &root,
            "docs",
            Action::Copy {
                to: "docs/sub".into()
            }
        )
        .is_err());
        run(
            &root,
            "docs",
            Action::Copy {
                to: "backup".into(),
            },
        )?;
        run(&root, "backup", Action::Move { to: "notes".into() })?;
        assert_eq!(fs::read_to_string(root.join("notes/test.md"))?, "hello");
        Ok(())
    }
    #[test]
    fn edits_stay_in_checkout() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?.join("root");
        fs::create_dir(&root)?;
        #[cfg(unix)]
        std::os::unix::fs::symlink(temp.path(), root.join("outside"))?;
        for path in [
            "",
            ".",
            "../other",
            "/tmp/other",
            ".git",
            ".git/config",
            "outside/child",
        ] {
            assert!(run(&root, path, Action::Folder).is_err(), "{path}");
        }
        Ok(())
    }
}
