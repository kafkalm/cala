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
    let mut q = c.prepare("SELECT task_id FROM task_children WHERE parent_id=? ORDER BY rowid")?;
    let children = q
        .query_map([id], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let result:Option<String>=c.query_row("SELECT json_extract(payload,'$.summary') FROM events WHERE task_id=? AND kind='completed' ORDER BY rowid DESC LIMIT 1",[id],|r|r.get(0)).optional()?.flatten();
    Ok(
        json!({"id":id,"topic_id":root.topic_id,"phase":root.status,"commander_task_id":id,"child_task_ids":children,"result":if root.status=="completed"{result}else{None}}),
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
            "INSERT INTO orchestration_roots VALUES(?,?,?,?)",
            params![id, worker.provider, worker.model, worker.autonomy],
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
    pub fn create_child(&self, parent: &str, input: &CreateTask) -> Result<Value> {
        self.assign(parent, &input.request_id, &input.instructions, None)
    }
    pub fn rework_child(&self, parent: &str, input: &ReworkTask) -> Result<Value> {
        ensure!(
            !input.task_id.trim().is_empty(),
            "A child task_id is required for rework"
        );
        self.assign(
            parent,
            &input.request_id,
            &input.instructions,
            Some(&input.task_id),
        )
    }
    fn assign(
        &self,
        parent: &str,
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
        if let Some((child,text,rework))=tx.query_row("SELECT child_id,instructions,rework FROM delegations WHERE parent_id=? AND request_id=?",params![parent,request_id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,bool>(2)?))).optional()? {
            ensure!(text==instructions && task_id==rework.then_some(child.as_str()),"request_id already used for a different assignment");
            return receipt(&tx,parent,request_id);
        }
        let root = Repository::task_on(&tx, parent)?;
        ensure!(
            root.status == "running",
            "Orchestrator must be running to delegate"
        );
        let (provider, model, autonomy): (String, Option<String>, String) = tx.query_row(
            "SELECT provider,model,autonomy FROM orchestration_roots WHERE task_id=?",
            [parent],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let child = if let Some(id) = task_id {
            let child = Repository::task_on(&tx, id)?;
            ensure!(
                child.parent_task_id.as_deref() == Some(parent),
                "Task belongs to a different parent"
            );
            ensure!(
                !matches!(
                    child.status.as_str(),
                    "running" | "waiting_for_approval" | "needs_input"
                ),
                "Child is busy"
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
            let id = NewTask {
                topic: &root.topic_id,
                title: &title,
                prompt: instructions,
                model: model.as_deref(),
                provider: &provider,
                autonomy: &autonomy,
                worktree: root.worktree.as_deref(),
            }
            .insert(&tx)?;
            tx.execute("INSERT INTO task_children VALUES(?,?)", params![id, parent])?;
            id
        };
        tx.execute("INSERT INTO delegations(parent_id,request_id,child_id,instructions,rework,state) VALUES(?,?,?,?,?,'pending')",params![parent,request_id,child,instructions,task_id.is_some()])?;
        tx.execute(
            "INSERT INTO events(task_id,kind,payload) VALUES(?,'task.delegated',?)",
            params![
                parent,
                json!({"task_id":child,"request_id":request_id,"rework":task_id.is_some()})
                    .to_string()
            ],
        )?;
        let value = receipt(&tx, parent, request_id)?;
        tx.commit()?;
        self.1.notify_one();
        Ok(value)
    }
    pub fn assignment(&self, parent: &str, key: &str) -> Result<Value> {
        receipt(&self.0.lock().unwrap(), parent, key)
    }
    pub fn awaiting_worker(&self, parent: &str) -> Result<bool> {
        Ok(self.0.lock().unwrap().query_row("SELECT EXISTS(SELECT 1 FROM delegations WHERE parent_id=? AND state IN ('pending','running'))",[parent],|r|r.get(0))?)
    }
}
fn receipt(c: &Connection, parent: &str, key: &str) -> Result<Value> {
    Ok(c.query_row("SELECT child_id,s.id,state,result FROM delegations d JOIN sessions s ON s.task_id=d.child_id WHERE parent_id=? AND request_id=?",params![parent,key],|r|{
        let payload:Option<String>=r.get(3)?;
        Ok(json!({"request_id":key,"parent_task_id":parent,"task_id":r.get::<_,String>(0)?,"session_id":r.get::<_,String>(1)?,"status":r.get::<_,String>(2)?,"result":payload.and_then(|s|serde_json::from_str::<Value>(&s).ok())}))
    })?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn concurrent_delivery_and_recovery_preserve_child_identity() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db");
        let db = Db::open(&path, dir.path()).unwrap();
        let topic = db.topics().topic("inspiration", "topic").unwrap();
        let spec = || NewTask {
            topic: &topic.id,
            title: "Goal",
            prompt: "Goal",
            autonomy: "read-only",
            provider: "codex",
            model: None,
            worktree: None,
        };
        let parent = db.create_root(spec(), spec(), None).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        db.tasks().claim(&parent, None, false).unwrap();
        let first = CreateTask {
            request_id: "first".into(),
            instructions: "Write tests".into(),
        };
        let receipt = std::thread::scope(|scope| {
            let left = scope.spawn(|| db.create_child(&parent, &first).unwrap());
            let right = db.create_child(&parent, &first).unwrap();
            assert_eq!(left.join().unwrap(), right);
            right
        });
        let child = receipt["task_id"].as_str().unwrap();
        assert_eq!(
            db.root_flow(&parent).unwrap().unwrap()["child_task_ids"],
            json!([child])
        );
        drop(db);
        let db = Db::open(&path, dir.path()).unwrap();
        assert_eq!(
            db.create_child(&parent, &first).unwrap()["status"],
            "interrupted"
        );
        assert_eq!(db.tasks().get_task(child).unwrap().status, "interrupted");
        db.tasks().claim(&parent, None, false).unwrap();
        let rework = ReworkTask {
            request_id: "retry".into(),
            task_id: child.into(),
            instructions: "Try again".into(),
        };
        assert_eq!(
            db.rework_child(&parent, &rework).unwrap()["session_id"],
            receipt["session_id"]
        );
        assert!(db.tasks().claim(child, None, false).is_err());
        let (_, prompt, _, thread) = db
            .tasks()
            .claim(child, Some(&rework.instructions), true)
            .unwrap();
        assert_eq!(prompt, rework.instructions);
        assert!(thread.is_none());
        db.tasks()
            .finish(child, "failed", json!({"error":"CLI failed"}))
            .unwrap();
        assert_eq!(
            db.assignment(&parent, "retry").unwrap()["result"]["error"],
            "CLI failed"
        );
        assert_eq!(
            db.assignment(&parent, "first").unwrap()["status"],
            "interrupted"
        );
    }
}
