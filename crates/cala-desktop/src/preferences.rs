//! One process owns a data directory. Save small, frequently edited state together.
use super::*;
use sha2::{Digest, Sha256};
use std::{
    io,
    path::Path,
    sync::{Arc, Mutex},
};

pub(super) fn lock(dir: &Path) -> io::Result<fs::File> {
    fs::create_dir_all(dir)?;
    // The lock must survive atomic replacement of desktop.json.
    let file = fs::File::options()
        .create(true)
        .append(true)
        .open(dir.join("desktop.lock"))?;
    file.try_lock().map_err(|error| match error {
        fs::TryLockError::WouldBlock => io::Error::new(
            io::ErrorKind::WouldBlock,
            format!("Cala Desktop is already using {}", dir.display()),
        ),
        fs::TryLockError::Error(error) => error,
    })?;
    Ok(file)
}

fn write_bytes(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_file_name(format!("desktop-{}.tmp", std::process::id()));
    fs::write(&tmp, bytes)?;
    fs::rename(tmp, path)
}

pub(super) fn history_path(dir: &Path, id: &str) -> std::path::PathBuf {
    // A remote task id can contain JSON and path components.
    dir.join("desktop-side")
        .join(format!("{:x}.json", Sha256::digest(id)))
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub(crate) struct Preferences {
    #[serde(skip)]
    revision: u64,
    #[serde(skip)]
    written: Arc<Mutex<u64>>,
    pub(crate) installed: bool,
    pub(crate) speech: voice::Choice,
    pub(crate) bot_dictation: bool,
    pub(crate) theme: String,
    pub(crate) locale: String,
    pub(crate) space: String,
    pub(crate) project: String,
    pub(crate) compact: bool,
    pub(crate) hide_hidden: bool,
    pub(crate) hide_ignored: bool,
    pub(crate) topic_rail_width: Option<f32>,
    pub(crate) topic_explorer_open: Option<bool>,
    pub(crate) telemetry: Option<[bool; 4]>,
    pub(crate) quotas: HashMap<String, Value>,
    pub(crate) chat_size: u8,
    pub(crate) dock: String,
    pub(crate) completed_time_format: String,
    pub(crate) queue_default: bool,
    pub(crate) queue: Vec<delivery::Queued>,
    #[serde(deserialize_with = "delivery::read_unknown")]
    pub(crate) unknown: HashMap<String, delivery::Pending>,
    pub(crate) creations: HashMap<String, forms::Creation>,
    pub(crate) last_workdir: Option<std::path::PathBuf>,
    pub(crate) draft_files: HashMap<String, Vec<std::path::PathBuf>>,
    pub(crate) draft_references: HashMap<String, Vec<Value>>,
    pub(crate) draft_uploads: HashMap<String, Vec<Value>>,
    pub(crate) terminal_theme: String,
    pub(crate) pane_layouts: HashMap<String, terminal::Layout>,
    pub(crate) bindings: HashMap<String, String>,
    pub(crate) groups: HashMap<String, Vec<navigation::Group>>,
    pub(crate) group_of: HashMap<String, String>,
    pub(crate) visits: HashMap<String, Vec<String>>,
    pub(crate) collapsed: HashSet<String>,
    pub(crate) answers: HashMap<String, requests::Draft>,
    pub(crate) reading: HashMap<String, (i64, f32)>,
    pub(crate) drafts: HashMap<String, String>,
    // Stage old embedded histories once. Only Core stores new replies.
    #[serde(skip_serializing)]
    side_history: HashMap<String, Vec<side::Turn>>,
    #[serde(skip_serializing_if = "HashSet::is_empty")]
    pub(crate) side_tabs: HashSet<String>,
    pub(crate) tabs: HashMap<String, Vec<String>>,
    pub(crate) active_file: HashMap<String, String>,
}
impl Preferences {
    pub(crate) fn load(dir: &Path) -> io::Result<Self> {
        let mut p = match fs::read(dir.join("desktop.json")) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(e),
            Ok(bytes) => match serde_json::from_slice::<Self>(&bytes) {
                Ok(p) => p,
                Err(_) => {
                    // A changed setting must not discard unrelated drafts or receipts.
                    let backup =
                        dir.join(format!("desktop-recovery-{}.json", uuid::Uuid::new_v4()));
                    fs::write(&backup, &bytes)?;
                    eprintln!(
                        "Cala restored readable settings. Original: {}",
                        backup.display()
                    );
                    let mut fields =
                        serde_json::from_slice::<serde_json::Map<String, Value>>(&bytes)
                            .unwrap_or_default();
                    fields.retain(|key, value| {
                        serde_json::from_value::<Self>(json!({(key):value})).is_ok()
                    });
                    serde_json::from_value(Value::Object(fields))?
                }
            },
        };
        if p.locale.is_empty() {
            p.locale = "zh-CN".into();
        }
        if p.chat_size == 0 {
            p.chat_size = 15
        }
        if p.space.is_empty() {
            p.space = "personal".into()
        }
        Ok(p)
    }

    pub(super) fn has_legacy_side(&self, id: &str) -> bool {
        self.side_history.contains_key(id) || history_path(&data_dir(), id).exists()
    }

    pub(super) fn stage_legacy_side(&mut self, id: &str) -> io::Result<()> {
        if self.side_history.contains_key(id) {
            self.try_save()?;
        }
        Ok(())
    }

    pub(crate) fn set_draft(&mut self, key: String, text: String) {
        if text.is_empty() {
            self.drafts.remove(&key);
        } else {
            self.drafts.insert(key, text);
        }
    }

    pub(crate) fn set_draft_parts(
        &mut self,
        task: &str,
        files: &[std::path::PathBuf],
        uploads: &[Value],
        references: &[Value],
    ) {
        fn put<T: Clone>(map: &mut HashMap<String, Vec<T>>, key: &str, items: &[T]) {
            if items.is_empty() {
                map.remove(key);
            } else {
                map.insert(key.to_owned(), items.to_vec());
            }
        }
        put(&mut self.draft_files, task, files);
        put(&mut self.draft_uploads, task, uploads);
        put(&mut self.draft_references, task, references);
    }

    pub(crate) fn save(&mut self) {
        if let Err(e) = self.try_save() {
            eprintln!("Cala desktop settings: {e}")
        }
    }
    pub(crate) fn try_save(&mut self) -> io::Result<()> {
        self.save_to(&data_dir())
    }

    // Each snapshot includes all earlier edits. Background saves can finish
    // out of order, including after a synchronous send or quit.
    fn snapshot(&mut self) -> impl FnOnce(&Path) -> io::Result<()> + Send + use<> {
        self.revision += 1;
        let revision = self.revision;
        let written = self.written.clone();
        let bytes = serde_json::to_vec(self);
        move |dir| {
            let mut latest = written.lock().unwrap();
            if revision <= *latest {
                return Ok(());
            }
            *latest = revision;
            write_bytes(&dir.join("desktop.json"), &bytes?)
        }
    }

    pub(crate) fn save_in_background(&mut self, cx: &mut Cx) {
        // Legacy histories must be migrated before replacing desktop.json.
        if !self.side_history.is_empty() {
            self.save();
            return;
        }
        let write = self.snapshot();
        let revision = self.revision;
        let task = cx.background_spawn(async move { write(&data_dir()) });
        cx.spawn(async move |weak, cx| {
            let result = task.await;
            let _ = weak.update(cx, |app, cx| {
                if app.prefs.revision == revision && app.outbox.draft_unsaved != result.is_err() {
                    app.outbox.draft_unsaved = result.is_err();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn save_to(&mut self, dir: &Path) -> io::Result<()> {
        if !self.side_history.is_empty() {
            fs::create_dir_all(dir.join("desktop-side"))?;
            for (id, turns) in &self.side_history {
                write_bytes(&history_path(dir, id), &serde_json::to_vec(turns)?)?;
            }
        }
        self.snapshot()(dir)?;
        self.side_history.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Preferences, fs, history_path, io, lock};
    use serde_json::{Value, json};

    #[test]
    fn delayed_draft_cannot_overwrite_a_newer_save() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&dir).unwrap();
        let mut prefs = Preferences::default();
        prefs.set_draft("a".into(), "old".into());
        let old = prefs.snapshot();
        prefs.set_draft("a".into(), "new".into());
        let new = prefs.snapshot();
        new(&dir).unwrap();
        old(&dir).unwrap();
        assert_eq!(Preferences::load(&dir).unwrap().drafts["a"], "new");
        let late = prefs.snapshot();
        prefs.set_draft("a".into(), String::new());
        prefs.save_to(&dir).unwrap();
        late(&dir).unwrap();
        assert!(Preferences::load(&dir).unwrap().drafts.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn writer_owns_only_one_directory_and_survives_file_replacement() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let first = lock(&dir).unwrap();
        let mut prefs = Preferences::load(&dir).unwrap();
        prefs.save_to(&dir).unwrap();
        prefs.save_to(&dir).unwrap();
        assert_eq!(lock(&dir).unwrap_err().kind(), io::ErrorKind::WouldBlock);
        drop(lock(&dir.join("other")).unwrap());
        drop(first);
        drop(lock(&dir).unwrap());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn incompatible_setting_preserves_drafts_and_recovery_data() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&dir).unwrap();
        let original = json!({
            "installed":true, "telemetry":[true,true,false],
            "drafts":{"t":"保留"}, "unknown":["previous"],
            "queue":[{"id":"operation","task":"t","stage":"Waiting"}]
        });
        let file = dir.join("desktop.json");
        fs::write(&file, original.to_string()).unwrap();
        let mut prefs = Preferences::load(&dir).unwrap();
        assert!(prefs.installed && prefs.unknown.contains_key("previous"));
        prefs.save_to(&dir).unwrap();
        let saved: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(saved["drafts"], original["drafts"]);
        assert_eq!(saved["queue"][0]["id"], "operation");
        let backup = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .find(|f| {
                f.file_name()
                    .to_string_lossy()
                    .starts_with("desktop-recovery-")
            })
            .unwrap();
        assert_eq!(
            fs::read_to_string(backup.path()).unwrap(),
            original.to_string()
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn drafting_skips_idle_histories_and_retries_incomplete_migration() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&dir).unwrap();
        let file = dir.join("desktop.json");
        let id = r#"["other","a/b"]"#;
        let original =
            json!({"side_history":{(id):[["question","answer"]],"other":[["old","answer"]]}});
        fs::write(&file, original.to_string()).unwrap();
        let mut prefs = Preferences::load(&dir).unwrap();
        fs::write(dir.join("desktop-side"), "unavailable").unwrap();
        assert!(prefs.save_to(&dir).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), original.to_string());
        fs::remove_file(dir.join("desktop-side")).unwrap();
        prefs.save_to(&dir).unwrap();
        assert!(prefs.side_history.is_empty());
        let path = history_path(&dir, id);
        let turns: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(turns[0]["answer"], "answer");
        // After import, no preference write should recreate the old file.
        fs::remove_file(&path).unwrap();
        let other = history_path(&dir, "other");
        fs::remove_file(&other).unwrap();
        fs::create_dir(other).unwrap();
        prefs.side_tabs.insert(id.into());
        prefs.set_draft(id.into(), "edited".into());
        prefs.save_to(&dir).unwrap();
        assert!(!fs::read_to_string(file).unwrap().contains("side_history"));
        let reopened = Preferences::load(&dir).unwrap();
        assert!(!path.exists());
        assert!(reopened.side_tabs.contains(id));
        assert_eq!(reopened.drafts[id], "edited");
        fs::remove_dir_all(dir).unwrap();
    }
}
