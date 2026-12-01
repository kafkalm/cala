use super::{NewTopic, Topic};
use crate::sqlite::Db;
use crate::task::{agent_choice::AgentChoice, handoff::Work, repository::Repository as Tasks};
use anyhow::Result;
use rusqlite::params;
use uuid::Uuid;
pub(crate) struct Repository<'a>(&'a std::sync::Mutex<rusqlite::Connection>);
impl Db {
    pub(crate) fn topics(&self) -> Repository<'_> {
        Repository(&self.0)
    }
}
impl Repository<'_> {
    pub(crate) fn set_archived(
        &self,
        id: &str,
        archived: bool,
    ) -> Result<Option<serde_json::Value>> {
        let c = self.0.lock().unwrap();
        let changed=c.execute("UPDATE topics SET archived_at=CASE WHEN ?2 THEN coalesce(archived_at,CAST(round(unixepoch('subsec')*1000) AS INTEGER)) END WHERE id=?1",params![id,archived])?;
        if changed == 0 {
            return Ok(None);
        }
        Ok(Some(c.query_row("SELECT status, archived_at FROM topic_states WHERE id=?",[id],|r|Ok(serde_json::json!({"id":id,"status":r.get::<_,String>(0)?,"archived_at":r.get::<_,Option<i64>>(1)?})))?))
    }
    pub(crate) fn rename(
        &self,
        project: &str,
        id: &str,
        previous: &str,
        title: &str,
    ) -> Result<bool> {
        Ok(self.0.lock().unwrap().execute(
            "UPDATE topics SET title=?4 WHERE project_id=?1 AND id=?2 AND title=?3",
            params![project, id, previous, title],
        )? == 1)
    }
    #[cfg(test)]
    pub fn topic(&self, project: &str, title: &str) -> Result<Topic> {
        self.draft(&NewTopic {
            project_id: project.into(),
            title: title.into(),
            ..Default::default()
        })
    }
    pub fn draft(&self, input: &NewTopic) -> Result<Topic> {
        Self::insert(&self.0.lock().unwrap(), input)
    }
    fn insert(conn: &rusqlite::Connection, input: &NewTopic) -> Result<Topic> {
        let NewTopic {
            project_id: project,
            title,
            prompt,
            worktree,
            orchestrate,
        } = input;
        let id = Uuid::new_v4().to_string();
        let worktree = conn.query_row(
            "SELECT COALESCE(?2,default_worktree) FROM projects WHERE id=?1",
            params![project, worktree],
            |r| r.get::<_, bool>(0),
        )?;
        conn.execute("INSERT INTO topics(id,project_id,title,prompt,worktree,orchestrate) VALUES(?,?,?,?,?,?)",params![id,project,title,prompt,worktree,orchestrate])?;
        Ok(Topic {
            id,
            project_id: project.clone(),
            title: title.clone(),
            prompt: prompt.clone(),
            worktree,
            orchestrate: *orchestrate,
            status: "working".into(),
            archived_at: None,
            entry_task_id: None,
        })
    }
}

