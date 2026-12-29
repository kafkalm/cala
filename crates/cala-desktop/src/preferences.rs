//! On-disk format for desktop.json. Features collect their state before a single atomic write.
use super::*;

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
    pub(crate) side_history: HashMap<String, Vec<side::Turn>>,
    pub(crate) tabs: HashMap<String, Vec<String>>,
    pub(crate) active_file: HashMap<String, String>,
}
impl Preferences {
    pub(crate) fn load() -> Self {
        let mut p = fs::read(data_dir().join("desktop.json"))
            .ok()
            .and_then(|v| serde_json::from_slice::<Self>(&v).ok())
            .unwrap_or_default();
        if p.locale.is_empty() {
            p.locale = "zh-CN".into();
        }
        if p.chat_size == 0 {
            p.chat_size = 15
        }
        if p.space.is_empty() {
            p.space = "personal".into()
        }
        p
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

    pub(crate) fn save(&self) {
        if let Err(e) = self.try_save() {
            eprintln!("Cala desktop settings: {e}")
        }
    }
    pub(crate) fn try_save(&self) -> std::io::Result<()> {
        let dir = data_dir();
        let tmp = dir.join(format!("desktop-{}.tmp", std::process::id()));
        fs::create_dir_all(&dir)?;
        fs::write(&tmp, serde_json::to_vec(self)?)?;
        fs::rename(&tmp, dir.join("desktop.json"))
    }
}
