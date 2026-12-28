//! Read only visible, top-level conversations. Query message bodies on demand.
use super::*;
use crate::agents::stdio::Rpc;

pub(super) fn opencode(db: &Dir, dirs: &[PathBuf], wanted: Option<&str>) -> Result<Vec<Entry>> {
    let c = database(db)?;
    let mut q = c.prepare("SELECT id,title,time_updated,directory FROM session
        WHERE parent_id IS NULL AND time_archived IS NULL AND directory IN (SELECT value FROM json_each(?))
        AND (?2 IS NULL OR id=?2)")?;
    let rows = q
        .query_map(params![json!(dirs).to_string(), wanted], |r| {
            Ok(Entry {
                id: r.get(0)?,
                title: r.get(1)?,
                at: r.get(2)?,
                path: r.get::<_, String>(3)?.into(),
                store: db.to_owned(),
                active: false,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub(super) fn open_messages(row: &Entry, chat: &mut Chat) -> Result<()> {
    let db = database(&row.store)?;
    let mut q = db.prepare(
        "SELECT m.id,m.data->>'$.role',p.data->>'$.text',
        (m.data->>'$.time.completed' IS NOT NULL AND m.data->>'$.error' IS NULL
            AND coalesce(m.data->>'$.finish','stop') NOT IN ('tool-calls','error','length'))
        FROM message m JOIN part p ON p.message_id=m.id JOIN session s ON m.session_id=s.id
        WHERE s.id=? AND s.directory=? AND p.data->>'$.type'='text'
        AND coalesce(p.data->>'$.synthetic',0)=0 AND coalesce(p.data->>'$.ignored',0)=0
        AND (s.revert->>'$.messageID' IS NULL OR m.id<s.revert->>'$.messageID')
        ORDER BY m.time_created,m.id,p.id",
    )?;
    let mut rows = q.query(params![row.id, row.path.to_str()])?;
    let mut last = String::new();
    let mut role = String::new();
    let mut complete = false;
    let mut text = String::new();
    while let Some(r) = rows.next()? {
        let id = r.get::<_, String>(0)?;
        if last != id {
            chat.push(&role, &text, complete);
            last = id;
            role = r.get(1)?;
            complete = r.get(3)?;
            text.clear();
        }
        text.push_str(r.get_ref(2)?.as_str()?);
    }
    chat.push(&role, &text, complete);
    Ok(())
}

pub(super) fn antigravity(
    root: &Dir,
    dirs: &[PathBuf],
    wanted: Option<&str>,
) -> Result<Vec<Entry>> {
    let index = root.join("conversation_summaries.db");
    if !index.is_file() {
        return Ok(vec![]);
    }
    let c = database(&index)?;
    let mut q = c.prepare("SELECT conversation_id,coalesce(nullif(title,''),preview),
        cast(unixepoch(last_modified_time,'subsec')*1000 AS INTEGER),workspace_uris,
        (not_fully_idle OR has_waiting_steps OR status<>'CASCADE_RUN_STATUS_IDLE')
        FROM conversation_summaries WHERE NOT non_top_level AND parent_conversation_id='' AND step_count>0
        AND (?1 IS NULL OR conversation_id=?1)")?;
    let mut rows = q.query([wanted])?;
    let mut out = vec![];
    while let Some(r) = rows.next()? {
        let id: String = r.get(0)?;
        if uuid::Uuid::parse_str(&id).is_err() {
            continue;
        }
        let locations: Vec<String> = serde_json::from_str(r.get_ref(3)?.as_str()?)?;
        let Some(path) = locations
            .first()
            .and_then(|s| url::Url::parse(s).ok())
            .and_then(|uri| uri.to_file_path().ok())
            .filter(|p| dirs.contains(p))
        else {
            continue;
        };
        let store = root.join("conversations").join(format!("{id}.db"));
        if store.is_file() {
            out.push(Entry {
                id,
                title: r.get(1)?,
                at: r.get(2)?,
                path,
                store,
                active: r.get(4)?,
            });
        }
    }
    Ok(out)
}

// The client can take a write lease when loading. Replay a consistent SQLite
// snapshot in a short-lived data directory, never the original conversation.
pub(super) struct Replay {
    copy: tempfile::TempDir,
    env: Vec<(String, String)>,
    id: String,
    active: bool,
}
pub(super) fn snapshot(profile: Profile, row: &Entry) -> Result<Replay> {
    let root = profile.root()?;
    let copy = tempfile::Builder::new()
        .prefix("cala-preview-")
        .tempdir_in(root.parent().unwrap())?;
    let folder = copy.path().join("conversations");
    fs::create_dir(&folder)?;
    let dest = folder.join(row.store.file_name().unwrap());
    database(&row.store)?.execute("VACUUM INTO ?", [dest.to_str().context("Invalid path")?])?;
    if let Some(settings) = fs::read(root.join("settings.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
    {
        if let Some(provider) = settings["modelProvider"].as_str() {
            fs::write(
                copy.path().join("settings.json"),
                json!({"modelProvider":provider}).to_string(),
            )?;
        }
    }
    Ok(Replay {
        copy,
        env: profile.env,
        id: row.id.clone(),
        active: row.active,
    })
}
impl Replay {
    pub(super) async fn load(self, chat: &mut Chat) -> Result<()> {
        let kind = AgentKind::Agy;
        let name = self.copy.path().file_name().unwrap().to_string_lossy();
        let cwd = chat.path.to_str().context("Invalid directory")?.to_owned();
        let args = [
            "acp".to_string(),
            "--app-data-dir".into(),
            name.to_string(),
            "--disable-telemetry".into(),
        ];
        let mut rpc = Rpc::spawn(
            &kind.binary(),
            self.copy.path().to_str().unwrap(),
            &args,
            &self.env,
            kind,
        )?;
        let info = rpc
            .request(
                "initialize",
                json!({
                    "protocolVersion":1,
                    "clientInfo":{"name":"cala","version":env!("CARGO_PKG_VERSION")},
                    "clientCapabilities":{}
                }),
            )
            .await?;
        ensure!(
            info["agentCapabilities"]["loadSession"] == true,
            "History unavailable"
        );
        let mut role = "";
        let mut text = String::new();
        rpc.replay(&self.id, &cwd, |u| {
            let next = match u["sessionUpdate"].as_str() {
                Some("user_message_chunk") => "user",
                Some("agent_message_chunk") => "assistant",
                _ => return,
            };
            if role != next {
                chat.push(role, &text, true);
                role = next;
                text.clear();
            }
            if u["content"]["type"] == "text" {
                if let Some(s) = u["content"]["text"].as_str() {
                    text.push_str(s)
                }
            }
        })
        .await?;
        chat.push(role, &text, !self.active);
        Ok(())
    }
}
