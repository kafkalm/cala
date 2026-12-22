//! The archive is a separate title index. It never projects sessions or card events.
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
        // Go To also matches archived task titles. Lookups for recent visits
        // and deep links are bounded by the supplied native IDs.
        let topics =
            "SELECT o.id,o.title,o.project_id,o.archived_at,NULL AS topic_id,NULL AS topic_title
            FROM topics o JOIN space_projects p ON p.project_id=o.project_id
            WHERE o.archived_at IS NOT NULL AND p.space_id=?1";
        let tasks = "SELECT t.id,t.title,o.project_id,o.archived_at,o.id AS topic_id,o.title AS topic_title
            FROM topics o JOIN space_projects p ON p.project_id=o.project_id JOIN tasks t ON t.topic_id=o.id
            WHERE o.archived_at IS NOT NULL AND p.space_id=?1";
        let selection = match kind {
            SearchKind::Topic => topics.into(),
            SearchKind::Task => tasks.into(),
            SearchKind::All => format!("{topics} UNION ALL {tasks}"),
        };
        let filter = if query.ids.is_some() {
            "(?2 IS NULL OR project_id=?2) AND id IN (SELECT value FROM json_each(?3))"
        } else if query.include_exact {
            "lower(title)=lower(?3) OR (project_id=?2 AND instr(lower(title),lower(?3))>0)"
        } else {
            "(?2 IS NULL OR project_id=?2) AND instr(lower(title),lower(?3))>0"
        };
        let sql = format!(
            "SELECT * FROM ({selection}) WHERE {filter}
            ORDER BY lower(title)=lower(?3) DESC, instr(lower(title),lower(?3))=1 DESC,
                title COLLATE NOCASE, id LIMIT ?4 OFFSET ?5"
        );
        let mut stmt = c.prepare_cached(&sql)?;
        let mut rows = stmt.query(params![
            space,
            query.project_id,
            query.ids.as_ref().unwrap_or(&query.q),
            PAGE + 1,
            query.offset
        ])?;
        while let Some(row) = rows.next()? {
            let mut item = archive_row(row)?;
            if let Some(topic) = row.get::<_, Option<String>>(4)? {
                item["topic_id"] = Value::String(topic);
                item["topic_title"] = Value::String(row.get(5)?);
            }
            items.push(item);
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
        assert_eq!(rows["items"][0]["topic_id"], t.id);
        assert_eq!(rows["items"][0]["id"], task.id);
        search.ids = Some(json!([t.id]).to_string());
        assert_eq!(db.archive("personal", &search)?["items"][0]["id"], t.id);
        {
            let c = db.0.lock().unwrap();
            c.execute("UPDATE topics SET archived_at=1", [])?;
            c.execute_batch("WITH RECURSIVE seq(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM seq WHERE x<52)
                INSERT INTO topics(id,project_id,title,archived_at) SELECT printf('issue-%02d',x),'inspiration','Issue '||x,2 FROM seq;")?;
        }
        let other = db.projects().project("Selected", dir.path())?;
        let target = db
            .topics()
            .topic(&other.id, "Z issue in selected project")?;
        db.topics().set_archived(&target.id, true)?;
        let mut quick = ArchiveQuery {
            project_id: Some(other.id),
            q: "issue".into(),
            kind: Some(SearchKind::All),
            include_exact: true,
            ..Default::default()
        };
        let selected = db.archive("personal", &quick)?;
        assert_eq!(selected["items"].as_array().unwrap().len(), 1);
        assert_eq!(selected["items"][0]["id"], target.id);
        quick.project_id = None;
        quick.q = "issue 2".into();
        let remote = db.archive("personal", &quick)?;
        assert_eq!(remote["items"].as_array().unwrap().len(), 1);
        assert_eq!(remote["items"][0]["id"], "issue-02");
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
