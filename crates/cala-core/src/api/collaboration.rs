//! Local workspace lookups for the CLI. Lists and search never fetch the whole board.
use super::*;
use crate::queries::board::BoardView;
use axum::{extract::FromRequestParts, http::request::Parts};
use rusqlite::{params, Connection, OptionalExtension};

pub(super) struct TaskPath(pub String);
impl FromRequestParts<Arc<App>> for TaskPath {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, app: &Arc<App>) -> Result<Self, ApiError> {
        let Path(reference) = Path::<String>::from_request_parts(parts, app)
            .await
            .map_err(|e| ApiError(e.status(), e.body_text()))?;
        resolve(app, &reference).map(Self)
    }
}

pub(super) fn resolve(app: &App, reference: &str) -> Result<String, ApiError> {
    app.db
        .0
        .lock()
        .unwrap()
        .query_row(
            "SELECT task_id FROM sessions WHERE (id=?1 OR task_id=?1) AND task_id NOT IN (SELECT task_id FROM session_trash)",
            [reference],
            |row| row.get(0),
        )
        .map_err(|e| tasks::task_query_error(e.into()))
}

#[derive(Deserialize)]
pub(super) struct Project {
    project_id: String,
}

pub(super) async fn topics(State(app): State<Arc<App>>, Query(q): Query<Project>) -> ApiResult {
    report(app, move |db| {
        let mut board = db.filtered_board(None, BoardView::All, Some(&q.project_id), None)?;
        Ok(board["topics"].take())
    })
    .await
    .map(Json)
    .map_err(|e| lookup_error(e, "Project"))
}

fn lookup_error(err: anyhow::Error, kind: &str) -> ApiError {
    if matches!(
        err.downcast_ref::<rusqlite::Error>(),
        Some(rusqlite::Error::QueryReturnedNoRows)
    ) {
        ApiError(StatusCode::NOT_FOUND, format!("{kind} not found"))
    } else {
        err.into()
    }
}

#[derive(Deserialize, Default)]
pub(super) struct Filter {
    #[serde(default)]
    deleted: bool,
    topic_id: Option<String>,
    q: Option<String>,
    project_id: Option<String>,
    space: Option<String>,
    before: Option<i64>,
    limit: Option<usize>,
}

pub(super) async fn tasks(State(app): State<Arc<App>>, Query(q): Query<Filter>) -> ApiResult {
    report(app, move |db| {
        if let Some(text) = &q.q {
            required(text.trim())?;
            return db.read_report(|c| search(c, &q, text.trim()));
        }
        let id = q
            .topic_id
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("Specify topic_id or q"))?;
        if q.deleted {
            return db
                .read_report(|c| crate::task::repository::Repository::deleted_sessions(c, id));
        }
        let mut board = db.filtered_board(None, BoardView::All, None, Some(id))?;
        Ok(board["tasks"].take())
    })
    .await
    .map(Json)
    .map_err(|e| lookup_error(e, "Topic"))
}

