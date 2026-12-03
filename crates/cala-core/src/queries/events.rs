use crate::sqlite::Db;
use anyhow::Result;
use serde_json::{json, Value};
impl Db {
    pub fn latest_task_event(&self, task: &str) -> Result<i64> {
        Ok(self.0.lock().unwrap().query_row(
            "SELECT COALESCE(MAX(id),0) FROM events WHERE task_id=?1",
            [task],
            |row| row.get(0),
        )?)
    }

    pub fn task_events(
        &self,
        task: &str,
        after: i64,
        before: Option<i64>,
        backwards: bool,
    ) -> Result<Vec<Value>> {
        let c = self.0.lock().unwrap();
        let sql = if backwards {
            "SELECT id,task_id,kind,payload,created_at FROM events WHERE task_id=?1 AND id<?2 ORDER BY id DESC LIMIT 100"
        } else {
            "SELECT id,task_id,kind,payload,created_at FROM events WHERE task_id=?1 AND id>?2 ORDER BY id LIMIT 100"
        };
        let mut stmt = c.prepare(sql)?;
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

    fn event_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
        Ok(
            json!({"id":r.get::<_,i64>(0)?,"task_id":r.get::<_,Option<String>>(1)?,"kind":r.get::<_,String>(2)?,"payload":serde_json::from_str::<Value>(&r.get::<_,String>(3)?).unwrap_or(Value::Null),"created_at":r.get::<_,String>(4)?}),
        )
    }

    pub fn events(&self, after: i64) -> Result<Vec<Value>> {
        let c = self.0.lock().unwrap();
        let mut stmt = c.prepare("SELECT id,task_id,kind,payload,created_at FROM events WHERE id>?1 ORDER BY id LIMIT 500")?;
        let rows = stmt
            .query_map([after], Self::event_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}
