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
    feishu_account: String,
    feishu_connections: Option<Vec<String>>,
    slack_connections: Option<Vec<String>>,
}

#[derive(serde::Deserialize)]
pub(crate) struct Connections {
    #[serde(default, deserialize_with = "connection_patch")]
    feishu: Option<Option<Vec<String>>>,
    #[serde(default, deserialize_with = "connection_patch")]
    slack: Option<Option<Vec<String>>>,
}

// Absent leaves the selection alone; explicit null enables all connections.
fn connection_patch<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<Vec<String>>>, D::Error> {
    serde::Deserialize::deserialize(deserializer).map(Some)
}

impl Db {
    pub(crate) fn spaces(&self) -> Result<Vec<Space>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id,name,inspiration_id,feishu_account,icon,feishu_connections,slack_connections FROM spaces ORDER BY rowid",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Space {
                id: r.get(0)?,
                name: r.get(1)?,
                icon: r.get(4)?,
                feishu_connections: read_selection(r, 5)?,
                slack_connections: read_selection(r, 6)?,
                inspiration_id: r.get(2)?,
                feishu_account: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub(crate) async fn create_space(
        &self,
        name: &str,
        icon: &str,
        worktrees: &crate::worktree::Worktrees,
    ) -> Result<Space> {
        let id = Uuid::new_v4().to_string();
        let inspiration_id = Uuid::new_v4().to_string();
        let root: String = self.0.lock().unwrap().query_row(
            "SELECT workdir FROM projects WHERE id='inspiration'",
            [],
            |r| r.get(0),
        )?;
        let dir = PathBuf::from(root)
            .with_file_name("spaces")
            .join(&id)
            .join("inspiration");
        std::fs::create_dir_all(&dir)?;
        worktrees.ensure_project(&dir).await?;
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO projects(id,name,workdir,default_worktree) VALUES (?1,'Inspiration',?2,1)",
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
            feishu_account: "default".into(),
            feishu_connections: None,
            slack_connections: None,
        })
    }
    pub(crate) fn update_space(
        &self,
        id: &str,
        name: Option<&str>,
        account: Option<&str>,
        icon: Option<&str>,
        connections: Option<&Connections>,
    ) -> Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let changed=tx.execute("UPDATE spaces SET name=COALESCE(?2,name),feishu_connections=CASE WHEN ?3 IS NOT NULL AND ?3<>feishu_account THEN json_array(?3) ELSE feishu_connections END,feishu_account=COALESCE(?3,feishu_account),icon=COALESCE(?4,icon) WHERE id=?1 AND (?3 IS NULL OR EXISTS(SELECT 1 FROM feishu_accounts WHERE id=?3))",params![id,name,account,icon])?;
        ensure!(changed == 1, "Space not found");
        if let Some(connections) = connections {
            for (selection, sql) in [
                (
                    &connections.feishu,
                    "UPDATE spaces SET feishu_connections=? WHERE id=?",
                ),
                (
                    &connections.slack,
                    "UPDATE spaces SET slack_connections=? WHERE id=?",
                ),
            ] {
                if let Some(selected) = selection {
                    tx.execute(
                        sql,
                        params![
                            selected.as_ref().map(serde_json::to_string).transpose()?,
                            id
                        ],
                    )?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }
    pub(crate) fn topic_agent(&self, topic: &str) -> Result<(String, Option<String>)> {
        Ok(self.0.lock().unwrap().query_row("SELECT p.default_provider,p.default_model FROM topics t JOIN projects p ON p.id=t.project_id WHERE t.id=?", [topic],|r|Ok((r.get(0)?,r.get(1)?)))?)
    }
}

pub(crate) fn read_selection(
    row: &rusqlite::Row<'_>,
    index: usize,
) -> rusqlite::Result<Option<Vec<String>>> {
    row.get::<_, Option<String>>(index)?
        .map(|s| {
            serde_json::from_str(&s).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    index,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })
        })
        .transpose()
}
