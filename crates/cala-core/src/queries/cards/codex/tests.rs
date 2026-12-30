use super::*;
use crate::{queries::board::BoardView, sqlite::Db};
use anyhow::Result;
use rusqlite::params;
use serde_json::json;
use std::fs;

fn usage(n: u64) -> Value {
    json!({"input_tokens":n*8,"cached_input_tokens":n*5,"output_tokens":n*2,"total_tokens":n*10})
}

fn profile(db: &Db, data: &Path) -> Result<PathBuf> {
    db.0.lock().unwrap().execute(
        "INSERT INTO subscription_accounts(id,name,priority,source) VALUES('fixture','Fixture',1,'chatgpt')",
        [],
    )?;
    let home = data.join("codex-accounts/fixture");
    fs::create_dir_all(&home)?;
    Ok(home)
}

fn child(home: &Path, parent: &str, id: &str, n: u64) -> Result<()> {
    let native = Connection::open(home.join("state_5.sqlite"))?;
    native.execute_batch(
        "CREATE TABLE IF NOT EXISTS thread_spawn_edges(parent_thread_id TEXT,child_thread_id TEXT PRIMARY KEY);
         CREATE TABLE IF NOT EXISTS threads(id TEXT PRIMARY KEY,tokens_used INTEGER,rollout_path TEXT)"
    )?;
    let file = home.join(id);
    native.execute(
        "INSERT OR REPLACE INTO thread_spawn_edges VALUES(?,?)",
        [parent, id],
    )?;
    native.execute(
        "INSERT OR REPLACE INTO threads VALUES(?,?,?)",
        params![id, n * 10, file.to_str()],
    )?;
    let meta = json!({"type":"session_meta","payload":{"id":id,"parent_thread_id":parent}});
    let count = |v| json!({"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":usage(v)}}});
    let record = json!({"type":"token_usage_record","payload":{"thread_id":id,"thread_token_usage":usage(n+100)}});
    // Repeated and out-of-order reports, an unrelated larger counter and an incomplete write.
    fs::write(
        file,
        format!(
            "{meta}\n{}\n{}\n{}\n{record}\n{{",
            count(n),
            count(n),
            count(n - 1)
        ),
    )?;
    Ok(())
}

fn root(db: &Db, task: &str, id: &str, n: u64) -> Result<()> {
    let tasks = db.tasks();
    for _ in 0..2 {
        tasks.event(
            task,
            "session.ready",
            json!({"thread_id":id,"agent":"codex"}),
        )?;
    }
    tasks.start_turn(
        task,
        id,
        &json!({"id":"turn"}),
        &json!({"agent":"codex","provider_id":"native-codex","model":"sample"}),
    )?;
    for x in [n, n, n - 1] {
        tasks.event(task,"agent.frame",json!({"method":"thread/tokenUsage/updated","params":{
            "threadId":id,"turnId":"turn","tokenUsage":{"total":{"inputTokens":8*x,"cachedInputTokens":5*x,"outputTokens":2*x,"totalTokens":10*x}}
        }}))?;
    }
    Ok(())
}

