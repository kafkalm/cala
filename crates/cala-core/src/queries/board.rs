use super::cards::CardCache;
use crate::sqlite::Db;
use crate::task::repository::Repository;
use anyhow::Result;
use rusqlite::Connection;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum BoardView {
    All,
    Active,
    Cards,
    Initial,
}

impl BoardView {
    // A new race needs the complete topic prompt. Only replace it with a
    // reference if the entry task can provide the exact same bytes. Keep
    // queued drafts intact. Project as each task arrives, not after collecting
    // two full copies of every prompt on a large board.
    pub(crate) fn project_prompts(self, topics: &mut [Value]) -> impl FnMut(&mut Value) + '_ {
        const INLINE: usize = 512;
        let mut entries = HashMap::new();
        if self == Self::Cards {
            for topic in topics {
                if topic["prompt"].as_str().is_some_and(|s| s.len() > INLINE) {
                    if let Some(entry) = topic["entry_task_id"].as_str() {
                        entries.insert(entry.to_owned(), topic);
                    }
                }
            }
        }
        move |task| {
            if self != Self::Cards || task["status"] == "queued" {
                return;
            }
            let (Some(id), Some(prompt)) = (task["id"].as_str(), task["prompt"].as_str()) else {
                return;
            };
            if prompt.len() <= INLINE {
                return;
            }
            if let Some(topic) = entries.remove(id) {
                if topic["prompt"] == prompt {
                    topic["prompt_from_entry"] = Value::Bool(true);
                    topic.as_object_mut().unwrap().remove("prompt");
                }
            }
            let first = prompt.trim().split('\n').next().unwrap_or_default().trim();
            let heading = first.chars().take(64).collect();
            task.as_object_mut().unwrap().remove("prompt");
            task["prompt_heading"] = Value::String(heading);
        }
    }
}

pub(crate) struct Board {
    reader: Mutex<Reader>,
    frames: AtomicU64,
    // The workspace only needs the latest live request, never historical file cards.
    file_requests: Mutex<HashMap<String, Value>>,
}
impl Board {
    pub(crate) fn open(path: &Path) -> Result<Self> {
        Ok(Self {
            reader: Mutex::new(Reader::open(path)?),
            frames: AtomicU64::new(0),
            file_requests: Mutex::default(),
        })
    }

    // Updated under the writer mutex, after a successful standalone INSERT.
    // A frame can change live metrics. Every other change requires a full read.
    pub(crate) fn frame_written(&self) {
        self.frames.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn file_requested(&self, task: &str, id: i64, payload: &str) -> Result<()> {
        let file: Value = serde_json::from_str(payload)?;
        self.file_requests
            .lock()
            .unwrap()
            .insert(task.to_owned(), json!({"id": id, "path": file["path"]}));
        Ok(())
    }

    fn progress_key(&self, writer: &Connection, epoch: uuid::Uuid, space: &str) -> Result<String> {
        // total_changes covers this writer (including trigger side effects).
        // data_version catches commits made through any other connection.
        let external: i64 = writer.pragma_query_value(None, "data_version", |r| r.get(0))?;
        let changes = writer.total_changes() - self.frames.load(Ordering::Relaxed);
        Ok(format!("{epoch}-{external}-{changes}-{space}"))
    }
}

const MAX_LIVE_TOPICS: usize = 128;

struct Progress {
    key: String,
    topics: Vec<String>,
}

// Keep a single WAL reader for multi-query projections. A board read gets one
// consistent transaction and never monopolizes the session writer.
struct Reader {
    progress: Option<Progress>,
    connection: Option<Connection>,
    epoch: uuid::Uuid,
    cache: CardCache,
}
impl Reader {
    pub(crate) fn open(path: &Path) -> Result<Self> {
        let connection = crate::sqlite::read_connection(path)?;
        Ok(Self {
            connection,
            progress: None,
            epoch: uuid::Uuid::new_v4(),
            cache: CardCache::new(path),
        })
    }

