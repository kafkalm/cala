//! Claude and Pi append JSON records. Save a byte position with the completed
//! turn, so a cold resume never scans the previous conversation.
use super::*;
use crate::agents::AgentKind;
use serde::Deserialize;
use std::{
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

pub(crate) fn claude_dir(env: &[(String, String)], cwd: &str) -> Option<PathBuf> {
    let home = env
        .iter()
        .find(|(key, _)| key == "CLAUDE_CONFIG_DIR")
        .map(|(_, path)| PathBuf::from(path))
        .or_else(|| std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|path| PathBuf::from(path).join(".claude")))?;
    Some(
        home.join("projects")
            .join(cwd.replace(|c: char| !c.is_ascii_alphanumeric(), "-")),
    )
}

pub(crate) fn path(
    kind: AgentKind,
    dir: Option<PathBuf>,
    thread: &str,
    result: &Value,
) -> Option<PathBuf> {
    match kind {
        AgentKind::Claude => {
            Some(dir?.join(format!("{}.jsonl", uuid::Uuid::parse_str(thread).ok()?)))
        }
        AgentKind::Pi => result["sessionFile"].as_str().map(PathBuf::from),
        _ => None,
    }
}

#[derive(Deserialize)]
struct Record {
    #[serde(rename = "type")]
    kind: String,
    timestamp: Option<String>,
    #[serde(rename = "isMeta", default)]
    meta: bool,
    #[serde(rename = "isSidechain", default)]
    sidechain: bool,
    message: Option<Message>,
}
#[derive(Deserialize)]
struct Message {
    role: String,
    #[serde(default, deserialize_with = "text")]
    content: String,
}
#[derive(Deserialize)]
struct Block {
    #[serde(rename = "type")]
    kind: String,
    text: Option<String>,
}
// Ignore nested tool results, thinking and image data while reading each record.
pub(crate) fn text<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<String, D::Error> {
    struct Text;
    impl<'de> serde::de::Visitor<'de> for Text {
        type Value = String;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("text or message blocks")
        }
        fn visit_str<E>(self, s: &str) -> std::result::Result<String, E> {
            Ok(s.to_owned())
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> std::result::Result<String, A::Error> {
            let mut out = String::new();
            while let Some(block) = seq.next_element::<Block>()? {
                if block.kind == "text" {
                    if let Some(t) = block.text {
                        out.push_str(&t);
                    }
                }
            }
            Ok(out)
        }
    }
    d.deserialize_any(Text)
}

pub(crate) fn sync(db: &Db, task: &str, thread: &str, path: &Path) -> Result<()> {
    let offset:Option<u64>=db.0.lock().unwrap().query_row(
        "SELECT payload->>'$.offset' FROM events WHERE task_id=?1 AND kind IN ('completed','failed','interrupted','session.external')
         AND payload->>'$.thread_id'=?2 AND payload->>'$.offset' IS NOT NULL ORDER BY id DESC LIMIT 1",
        params![task,thread],|row|row.get(0)).optional()?;
    let Some(start) = offset else { return Ok(()) };
    let mut file = File::open(path)?;
    let end = file.metadata()?.len();
    anyhow::ensure!(end >= start, "Native conversation was truncated");
    if end == start {
        return Ok(());
    }
    file.seek(SeekFrom::Start(start))?;
    let mut records = serde_json::Deserializer::from_reader(BufReader::new(file.take(end - start)))
        .into_iter::<Record>();
    let mut active = false;
    while let Some(record) = records.next() {
        let record = record?;
        if record.meta
            || record.sidechain
            || !matches!(record.kind.as_str(), "user" | "assistant" | "message")
        {
            continue;
        }
        let Some(m) = record.message else { continue };
        if m.content.is_empty() || !matches!(m.role.as_str(), "user" | "assistant") {
            continue;
        }
        // A provider may have flushed its last answer after turn/completed.
        active |= m.role == "user";
        if !active {
            continue;
        }
        let at = record
            .timestamp
            .and_then(|t| chrono::DateTime::parse_from_rfc3339(&t).ok())
            .map(|t| t.timestamp_millis());
        db.tasks().event(
            task,
            "session.external",
            json!({"thread_id":thread,"offset":start+records.byte_offset() as u64,
            "role":m.role,"text":m.content,"at":at}),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn only_appended_dialogue_is_imported_once() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Db::open(&dir.path().join("db"), dir.path())?;
        let topic = db.topics().topic("inspiration", "test")?;
        let task = db
            .tasks()
            .task(&topic.id, "test", "hello", "ask_for_approval")?;
        let path = dir.path().join("log");
        let mut log = File::create(&path)?;
        // Sparse prefix must never be read, even for a multi-gigabyte transcript.
        let start = 3_u64 << 30;
        log.seek(SeekFrom::Start(start))?;
        db.tasks().event(
            &task.id,
            "completed",
            json!({"thread_id":"t","offset":start}),
        )?;
        for entry in [
            json!({"type":"assistant","message":{"role":"assistant","content":"late flush"}}),
            json!({"type":"user","message":{"role":"user","content":"Claude question"}}),
            json!({"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Claude answer"}]}}),
            json!({"type":"message","message":{"role":"user","content":[{"type":"text","text":"Pi question"}]}}),
            json!({"type":"message","message":{"role":"toolResult","content":[{"type":"text","text":"hidden"}]}}),
            json!({"type":"message","message":{"role":"assistant","content":[{"type":"text","text":"Pi answer"}]}}),
        ] {
            writeln!(log, "{entry}")?;
        }
        sync(&db, &task.id, "t", &path)?;
        sync(&db, &task.id, "t", &path)?;
        let history = db.read_history(&task.id, 0, 20, None, false)?;
        let texts: Vec<_> = history["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["text"].as_str().unwrap())
            .collect();
        assert_eq!(
            texts,
            [
                "Claude question",
                "Claude answer",
                "Pi question",
                "Pi answer"
            ]
        );
        Ok(())
    }
}
