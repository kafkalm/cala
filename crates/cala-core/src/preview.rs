use crate::App;
use anyhow::{ensure, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileInput {
    pub path: String,
}

impl App {
    pub async fn preview_file(&self, task: &str, path: &str) -> Result<(PathBuf, &'static str)> {
        let task_data = self.db.tasks().get_task(task)?;
        let project: String = self.db.0.lock().unwrap().query_row(
            "SELECT p.workdir FROM projects p JOIN topics t ON t.project_id=p.id WHERE t.id=?",
            [task_data.topic_id],
            |r| r.get(0),
        )?;
        let cwd = match task_data.worktree {
            Some(tree) => crate::worktree::existing_project_dir(&project, &tree).await?,
            None => PathBuf::from(project),
        };
        let relative = Path::new(path);
        ensure!(relative.is_relative(), "Expected a workspace-relative path");
        let root = tokio::fs::canonicalize(cwd).await?;
        let file = tokio::fs::canonicalize(root.join(relative)).await?;
        ensure!(
            file.starts_with(&root),
            "File is outside the Task workspace"
        );
        let kind = match file
            .extension()
            .and_then(|x| x.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "md" | "markdown" => "text/markdown; charset=utf-8",
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "gif" => "image/gif",
            "webp" => "image/webp",
            "pdf" => "application/pdf",
            "txt" | "log" | "csv" => "text/plain; charset=utf-8",
            _ => anyhow::bail!("Unsupported preview file type"),
        };
        let meta = tokio::fs::metadata(&file).await?;
        ensure!(
            meta.is_file() && meta.len() <= 16 * 1024 * 1024,
            "Expected a regular file up to 16 MiB"
        );
        Ok((file, kind))
    }
    pub async fn open_file(&self, task: &str, input: FileInput) -> Result<Value> {
        let (_, mime) = self.preview_file(task, &input.path).await?;
        let result = json!({"task_id":task,"path":input.path,"mime_type":mime});
        self.db.tasks().event(task, "file.opened", result.clone())?;
        Ok(result)
    }
}