    fn revision(&self, space: &str) -> Result<Option<String>> {
        // data_version is comparable only on the same connection. The epoch
        // invalidates tokens across process restarts, even with an identical DB.
        let Some(c) = &self.connection else {
            return Ok(None);
        };
        let version: i64 = c.pragma_query_value(None, "data_version", |row| row.get(0))?;
        Ok(Some(format!("{}-{version}-{space}", self.epoch)))
    }
}

impl Db {
    // Reports and archive search share the board's read-only WAL connection.
    // In-memory tests have no separate file to read.
    pub(crate) fn read_report<T>(&self, query: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let reader = self.2.reader.lock().unwrap();
        match &reader.connection {
            Some(c) => query(c),
            None => query(&self.0.lock().unwrap()),
        }
    }

    pub(crate) fn board_unchanged(&self, space: &str, revision: &str) -> Result<bool> {
        Ok(self.2.reader.lock().unwrap().revision(space)?.as_deref() == Some(revision))
    }

    // Retain a bounded list of live IDs for one board, never a second
    // snapshot. Reuse the same reducer as a full read (including overlap).
    pub(crate) fn board_progress(&self, space: &str, key: &str) -> Result<Option<Value>> {
        let mut reader = self.2.reader.lock().unwrap();
        let Reader {
            connection,
            epoch,
            progress,
            cache,
        } = &mut *reader;
        let Some(live) = progress.as_ref().filter(|live| live.key == key) else {
            return Ok(None);
        };
        let tx = connection.as_mut().unwrap().transaction()?;
        let ids = serde_json::to_string(&live.topics)?;
        // Progress needs no prompts, model configuration or
        // collaboration metadata. Avoid building the full task projection.
        let mut stmt = tx.prepare_cached(
            "SELECT t.id,t.topic_id,t.status,s.usage_state
             FROM visible_tasks t JOIN sessions s ON s.task_id=t.id
             WHERE t.topic_id IN (SELECT value FROM json_each(?)) ORDER BY t.rowid",
        )?;
        let mut rows = stmt.query([ids])?;
        let mut tasks = Vec::new();
        let mut checkpoints = Vec::new();
        while let Some(row) = rows.next()? {
            tasks.push(json!({
                "id": row.get_ref(0)?.as_str()?,
                "topic_id": row.get_ref(1)?.as_str()?,
                "status": row.get_ref(2)?.as_str()?,
            }));
            checkpoints.push(row.get(3)?);
        }
        let mut board = json!({
            "topics": live.topics.iter().map(|id| json!({"id":id})).collect::<Vec<_>>(),
            "requests": []
        });
        board["tasks"] = Value::Array(tasks);
        super::cards::project(&tx, Some(cache), &mut board, checkpoints)?;
        // Validate after the read. A write that changes any other field, even
        // during projection, falls back to a new consistent full snapshot.
        if self
            .2
            .progress_key(&self.0.lock().unwrap(), *epoch, space)?
            != key
        {
            return Ok(None);
        }
        let mut patch = json!({"snapshot_at":board["snapshot_at"]});
        for field in ["tasks", "topics"] {
            let mut metrics = serde_json::Map::new();
            for row in board[field].as_array_mut().unwrap() {
                let mut value = json!({});
                value["timing"] = row["timing"].take();
                value["usage"] = row["usage"].take();
                if field == "tasks" && !row["preview"].is_null() {
                    value["preview"] = row["preview"].take();
                }
                metrics.insert(row["id"].as_str().unwrap().to_owned(), value);
            }
            patch[field] = Value::Object(metrics);
        }
        let mut response = json!({});
        response["progress"] = patch;
        Ok(Some(response))
    }

    #[cfg(test)]
    pub fn snapshot(&self) -> Result<Value> {
        self.space_snapshot(None)
    }
    #[cfg(test)]
    pub fn space_snapshot(&self, space: Option<&str>) -> Result<Value> {
        self.board(space, BoardView::All)
    }

