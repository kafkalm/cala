//! Archive browsing and Go To search. Only Go To reads conversation text.
use crate::sqlite::Db;
use anyhow::Result;
use rusqlite::params;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SearchKind {
    All,
    Topic,
    Task,
}

#[derive(Default, Deserialize)]
pub(crate) struct ArchiveQuery {
    pub project_id: Option<String>,
    #[serde(default)]
    pub q: String,
    pub before_ms: Option<i64>,
    pub before_id: Option<String>,
    pub kind: Option<SearchKind>,
    pub ids: Option<String>,
    // Quick Start keeps exact matches from other projects visible. On a
    // different executor there is no local project_id, so only exact hits apply.
    #[serde(default)]
    pub include_exact: bool,
    #[serde(default)]
    pub offset: usize,
}

const PAGE: usize = 50;

impl Db {
    pub(crate) fn archive(&self, space: &str, query: &ArchiveQuery) -> Result<Value> {
        self.read_report(|c| archive_page(c, space, query))
    }
}

fn archive_page(c: &rusqlite::Connection, space: &str, query: &ArchiveQuery) -> Result<Value> {
    let mut items = Vec::with_capacity(PAGE + 1);
    if let Some(kind) = query.kind {
        // Only explicit deep links can resolve an archived destination.
        if let Some(ids) = &query.ids {
            let topics =
            "SELECT o.id,o.title,o.project_id,o.archived_at,NULL AS topic_id,NULL AS topic_title
            FROM topics o JOIN space_projects p ON p.project_id=o.project_id
            WHERE o.archived_at IS NOT NULL AND p.space_id=?1";
            let tasks = "SELECT t.id,t.title,o.project_id,o.archived_at,o.id AS topic_id,o.title AS topic_title
            FROM topics o JOIN space_projects p ON p.project_id=o.project_id JOIN visible_tasks t ON t.topic_id=o.id
            WHERE o.archived_at IS NOT NULL AND p.space_id=?1";
            let selection = match kind {
                SearchKind::Topic => topics.into(),
                SearchKind::Task => tasks.into(),
                SearchKind::All => format!("{topics} UNION ALL {tasks}"),
            };
            let sql = format!(
                "SELECT * FROM ({selection}) WHERE (?2 IS NULL OR project_id=?2)
            AND id IN (SELECT value FROM json_each(?3)) LIMIT ?4"
            );
            let mut stmt = c.prepare_cached(&sql)?;
            let mut rows = stmt.query(params![space, query.project_id, ids, PAGE + 1])?;
            while let Some(row) = rows.next()? {
                let mut item = archive_row(row)?;
                if let Some(topic) = row.get::<_, Option<String>>(4)? {
                    item["topic_id"] = Value::String(topic);
                    item["topic_title"] = Value::String(row.get(5)?);
                }
                items.push(item);
            }
        } else if !matches!(kind, SearchKind::Topic)
            && !query.q.is_empty()
            && (!query.include_exact || query.project_id.is_some())
        {
            // Newest first. Stop after a page of distinct sessions instead of
            // grouping every matching event before returning the first hit.
            let mut stmt = c.prepare_cached(
                "SELECT t.id,t.title,o.project_id,o.id,o.title,t.status,m.id,
                   substr(m.body,max(1,instr(lower(m.body),lower(?3))-8),160)
                 FROM (
                   SELECT id,task_id,CASE WHEN kind='completed' THEN payload->>'$.summary'
                         ELSE payload->>'$.prompt' END AS body
                   FROM events INDEXED BY search_messages
                   WHERE kind IN ('completed','started','message.steered','session.agent_switched')
                 ) m
                 JOIN visible_tasks t ON t.id=m.task_id JOIN topics o ON o.id=t.topic_id
                 JOIN space_projects p ON p.project_id=o.project_id
                 WHERE p.space_id=?1 AND o.archived_at IS NULL AND (?2 IS NULL OR o.project_id=?2)
                   AND m.body LIKE ?4 ESCAPE '!'
                 ORDER BY m.id DESC",
            )?;
            // LIKE folds ASCII while scanning and avoids lowercasing every full reply.
            let literal = query
                .q
                .replace('!', "!!")
                .replace('%', "!%")
                .replace('_', "!_");
            let mut rows = stmt.query(params![
                space,
                query.project_id,
                query.q,
                format!("%{literal}%")
            ])?;
            let mut seen = std::collections::HashSet::new();
            while let Some(row) = rows.next()? {
                let id: String = row.get(0)?;
                if !seen.insert(id.clone()) || seen.len() <= query.offset {
                    continue;
                }
                items.push(json!({"id":id,"title":row.get_ref(1)?.as_str()?,
                    "project_id":row.get_ref(2)?.as_str()?,"topic_id":row.get_ref(3)?.as_str()?,
                    "topic_title":row.get_ref(4)?.as_str()?,"status":row.get_ref(5)?.as_str()?,
                    "event_id":row.get::<_,i64>(6)?,"snippet":row.get_ref(7)?.as_str()?}));
                if items.len() > PAGE {
                    break;
                }
            }
        }
    } else {
        // The ID breaks ties even when thousands of topics share a timestamp.
        // Restoring one row between pages cannot shift the next page.
        let mut stmt = c.prepare_cached(
            "SELECT o.id,o.title,o.project_id,o.archived_at FROM topics o
             JOIN space_projects p ON p.project_id=o.project_id
             WHERE o.archived_at IS NOT NULL AND (o.archived_at,o.id)<(?1,?2)
             AND p.space_id=?3 AND (?4 IS NULL OR o.project_id=?4)
             AND (?5='' OR instr(lower(o.title),lower(?5))>0)
             ORDER BY o.archived_at DESC,o.id DESC LIMIT ?6",
        )?;
        let mut rows = stmt.query(params![
            query.before_ms.unwrap_or(i64::MAX),
            query.before_id.as_deref().unwrap_or(""),
            space,
            query.project_id,
            query.q,
            PAGE + 1
        ])?;
        while let Some(row) = rows.next()? {
            items.push(archive_row(row)?);
        }
    }
    let more = items.len() > PAGE;
    items.truncate(PAGE);
    Ok(json!({"items":items,"more":more}))
}

