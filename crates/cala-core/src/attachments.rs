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
    pub(crate) fn path(&self, data: &Path) -> Result<PathBuf> {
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
    if file.exists() {
        // Re-uploading a deduplicated file renews the draft's lease.
        tokio::fs::File::open(&file)
            .await?
            .into_std()
            .await
            .set_modified(std::time::SystemTime::now())?;
    } else {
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
        std::fs::File::open(&path)?.set_modified(std::time::SystemTime::now())?;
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
pub fn image_mime(data: &Path, path: &Path) -> Option<&'static str> {
    let mut parts = path.strip_prefix(data.join("attachments")).ok()?.iter();
    let item = Attachment {
        id: parts.next()?.to_str()?.to_owned(),
        name: parts.next()?.to_str()?.to_owned(),
    };
    if item.path(data).ok()? != path {
        return None;
    }
    mime(path)
}

pub fn input(data: &Path, prompt: &str) -> Value {
    let mut blocks = vec![json!({"type":"text","text":prompt,"text_elements":[]})];
    for path in prompt
        .lines()
        .filter_map(|l| l.strip_prefix(PREFIX))
        .map(Path::new)
    {
        if blocks.len() <= 8 && image_mime(data, path).is_some() && path.is_file() {
            blocks.push(json!({"type":"localImage","path":path}));
        }
    }
    Value::Array(blocks)
}

#[test]
fn image_references_are_scoped_to_the_attachment_directory() {
    let data = Path::new("/data");
    let dir = data.join("attachments").join("a".repeat(64));
    assert_eq!(image_mime(data, &dir.join("截图.PNG")), Some("image/png"));
    assert_eq!(image_mime(data, &dir.join("file.txt")), None);
    assert_eq!(image_mime(data, &dir.join("../other.jpg")), None);
    assert_eq!(image_mime(data, Path::new("/elsewhere/photo.png")), None);
}

// Count from first observation without a reference, not from upload. Read the
// physical events so recoverable sessions and packed output also keep files.
pub(crate) fn cleanup(
    db: &crate::sqlite::Db,
    reader: &rusqlite::Connection,
    data: &Path,
) -> Result<()> {
    let root = data.join("attachments");
    if !root.try_exists()? {
        return Ok(());
    }
    let mut candidates = std::collections::HashSet::new();
    for entry in std::fs::read_dir(&root)? {
        let entry = entry?;
        let hash = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type()?.is_dir()
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            candidates.insert(hash);
        }
    }
    if candidates.is_empty() {
        return Ok(());
    }
    let version = || reader.pragma_query_value(None, "data_version", |r| r.get::<_, i64>(0));
    let before = version()?;
    let mut q=reader.prepare("SELECT prompt FROM topics UNION ALL SELECT prompt FROM tasks
      UNION ALL SELECT prompt FROM session_switches UNION ALL SELECT prompt FROM bot_schedules
      UNION ALL SELECT text FROM bot_items UNION ALL SELECT data FROM bot_items
      UNION ALL SELECT params FROM requests UNION ALL SELECT response FROM requests
      UNION ALL SELECT CAST(result AS TEXT) FROM peer_operations
      UNION ALL SELECT coalesce(cala_gunzip(frame_gzip),payload) FROM events WHERE frame_gzip IS NOT NULL
      UNION ALL SELECT payload FROM events WHERE frame_gzip IS NULL AND instr(payload,'attachments/')>0")?;
    let mut rows = q.query([])?;
    while let Some(row) = rows.next()? {
        if let Some(text) = row.get_ref(0)?.as_str_or_null()? {
            for part in text.split("attachments/").skip(1) {
                if let Some(hash) = part.get(..64) {
                    candidates.remove(hash);
                }
            }
        }
    }
    drop(rows);
    let mut c = db.0.lock().unwrap();
    if before != version()? {
        return Ok(());
    }
    let tx = c.transaction()?;
    let ids = serde_json::to_string(&candidates)?;
    tx.execute(
        "DELETE FROM unreferenced_attachments WHERE hash NOT IN (SELECT value FROM json_each(?))",
        [&ids],
    )?;
    tx.execute(
        "INSERT OR IGNORE INTO unreferenced_attachments(hash) SELECT value FROM json_each(?)",
        [&ids],
    )?;
    let expired = tx
        .prepare(
            "SELECT hash FROM unreferenced_attachments WHERE since<=unixepoch()-30*86400 LIMIT 64",
        )?
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    tx.commit()?;
    drop(c);
    for hash in expired {
        let dir = root.join(&hash);
        for file in std::fs::read_dir(&dir)? {
            let file = file?;
            if file.file_type()?.is_file()
                && file
                    .metadata()?
                    .modified()?
                    .elapsed()
                    .is_ok_and(|t| t.as_secs() >= 30 * 86400)
            {
                std::fs::remove_file(file.path())?;
            }
        }
        let _ = std::fs::remove_dir(dir);
        db.0.lock()
            .unwrap()
            .execute("DELETE FROM unreferenced_attachments WHERE hash=?", [hash])?;
    }
    Ok(())
}

#[test]
fn cleanup_keeps_recoverable_files_and_drops_only_old_orphans() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = crate::sqlite::Db::open(&path, dir.path())?;
    let reader = crate::sqlite::read_connection(&path)?.unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(32 * 86400);
    let make = |letter: &str| -> Result<PathBuf> {
        let file = dir
            .path()
            .join("attachments")
            .join(letter.repeat(64))
            .join("note.txt");
        std::fs::create_dir_all(file.parent().unwrap())?;
        std::fs::File::create(&file)?.set_modified(old)?;
        Ok(file)
    };
    let retained = make("a")?;
    let unused = make("b")?;
    let topic = db.topics().topic("inspiration", "files")?.id;
    let task = db
        .tasks()
        .task(&topic, "test", "goal", "ask_for_approval")?;
    db.tasks()
        .event(&task.id, "agent.frame", json!({"file":retained}))?;
    db.tasks().delete_session(&task.id)?;
    cleanup(&db, &reader, dir.path())?;
    assert!(unused.exists());
    db.0.lock()
        .unwrap()
        .execute("UPDATE unreferenced_attachments SET since=0", [])?;
    cleanup(&db, &reader, dir.path())?;
    assert!(retained.exists() && !unused.exists());
    Ok(())
}
