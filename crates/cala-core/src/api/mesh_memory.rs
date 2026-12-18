//! Only explicitly saved global memories travel between personal Cores.
//! Preserve concurrent heads until a person chooses a value. No wall clock ordering.
use super::*;
use axum::{body::Bytes, http::Method, Extension};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

type Clock = BTreeMap<String, u64>;
type Content = (String, String);
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct Head {
    clock: Clock,
    content: Option<Content>,
}

fn combined(heads: &[Head]) -> Clock {
    let mut result = Clock::new();
    for head in heads {
        for (host, n) in &head.clock {
            let v = result.entry(host.clone()).or_default();
            *v = (*v).max(*n);
        }
    }
    result
}
fn merge(mut heads: Vec<Head>, incoming: Vec<Head>) -> Vec<Head> {
    heads.extend(incoming);
    heads.sort();
    heads.dedup();
    let all = heads.clone();
    heads.retain(|h| {
        !all.iter().any(|other| {
            other.clock != h.clock && h.clock.iter().all(|(id, n)| other.clock.get(id) >= Some(n))
        })
    });
    if heads.iter().any(|h| h.content.is_none()) {
        return vec![Head {
            clock: combined(&heads),
            content: None,
        }];
    }
    heads
}
fn versions(db: &Connection, key: &str) -> Result<Vec<Head>> {
    let json: Option<String> = db
        .query_row("SELECT heads FROM mesh_memory WHERE key=?", [key], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(serde_json::from_str(json.as_deref().unwrap_or("[]"))?)
}
pub(super) fn conflict(db: &Connection, key: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM mesh_memory WHERE key=? AND conflict)",
        [key],
        |r| r.get(0),
    )?)
}
pub(super) fn choices(db: &Connection, key: &str) -> Result<Value> {
    Ok(json!(versions(db, key)?
        .into_iter()
        .filter_map(|h| h.content)
        .collect::<BTreeSet<_>>()))
}
fn persist(db: &Connection, key: &str, heads: &[Head]) -> Result<()> {
    let different = heads.iter().any(|h| h.content != heads[0].content);
    db.execute(
        "INSERT OR REPLACE INTO mesh_memory(key,heads,conflict) VALUES(?,?,?)",
        params![key, serde_json::to_string(heads)?, different],
    )?;
    Ok(())
}
pub(super) fn record(db: &Connection, key: &str, value: Option<(&str, &str)>) -> Result<()> {
    let id: String = db.query_row("SELECT host_id FROM pairing_host", [], |r| r.get(0))?;
    let mut clock = combined(&versions(db, key)?);
    *clock.entry(id).or_default() += 1;
    persist(
        db,
        key,
        &[Head {
            clock,
            content: value.map(|(k, v)| (k.into(), v.into())),
        }],
    )
}
pub(super) fn forget(db: &mut Connection, revision: i64) -> Result<usize> {
    let tx = db.transaction()?;
    let key: Option<String> = tx
        .query_row(
            "SELECT key FROM bot_memory WHERE revision=? AND scope='global'",
            [revision],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(key) = key {
        record(&tx, &key, None)?;
    }
    let changed = tx.execute("DELETE FROM bot_memory WHERE revision=?", [revision])?;
    tx.commit()?;
    Ok(changed)
}
fn seed(db: &Connection) -> Result<()> {
    let mut stmt=db.prepare("SELECT key,kind,value FROM bot_memory b WHERE scope='global' AND NOT EXISTS(SELECT 1 FROM mesh_memory m WHERE m.key=b.key)")?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (key, kind, value) in rows {
        record(db, &key, Some((&kind, &value)))?;
    }
    Ok(())
}
fn apply(
    db: &mut Connection,
    changes: Vec<(String, Vec<Head>)>,
    revoked: Vec<String>,
    source: &str,
) -> Result<bool> {
    let tx = db.transaction()?;
    seed(&tx)?;
    let mut changed = false;
    for subject in revoked {
        if subject
            .split_once('.')
            .is_some_and(|(origin, _)| origin == source)
        {
            mesh::block(&tx, &subject).map_err(|e| anyhow::anyhow!(e.1))?;
        }
    }
    for (key, incoming) in changes {
        let old = versions(&tx, &key)?;
        let heads = merge(old.clone(), incoming);
        if old == heads || heads.is_empty() {
            continue;
        }
        persist(&tx, &key, &heads)?;
        if let Some((kind, value)) = &heads[0].content {
            tx.execute("INSERT OR REPLACE INTO bot_memory(scope,owner,key,kind,value) VALUES('global','',?,?,?)",params![key,kind,value])?;
        } else {
            tx.execute(
                "DELETE FROM bot_memory WHERE scope='global' AND key=?",
                [key],
            )?;
        }
        changed = true;
    }
    tx.commit()?;
    Ok(changed)
}
#[derive(Deserialize)]
pub(super) struct Sync {
    after: i64,
}
#[derive(Serialize, Deserialize)]
struct Page {
    next: i64,
    changes: Vec<(String, Vec<Head>)>,
    revoked: Vec<String>,
}
pub(super) async fn list(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<mesh::Actor>,
    Query(q): Query<Sync>,
) -> ApiResult {
    if !actor.peer || actor.delegated {
        return Err(mesh::denied());
    }
    let db = app.db.0.lock().unwrap();
    seed(&db)?;
    let mut stmt = db
        .prepare("SELECT seq,key,heads FROM mesh_memory WHERE seq>? ORDER BY seq LIMIT 100")
        .map_err(pairing::db_error)?;
    let mut page = Page {
        next: q.after,
        changes: vec![],
        revoked: vec![],
    };
    let mut rows = stmt.query([q.after]).map_err(pairing::db_error)?;
    while let Some(row) = rows.next().map_err(pairing::db_error)? {
        page.next = row.get(0).map_err(pairing::db_error)?;
        let data: String = row.get(2).map_err(pairing::db_error)?;
        page.changes.push((
            row.get(1).map_err(pairing::db_error)?,
            serde_json::from_str(&data).map_err(anyhow::Error::from)?,
        ));
    }
    let mut stmt=db.prepare("SELECT subject FROM mesh_revoked WHERE subject LIKE (SELECT host_id||'.%' FROM pairing_host)").map_err(pairing::db_error)?;
    page.revoked = stmt
        .query_map([], |r| r.get(0))
        .map_err(pairing::db_error)?
        .collect::<rusqlite::Result<_>>()
        .map_err(pairing::db_error)?;
    Ok(Json(json!(page)))
}
pub(super) fn enabled(db: &Connection, id: &str) -> bool {
    db.query_row("SELECT EXISTS(SELECT 1 FROM paired_device_hosts h JOIN mesh_grants g ON g.device=h.device_id WHERE h.host_id=?)",[id],|r|r.get(0)).unwrap_or(false)
}
pub(crate) async fn run(app: Arc<App>) {
    let mut cursors = BTreeMap::new();
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(4)).await;
        let mut jobs = tokio::task::JoinSet::new();
        for peer in app.peers.all() {
            let id = peer.info()["host_id"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            if !enabled(&app.db.0.lock().unwrap(), &id) {
                continue;
            }
            let after = cursors.get(&id).copied().unwrap_or(0);
            let app = app.clone();
            jobs.spawn(async move {
                let path = format!("/v1/mesh/memory?after={after}");
                let (StatusCode::OK, data, _) = app
                    .peers
                    .forward(&peer, Method::GET, &path, Bytes::new(), None)
                    .await
                    .ok()?
                else {
                    return None;
                };
                let page: Page = serde_json::from_slice(&data).ok()?;
                let mut db = app.db.0.lock().unwrap();
                if !enabled(&db, &id) {
                    return None;
                }
                let changed = apply(&mut db, page.changes, page.revoked, &id).ok()?;
                drop(db);
                if changed {
                    bot::job_changed(&app)
                }
                Some((id, page.next))
            });
        }
        while let Some(result) = jobs.join_next().await {
            if let Ok(Some((id, next))) = result {
                cursors.insert(id, next);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn head(id: &str) -> Head {
        Head {
            clock: Clock::from([(id.into(), 1)]),
            content: Some(("fact".into(), id.into())),
        }
    }
    #[test]
    fn concurrent_changes_keep_both_until_resolution_and_deletion_wins() {
        let a = head("a");
        let b = head("b");
        let both = merge(vec![a.clone()], vec![b.clone()]);
        assert_eq!(both, merge(vec![b.clone()], vec![a.clone()]));
        assert_eq!(both.len(), 2);
        let mut chosen = a.clone();
        chosen.clock = combined(&both);
        chosen.clock.insert("a".into(), 2);
        assert_eq!(merge(both.clone(), vec![chosen.clone()]), vec![chosen]);
        let deleted = Head {
            clock: Clock::from([("b".into(), 2)]),
            content: None,
        };
        let gone = merge(both.clone(), vec![deleted]);
        assert_eq!(gone, merge(gone.clone(), both));
        assert!(gone[0].content.is_none());
    }
}
