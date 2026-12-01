mod migrations;
#[cfg(test)]
mod tests;

use anyhow::Result;
use rusqlite::Connection;
use std::{path::Path, sync::Mutex};

pub struct Db(
    pub Mutex<Connection>,
    pub(crate) tokio::sync::Notify,
    pub(crate) Mutex<crate::queries::cards::CardCache>,
);

impl Db {
    pub fn open(path: &Path, inspiration: &Path) -> Result<Self> {
        let mut conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL;")?;
        migrations::run(&mut conn, inspiration)?;
        Ok(Self(
            Mutex::new(conn),
            tokio::sync::Notify::new(),
            Mutex::default(),
        ))
    }
}
