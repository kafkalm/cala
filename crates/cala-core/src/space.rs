use crate::sqlite::Db;
use anyhow::{ensure, Result};
use rusqlite::params;
use serde::Serialize;
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Serialize)]
pub(crate) struct Space {
    id: String,
    name: String,
    icon: String,
    inspiration_id: String,
    default_provider: String,
    feishu_account: String,
}

impl Db {
    pub(crate) fn spaces(&self) -> Result<Vec<Space>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT id,name,inspiration_id,default_provider,feishu_account,icon FROM spaces ORDER BY rowid")?;
        let rows = stmt.query_map([], |r| {
            Ok(Space {
                id: r.get(0)?,
                name: r.get(1)?,
                icon: r.get(5)?,
                inspiration_id: r.get(2)?,
                default_provider: r.get(3)?,
                feishu_account: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub(crate) fn create_space(&self, name: &str, icon: &str) -> Result<Space> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let id = Uuid::new_v4().to_string();
        let inspiration_id = Uuid::new_v4().to_string();
        let root: String = tx.query_row(
            "SELECT workdir FROM projects WHERE id='inspiration'",
            [],
            |r| r.get(0),
        )?;
        let dir = PathBuf::from(root)
            .with_file_name("spaces")
            .join(&id)
            .join("inspiration");
        std::fs::create_dir_all(&dir)?;
        tx.execute(
            "INSERT INTO projects VALUES (?1,'Inspiration',?2)",
            params![inspiration_id, dir.to_string_lossy()],
        )?;
        tx.execute(
            "INSERT INTO spaces(id,name,inspiration_id,icon) VALUES (?1,?2,?3,?4)",
            params![id, name, inspiration_id, icon],
        )?;
        tx.execute(
            "INSERT INTO space_projects VALUES (?1,?2)",
            params![inspiration_id, id],
        )?;
        tx.commit()?;
        Ok(Space {
            id,
            name: name.into(),
            icon: icon.into(),
            inspiration_id,
            default_provider: "codex".into(),
            feishu_account: "default".into(),
        })
    }
    pub(crate) fn update_space(
        &self,
        id: &str,
        name: Option<&str>,
        provider: Option<&str>,
        account: Option<&str>,
        icon: Option<&str>,
    ) -> Result<()> {
        let changed=self.0.lock().unwrap().execute("UPDATE spaces SET name=COALESCE(?2,name),default_provider=COALESCE(?3,default_provider),feishu_account=COALESCE(?4,feishu_account),icon=COALESCE(?5,icon) WHERE id=?1 AND (?4 IS NULL OR EXISTS(SELECT 1 FROM feishu_accounts WHERE id=?4))",params![id,name,provider,account,icon])?;
        ensure!(changed == 1, "Space not found");
        Ok(())
    }
    pub(crate) fn topic_provider(&self, topic: &str) -> Result<String> {
        Ok(self.0.lock().unwrap().query_row("SELECT s.default_provider FROM topics t JOIN space_projects sp ON sp.project_id=t.project_id JOIN spaces s ON s.id=sp.space_id WHERE t.id=?", [topic],|r|r.get(0))?)
    }
}
