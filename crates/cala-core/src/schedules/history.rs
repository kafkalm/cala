//! Keyset pagination on the immutable start event. Resolve only the matching
//! turn's terminal event, even after later manual replies or an agent switch.
use super::*;

#[derive(Default, Deserialize)]
pub(crate) struct Filter {
    pub project: Option<String>,
    pub flow: Option<String>,
    pub before: Option<i64>,
    pub limit: Option<usize>,
    pub state: Option<String>,
    pub from: Option<i64>,
    pub to: Option<i64>,
}

fn event(id: &str) -> Result<i64> {
    Ok(id.strip_prefix("turn-").context("Unknown run")?.parse()?)
}

pub(crate) fn detail(db: &Connection, id: &str) -> Result<Value> {
    let mut page = query(
        db,
        None,
        Filter {
            flow: Some(id.to_string()),
            ..Default::default()
        },
        true,
    )?;
    let row = page["items"].get_mut(0).context("Unknown run")?;
    if row["state"] == "waiting" {
        row["requests"] = json!(Tasks::requests_on(db, row["task"].as_str().unwrap())?);
    }
    if matches!(row["state"].as_str(), Some("error" | "interrupted")) && row["deleted"] != true {
        let plan = lookup(db, row["schedule"].as_str().unwrap()).ok();
        row["canRun"] = json!(plan.as_ref().is_some_and(|p| can_run(p, true)));
    }
    Ok(row.take())
}

pub(crate) fn list(db: &Connection, schedule: Option<&str>, f: Filter) -> Result<Value> {
    ensure!(
        schedule.is_some() || f.project.is_some(),
        "Specify a project"
    );
    query(db, schedule, f, false)
}

fn query(db: &Connection, schedule: Option<&str>, f: Filter, detail: bool) -> Result<Value> {
    let limit = f.limit.unwrap_or(32).clamp(1, 100);
    let start = f.flow.as_deref().map(event).transpose()?;
    let scope = if detail {
        "r.start=?1"
    } else if schedule.is_some() {
        "r.schedule=?1"
    } else {
        "r.project=?1"
    };
    let key = if detail {
        rusqlite::types::Value::from(start)
    } else {
        rusqlite::types::Value::from(schedule.or(f.project.as_deref()).map(str::to_owned))
    };
    let mut stmt=db.prepare(&format!("SELECT r.start,r.schedule,r.project,r.at,r.planned_at,r.trigger_kind,r.execution,
        r.agent,r.model,r.merged,e.task_id,t.topic_id,e.payload->>'$.schedule_name',
        CASE coalesce(end.kind,t.status)
           WHEN 'completed' THEN 'idle' WHEN 'failed' THEN 'error'
           WHEN 'interrupted' THEN 'interrupted' WHEN 'started' THEN 'interrupted'
           WHEN 'session.agent_switched' THEN 'interrupted'
           WHEN 'waiting_for_approval' THEN 'waiting' WHEN 'needs_input' THEN 'waiting' ELSE 'running' END AS run_state,
        CAST(round(unixepoch(end.created_at,'subsec')*1000) AS INTEGER),end.id,
        CASE WHEN ?8 THEN e.payload->>'$.prompt' END,
        substr(end.payload->>'$.summary',1,CASE WHEN ?8 THEN 2147483647 ELSE 180 END),
        coalesce(end.payload->>'$.turn.error.message',end.payload->>'$.error',end.payload->>'$.reason'),
        CASE WHEN ?8 THEN e.payload->>'$.agent_config' END,
        CASE WHEN end.id IS NULL AND t.status IN ('waiting_for_approval','needs_input') THEN t.status END,
        (SELECT id FROM sessions WHERE task_id=e.task_id),
        NOT EXISTS (SELECT 1 FROM schedules WHERE id=r.schedule)
        FROM schedule_runs r JOIN events e ON e.id=r.start JOIN tasks t ON t.id=e.task_id
        LEFT JOIN events end ON end.id=(SELECT id FROM metric_events WHERE task_id=e.task_id AND id>r.start
            AND kind IN ('completed','failed','interrupted','started','session.agent_switched') ORDER BY id LIMIT 1)
        WHERE {scope} AND r.start<?2 AND (?3 IS NULL OR r.start=?3)
          AND (?4 IS NULL OR r.at>=?4) AND (?5 IS NULL OR r.at<?5)
          AND (?6 IS NULL OR run_state=?6) ORDER BY r.start DESC LIMIT ?7"))?;
    let mut items=stmt.query_map(params![key,f.before.unwrap_or(i64::MAX),start,f.from,f.to,f.state,limit+1,detail],|r|{
        let s=|i|r.get::<_,Option<String>>(i);
        let n=|i|r.get::<_,Option<i64>>(i);
        let start:i64=r.get(0)?;
        let at:i64=r.get(3)?;
        let end=n(14)?;
        let planned=n(4)?;
        let id=format!("turn-{start}");
        let mut row=json!({"id":id,"run_id":id,"seq":start,"start":start,"schedule":s(1)?,"project":s(2)?,
            "at":at,"planned_at":planned,"delay_ms":planned.map(|v|(at-v).max(0)),"trigger":s(5)?,"execution":s(6)?,"agent":s(7)?,"model":s(8)?,"merged":n(9)?,
            "task":s(10)?,"topic":s(11)?,"name":s(12)?,"state":s(13)?,"ended_at":end,
            "duration_ms":end.map(|v|(v-at).max(0)),"end":n(15)?,"summary":s(17)?,"error":s(18)?,"result":null,"file":null});
        row["waiting_for"]=json!(s(20)?);
        row["session"]=json!(s(21)?);
        row["deleted"]=json!(r.get::<_,bool>(22)?);
        if detail{
            row["prompt"]=json!(s(16)?);
            row["agent_config"]=s(19)?.and_then(|v|serde_json::from_str(&v).ok()).unwrap_or(Value::Null);
        }
        Ok(row)
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    let next = (items.len() > limit).then(|| items[limit - 1]["start"].clone());
    items.truncate(limit);
    Ok(json!({"items":items,"next":next}))
}
