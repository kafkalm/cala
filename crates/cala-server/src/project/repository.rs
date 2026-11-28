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
    pub fn project(&self, name: &str, workdir: &Path) -> Result<Project> {
        let id = Uuid::new_v4().to_string();
        self.0.lock().unwrap().execute(
            "INSERT INTO projects VALUES (?1,?2,?3)",
            params![id, name, workdir.to_string_lossy()],
        )?;
        Ok(Project {
            id,
            name: name.into(),
            workdir: workdir.into(),
        })
    }
}
