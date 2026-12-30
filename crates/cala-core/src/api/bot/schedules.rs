//! Compatibility adapter for previously supported independent Bot schedules.
//! Only the old creation API may select this execution path.
use super::*;
use crate::schedules::history::Filter;
use axum::extract::Extension;
// An unattended run cannot schedule itself or obtain an interactive client.
pub(in crate::api) fn interactive(db: &Connection, bot: &BotTurn) -> bool {
    db.query_row(
        "SELECT schedule IS NULL FROM bot_flows WHERE id=?",
        [&bot.flow],
        |r| r.get(0),
    )
    .unwrap_or(false)
}

fn owner(db: &Connection, bot: Option<Extension<BotTurn>>) -> Result<Option<Value>> {
    let Some(Extension(bot)) = bot else {
        return Ok(None);
    };
    let raw:String=db.query_row("SELECT json_remove(settings,'$.client','$.native_tools','$.review','$.reference','$.since','$.retryFrom')
        FROM bot_flows WHERE id=? AND schedule IS NULL AND state='running' AND token IS NOT NULL",
        [bot.flow],|r|r.get(0)).optional()?.context("Manage schedules from an interactive request")?;
    Ok(Some(serde_json::from_str(&raw)?))
}

fn defaults(tx: &Connection, sender: Option<Value>, input: &Value) -> Result<Value> {
    Ok(match sender {
        Some(s) => s,
        None if [
            "agent",
            "provider_id",
            "model",
            "reasoning_effort",
            "service_tier",
        ]
        .iter()
        .all(|key| input[*key].is_null()) =>
        {
            agent_settings(tx, &reply_review::stored(tx)?.unwrap_or_default())?
        }
        None => agent_settings(tx, input)?,
    })
}
pub(in crate::api) fn creation_settings(
    tx: &Connection,
    bot: Option<Extension<BotTurn>>,
    input: &mut Value,
) -> Result<Option<Value>> {
    let mut settings = None;
    if input.get("execution").is_none() && input.get("owner").is_none() {
        let existing = if let Some(id) = input["id"].as_str() {
            Some(crate::schedules::lookup(tx, id)?)
        } else {
            None
        };
        if existing
            .as_ref()
            .is_some_and(|s| s["owner"] == "project" || s["owner"] == "topic")
        {
            // Older editors echo null task and their Bot selection for an unknown owner.
            let fields = input.as_object_mut().context("Expected schedule fields")?;
            fields.retain(|k, _| {
                matches!(
                    k.as_str(),
                    "id" | "updated"
                        | "enabled"
                        | "name"
                        | "prompt"
                        | "rule"
                        | "time"
                        | "days"
                        | "zone"
                )
            });
        } else if input["task"].is_null() && (existing.is_none() || input.get("task").is_some()) {
            settings = Some(defaults(tx, owner(tx, bot)?, input)?);
        }
    }
    Ok(settings)
}

pub(in crate::api) fn launch(tx: &Connection, id: &str) -> Result<String> {
    let flow = uuid();
    tx.execute(
        "INSERT INTO bot_flows(id,settings,state,title,schedule)
        SELECT ?,settings,'running',name,id FROM schedules WHERE id=?",
        params![flow, id],
    )?;
    tx.execute(
        "INSERT INTO mesh_flows SELECT ?,device,subject FROM mesh_schedules WHERE schedule=?",
        params![flow, id],
    )?;
    tx.execute("INSERT INTO bot_items(id,flow,kind,text,data,project)
        SELECT ?1,?1,'user',prompt,json_object('schedule',id,'name',name),json_extract(settings,'$.project') FROM schedules WHERE id=?2",params![flow,id])?;
    Ok(flow)
}
pub(in crate::api) fn start(app: Arc<App>, flow: String) {
    agent::start(app, flow)
}
pub(in crate::api) fn has_runs(db: &Connection, id: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM bot_flows WHERE schedule=?)",
        [id],
        |r| r.get(0),
    )?)
}

