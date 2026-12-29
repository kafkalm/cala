//! Read local histories in the execution host's selected profile. Paths never
//! come from the client. Re-resolve the project and profile on every read.
use super::*;
use crate::{agents::launch, task::handoff};
use rusqlite::{Connection, OpenFlags};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, fs, time::Duration};

mod stores;
#[cfg(test)]
mod tests;
mod transcripts;

const LOCAL_SOURCES: [AgentKind; 5] = [
    AgentKind::Claude,
    AgentKind::Pi,
    AgentKind::Dsh,
    AgentKind::OpenCode,
    AgentKind::Agy,
];

struct Profile {
    kind: AgentKind,
    account: String,
    env: Vec<(String, String)>,
}
impl Profile {
    fn new(app: &App, project: &str, kind: AgentKind) -> Result<Self> {
        ensure!(
            LOCAL_SOURCES.contains(&kind),
            "Unsupported local history source"
        );
        let account = account(app, project, kind)?;
        let mut env: Vec<_> = launch::Settings::read(kind)?
            .environment
            .into_iter()
            .collect();
        env.extend((source(kind).env)(app, &account));
        Ok(Self { kind, account, env })
    }
    fn setting(&self, key: &str) -> Option<PathBuf> {
        self.env
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| PathBuf::from(v))
            .or_else(|| std::env::var_os(key).map(PathBuf::from))
            .filter(|p| p.is_absolute())
    }
    fn home(&self) -> Result<PathBuf> {
        self.setting("HOME")
            .or_else(std::env::home_dir)
            .context("Missing profile directory")
    }
    fn root(&self) -> Result<PathBuf> {
        let home = self.home()?;
        Ok(match self.kind {
            AgentKind::Claude => self
                .setting("CLAUDE_CONFIG_DIR")
                .unwrap_or(home.join(".claude")),
            AgentKind::Pi => self
                .setting("PI_CODING_AGENT_DIR")
                .unwrap_or(home.join(".pi/agent")),
            AgentKind::Dsh => self.setting("DSH_HOME").unwrap_or(home.join(".dsh")),
            AgentKind::OpenCode => self.setting("OPENCODE_DB").unwrap_or_else(|| {
                self.setting("XDG_DATA_HOME")
                    .unwrap_or(home.join(".local/share"))
                    .join("opencode/opencode.db")
            }),
            AgentKind::Agy => home.join(".gemini/antigravity-cli"),
            _ => unreachable!(),
        })
    }
}

struct Entry {
    id: String,
    title: String,
    at: i64,
    path: PathBuf,
    store: PathBuf,
    active: bool,
}
impl Entry {
    fn item(&self, profile: &Profile) -> Value {
        json!({"thread":self.id,"account":profile.account,"agent":profile.kind.name(),
            "title":self.title.trim().chars().take(160).collect::<String>(),"at":self.at,"active":self.active})
    }
}

fn entries(profile: &Profile, dirs: &[PathBuf], wanted: Option<&str>) -> Result<Vec<Entry>> {
    let root = profile.root()?;
    if !root.exists() {
        return Ok(vec![]);
    }
    match profile.kind {
        AgentKind::Agy => stores::antigravity(&root, dirs, wanted),
        AgentKind::OpenCode => stores::opencode(&root, dirs, wanted),
        AgentKind::Claude | AgentKind::Pi | AgentKind::Dsh => {
            transcripts::list(profile.kind, &root, dirs, wanted)
        }
        _ => unreachable!(),
    }
}

pub(super) async fn list(app: &Arc<App>, project: &str, page: Page) -> Result<Value> {
    let root = app.project_directory(project).await?;
    let project = project.to_string();
    let app = app.clone();
    tokio::task::spawn_blocking(move || directory(&app, &project, &root, page)).await?
}

