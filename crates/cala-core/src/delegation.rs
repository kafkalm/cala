// Each tool invocation owns one worker turn. Its result survives subsequent rework.
use crate::{
    sqlite::Db,
    task::repository::{NewTask, Repository},
};
use anyhow::{ensure, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CreateTask {
    pub request_id: String,
    pub instructions: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReworkTask {
    pub request_id: String,
    pub instructions: String,
    pub task_id: String,
}

pub(crate) fn flow(c: &Connection, id: &str) -> Result<Value> {
    let root = Repository::task_on(c, id)?;
    let mut q = c.prepare(
        "SELECT task_id FROM delegations WHERE commander_id=? AND rework=0 ORDER BY rowid",
    )?;
    let dispatched = q
        .query_map([id], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let result:Option<String>=c.query_row("SELECT json_extract(payload,'$.summary') FROM events WHERE task_id=? AND kind='completed' ORDER BY rowid DESC LIMIT 1",[id],|r|r.get(0)).optional()?.flatten();
    Ok(
        json!({"id":id,"topic_id":root.topic_id,"phase":root.status,"commander_task_id":id,"dispatched_task_ids":dispatched,"result":if root.status=="completed"{result}else{None}}),
    )
}

impl Db {
    pub fn create_root(
        &self,
        root: NewTask<'_>,
        worker: NewTask<'_>,
        key: Option<&str>,
    ) -> Result<Value> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let id = root.insert(&tx)?;
        tx.execute(
            "INSERT INTO orchestration_roots(task_id,provider,model,autonomy,reviewer,account,connection_id) VALUES(?,?,?,?,?,?,?)",
            params![id, worker.agent, worker.model, worker.access,worker.reviewer,worker.account,worker.resolve_connection(&tx)?],
        )?;
        let view = flow(&tx, &id)?;
        if let Some(key) = key {
            Repository::record_creation(&tx, key, &Repository::task_on(&tx, &id)?)?;
        }
        tx.commit()?;
        Ok(view)
    }
    pub fn root_flow(&self, id: &str) -> Result<Option<Value>> {
        let c = self.0.lock().unwrap();
        let exists: bool = c.query_row(
            "SELECT EXISTS(SELECT 1 FROM orchestration_roots WHERE task_id=?)",
            [id],
            |r| r.get(0),
        )?;
        exists.then(|| flow(&c, id)).transpose()
    }
    pub fn dispatch_task(&self, commander_id: &str, input: &CreateTask) -> Result<Value> {
        self.assign(commander_id, &input.request_id, &input.instructions, None)
    }
    pub fn rework_task(&self, commander_id: &str, input: &ReworkTask) -> Result<Value> {
        ensure!(
            !input.task_id.trim().is_empty(),
            "A dispatched task_id is required for rework"
        );
        self.assign(
            commander_id,
            &input.request_id,
            &input.instructions,
            Some(&input.task_id),
        )
    }
    fn assign(
        &self,
        commander_id: &str,
        request_id: &str,
        instructions: &str,
        task_id: Option<&str>,
    ) -> Result<Value> {
        ensure!(
            !request_id.trim().is_empty() && request_id.len() <= 256,
            "Invalid request_id"
        );
        ensure!(
            !instructions.trim().is_empty() && instructions.len() <= 100_000,
            "Invalid instructions"
        );
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        if let Some((worker,text,rework))=tx.query_row("SELECT task_id,instructions,rework FROM delegations WHERE commander_id=? AND request_id=?",params![commander_id,request_id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,bool>(2)?))).optional()? {
            ensure!(text==instructions && task_id==rework.then_some(worker.as_str()),"request_id already used for a different assignment");
            return receipt(&tx,commander_id,request_id);
        }
        let root = Repository::task_on(&tx, commander_id)?;
        ensure!(
            root.status == "running",
            "Orchestrator must be running to delegate"
        );
        let (provider, model, access,reviewer,account,connection): (String, Option<String>, String,String,Option<String>,Option<String>) = tx.query_row(
            "SELECT provider,model,autonomy,reviewer,account,connection_id FROM orchestration_roots WHERE task_id=?",
            [commander_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?)),
        )?;
        let worker = if let Some(id) = task_id {
            let worker = Repository::task_on(&tx, id)?;
            ensure!(
                worker.topic_id == root.topic_id && tx.query_row("SELECT EXISTS(SELECT 1 FROM delegations WHERE commander_id=? AND task_id=? AND rework=0)", params![commander_id,id], |r|r.get::<_,bool>(0))?,
                "Task belongs to a different dispatch"
            );
            ensure!(
                !matches!(
                    worker.status.as_str(),
                    "running" | "waiting_for_approval" | "needs_input"
                ),
                "Task is busy"
            );
            id.to_owned()
        } else {
            let title = instructions
                .trim()
                .lines()
                .next()
                .unwrap()
                .chars()
                .take(96)
                .collect::<String>();
            NewTask {
                provider_id: Some(connection.as_deref()),
                topic: &root.topic_id,
                title: &title,
                prompt: instructions,
                model: model.as_deref(),
                agent: &provider,
                access: &access,
                reviewer: &reviewer,
                account: account.as_deref(),
                worktree: root.worktree.as_deref(),
            }
            .insert(&tx)?
        };
        tx.execute("INSERT INTO delegations(commander_id,request_id,task_id,instructions,rework,state) VALUES(?,?,?,?,?,'pending')",params![commander_id,request_id,worker,instructions,task_id.is_some()])?;
        tx.execute(
            "INSERT INTO events(task_id,kind,payload) VALUES(?,'task.delegated',?)",
            params![
                commander_id,
                json!({"task_id":worker,"request_id":request_id,"rework":task_id.is_some()})
                    .to_string()
            ],
        )?;
        let value = receipt(&tx, commander_id, request_id)?;
        tx.commit()?;
        self.1.notify_one();
        Ok(value)
    }
    pub fn assignment(&self, commander_id: &str, key: &str) -> Result<Value> {
        receipt(&self.0.lock().unwrap(), commander_id, key)
    }
    pub fn awaiting_worker(&self, commander_id: &str) -> Result<bool> {
        Ok(self.0.lock().unwrap().query_row("SELECT EXISTS(SELECT 1 FROM delegations WHERE commander_id=? AND state IN ('pending','running'))",[commander_id],|r|r.get(0))?)
    }
}
fn receipt(c: &Connection, commander_id: &str, key: &str) -> Result<Value> {
    Ok(c.query_row("SELECT d.task_id,s.id,state,result FROM delegations d JOIN sessions s ON s.task_id=d.task_id WHERE commander_id=? AND request_id=?",params![commander_id,key],|r|{
        let payload:Option<String>=r.get(3)?;
        Ok(json!({"request_id":key,"commander_task_id":commander_id,"task_id":r.get::<_,String>(0)?,"session_id":r.get::<_,String>(1)?,"status":r.get::<_,String>(2)?,"result":payload.and_then(|s|serde_json::from_str::<Value>(&s).ok())}))
    })?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrates_existing_assignments_into_peer_tasks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db");
        let db = Db::open(&path, dir.path()).unwrap();
        let topic = db.topics().topic("inspiration", "goal").unwrap();
        let spec = || NewTask {
            provider_id: None,
            topic: &topic.id,
            title: "test",
            prompt: "do it",
            agent: "codex",
            access: "read-only",
            reviewer: "user",
            account: None,
            model: None,
            worktree: None,
        };
        let flow = db.create_root(spec(), spec(), None).unwrap();
        let commander = flow["id"].as_str().unwrap();
        let task = db.tasks().create(&spec(), None).unwrap();
        {
            let c = db.0.lock().unwrap();
            // This fixture represents a Host from before migration history existed.
            c.execute_batch("DROP TABLE schema_migrations; DROP TABLE delegations;")
                .unwrap();
            c.execute_batch(include_str!("../migrations/005_delegations.sql"))
                .unwrap();
            c.execute(
                "INSERT INTO task_children VALUES(?,?)",
                params![task.id, commander],
            )
            .unwrap();
            c.execute(
                "INSERT INTO delegations VALUES(?,'key',?,'test',0,'completed','{}')",
                params![commander, task.id],
            )
            .unwrap();
        }
        drop(db);
        let db = Db::open(&path, dir.path()).unwrap();
        assert_eq!(
            db.assignment(commander, "key").unwrap()["session_id"],
            task.session.id
        );
        assert_eq!(
            db.root_flow(commander).unwrap().unwrap()["dispatched_task_ids"],
            json!([task.id])
        );
        assert_eq!(db.tasks().get_task(&task.id).unwrap().topic_id, topic.id);
        assert_eq!(
            db.0.lock()
                .unwrap()
                .query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r
                    .get::<_, u32>(
                    0
                ))
                .unwrap(),
            0
        );
    }
    #[test]
    fn concurrent_delivery_and_recovery_preserve_worker_identity() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db");
        let db = Db::open(&path, dir.path()).unwrap();
        let topic = db.topics().topic("inspiration", "topic").unwrap();
        let spec = || NewTask {
            provider_id: None,
            topic: &topic.id,
            title: "Goal",
            prompt: "Goal",
            access: "read-only",
            reviewer: "user",
            account: None,
            agent: "codex",
            model: None,
            worktree: None,
        };
        let commander_id = db.create_root(spec(), spec(), None).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        db.tasks().claim(&commander_id, None, false).unwrap();
        let first = CreateTask {
            request_id: "first".into(),
            instructions: "Write tests".into(),
        };
        let receipt = std::thread::scope(|scope| {
            let left = scope.spawn(|| db.dispatch_task(&commander_id, &first).unwrap());
            let right = db.dispatch_task(&commander_id, &first).unwrap();
            assert_eq!(left.join().unwrap(), right);
            right
        });
        let worker = receipt["task_id"].as_str().unwrap();
        assert_eq!(
            db.root_flow(&commander_id).unwrap().unwrap()["dispatched_task_ids"],
            json!([worker])
        );
        drop(db);
        let db = Db::open(&path, dir.path()).unwrap();
        assert_eq!(
            db.dispatch_task(&commander_id, &first).unwrap()["status"],
            "pending"
        );
        assert_eq!(db.tasks().get_task(worker).unwrap().status, "queued");
        db.tasks().claim(worker, None, true).unwrap();
        db.tasks()
            .finish(worker, "failed", json!({"error":"First attempt"}))
            .unwrap();
        let rework = ReworkTask {
            request_id: "retry".into(),
            task_id: worker.into(),
            instructions: "Try again".into(),
        };
        assert_eq!(
            db.rework_task(&commander_id, &rework).unwrap()["session_id"],
            receipt["session_id"]
        );
        assert!(db.tasks().claim(worker, None, false).is_err());
        let (_, prompt, _, thread) = db
            .tasks()
            .claim(worker, Some(&rework.instructions), true)
            .unwrap();
        assert_eq!(prompt, rework.instructions);
        assert!(thread.is_none());
        db.tasks()
            .finish(worker, "failed", json!({"error":"CLI failed"}))
            .unwrap();
        assert_eq!(
            db.assignment(&commander_id, "retry").unwrap()["result"]["error"],
            "CLI failed"
        );
        assert_eq!(
            db.assignment(&commander_id, "first").unwrap()["status"],
            "failed"
        );

        // A completed worker can choose a named account for the next rework.
        db.rework_task(
            &commander_id,
            &ReworkTask {
                request_id: "again".into(),
                ..rework
            },
        )
        .unwrap();
        db.tasks().claim(worker, Some("Try again"), true).unwrap();
        db.tasks().bind_native_session(worker, "original").unwrap();
        db.tasks().finish(worker, "completed", json!({})).unwrap();
        {
            let c = db.0.lock().unwrap();
            c.execute("INSERT INTO codex_accounts VALUES('work','Work',1)", [])
                .unwrap();
            c.execute(
                "UPDATE task_accounts SET next_account='work',auto_switch=1 WHERE task_id=?",
                [worker],
            )
            .unwrap();
        }
        db.rework_task(
            &commander_id,
            &ReworkTask {
                request_id: "new-account".into(),
                task_id: worker.into(),
                instructions: "Revise".into(),
            },
        )
        .unwrap();
        let (_, prompt, _, thread) = db.tasks().claim(worker, Some("Revise"), true).unwrap();
        assert_eq!(prompt, "Revise");
        assert!(thread.is_none());
        assert_eq!(db.tasks().get_task(worker).unwrap().session.account, "work");
        assert_eq!(
            db.assignment(&commander_id, "new-account").unwrap()["status"],
            "running"
        );

        db.tasks()
            .pause_for_quota(worker, None, Some(("work", i64::MAX)))
            .unwrap();
        {
            let mut c = db.0.lock().unwrap();
            let tx = c.transaction().unwrap();
            Repository::set_auto_switch(&tx, worker, false).unwrap();
            tx.commit().unwrap();
        }
        assert_eq!(
            db.assignment(&commander_id, "new-account").unwrap()["status"],
            "interrupted"
        );
        assert!(!db.awaiting_worker(&commander_id).unwrap());
        db.tasks().resume_interrupted(worker).unwrap();
    }
}
