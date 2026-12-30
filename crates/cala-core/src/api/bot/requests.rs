// A connector targets a user item, not the latest response on a reusable home.
use super::*;
use axum::extract::Path;
use tokio::sync::oneshot;

// Piggyback on the connector's existing per-command poll. Only the worker
// knows the chat and its credentials. History never enters the Bot timeline.
pub(crate) struct ContextRead {
    request: String,
    page: Page,
    reply: oneshot::Sender<Value>,
}
pub(crate) type ContextReads = std::sync::Mutex<std::collections::HashMap<String, ContextRead>>;

#[derive(serde::Deserialize, serde::Serialize)]
pub(super) struct Page {
    cursor: Option<String>,
    scope: Option<String>,
    attachment: Option<String>,
}

// Corrections stay on the original card. A delegate also keeps its anchor
// when a new request starts on the same home.
pub(super) fn anchor(db: &Connection, flow: &str) -> rusqlite::Result<Option<String>> {
    db.query_row(
        "SELECT coalesce(json_extract(first.data,'$.anchor'),
         (SELECT id FROM bot_items WHERE flow=f.id AND kind='user'
          AND json_extract(data,'$.dispatch') IS NULL ORDER BY seq DESC LIMIT 1))
         FROM bot_flows f JOIN bot_items first ON first.id=f.id
         WHERE f.id=? AND json_extract(f.settings,'$.feishu.conversation') IS NOT NULL",
        [flow],
        |r| r.get(0),
    )
    .optional()
}

pub(super) async fn context(
    State(app): State<Arc<App>>,
    axum::Extension(bot): axum::Extension<BotTurn>,
    Query(page): Query<Page>,
) -> ApiResult {
    let request = anchor(&app.db.0.lock().unwrap(), &bot.flow)
        .map_err(anyhow::Error::from)?
        .context("This turn has no connected chat")?;
    if page.scope.as_deref().is_some_and(|s| s != "ambient")
        || (page.attachment.is_some() && (page.scope.is_some() || page.cursor.is_some()))
    {
        return Err(anyhow::anyhow!("Invalid chat context options").into());
    }
    let timeout = if page.attachment.is_some() { 36 } else { 18 };
    let read = uuid();
    let (reply, rx) = oneshot::channel();
    app.bot_context_reads.lock().unwrap().insert(
        read.clone(),
        ContextRead {
            request,
            page,
            reply,
        },
    );
    let result = tokio::time::timeout(std::time::Duration::from_secs(timeout), rx).await;
    app.bot_context_reads.lock().unwrap().remove(&read);
    let mut page = result
        .context("Chat history request timed out")?
        .context("Connector disconnected")?;
    if let Some(file) = page.get("file") {
        let file: crate::attachments::Attachment =
            serde_json::from_value(file.clone()).context("Invalid attachment")?;
        let path = file.path(&app.data)?;
        if path.is_file() {
            page["path"] = json!(path);
        }
    }
    Ok(Json(page))
}

pub(super) async fn complete(
    State(app): State<Arc<App>>,
    Path(read): Path<String>,
    Json(page): Json<Value>,
) -> ApiResult {
    if let Some(call) = app.bot_context_reads.lock().unwrap().remove(&read) {
        let _ = call.reply.send(page);
    }
    Ok(Json(json!({})))
}

struct Part {
    flow: String,
    state: String,
    reply: Option<String>,
    owned: bool,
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
           AND b.seq<s.stop AND b.kind IN ('show','ask','error') ORDER BY seq DESC LIMIT 1),
          EXISTS(SELECT 1 FROM request r WHERE r.target IS NULL AND (r.flow=f.id OR r.flow=f.parent))
        FROM spans s JOIN bot_flows f ON f.id=s.flow ORDER BY s.child,s.start")?;
    let rows = stmt.query_map([id], |r| {
        Ok(Part {
            flow: r.get(0)?,
            state: r.get(1)?,
            reply: r.get(2)?,
            owned: r.get(3)?,
        })
    })?;
    let rows = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    ensure!(!rows.is_empty(), "Unknown Bot request");
    Ok(rows)
}

fn outcome(db: &Connection, id: &str, streams: &Streams) -> Result<Value> {
    let parts = parts(db, id)?;
    // A child may need an answer while the foreground is still running.
    // Present requests in order on the same card, including after a reconnect.
    if let Some(p) = parts
        .iter()
        .filter(|p| p.owned && matches!(p.state.as_str(), "running" | "waiting"))
        .min_by_key(|p| p.state != "waiting")
    {
        let mut result = json!({"state":p.state,"pending":true,"flow":p.flow});
        if p.state == "waiting" {
            let request:Option<String> = db.query_row(
                "SELECT json_set(data,'$.id',id) FROM bot_items WHERE flow=? AND kind='ask'
                AND pending AND signature IS NULL AND json_type(data,'$.provider') IS NULL ORDER BY seq LIMIT 1",
                [&p.flow], |r| r.get(0)).optional()?;
            if let Some(request) = request {
                result["request"] = serde_json::from_str(&request)?;
            }
        } else {
            result["draft"] = json!(streams.draft(&p.flow));
            let step: Option<String> = db.query_row(
                "SELECT json_extract(progress,'$.step') FROM bot_flows WHERE id=?",
                [&p.flow],
                |r| r.get(0),
            )?;
            result["step"] = json!(step);
        }
        return Ok(result);
    }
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
    let mut result = {
        let db = app.db.0.lock().unwrap();
        let mut result = outcome(&db, &id, &app.bot_streams)?;
        if let Some(activity) = activity::load(&db, &id)? {
            result["activity"] = activity;
        }
        result
    };
    if result["pending"] == true {
        let mut reads = app.bot_context_reads.lock().unwrap();
        reads.retain(|_, call| !call.reply.is_closed());
        if let Some((read, call)) = reads.iter().find(|(_, call)| call.request == id) {
            result["context"] = json!(call.page);
            result["context"]["read"] = json!(read);
        }
    }
    Ok(Json(result))
}

pub(super) async fn stop(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    let mut db = app.db.0.lock().unwrap();
    let tx = db.transaction().map_err(anyhow::Error::from)?;
    let mut stopped = vec![];
    // Never stop the unrelated job that accepted a forwarded correction.
    for p in parts(&tx, &id)? {
        if p.owned && matches!(p.state.as_str(), "running" | "waiting") {
            jobs::stop_in(&tx, &p.flow)?;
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
    fn outcome(db: &Connection, id: &str) -> Result<Value> {
        super::outcome(db, id, &Streams::default())
    }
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