fn directory(app: &App, project: &str, root: &Dir, page: Page) -> Result<Value> {
    let dirs = directories(root);
    let search = page.search.unwrap_or_default().to_lowercase();
    let before = page
        .cursor
        .as_deref()
        .map(serde_json::from_str::<(i64, String, String)>)
        .transpose()?;
    let mut seen = app.db.read_report(|db| {
        let mut q = db.prepare_cached(
            "SELECT e.payload->>'$.agent',coalesce(e.payload->>'$.account',a.account),e.payload->>'$.thread_id'
             FROM events e JOIN task_accounts a ON a.task_id=e.task_id
             WHERE e.kind='session.ready' AND e.payload->>'$.thread_id' IS NOT NULL
             AND e.payload->>'$.agent' <> 'codex'",
        )?;
        let rows = q.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<HashSet<_>>>()?)
    })?;
    let mut all = Vec::new();
    let mut unavailable = Vec::new();
    for kind in LOCAL_SOURCES {
        if !kind.executables_installed() {
            continue;
        }
        let result = Profile::new(app, project, kind).and_then(|profile| {
            let items = entries(&profile, &dirs, None)?;
            Ok((profile, items))
        });
        let Ok((profile, items)) = result else {
            unavailable.push(kind.name());
            continue;
        };
        let product = match kind {
            AgentKind::Dsh => "deepseek harness",
            AgentKind::Claude => "claude code",
            _ => source(kind).name,
        };
        let matches = product.to_lowercase().contains(&search) || kind.name().contains(&search);
        for row in items {
            if row.title.trim().is_empty()
                || !(matches || row.title.to_lowercase().contains(&search))
            {
                continue;
            }
            let name = kind.name().to_owned();
            if !seen.insert((name.clone(), profile.account.clone(), row.id.clone())) {
                continue;
            }
            let sort = (row.at, name, row.id.clone());
            if before.as_ref().is_some_and(|b| sort >= *b) {
                continue;
            }
            all.push((sort, row.item(&profile)));
        }
    }
    all.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    let next = (all.len() > 20).then(|| json!(all[19].0).to_string());
    let items = all
        .into_iter()
        .take(20)
        .map(|(_, item)| item)
        .collect::<Vec<_>>();
    Ok(json!({"items":items,"next":next,"unavailable":unavailable}))
}

pub(super) async fn read(
    app: &Arc<App>,
    project: &str,
    kind: AgentKind,
    page: &Page,
) -> Result<Chat> {
    let root = app.project_directory(project).await?;
    let profile = Profile::new(app, project, kind)?;
    ensure!(
        page.account.as_ref() == Some(&profile.account),
        "Account changed"
    );
    let wanted = page.thread.clone().context("Missing session")?;
    let data = tokio::task::spawn_blocking(move || -> Result<_> {
        let dirs = directories(&root);
        let row = entries(&profile, &dirs, Some(&wanted))?
            .into_iter()
            .find(|row| row.id == wanted)
            .context("Session unavailable")?;
        let mut chat = Chat::new(&row);
        match kind {
            AgentKind::OpenCode => stores::open_messages(&row, &mut chat)?,
            AgentKind::Agy => return Ok((chat, Some(stores::snapshot(profile, &row)?))),
            _ => transcripts::messages(kind, &row, &mut chat)?,
        }
        Ok((chat, None))
    })
    .await??;
    let (mut chat, replay) = data;
    if let Some(replay) = replay {
        tokio::time::timeout(Duration::from_secs(12), replay.load(&mut chat)).await??;
    }
    Ok(chat)
}

pub(super) struct Chat {
    pub(super) path: PathBuf,
    hash: Sha256,
    rows: Vec<Value>,
}
impl Chat {
    fn new(row: &Entry) -> Self {
        let mut hash = Sha256::new();
        hash.update(row.id.as_bytes());
        Self {
            path: row.path.clone(),
            hash,
            rows: vec![],
        }
    }
    fn push(&mut self, role: &str, text: &str, done: bool) {
        if !matches!(role, "assistant" | "user") || text.trim().is_empty() {
            return;
        }
        let mut row = json!({"role":role,"text":text});
        // Prefix identity binds the selected reply to the visible question and
        // answer. A later turn can be appended without invalidating the selection.
        self.hash.update(row.to_string().as_bytes());
        if done && role == "assistant" {
            row["turn"] = format!("{:x}", self.hash.clone().finalize()).into();
        }
        self.rows.push(row)
    }
    pub(super) async fn preview(self, cursor: Option<&str>) -> Result<Value> {
        let end = cursor
            .map(str::parse::<usize>)
            .transpose()?
            .unwrap_or(self.rows.len())
            .min(self.rows.len());
        let start = end.saturating_sub(40);
        let files = files(self.path).await?;
        Ok(
            json!({"messages":&self.rows[start..end],"next":(start>0).then(||start.to_string()),"files":files}),
        )
    }
    pub(super) fn through(mut self, turn: &str) -> Result<Vec<Value>> {
        let i = self
            .rows
            .iter()
            .position(|v| v["turn"] == turn)
            .context("The selected reply changed")?;
        self.rows.truncate(i + 1);
        for message in &mut self.rows {
            message.as_object_mut().unwrap().remove("turn");
        }
        Ok(handoff::external_excerpt(self.rows))
    }
}
fn database(path: &Dir) -> Result<Connection> {
    Ok(Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?)
}
