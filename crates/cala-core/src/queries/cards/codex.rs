//! Native Codex children have no Cala turn. Add their watermarks to the
//! projection only, never to the main thread's checkpoint or priced turns.
use super::{store::Batch, Tokens};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{BufRead, BufReader, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Default)]
pub(super) struct Children {
    // Only complete cumulative readings. Never retain transcript contents.
    readings: hashlink::LinkedHashMap<String, (String, Tokens)>,
}

impl Children {
    pub(super) fn totals(
        &mut self,
        c: &Connection,
        tasks: &[Value],
        batch: &Batch<'_>,
    ) -> rusqlite::Result<HashMap<String, Tokens>> {
        // session_ready_by_task is sparse and retains bindings across handoffs.
        // Include off-board bindings as boundaries, even in a live progress patch.
        let visible: HashSet<_> = tasks.iter().filter_map(|t| t["id"].as_str()).collect();
        let mut bindings = c.prepare_cached(
            "SELECT payload->>'$.thread_id',CASE WHEN min(task_id)=max(task_id) THEN min(task_id) END
             FROM events WHERE kind='session.ready' AND payload->>'$.agent'='codex'
             AND json_type(payload,'$.thread_id')='text' GROUP BY 1",
        )?;
        let mut roots = HashMap::new();
        let mut rows = bindings.query([])?;
        while let Some(row) = rows.next()? {
            let task = row
                .get_ref(1)?
                .as_str_or_null()?
                .filter(|task| visible.contains(task));
            roots.insert(row.get::<_, String>(0)?, task.map(str::to_owned));
        }
        let mut totals = HashMap::new();
        if roots.values().all(Option::is_none) {
            return Ok(totals);
        }
        let roots = serde_json::to_string(&roots).unwrap();

        let mut homes: Vec<_> = std::env::var_os("CODEX_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::home_dir().map(|p| p.join(".codex")))
            .into_iter()
            .collect();
        // Pool switches can leave earlier threads in a different profile.
        if let Some(data) = c.path().and_then(|p| Path::new(p).parent()) {
            let mut accounts = c.prepare_cached(
                "SELECT id FROM subscription_accounts WHERE source='chatgpt' AND id!='default'",
            )?;
            for id in accounts.query_map([], |r| r.get::<_, String>(0))? {
                homes.push(data.join("codex-accounts").join(id?));
            }
        }
        let mut counted = HashSet::new();
        for home in homes {
            // Old builds, unavailable profiles and a busy native database must
            // never prevent Cala from returning the main session.
            let _ = self.collect(&home, &roots, &mut counted, &mut totals, batch);
        }
        Ok(totals)
    }

    fn collect(
        &mut self,
        home: &Path,
        roots: &str,
        counted: &mut HashSet<String>,
        totals: &mut HashMap<String, Tokens>,
        batch: &Batch<'_>,
    ) -> rusqlite::Result<()> {
        let db = Connection::open_with_flags(
            home.join("state_5.sqlite"),
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        db.busy_timeout(Duration::ZERO)?;
        // Traverse even through a missing rollout. A Cala root owns its own
        // subtree, regardless of whether its card is visible in this query.
        let mut stmt = db.prepare(
            "WITH RECURSIVE roots(id,task) AS (SELECT key,value FROM json_each(?)),
             tree(id,parent,task) AS (
                SELECT id,NULL,task FROM roots WHERE task IS NOT NULL
                UNION
                SELECT e.child_thread_id,tree.id,tree.task FROM tree
                JOIN thread_spawn_edges e ON e.parent_thread_id=tree.id
                WHERE e.child_thread_id NOT IN (SELECT id FROM roots)
             )
             SELECT tree.id,parent,task,tokens_used,rollout_path FROM tree
             JOIN threads USING(id) WHERE parent IS NOT NULL AND tokens_used>0",
        )?;
        let mut rows = stmt.query([roots])?;
        while let Some(row) = rows.next()? {
            let id = row.get_ref(0)?.as_str()?;
            if counted.contains(id) {
                continue;
            }
            let parent = row.get_ref(1)?.as_str()?;
            let task = row.get_ref(2)?.as_str()?;
            if let Some(tokens) =
                self.read(id, parent, row.get(3)?, row.get_ref(4)?.as_str()?, batch)
            {
                totals.entry(task.to_owned()).or_default().add(tokens);
                counted.insert(id.to_owned());
            }
        }
        Ok(())
    }

    fn read(
        &mut self,
        id: &str,
        parent: &str,
        total: u64,
        path: &str,
        batch: &Batch<'_>,
    ) -> Option<Tokens> {
        let previous = self
            .readings
            .get(id)
            .filter(|(owner, _)| owner == parent)
            .map(|(_, t)| *t);
        if previous.is_some_and(|t| t.total_tokens >= Some(total)) {
            return previous;
        }
        // The native index is authoritative after a restart. Only reuse
        // a previously verified count for this exact parent and watermark.
        let saved = if previous.is_none() {
            batch.child(id, parent)
        } else {
            None
        };
        let tokens = if let Some(t) = saved.filter(|t| t.total_tokens == Some(total)) {
            t
        } else if let Some(t) = rollout(id, parent, total, path) {
            batch.save_child(id, parent, t);
            t
        } else {
            return previous;
        };
        if self.readings.len() >= super::MAX_EVENTS {
            self.readings.pop_front();
        }
        self.readings
            .insert(id.to_owned(), (parent.to_owned(), tokens));
        Some(tokens)
    }
}

// Codex's token_usage_record can include work absent from tokenUsage.total.
// Match the indexed watermark to a single token_count, never sum last usages.
fn rollout(id: &str, parent: &str, total: u64, path: &str) -> Option<Tokens> {
    let mut file = BufReader::new(File::open(path).ok()?);
    let mut line = String::new();
    file.read_line(&mut line).ok()?;
    let meta: Value = serde_json::from_str(&line).ok()?;
    let p = &meta["payload"];
    if meta["type"] != "session_meta"
        || p["id"] != id
        || p["parent_thread_id"]
            .as_str()
            .or_else(|| p["source"]["subagent"]["thread_spawn"]["parent_thread_id"].as_str())
            != Some(parent)
    {
        return None;
    }

    // Usually the last count is within a few KiB of EOF. Only scan the
    // earlier part if a long final tool result pushed it outside the tail.
    let start = line.len() as u64;
    let tail = file
        .get_ref()
        .metadata()
        .ok()?
        .len()
        .saturating_sub(16384)
        .max(start);
    for offset in [tail, start] {
        if offset > start {
            file.seek(SeekFrom::Start(offset - 1)).ok()?;
            file.skip_until(b'\n').ok()?;
        } else {
            file.seek(SeekFrom::Start(start)).ok()?;
        }
        loop {
            line.clear();
            if file.read_line(&mut line).ok()? == 0 {
                break;
            }
            if !line.contains("\"token_count\"") {
                continue;
            }
            let Ok(row) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            let p = &row["payload"];
            if row["type"] != "event_msg" || p["type"] != "token_count" {
                continue;
            }
            let Ok(t) = serde_json::from_value::<Tokens>(p["info"]["total_token_usage"].clone())
            else {
                continue;
            };
            let (Some(input), Some(output), Some(cached)) =
                (t.input_tokens, t.output_tokens, t.cached_input_tokens)
            else {
                continue;
            };
            if t.total_tokens == Some(total)
                && input.checked_add(output) == Some(total)
                && cached <= input
            {
                return Some(t);
            }
        }
        if tail == start {
            break;
        }
    }
    None
}

#[cfg(test)]
mod tests;