    pub(crate) fn board(&self, space: Option<&str>, view: BoardView) -> Result<Value> {
        if view == BoardView::Initial {
            // Don't queue behind a full board report. Use the interactive
            // reader for the short read and leave the metrics cache intact.
            return self.read_session(|c, _| {
                let (mut board, checkpoints) =
                    self.board_rows(c, space, BoardView::Cards, None, None)?;
                super::cards::project(c, None, &mut board, checkpoints)?;
                Ok(board)
            });
        }
        self.filtered_board(space, view, None, None)
    }

    fn board_rows(
        &self,
        c: &Connection,
        space: Option<&str>,
        view: BoardView,
        project: Option<&str>,
        topic: Option<&str>,
    ) -> Result<(Value, Vec<Option<String>>)> {
        let active = view != BoardView::All;
        let filtered = project.is_some() || topic.is_some();
        if let Some(id) = project {
            c.query_row("SELECT 1 FROM projects WHERE id=?", [id], |_| Ok(()))?;
        }
        let projects = if filtered {
            Vec::new()
        } else {
            projects(c, space)?
        };
        let mut topics = topics(c, space, active, project, topic)?;
        if topic.is_some() && topics.is_empty() {
            return Err(rusqlite::Error::QueryReturnedNoRows.into());
        }
        // Reuse the same set of visible IDs throughout the projection. In particular
        // archived sessions, candidates and sources never enter a workspace read.
        let ids = serde_json::to_string(&topics.iter().map(|t| &t["id"]).collect::<Vec<_>>())?;
        let (mut tasks, checkpoints) =
            Repository::for_topics(c, &ids, view.project_prompts(&mut topics))?;
        if active && !filtered {
            let files = self.2.file_requests.lock().unwrap();
            if !files.is_empty() {
                for task in &mut tasks {
                    if let Some(request) = files.get(task["id"].as_str().unwrap()) {
                        task["file_request"] = request.clone();
                    }
                }
            }
        }
        let requests = Repository::board_requests(c, space, active, filtered.then_some(&ids))?;
        let mut board = json!({});
        board["projects"] = Value::Array(projects);
        board["topics"] = Value::Array(topics);
        board["tasks"] = Value::Array(tasks);
        board["requests"] = Value::Array(requests);
        crate::api::races::summaries(c, &ids, &mut board)?;
        crate::topic::sources::summaries(c, &ids, &mut board)?;
        Ok((board, checkpoints))
    }

