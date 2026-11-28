use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::{path::Path, sync::Mutex};
use uuid::Uuid;

pub struct Db(pub Mutex<Connection>);
impl Db {
    pub fn open(path: &Path, inspiration: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL;
        CREATE TABLE IF NOT EXISTS projects(id TEXT PRIMARY KEY,name TEXT NOT NULL,workdir TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS topics(id TEXT PRIMARY KEY,project_id TEXT NOT NULL REFERENCES projects(id),title TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS tasks(id TEXT PRIMARY KEY,topic_id TEXT NOT NULL REFERENCES topics(id),title TEXT NOT NULL,prompt TEXT NOT NULL,status TEXT NOT NULL,autonomy TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS sessions(id TEXT PRIMARY KEY,task_id TEXT NOT NULL UNIQUE REFERENCES tasks(id),provider_id TEXT);
        CREATE TABLE IF NOT EXISTS events(id INTEGER PRIMARY KEY AUTOINCREMENT,task_id TEXT REFERENCES tasks(id),kind TEXT NOT NULL,payload TEXT NOT NULL,created_at TEXT NOT NULL DEFAULT(strftime('%Y-%m-%dT%H:%M:%fZ','now')));")?;
        conn.execute_batch("CREATE TABLE IF NOT EXISTS requests(id TEXT PRIMARY KEY,task_id TEXT NOT NULL REFERENCES tasks(id),rpc_id TEXT NOT NULL,method TEXT NOT NULL,params TEXT NOT NULL,status TEXT NOT NULL,response TEXT);")?;
        let has_turn: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('sessions') WHERE name='active_turn_id')", [], |r| r.get(0))?;
        if !has_turn {
            conn.execute_batch("ALTER TABLE sessions ADD COLUMN active_turn_id TEXT;")?;
        }
        let has_provider: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('sessions') WHERE name='provider_name')",
            [],
            |r| r.get(0),
        )?;
        if !has_provider {
            conn.execute_batch(
                "ALTER TABLE sessions ADD COLUMN provider_name TEXT NOT NULL DEFAULT 'codex';",
            )?;
        }
        conn.execute(
            "INSERT OR IGNORE INTO projects VALUES ('inspiration','Inspiration',?1)",
            [inspiration.to_string_lossy().as_ref()],
        )?;
        let db = Self(Mutex::new(conn));
        {
            let mut c = db.0.lock().unwrap();
            let tx = c.transaction()?;
            tx.execute("INSERT INTO events(task_id,kind,payload) SELECT id,'interrupted','{\"reason\":\"Host restarted before execution completed\"}' FROM tasks WHERE status IN ('running','waiting_for_approval','needs_input')", [])?;
            tx.execute(
                "UPDATE tasks SET status='interrupted' WHERE status IN ('running','waiting_for_approval','needs_input')",
                [],
            )?;
            tx.execute(
                "UPDATE requests SET status='expired' WHERE status IN ('pending','answering')",
                [],
            )?;
            tx.execute("UPDATE sessions SET active_turn_id=NULL", [])?;
            tx.commit()?;
        }
        Ok(db)
    }
    pub fn project(&self, name: &str, workdir: &Path) -> Result<Value> {
        let id = Uuid::new_v4().to_string();
        self.0.lock().unwrap().execute(
            "INSERT INTO projects VALUES (?1,?2,?3)",
            params![id, name, workdir.to_string_lossy()],
        )?;
        Ok(json!({"id":id,"name":name,"workdir":workdir}))
    }
    pub fn topic(&self, project: &str, title: &str) -> Result<Value> {
        let id = Uuid::new_v4().to_string();
        self.0.lock().unwrap().execute(
            "INSERT INTO topics VALUES (?1,?2,?3)",
            params![id, project, title],
        )?;
        Ok(json!({"id":id,"project_id":project,"title":title}))
    }
    #[cfg(test)]
    pub fn task(&self, topic: &str, title: &str, prompt: &str, autonomy: &str) -> Result<Value> {
        self.task_for_provider(topic, title, prompt, autonomy, "codex")
    }
    pub fn task_for_provider(
        &self,
        topic: &str,
        title: &str,
        prompt: &str,
        autonomy: &str,
        provider: &str,
    ) -> Result<Value> {
        let id = Uuid::new_v4().to_string();
        let session = Uuid::new_v4().to_string();
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        tx.execute(
            "INSERT INTO tasks VALUES (?1,?2,?3,?4,'queued',?5)",
            params![id, topic, title, prompt, autonomy],
        )?;
        tx.execute(
            "INSERT INTO sessions(id,task_id,provider_id,provider_name) VALUES (?1,?2,NULL,?3)",
            params![session, id, provider],
        )?;
        tx.commit()?;
        drop(c);
        self.get_task(&id)
    }
    pub fn get_task(&self, id: &str) -> Result<Value> {
        Self::task_on(&self.0.lock().unwrap(), id)
    }
    fn task_on(c: &Connection, id: &str) -> Result<Value> {
        c.query_row("SELECT t.id,topic_id,title,prompt,status,autonomy,s.id,provider_id,s.active_turn_id,s.provider_name FROM tasks t JOIN sessions s ON s.task_id=t.id WHERE t.id=?1", [id], |r| {
            Ok(json!({"id":r.get::<_,String>(0)?,"topic_id":r.get::<_,String>(1)?,"title":r.get::<_,String>(2)?,"prompt":r.get::<_,String>(3)?,"status":r.get::<_,String>(4)?,"autonomy":r.get::<_,String>(5)?,"session":{"id":r.get::<_,String>(6)?,"provider":r.get::<_,String>(9)?,"provider_id":r.get::<_,Option<String>>(7)?,"active_turn_id":r.get::<_,Option<String>>(8)?}}))
        }).context("Task not found")
    }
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
            .map(|id| Self::task_on(&c, id))
            .collect::<Result<Vec<_>>>()?;
        let requests = Self::requests_on(&c, None)?;
        Ok(json!({"projects":projects,"topics":topics,"tasks":tasks,"requests":requests}))
    }
    pub fn events(&self, after: i64) -> Result<Vec<Value>> {
        let c = self.0.lock().unwrap();
        let mut stmt = c.prepare("SELECT id,task_id,kind,payload,created_at FROM events WHERE id>?1 ORDER BY id LIMIT 500")?;
        let rows = stmt.query_map([after], |r| Ok(json!({"id":r.get::<_,i64>(0)?,"task_id":r.get::<_,Option<String>>(1)?,"kind":r.get::<_,String>(2)?,"payload":serde_json::from_str::<Value>(&r.get::<_,String>(3)?).unwrap_or(Value::Null),"created_at":r.get::<_,String>(4)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
    pub fn event(&self, id: &str, kind: &str, payload: Value) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT INTO events(task_id,kind,payload) VALUES (?1,?2,?3)",
            params![id, kind, payload.to_string()],
        )?;
        Ok(())
    }
    // Claim and workdir exclusion happen in the same SQLite transaction.
    pub fn claim(
        &self,
        id: &str,
        reply: Option<&str>,
    ) -> Result<(String, String, String, Option<String>)> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        let (workdir,prompt,autonomy,status,provider): (String,String,String,String,Option<String>) = tx.query_row("SELECT p.workdir,t.prompt,t.autonomy,t.status,s.provider_id FROM tasks t JOIN topics o ON o.id=t.topic_id JOIN projects p ON p.id=o.project_id JOIN sessions s ON s.task_id=t.id WHERE t.id=?1", [id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?;
        if matches!(
            status.as_str(),
            "running" | "waiting_for_approval" | "needs_input"
        ) {
            bail!("Task is already running");
        }
        if reply.is_some() && provider.is_none() {
            bail!("No provider session to resume");
        }
        if reply.is_none()
            && (provider.is_some()
                || !matches!(status.as_str(), "queued" | "failed" | "interrupted"))
        {
            bail!("Use reply to continue an existing session");
        }
        let dirs = tx.prepare("SELECT p.workdir FROM tasks t JOIN topics o ON o.id=t.topic_id JOIN projects p ON p.id=o.project_id WHERE t.status IN ('running','waiting_for_approval','needs_input')")?.query_map([], |r| r.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        if dirs
            .iter()
            .any(|d| Path::new(d).starts_with(&workdir) || Path::new(&workdir).starts_with(d))
        {
            bail!("Another task is using this workdir; use separate workdirs for parallel tasks");
        }
        tx.execute("UPDATE tasks SET status='running' WHERE id=?1", [id])?;
        tx.execute(
            "INSERT INTO events(task_id,kind,payload) VALUES (?1,'started',?2)",
            params![
                id,
                json!({"prompt":reply.unwrap_or(&prompt),"resumed":provider.is_some()}).to_string()
            ],
        )?;
        tx.commit()?;
        Ok((
            workdir,
            reply.unwrap_or(&prompt).to_owned(),
            autonomy,
            provider,
        ))
    }
    pub fn provider(&self, id: &str, provider: &str) -> Result<()> {
        let c = self.0.lock().unwrap();
        let changed = c.execute("UPDATE sessions SET provider_id=?1 WHERE task_id=?2 AND (provider_id IS NULL OR provider_id=?1)", params![provider,id])?;
        anyhow::ensure!(
            changed == 1,
            "Provider attempted to replace the existing session"
        );
        Ok(())
    }
    pub fn active_turn(&self, task: &str, turn: &str) -> Result<()> {
        self.0.lock().unwrap().execute(
            "UPDATE sessions SET active_turn_id=?2 WHERE task_id=?1",
            params![task, turn],
        )?;
        Ok(())
    }
    pub fn finish(&self, id: &str, status: &str, payload: Value) -> Result<()> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        let changed = tx.execute(
            "UPDATE tasks SET status=?1 WHERE id=?2 AND status IN ('running','waiting_for_approval','needs_input')",
            params![status, id],
        )?;
        if changed == 0 {
            return Ok(());
        }
        tx.execute(
            "UPDATE sessions SET active_turn_id=NULL WHERE task_id=?1",
            [id],
        )?;
        tx.execute(
            "INSERT INTO events(task_id,kind,payload) VALUES (?1,?2,?3)",
            params![id, status, payload.to_string()],
        )?;
        tx.execute("UPDATE requests SET status='expired' WHERE task_id=?1 AND status IN ('pending','answering')", [id])?;
        tx.commit()?;
        Ok(())
    }
    pub fn requests(&self, task: &str) -> Result<Vec<Value>> {
        Self::requests_on(&self.0.lock().unwrap(), Some(task))
    }
    fn requests_on(c: &Connection, task: Option<&str>) -> Result<Vec<Value>> {
        let mut stmt=c.prepare("SELECT id,task_id,method,params,status,response FROM requests WHERE (?1 IS NULL OR task_id=?1) AND status IN ('pending','answering') ORDER BY rowid")?;
        let rows=stmt.query_map([task], |r| Ok(json!({"id":r.get::<_,String>(0)?,"task_id":r.get::<_,String>(1)?,"method":r.get::<_,String>(2)?,"params":serde_json::from_str::<Value>(&r.get::<_,String>(3)?).unwrap_or(Value::Null),"status":r.get::<_,String>(4)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
    pub fn add_request(
        &self,
        task: &str,
        rpc_id: &Value,
        method: &str,
        params: &Value,
    ) -> Result<String> {
        let id = Uuid::new_v4().to_string();
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        tx.execute(
            "INSERT INTO requests VALUES (?1,?2,?3,?4,?5,'pending',NULL)",
            params![id, task, rpc_id.to_string(), method, params.to_string()],
        )?;
        Self::waiting_state(&tx, task)?;
        tx.execute(
            "INSERT INTO events(task_id,kind,payload) VALUES (?1,'request.pending',?2)",
            params![
                task,
                json!({"id":id,"method":method,"params":params}).to_string()
            ],
        )?;
        tx.commit()?;
        Ok(id)
    }
    fn waiting_state(c: &Connection, task: &str) -> Result<()> {
        c.execute("UPDATE tasks SET status=CASE WHEN EXISTS(SELECT 1 FROM requests WHERE task_id=?1 AND status IN ('pending','answering') AND method LIKE '%requestApproval') THEN 'waiting_for_approval' WHEN EXISTS(SELECT 1 FROM requests WHERE task_id=?1 AND status IN ('pending','answering')) THEN 'needs_input' ELSE 'running' END WHERE id=?1 AND status IN ('running','waiting_for_approval','needs_input')",[task])?;
        Ok(())
    }
    pub fn expire_request(&self, task: &str, id: &str) -> Result<()> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        tx.execute(
            "UPDATE requests SET status='expired' WHERE id=?1 AND task_id=?2 AND status='pending'",
            params![id, task],
        )?;
        Self::waiting_state(&tx, task)?;
        tx.execute(
            "INSERT INTO events(task_id,kind,payload) VALUES (?1,'request.expired',?2)",
            params![
                task,
                json!({"id":id,"reason":"Provider resolved request"}).to_string()
            ],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn answering(&self, task: &str, id: &str, response: &Value) -> Result<()> {
        let changed=self.0.lock().unwrap().execute("UPDATE requests SET status='answering',response=?3 WHERE id=?1 AND task_id=?2 AND status='pending'",params![id,task,response.to_string()])?;
        anyhow::ensure!(changed == 1, "Request already answered or expired");
        Ok(())
    }
    pub fn answered(&self, task: &str, id: &str, response: &Value) -> Result<()> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        tx.execute("UPDATE requests SET status='answered' WHERE id=?1 AND task_id=?2 AND status='answering'",params![id,task])?;
        Self::waiting_state(&tx, task)?;
        tx.execute(
            "INSERT INTO events(task_id,kind,payload) VALUES (?1,'request.answered',?2)",
            params![task, json!({"id":id,"response":response}).to_string()],
        )?;
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn task(db: &Db, project: &str) -> String {
        let topic = db.topic(project, "topic").unwrap();
        db.task(topic["id"].as_str().unwrap(), "task", "prompt", "read-only")
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .into()
    }
    #[test]
    fn hierarchy_and_recovery_preserve_session() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("db");
        let db = Db::open(&path, temp.path()).unwrap();
        assert!(db.task("absent", "bad", "bad", "read-only").is_err());
        let id = task(&db, "inspiration");
        let session = db.get_task(&id).unwrap()["session"]["id"].clone();
        db.claim(&id, None).unwrap();
        db.provider(&id, "original").unwrap();
        assert!(db.provider(&id, "different").is_err());
        drop(db);
        let db = Db::open(&path, temp.path()).unwrap();
        let recovered = db.get_task(&id).unwrap();
        assert_eq!(recovered["status"], "interrupted");
        assert_eq!(recovered["session"]["id"], session);
        assert_eq!(
            db.claim(&id, Some("continue")).unwrap().3.as_deref(),
            Some("original")
        );
        assert_eq!(db.get_task(&id).unwrap()["session"]["id"], session);
    }
    #[test]
    fn crash_expires_pending_requests_and_keeps_provider_identity() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("db");
        let db = Db::open(&path, temp.path()).unwrap();
        let id = task(&db, "inspiration");
        db.claim(&id, None).unwrap();
        db.provider(&id, "thread").unwrap();
        db.active_turn(&id, "turn").unwrap();
        let request = db
            .add_request(
                &id,
                &json!(42),
                "item/commandExecution/requestApproval",
                &json!({}),
            )
            .unwrap();
        assert_eq!(db.get_task(&id).unwrap()["status"], "waiting_for_approval");
        db.answering(&id, &request, &json!({"decision":"accept"}))
            .unwrap();
        drop(db);
        let db = Db::open(&path, temp.path()).unwrap();
        assert!(db.requests(&id).unwrap().is_empty());
        assert!(db
            .answering(&id, &request, &json!({"decision":"accept"}))
            .is_err());
        let task = db.get_task(&id).unwrap();
        assert_eq!(task["status"], "interrupted");
        assert_eq!(task["session"]["provider_id"], "thread");
        assert!(task["session"]["active_turn_id"].is_null());
    }
    #[test]
    fn legacy_session_schema_migrates_without_replacing_rows() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("db");
        let c = Connection::open(&path).unwrap();
        c.execute_batch("CREATE TABLE sessions(id TEXT PRIMARY KEY, task_id TEXT NOT NULL UNIQUE, provider_id TEXT); INSERT INTO sessions VALUES ('session','legacy-task','provider-thread');").unwrap();
        drop(c);
        let db = Db::open(&path, temp.path()).unwrap();
        let row: (String, Option<String>) =
            db.0.lock()
                .unwrap()
                .query_row(
                    "SELECT provider_id,active_turn_id FROM sessions WHERE id='session'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
        assert_eq!(row, ("provider-thread".into(), None));
    }
    #[test]
    fn concurrent_claims_and_overlapping_paths_are_exclusive() {
        let temp = tempfile::tempdir().unwrap();
        let db = std::sync::Arc::new(Db::open(&temp.path().join("db"), temp.path()).unwrap());
        let a = task(&db, "inspiration");
        let b = task(&db, "inspiration");
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let results = [a.clone(), b.clone()].map(|id| {
            let db = db.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                barrier.wait();
                db.claim(&id, None).is_ok()
            })
        });
        assert_eq!(
            results
                .into_iter()
                .map(|r| r.join().unwrap() as u8)
                .sum::<u8>(),
            1
        );
        let nested = db.project("nested", &temp.path().join("child")).unwrap();
        let child = task(&db, nested["id"].as_str().unwrap());
        assert!(db.claim(&child, None).is_err());
        assert_eq!(db.get_task(&child).unwrap()["status"], "queued");
    }
}