#[test]
fn handoff_live_progress_and_old_checkpoints_share_one_tree_without_rebilling() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = Db::open(&path, dir.path())?;
    let topic = db.topics().topic("inspiration", "Session")?;
    let task = db.tasks().task(&topic.id, "A", "a", "ask_for_approval")?.id;
    db.tasks().claim(&task, None, false)?;
    root(&db, &task, "before", 1)?;
    root(&db, &task, "after", 2)?;
    let home = profile(&db, dir.path())?;
    let board = db.board(Some("personal"), BoardView::Active)?;
    assert_eq!(board["tasks"][0]["usage"], usage(3));
    let key = board["progress_key"].as_str().unwrap();
    let progress = || -> Result<Value> {
        let p = db.board_progress("personal", key)?.unwrap();
        assert_eq!(
            p["progress"]["tasks"][&task]["usage"],
            p["progress"]["topics"][&topic.id]["usage"]
        );
        Ok(p["progress"]["tasks"][&task]["usage"].clone())
    };
    child(&home, "before", "old", 3)?;
    child(&home, "after", "left", 4)?;
    child(&home, "after", "right", 5)?;
    child(&home, "left", "nested", 6)?;
    child(&home, "foreign", "unrelated", 100)?;
    assert_eq!(progress()?, usage(21));
    assert_eq!(progress()?, usage(21));
    child(&home, "after", "left", 7)?;
    assert_eq!(progress()?, usage(24));
    // Native index and rollout can be updated separately.
    let native = Connection::open(home.join("state_5.sqlite"))?;
    native.execute("UPDATE threads SET tokens_used=80 WHERE id='left'", [])?;
    assert_eq!(progress()?, usage(24));
    child(&home, "after", "left", 8)?;
    assert_eq!(progress()?, usage(25));
    native.execute("UPDATE threads SET tokens_used=70 WHERE id='left'", [])?;
    assert_eq!(progress()?, usage(25));
    native.execute("UPDATE threads SET tokens_used=80 WHERE id='left'", [])?;
    db.tasks().finish(&task, "completed", json!({}))?;
    assert_eq!(db.snapshot()?["tasks"][0]["usage"], usage(25));
    let bill = db.provider_usage()?;
    assert_eq!(bill["native-codex"]["total_tokens"], 30);
    drop(db);

    // An unchanged child retains its verified reading even after archival.
    // A new child still contributes independently, without rebilling.
    fs::remove_file(home.join("left"))?;
    child(&home, "before", "late", 8)?;
    let db = Db::open(&path, dir.path())?;
    for _ in 0..2 {
        let restored = db.snapshot()?;
        assert_eq!(restored["tasks"][0]["usage"], usage(33));
        assert_eq!(restored["topics"][0]["usage"], usage(33));
    }
    assert_eq!(bill, db.provider_usage()?);
    drop(db);
    // A changed watermark needs a fresh, verified reading.
    native.execute("UPDATE threads SET tokens_used=90 WHERE id='left'", [])?;
    let db = Db::open(&path, dir.path())?;
    assert_eq!(db.snapshot()?["tasks"][0]["usage"], usage(25));
    child(&home, "after", "left", 9)?;
    assert_eq!(db.snapshot()?["tasks"][0]["usage"], usage(34));
    assert_eq!(bill, db.provider_usage()?);
    Ok(())
}

#[test]
fn other_cala_roots_are_boundaries_even_outside_the_visible_board() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Db::open(&dir.path().join("db"), dir.path())?;
    let topic = db.topics().topic("inspiration", "Session")?;
    let tasks = db.tasks();
    let a = tasks.task(&topic.id, "A", "a", "ask_for_approval")?.id;
    let b = tasks.task(&topic.id, "B", "b", "ask_for_approval")?.id;
    root(&db, &a, "main", 1)?;
    root(&db, &b, "other", 2)?;
    let home = profile(&db, dir.path())?;
    child(&home, "main", "other", 2)?;
    // App-server child notifications have no Cala turn and must not be added again.
    tasks.event(&a, "agent.frame", json!({"method":"thread/tokenUsage/updated",
        "params":{"threadId":"descendant","turnId":"turn","tokenUsage":{"total":{"totalTokens":50}}}}))?;
    child(&home, "other", "worker", 3)?;
    child(&home, "main", "missing", 4)?;
    fs::remove_file(home.join("missing"))?;
    child(&home, "missing", "descendant", 5)?;
    child(&home, "main", "mismatch", 6)?;
    fs::copy(home.join("other"), home.join("mismatch"))?;
    let board = db.snapshot()?;
    assert_eq!(board["tasks"][0]["usage"], usage(6));
    assert_eq!(board["tasks"][1]["usage"], usage(5));
    assert_eq!(board["topics"][0]["usage"], usage(11));
    let mut cache = Children::default();
    let visible = [json!({"id":a})];
    let totals = cache.totals(&db.0.lock().unwrap(), &visible, &Batch::default())?;
    assert_eq!(json!(totals[&a]), usage(5));
    assert_eq!(totals.len(), 1);
    Ok(())
}

#[test]
fn long_tail_and_incomplete_reports_do_not_mix_counters() -> Result<()> {
    let dir = tempfile::tempdir()?;
    child(dir.path(), "root", "sub", 5)?;
    let path = dir.path().join("sub");
    let mut text = fs::read_to_string(&path)?;
    text.push_str(&"中".repeat(10_000));
    text.push('\n');
    text.push_str(&json!({"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"total_tokens":60,"input_tokens":48,"output_tokens":12}}}}).to_string());
    fs::write(&path, text)?;
    let read = |n| rollout("sub", "root", n, path.to_str().unwrap());
    assert_eq!(json!(read(50)), usage(5));
    assert!(read(60).is_none());
    assert!(rollout("sub", "elsewhere", 50, path.to_str().unwrap()).is_none());
    Ok(())
}
