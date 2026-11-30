use super::Topic;
use crate::sqlite::Db;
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
        self.create(project, title, None, None, false)
    }
    pub fn create(
        &self,
        project: &str,
        title: &str,
        prompt: Option<&str>,
        worktree: Option<bool>,
        orchestrate: bool,
    ) -> Result<Topic> {
        let id = Uuid::new_v4().to_string();
        let conn = self.0.lock().unwrap();
        let worktree = conn.query_row(
            "SELECT COALESCE(?2,default_worktree) FROM projects WHERE id=?1",
            params![project, worktree],
            |r| r.get::<_, bool>(0),
        )?;
        conn.execute("INSERT INTO topics(id,project_id,title,prompt,worktree,orchestrate) VALUES(?,?,?,?,?,?)",params![id,project,title,prompt,worktree,orchestrate])?;
        Ok(Topic {
            id,
            project_id: project.into(),
            title: title.into(),
            prompt: prompt.map(str::to_owned),
            worktree,
            orchestrate,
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
        use crate::task::repository::Repository as Tasks;
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let (topic, default, commander) = tx.query_row(
            "SELECT t.id,t.project_id,t.title,t.prompt,t.worktree,t.orchestrate,t.entry_task_id,
                    p.default_provider,o.provider,o.model
             FROM topics t JOIN projects p ON p.id=t.project_id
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
                };
                let provider: Option<String> = r.get(8)?;
                let model = r.get(9)?;
                Ok((
                    topic,
                    r.get::<_, String>(7)?,
                    provider.map(|provider| crate::project::Orchestrator { provider, model }),
                ))
            },
        )?;
        if let Some(task) = topic.entry_task_id {
            return Tasks::task_on(&tx, &task);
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
            let provider = crate::providers::Provider::parse(&commander.provider)?;
            let root = crate::task::repository::NewTask {
                provider: provider.name(),
                model: commander.model.as_deref(),
                autonomy: provider.default_mode(),
                ..worker
            };
            let task = root.insert(&tx)?;
            tx.execute(
                "INSERT INTO orchestration_roots VALUES(?,?,?,?)",
                params![task, worker.provider, worker.model, worker.autonomy],
            )?;
            task
        } else {
            worker.insert(&tx)?
        };
        tx.execute(
            "UPDATE topics SET entry_task_id=? WHERE id=?",
            params![task, id],
        )?;
        let result = Tasks::task_on(&tx, &task)?;
        tx.commit()?;
        Ok(result)
    }
}
