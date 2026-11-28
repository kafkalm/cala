use crate::sqlite::Db;
use anyhow::Result;
use serde_json::{json, Value};
impl Db {
    pub fn snapshot(&self) -> Result<Value> {
        let c = self.0.lock().unwrap();
        let mut projects = c.prepare("SELECT id,name,workdir FROM projects ORDER BY rowid")?;
        let projects = projects.query_map([], |r| Ok(json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,"workdir":r.get::<_,String>(2)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut topics = c.prepare("SELECT id,project_id,title FROM topics ORDER BY rowid")?;
        let topics = topics.query_map([], |r| Ok(json!({"id":r.get::<_,String>(0)?,"project_id":r.get::<_,String>(1)?,"title":r.get::<_,String>(2)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let ids = c
            .prepare("SELECT id FROM tasks ORDER BY rowid")?
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let tasks = ids
            .iter()
            .map(|id| crate::task::repository::Repository::task_on(&c, id))
            .collect::<Result<Vec<_>>>()?;
        let requests = crate::task::repository::Repository::requests_on(&c, None)?;
        Ok(json!({"projects":projects,"topics":topics,"tasks":tasks,"requests":requests}))
    }
}
