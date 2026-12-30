//! Completed side exchanges belong to the task on its execution host.
//! No main-session events, notifications or unread state are generated.
use super::repository::Repository;
use crate::sqlite::Db;
use anyhow::{ensure, Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

#[derive(Serialize, Deserialize)]
pub(crate) struct Turn {
    #[serde(skip_deserializing)]
    pub id: String,
    pub question: String,
    pub answer: String,
    #[serde(default)]
    pub agent: String,
    #[serde(default)]
    pub sent_at: String,
    #[serde(default)]
    pub answered_at: String,
}

fn visible(c: &Connection, task: &str) -> Result<()> {
    c.query_row("SELECT 1 FROM visible_tasks WHERE id=?", [task], |_| Ok(()))
        .context("Task not found")
}

fn insert(c: &Connection, task: &str, turn: &Turn, imported: bool) -> Result<usize> {
    let mut stmt = c.prepare_cached(
        "INSERT INTO side_turns(task,request,imported,question,answer,agent,sent_at,answered_at)
         VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(task,request) DO NOTHING",
    )?;
    Ok(stmt.execute(params![
        task,
        turn.id,
        imported,
        turn.question,
        turn.answer,
        turn.agent,
        turn.sent_at,
        turn.answered_at
    ])?)
}

pub(crate) enum SideInput {
    Completed(String),
    New(Value),
}

impl Db {
    pub(crate) fn side_history(&self, task: &str) -> Result<Value> {
        self.read_session(|c, _| {
            visible(c, task)?;
            let mut q = c.prepare(
                "SELECT request,question,answer,agent,sent_at,answered_at
                 FROM side_turns WHERE task=? ORDER BY imported DESC,seq",
            )?;
            let turns = q
                .query_map([task], |row| {
                    Ok(Turn {
                        id: row.get(0)?,
                        question: row.get(1)?,
                        answer: row.get(2)?,
                        agent: row.get(3)?,
                        sent_at: row.get(4)?,
                        answered_at: row.get(5)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(json!({"turns":turns}))
        })
    }

    pub(crate) fn import_side_history(
        &self,
        task: &str,
        offset: usize,
        mut turns: Vec<Turn>,
    ) -> Result<usize> {
        // A retry can have different batch boundaries. Original positions
        // distinguish repeated identical pairs in files without timestamps.
        for (i, turn) in turns.iter_mut().enumerate() {
            ensure!(!turn.question.trim().is_empty(), "Missing side question");
            let position = offset.checked_add(i).context("Invalid history offset")?;
            let bytes = serde_json::to_vec(&(position, &turn))?;
            turn.id = format!("legacy-{:x}", Sha256::digest(bytes));
        }
        let mut c = self.0.lock().unwrap();
        let tx = c.transaction()?;
        visible(&tx, task)?;
        let mut count = 0;
        for turn in turns {
            count += insert(&tx, task, &turn, true)?;
        }
        tx.commit()?;
        Ok(count)
    }

    pub(crate) fn complete_side(&self, task: &str, turn: &Turn) -> Result<()> {
        let c = self.0.lock().unwrap();
        insert(&c, task, turn, false)?;
        Ok(())
    }

    // Read the main preview, side context and prior result in one snapshot.
    pub(crate) fn side_input(&self, task: &str, request: &str, prompt: &str) -> Result<SideInput> {
        self.read_session(|c, _| {
            visible(c, task)?;
            let found = c
                .query_row(
                    "SELECT question,answer FROM side_turns WHERE task=? AND request=?",
                    [task, request],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
                )
                .optional()?;
            if let Some((question, answer)) = found {
                ensure!(
                    question == prompt,
                    "Side request already used for another question"
                );
                return Ok(SideInput::Completed(answer));
            }
            let main = Repository::side_context(c, task)?;
            let mut q = c.prepare(
                "SELECT question,answer FROM side_turns WHERE task=? ORDER BY imported,seq DESC",
            )?;
            let side = recent(
                prompt,
                q.query_map([task], |row| Ok([row.get(0)?, row.get(1)?]))?,
            )?;
            Ok(SideInput::New(json!({"main":main,"side":side})))
        })
    }
}

// Preserve the old 128 KiB context budget, including JSON escapes and
// separators. Read newest first and stop at the first pair that won't fit.
fn recent(
    prompt: &str,
    newest: impl Iterator<Item = rusqlite::Result<[String; 2]>>,
) -> Result<Vec<[String; 2]>> {
    let bytes = serde_json::to_vec(&json!({"prompt":prompt,"history":[]}))?.len();
    let mut remaining = (128usize * 1024).saturating_sub(bytes);
    let mut history = Vec::new();
    let mut encoded = Vec::new();
    for pair in newest {
        let pair = pair?;
        if pair[0].len() + pair[1].len() > remaining {
            break;
        }
        encoded.clear();
        serde_json::to_writer(&mut encoded, &pair)?;
        let Some(left) = remaining.checked_sub(encoded.len() + usize::from(!history.is_empty()))
        else {
            break;
        };
        remaining = left;
        history.push(pair);
    }
    history.reverse();
    Ok(history)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> Turn {
        serde_json::from_value(json!({"question":"same","answer":"twice"})).unwrap()
    }

    #[test]
    fn migration_retries_and_repeated_pairs_survive_reopen_and_follow_task_deletion() -> Result<()>
    {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("db");
        let db = Db::open(&file, dir.path())?;
        let topic = db.topics().topic("inspiration", "topic")?;
        let create = || {
            db.tasks()
                .task(&topic.id, "task", "goal", "ask_for_approval")
        };
        let a = create()?.id;
        let b = create()?.id;
        let mut completed = pair();
        completed.id = "req".into();
        completed.question = "new".into();
        db.complete_side(&a, &completed)?;
        db.complete_side(&a, &completed)?;
        assert_eq!(db.import_side_history(&a, 0, vec![pair()])?, 1);
        assert_eq!(db.import_side_history(&a, 0, vec![pair(), pair()])?, 1);
        assert_eq!(db.import_side_history(&a, 1, vec![pair()])?, 0);
        let mut invalid = pair();
        invalid.question.clear();
        assert!(db
            .import_side_history(&a, 2, vec![pair(), invalid])
            .is_err());
        assert_eq!(db.side_history(&b)?, json!({"turns":[]}));
        drop(db);

        let db = Db::open(&file, dir.path())?;
        let saved = db.side_history(&a)?;
        let turns = saved["turns"].as_array().unwrap();
        assert_eq!(turns.len(), 3);
        assert_ne!(turns[0]["id"], turns[1]["id"]);
        assert_eq!(turns[2]["id"], "req");
        let SideInput::New(data) = db.side_input(&a, "next", "continue")? else {
            panic!()
        };
        assert_eq!(
            data["side"],
            json!([["same", "twice"], ["same", "twice"], ["new", "twice"]])
        );
        assert!(
            matches!(db.side_input(&a,"req","new")?,SideInput::Completed(text) if text=="twice")
        );
        assert!(db.side_input(&a, "req", "different").is_err());

        db.tasks().delete_session(&a)?;
        assert!(db.side_history(&a).is_err());
        assert!(db.import_side_history(&a, 0, vec![pair()]).is_err());
        db.tasks().restore_session(&a)?;
        assert_eq!(db.side_history(&a)?, saved);
        db.tasks().delete_session(&a)?;
        db.tasks().purge_trash(None)?;
        assert!(db.tasks().purge_expired_session()?);
        let left: i64 =
            db.0.lock()
                .unwrap()
                .query_row("SELECT count(*) FROM side_turns", [], |r| r.get(0))?;
        assert_eq!(left, 0);
        Ok(())
    }

    #[test]
    fn context_contains_only_contiguous_whole_recent_pairs() -> Result<()> {
        let cases: Vec<Value> =
            serde_json::from_str(include_str!("../../../../scripts/desktop/side-cases.json"))?;
        for case in cases {
            let prompt = case["prompt"]
                .as_str()
                .unwrap()
                .repeat(case["copies"].as_u64().unwrap_or(1) as usize);
            let mut pairs = Vec::new();
            for block in case["answers"].as_array().unwrap() {
                for _ in 0..block["count"].as_u64().unwrap() {
                    let text = block["text"]
                        .as_str()
                        .unwrap()
                        .repeat(block["repeat"].as_u64().unwrap() as usize);
                    pairs.push([format!("第{}问", pairs.len() + 1), text]);
                }
            }
            let history = recent(&prompt, pairs.iter().rev().cloned().map(Ok))?;
            let keep = case["keep"].as_u64().unwrap() as usize;
            assert_eq!(history, pairs[pairs.len() - keep..], "{}", case["name"]);
            let bytes = serde_json::to_vec(&json!({"prompt":prompt,"history":history}))?.len();
            assert_eq!(
                (bytes <= 128 * 1024).then_some(bytes as u64),
                case["bytes"].as_u64(),
                "{}",
                case["name"]
            );
        }
        Ok(())
    }
}
