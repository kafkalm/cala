use crate::sqlite::Db;
use anyhow::Result;
use rusqlite::Connection;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::value::RawValue;

#[derive(Serialize)]
pub(crate) struct Event {
    pub id: i64,
    pub task_id: Option<String>,
    kind: String,
    #[serde(serialize_with = "payload")]
    payload: String,
    created_at: String,
}

// Validate the stored JSON only while writing the HTTP response. No nested
// object tree, re-encoding or JSON work under the SQLite writer lock.
fn payload<S: Serializer>(raw: &str, serializer: S) -> std::result::Result<S::Ok, S::Error> {
    serde_json::from_str::<&RawValue>(raw)
        .ok()
        .serialize(serializer)
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(crate) struct Cursor {
    pub task_id: Option<String>,
    pub after: i64,
    pub before: Option<i64>,
    pub tail: bool,
    pub latest_prompt: bool,
    pub requests: bool,
    // Only used when reopening a cached session at the bottom.
    pub resume: bool,
}

#[derive(Serialize)]
pub(crate) struct Page {
    #[serde(skip_serializing_if = "Option::is_none")]
    task_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reset: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requests: Option<Vec<serde_json::Value>>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rebased: bool,
    pub next_cursor: i64,
    pub events: Vec<Event>,
}

impl Db {
    // Navigate a long transcript without transferring tool frames or message bodies.
    pub(crate) fn find_messages(&self, task: &str, query: &str) -> Result<serde_json::Value> {
        let term = query.to_lowercase();
        self.read_report(|c| {
            let mut stmt = c.prepare_cached(
                "SELECT id, CASE kind WHEN 'completed' THEN payload->>'$.summary'
                    WHEN 'session.external' THEN payload->>'$.text' ELSE payload->>'$.prompt' END
                 FROM expanded_events WHERE task_id=? AND kind IN
                 ('started','message.steered','completed','session.external','session.agent_switched')
                 ORDER BY id DESC",
            )?;
            let mut rows = stmt.query([task])?;
            let mut hits = Vec::new();
            while let Some(row) = rows.next()? {
                let Some(text) = row.get_ref(1)?.as_str_or_null()? else { continue };
                let count = text.to_lowercase().matches(&term).count();
                if count > 0 {
                    hits.push(serde_json::json!({"event":row.get::<_,i64>(0)?,"count":count}));
                }
            }
            Ok(serde_json::json!({"matches":hits}))
        })
    }

    // session.ready records the actual cwd, including any repository subdirectory.
    // Collapse restarts of one thread but keep both sides of an Agent handoff.
    pub(crate) fn project_sessions(
        &self,
        project: Option<&str>,
        root: Option<&str>,
    ) -> Result<serde_json::Value> {
        self.read_report(|c| {
            let mut stmt = c.prepare_cached(
                "SELECT p.id, t.id, o.title, t.title, e.payload->>'$.agent' AS agent,
                        e.payload->>'$.thread_id' AS native_id, e.payload->>'$.cwd', MAX(e.id)
                 FROM projects p JOIN topics o ON o.project_id=p.id JOIN visible_tasks t ON t.topic_id=o.id
                 JOIN events e ON e.task_id=t.id AND e.kind='session.ready'
                 WHERE (p.id=?1 OR p.workdir=?2) AND native_id IS NOT NULL
                 GROUP BY t.id, agent, native_id ORDER BY MAX(e.id) DESC",
            )?;
            let rows = stmt.query_map([project, root], |r| {
                let text = |i| r.get_ref(i)?.as_str().map_err(rusqlite::Error::from);
                Ok(serde_json::json!({
                    "project_id":text(0)?, "task_id":text(1)?,
                    "title":crate::task::session_title(text(2)?, text(3)?),
                    "agent":text(4)?, "native_session_id":text(5)?, "cwd":text(6)?
                }))
            })?;
            Ok(serde_json::Value::Array(
                rows.collect::<rusqlite::Result<_>>()?,
            ))
        })
    }

    pub(crate) fn event_page(&self, cursor: Cursor) -> Result<Page> {
        self.read_session(|c, _| Self::event_page_on(c, cursor))
    }

    fn event_page_on(c: &Connection, cursor: Cursor) -> Result<Page> {
        let mut reset = None;
        let mut requests = None;
        let mut rebased = false;
        let events = if let Some(task) = cursor.task_id.as_deref().filter(|_| cursor.latest_prompt)
        {
            c.prepare_cached(
                "SELECT id,task_id,kind,payload,created_at FROM expanded_events WHERE task_id=?
                 AND kind IN ('started','message.steered','session.agent_switched')
                 AND payload->>'$.prompt' <> '' ORDER BY id DESC LIMIT 1",
            )?
            .query_map([task], Self::event_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?
        } else if let Some(task) = cursor.task_id.as_deref() {
            // A covering index probe bounds reconnect work even after days
            // offline. Never skip a page during a live read or at an anchor.
            if cursor.resume && cursor.after > 0 && cursor.before.is_none() && !cursor.tail {
                rebased = c.prepare_cached(
                    "SELECT EXISTS(SELECT 1 FROM events WHERE task_id=? AND id>? ORDER BY id LIMIT 1 OFFSET 100)"
                )?.query_row(rusqlite::params![task, cursor.after], |r| r.get(0))?;
            }
            let backwards = cursor.tail || cursor.before.is_some() || rebased;
            let events = Self::task_events(c, task, cursor.after, cursor.before, backwards)?;
            reset = Some(
                !backwards
                    && events.is_empty()
                    && cursor.after > 0
                    && c.prepare_cached("SELECT COALESCE(MAX(id),0) FROM events WHERE task_id=?")?
                        .query_row([task], |r| r.get::<_, i64>(0))?
                        < cursor.after,
            );
            if cursor.requests {
                requests = Some(crate::task::repository::Repository::requests_on(c, task)?);
            }
            events
        } else {
            Self::events(c, cursor.after)?
        };
        Ok(Page {
            task_id: cursor.task_id,
            reset,
            requests,
            rebased,
            next_cursor: events.last().map(|e| e.id).unwrap_or(cursor.after),
            events,
        })
    }

    fn task_events(
        c: &Connection,
        task: &str,
        after: i64,
        before: Option<i64>,
        backwards: bool,
    ) -> Result<Vec<Event>> {
        let sql = if backwards {
            "SELECT id,task_id,kind,payload,created_at FROM expanded_events WHERE task_id=?1 AND id<?2 ORDER BY id DESC LIMIT 100"
        } else {
            "SELECT id,task_id,kind,payload,created_at FROM expanded_events WHERE task_id=?1 AND id>?2 ORDER BY id LIMIT 100"
        };
        let mut stmt = c.prepare_cached(sql)?;
        let boundary = if backwards {
            before.unwrap_or(i64::MAX)
        } else {
            after
        };
        let mut result = stmt
            .query_map(rusqlite::params![task, boundary], Self::event_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if backwards {
            result.reverse();
        }
        Ok(result)
    }

    fn event_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Event> {
        Ok(Event {
            id: row.get(0)?,
            task_id: row.get(1)?,
            kind: row.get(2)?,
            payload: row.get(3)?,
            created_at: row.get(4)?,
        })
    }

    fn events(c: &Connection, after: i64) -> Result<Vec<Event>> {
        let mut stmt = c.prepare_cached("SELECT id,task_id,kind,payload,created_at FROM expanded_events WHERE id>?1 ORDER BY id LIMIT 500")?;
        let rows = stmt
            .query_map([after], Self::event_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}
