use super::repository::Repository;
use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

fn refresh_watch(tx: &Connection, topic: &str) -> Result<()> {
    tx.execute("UPDATE bot_watches SET status=(SELECT status FROM topic_states WHERE id=topic) WHERE topic=?", [topic])?;
    Ok(())
}

impl Repository<'_> {
    pub fn delete_session(&self, id: &str) -> Result<()> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        let task = Self::task_on(&tx, id)?;
        anyhow::ensure!(
            task.orchestration_id.is_none(),
            "Commander and worker sessions cannot be deleted separately"
        );
        anyhow::ensure!(
            task.race_state.is_none()
                && !tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM racers WHERE task=?)",
                    [id],
                    |r| r.get::<_, bool>(0)
                )?,
            "Race entries cannot be deleted separately"
        );
        anyhow::ensure!(
            matches!(
                task.status.as_str(),
                "queued" | "completed" | "failed" | "interrupted"
            ),
            "Stop the session before deleting it"
        );
        super::compact::ensure_idle(&tx, id)?;
        let busy: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM session_switches WHERE task_id=?1 AND state='pending')",
            [id],
            |r| r.get(0),
        )?;
        anyhow::ensure!(!busy, "Agent switch pending");
        let has_children: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM events WHERE task_id=?1 AND kind='session.child'
                AND json_extract(payload,'$.task_id') NOT IN (SELECT task_id FROM session_trash))
             OR EXISTS(SELECT 1 FROM session_forks WHERE parent=?1 AND task NOT IN (SELECT task_id FROM session_trash))",
            [id],
            |r| r.get(0),
        )?;
        anyhow::ensure!(!has_children, "Delete child sessions and forks first");
        // Allow a fresh run without losing the old entry's history.
        let was_entry = tx.execute(
            "UPDATE topics SET entry_task_id=NULL WHERE id=? AND entry_task_id=?",
            params![task.topic_id, id],
        )?;
        tx.execute(
            "INSERT INTO session_trash(task_id,was_entry) VALUES(?,?)",
            params![id, was_entry],
        )?;
        // Restoring history must never restart a turn on a quota reset.
        tx.execute("DELETE FROM quota_wait WHERE task_id=?", [id])?;
        refresh_watch(&tx, &task.topic_id)?;
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn deleted_sessions(c: &Connection, topic: &str) -> Result<Value> {
        let mut q = c.prepare(
            "SELECT t.id,s.id,t.title,d.deleted_at,d.purge_at FROM recoverable_sessions d
            JOIN tasks t ON t.id=d.task_id JOIN sessions s ON s.task_id=t.id
            WHERE t.topic_id=?1 ORDER BY d.deleted_at DESC,t.rowid DESC",
        )?;
        let rows = q.query_map([topic], |row| {
            let deleted_at = row.get::<_, i64>(3)?;
            Ok(
                json!({"id":row.get::<_,String>(0)?, "session_id":row.get::<_,String>(1)?,
                      "title":row.get::<_,String>(2)?, "status":"deleted", "deleted_at":deleted_at,
                      "purge_at":row.get::<_,i64>(4)?}),
            )
        })?;
        Ok(Value::Array(rows.collect::<rusqlite::Result<_>>()?))
    }

    pub(crate) fn restore_session(&self, reference: &str) -> Result<String> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        let (id, topic, was_entry): (String, String, bool) = tx.query_row(
            "SELECT d.task_id,t.topic_id,d.was_entry FROM recoverable_sessions d
             JOIN tasks t ON t.id=d.task_id JOIN sessions s ON s.task_id=d.task_id
             WHERE (s.id=?1 OR s.task_id=?1)",
            [reference],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let parent: Option<String> = tx.query_row(
            "SELECT task_id FROM events WHERE kind='session.child' AND json_extract(payload,'$.task_id')=?1
               AND task_id IN (SELECT task_id FROM session_trash)
             UNION SELECT parent FROM session_forks WHERE task=?1 AND parent IN (SELECT task_id FROM session_trash)",
            [&id], |r| r.get(0)).optional()?;
        if let Some(parent) = parent {
            anyhow::bail!("Restore parent session {parent} first");
        }
        tx.execute("DELETE FROM session_trash WHERE task_id=?", [&id])?;
        crate::api::bot::schedules::restore(&tx, &topic, Some(&id))?;
        if was_entry {
            tx.execute(
                "UPDATE topics SET entry_task_id=? WHERE id=? AND entry_task_id IS NULL",
                params![id, topic],
            )?;
        }
        refresh_watch(&tx, &topic)?;
        tx.commit()?;
        Ok(id)
    }

    // Zero marks an irrevocable purge, including if the policy is extended
    // between two pages or the executor restarts.
    pub(crate) fn purge_trash(&self, reference: Option<&str>) -> Result<usize> {
        let c = self.0.lock().unwrap();
        let Some(reference) = reference else {
            return Ok(c.execute(
                "UPDATE session_trash SET deleted_at=0 WHERE deleted_at>0",
                [],
            )?);
        };
        let id: String = c
            .query_row(
                "SELECT task_id FROM sessions WHERE (id=?1 OR task_id=?1)
            AND task_id IN (SELECT task_id FROM session_trash)",
                [reference],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| anyhow::anyhow!("Session is not in trash"))?;
        let children: bool = c.query_row(
            "SELECT EXISTS(SELECT 1 FROM session_trash d WHERE deleted_at>0 AND task_id IN (
            SELECT payload->>'$.task_id' FROM events WHERE task_id=?1 AND kind='session.child'
            UNION SELECT task FROM session_forks WHERE parent=?1))",
            [&id],
            |r| r.get(0),
        )?;
        anyhow::ensure!(!children, "Purge deleted children and forks first");
        Ok(c.execute(
            "UPDATE session_trash SET deleted_at=0 WHERE task_id=? AND deleted_at>0",
            [id],
        )?)
    }

    // Purge one page of an expired leaf in the same transaction as the expiry check.
    pub(crate) fn purge_expired_session(&self) -> Result<bool> {
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        let Some(id) = tx
            .query_row(
                "SELECT d.task_id FROM session_trash d WHERE d.deleted_at<=unixepoch()-86400*(SELECT trash_days FROM session_retention)
             AND NOT EXISTS(SELECT 1 FROM events WHERE task_id=d.task_id AND kind='session.child')
             AND NOT EXISTS(SELECT 1 FROM session_forks WHERE parent=d.task_id)
             ORDER BY d.deleted_at,d.rowid LIMIT 1",
                [],
                |r| r.get::<_, String>(0),
            )
            .optional()?
        else {
            return Ok(false);
        };
        // Drain the newest page first. Delta frames reference older events.
        // A restart can continue from the remaining rows without a separate cursor.
        let first: Option<i64> = tx
            .query_row(
                "SELECT id FROM events WHERE task_id=? ORDER BY id DESC LIMIT 1 OFFSET 255",
                [&id],
                |r| r.get(0),
            )
            .optional()?;
        tx.execute(
            "DELETE FROM bot_items WHERE id IN
             (SELECT 'session-'||id FROM events WHERE task_id=? AND id>=?)",
            params![id, first.unwrap_or(0)],
        )?;
        if let Some(first) = first {
            tx.execute(
                "UPDATE session_trash SET deleted_at=0 WHERE task_id=? AND deleted_at>0",
                [&id],
            )?;
            tx.execute(
                "DELETE FROM events WHERE task_id=? AND id>=?",
                params![id, first],
            )?;
            tx.commit()?;
            return Ok(true);
        }
        // The parent owns the link. Only the child owns the transcript.
        tx.execute(
            "DELETE FROM events WHERE kind='session.child' AND json_extract(payload,'$.task_id')=?",
            [&id],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO retired_snapshots(tree,repo)
            SELECT e.worktree,p.workdir FROM task_execution e JOIN tasks t ON t.id=e.task_id
            JOIN topics o ON o.id=t.topic_id JOIN projects p ON p.id=o.project_id
            WHERE t.id=? AND e.worktree IS NOT NULL AND o.worktree",
            [&id],
        )?;
        tx.execute("DELETE FROM session_forks WHERE task=?", [&id])?;
        tx.execute("UPDATE bot_items SET task=NULL WHERE task=?", [&id])?;
        for table in [
            "requests",
            "events",
            "session_switches",
            "task_execution",
            "task_accounts",
            "sessions",
        ] {
            tx.execute(&format!("DELETE FROM {table} WHERE task_id=?"), [&id])?;
        }
        tx.execute("DELETE FROM tasks WHERE id=?", [&id])?;
        tx.commit()?;
        Ok(true)
    }
}
