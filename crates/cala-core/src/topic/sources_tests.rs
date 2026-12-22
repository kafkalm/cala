use super::*;
use crate::{sqlite::Db, topic::NewTopic};

#[test]
fn radar_groups_comments_preserves_links_and_does_not_duplicate_manual_links() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Db::open(&dir.path().join("db"), dir.path())?;
    let topic = db.topics().topic("inspiration", "PDF")?;
    let c = db.0.lock().unwrap();
    c.execute("INSERT INTO radar_sources(id,project,kind,target) VALUES('s','inspiration','github','owner/repo')", [])?;
    c.execute("INSERT INTO radar_findings(id,project,title,kind,auto_start,topic_id) VALUES('f','inspiration','PDF','bug',0,?)", [&topic.id])?;
    for n in 0..23 {
        c.execute("INSERT INTO radar_evidence(source,external_id,body,url,finding,received_at) VALUES('s',?,?,?,'f',?)",params![n.to_string(),format!("Quote {n}"),format!("https://github.com/owner/repo/issues/1#issuecomment-{n}"),n])?;
    }
    let first = list(&c, &topic.id, 0, None)?;
    assert_eq!(first["target_count"], 1);
    assert_eq!(first["evidence_count"], 23);
    assert_eq!(first["items"][0]["label"], "repo #1");
    assert_eq!(first["items"][0]["excerpt"], "Quote 0");
    let key = first["items"][0]["id"].as_str().unwrap();
    let page = list(&c, &topic.id, 0, Some(key))?;
    assert_eq!(page["items"].as_array().unwrap().len(), 20);
    assert_eq!(page["next_offset"], 20);
    assert!(page["items"][1]["open_url"]
        .as_str()
        .unwrap()
        .ends_with("#issuecomment-1"));
    assert_eq!(
        list(&c, &topic.id, 20, Some(key))?["items"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    add(
        &c,
        &topic.id,
        "https://github.com/owner/repo/issues/1",
        None,
    )?;
    assert_eq!(list(&c, &topic.id, 0, None)?["evidence_count"], 23);
    c.execute("UPDATE radar_sources SET removed=1 WHERE id='s'", [])?;
    assert_eq!(list(&c, &topic.id, 0, None)?["target_count"], 1);
    let mut board = json!({"topics":[{"id":topic.id}]});
    summaries(&c, &json!([topic.id]).to_string(), &mut board)?;
    assert_eq!(board["topics"][0]["source_summary"]["evidence_count"], 23);
    assert!(board["topics"][0]["source_summary"]["primary"]
        .get("excerpt")
        .is_none());
    Ok(())
}

#[test]
fn manual_links_are_scoped_idempotent_and_survive_restart() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = Db::open(&path, dir.path())?;
    let a = db.topics().topic("inspiration", "A")?;
    let b = db.topics().topic("inspiration", "B")?;
    {
        let c = db.0.lock().unwrap();
        assert!(add(&c, &a.id, "javascript:alert(1)", None).is_err());
        add(
            &c,
            &a.id,
            "https://example.com/report?utm_source=test",
            None,
        )?;
        add(&c, &a.id, "https://example.com/report", None)?;
        let page = list(&c, &a.id, 0, None)?;
        assert_eq!(page["target_count"], 1);
        let id = page["items"][0]["manual_id"].as_str().unwrap();
        remove(&c, &b.id, id)?;
        assert_eq!(list(&c, &a.id, 0, None)?["target_count"], 1);
        assert_eq!(list(&c, &b.id, 0, None)?["target_count"], 0);
    }
    drop(db);
    let db = Db::open(&path, dir.path())?;
    let c = db.0.lock().unwrap();
    let page = list(&c, &a.id, 0, None)?;
    assert_eq!(page["target_count"], 1);
    remove(&c, &a.id, page["items"][0]["manual_id"].as_str().unwrap())?;
    assert_eq!(list(&c, &a.id, 0, None)?["target_count"], 0);
    Ok(())
}

#[test]
fn chat_capture_is_atomic_and_keeps_quote_with_explicit_chat_fallback() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Db::open(&dir.path().join("db"), dir.path())?;
    let input = |platform: &str| -> NewTopic {
        serde_json::from_value(json!({"project_id":"inspiration","title":"Feedback","source":{"platform":platform,"account":"default","target":"oc_chat","external_id":"om_message","excerpt":"原始反馈"}})).unwrap()
    };
    assert!(db.topics().draft(&input("unknown")).is_err());
    assert_eq!(db.snapshot()?["topics"].as_array().unwrap().len(), 0);
    let topic = db.topics().draft(&input("feishu"))?;
    let c = db.0.lock().unwrap();
    let page = list(&c, &topic.id, 0, None)?;
    let item = &page["items"][0];
    assert_eq!(item["excerpt"], "原始反馈");
    assert!(item["manual_id"].is_null());
    assert!(item["open_url"].is_null());
    assert!(item["fallback_url"]
        .as_str()
        .unwrap()
        .contains("openChatId=oc_chat"));
    remove(
        &c,
        &topic.id,
        item["item_id"]
            .as_str()
            .unwrap()
            .strip_prefix("link:")
            .unwrap(),
    )?;
    assert_eq!(list(&c, &topic.id, 0, None)?["target_count"], 1);
    Ok(())
}

#[test]
fn v3_upgrade_preserves_existing_topics() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let db = Db::open(&path, dir.path())?;
    let topic = db.topics().topic("inspiration", "Existing")?;
    db.rewind_bot_jobs()?;
    db.0.lock().unwrap().execute_batch("DROP VIEW topic_source_groups; DROP VIEW topic_source_items; DROP TABLE topic_links; DROP INDEX topic_worktree_path; ALTER TABLE topics DROP COLUMN worktree_path; ALTER TABLE topics DROP COLUMN worktree_root; DROP TABLE worktree_settings; ALTER TABLE projects DROP COLUMN icon; PRAGMA user_version=3;")?;
    drop(db);
    let db = Db::open(&path, dir.path())?;
    assert_eq!(db.snapshot()?["topics"][0]["id"], topic.id);
    assert_eq!(
        list(&db.0.lock().unwrap(), &topic.id, 0, None)?["target_count"],
        0
    );
    Ok(())
}

#[test]
fn lark_group_links_open_in_lark() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Db::open(&dir.path().join("db"), dir.path())?;
    let input: NewTopic = serde_json::from_value(
        json!({"project_id":"inspiration","title":"Lark","source":{"platform":"feishu","account":"lark","target":"oc_team","external_id":"om_msg","excerpt":"Feedback"}}),
    )?;
    let topic = db.topics().draft(&input)?;
    let c = db.0.lock().unwrap();
    let item = &list(&c, &topic.id, 0, None)?["items"][0];
    assert_eq!(item["platform"], "lark");
    assert_eq!(
        item["fallback_url"],
        "https://applink.larksuite.com/client/chat/open?openChatId=oc_team"
    );
    Ok(())
}
