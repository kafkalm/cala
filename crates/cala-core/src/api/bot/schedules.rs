//! Host-local schedules create ordinary, headless Bot flows. Advancing the
//! clock and inserting a run are one transaction, including after a restart.
use super::*;
use axum::extract::{Extension, Path};
use jiff::{tz::TimeZone, Timestamp};
use serde::Deserialize;

fn now() -> i64 {
    Timestamp::now().as_millisecond()
}

fn next(zone: &str, time: &str, days: &[u8], after: i64) -> Result<i64> {
    let zone = TimeZone::get(zone)?;
    let (hour, minute) = time.split_once(':').context("Use HH:MM")?;
    ensure!(
        hour.len() == 2
            && minute.len() == 2
            && hour
                .bytes()
                .chain(minute.bytes())
                .all(|b| b.is_ascii_digit()),
        "Use HH:MM"
    );
    let (h, m) = (hour.parse::<i8>()?, minute.parse::<i8>()?);
    ensure!(
        h < 24 && m < 60 && !days.is_empty() && days.iter().all(|i| (1..=7).contains(i)),
        "Choose weekdays (Monday=1) and a valid time"
    );
    let mut date = Timestamp::from_millisecond(after)?
        .to_zoned(zone.clone())
        .date();
    // Advance calendar days, not 24-hour offsets. Compatible DST resolution
    // runs once on a fold and moves through the gap on a spring transition.
    for _ in 0..8 {
        if days.contains(&(date.weekday().to_monday_one_offset() as u8)) {
            let t = date
                .at(h, m, 0, 0)
                .to_zoned(zone.clone())?
                .timestamp()
                .as_millisecond();
            if t > after {
                return Ok(t);
            }
        }
        date = date.tomorrow()?;
    }
    bail!("No next run")
}

#[derive(Deserialize)]
pub(super) struct Preview {
    zone: String,
    time: String,
    days: String,
}
pub(super) async fn preview(Query(f): Query<Preview>) -> ApiResult {
    let days = f
        .days
        .split(',')
        .map(|s| s.parse::<u8>())
        .collect::<Result<Vec<_>, _>>()
        .context("Use weekday numbers")?;
    Ok(Json(json!({"next":next(&f.zone,&f.time,&days,now())?})))
}

const INFO:&str="SELECT s.id,s.name,s.prompt,s.zone,s.time,s.days,s.enabled,s.next_at,
    s.updated_at,json_extract(s.settings,'$.project'),p.name,json_extract(s.settings,'$.space'),
    EXISTS(SELECT 1 FROM bot_flows f WHERE f.schedule=s.id AND state IN ('running','waiting','stopping'))
    FROM bot_schedules s LEFT JOIN projects p ON p.id=json_extract(s.settings,'$.project')";

fn info(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    let s = |i| r.get::<_, Option<String>>(i);
    let days: Vec<u8> = serde_json::from_str(&r.get::<_, String>(5)?).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(5, rusqlite::types::Type::Text, Box::new(e))
    })?;
    Ok(
        json!({"id":s(0)?,"name":s(1)?,"prompt":s(2)?,"zone":s(3)?,"time":s(4)?,"days":days,
        "enabled":r.get::<_,bool>(6)?,"next":r.get::<_,i64>(7)?,"updated":r.get::<_,i64>(8)?,
        "project":s(9)?,"projectName":s(10)?,"space":s(11)?,"busy":r.get::<_,bool>(12)?}),
    )
}

fn lookup(db: &Connection, id: &str) -> Result<Value> {
    Ok(db.query_row(&format!("{INFO} WHERE s.id=?"), [id], info)?)
}
#[derive(Deserialize, Default)]
pub(super) struct Page {
    q: Option<String>,
    before: Option<i64>,
    limit: Option<usize>,
}