pub(in crate::api) fn history(db: &Connection, id: &str, p: Filter) -> Result<Value> {
    let limit = p.limit.unwrap_or(32).clamp(1, 100);
    // Page the two run sources together before looking up results. The turn's
    // start event stays stable when the session later receives another prompt.
    let mut stmt=db.prepare(&format!("WITH runs AS (
        SELECT f.id,i.at,NULL AS start FROM bot_flows f JOIN bot_items i ON f.id=i.id
        WHERE f.schedule=?1 AND f.parent IS NULL
        UNION ALL SELECT 'turn-'||start,at,start FROM schedule_runs WHERE schedule=?1
    ), numbered AS (SELECT *,row_number() OVER (ORDER BY at,id) AS n FROM runs),
    page AS (SELECT * FROM numbered WHERE n<?2 AND (?4 IS NULL OR id=?4) AND (?5 IS NULL OR at>=?5) AND (?6 IS NULL OR at<?6))
    SELECT p.id,p.n,p.at,
        CASE WHEN p.start IS NULL THEN {} ELSE
        CASE coalesce((SELECT kind FROM metric_events WHERE task_id=e.task_id AND id>p.start
            AND kind IN ('completed','failed','interrupted') ORDER BY id LIMIT 1),t.status)
        WHEN 'completed' THEN 'idle' WHEN 'failed' THEN 'error' WHEN 'interrupted' THEN 'interrupted'
        WHEN 'waiting_for_approval' THEN 'waiting' WHEN 'needs_input' THEN 'waiting' ELSE 'running' END END AS run_state,
        (SELECT b.id FROM bot_items b JOIN bot_flows c ON b.flow=c.id WHERE (c.id=f.id OR c.parent=f.id) AND b.kind IN ('file','ask','show','error') ORDER BY b.pending DESC,b.seq DESC LIMIT 1),
        (SELECT b.id FROM bot_items b JOIN bot_flows c ON b.flow=c.id WHERE (c.id=f.id OR c.parent=f.id) AND b.kind='file' ORDER BY seq DESC LIMIT 1),
        e.task_id,p.start,t.topic_id
        FROM page p LEFT JOIN bot_flows f ON f.id=p.id LEFT JOIN bot_items i ON f.id=i.id
        LEFT JOIN events e ON e.id=p.start LEFT JOIN tasks t ON t.id=e.task_id WHERE (?7 IS NULL OR run_state=?7) ORDER BY p.n DESC LIMIT ?3",wait::STATE))?;
    let mut items=stmt.query_map(params![id,p.before.unwrap_or(i64::MAX),limit+1,p.flow,p.from,p.to,p.state],|r| Ok(json!({
        "id":r.get::<_,String>(0)?,"run_id":r.get::<_,String>(0)?,"seq":r.get::<_,i64>(1)?,"at":r.get::<_,i64>(2)?,
        "state":r.get::<_,String>(3)?,"result":r.get::<_,Option<String>>(4)?,"file":r.get::<_,Option<String>>(5)?,
        "task":r.get::<_,Option<String>>(6)?,"start":r.get::<_,Option<i64>>(7)?,"topic":r.get::<_,Option<String>>(8)?
    })))?.collect::<rusqlite::Result<Vec<_>>>()?;
    let next = (items.len() > limit).then(|| items[limit - 1]["seq"].clone());
    items.truncate(limit);
    Ok(json!({"items":items,"next":next}))
}

#[test]
fn clock_claim_and_manual_run_cannot_duplicate_a_job() -> Result<()> {
    let mut db = crate::sqlite::Db::open(
        std::path::Path::new(":memory:"),
        std::path::Path::new("/tmp"),
    )?
    .0
    .into_inner()
    .unwrap();
    let tx = db.transaction()?;
    tx.execute("INSERT INTO schedules(id,name,prompt,zone,time,days,settings,enabled,next_at,updated_at,execution)
           VALUES('a','brief','report','UTC','10:00','[1]','{}',1,1,1,'legacy_bot')",[])?;
    let stamp = 100;
    assert!(crate::schedules::claim(&tx, "a", Some(stamp))?.is_some());
    let id = launch(&tx, "a")?;
    assert!(crate::schedules::claim(&tx, "a", Some(stamp))?.is_none());
    assert!(crate::schedules::claim(&tx, "a", None).is_err());
    assert_eq!(history(&tx, "a", Filter::default())?["items"][0]["id"], id);
    Ok(())
}
