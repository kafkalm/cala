//! Physical storage for session events. Public readers always see the original
//! frame, even when a page starts in the middle of a stream.
use super::Db;
use crate::App;
use anyhow::{ensure, Result};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use rusqlite::{functions::FunctionFlags, params, Connection};
use std::{
    io::{Read, Write},
    sync::Arc,
    time::Duration,
};

fn decode(blob: &[u8]) -> std::io::Result<String> {
    let mut text = String::new();
    GzDecoder::new(blob).read_to_string(&mut text)?;
    Ok(text)
}

pub(super) fn reader(c: &Connection) -> rusqlite::Result<()> {
    c.create_scalar_function(
        "cala_gunzip",
        1,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            decode(ctx.get_raw(0).as_blob()?)
                .map_err(|e| rusqlite::Error::UserFunctionError(Box::new(e)))
        },
    )?;
    // Keep the view connection-local: database maintenance tools and migrations
    // do not need a registered Rust function. Predicates on task/id stay indexed.
    c.execute_batch(
        "CREATE TEMP VIEW expanded_events AS
        SELECT e.id,e.task_id,e.kind,e.created_at,e.payload AS stored,
        CASE WHEN e.frame_gzip IS NOT NULL THEN e.payload->>'$.size' END AS original_bytes,
        CASE WHEN e.frame_gzip IS NOT NULL THEN cala_gunzip(e.frame_gzip)
             WHEN e.frame_base IS NOT NULL THEN (
               SELECT json_set(e.payload,
                 '$.params.itemId', b.payload->'$.params.itemId',
                 '$.params.threadId', b.payload->'$.params.threadId',
                 '$.params.turnId', b.payload->'$.params.turnId')
               FROM events b WHERE b.id=e.frame_base)
             ELSE e.payload END AS payload
        FROM events e
        WHERE (e.task_id IS NULL OR e.task_id NOT IN (SELECT task_id FROM session_trash))
          AND (e.kind <> 'session.child' OR e.payload->>'$.task_id' NOT IN (SELECT task_id FROM session_trash));",
    )
}

mod prune;

fn eligible(c: &Connection, task: &str) -> rusqlite::Result<bool> {
    idle(c, task, true)
}

fn idle(c: &Connection, task: &str, cold: bool) -> rusqlite::Result<bool> {
    c.prepare_cached("SELECT EXISTS(
        SELECT 1 FROM visible_tasks t JOIN topics o ON o.id=t.topic_id
        WHERE t.id=?1 AND t.status='completed'
          AND (NOT ?2 OR o.archived_at IS NOT NULL OR
            (SELECT unixepoch(created_at) FROM events WHERE task_id=?1 ORDER BY id DESC LIMIT 1)
              <=unixepoch()-7*86400)
          AND NOT EXISTS(SELECT 1 FROM races WHERE topic=o.id AND decision IS NULL)
          AND NOT EXISTS(SELECT 1 FROM visible_tasks s WHERE s.topic_id=o.id AND (
            s.status NOT IN ('completed','failed','interrupted')
            OR EXISTS(SELECT 1 FROM quota_wait WHERE task_id=s.id)
            OR EXISTS(SELECT 1 FROM session_switches WHERE task_id=s.id AND state='pending')
            OR (SELECT payload->>'$.status' FROM events WHERE task_id=s.id AND kind='session.compact'
                ORDER BY id DESC LIMIT 1)='running'
            OR (s.reply_review->>'$.kind' IN ('checking','reply','unknown')
              AND s.reply_review->>'$.dismissed' IS NOT 1)
            OR EXISTS(SELECT 1 FROM requests WHERE task_id=s.id AND status IN ('pending','answering'))
            OR EXISTS(SELECT 1 FROM delegations WHERE commander_id=s.id AND state IN ('pending','running'))
          ))
    )")?.query_row(params![task,cold], |r| r.get(0))
}

