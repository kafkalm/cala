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
        self.in_space("personal", name, workdir)
    }
    pub fn in_space(&self, space: &str, name: &str, workdir: &Path) -> Result<Project> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let id = Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO projects VALUES (?1,?2,?3)",
            params![id, name, workdir.to_string_lossy()],
        )?;
        tx.execute(
            "INSERT INTO space_projects VALUES (?1,?2)",
            params![id, space],
        )?;
        tx.commit()?;
        Ok(Project {
            id,
            name: name.into(),
            workdir: workdir.into(),
        })
    }
}
