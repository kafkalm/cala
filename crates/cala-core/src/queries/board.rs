use crate::sqlite::Db;
use anyhow::Result;
use serde_json::{json, Value};
impl Db {
    pub fn snapshot(&self) -> Result<Value> {
        self.space_snapshot(None)
    }
    pub fn space_snapshot(&self, space: Option<&str>) -> Result<Value> {
        let c = self.0.lock().unwrap();
        let mut projects = c.prepare("SELECT p.id,p.name,p.workdir,sp.space_id,s.feishu_account,s.name,p.default_provider,p.default_worktree,p.default_model,s.feishu_connections,s.slack_connections FROM projects p JOIN space_projects sp ON sp.project_id=p.id JOIN spaces s ON s.id=sp.space_id WHERE (?1 IS NULL OR sp.space_id=?1) ORDER BY p.rowid")?;
        let projects = projects.query_map([space], |r| Ok(json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,"workdir":r.get::<_,String>(2)?,"space_id":r.get::<_,String>(3)?,"feishu_account":r.get::<_,String>(4)?,"space_name":r.get::<_,String>(5)?,"default_provider":r.get::<_,String>(6)?,"default_worktree":r.get::<_,bool>(7)?,"default_model":r.get::<_,Option<String>>(8)?,"feishu_connections":crate::space::read_selection(r,9)?,"slack_connections":crate::space::read_selection(r,10)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut topics = c.prepare("SELECT t.id,t.project_id,t.title,t.prompt,t.worktree,t.orchestrate,t.entry_task_id FROM topics t JOIN space_projects sp ON sp.project_id=t.project_id WHERE (?1 IS NULL OR sp.space_id=?1) ORDER BY t.rowid")?;
        let topics = topics.query_map([space], |r| Ok(json!({"id":r.get::<_,String>(0)?,"project_id":r.get::<_,String>(1)?,"title":r.get::<_,String>(2)?,"prompt":r.get::<_,Option<String>>(3)?,"worktree":r.get::<_,bool>(4)?,"orchestrate":r.get::<_,bool>(5)?,"entry_task_id":r.get::<_,Option<String>>(6)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let ids = c
            .prepare("SELECT k.id FROM tasks k JOIN topics t ON t.id=k.topic_id JOIN space_projects sp ON sp.project_id=t.project_id WHERE (?1 IS NULL OR sp.space_id=?1) ORDER BY k.rowid")?
            .query_map([space], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let tasks = ids
            .iter()
            .map(|id| crate::task::repository::Repository::task_on(&c, id))
            .collect::<Result<Vec<_>>>()?;
        let mut requests = crate::task::repository::Repository::requests_on(&c, None)?;
        if space.is_some() {
            requests.retain(|r| ids.iter().any(|id| r["task_id"].as_str() == Some(id)));
        }
        Ok(json!({"projects":projects,"topics":topics,"tasks":tasks,"requests":requests}))
    }
}
