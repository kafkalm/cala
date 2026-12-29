// Phase transitions commit with the task's terminal event. A queued dispatch is
// consumed in the same transaction that claims the next turn.
use crate::{commands, sqlite::Db, App};
use anyhow::{ensure, Context, Result};
use rusqlite::Transaction;
use serde_json::Value;
use std::sync::Arc;

impl Db {
    pub(crate) fn orchestration(&self, id: &str) -> Result<Value> {
        self.root_flow(id)?.context("Orchestration not found")
    }
    pub(crate) fn orchestrations(&self, topic: &str) -> Result<Vec<Value>> {
        let c = self.0.lock().unwrap();
        let mut flows = Vec::new();
        let mut roots=c.prepare("SELECT r.task_id FROM orchestration_roots r JOIN tasks t ON t.id=r.task_id WHERE topic_id=? ORDER BY t.rowid")?;
        for id in roots.query_map([topic], |r| r.get::<_, String>(0))? {
            flows.push(crate::delegation::flow(&c, &id?)?);
        }
        Ok(flows)
    }
    fn pending_dispatches(&self) -> Result<Vec<(String, Option<String>)>> {
        let c = self.0.lock().unwrap();
        let mut stmt=c.prepare("SELECT task_id,CASE WHEN rework THEN instructions END FROM delegations WHERE state='pending'")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

pub(crate) fn claim(tx: &Transaction<'_>, task: &str, dispatch: bool) -> Result<()> {
    if dispatch {
        ensure!(
            tx.execute(
                "UPDATE delegations SET state='running' WHERE task_id=? AND state='pending'",
                [task]
            )? == 1,
            "Dispatch already claimed"
        );
    } else {
        let pending:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM delegations WHERE task_id=? AND state IN ('pending','running'))",[task],|r|r.get(0))?;
        ensure!(!pending, "Task turn already scheduled");
    }
    Ok(())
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
        if let Err(error) = crate::api::races::acceptance::schedule(&app) {
            eprintln!("Race checks: {error}");
        }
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