// One result per matching message. Search the original question, follow-ups and
// final replies. Match the review_context partial index, excluding private answers.
fn search(c: &Connection, q: &Filter, text: &str) -> Result<Value> {
    let limit = q.limit.unwrap_or(20).clamp(1, 100);
    let mut stmt = c.prepare_cached(
        "WITH messages AS (
           SELECT e.id,e.task_id,e.created_at,e.kind,
             CASE WHEN e.kind='completed' THEN e.payload->>'$.summary' ELSE e.payload->>'$.prompt' END AS body
           FROM events e WHERE e.id<?1
             AND e.kind IN ('completed','started','message.steered','session.agent_switched')
           UNION ALL
           SELECT -rowid,id,NULL,'queued',prompt FROM visible_tasks WHERE status='queued' AND -rowid<?1
         )
         SELECT m.id,t.id,o.id,p.id,p.name,o.title,t.title,t.status,s.provider_name,m.kind,m.created_at,
           substr(m.body,max(1,instr(lower(m.body),lower(?2))-80),300)
         FROM messages m JOIN visible_tasks t ON m.task_id=t.id JOIN sessions s ON s.task_id=t.id
         JOIN topics o ON t.topic_id=o.id JOIN projects p ON o.project_id=p.id
         JOIN space_projects sp ON sp.project_id=p.id
         WHERE (?3 IS NULL OR p.id=?3) AND (?4 IS NULL OR sp.space_id=?4)
           AND (?5 IS NULL OR o.id=?5)
           AND (instr(lower(m.body),lower(?2)) OR (instr(lower(t.title||' '||o.title),lower(?2))
             AND (m.kind='queued' OR (m.kind='started' AND m.id=(SELECT min(id) FROM events WHERE task_id=t.id AND kind='started')))))
         ORDER BY m.id DESC LIMIT ?6")?;
    let mut rows = stmt.query(params![
        q.before.unwrap_or(i64::MAX),
        text,
        q.project_id,
        q.space,
        q.topic_id,
        limit + 1
    ])?;
    let mut items: Vec<Value> = vec![];
    let mut next = None;
    let mut cursor = None;
    while let Some(r) = rows.next()? {
        if items.len() == limit {
            next = cursor;
            break;
        }
        let s = |n| r.get::<_, String>(n);
        cursor = Some(r.get::<_, i64>(0)?);
        items.push(json!({"event_id":cursor.filter(|n|*n>0),"task_id":s(1)?,"topic_id":s(2)?,"project_id":s(3)?,
            "project":s(4)?,"topic":s(5)?,"title":s(6)?,"status":s(7)?,"agent":s(8)?,
            "role":if s(9)?=="completed" {"assistant"} else {"user"},"at":r.get::<_,Option<String>>(10)?,"text":r.get::<_,Option<String>>(11)?}));
    }
    Ok(json!({"items":items,"next":next}))
}

#[derive(Deserialize)]
pub(super) struct Turn {
    start: Option<i64>,
}

pub(super) async fn result(
    State(app): State<Arc<App>>,
    TaskPath(id): TaskPath,
    Query(q): Query<Turn>,
) -> ApiResult {
    let c = app.db.0.lock().unwrap();
    Ok(Json(outcome(&c, &id, q.start)?))
}

fn outcome(c: &Connection, id: &str, start: Option<i64>) -> Result<Value> {
    let mut data = c.query_row(
        "SELECT t.title,t.status,s.id,s.provider_name,t.topic_id
         FROM visible_tasks t JOIN sessions s ON s.task_id=t.id WHERE t.id=?",
        [id],
        |r| {
            let text = |n| r.get::<_, String>(n);
            Ok(json!({
                "task_id": id, "title": text(0)?, "status": text(1)?,
                "session_id": text(2)?, "agent": text(3)?, "topic_id": text(4)?,
            }))
        },
    )?;
    let first = c
        .query_row(
            "SELECT id,payload->>'$.prompt' FROM metric_events
         WHERE task_id=?1 AND kind IN ('started','session.agent_switched')
           AND (?2 IS NULL OR id=?2) ORDER BY id DESC LIMIT 1",
            params![id, start],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?)),
        )
        .optional()?;
    let Some((event, prompt)) = first else {
        anyhow::ensure!(start.is_none(), "Unknown turn start for this task");
        return Ok(data);
    };
    data["start"] = event.into();
    data["prompt"] = prompt.into();
    // Pin to the first end event, even if another caller already started the next turn.
    let finish = c.query_row(
        "SELECT id,kind,CASE WHEN kind='completed' THEN payload->>'$.summary'
           ELSE coalesce(payload->>'$.turn.error.message',payload->>'$.error',payload->>'$.reason') END,
           payload->>'$.turn.id'
         FROM metric_events WHERE task_id=? AND id>? AND kind IN ('completed','failed','interrupted','started','session.agent_switched')
         ORDER BY id LIMIT 1",
        params![id, event],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?,
                 r.get::<_, Option<String>>(2)?, r.get::<_, Option<String>>(3)?)),
    ).optional()?;
    if let Some((end, kind, answer, turn)) = finish {
        data["event_id"] = end.into();
        data["turn_id"] = turn.into();
        data[if kind == "completed" {
            "summary"
        } else {
            "error"
        }] = answer.into();
        data["status"] = match kind.as_str() {
            "started" | "session.agent_switched" => "interrupted".into(),
            _ => kind.into(),
        };
    }
    Ok(data)
}
