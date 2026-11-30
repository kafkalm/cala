// Phase transitions commit with the task's terminal event. A queued dispatch is
// consumed in the same transaction that claims the next turn.
use crate::{commands, sqlite::Db, App};
use anyhow::{ensure, Result};
use rusqlite::{params, OptionalExtension, Transaction};
use serde_json::{json, Value};
use std::sync::Arc;

const SELECT:&str="SELECT o.id,o.topic_id,o.phase,o.commander,o.worker,o.result,c.status,w.status FROM orchestrations o JOIN tasks c ON c.id=o.commander JOIN tasks w ON w.id=o.worker";
fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    let phase: String = r.get(2)?;
    let commander: String = r.get(3)?;
    let worker: String = r.get(4)?;
    let active = match phase.as_str() {
        "planning" | "reviewing" => Some(&commander),
        "executing" => Some(&worker),
        _ => None,
    };
    Ok(
        json!({"id":r.get::<_,String>(0)?,"topic_id":r.get::<_,String>(1)?,"phase":phase,"commander_task_id":commander,"worker_task_id":worker,"active_task_id":active,"result":r.get::<_,Option<String>>(5)?,"commander_status":r.get::<_,String>(6)?,"worker_status":r.get::<_,String>(7)?}),
    )
}
impl Db {
    pub(crate) fn start_queued_orchestration(&self, worker: &str) -> Result<bool> {
        let started=self.0.lock().unwrap().execute("UPDATE orchestrations SET phase='planning', dispatch=1 WHERE worker=? AND phase='queued'",[worker])?==1;
        if started {
            self.1.notify_one();
        }
        Ok(started)
    }
    pub(crate) fn orchestration(&self, id: &str) -> Result<Value> {
        if let Some(root) = self.root_flow(id)? {
            return Ok(root);
        }
        Ok(self
            .0
            .lock()
            .unwrap()
            .query_row(&format!("{SELECT} WHERE o.id=?"), [id], row)?)
    }
    pub(crate) fn orchestrations(&self, topic: &str) -> Result<Vec<Value>> {
        let c = self.0.lock().unwrap();
        let mut stmt = c.prepare(&format!("{SELECT} WHERE o.topic_id=? ORDER BY o.rowid"))?;
        let rows = stmt.query_map([topic], row)?;
        let mut flows = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut roots=c.prepare("SELECT r.task_id FROM orchestration_roots r JOIN tasks t ON t.id=r.task_id WHERE topic_id=? ORDER BY t.rowid")?;
        for id in roots.query_map([topic], |r| r.get::<_, String>(0))? {
            flows.push(crate::delegation::flow(&c, &id?)?);
        }
        Ok(flows)
    }
    fn pending_dispatches(&self) -> Result<Vec<(String, Option<String>)>> {
        let c = self.0.lock().unwrap();
        let mut stmt=c.prepare("SELECT CASE WHEN phase='executing' THEN worker ELSE commander END,review_prompt FROM orchestrations WHERE dispatch=1 UNION ALL SELECT task_id,CASE WHEN rework THEN instructions END FROM delegations WHERE state='pending'")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

pub(crate) fn claim(tx: &Transaction<'_>, task: &str, dispatch: bool) -> Result<()> {
    if dispatch
        && tx.execute(
            "UPDATE delegations SET state='running' WHERE task_id=? AND state='pending'",
            [task],
        )? == 1
    {
        return Ok(());
    }
    if !dispatch {
        let pending:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM delegations WHERE task_id=? AND state IN ('pending','running'))",[task],|r|r.get(0))?;
        ensure!(!pending, "Task turn already scheduled");
    }
    if dispatch {
        ensure!(tx.execute("UPDATE orchestrations SET dispatch=0 WHERE dispatch=1 AND (CASE WHEN phase='executing' THEN worker ELSE commander END)=?",[task])?==1,"Dispatch already claimed");
    } else {
        let managed:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM orchestrations WHERE (worker=?1 OR commander=?1) AND phase IN ('queued','planning','executing','reviewing'))",[task],|r|r.get(0))?;
        ensure!(!managed, "This turn is scheduled by its orchestration");
    }
    Ok(())
}

pub(crate) fn advance(
    tx: &Transaction<'_>,
    task: &str,
    status: &str,
    payload: &Value,
) -> Result<bool> {
    let state:Option<(String,String,String)>=tx.query_row("SELECT id,phase,worker FROM orchestrations WHERE dispatch=0 AND ((commander=?1 AND phase IN ('planning','reviewing')) OR (worker=?1 AND phase='executing'))",[task],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
    let Some((id, phase, worker)) = state else {
        return Ok(false);
    };
    let summary = payload["summary"].as_str().unwrap_or("").trim();
    let mut review = None;
    let mut dispatch = false;
    let (next, result) = match (status, phase.as_str()) {
        ("completed", "planning") if summary.is_empty() => {
            ("failed", Some("Commander returned no instructions"))
        }
        ("completed", "planning") => {
            tx.execute("UPDATE tasks SET prompt=prompt || char(10,10) || 'Commander instructions:' || char(10) || ?2 WHERE id=?1",params![worker,summary])?;
            dispatch = true;
            ("executing", None)
        }
        ("completed", "executing") => {
            review=Some(format!("Review the worker's result against the original goal. Inspect the working directory if needed and provide your final assessment.\n\nWorker report:\n{summary}"));
            dispatch = true;
            ("reviewing", None)
        }
        ("completed", "reviewing") => ("completed", Some(summary)),
        _ => (
            status,
            payload["error"]
                .as_str()
                .or(payload["turn"]["error"]["message"].as_str())
                .or(Some(status)),
        ),
    };
    tx.execute(
        "UPDATE orchestrations SET phase=?2,dispatch=?3,review_prompt=?4,result=?5 WHERE id=?1",
        params![id, next, dispatch, review, result],
    )?;
    Ok(dispatch)
}

pub(crate) async fn run(app: Arc<App>) {
    let mut shutdown = app.shutdown.subscribe();
    loop {
        if *shutdown.borrow() {
            return;
        }
        if let Err(err) = commands::resume_reset_accounts(&app) {
            eprintln!("Reading quota waits: {err}");
        }
        let next_reset = app
            .db
            .0
            .lock()
            .unwrap()
            .query_row(
                "SELECT MIN(resets_at)-unixepoch() FROM quota_wait",
                [],
                |r| r.get::<_, Option<i64>>(0),
            )
            .ok()
            .flatten();
        let mut retry = false;
        match app.db.pending_dispatches() {
            Ok(pending) => {
                for (task, prompt) in pending {
                    if let Err(error) = commands::launch_turn(app.clone(), task, prompt, true) {
                        eprintln!("Orchestration dispatch: {error:?}");
                        retry = true;
                    }
                }
            }
            Err(error) => {
                eprintln!("Reading orchestration queue: {error}");
                retry = true;
            }
        }
        tokio::select! {
            _=shutdown.wait_for(|v|*v)=>return,
            _=app.db.1.notified()=>{},
            _=tokio::time::sleep(std::time::Duration::from_secs(if retry {1} else {next_reset.unwrap_or(1).max(1) as u64})),if retry || next_reset.is_some()=>{},
        }
    }
}
