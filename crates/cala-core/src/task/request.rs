use anyhow::Result;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use uuid::Uuid;

use super::repository::Repository;
impl Repository<'_> {
    pub fn requests(&self, task: &str) -> Result<Vec<Value>> {
        Self::requests_on(&self.0.lock().unwrap(), task)
    }
    pub(crate) fn requests_on(c: &Connection, task: &str) -> Result<Vec<Value>> {
        Self::pending(c, "task_id=?", [task])
    }

    pub(crate) fn board_requests(
        c: &Connection,
        space: Option<&str>,
        active: bool,
        topics: Option<&str>,
    ) -> Result<Vec<Value>> {
        // Drive the query from the sparse pending index. Do not fetch or
        // decode approvals belonging to archived topics or another space.
        Self::pending(
            c,
            "EXISTS (
            SELECT 1 FROM visible_tasks t
            JOIN topics o ON o.id=t.topic_id
            JOIN space_projects sp ON sp.project_id=o.project_id
            WHERE t.id=r.task_id AND (?1 IS NULL OR sp.space_id=?1)
              AND (NOT ?2 OR o.archived_at IS NULL)
              AND (?3 IS NULL OR o.id IN (SELECT value FROM json_each(?3)))
        )",
            params![space, active, topics],
        )
    }

    fn pending(c: &Connection, filter: &str, args: impl rusqlite::Params) -> Result<Vec<Value>> {
        let mut stmt = c.prepare_cached(&format!(
            "SELECT id,task_id,method,params,status FROM requests r INDEXED BY pending_requests
             WHERE status IN ('pending','answering') AND {filter} ORDER BY rowid"
        ))?;
        let mut rows = stmt.query(args)?;
        let mut result = Vec::new();
        while let Some(row) = rows.next()? {
            let method = row.get_ref(2)?.as_str()?;
            let params = serde_json::from_str(row.get_ref(3)?.as_str()?)?;
            result.push(json!({
                "id": row.get_ref(0)?.as_str()?,
                "task_id": row.get_ref(1)?.as_str()?,
                "status": row.get_ref(4)?.as_str()?,
                "interaction": crate::agents::interaction::view(method, &params),
            }));
        }
        Ok(result)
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
                json!({"id":id,"interaction":crate::agents::interaction::view(method,params)})
                    .to_string()
            ],
        )?;
        tx.commit()?;
        Ok(id)
    }
    pub(crate) fn waiting_state(c: &Connection, task: &str) -> Result<()> {
        c.execute("UPDATE tasks SET status=CASE
            WHEN EXISTS(SELECT 1 FROM requests WHERE task_id=?1 AND status IN ('pending','answering')
                AND (method LIKE '%requestApproval' OR method='mcpServer/elicitation/request')) THEN 'waiting_for_approval'
            WHEN EXISTS(SELECT 1 FROM requests WHERE task_id=?1 AND status IN ('pending','answering')
                AND COALESCE(json_extract(params,'$.isBlocking'),1)!=0) THEN 'needs_input'
            ELSE 'running' END WHERE id=?1 AND status IN ('running','waiting_for_approval','needs_input')",[task])?;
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
    pub fn answered(&self, task: &str, id: &str, reply: Option<&Value>) -> Result<()> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        tx.execute("UPDATE requests SET status='answered' WHERE id=?1 AND task_id=?2 AND status='answering'",params![id,task])?;
        Self::waiting_state(&tx, task)?;
        tx.execute(
            "INSERT INTO events(task_id,kind,payload) VALUES (?1,'request.answered',?2)",
            params![task, json!({"id":id,"reply":reply}).to_string()],
        )?;
        tx.commit()?;
        Ok(())
    }
}
