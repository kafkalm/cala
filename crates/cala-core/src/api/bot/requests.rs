// A connector targets a user item, not the latest response on a reusable home.
use super::*;
use axum::extract::Path;

struct Part {
    flow: String,
    state: String,
    reply: Option<String>,
}

fn parts(db: &Connection, id: &str) -> Result<Vec<Part>> {
    // Bound each answer by the next independent request. A forwarded correction
    // belongs to the target turn only once that turn has accepted it.
    let mut stmt=db.prepare("
        WITH request AS (
          SELECT id,flow,seq,json_extract(data,'$.forward') target,
            json_extract(data,'$.dispatch') dispatch,json_extract(data,'$.deliveredAfter') delivered
          FROM bot_items WHERE id=?1 AND kind='user'
        ), starts AS (
          SELECT coalesce(target,flow) flow,coalesce(delivered,seq) start,dispatch,0 child FROM request
          UNION ALL
          SELECT f.id,b.seq,NULL,1 FROM request r JOIN bot_flows f ON f.parent=r.flow
          JOIN bot_items b ON b.id=f.id WHERE json_extract(b.data,'$.anchor')=r.id
        ), spans AS (
          SELECT *,coalesce((SELECT min(seq) FROM bot_items n WHERE n.flow=s.flow AND n.seq>s.start
            AND n.kind='user' AND (json_extract(n.data,'$.dispatch') IS NULL OR json_extract(n.data,'$.forward') IS NOT NULL)),9223372036854775807) stop
          FROM starts s
        )
        SELECT f.id,CASE WHEN s.dispatch IN ('queued','next','unsent') THEN s.dispatch
          WHEN s.stop<9223372036854775807 THEN 'idle' ELSE f.state END,
          (SELECT CASE WHEN kind='show' THEN text END FROM bot_items b WHERE b.flow=f.id AND b.seq>s.start
           AND b.seq<s.stop AND b.kind IN ('show','ask','error') ORDER BY seq DESC LIMIT 1)
        FROM spans s JOIN bot_flows f ON f.id=s.flow ORDER BY s.child,s.start")?;
    let rows = stmt.query_map([id], |r| {
        Ok(Part {
            flow: r.get(0)?,
            state: r.get(1)?,
            reply: r.get(2)?,
        })
    })?;
    let rows = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    ensure!(!rows.is_empty(), "Unknown Bot request");
    Ok(rows)
}

fn outcome(db: &Connection, id: &str) -> Result<Value> {
    let parts = parts(db, id)?;
    if let Some(p) = parts.iter().find(|p| p.state != "idle") {
        return Ok(
            json!({"state":p.state,"pending":matches!(p.state.as_str(),"queued"|"next"|"running"|"waiting"|"stopping")}),
        );
    }
    // A root with delegates only acknowledged the assignment.
    let replies = parts
        .iter()
        .skip(usize::from(parts.len() > 1))
        .filter_map(|p| p.reply.as_deref())
        .collect::<Vec<_>>();
    Ok(json!({"state":"idle","pending":false,"reply":replies.join("\n\n")}))
}

pub(super) async fn result(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    Ok(Json(outcome(&app.db.0.lock().unwrap(), &id)?))
}

pub(super) async fn stop(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    let mut db = app.db.0.lock().unwrap();
    let tx = db.transaction().map_err(anyhow::Error::from)?;
    let mut stopped = vec![];
    // Never stop the unrelated job that accepted a forwarded correction.
    for p in parts(&tx, &id)? {
        if matches!(p.state.as_str(),"running"|"waiting") && tx.query_row(
          "SELECT EXISTS(SELECT 1 FROM bot_items WHERE id=?1 AND json_extract(data,'$.forward') IS NULL
           AND (flow=?2 OR flow=(SELECT parent FROM bot_flows WHERE id=?2)))",
          params![id,p.flow],|r|r.get::<_,bool>(0)).map_err(anyhow::Error::from)? {
            jobs::stop_in(&tx,&p.flow)?;
            stopped.push(p.flow);
        }
    }
    tx.commit().map_err(anyhow::Error::from)?;
    jobs::changed(&app);
    Ok(Json(json!({"stopped":stopped})))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reuse_and_reverse_delegation() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = crate::sqlite::Db::open(std::path::Path::new(":memory:"), dir.path())?;
        let db = db.0.lock().unwrap();
        db.execute_batch(r#"
            INSERT INTO bot_flows(id,settings,state) VALUES('home','{}','running');
            INSERT INTO bot_items(id,flow,kind,text) VALUES('home','home','user','one');
            INSERT INTO bot_flows(id,settings,state,parent) VALUES('child','{}','running','home');
            INSERT INTO bot_items(id,flow,kind,text,data) VALUES('child','child','assignment','work','{"anchor":"home"}');
            INSERT INTO bot_items(flow,kind,text) VALUES('home','show','ack');
            INSERT INTO bot_items(id,flow,kind,text) VALUES('two','home','user','two');
            INSERT INTO bot_items(flow,kind,text) VALUES('home','show','second');
            UPDATE bot_flows SET state='idle' WHERE id='home';
        "#)?;
        assert_eq!(outcome(&db, "two")?["reply"], "second");
        assert_eq!(outcome(&db, "home")?["pending"], true);
        db.execute_batch(
            "INSERT INTO bot_items(flow,kind,text) VALUES('child','show','first');
            UPDATE bot_flows SET state='idle' WHERE id='child';
            INSERT INTO bot_items(id,flow,kind,text) VALUES('three','home','user','three');
            UPDATE bot_flows SET state='running' WHERE id='home';",
        )?;
        assert_eq!(outcome(&db, "home")?["reply"], "first");
        assert_eq!(outcome(&db, "two")?["reply"], "second");
        assert_eq!(outcome(&db, "three")?["pending"], true);
        Ok(())
    }
    #[test]
    fn forwarded_input_requires_delivery_and_a_new_result() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = crate::sqlite::Db::open(std::path::Path::new(":memory:"), dir.path())?;
        let db = db.0.lock().unwrap();
        db.execute_batch(r#"
            INSERT INTO bot_flows(id,settings,state) VALUES('source','{}','idle'),('target','{}','running');
            INSERT INTO bot_items(id,flow,kind,text,data) VALUES
              ('source','source','user','question','{"forward":"target","dispatch":"queued"}'),
              ('relay','target','relay','question','{"source":"source","dispatch":"queued"}');
            INSERT INTO bot_items(flow,kind,text) VALUES('source','show','ack'),('target','show','old');
        "#)?;
        assert_eq!(outcome(&db, "source")?["pending"], true);
        jobs::mark(&db, "relay", "delivered")?;
        assert_eq!(outcome(&db, "source")?["pending"], true);
        db.execute_batch(
            "INSERT INTO bot_items(flow,kind,text) VALUES('target','show','new');
            UPDATE bot_flows SET state='idle' WHERE id='target';",
        )?;
        assert_eq!(outcome(&db, "source")?["reply"], "new");
        Ok(())
    }
}
