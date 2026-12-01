use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub const MAX_BYTES: usize = 8 * 1024 * 1024;
pub const BODY_LIMIT: usize = MAX_BYTES * 4 / 3 + 4096;
const PREFIX: &str = "Cala attachment: ";

#[derive(Serialize, Deserialize)]
pub struct Attachment {
    pub id: String,
    pub name: String,
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\'])
        && !name.chars().any(char::is_control)
}
impl Attachment {
    fn path(&self, data: &Path) -> Result<PathBuf> {
        ensure!(
            self.id.len() == 64
                && self.id.bytes().all(|c| c.is_ascii_hexdigit())
                && valid_name(&self.name),
            "Invalid attachment reference"
        );
        Ok(data.join("attachments").join(&self.id).join(&self.name))
    }
}
pub async fn store(data: &Path, name: String, encoded: &str) -> Result<Attachment> {
    ensure!(valid_name(&name), "Invalid attachment filename");
    let bytes = base64::decode(encoded).context("Invalid attachment encoding")?;
    ensure!(bytes.len() <= MAX_BYTES, "Attachment exceeds 8 MiB");
    let item = Attachment {
        id: format!("{:x}", Sha256::digest(&bytes)),
        name,
    };
    let file = item.path(data)?;
    let dir = file.parent().unwrap();
    tokio::fs::create_dir_all(dir).await?;
    if !file.exists() {
        let tmp = data
            .join("attachments")
            .join(uuid::Uuid::new_v4().to_string());
        tokio::fs::write(&tmp, bytes).await?;
        if let Err(err) = tokio::fs::rename(&tmp, &file).await {
            let _ = tokio::fs::remove_file(tmp).await;
            if !file.is_file() {
                return Err(err.into());
            }
        }
    }
    Ok(item)
}
pub fn attach(data: &Path, prompt: &mut String, items: &[Attachment]) -> Result<()> {
    ensure!(items.len() <= 8, "Up to eight attachments per message");
    for item in items {
        let path = item.path(data)?;
        ensure!(path.is_file(), "Attachment not uploaded to this executor");
        prompt.push_str(&format!("\n{PREFIX}{}", path.display()));
    }
    Ok(())
}
pub fn mime(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => Some("image/png"),
        "jpeg" | "jpg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}
pub fn input(data: &Path, prompt: &str) -> Value {
    let mut blocks = vec![json!({"type":"text","text":prompt,"text_elements":[]})];
    let root = data.join("attachments");
    for path in prompt
        .lines()
        .filter_map(|l| l.strip_prefix(PREFIX))
        .map(Path::new)
    {
        let Ok(rel) = path.strip_prefix(&root) else {
            continue;
        };
        let mut parts = rel.iter();
        let (Some(id), Some(name), None) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let item = Attachment {
            id: id.to_string_lossy().into(),
            name: name.to_string_lossy().into(),
        };
        if blocks.len() <= 8
            && item.path(data).is_ok_and(|p| p == path)
            && mime(path).is_some()
            && path.is_file()
        {
            blocks.push(json!({"type":"localImage","path":path}));
        }
    }
    Value::Array(blocks)
}
