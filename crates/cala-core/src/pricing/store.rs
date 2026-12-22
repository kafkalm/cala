//! Keep changes only. Connection IDs outlive their credentials in historical events.
use super::{Catalog, Plan, Rates, SOURCES};
use crate::sqlite::Db;
use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use std::{collections::HashMap, fs, path::Path};

pub(crate) fn init(tx: &Transaction<'_>, path: &Path) -> Result<()> {
    tx.execute_batch("
        CREATE TABLE IF NOT EXISTS price_history (
            source TEXT NOT NULL, model TEXT NOT NULL, since_ms INTEGER NOT NULL, plan TEXT NOT NULL,
            PRIMARY KEY(source,model,since_ms)) WITHOUT ROWID;
        CREATE TABLE IF NOT EXISTS price_sources (
            id TEXT PRIMARY KEY, adapter TEXT NOT NULL, checked_ms INTEGER NOT NULL DEFAULT 0);
        CREATE TRIGGER IF NOT EXISTS retain_price_source AFTER INSERT ON model_connections
        WHEN NEW.base_url != '' BEGIN
          INSERT OR IGNORE INTO price_sources(id,adapter) VALUES(NEW.id,NEW.adapter);
        END;
        CREATE TRIGGER IF NOT EXISTS retire_gateway_prices AFTER UPDATE OF base_url ON model_connections
        WHEN NEW.base_url != OLD.base_url BEGIN
          INSERT INTO price_history(source,model,since_ms,plan)
          SELECT source,model,CAST(round(unixepoch('subsec')*1000) AS INTEGER),'null'
          FROM price_history WHERE source=OLD.id GROUP BY model
          ON CONFLICT(source,model,since_ms) DO UPDATE SET plan=excluded.plan;
        END;
    ")?;
    if tx.query_row("SELECT EXISTS(SELECT 1 FROM price_history)", [], |r| {
        r.get::<_, bool>(0)
    })? {
        return Ok(());
    }
    tx.execute_batch(
        "INSERT OR IGNORE INTO price_sources(id,adapter)
        SELECT id,adapter FROM model_connections WHERE base_url != ''",
    )?;
    // Old Codex subscriptions used a fixed rate. Never apply newly supported
    // models or context tiers to turns that predate the first migration.
    let installed = jiff::Timestamp::now().as_millisecond();
    for (since, json) in [
        (0, include_str!("legacy.json")),
        (installed, include_str!("baseline.json")),
    ] {
        let baseline: HashMap<String, Catalog> = serde_json::from_str(json)?;
        for (source, plans) in baseline {
            record(tx, &source, since, &plans)?;
        }
    }
    // Before price history, model discovery kept one per-connection JSON file.
    let folder = path.parent().unwrap_or(Path::new(".")).join("model-prices");
    let mut ids = tx.prepare("SELECT id FROM model_connections")?;
    for id in ids.query_map([], |r| r.get::<_, String>(0))? {
        let id = id?;
        let Some(cache) = fs::read(folder.join(&id)).ok().and_then(|bytes| {
            serde_json::from_slice::<HashMap<String, serde_json::Value>>(&bytes).ok()
        }) else {
            continue;
        };
        let plans = cache
            .into_iter()
            .filter_map(|(model, v)| {
                Some((
                    model,
                    Rates::per_token(&v["input"], &v["output"], &v["cached"])?.into(),
                ))
            })
            .collect();
        record(tx, &id, 0, &plans)?;
    }
    Ok(())
}

pub(super) fn record(tx: &Transaction<'_>, source: &str, at: i64, plans: &Catalog) -> Result<()> {
    let mut insert = tx.prepare(
        "INSERT INTO price_history(source,model,since_ms,plan)
        SELECT ?1,?2,?3,?4 WHERE ?4 IS NOT (SELECT plan FROM price_history
        WHERE source=?1 AND model=?2 ORDER BY since_ms DESC LIMIT 1)
        ON CONFLICT(source,model,since_ms) DO UPDATE SET plan=excluded.plan",
    )?;
    for (model, plan) in plans {
        insert.execute(params![source, model, at, serde_json::to_string(plan)?])?;
    }
    Ok(())
}

pub(crate) fn save_catalog(db: &Db, source: &str, base: &str, plans: &Catalog) -> Result<()> {
    if plans.is_empty() {
        return Ok(());
    }
    let mut c = db.0.lock().unwrap();
    let tx = c.transaction()?;
    // Discovery may have started before the connection was removed or replaced.
    let active: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM model_connections WHERE id=? AND base_url=?)",
        params![source, base],
        |r| r.get(0),
    )?;
    if !active {
        return Ok(());
    }
    record(&tx, source, jiff::Timestamp::now().as_millisecond(), plans)?;
    tx.commit()?;
    Ok(())
}

// A settlement only looks up the active account and model. Query the indexed
// version directly so adding years of price history cannot slow down every turn.
pub(crate) struct Prices<'a> {
    db: &'a Connection,
    account: &'a str,
    adapter: Option<String>,
}

impl<'a> Prices<'a> {
    pub(crate) fn for_account(db: &'a Connection, account: &'a str) -> Result<Self> {
        let adapter = db
            .prepare_cached("SELECT adapter FROM price_sources WHERE id=?")?
            .query_row([account], |row| row.get(0))
            .optional()?;
        Ok(Self {
            db,
            account,
            adapter,
        })
    }

    pub(crate) fn router(&self) -> bool {
        self.adapter.as_deref() == Some("openrouter")
    }

    fn lookup(&self, source: &str, model: &str, at: i64) -> Result<Option<Plan>> {
        let value: Option<String> = self
            .db
            .prepare_cached(
                "SELECT plan FROM price_history WHERE source=? AND model=? AND since_ms<=?
                 ORDER BY since_ms DESC LIMIT 1",
            )?
            .query_row(params![source, model, at], |r| r.get(0))
            .optional()?;
        // JSON null closes the last rate when a custom connection changes address.
        Ok(value
            .as_deref()
            .map(serde_json::from_str::<Option<Plan>>)
            .transpose()?
            .flatten())
    }

    pub(crate) fn connection(&self, model: &str, at: i64) -> Result<Option<Plan>> {
        if model == "openrouter/auto" || self.adapter.is_none() {
            return Ok(None);
        }
        self.lookup(self.account, model, at)
    }

    pub(crate) fn official(&self, model: &str, at: i64, tier: &str) -> Result<Option<Plan>> {
        let native = crate::model_providers::native(self.account);
        for source in SOURCES {
            if !native && self.adapter.as_deref() != Some(source.id) {
                continue;
            }
            let model = model
                .split_once('/')
                .filter(|(prefix, _)| *prefix == source.id)
                .map_or(model, |(_, id)| id);
            let id = (source.model)(model);
            if !tier.is_empty() {
                if let Some(plan) = self.lookup(source.id, &format!("{id}@{tier}"), at)? {
                    return Ok(Some(plan));
                }
            }
            if let Some(plan) = self.lookup(source.id, &id, at)? {
                return Ok(Some(plan));
            }
        }
        if matches!(self.account, "chatgpt-pool" | "native-codex")
            || self.account.starts_with("account-")
        {
            return self.lookup("legacy-codex", model, at);
        }
        Ok(None)
    }
}
