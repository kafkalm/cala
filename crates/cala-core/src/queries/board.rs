use crate::sqlite::Db;
use anyhow::Result;
use serde_json::{json, Value};
impl Db {
    pub fn snapshot(&self) -> Result<Value> {
        self.space_snapshot(None)
    }
    pub fn space_snapshot(&self, space: Option<&str>) -> Result<Value> {
        let c = self.0.lock().unwrap();
        let mut projects = c.prepare("SELECT p.id,p.name,p.workdir,sp.space_id,s.feishu_account,s.name,p.default_provider,p.default_worktree,p.default_model,s.feishu_connections,s.slack_connections,v.provider_id,p.icon,
            (SELECT count(*) FROM radar_findings f WHERE f.project=p.id AND f.topic_id IS NULL AND NOT f.archived)
            FROM projects p JOIN project_provider v ON v.id=p.id JOIN space_projects sp ON sp.project_id=p.id JOIN spaces s ON s.id=sp.space_id WHERE (?1 IS NULL OR sp.space_id=?1) ORDER BY p.rowid")?;
        let projects = projects.query_map([space], |r| Ok(json!({"icon":r.get::<_,Option<String>>(12)?,"radar_pending":r.get::<_,i64>(13)?,"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,"workdir":r.get::<_,String>(2)?,"space_id":r.get::<_,String>(3)?,"feishu_account":r.get::<_,String>(4)?,"space_name":r.get::<_,String>(5)?,"default_agent":r.get::<_,String>(6)?,"default_provider_id":r.get::<_,Option<String>>(11)?,"default_worktree":r.get::<_,bool>(7)?,"default_model":r.get::<_,Option<String>>(8)?,"feishu_connections":crate::space::read_selection(r,9)?,"slack_connections":crate::space::read_selection(r,10)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut topics = c.prepare("SELECT t.id,t.project_id,t.title,t.prompt,t.worktree,t.orchestrate,t.entry_task_id,st.status,st.archived_at FROM topics t JOIN topic_states st ON st.id=t.id JOIN space_projects sp ON sp.project_id=t.project_id WHERE (?1 IS NULL OR sp.space_id=?1) ORDER BY t.rowid")?;
        let topics = topics.query_map([space], |r| Ok(json!({"id":r.get::<_,String>(0)?,"project_id":r.get::<_,String>(1)?,"title":r.get::<_,String>(2)?,"prompt":r.get::<_,Option<String>>(3)?,"worktree":r.get::<_,bool>(4)?,"orchestrate":r.get::<_,bool>(5)?,"entry_task_id":r.get::<_,Option<String>>(6)?,"status":r.get::<_,String>(7)?,"archived_at":r.get::<_,Option<i64>>(8)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let tasks = crate::task::repository::Repository::in_space(&c, space)?;
        let mut requests = crate::task::repository::Repository::requests_on(&c, None)?;
        if space.is_some() {
            let ids: std::collections::HashSet<_> =
                tasks.iter().map(|task| task.id.as_str()).collect();
            requests.retain(|r| r["task_id"].as_str().is_some_and(|id| ids.contains(id)));
        }
        let mut board =
            json!({"projects":projects,"topics":topics,"tasks":tasks,"requests":requests});
        crate::api::races::summaries(&c, &mut board)?;
        crate::topic::sources::summaries(&c, &mut board)?;
        super::cards::project(&c, &mut self.2.lock().unwrap(), &mut board)?;
        Ok(board)
    }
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
