use crate::sqlite::Db;
use anyhow::Result;
use serde_json::{json, Value};
impl Db {
    pub fn events(&self, after: i64) -> Result<Vec<Value>> {
        let c = self.0.lock().unwrap();
        let mut stmt = c.prepare("SELECT id,task_id,kind,payload,created_at FROM events WHERE id>?1 ORDER BY id LIMIT 500")?;
        let rows = stmt.query_map([after], |r| Ok(json!({"id":r.get::<_,i64>(0)?,"task_id":r.get::<_,Option<String>>(1)?,"kind":r.get::<_,String>(2)?,"payload":serde_json::from_str::<Value>(&r.get::<_,String>(3)?).unwrap_or(Value::Null),"created_at":r.get::<_,String>(4)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}
