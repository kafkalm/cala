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

impl App {
    pub async fn preview_file(
        &self,
        task: &str,
        path: &str,
    ) -> Result<(tokio::fs::File, &'static str)> {
        let task_data = self.db.tasks().get_task(task)?;
        let project: String = self.db.0.lock().unwrap().query_row(
            "SELECT p.workdir FROM projects p JOIN topics t ON t.project_id=p.id WHERE t.id=?",
            [task_data.topic_id],
            |r| r.get(0),
        )?;
        let (cwd, _guard) = match task_data.worktree {
            Some(tree) => {
                let (cwd, guard) = self.worktrees.preview_dir(&project, &tree).await?;
                (cwd, Some(guard))
            }
            None => (PathBuf::from(project), None),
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
        let file = tokio::fs::File::open(file).await?;
        let meta = file.metadata().await?;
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
        "Show a workspace-relative report (Markdown, PDF or plain text) or image to the user.",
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
