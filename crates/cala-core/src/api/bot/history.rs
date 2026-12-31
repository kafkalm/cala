use super::*;
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct Filter {
    tab: Option<String>,
    q: Option<String>,
    before: Option<i64>,
    limit: Option<usize>,
    flow: Option<String>,
    project: Option<String>,
    anchor: Option<String>,
    after: Option<i64>,
    track: Option<String>,
    changes: Option<i64>,
}

fn page(db: &Connection, f: Filter) -> Result<Value> {
    let limit = f.limit.unwrap_or(40).clamp(1, 100);
    let tab = match f.tab.as_deref() {
        Some("decisions") => "AND b.decision",
        Some("following") => {
            "AND w.topic IS NOT NULL AND b.seq=(SELECT max(seq) FROM bot_items WHERE topic=b.topic AND kind IN ('follow','notice'))"
        }
        Some("pending") => "AND b.pending",
        Some("chat") => {
            "AND ((b.flow IS NOT NULL AND b.kind NOT IN ('assignment','relay')) OR b.kind='notice')"
        }
        _ if f.flow.is_some() => "",
        _ => "AND b.kind NOT IN ('assignment','relay')",
    };
    // Bind the optional flow directly to keep the (flow,seq) index usable on large hosts.
    let scope = if f.flow.is_some() {
        "AND b.flow=?2"
    } else {
        ""
    };
    let (direction, order) = if f.after.is_some() {
        (">", "ASC")
    } else {
        ("<", "DESC")
    };
    let sql=format!("SELECT b.seq,b.id,b.at,b.flow,b.kind,b.text,b.project,b.topic,CASE WHEN b.task NOT IN (SELECT task_id FROM session_trash) THEN b.task END,b.data,b.answer,b.pending,b.decision,
        f.state,p.name,o.title,w.unread,w.topic IS NOT NULL,sp.space_id
        FROM bot_items b LEFT JOIN bot_flows f ON b.flow=f.id
        LEFT JOIN projects p ON p.id=b.project LEFT JOIN topics o ON o.id=b.topic
        LEFT JOIN bot_watches w ON w.topic=b.topic LEFT JOIN space_projects sp ON sp.project_id=b.project
        WHERE b.seq{direction}?1 {scope}
        AND (b.id NOT GLOB 'session-*' OR b.task NOT IN (SELECT task_id FROM session_trash)) AND (?5 IS NULL OR b.project=?5)
        AND (?3='' OR instr(lower(b.text||' '||coalesce(p.name,'')||' '||coalesce(o.title,'')||' '||coalesce(b.data,'')||' '||coalesce(b.answer,'')),lower(?3))>0)
        {tab} ORDER BY b.seq {order} LIMIT ?4");
    let mut stmt = db.prepare(&sql)?;
    let before = match f.anchor {
        Some(id) => db.query_row("SELECT seq+1 FROM bot_items WHERE id=?", [id], |r| r.get(0))?,
        None => f.after.or(f.before).unwrap_or(i64::MAX),
    };
    let mut rows = stmt.query(params![
        before,
        f.flow,
        f.q.as_deref().unwrap_or("").trim(),
        limit + 1,
        f.project
    ])?;
    let mut items = vec![];
    while let Some(row) = rows.next()? {
        let s = |n: usize| row.get::<_, Option<String>>(n);
        let parse = |n| -> Result<Option<Value>> {
            Ok(s(n)?.as_deref().map(serde_json::from_str).transpose()?)
        };
        items.push(json!({"seq":row.get::<_,i64>(0)?,"id":s(1)?,"at":row.get::<_,i64>(2)?,"flow":s(3)?,"kind":s(4)?,"text":s(5)?,
          "project":s(6)?,"topic":s(7)?,"task":s(8)?,"data":parse(9)?,"answer":parse(10)?,"pending":row.get::<_,bool>(11)?,"decision":row.get::<_,bool>(12)?,
          "state":s(13)?,"projectName":s(14)?,"topicTitle":s(15)?,"unread":row.get::<_,Option<bool>>(16)?.unwrap_or(false),"watching":row.get::<_,bool>(17)?,"space":s(18)?}));
    }
    let next = if items.len() > limit {
        items.pop();
        Some(items[limit - 1]["seq"].clone())
    } else {
        None
    };
    let mut result = json!({"items":items,"next":next});
    if f.tab.as_deref() == Some("chat") {
        let ids = Value::Array(
            items
                .iter()
                .flat_map(|i| [i["flow"].as_str(), i["id"].as_str()])
                .flatten()
                .chain(f.flow.as_deref())
                .chain(f.track.as_deref().into_iter().flat_map(|s| s.split(',')))
                .map(Value::from)
                .collect(),
        );
        result["jobs"] = jobs::rows(db, Some(&ids), None)?.into();
        if f.before.is_none() && f.after.is_none() && f.flow.is_none() {
            result["active"] = jobs::rows(db, None, None)?.into();
        }
    }
    Ok(result)
}

pub(super) async fn list(State(app): State<Arc<App>>, Query(filter): Query<Filter>) -> ApiResult {
    let version = *app.bot_revision.borrow();
    let db = app.db.0.lock().unwrap();
    let inbox = filter.tab.as_deref() == Some("unread");
    let tail = filter.tab.as_deref() == Some("chat")
        && filter.before.is_none()
        && filter.after.is_none()
        && filter.anchor.is_none()
        && filter.flow.is_none()
        && filter.q.is_none();
    let changes = filter.changes;
    let mut result = if inbox {
        json!({"items":[],"version":version})
    } else {
        changes_page(&db, filter, changes, version)?
    };
    if inbox || tail {
        result["unread"] = json!(unread(&db)?);
    }
    Ok(Json(result))
}

fn unread(db: &Connection) -> Result<Vec<String>> {
    let mut stmt = db.prepare("SELECT item FROM bot_unread")?;
    let ids = stmt.query_map([], |row| row.get(0))?;
    Ok(ids.collect::<rusqlite::Result<_>>()?)
}

fn mark_read(db: &Connection, ids: &[String]) -> Result<usize> {
    let tx = db.unchecked_transaction()?;
    let ids = serde_json::to_string(ids)?;
    // An older notice must never acknowledge a newer transition on that Topic.
    tx.execute(
        "UPDATE bot_watches SET unread=0 WHERE unread AND
         (SELECT id FROM bot_items WHERE topic=bot_watches.topic AND kind IN ('follow','notice')
          ORDER BY seq DESC LIMIT 1) IN (SELECT value FROM json_each(?))",
        [&ids],
    )?;
    let count = tx.execute(
        "DELETE FROM bot_unread WHERE item IN (SELECT value FROM json_each(?))",
        [ids],
    )?;
    tx.commit()?;
    Ok(count)
}

pub(super) async fn read(State(app): State<Arc<App>>, Json(ids): Json<Vec<String>>) -> ApiResult {
    let count = mark_read(&app.db.0.lock().unwrap(), &ids)?;
    if count > 0 {
        jobs::changed(&app);
    }
    Ok(Json(json!({"read":count})))
}
fn changes_page(
    db: &Connection,
    filter: Filter,
    changes: Option<i64>,
    version: u64,
) -> Result<Value> {
    let mut result = page(db, filter)?;
    let high: i64 = db.query_row(
        "SELECT coalesce(max(revision),0) FROM bot_changes",
        [],
        |r| r.get(0),
    )?;
    result["watermark"] = json!(high);
    if let Some(from) = changes {
        let mut stmt = db.prepare(
            "SELECT c.revision, c.item, b.flow, b.seq
             FROM bot_changes c LEFT JOIN bot_items b ON c.item = b.id
             WHERE c.revision > ? ORDER BY c.revision LIMIT 201",
        )?;
        let mut changed = stmt
            .query_map([from], |r| {
                Ok(json!({
                    "revision": r.get::<_, i64>(0)?,
                    "id": r.get::<_, String>(1)?,
                    "flow": r.get::<_, Option<String>>(2)?,
                    "seq": r.get::<_, Option<i64>>(3)?,
                }))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if changed.len() > 200 {
            changed.pop();
            result["watermark"] = changed[199]["revision"].clone();
        }
        result["changes"] = Value::Array(changed);
    }
    result["version"] = version.into();
    Ok(result)
}

fn following(db: &Connection) -> Result<Value> {
    let mut stmt = db.prepare(
        "SELECT w.topic,w.status,w.unread,o.title FROM bot_watches w JOIN topics o ON o.id=w.topic",
    )?;
    let watches=stmt.query_map([],|r|Ok(json!({"topic":r.get::<_,String>(0)?,"status":r.get::<_,String>(1)?,"unread":r.get::<_,bool>(2)?,"title":r.get::<_,String>(3)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
    // A window executing a tool needs no answer from the user.
    let pending: i64 = db.query_row(
        "SELECT count(*) FROM bot_items WHERE pending AND kind='ask'",
        [],
        |r| r.get(0),
    )?;
    Ok(json!({"watches":watches,"pending":pending}))
}

pub(super) async fn watches(State(app): State<Arc<App>>) -> ApiResult {
    Ok(Json(following(&app.db.0.lock().unwrap())?))
}

fn change(app: &App, b: &Value) -> Result<Value> {
    let mut db = app.db.0.lock().unwrap();
    let tx = db.transaction()?;
    let topic = b["topic"].as_str().context("Missing topic")?;
    if b["read"]==true{
        tx.execute("DELETE FROM bot_unread WHERE item=(SELECT id FROM bot_items WHERE topic=? AND kind IN ('follow','notice') ORDER BY seq DESC LIMIT 1)",[topic])?;
        tx.execute("UPDATE bot_watches SET unread=0 WHERE topic=?",[topic])?;
    }else if b["enabled"]==false{
        tx.execute("DELETE FROM bot_watches WHERE topic=?",[topic])?;
    }else if tx.execute("INSERT OR IGNORE INTO bot_watches(topic,status) SELECT id,status FROM topic_states WHERE id=?",[topic])?!=0{
        tx.execute("INSERT INTO bot_items(kind,text,project,topic) SELECT 'follow',title,project_id,id FROM topics WHERE id=?",[topic])?;
    }else{
        ensure!(tx.query_row("SELECT EXISTS(SELECT 1 FROM bot_watches WHERE topic=?)",[topic],|r|r.get::<_,bool>(0))?,"Unknown Topic");
    }
    tx.commit()?;
    jobs::changed(app);
    following(&db)
}

pub(super) async fn watch(State(app): State<Arc<App>>, Json(b): Json<Value>) -> ApiResult {
    Ok(Json(change(&app, &b)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Result<Connection> {
        let db = crate::sqlite::Db::open(
            std::path::Path::new(":memory:"),
            std::path::Path::new("/tmp"),
        )?;
        let db = db.0.into_inner().unwrap();
        db.execute_batch("INSERT INTO topics(id,project_id,title) VALUES('t','inspiration','Login');
          INSERT INTO tasks(id,topic_id,title,prompt,status,permission_mode) VALUES('a','t','Build','input','running','ask_for_approval');")?;
        Ok(db)
    }

    #[test]
    fn only_deliveries_count_and_reads_can_skip_entries() -> Result<()> {
        let db = sample()?;
        db.execute_batch(
            "INSERT INTO bot_flows(id,settings,state,parent) VALUES
                ('home','{}','running',NULL),('child','{}','running','home');
             INSERT INTO bot_items(id,flow,kind,text) VALUES
                ('u','home','user','hello'),('child','child','assignment','work'),
                ('c','home','client','receipt'),('f','child','file','attachment'),
                ('r','child','relay','progress'),('a','home','show','reply');
             UPDATE bot_flows SET progress='working' WHERE id='child';
             UPDATE bot_items SET text='final reply' WHERE id='a';",
        )?;
        assert_eq!(unread(&db)?, ["a"]);
        db.execute_batch(
            "INSERT INTO bot_items(id,flow,kind,text) VALUES('b','child','show','done');
             UPDATE bot_flows SET state='idle';
             INSERT OR IGNORE INTO bot_items(id,flow,kind,text) VALUES('b','child','show','done');",
        )?;
        assert_eq!(unread(&db)?.len(), 2);
        assert_eq!(mark_read(&db, &["b".into(), "b".into()])?, 1);
        assert_eq!(unread(&db)?, ["a"]);
        assert_eq!(mark_read(&db, &["b".into()])?, 0);
        assert_eq!(mark_read(&db, &["a".into()])?, 1);
        assert!(unread(&db)?.is_empty());
        Ok(())
    }

    #[test]
    fn upgrade_keeps_only_known_unread_notices() -> Result<()> {
        let db = sample()?;
        db.execute_batch(
            "DROP TRIGGER bot_delivery;
             DROP TABLE bot_unread;
             INSERT INTO bot_flows(id,settings,state) VALUES('home','{}','idle');
             INSERT INTO bot_items(flow,kind,text) VALUES('home','show','old reply');
             INSERT INTO bot_watches(topic,status) VALUES('t','working');
             UPDATE tasks SET status='completed';",
        )?;
        db.execute_batch(include_str!("unread.sql"))?;
        let first = unread(&db)?;
        assert_eq!(first.len(), 1);
        db.execute_batch(
            "UPDATE tasks SET status='running'; UPDATE tasks SET status='completed';",
        )?;
        assert_eq!(unread(&db)?.len(), 2);
        mark_read(&db, &first)?;
        assert_eq!(unread(&db)?.len(), 1);
        assert_eq!(following(&db)?["watches"][0]["unread"], true);
        Ok(())
    }

    #[test]
    fn decisions_keep_only_public_interactions() -> Result<()> {
        let db = sample()?;
        for secret in [false, true] {
            let id = if secret { "private" } else { "normal" };
            let question = json!({"id":id,"interaction":{"kind":"question","questions":[{"id":"q0","secret":secret,"text":"method"}]}});
            let answer = json!({"id":id,"reply":{"kind":"question","answers":[{"question_id":"q0","text":id}]}});
            db.execute(
                "INSERT INTO events(task_id,kind,payload) VALUES('a','request.pending',?)",
                [question.to_string()],
            )?;
            db.execute(
                "INSERT INTO events(task_id,kind,payload) VALUES('a','request.answered',?)",
                [answer.to_string()],
            )?;
        }
        let filter = |tab: &str| Filter {
            tab: Some(tab.into()),
            after: None,
            track: None,
            changes: None,
            anchor: None,
            q: None,
            before: None,
            limit: None,
            flow: None,
            project: None,
        };
        let result = page(&db, filter("decisions"))?;
        assert_eq!(result["items"].as_array().unwrap().len(), 1);
        assert_eq!(result["items"][0]["data"]["id"], "normal");
        assert!(!page(&db, filter("all"))?.to_string().contains("private"));
        db.execute(
            "INSERT INTO session_trash(task_id,was_entry) VALUES('a',0)",
            [],
        )?;
        assert_eq!(page(&db, filter("decisions"))?["items"], json!([]));
        db.execute("DELETE FROM session_trash WHERE task_id='a'", [])?;
        assert_eq!(page(&db, filter("decisions"))?["items"], result["items"]);
        Ok(())
    }

    #[test]
    fn watch_transitions_and_stable_page_boundaries() -> Result<()> {
        let db = sample()?;
        db.execute_batch(
            "INSERT INTO bot_watches(topic,status) VALUES('t','working');
            UPDATE tasks SET status='needs_input';
            UPDATE tasks SET status='needs_input';",
        )?;
        assert_eq!(following(&db)?["watches"][0]["unread"], true);
        assert!(unread(&db)?.is_empty());
        let filter = |before| Filter {
            tab: None,
            after: None,
            track: None,
            changes: None,
            anchor: None,
            q: Some("login".into()),
            before,
            limit: Some(1),
            flow: None,
            project: None,
        };
        let first = page(&db, filter(None))?;
        assert_eq!(first["items"][0]["kind"], "notice");
        db.execute("UPDATE tasks SET status='completed'", [])?;
        let notices = unread(&db)?;
        assert_eq!(notices.len(), 1);
        mark_read(&db, &[first["items"][0]["id"].as_str().unwrap().into()])?;
        assert_eq!(following(&db)?["watches"][0]["unread"], true);
        mark_read(&db, &notices)?;
        assert_eq!(following(&db)?["watches"][0]["unread"], false);
        assert!(unread(&db)?.is_empty());
        let second = page(&db, filter(first["next"].as_i64()))?;
        assert_eq!(second["items"][0]["kind"], "topic");
        assert_eq!(following(&db)?["watches"][0]["status"], "done");
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM bot_items WHERE kind='notice'",
                [],
                |r| r.get::<_, i64>(0)
            )?,
            2
        );
        Ok(())
    }
}
