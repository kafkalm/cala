use super::Project;
use crate::sqlite::Db;
use anyhow::Result;
use rusqlite::params;
use std::path::Path;
use uuid::Uuid;
pub(crate) struct Repository<'a>(&'a std::sync::Mutex<rusqlite::Connection>);
impl Db {
    pub(crate) fn projects(&self) -> Repository<'_> {
        Repository(&self.0)
    }
}
impl Repository<'_> {
    #[cfg(test)]
    pub fn project(&self, name: &str, workdir: &Path) -> Result<Project> {
        self.in_space("personal", name, workdir, "codex", None, false, None)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn in_space(
        &self,
        space: &str,
        name: &str,
        workdir: &Path,
        provider: &str,
        model: Option<&str>,
        worktree: bool,
        connection: Option<&str>,
    ) -> Result<Project> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        if let Some(connection) = connection {
            crate::model_providers::validate(&tx, connection, provider)?;
        }
        let id = Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO projects(id,name,workdir,default_provider,default_model,default_worktree,default_connection_id) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![id, name, workdir.to_string_lossy(), provider, model, worktree,connection],
        )?;
        tx.execute(
            "INSERT INTO space_projects VALUES (?1,?2)",
            params![id, space],
        )?;
        let default_provider_id = tx.query_row(
            "SELECT provider_id FROM project_provider WHERE id=?",
            [&id],
            |r| r.get(0),
        )?;
        tx.commit()?;
        Ok(Project {
            id,
            name: name.into(),
            workdir: workdir.into(),
            default_agent: provider.into(),
            default_model: model.map(str::to_owned),
            default_provider_id,
            default_worktree: worktree,
        })
    }
}

impl Repository<'_> {
    pub fn orchestrator(&self, project: &str) -> Result<Option<super::Orchestrator>> {
        Ok(self.0.lock().unwrap().query_row(
            "SELECT o.provider,o.model FROM projects p LEFT JOIN project_orchestrators o ON o.project_id=p.id WHERE p.id=?",
            [project],read_orchestrator)?)
    }
    pub fn topic_orchestrator(&self, topic: &str) -> Result<Option<super::Orchestrator>> {
        Ok(self.0.lock().unwrap().query_row(
            "SELECT o.provider,o.model FROM topics t LEFT JOIN project_orchestrators o ON o.project_id=t.project_id WHERE t.id=?",
            [topic],read_orchestrator)?)
    }
    pub fn set_orchestrator(
        &self,
        project: &str,
        config: Option<&super::Orchestrator>,
    ) -> Result<()> {
        let c = self.0.lock().unwrap();
        if let Some(config) = config {
            c.execute("INSERT INTO project_orchestrators(project_id,provider,model) VALUES (?1,?2,?3) ON CONFLICT(project_id) DO UPDATE SET provider=excluded.provider,model=excluded.model",params![project,config.agent,config.model])?;
        } else {
            c.query_row("SELECT id FROM projects WHERE id=?", [project], |_| Ok(()))?;
            c.execute(
                "DELETE FROM project_orchestrators WHERE project_id=?",
                [project],
            )?;
        }
        Ok(())
    }
}
fn read_orchestrator(row: &rusqlite::Row<'_>) -> rusqlite::Result<Option<super::Orchestrator>> {
    let provider: Option<String> = row.get(0)?;
    let model = row.get(1)?;
    Ok(provider.map(|provider| super::Orchestrator {
        agent: provider,
        model,
    }))
}
