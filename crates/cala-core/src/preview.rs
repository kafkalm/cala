use crate::App;
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileInput {
    pub path: String,
}

#[derive(Clone, Copy)]
pub(crate) enum Read {
    Whole,
    Info,
    Part { offset: u64, length: u64 },
}

pub(crate) async fn preview_content(
    file: &Path,
    read: Read,
    check_image: bool,
) -> Result<(Vec<u8>, &'static str)> {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    let mut input = tokio::fs::File::open(file).await?;
    let meta = input.metadata().await?;
    ensure!(meta.is_file(), "Expected a regular file");
    let size = meta.len();
    let kind = crate::attachments::mime(file).unwrap_or_else(|| {
        match file
            .extension()
            .and_then(|x| x.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "md" | "markdown" => "text/markdown; charset=utf-8",
            "pdf" => "application/pdf",
            _ => "text/plain; charset=utf-8",
        }
    });
    // Always validate a reply image against the start of the same open file,
    // including when the client requests a later range.
    let mut head = Vec::new();
    if check_image || matches!(read, Read::Info) {
        (&mut input).take(4096).read_to_end(&mut head).await?;
        if check_image {
            let valid = match kind {
                "image/png" => head.starts_with(b"\x89PNG\r\n\x1a\n"),
                "image/jpeg" => head.starts_with(b"\xff\xd8\xff"),
                "image/gif" => head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a"),
                "image/webp" => head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP"),
                _ => false,
            };
            ensure!(valid, "Invalid image header");
        }
    }
    let mime = |bytes: &[u8], partial: bool| {
        if kind.starts_with("text/plain")
            && (bytes.contains(&0)
                || std::str::from_utf8(bytes).is_err_and(|e| !partial || e.error_len().is_some()))
        {
            "application/octet-stream"
        } else {
            kind
        }
    };
    let (offset, length) = match read {
        Read::Info => {
            let typ = if head.starts_with(b"%PDF-") {
                "application/pdf"
            } else {
                mime(&head, size > head.len() as u64)
            };
            return Ok((
                serde_json::to_vec(&json!({"path":file, "size":size,"mime":typ}))?,
                "application/json",
            ));
        }
        Read::Part { offset, length } => {
            ensure!(
                offset <= size && length <= 1024 * 1024,
                "Invalid file range"
            );
            (offset, length)
        }
        Read::Whole => {
            ensure!(
                size <= 16 * 1024 * 1024,
                "Use ranged reads for files over 16 MiB"
            );
            (0, size)
        }
    };
    if !head.is_empty() || offset != 0 {
        input.seek(std::io::SeekFrom::Start(offset)).await?;
    }
    let mut bytes = Vec::new();
    input.take(length).read_to_end(&mut bytes).await?;
    let typ = if matches!(read, Read::Whole) {
        mime(&bytes, false)
    } else {
        kind
    };
    Ok((bytes, typ))
}

pub(crate) type Checkout = (PathBuf, PathBuf, Option<tokio::sync::OwnedMutexGuard<u64>>);

impl App {
    pub(crate) async fn project_directory(&self, id: &str) -> Result<PathBuf> {
        let path: String = self.db.0.lock().unwrap().query_row(
            "SELECT workdir FROM projects WHERE id=?",
            [id],
            |row| row.get(0),
        )?;
        Ok(tokio::fs::canonicalize(path).await?)
    }

    pub(crate) async fn task_directory(&self, task: &str) -> Result<Checkout> {
        self.session_directory(task, false)
            .await?
            .context("Missing workspace")
    }

