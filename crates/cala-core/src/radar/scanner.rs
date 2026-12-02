use super::{collect, App};
use anyhow::Result;
use reqwest::Client;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, num::NonZeroU16, sync::Arc, time::Duration};
use tokio::task::{Id, JoinSet};

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Scanner {
    Feishu,
    Gmail,
    Imap,
    X,
    Reddit,
    Github,
}

impl Scanner {
    pub(crate) const ALL: [Self; 6] = [
        Self::Feishu,
        Self::Gmail,
        Self::Imap,
        Self::X,
        Self::Reddit,
        Self::Github,
    ];

    pub(super) fn source_kind(self) -> &'static str {
        match self {
            Self::Feishu => "feishu",
            Self::Gmail => "gmail",
            Self::Imap => "email",
            Self::X => "x",
            Self::Reddit => "reddit",
            Self::Github => "github",
        }
    }

    pub(crate) fn concurrency(self, db: &Connection) -> Result<u16> {
        Ok(db
            .query_row(
                "SELECT concurrency FROM radar_scanners WHERE channel=?",
                [self.source_kind()],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(2))
    }

    pub(crate) fn configure(self, db: &Connection, limit: NonZeroU16) -> Result<()> {
        db.execute("INSERT INTO radar_scanners(channel,concurrency) VALUES (?,?) ON CONFLICT(channel) DO UPDATE SET concurrency=excluded.concurrency", params![self.source_kind(),limit.get()])?;
        Ok(())
    }

    async fn run(self, app: Arc<App>, client: Client) {
        let mut workers = JoinSet::new();
        let mut active = HashMap::<Id, String>::new();
        loop {
            let due = {
                let db = app.db.0.lock().unwrap();
                self.concurrency(&db).and_then(|limit| {
                    let capacity = usize::from(limit).saturating_sub(active.len());
                    if capacity == 0 {
                        return Ok(Vec::new());
                    }
                    let busy: Vec<_> = active.values().collect();
                    collect::due(&db, self, &busy, capacity)
                })
            };
            match due {
                Ok(sources) => {
                    for source in sources {
                        let id = source.id.clone();
                        let app = app.clone();
                        let client = client.clone();
                        let worker = workers
                            .spawn(async move { collect::scan(self, &app, &client, source).await });
                        active.insert(worker.id(), id);
                    }
                }
                Err(error) => eprintln!("Radar {self:?} scheduler: {error}"),
            }
            tokio::select! {
                Some(done) = workers.join_next_with_id(), if !workers.is_empty() => {
                    let (id,result) = match done {
                        Ok((id,r)) => (id,r),
                        Err(error) => (error.id(),Err(error.into())),
                    };
                    let source = active.remove(&id);
                    if let Err(error)=result { eprintln!("Radar {self:?} source {source:?}: {error}"); }
                }
                _ = tokio::time::sleep(Duration::from_secs(2)) => {}
            }
        }
    }
}

pub(super) async fn run(app: Arc<App>, client: Client) {
    let mut scanners = JoinSet::new();
    for channel in Scanner::ALL {
        scanners.spawn(channel.run(app.clone(), client.clone()));
    }
    while let Some(result) = scanners.join_next().await {
        if let Err(error) = result {
            eprintln!("Radar scanner stopped: {error}");
        }
    }
}