// Read a bounded page on a separate WAL connection and release it before doing
// CPU work. The only writer lock is the short transaction that installs it.
fn pack_task(db: &Db, reader: &Connection, task: &str, stopped: &impl Fn() -> bool) -> Result<()> {
    let mut cursor = 0i64;
    while !stopped() && eligible(reader, task)? {
        let mut raw = vec![];
        {
            let mut q = reader.prepare_cached(
                "SELECT id,payload,payload->>'$.method' FROM pending_command_frames
                 WHERE task_id=? AND id>? ORDER BY id LIMIT 64",
            )?;
            let mut rows = q.query(params![task, cursor])?;
            let mut bytes = 0;
            while let Some(row) = rows.next()? {
                cursor = row.get(0)?;
                let text: String = row.get(1)?;
                bytes += text.len();
                raw.push((cursor, text, row.get::<_, String>(2)?));
                if bytes >= 1024 * 1024 {
                    break;
                }
            }
        }
        if raw.is_empty() {
            break;
        }
        let mut packed = Vec::new();
        for (id, text, method) in raw {
            let mut gzip = GzEncoder::new(Vec::new(), Compression::default());
            gzip.write_all(text.as_bytes())?;
            let blob = gzip.finish()?;
            // The board can skip very large logs using the original byte count.
            let header = serde_json::json!({"method":method,"size":text.len(),
                "params":{"item":{"type":"commandExecution"}}})
            .to_string();
            if blob.len() + header.len() < text.len() {
                ensure!(decode(&blob)? == text, "Event {id} failed round trip");
                packed.push((id, text, blob, header));
            }
        }
        if stopped() {
            break;
        }
        if packed.is_empty() {
            continue;
        }
        let mut writer = db.0.lock().unwrap();
        let tx = writer.transaction()?;
        if !eligible(&tx, task)? {
            break;
        }
        {
            let mut update = tx.prepare_cached(
                "UPDATE events SET frame_gzip=?1,payload=?2
                 WHERE id=?3 AND frame_gzip IS NULL AND payload=?4",
            )?;
            for (id, text, blob, header) in packed {
                update.execute(params![blob, header, id, text])?;
            }
        }
        tx.commit()?;
    }
    Ok(())
}

impl App {
    // A user can archive before the final frame or the reply review arrives.
    pub(crate) fn compress_if_archived(&self, task: &str) {
        let archived = self.db.0.lock().unwrap().query_row(
            "SELECT o.archived_at IS NOT NULL FROM visible_tasks t JOIN topics o ON o.id=t.topic_id
             WHERE t.id=?",
            [task],
            |r| r.get::<_, bool>(0),
        );
        if matches!(archived, Ok(true)) {
            self.compress_sessions.notify_one();
        }
    }
}

fn sweep(app: &App, files: bool) -> Result<()> {
    for page in 0..32 {
        if *app.shutdown.borrow() || !app.db.tasks().purge_expired_session()? {
            break;
        }
        if page == 31 {
            app.compress_sessions.notify_one()
        }
    }
    let reader = super::read_connection(&app.data.join("cala.sqlite"))?.unwrap();
    prune::sessions(&app.db, &reader, &|| *app.shutdown.borrow())?;
    let tasks = reader
        .prepare("SELECT DISTINCT task_id FROM pending_command_frames WHERE task_id IS NOT NULL")?
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for task in tasks {
        if *app.shutdown.borrow() {
            break;
        }
        pack_task(&app.db, &reader, &task, &|| *app.shutdown.borrow())?;
    }
    if !*app.shutdown.borrow() {
        if files {
            crate::attachments::cleanup(&app.db, &reader, &app.data)?;
        }
        reclaim(&app.db, &app.data)?;
    }
    Ok(())
}

// Older stores need a single rebuild to install SQLite's pointer map.
// Defer that write lock until there is space to gain and the host is quiet.
fn reclaim(db: &Db, dir: &std::path::Path) -> Result<()> {
    let c = db.0.lock().unwrap();
    let pragma = |name| c.pragma_query_value(None, name, |row| row.get::<_, u64>(0));
    let free = pragma("freelist_count")?;
    if free == 0 {
        return Ok(());
    }
    match pragma("auto_vacuum")? {
        0 => {
            let size = pragma("page_size")?;
            let pages = pragma("page_count")?;
            if free*size<16*1024*1024 || fs2::available_space(dir)?<pages*size*2
                || c.query_row("SELECT EXISTS(SELECT 1 FROM tasks WHERE status IN ('running','needs_input','waiting_for_approval'))
                   OR coalesce((SELECT unixepoch(created_at)>unixepoch()-300 FROM events ORDER BY id DESC LIMIT 1),0)",[],|r|r.get::<_,bool>(0))? {
                return Ok(())
            }
            c.execute_batch("PRAGMA auto_vacuum=INCREMENTAL; VACUUM;")?;
        }
        2 => {
            let mut stmt = c.prepare("PRAGMA incremental_vacuum(1024)")?;
            let mut rows = stmt.query([])?;
            while rows.next()?.is_some() {}
        }
        _ => {}
    }
    Ok(())
}

pub(crate) async fn run(app: Arc<App>) {
    let mut shutdown = app.shutdown.subscribe();
    let mut next_files = std::time::Instant::now();
    loop {
        let host = app.clone();
        let files = std::time::Instant::now() >= next_files;
        if files {
            next_files = std::time::Instant::now() + Duration::from_secs(86400)
        }
        match tokio::task::spawn_blocking(move || sweep(&host, files)).await {
            Ok(Ok(())) => (),
            Ok(Err(e)) => eprintln!("Session maintenance: {e}"),
            Err(e) => eprintln!("Session maintenance: {e}"),
        }
        tokio::select! {
            _ = shutdown.wait_for(|v| *v) => return,
            _ = app.compress_sessions.notified() => {},
            _ = tokio::time::sleep(Duration::from_secs(300)) => {}
        }
    }
}

#[cfg(test)]
mod tests;
