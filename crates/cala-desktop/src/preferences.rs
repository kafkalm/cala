//! One process owns a data directory. Save small, frequently edited state together.
use super::*;
use sha2::{Digest, Sha256};
use std::{io, path::Path};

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

fn write_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let tmp = path.with_file_name(format!("desktop-{}.tmp", std::process::id()));
    fs::write(&tmp, serde_json::to_vec(value)?)?;
    fs::rename(tmp, path)
}

fn history_path(dir: &Path, id: &str) -> std::path::PathBuf {
    // A remote task id can contain JSON and path components.
    dir.join("desktop-side")
        .join(format!("{:x}.json", Sha256::digest(id)))
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub(crate) struct Preferences {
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
    // Read embedded histories once. Only the affected task is written after that.
    #[serde(skip_serializing)]
    side_history: HashMap<String, Vec<side::Turn>>,
    #[serde(skip)]
    dirty_history: HashSet<String>,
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
        p.dirty_history.extend(p.side_history.keys().cloned());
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

    pub(crate) fn load_history(&mut self, id: &str) -> io::Result<()> {
        self.load_history_from(&data_dir(), id)
    }

    fn load_history_from(&mut self, dir: &Path, id: &str) -> io::Result<()> {
        if !self.side_history.contains_key(id) {
            let turns = match fs::read(history_path(dir, id)) {
                Ok(data) => serde_json::from_slice(&data)?,
                Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
                Err(e) => return Err(e),
            };
            self.side_history.insert(id.to_owned(), turns);
        }
        Ok(())
    }

    pub(crate) fn history(&self, id: &str) -> &[side::Turn] {
        self.side_history.get(id).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn append_turn(&mut self, id: &str, turn: side::Turn) -> usize {
        let history = self.side_history.get_mut(id).expect("loaded before asking");
        let index = history.len();
        history.push(turn);
        self.dirty_history.insert(id.to_owned());
        index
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

    fn save_to(&mut self, dir: &Path) -> io::Result<()> {
        let dirty = &mut self.dirty_history;
        if !dirty.is_empty() {
            fs::create_dir_all(dir.join("desktop-side"))?;
            for id in dirty.iter() {
                write_json(&history_path(dir, id), &self.side_history[id])?;
            }
            dirty.clear();
        }
        write_json(&dir.join("desktop.json"), self)
    }
}

#[cfg(test)]
mod tests {
    use super::{Preferences, fs, history_path, io, lock};
    use serde_json::{Value, json};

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
        let mut prefs = Preferences::load(&dir).unwrap();
        assert!(prefs.history(id).is_empty());
        prefs.load_history_from(&dir, id).unwrap();
        let first = prefs.history(id)[0].clone();
        assert_eq!(serde_json::to_value(&first).unwrap()["answer"], "answer");
        // An unrelated history cannot be rewritten, even if it is already loaded.
        prefs.load_history_from(&dir, "other").unwrap();
        let other = history_path(&dir, "other");
        fs::remove_file(&other).unwrap();
        fs::create_dir(other).unwrap();
        prefs.append_turn(id, first);
        prefs.save_to(&dir).unwrap();
        prefs.set_draft(id.into(), "edited".into());
        prefs.save_to(&dir).unwrap();
        assert!(!fs::read_to_string(file).unwrap().contains("side_history"));
        let mut reopened = Preferences::load(&dir).unwrap();
        reopened.load_history_from(&dir, id).unwrap();
        assert_eq!(reopened.history(id).len(), 2);
        assert_eq!(reopened.drafts[id], "edited");
        fs::remove_dir_all(dir).unwrap();
    }
}