fn archive_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    Ok(
        json!({"id":row.get_ref(0)?.as_str()?,"title":row.get_ref(1)?.as_str()?,
        "project_id":row.get_ref(2)?.as_str()?,"archived_at":row.get::<_,i64>(3)?}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queries::board::BoardView;
    #[test]
    fn go_to_returns_latest_visible_message_per_session() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Db::open(&dir.path().join("db"), dir.path())?;
        let topic = db.topics().topic("inspiration", "Discussion")?;
        let task = db
            .tasks()
            .task(&topic.id, "Notes", "检索 Cache%_", "ask_for_approval")?;
        db.tasks().claim(&task.id, None, false)?;
        let mut query = ArchiveQuery {
            q: "检索 cache%_".into(),
            kind: Some(SearchKind::All),
            ..Default::default()
        };
        let page = db.archive("personal", &query)?;
        assert_eq!(page["items"][0]["snippet"], "检索 Cache%_");
        assert!(page["items"][0]["archived_at"].is_null());
        for (kind, payload) in [
            (
                "message.steered",
                json!({"prompt":"follow up 检索 cache%_"}),
            ),
            (
                "completed",
                json!({"summary":format!("{}检索 CACHE%_ reply", "长".repeat(500))}),
            ),
            ("request.answered", json!({"prompt":"private 检索 cache%_"})),
            ("agent.frame", json!({"prompt":"tool 检索 cache%_"})),
        ] {
            db.0.lock().unwrap().execute(
                "INSERT INTO events(task_id,kind,payload) VALUES(?,?,?)",
                params![task.id, kind, payload.to_string()],
            )?;
        }
        let empty = |space: &str, q: &ArchiveQuery| -> Result<bool> {
            Ok(db.archive(space, q)?["items"] == json!([]))
        };
        assert!(empty("other", &query)?);
        query.kind = Some(SearchKind::Topic);
        assert!(empty("personal", &query)?);
        query.kind = Some(SearchKind::Task);
        query.project_id = Some("other".into());
        query.include_exact = true;
        assert!(empty("personal", &query)?);
        query.project_id = Some("inspiration".into());

        let page = db.archive("personal", &query)?;
        assert_eq!(page["items"].as_array().unwrap().len(), 1);
        assert_eq!(page["items"][0]["id"], task.id);

        db.0.lock().unwrap().execute(
            "UPDATE tasks SET title=? WHERE id=?",
            params![query.q, task.id],
        )?;
        let both = db.archive("personal", &query)?;
        assert_eq!(both["items"].as_array().unwrap().len(), 1);
        assert_eq!(both["items"][0]["event_id"], page["items"][0]["event_id"]);
        let completed: i64 = db.0.lock().unwrap().query_row(
            "SELECT id FROM events WHERE task_id=? AND kind='completed'",
            [&task.id],
            |r| r.get(0),
        )?;
        assert_eq!(page["items"][0]["event_id"], completed);
        let found = db.find_messages(&task.id, &query.q)?;
        assert_eq!(found["matches"].as_array().unwrap().len(), 3);
        assert_eq!(found["matches"][0], json!({"event":completed,"count":1}));
        assert_eq!(
            page["items"][0]["snippet"],
            "长长长长长长长长检索 CACHE%_ reply"
        );
        db.topics().set_archived(&topic.id, true)?;
        assert!(empty("personal", &query)?);
        Ok(())
    }

    #[test]
    fn message_pages_count_distinct_active_sessions() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Db::open(&dir.path().join("db"), dir.path())?;
        let topic = db.topics().topic("inspiration", "Active")?;
        let mut ids = Vec::new();
        for i in 0..=PAGE {
            let task =
                db.tasks()
                    .task(&topic.id, &format!("Notes {i}"), "test", "ask_for_approval")?;
            db.0.lock().unwrap().execute(
                "INSERT INTO events(task_id,kind,payload) VALUES
                 (?1,'started',?2),(?1,'completed',?3),(?1,'message.steered',?4)",
                params![
                    task.id,
                    r#"{"prompt":"x!%_"}"#,
                    r#"{"summary":"X!%_ reply"}"#,
                    r#"{"prompt":"x!ab"}"#
                ],
            )?;
            ids.push(task.id);
        }
        let mut q = ArchiveQuery {
            q: "x!%_".into(),
            kind: Some(SearchKind::All),
            ..Default::default()
        };
        let first = db.archive("personal", &q)?;
        assert_eq!(first["more"], true);
        assert_eq!(first["items"][0]["id"], ids[PAGE]);
        assert_eq!(first["items"][0]["snippet"], "X!%_ reply");
        q.offset = PAGE;
        let last = db.archive("personal", &q)?;
        assert_eq!(last["more"], false);
        assert_eq!(last["items"].as_array().unwrap().len(), 1);
        assert_eq!(last["items"][0]["id"], ids[0]);
        Ok(())
    }

    #[test]
    fn archive_keeps_search_and_restore_off_the_board() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Db::open(&dir.path().join("db"), dir.path())?;
        let t = db.topics().topic("inspiration", "Pinned issue")?;
        let task = db
            .tasks()
            .task(&t.id, "Fix 5%_cache", "prompt", "ask_for_approval")?;
        db.tasks().claim(&task.id, None, false)?;
        db.tasks().add_request(
            &task.id,
            &json!(1),
            "item/tool/requestUserInput",
            &json!({"questions":[{"id":"q","question":"Proceed?"}]}),
        )?;
        // An invalid payload in another scope must never reach the interaction decoder.
        db.0.lock().unwrap().execute(
            "UPDATE requests SET params='invalid' WHERE task_id=?",
            [&task.id],
        )?;
        assert!(db.board(Some("personal"), BoardView::Active).is_err());
        assert_eq!(
            db.board(Some("other"), BoardView::Active)?["requests"],
            json!([])
        );
        db.topics().set_archived(&t.id, true)?;
        let board = db.board(Some("personal"), BoardView::Active)?;
        assert!(db.board(None, BoardView::All).is_err());
        db.0.lock().unwrap().execute(
            "UPDATE requests SET params='{}' WHERE task_id=?",
            [&task.id],
        )?;
        for field in ["topics", "tasks", "requests"] {
            assert_eq!(board[field], json!([]));
        }
        assert_eq!(
            db.archive("other", &ArchiveQuery::default())?["items"],
            json!([])
        );
        let mut search = ArchiveQuery {
            kind: Some(SearchKind::All),
            q: "5%_CACHE".into(),
            ..Default::default()
        };
        let rows = db.archive("personal", &search)?;
        assert_eq!(rows["items"], json!([]));
        search.ids = Some(json!([t.id]).to_string());
        assert_eq!(db.archive("personal", &search)?["items"][0]["id"], t.id);
        {
            let c = db.0.lock().unwrap();
            c.execute("UPDATE topics SET archived_at=1", [])?;
            c.execute_batch("WITH RECURSIVE seq(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM seq WHERE x<52)
                INSERT INTO topics(id,project_id,title,archived_at) SELECT printf('issue-%02d',x),'inspiration','Issue '||x,2 FROM seq;")?;
        }
        let mut page = ArchiveQuery {
            project_id: Some("inspiration".into()),
            ..Default::default()
        };
        let first = db.archive("personal", &page)?;
        assert_eq!(first["items"].as_array().unwrap().len(), PAGE);
        assert_eq!(first["more"], true);
        db.topics().set_archived("issue-52", false)?;
        let last = &first["items"][PAGE - 1];
        page.before_ms = last["archived_at"].as_i64();
        page.before_id = last["id"].as_str().map(str::to_owned);
        let next = db.archive("personal", &page)?;
        assert_eq!(next["items"][0]["id"], "issue-02");
        assert_eq!(next["items"].as_array().unwrap().len(), 3);
        assert_eq!(next["more"], false);
        db.topics().set_archived(&t.id, false)?;
        let board = db.board(Some("personal"), BoardView::Active)?;
        assert_eq!(board["requests"][0]["task_id"], task.id);
        Ok(())
    }
}