    // Keep the same metrics, race entries and pending requests as the board,
    // without loading prompts or histories from unrelated Topics.
    pub(crate) fn filtered_board(
        &self,
        space: Option<&str>,
        view: BoardView,
        project: Option<&str>,
        topic: Option<&str>,
    ) -> Result<Value> {
        let active = view != BoardView::All;
        let mut reader = self.2.reader.lock().unwrap();
        let revision = if active {
            reader.revision(space.unwrap_or_default())?
        } else {
            None
        };
        let Reader {
            connection,
            cache,
            epoch,
            progress,
        } = &mut *reader;
        let progress_key = match (space, &revision) {
            (Some(space), Some(_)) => Some(self.2.progress_key(
                &self.0.lock().unwrap(),
                *epoch,
                space,
            )?),
            _ => None,
        };
        let local;
        let c = if let Some(conn) = connection {
            &*conn
        } else {
            local = self.0.lock().unwrap();
            &*local
        };
        let tx = c.unchecked_transaction()?;
        let c = &*tx;
        let (mut board, checkpoints) = self.board_rows(c, space, view, project, topic)?;
        super::cards::project(c, Some(cache), &mut board, checkpoints)?;
        if let Some(revision) = revision {
            let ticking: Vec<_> = board["topics"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|t| {
                    let timing = &t["timing"];
                    !timing["started_at"].is_null() && timing["finished_at"].is_null()
                })
                .take(MAX_LIVE_TOPICS + 1)
                .map(|t| t["id"].as_str().unwrap().to_owned())
                .collect();
            if ticking.is_empty() {
                board["revision"] = Value::String(revision);
            } else if let Some(key) = progress_key.filter(|_| ticking.len() <= MAX_LIVE_TOPICS) {
                board["progress_key"] = json!(key);
                *progress = Some(Progress {
                    key,
                    topics: ticking,
                });
            }
        }
        Ok(board)
    }
}

pub(crate) fn projects(c: &Connection, space: Option<&str>) -> Result<Vec<Value>> {
    let mut stmt = c.prepare_cached(
        "SELECT p.id,p.name,p.workdir,sp.space_id,s.feishu_account,s.name,
                p.default_provider,p.default_worktree,p.default_model,
                s.feishu_connections,s.slack_connections,v.provider_id,p.icon,
                (SELECT count(*) FROM radar_findings f
                 WHERE f.project=p.id AND f.topic_id IS NULL AND NOT f.archived),p.default_reasoning_effort,p.default_service_tier,
                d.provider_id,d.model,d.reasoning_effort,d.service_tier
         FROM projects p JOIN project_provider v ON v.id=p.id
         LEFT JOIN agent_defaults d ON d.agent=p.default_provider
           AND p.default_connection_id IS NULL AND p.default_model IS NULL
           AND NOT EXISTS(SELECT 1 FROM project_accounts a WHERE a.project_id=p.id AND a.account IS NOT NULL)
         JOIN space_projects sp ON sp.project_id=p.id JOIN spaces s ON s.id=sp.space_id
         WHERE (?1 IS NULL OR sp.space_id=?1) ORDER BY p.rowid",
    )?;
    let rows = stmt.query_map([space], |r| {
        // Keep inherited settings separate so editing a project doesn't pin the Agent's defaults.
        let mut project = json!({
            "id": r.get_ref(0)?.as_str()?,
            "name": r.get_ref(1)?.as_str()?,
            "workdir": r.get_ref(2)?.as_str()?,
            "space_id": r.get_ref(3)?.as_str()?,
            "feishu_account": r.get_ref(4)?.as_str()?,
            "space_name": r.get_ref(5)?.as_str()?,
            "default_agent": r.get_ref(6)?.as_str()?,
            "default_worktree": r.get::<_,bool>(7)?,
            "default_model": r.get_ref(8)?.as_str_or_null()?,
            "feishu_connections": crate::space::read_selection(r, 9)?,
            "slack_connections": crate::space::read_selection(r, 10)?,
            "default_provider_id": r.get_ref(11)?.as_str_or_null()?,
            "icon": r.get_ref(12)?.as_str_or_null()?,
            "radar_pending": r.get::<_,i64>(13)?,
            "default_reasoning_effort": r.get_ref(14)?.as_str_or_null()?,
            "default_service_tier": r.get_ref(15)?.as_str_or_null()?,
        });
        if let Some(provider) = r.get_ref(16)?.as_str_or_null()? {
            project["agent_default"] = json!({
                "provider_id":provider,
                "model":r.get_ref(17)?.as_str_or_null()?,
                "reasoning_effort":r.get_ref(18)?.as_str_or_null()?,
                "service_tier":r.get_ref(19)?.as_str_or_null()?,
            });
        }
        Ok(project)
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn topics(
    c: &Connection,
    space: Option<&str>,
    active: bool,
    project: Option<&str>,
    topic: Option<&str>,
) -> Result<Vec<Value>> {
    let scope = if active {
        "AND t.archived_at IS NULL"
    } else {
        ""
    };
    let mut stmt = c.prepare_cached(&format!(
        "SELECT t.id,t.project_id,t.title,t.prompt,t.worktree,t.orchestrate,
                t.entry_task_id,st.status,t.archived_at,
                (SELECT count(*) FROM schedules WHERE owner_topic=t.id)
         FROM topics t JOIN topic_states st ON st.id=t.id
         JOIN space_projects sp ON sp.project_id=t.project_id
         WHERE (?1 IS NULL OR sp.space_id=?1) AND (?2 IS NULL OR t.project_id=?2) AND (?3 IS NULL OR t.id=?3) {scope} ORDER BY t.rowid"
    ))?;
    let rows = stmt.query_map([space, project, topic], |r| {
        Ok(json!({
            "id": r.get_ref(0)?.as_str()?,
            "project_id": r.get_ref(1)?.as_str()?,
            "title": r.get_ref(2)?.as_str()?,
            "prompt": r.get_ref(3)?.as_str_or_null()?,
            "worktree": r.get::<_,bool>(4)?,
            "orchestrate": r.get::<_,bool>(5)?,
            "entry_task_id": r.get_ref(6)?.as_str_or_null()?,
            "status": r.get_ref(7)?.as_str()?,
            "archived_at": r.get::<_,Option<i64>>(8)?,
            "schedule_count": r.get::<_,i64>(9)?,
        }))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[test]
fn radar_pending_matches_review_per_project() -> Result<()> {
    use crate::radar::browse::{findings, PageQuery};

    let dir = tempfile::tempdir()?;
    let db = Db::open(&dir.path().join("db"), dir.path())?;
    db.projects().project("Other", dir.path())?;
    let topic = db.topics().topic("inspiration", "Started")?;
    {
        let c = db.0.lock().unwrap();
        c.execute(
            "INSERT INTO radar_findings(id,project,title,kind,auto_start,archived,topic_id) VALUES
             ('a','inspiration','New','issue',0,0,NULL),
             ('b','inspiration','Archived','issue',0,1,NULL),
             ('c','inspiration','Started','issue',0,0,?1)",
            [&topic.id],
        )?;
        c.execute_batch(
            "INSERT INTO radar_sources(id,project,kind,target) VALUES('s','inspiration','push','Feedback');
             INSERT INTO radar_evidence(source,external_id,body,finding) VALUES
             ('s','1','First report','a'),('s','2','Second report','a');",
        )?;
    }
    let board = db.space_snapshot(Some("personal"))?;
    let projects = board["projects"].as_array().unwrap();
    assert_eq!(projects.len(), 2);
    for project in projects {
        let id = project["id"].as_str().unwrap();
        let page = findings(&db.0.lock().unwrap(), id, &PageQuery::default())?;
        let count = page["counts"]["pending"].as_i64().unwrap_or(0);
        assert_eq!(project["radar_pending"], count);
        assert_eq!(count, i64::from(id == "inspiration"));
    }
    Ok(())
}

#[test]
fn idle_revision_tracks_writes_restarts_and_running_clocks() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = Db::open(&path, dir.path())?;
    let board = || db.board(Some("personal"), BoardView::Active);
    let a = board()?;
    let rev = a["revision"].as_str().unwrap();
    assert!(db.board_unchanged("personal", rev)?);
    assert!(!db.board_unchanged("other", rev)?);
    let topic = db.topics().topic("inspiration", "new")?;
    assert!(!db.board_unchanged("personal", rev)?);
    let id = db
        .tasks()
        .task(&topic.id, "T", "prompt", "ask_for_approval")?
        .id;
    db.tasks().claim(&id, None, false)?;
    assert!(board()?["revision"].is_null());
    db.tasks().finish(&id, "completed", json!({}))?;
    let completed = board()?;
    let rev = completed["revision"].as_str().unwrap();
    assert!(db.board_unchanged("personal", rev)?);
    drop(db);
    let db = Db::open(&path, dir.path())?;
    assert!(!db.board_unchanged("personal", rev)?);
    Ok(())
}

#[test]
fn live_progress_filters_unchanged_topics_and_rejects_any_structural_change() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = Db::open(&path, dir.path())?;
    let running = db.topics().topic("inspiration", "Active")?;
    let idle = db.topics().topic("inspiration", "Idle")?;
    let tasks = db.tasks();
    let task = tasks.task(&running.id, "Now", "p", "ask_for_approval")?.id;
    tasks.task(&idle.id, "Queued", "q", "ask_for_approval")?;
    tasks.claim(&task, None, false)?;
    tasks.start_turn(
        &task,
        "thread",
        &json!({"id":"1"}),
        &json!({"agent":"codex","model":"sample","provider_id":"native-codex"}),
    )?;
    let full = || db.board(Some("personal"), BoardView::Active);
    let first = full()?;
    let key = first["progress_key"].as_str().unwrap();
    let progress = |key| db.board_progress("personal", key);
    assert!(db.board_progress("other", key)?.is_none());
    for count in [1000, 2000] {
        tasks.event(
            &task,
            "agent.frame",
            json!({"method":"item/agentMessage/delta","params":{"delta":"sample"}}),
        )?;
        tasks.event(
            &task,
            "agent.frame",
            json!({"method":"thread/tokenUsage/updated","params":{
                "threadId":"thread","turnId":"1","tokenUsage":{"total":{"totalTokens":count}}
            }}),
        )?;
        let update = progress(key)?.unwrap();
        let patch = &update["progress"];
        assert_eq!(patch["topics"].as_object().unwrap().len(), 1);
        assert_eq!(patch["tasks"].as_object().unwrap().len(), 1);
        assert_eq!(patch["topics"][&running.id]["usage"]["total_tokens"], count);
        assert_eq!(patch["tasks"][&task]["usage"], full()?["tasks"][0]["usage"]);
        assert!(patch["tasks"][&task].get("prompt").is_none());
    }
    let id = tasks.add_request(
        &task,
        &json!(1),
        "item/tool/requestUserInput",
        &json!({"questions":[{"id":"q","question":"Allow?"}]}),
    )?;
    assert!(progress(key)?.is_none());
    let pending = full()?;
    let waiting = pending["progress_key"].as_str().unwrap();
    assert!(
        progress(waiting)?.unwrap()["progress"]["tasks"][&task]["timing"]["waiting_since"]
            .is_number()
    );
    tasks.expire_request(&task, &id)?;
    assert!(progress(waiting)?.is_none());
    let before = full()?;
    let key = before["progress_key"].as_str().unwrap();
    Connection::open(&path)?.execute("UPDATE topics SET archived_at=1 WHERE id=?", [&idle.id])?;
    assert!(progress(key)?.is_none());
    let last = full()?;
    tasks.finish(&task, "completed", json!({}))?;
    assert!(progress(last["progress_key"].as_str().unwrap())?.is_none());
    let settled = full()?;
    assert!(settled["revision"].is_string());
    assert_eq!(settled["topics"].as_array().unwrap().len(), 1);
    Ok(())
}

#[test]
fn initial_board_is_actionable_before_metrics_and_does_not_advance_the_cursor() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Db::open(&dir.path().join("db"), dir.path())?;
    let topic = db.topics().topic("inspiration", "Real topic")?;
    let task = db
        .tasks()
        .task(&topic.id, "Real task", "question", "ask_for_approval")?;
    db.tasks().claim(&task.id, None, false)?;
    let initial = db.board(Some("personal"), BoardView::Initial)?;
    assert!(!dir.path().join("db.cards-v1").exists());
    let full = db.board(Some("personal"), BoardView::Cards)?;
    assert_eq!(initial["projects"], full["projects"]);
    assert_eq!(initial["requests"], full["requests"]);
    assert_eq!(initial["topics"][0]["id"], topic.id);
    assert_eq!(initial["tasks"][0]["id"], task.id);
    for key in ["session", "status", "topic_id", "title", "preview"] {
        assert_eq!(initial["tasks"][0][key], full["tasks"][0][key]);
    }
    for key in ["revision", "progress_key"] {
        assert!(initial.get(key).is_none());
    }
    assert!(initial["tasks"][0].get("usage").is_none());
    assert!(full["tasks"][0].get("usage").is_some());
    Ok(())
}