impl Repository<'_> {
    pub fn worktree(
        &self,
        topic: &str,
        legacy: Option<bool>,
        data: &std::path::Path,
    ) -> Result<Option<std::path::PathBuf>> {
        let enabled: bool = self.0.lock().unwrap().query_row(
            "SELECT worktree FROM topics WHERE id=?",
            [topic],
            |r| r.get(0),
        )?;
        anyhow::ensure!(
            legacy.is_none_or(|v| v == enabled),
            "Configure worktree on the Topic"
        );
        Ok(enabled.then(|| data.join("worktrees").join(topic)))
    }

    // Allocate the entry Task and its Session exactly once, including its commander role.
    pub fn entry(
        &self,
        id: &str,
        worker: &crate::task::agent_choice::AgentChoice,
        data: &std::path::Path,
    ) -> Result<crate::task::Task> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let task = Self::entry_on(&tx, id, worker, data)?;
        tx.commit()?;
        Ok(task)
    }

    // A committed running Task is picked up by normal crash recovery even if
    // the process exits before its first CLI message.
    pub fn start(
        &self,
        input: &NewTopic,
        worker: &AgentChoice,
        data: &std::path::Path,
        key: Option<&str>,
    ) -> Result<(String, serde_json::Value, Work)> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let result = Self::start_on(&tx, input, worker, data)?;
        if let Some(key) = key {
            tx.execute(
                "UPDATE peer_operations SET status=200,result=? WHERE id=?",
                params![serde_json::to_vec(&result.1)?, key],
            )?;
        }
        tx.commit()?;
        Ok(result)
    }

    pub(crate) fn start_on(
        tx: &rusqlite::Transaction<'_>,
        input: &NewTopic,
        worker: &AgentChoice,
        data: &std::path::Path,
    ) -> Result<(String, serde_json::Value, Work)> {
        let mut topic = Self::insert(tx, input)?;
        let mut task = Self::entry_on(tx, &topic.id, worker, data)?;
        let work = Tasks::claim_on(tx, &task.id, None, false)?;
        task.status = "running".into();
        topic.entry_task_id = Some(task.id.clone());
        let response = serde_json::json!({"topic":topic,"task":task});
        Ok((task.id, response, work))
    }

    fn entry_on(
        tx: &rusqlite::Transaction<'_>,
        id: &str,
        worker: &AgentChoice,
        data: &std::path::Path,
    ) -> Result<crate::task::Task> {
        let (topic, default, commander) = tx.query_row(
            "SELECT t.id,t.project_id,t.title,t.prompt,t.worktree,t.orchestrate,t.entry_task_id,
                    p.default_provider,o.provider,o.model,p.default_model,st.status,st.archived_at
             FROM topics t JOIN topic_states st ON st.id=t.id JOIN projects p ON p.id=t.project_id
             LEFT JOIN project_orchestrators o ON o.project_id=p.id WHERE t.id=?",
            [id],
            |r| {
                let topic = Topic {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    title: r.get(2)?,
                    prompt: r.get(3)?,
                    worktree: r.get(4)?,
                    orchestrate: r.get(5)?,
                    entry_task_id: r.get(6)?,
                    status: r.get(11)?,
                    archived_at: r.get(12)?,
                };
                let provider: Option<String> = r.get(8)?;
                let model = r.get(9)?;
                Ok((
                    topic,
                    (r.get(7)?, r.get(10)?),
                    provider.map(|provider| crate::project::Orchestrator {
                        agent: provider,
                        model,
                    }),
                ))
            },
        )?;
        if let Some(task) = topic.entry_task_id {
            return Tasks::task_on(tx, &task);
        }
        let path = topic.worktree.then(|| data.join("worktrees").join(id));
        let worker = worker.spec(
            &default,
            id,
            &topic.title,
            topic.prompt.as_deref().unwrap_or(&topic.title),
            path.as_deref(),
        )?;
        let task = if topic.orchestrate {
            let commander = commander.ok_or_else(|| {
                anyhow::anyhow!("Configure a Project orchestrator before running this Topic")
            })?;
            let provider = crate::agents::AgentKind::parse(&commander.agent)?;
            let root = crate::task::repository::NewTask {
                agent: provider.name(),
                model: commander.model.as_deref(),
                access: provider.default_mode(),
                reviewer: "user",
                account: None,
                provider_id: None,
                ..worker
            };
            let task = root.insert(tx)?;
            tx.execute(
                "INSERT INTO orchestration_roots(task_id,provider,model,autonomy,reviewer,account,connection_id) VALUES(?,?,?,?,?,?,?)",
                params![task, worker.agent, worker.model, worker.access,worker.reviewer,worker.account,worker.resolve_connection(tx)?],
            )?;
            task
        } else {
            worker.insert(tx)?
        };
        tx.execute(
            "UPDATE topics SET entry_task_id=? WHERE id=?",
            params![task, id],
        )?;
        Tasks::task_on(tx, &task)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topic_status_follows_tasks_and_archiving_survives_restart() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("db");
        let db = Db::open(&path, dir.path())?;
        let topic = db.topics().topic("inspiration", "Status")?;
        let status = || -> Result<String> {
            Ok(db.snapshot()?["topics"][0]["status"]
                .as_str()
                .unwrap()
                .to_owned())
        };
        assert_eq!(topic.status, status()?);
        let a = db.tasks().task(&topic.id, "A", "a", "ask_for_approval")?;
        let b = db.tasks().task(&topic.id, "B", "b", "ask_for_approval")?;
        let set = |id: &str, st: &str| {
            db.0.lock()
                .unwrap()
                .execute("UPDATE tasks SET status=? WHERE id=?", params![st, id])
        };
        set(&a.id, "completed")?;
        assert_eq!(status()?, "working");
        for s in [
            "waiting_for_approval",
            "needs_input",
            "interrupted",
            "failed",
        ] {
            set(&b.id, s)?;
            assert_eq!(status()?, "needs_you");
        }
        set(&b.id, "completed")?;
        assert_eq!(status()?, "done");
        let archived = db.topics().set_archived(&topic.id, true)?.unwrap();
        assert_eq!(archived["status"], "archived");
        assert!(archived["archived_at"].is_i64());
        assert_eq!(
            db.topics().set_archived(&topic.id, true)?.unwrap(),
            archived
        );
        let reopened = Db::open(&path, dir.path())?;
        assert_eq!(
            reopened.space_snapshot(Some("personal"))?["topics"][0]["archived_at"],
            archived["archived_at"]
        );
        set(&b.id, "running")?;
        assert_eq!(status()?, "archived");
        let restored = reopened.topics().set_archived(&topic.id, false)?.unwrap();
        assert_eq!(restored["status"], "working");
        assert!(restored["archived_at"].is_null());
        Ok(())
    }
}
