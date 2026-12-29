use super::{repository::Repository, Task};
use anyhow::{ensure, Result};
use rusqlite::{params, Connection, OptionalExtension};

// Resolved once, before the checkout is copied. Every contestant shares this boundary.
pub(crate) struct Fork {
    pub source: Task,
    cutoff: i64,
    captured_at: i64,
    native: Option<(String, String)>,
}

impl Fork {
    pub fn capture(
        c: &Connection,
        topic: &str,
        parent: &str,
        selected: Option<i64>,
        caller: Option<&str>,
    ) -> Result<Self> {
        let source = Repository::task_on(c, parent)?;
        ensure!(
            source.topic_id == topic,
            "Fork source belongs to another Topic"
        );
        ensure!(
            source.race_state.as_deref() != Some("inactive"),
            "Inactive race entry"
        );
        // The history may end well before the checkout we are about to copy.
        let captured_at: i64 = c.query_row(
            "SELECT coalesce(max(id),0) FROM events WHERE task_id=?",
            [parent],
            |r| r.get(0),
        )?;
        let live = selected.is_none() && source.status == "running" && caller == Some(parent);
        let cutoff = if let Some(id) = selected {
            let completed: bool = c.query_row(
                "SELECT EXISTS(SELECT 1 FROM events WHERE id=? AND task_id=? AND kind='completed')",
                params![id, parent],
                |r| r.get(0),
            )?;
            ensure!(completed, "Choose a completed turn from the fork source");
            id
        } else if live {
            captured_at
        } else {
            source
                .completed_event
                .ok_or_else(|| anyhow::anyhow!("Finish the source turn before forking"))?
        };
        let native = if !live && source.session.agent == "codex" {
            c.query_row(
                "SELECT payload->>'$.thread_id',payload->>'$.turn_id' FROM events
                 WHERE task_id=? AND kind='turn.started' AND id<? ORDER BY id DESC LIMIT 1",
                params![parent, cutoff],
                |r| {
                    Ok((
                        r.get::<_, Option<String>>(0)?,
                        r.get::<_, Option<String>>(1)?,
                    ))
                },
            )
            .optional()?
            .and_then(|(thread, turn)| thread.zip(turn))
            .filter(|(thread, _)| Some(thread) == source.session.native_session_id.as_ref())
        } else {
            None
        };
        Ok(Self {
            source,
            cutoff,
            captured_at,
            native,
        })
    }
    pub fn save(&self, c: &Connection, task: &str, base: &str) -> Result<()> {
        let parent = &self.source.id;
        let changed: bool = c.query_row(
            "SELECT EXISTS(SELECT 1 FROM session_trash WHERE task_id=?1)
             OR EXISTS(SELECT 1 FROM events WHERE task_id=?1 AND id>?2
             AND kind IN ('started','session.agent_switched','session.cleared','completed','message.steered'))",
            params![parent, self.captured_at],
            |r| r.get(0),
        )?;
        ensure!(
            !changed,
            "Source changed while preparing the fork. Try again."
        );
        let (thread, turn) = self.native.as_ref().map(|(a, b)| (a, b)).unzip();
        c.execute(
            "INSERT INTO session_forks(task,parent,cutoff,base,thread,turn,account)
             VALUES(?,?,?,?,?,?,?)",
            params![
                task,
                parent,
                self.cutoff,
                base,
                thread,
                turn,
                self.source.session.account
            ],
        )?;
        Ok(())
    }
}

impl Repository<'_> {
    pub fn external_fork(&self, id: &str, account: &str) -> Result<Option<(String, String)>> {
        let row:Option<(String,String,String)>=self.0.lock().unwrap().query_row(
           "SELECT payload->>'$.thread',payload->>'$.turn',payload->>'$.account' FROM events
            WHERE task_id=?1 AND kind='session.fork_source' AND NOT EXISTS(
             SELECT 1 FROM events WHERE task_id=?1 AND kind IN ('session.ready','session.cleared','session.agent_switched'))",
            [id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
        let Some((thread, turn, owner)) = row else {
            return Ok(None);
        };
        ensure!(owner == account, "The source account changed");
        Ok(Some((thread, turn)))
    }
    pub fn codex_fork(&self, id: &str, account: &str) -> Result<Option<(String, String)>> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .query_row(
                "SELECT thread,turn FROM session_forks WHERE task=?1 AND account=?2
             AND thread IS NOT NULL AND NOT EXISTS(
                SELECT 1 FROM events WHERE task_id=?1 AND kind IN ('session.agent_switched','session.cleared')
             )",
                params![id, account],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }
}
