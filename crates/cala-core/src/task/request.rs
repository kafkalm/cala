use anyhow::Result;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use uuid::Uuid;

use super::repository::Repository;
impl Repository<'_> {
    pub fn requests(&self, task: &str) -> Result<Vec<Value>> {
        Self::requests_on(&self.0.lock().unwrap(), Some(task))
    }
    pub(crate) fn requests_on(c: &Connection, task: Option<&str>) -> Result<Vec<Value>> {
        let mut stmt=c.prepare("SELECT id,task_id,method,params,status,response FROM requests WHERE (?1 IS NULL OR task_id=?1) AND status IN ('pending','answering') ORDER BY rowid")?;
        let mut rows=stmt.query_map([task], |r| Ok(json!({"id":r.get::<_,String>(0)?,"task_id":r.get::<_,String>(1)?,"method":r.get::<_,String>(2)?,"params":serde_json::from_str::<Value>(&r.get::<_,String>(3)?).unwrap_or(Value::Null),"status":r.get::<_,String>(4)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        for r in &mut rows {
            r["interaction"] =
                crate::providers::interaction::view(r["method"].as_str().unwrap(), &r["params"]);
        }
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
                json!({"id":id,"method":method,"params":params,"interaction":crate::providers::interaction::view(method,params)}).to_string()
            ],
        )?;
        tx.commit()?;
        Ok(id)
    }
    pub(super) fn waiting_state(c: &Connection, task: &str) -> Result<()> {
        c.execute("UPDATE tasks SET status=CASE WHEN EXISTS(SELECT 1 FROM requests WHERE task_id=?1 AND status IN ('pending','answering') AND method LIKE '%requestApproval') THEN 'waiting_for_approval' WHEN EXISTS(SELECT 1 FROM requests WHERE task_id=?1 AND status IN ('pending','answering') AND COALESCE(json_extract(params,'$.isBlocking'),1)!=0) THEN 'needs_input' ELSE 'running' END WHERE id=?1 AND status IN ('running','waiting_for_approval','needs_input')",[task])?;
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
    pub fn answered(
        &self,
        task: &str,
        id: &str,
        response: &Value,
        reply: Option<&Value>,
    ) -> Result<()> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        tx.execute("UPDATE requests SET status='answered' WHERE id=?1 AND task_id=?2 AND status='answering'",params![id,task])?;
        Self::waiting_state(&tx, task)?;
        tx.execute(
            "INSERT INTO events(task_id,kind,payload) VALUES (?1,'request.answered',?2)",
            params![
                task,
                json!({"id":id,"response":response,"reply":reply}).to_string()
            ],
        )?;
        tx.commit()?;
        Ok(())
    }
}
