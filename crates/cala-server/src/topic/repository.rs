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
    pub fn topic(&self, project: &str, title: &str) -> Result<Topic> {
        let id = Uuid::new_v4().to_string();
        self.0.lock().unwrap().execute(
            "INSERT INTO topics VALUES (?1,?2,?3)",
            params![id, project, title],
        )?;
        Ok(Topic {
            id,
            project_id: project.into(),
            title: title.into(),
        })
    }
}