    pub(crate) fn touch_directory(&self, task: &str) -> Result<()> {
        self.db.0.lock().unwrap().execute(
            "UPDATE topics SET worktree_activity_at=max(coalesce(archived_at+1,0),CAST(round(unixepoch('subsec')*1000) AS INTEGER))
             WHERE worktree AND id=(SELECT topic_id FROM tasks WHERE id=?)",[task])?;
        Ok(())
    }

    pub(crate) async fn session_directory(
        &self,
        task: &str,
        existing_only: bool,
    ) -> Result<Option<Checkout>> {
        let (project, tree): (String, Option<String>) = self
            .db
            .0
            .lock()
            .unwrap()
            .prepare_cached(
                "SELECT p.workdir, e.worktree FROM visible_tasks t
                 JOIN topics topic ON topic.id=t.topic_id
                 JOIN projects p ON p.id=topic.project_id
                 LEFT JOIN task_execution e ON e.task_id=t.id WHERE t.id=?",
            )?
            .query_row([task], |r| Ok((r.get(0)?, r.get(1)?)))
            .context("Task not found")?;
        if let Some(ref tree) = tree {
            if existing_only {
                let Some((cwd, guard)) = self
                    .worktrees
                    .existing_dir(&project, Path::new(tree))
                    .await?
                else {
                    return Ok(None);
                };
                return Ok(Some((
                    tokio::fs::canonicalize(cwd).await?,
                    project.into(),
                    Some(guard),
                )));
            }
        }
        let checkout = self
            .checkout_directory(project, tree.map(PathBuf::from))
            .await?;
        if checkout.2.is_some() {
            self.touch_directory(task)?
        }
        Ok(Some(checkout))
    }

    pub(crate) async fn checkout_directory(
        &self,
        project: String,
        tree: Option<PathBuf>,
    ) -> Result<Checkout> {
        let (cwd, guard) = match tree {
            Some(tree) => {
                let (cwd, guard) = self.worktrees.preview_dir(&project, &tree).await?;
                (cwd, Some(guard))
            }
            None => (PathBuf::from(&project), None),
        };
        Ok((tokio::fs::canonicalize(cwd).await?, project.into(), guard))
    }
    pub async fn preview_file(&self, task: &str, path: &str) -> Result<(Vec<u8>, &'static str)> {
        self.read_session_file(task, path, false, Read::Whole).await
    }
    pub(crate) async fn read_session_file(
        &self,
        task: &str,
        path: &str,
        existing_only: bool,
        read: Read,
    ) -> Result<(Vec<u8>, &'static str)> {
        let (root, _, _guard) = self
            .session_directory(task, existing_only)
            .await?
            .context("checkout_absent")?;
        let relative = Path::new(path);
        ensure!(relative.is_relative(), "Expected a workspace-relative path");
        let file = tokio::fs::canonicalize(root.join(relative)).await?;
        ensure!(
            file.starts_with(&root),
            "File is outside the Task workspace"
        );
        preview_content(&file, read, false).await
    }
    pub async fn open_file(&self, task: &str, input: FileInput) -> Result<Value> {
        let (info, _) = self
            .read_session_file(task, &input.path, false, Read::Info)
            .await?;
        let info: Value = serde_json::from_slice(&info)?;
        let mime = &info["mime"];
        let mut result = json!({"task_id":task,"path":input.path,"mime_type":mime});
        self.db.tasks().event(task, "file.opened", &result)?;
        result["status"] = json!("preview_requested");
        Ok(result)
    }
    pub async fn preview_tool(&self, task: &str, name: &str, args: Value) -> Result<Value> {
        if name == "open_file" {
            return self.open_file(task, serde_json::from_value(args)?).await;
        }
        let spec = TOOLS
            .iter()
            .find(|t| t.0 == name)
            .context("Unknown preview tool")?;
        let args = args.as_object().context("Expected browser arguments")?;
        ensure!(
            args.len() == spec.2.len()
                && spec
                    .2
                    .iter()
                    .all(|key| args.get(*key).is_some_and(Value::is_string)),
            "Invalid browser arguments"
        );
        self.db.tasks().get_task(task)?;
        let result = self
            .browsers
            .call(task, name, json!(args), self.shutdown.subscribe())
            .await?;
        if name == "browser_open" {
            self.db.tasks().event(
                task,
                "browser.opened",
                json!({"url":result["url"],"title":result["title"]}),
            )?;
        }
        Ok(result)
    }
}
pub const TOOLS: &[(&str, &str, &[&str])] = &[
    (
        "open_file",
        "Request a workspace-relative file preview (Markdown, PDF, plain text or image) in this session. Success confirms the request, not that a client displayed it.",
        &["path"],
    ),
    (
        "browser_open",
        "Open an HTTP(S) URL in this Task's Host browser.",
        &["url"],
    ),
    (
        "browser_snapshot",
        "Read the current page's accessibility snapshot.",
        &[],
    ),
    (
        "browser_click",
        "Click an element by its exact accessible role and name.",
        &["role", "name"],
    ),
    (
        "browser_fill",
        "Fill an element by its exact accessible role and name.",
        &["role", "name", "value"],
    ),
    (
        "browser_screenshot",
        "Capture the current viewport as an image.",
        &[],
    ),
];
pub fn schemas() -> Vec<Value> {
    TOOLS.iter().map(|(name,description,keys)|{
        let properties=keys.iter().map(|k|((*k).to_owned(),json!({"type":"string"}))).collect::<serde_json::Map<_,_>>();
        json!({"name":name,"description":description,"inputSchema":{"type":"object","properties":properties,"required":keys,"additionalProperties":false}})
    }).collect()
}
