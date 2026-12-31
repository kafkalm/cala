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
pub(super) fn active(db: &Connection, flow: &str) -> rusqlite::Result<Option<String>> {
    db.query_row("SELECT anchor FROM bot_current WHERE flow=?", [flow], |r| {
        r.get(0)
    })
    .optional()
}

pub(super) fn anchor(db: &Connection, flow: &str, method: &str) -> Result<Option<String>> {
    let settings: String =
        db.query_row("SELECT settings FROM bot_flows WHERE id=?", [flow], |r| {
            r.get(0)
        })?;
    let channel = Channel::of(&serde_json::from_str(&settings)?);
    if !channel.has(method) || !channel.has("send") {
        return Ok(None);
    }
    Ok(active(db, flow)?)
}

pub(super) async fn context(
    State(app): State<Arc<App>>,
    axum::Extension(bot): axum::Extension<BotTurn>,
    Query(page): Query<Page>,
) -> ApiResult {
    let request = anchor(&app.db.0.lock().unwrap(), &bot.flow, "context")?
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
    // Use submission order to find later turns, then activation to bound their
    // output. A stopped turn can share its activation cursor with the next one.
    // A forwarded correction has no user item on the receiving flow.
    let mut stmt=db.prepare("
        WITH request AS (
          SELECT id,flow,seq,coalesce(json_extract(data,'$.anchor'),id) owner,json_extract(data,'$.forward') target,json_extract(data,'$.terminal') terminal,
            json_extract(data,'$.dispatch') dispatch,coalesce(json_extract(data,'$.deliveredAfter'),json_extract(data,'$.startedAfter')) delivered
          FROM bot_items WHERE id=?1 AND kind IN ('user','assignment')
        ), starts AS (
          SELECT coalesce(target,flow) flow,CASE WHEN target IS NULL THEN seq ELSE 0 END entry,
            coalesce(delivered,seq) start,dispatch,terminal,0 child FROM request
          UNION ALL
          SELECT f.id,b.seq,b.seq,NULL,json_extract(b.data,'$.terminal'),1 FROM request r JOIN bot_flows f ON f.parent=r.flow
          JOIN bot_items b ON b.id=f.id WHERE coalesce(json_extract(b.data,'$.anchor'),f.parent)=r.id
        ), spans AS (
          SELECT *,coalesce((SELECT min(coalesce(json_extract(n.data,'$.startedAfter')+1,n.seq))
            FROM bot_items n WHERE n.flow=s.flow AND n.seq>s.entry
            AND coalesce(json_extract(n.data,'$.startedAfter')+1,n.seq)>s.start AND n.kind='user' AND (json_extract(n.data,'$.dispatch') IS NULL OR json_extract(n.data,'$.forward') IS NOT NULL)),9223372036854775807) stop
          FROM starts s
        )
        SELECT f.id,CASE WHEN s.dispatch IN ('queued','next','unsent') THEN s.dispatch
          WHEN s.stop<9223372036854775807 THEN coalesce(s.terminal,'idle') ELSE f.state END,
          (SELECT CASE WHEN kind='show' THEN text END FROM bot_items b WHERE b.flow=f.id AND b.seq>s.start
           AND b.seq<s.stop AND b.kind IN ('show','ask','error')
           AND (b.anchor IS NULL OR b.anchor=(SELECT owner FROM request) OR (SELECT target FROM request) IS NOT NULL) ORDER BY seq DESC LIMIT 1),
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

pub(super) fn outcome(db: &Connection, id: &str, streams: Option<&Streams>) -> Result<Value> {
    let parts = parts(db, id)?;
    // A child may need an answer while the foreground is still running.
    // Present requests in order on the same card, including after a reconnect.
    if let Some(p) = parts
        .iter()
        .filter(|p| p.owned && matches!(p.state.as_str(), "running" | "waiting"))
        .min_by_key(|p| p.state != "waiting")
    {
        let mut result = json!({"state":p.state,"pending":true,"flow":p.flow});
        let Some(streams) = streams else {
            return Ok(result);
        };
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
    // A reply to a single worker can continue that thread. A combined
    // delivery keeps the dispatcher as the target.
    let target = parts
        .get(1)
        .filter(|p| parts.len() == 2 && p.owned)
        .map(|p| &p.flow);
    Ok(json!({"state":"idle","pending":false,"reply":replies.join("\n\n"),"flow":target}))
}

#[derive(serde::Deserialize)]
pub(super) struct Target {
    id: String,
    platform: Option<String>,
    account: Option<String>,
}

impl Target {
    // Use the immutable input, never the channel of the latest turn on this flow.
    fn channel(&self, db: &Connection) -> Result<Channel> {
        let raw: String = db.query_row(
            "SELECT signature FROM bot_items WHERE id=? AND kind='user'",
            [&self.id],
            |r| r.get(0),
        )?;
        let input: Value = serde_json::from_str(&raw)?;
        let channel = Channel::of(&input);
        let a = &channel.descriptor()["address"];
        ensure!(
            input["appendTo"].is_null()
                && channel.has("send")
                && a["platform"] == self.platform.as_deref().unwrap_or("feishu")
                && (a["account"] == self.account.as_deref().unwrap_or("default")
                    || (input["channel"].is_null() && !input["feishu"].is_null())),
            "Request does not belong to this connector"
        );
        Ok(channel)
    }
}

pub(super) async fn result(State(app): State<Arc<App>>, Path(target): Path<Target>) -> ApiResult {
    let id = &target.id;
    let mut result = {
        let db = app.db.0.lock().unwrap();
        let channel = target.channel(&db)?;
        let mut result = outcome(&db, id, Some(&app.bot_streams))?;
        if channel.has("update") {
            if let Some(activity) = activity::load(&db, id)? {
                result["activity"] = activity;
            }
        } else if let Some(fields) = result.as_object_mut() {
            fields.remove("step");
            fields.remove("draft");
        }
        result
    };
    if result["pending"] == true {
        let mut reads = app.bot_context_reads.lock().unwrap();
        reads.retain(|_, call| !call.reply.is_closed());
        if let Some((read, call)) = reads.iter().find(|(_, call)| &call.request == id) {
            result["context"] = json!(call.page);
            result["context"]["read"] = json!(read);
        }
    }
    Ok(Json(result))
}

pub(super) async fn stop(State(app): State<Arc<App>>, Path(target): Path<Target>) -> ApiResult {
    let mut db = app.db.0.lock().unwrap();
    let tx = db.transaction().map_err(anyhow::Error::from)?;
    let channel = target.channel(&tx)?;
    if !(channel.duplex() && channel.has("stop")) {
        return Err(anyhow::anyhow!("Stop unavailable on this channel").into());
    }
    let mut stopped = vec![];
    let mut resume = Vec::new();
    // Never stop the unrelated job that accepted a forwarded correction.
    for p in parts(&tx, &target.id)? {
        if p.owned && p.state == "queued" {
            jobs::mark(&tx, &target.id, "unsent")?;
            stopped.push(p.flow);
        } else if p.owned && matches!(p.state.as_str(), "running" | "waiting") {
            if jobs::stop_in(&tx, &p.flow)?.1 {
                resume.push(p.flow.clone());
            }
            stopped.push(p.flow);
        }
    }
    tx.commit().map_err(anyhow::Error::from)?;
    for flow in resume {
        agent::start(app.clone(), flow);
    }
    jobs::changed(&app);
    Ok(Json(json!({"stopped":stopped})))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn outcome(db: &Connection, id: &str) -> Result<Value> {
        super::outcome(db, id, Some(&Streams::default()))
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
    fn queued_turns_begin_after_the_previous_reply() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = crate::sqlite::Db::open(std::path::Path::new(":memory:"), dir.path())?;
        let db = db.0.lock().unwrap();
        db.execute_batch(
            r#"
            INSERT INTO bot_flows(id,settings,state) VALUES('home','{}','running');
            INSERT INTO bot_items(id,flow,kind,text) VALUES('home','home','user','first');
        "#,
        )?;
        for i in 1..=20 {
            db.execute(
                "INSERT INTO bot_items(id,flow,kind,text,signature,data)
                VALUES(?,'home','user','queued',?,json_object('separate',1,'dispatch','queued'))",
                params![i.to_string(), json!({"id":i,"flow":"home"}).to_string()],
            )?;
        }
        assert!(jobs::queued(&db, "home", "queued")?.is_empty());
        for i in 0..=20 {
            let id = if i == 0 {
                "home".to_owned()
            } else {
                i.to_string()
            };
            assert_eq!(active(&db, "home")?.as_ref(), Some(&id));
            assert_eq!(outcome(&db, &id)?["state"], "running");
            if i == 1 {
                // Stop before emitting a single event.
                assert!(next_request(&db, "home", "stopped")?);
                continue;
            }
            db.execute(
                "INSERT INTO bot_items(flow,kind,text) VALUES('home','show',?)",
                [i.to_string()],
            )?;
            assert_eq!(next_request(&db, "home", "idle")?, i < 20);
        }
        db.execute("UPDATE bot_flows SET state='idle' WHERE id='home'", [])?;
        assert_eq!(outcome(&db, "home")?["reply"], "0");
        assert_eq!(outcome(&db, "1")?["state"], "stopped");
        for i in 2..=20 {
            assert_eq!(outcome(&db, &i.to_string())?["reply"], i.to_string());
        }
        Ok(())
    }
    #[test]
    fn forwarded_queue_follows_the_receiving_flow_on_restart() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("bot.db");
        {
            let db = crate::sqlite::Db::open(&path, dir.path())?;
            db.0.lock().unwrap().execute_batch(r#"
                INSERT INTO bot_flows(id,settings,state) VALUES('home','{}','idle'),('worker','{}','waiting');
                INSERT INTO bot_items(id,flow,kind,text,data) VALUES
                  ('worker','worker','user','report',NULL),
                  ('home','home','user','iOS','{"forward":"worker","dispatch":"queued"}'),
                  ('relay','worker','relay','iOS','{"source":"home","dispatch":"queued"}');
                INSERT INTO bot_items(id,flow,kind,text,data,pending)
                  VALUES('ask','worker','ask','which week?','{"interaction":{"kind":"question"}}',1);
            "#)?;
        }
        let db = crate::sqlite::Db::open(&path, dir.path())?;
        let db = db.0.lock().unwrap();
        assert_eq!(outcome(&db, "home")?["state"], "queued");
        assert_eq!(jobs::queued(&db, "worker", "queued")?.len(), 1);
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