fn page(db: &Connection, p: Page) -> Result<Value> {
    let mut stmt=db.prepare(&format!("{INFO} WHERE (?1 IS NULL OR instr(lower(s.name||' '||s.prompt||' '||coalesce(p.name,'')),lower(?1))>0)
        ORDER BY s.enabled DESC,s.next_at,s.id LIMIT ?2 OFFSET ?3"))?;
    let limit = p.limit.unwrap_or(40).clamp(1, 100);
    let offset = p.before.unwrap_or(0);
    let mut items = stmt
        .query_map(params![p.q, limit + 1, offset], info)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let next = (items.len() > limit).then_some(offset + limit as i64);
    items.truncate(limit);
    Ok(json!({"items":items,"next":next}))
}
pub(super) async fn list(State(app): State<Arc<App>>, Query(p): Query<Page>) -> ApiResult {
    Ok(Json(page(&app.db.0.lock().unwrap(), p)?))
}
pub(super) async fn get(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult {
    Ok(Json(lookup(&app.db.0.lock().unwrap(), &id)?))
}

// An unattended run cannot schedule itself or obtain an interactive client.
fn owner(db: &Connection, bot: Option<Extension<BotTurn>>) -> Result<Option<Value>> {
    let Some(Extension(bot)) = bot else {
        return Ok(None);
    };
    let raw:String=db.query_row("SELECT json_remove(settings,'$.client','$.native_tools','$.review','$.reference','$.since','$.retryFrom')
        FROM bot_flows WHERE id=? AND schedule IS NULL AND state='running' AND token IS NOT NULL",
        [bot.flow],|r|r.get(0)).optional()?.context("Manage schedules from an interactive request")?;
    Ok(Some(serde_json::from_str(&raw)?))
}

fn upsert(
    app: &App,
    bot: Option<Extension<BotTurn>>,
    input: &Value,
    actor: Option<Extension<crate::api::mesh::Actor>>,
) -> Result<Value> {
    let mut db = app.db.0.lock().unwrap();
    let tx = db.transaction()?;
    let sender = owner(&tx, bot)?;
    let (id, mut draft, mut settings) = if let Some(id) = input["id"].as_str() {
        let raw: String =
            tx.query_row("SELECT settings FROM bot_schedules WHERE id=?", [id], |r| {
                r.get(0)
            })?;
        let old = lookup(&tx, id)?;
        if let Some(revision) = input["updated"].as_i64() {
            ensure!(
                old["updated"] == revision,
                "Schedule changed on another device"
            );
        }
        (id.to_owned(), old, serde_json::from_str(&raw)?)
    } else {
        let settings = match sender {
            Some(s) => s,
            None => agent_settings(&tx, input)?,
        };
        (
            uuid(),
            json!({"enabled":true,"days":[1,2,3,4,5,6,7],"zone":settings["zone"]}),
            settings,
        )
    };
    for key in ["name", "prompt", "days", "time", "zone", "enabled"] {
        if let Some(v) = input.get(key) {
            draft[key] = v.clone();
        }
    }
    let value = |key: &str| {
        draft[key]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .with_context(|| format!("Missing {key}"))
    };
    let name = value("name")?;
    let prompt = value("prompt")?;
    ensure!(name.chars().count() <= 120, "Choose a shorter name");
    super::super::required(prompt)?;
    let time = value("time")?;
    let zone = value("zone")?;
    let enabled = draft["enabled"].as_bool().context("Expected enabled")?;
    let mut days: Vec<u8> = serde_json::from_value(draft["days"].clone())?;
    days.sort_unstable();
    days.dedup();
    let stamp = now();
    let due = next(zone, time, &days, stamp)?;
    settings["zone"] = zone.into();
    if let Some(v) = input.get("space") {
        settings["space"] = v.clone();
    }
    if let Some(v) = input.get("project") {
        settings["project"] = v.clone();
    }
    if let Some(project) = settings["project"].as_str() {
        let space: String = tx.query_row(
            "SELECT space_id FROM space_projects WHERE project_id=?",
            [project],
            |r| r.get(0),
        )?;
        settings["space"] = space.into();
    }
    tx.execute("INSERT INTO bot_schedules(id,name,prompt,zone,time,days,settings,enabled,next_at,updated_at)
        VALUES(?,?,?,?,?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET
        name=excluded.name,prompt=excluded.prompt,zone=excluded.zone,time=excluded.time,days=excluded.days,
        settings=excluded.settings,enabled=excluded.enabled,next_at=excluded.next_at,updated_at=max(bot_schedules.updated_at+1,excluded.updated_at)",
        params![id,name,prompt,zone,time,serde_json::to_string(&days)?,settings.to_string(),enabled,due,stamp])?;
    if let Some(Extension(actor)) = actor {
        tx.execute(
            "INSERT OR IGNORE INTO mesh_schedules VALUES(?,?,?)",
            params![id, actor.device, actor.subject],
        )?;
    }
    let saved = lookup(&tx, &id)?;
    tx.commit()?;
    jobs::changed(app);
    Ok(saved)
}
pub(super) async fn save(
    State(app): State<Arc<App>>,
    bot: Option<Extension<BotTurn>>,
    actor: Option<Extension<crate::api::mesh::Actor>>,
    Json(input): Json<Value>,
) -> ApiResult {
    Ok(Json(upsert(&app, bot, &input, actor)?))
}
pub(super) async fn remove(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    bot: Option<Extension<BotTurn>>,
) -> ApiResult {
    let db = app.db.0.lock().unwrap();
    owner(&db, bot)?;
    let removed = db
        .execute("DELETE FROM bot_schedules WHERE id=?", [id])
        .map_err(anyhow::Error::from)?;
    jobs::changed(&app);
    Ok(Json(json!({"removed":removed==1})))
}

fn launch(
    db: &mut Connection,
    id: &str,
    due: Option<i64>,
    bot: Option<Extension<BotTurn>>,
) -> Result<Option<String>> {
    let tx = db.transaction()?;
    owner(&tx, bot)?;
    let item = lookup(&tx, id)?;
    if let Some(stamp) = due {
        if item["enabled"] != true || item["next"].as_i64().unwrap() > stamp {
            return Ok(None);
        }
        let next_at = next(
            item["zone"].as_str().unwrap(),
            item["time"].as_str().unwrap(),
            &serde_json::from_value::<Vec<u8>>(item["days"].clone())?,
            stamp,
        )?;
        tx.execute(
            "UPDATE bot_schedules SET next_at=? WHERE id=?",
            params![next_at, id],
        )?;
    }
    // Never accumulate missed runs or start a second copy during approval.
    if item["busy"] == true {
        ensure!(due.is_some(), "A run is still active");
        tx.commit()?;
        return Ok(None);
    }
    let flow = uuid();
    tx.execute(
        "INSERT INTO bot_flows(id,settings,state,title,schedule)
        SELECT ?,settings,'running',name,id FROM bot_schedules WHERE id=?",
        params![flow, id],
    )?;
    tx.execute(
        "INSERT INTO mesh_flows SELECT ?,device,subject FROM mesh_schedules WHERE schedule=?",
        params![flow, id],
    )?;
    tx.execute("INSERT INTO bot_items(id,flow,kind,text,data,project)
        SELECT ?1,?1,'user',prompt,json_object('schedule',id,'name',name),json_extract(settings,'$.project') FROM bot_schedules WHERE id=?2",params![flow,id])?;
    tx.commit()?;
    Ok(Some(flow))
}

fn start(
    app: &Arc<App>,
    id: &str,
    due: Option<i64>,
    bot: Option<Extension<BotTurn>>,
) -> Result<Option<String>> {
    let flow = launch(&mut app.db.0.lock().unwrap(), id, due, bot)?;
    if let Some(f) = &flow {
        agent::start(app.clone(), f.clone());
    }
    jobs::changed(app);
    Ok(flow)
}
pub(super) async fn run_now(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    bot: Option<Extension<BotTurn>>,
) -> ApiResult {
    Ok(Json(json!({"flow":start(&app,&id,None,bot)?})))
}

fn history(db: &Connection, id: &str, p: Page) -> Result<Value> {
    let limit = p.limit.unwrap_or(32).clamp(1, 100);
    let mut stmt=db.prepare(&format!("SELECT f.id,i.seq,i.at,{},
        (SELECT b.id FROM bot_items b JOIN bot_flows c ON b.flow=c.id WHERE (c.id=f.id OR c.parent=f.id) AND b.kind IN ('file','ask','show','error') ORDER BY b.pending DESC,b.seq DESC LIMIT 1),
        (SELECT b.id FROM bot_items b JOIN bot_flows c ON b.flow=c.id WHERE (c.id=f.id OR c.parent=f.id) AND b.kind='file' ORDER BY seq DESC LIMIT 1)
        FROM bot_flows f JOIN bot_items i ON f.id=i.id
        WHERE f.schedule=? AND f.parent IS NULL AND i.seq<? ORDER BY i.seq DESC LIMIT ?",wait::STATE))?;
    let mut items=stmt.query_map(params![id,p.before.unwrap_or(i64::MAX),limit+1],|r| Ok(json!({
        "id":r.get::<_,String>(0)?,"seq":r.get::<_,i64>(1)?,"at":r.get::<_,i64>(2)?,
        "state":r.get::<_,String>(3)?,"result":r.get::<_,Option<String>>(4)?,"file":r.get::<_,Option<String>>(5)?
    })))?.collect::<rusqlite::Result<Vec<_>>>()?;
    let next = (items.len() > limit).then(|| items[limit - 1]["seq"].clone());
    items.truncate(limit);
    Ok(json!({"items":items,"next":next}))
}
pub(super) async fn runs(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Query(p): Query<Page>,
) -> ApiResult {
    Ok(Json(history(&app.db.0.lock().unwrap(), &id, p)?))
}

fn due(db: &Connection, stamp: i64) -> Result<Vec<String>> {
    let mut stmt =
        db.prepare("SELECT id FROM bot_schedules WHERE enabled=1 AND next_at<=? ORDER BY next_at")?;
    let ids = stmt
        .query_map([stamp], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(ids)
}

pub(crate) async fn run(app: Arc<App>) {
    let mut shutdown = app.shutdown.subscribe();
    let mut interval = tokio::time::interval(std::time::Duration::from_secs(5));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _=shutdown.changed()=>break,
            _=interval.tick()=>{}
        }
        let stamp = now();
        let pending = due(&app.db.0.lock().unwrap(), stamp);
        match pending {
            Ok(ids) => {
                for id in ids {
                    if let Err(error) = start(&app, &id, Some(stamp), None) {
                        eprintln!("Bot schedule {id}: {error}");
                    }
                }
            }
            Err(error) => eprintln!("Bot schedules: {error}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ts(t: &str) -> i64 {
        t.parse::<Timestamp>().unwrap().as_millisecond()
    }
    #[test]
    fn weekly_civil_time_and_clock_changes() -> Result<()> {
        let zone = "America/New_York";
        assert_eq!(
            next(zone, "09:30", &[1, 2, 3, 4, 5], ts("2026-03-06T14:30:00Z"))?,
            ts("2026-03-09T13:30:00Z")
        );
        assert_eq!(
            next(zone, "02:30", &[7], ts("2026-03-07T11:00:00Z"))?,
            ts("2026-03-08T07:30:00Z")
        );
        assert_eq!(
            next(zone, "01:30", &[7], ts("2026-11-01T05:30:00Z"))?,
            ts("2026-11-08T06:30:00Z")
        );
        for (time, days) in [
            ("24:00", vec![1]),
            ("07:3", vec![1]),
            ("08:10", vec![]),
            ("08:10", vec![0]),
        ] {
            assert!(next(zone, time, &days, now()).is_err());
        }
        Ok(())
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
        db.execute(
            "INSERT INTO bot_schedules VALUES('a','brief','report','UTC','10:00','[1]','{}',1,1,1)",
            [],
        )?;
        let stamp = ts("2026-03-06T14:30:00Z");
        let id = launch(&mut db, "a", Some(stamp), None)?.unwrap();
        assert!(launch(&mut db, "a", Some(stamp), None)?.is_none());
        assert!(launch(&mut db, "a", None, None).is_err());
        assert_eq!(history(&db, "a", Page::default())?["items"][0]["id"], id);
        assert!(due(&db, stamp)?.is_empty());
        Ok(())
    }
}
