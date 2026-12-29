//! Host-local schedules start a session turn or a headless Bot flow. Advancing the
//! clock and inserting a run are one transaction, including after a restart.
use super::*;
use axum::extract::{Extension, Path};
use jiff::{tz::TimeZone, Timestamp};
use serde::Deserialize;

fn now() -> i64 {
    Timestamp::now().as_millisecond()
}

// Advance from the planned tick, so late polling and sleep never shift the cadence.
fn interval_next(minutes: i32, anchor: i64, after: i64) -> Result<i64> {
    ensure!(minutes > 0, "Use a positive number of minutes");
    let period = i64::from(minutes) * 60_000;
    Ok(after + period - (after - anchor).rem_euclid(period))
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

#[derive(Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
enum Rule {
    Every(i32),
    Cron(String),
    At(String),
}

// A missing rule is the original weekly schedule.
fn occurrence(
    rule: Option<&Rule>,
    zone: &str,
    time: &str,
    days: &[u8],
    after: i64,
    anchor: i64,
) -> Result<i64> {
    let Some(rule) = rule else {
        return next(zone, time, days, after);
    };
    let zone = TimeZone::get(zone)?;
    match rule {
        Rule::Every(n) => interval_next(*n, anchor, after),
        Rule::Cron(pattern) => {
            ensure!(
                pattern.split_whitespace().count() == 5,
                "Expected five cron fields"
            );
            let cron = pattern.parse::<croner::Cron>()?;
            let from = Timestamp::from_millisecond(after)?.to_zoned(zone);
            Ok(cron
                .find_next_occurrence(&from, false)?
                .timestamp()
                .as_millisecond())
        }
        Rule::At(local) => {
            let date = jiff::civil::DateTime::strptime("%Y-%m-%dT%H:%M", local)?;
            Ok(date.to_zoned(zone)?.timestamp().as_millisecond())
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Preview {
    zone: String,
    time: Option<String>,
    days: Option<String>,
    every: Option<i32>,
    cron: Option<String>,
    at: Option<String>,
}

impl Preview {
    fn due(self, stamp: i64) -> Result<i64> {
        let rule = match (
            self.every,
            self.cron,
            self.at,
            self.time.as_ref(),
            self.days.as_ref(),
        ) {
            (Some(n), None, None, None, None) => Some(Rule::Every(n)),
            (None, Some(s), None, None, None) => Some(Rule::Cron(s)),
            (None, None, Some(s), None, None) => Some(Rule::At(s)),
            (None, None, None, Some(_), Some(_)) => None,
            _ => bail!("Choose one schedule"),
        };
        let days = self
            .days
            .iter()
            .flat_map(|s| s.split(','))
            .map(str::parse)
            .collect::<Result<Vec<u8>, _>>()?;
        let due = occurrence(
            rule.as_ref(),
            &self.zone,
            self.time.as_deref().unwrap_or_default(),
            &days,
            stamp,
            stamp,
        )?;
        ensure!(due > stamp, "Choose a future date and time");
        Ok(due)
    }
}
pub(super) async fn preview(Query(f): Query<Preview>) -> ApiResult {
    Ok(Json(json!({"next":f.due(now())?})))
}

// Only a transition back to a visible, unarchived session resets the clock.
// Both recovery paths run this in the same transaction as the restore.
pub(crate) fn restore(db: &Connection, topic: &str, task: Option<&str>) -> Result<()> {
    let mut stmt = db.prepare(
        "SELECT s.id,s.zone,s.time,s.days,s.rule FROM bot_schedules s
        JOIN visible_tasks t ON t.id=s.task JOIN topics o ON o.id=t.topic_id
        WHERE o.id=?1 AND o.archived_at IS NULL AND (?2 IS NULL OR t.id=?2) AND s.enabled",
    )?;
    let rows = stmt.query_map(params![topic, task], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, Option<String>>(4)?,
        ))
    })?;
    let stamp = now();
    for row in rows {
        let (id, zone, time, days, rule) = row?;
        let rule = rule.as_deref().map(serde_json::from_str).transpose()?;
        let due = occurrence(
            rule.as_ref(),
            &zone,
            &time,
            &serde_json::from_str::<Vec<u8>>(&days)?,
            stamp,
            stamp,
        )?;
        db.execute(
            "UPDATE bot_schedules SET next_at=?,enabled=? WHERE id=?",
            params![due, due > stamp, id],
        )?;
    }
    Ok(())
}

// A steer belongs to the same logical turn, including after native restarts.
pub(crate) fn turn_schedule(db: &Connection, task: &str) -> rusqlite::Result<Option<String>> {
    db.query_row(
        "SELECT schedule FROM schedule_turns WHERE start=(SELECT id FROM metric_events
         WHERE task_id=? AND kind='started' ORDER BY id DESC LIMIT 1)",
        [task],
        |r| r.get(0),
    )
    .optional()
}

const INFO:&str="SELECT s.id,s.name,s.prompt,s.zone,s.time,s.days,s.enabled,s.next_at,
    s.updated_at,json_extract(s.settings,'$.project'),p.name,json_extract(s.settings,'$.space'),
    EXISTS(SELECT 1 FROM bot_flows f WHERE f.schedule=s.id AND state IN ('running','stopping'))
    OR coalesce(t.status='running' AND run.schedule=s.id,0),
    s.task,t.title,t.topic_id,o.archived_at IS NOT NULL,t.status,
    CASE WHEN t.status='waiting_for_approval' THEN 'approval'
         WHEN t.status='needs_input' OR EXISTS (SELECT 1 FROM bot_flows f WHERE f.schedule=s.id AND state='waiting') THEN 'input'
         WHEN t.status='running' AND run.schedule IS NOT s.id THEN 'session'
         WHEN t.status='queued' THEN 'firstTurn'
         WHEN (t.status IN ('failed','interrupted') OR t.reply_review->>'$.kind'='reply')
              AND NOT coalesce(t.reply_review->>'$.dismissed',0) THEN 'attention'
         WHEN t.id IS NOT NULL AND (EXISTS (SELECT 1 FROM session_switches WHERE task_id=t.id AND state='pending')
              OR (SELECT payload->>'$.status' FROM events WHERE task_id=t.id AND kind='session.compact' ORDER BY id DESC LIMIT 1)='running') THEN 'maintenance'
    END,s.rule
    FROM bot_schedules s LEFT JOIN projects p ON p.id=json_extract(s.settings,'$.project')
    LEFT JOIN visible_tasks t ON t.id=s.task LEFT JOIN topics o ON o.id=t.topic_id
    LEFT JOIN schedule_turns run ON run.start=CASE WHEN t.status='running' THEN
        (SELECT id FROM metric_events WHERE task_id=t.id AND kind='started' ORDER BY id DESC LIMIT 1) END";

fn info(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    let s = |i| r.get::<_, Option<String>>(i);
    let parse = |i: usize| -> rusqlite::Result<Value> {
        serde_json::from_str(s(i)?.as_deref().unwrap_or("null")).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e))
        })
    };
    let enabled = r.get::<_, bool>(6)?;
    let next = r.get::<_, i64>(7)?;
    let archived = r.get::<_, bool>(16)?;
    let reason = s(18)?;
    Ok(
        json!({"id":s(0)?,"name":s(1)?,"prompt":s(2)?,"zone":s(3)?,"time":s(4)?,"days":parse(5)?,
        "enabled":enabled,"next":next,"updated":r.get::<_,i64>(8)?,
        "project":s(9)?,"projectName":s(10)?,"space":s(11)?,"busy":r.get::<_,bool>(12)?,
        "task":s(13)?,"taskName":s(14)?,"topic":s(15)?,"archived":archived,"taskStatus":s(17)?,
        "blocked":reason.is_some(),"blockedReason":reason,"deferred":enabled && !archived && next<=now(),
        "rule":parse(19)?}),
    )
}

fn lookup(db: &Connection, id: &str) -> Result<Value> {
    Ok(db.query_row(
        &format!("{INFO} WHERE s.id=? AND (s.task IS NULL OR t.id IS NOT NULL)"),
        [id],
        info,
    )?)
}
#[derive(Deserialize, Default)]
pub(super) struct Page {
    q: Option<String>,
    flow: Option<String>,
    task: Option<String>,
    topic: Option<String>,
    archived: Option<bool>,
    before: Option<i64>,
    limit: Option<usize>,
}

fn page(db: &Connection, p: Page) -> Result<Value> {
    let filter="(s.task IS NULL OR t.id IS NOT NULL)
        AND (?1 IS NULL OR instr(lower(s.name||' '||s.prompt||' '||coalesce(p.name,'')||' '||coalesce(t.title,'')||' '||coalesce(o.title,'')),lower(?1))>0)
        AND (?2 IS NULL OR t.id=?2 OR t.id=(SELECT task_id FROM sessions WHERE id=?2)) AND (?3 IS NULL OR o.id=?3)";
    let archived_count: i64 = if p.archived == Some(false) {
        db.query_row(
            &format!("SELECT count(*) FROM ({INFO} WHERE {filter} AND o.archived_at IS NOT NULL)"),
            params![p.q, p.task, p.topic],
            |r| r.get(0),
        )?
    } else {
        0
    };
    let mut stmt=db.prepare(&format!("{INFO} WHERE {filter}
        AND (?4 IS NULL OR (o.archived_at IS NOT NULL)=?4)
        ORDER BY o.archived_at IS NOT NULL, CASE WHEN ?3 IS NOT NULL THEN t.rowid END,s.enabled DESC,s.next_at,s.id LIMIT ?5 OFFSET ?6"))?;
    let limit = p.limit.unwrap_or(40).clamp(1, 100);
    let offset = p.before.unwrap_or(0);
    let mut items = stmt
        .query_map(
            params![p.q, p.task, p.topic, p.archived, limit + 1, offset],
            info,
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let next = (items.len() > limit).then_some(offset + limit as i64);
    items.truncate(limit);
    Ok(json!({"items":items,"next":next,"archivedCount":archived_count}))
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
        ensure!(old["archived"] != true, "Restore the Topic first");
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
                agent_settings(&tx, &reply_review::stored(&tx)?.unwrap_or_default())?
            }
            None => agent_settings(&tx, input)?,
        };
        let zone = settings["zone"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| TimeZone::system().iana_name().unwrap_or("UTC").to_owned());
        (
            uuid(),
            json!({"enabled":true,"days":[1,2,3,4,5,6,7],"zone":zone}),
            settings,
        )
    };
    let same_clock = draft["enabled"] == true
        && draft["next"].is_i64()
        && ["rule", "time", "days", "zone", "task"]
            .iter()
            .all(|key| input.get(*key).is_none_or(|v| *v == draft[*key]));
    if let Some(rule) = input.get("rule").filter(|r| !r.is_null()) {
        ensure!(
            input.get("time").is_none() && input.get("days").is_none(),
            "Choose one schedule"
        );
        draft["rule"] = rule.clone();
        draft["time"] = "".into();
        draft["days"] = json!([]);
    } else if input.get("time").is_some() && !draft["rule"].is_null() {
        draft["days"] = json!([1, 2, 3, 4, 5, 6, 7]);
        draft["rule"] = Value::Null;
    } else {
        ensure!(
            draft["rule"].is_null() || input.get("days").is_none(),
            "Choose a time before setting weekdays"
        );
    }
    for key in ["name", "prompt", "days", "time", "zone", "enabled"] {
        if let Some(v) = input.get(key) {
            draft[key] = v.clone();
        }
    }
    if let Some(binding) = input.get("task") {
        let target = if let Some(reference) = binding.as_str() {
            let id: String = tx
                .query_row(
                    "SELECT task_id FROM sessions WHERE task_id=?1 OR id=?1",
                    [reference],
                    |r| r.get(0),
                )
                .optional()?
                .context("Unknown session")?;
            Value::String(id)
        } else {
            ensure!(binding.is_null(), "Expected session ID");
            Value::Null
        };
        ensure!(
            draft["task"] == target
                || (draft["busy"] != true
                    && !matches!(draft["blockedReason"].as_str(), Some("approval" | "input"))),
            "Cannot move an active schedule"
        );
        draft["task"] = target;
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
    let rule: Option<Rule> = serde_json::from_value(draft["rule"].clone())?;
    let time = if rule.is_some() { "" } else { value("time")? };
    let zone = value("zone")?;
    let enabled = draft["enabled"].as_bool().context("Expected enabled")?;
    let mut days: Vec<u8> = serde_json::from_value(draft["days"].clone())?;
    days.sort_unstable();
    days.dedup();
    let stamp = now();
    // Editing the prompt must not move a pending deadline past a busy session.
    let due = if same_clock {
        draft["next"].as_i64().unwrap()
    } else {
        let due = occurrence(rule.as_ref(), zone, time, &days, stamp, stamp)?;
        ensure!(due > stamp, "Choose a future date and time");
        due
    };
    settings["zone"] = zone.into();
    if let Some(v) = input.get("space") {
        settings["space"] = v.clone();
    }
    if let Some(v) = input.get("project") {
        settings["project"] = v.clone();
    }
    if let Some(task) = draft["task"].as_str() {
        let project:String=tx.query_row("SELECT o.project_id FROM visible_tasks t JOIN topics o ON o.id=t.topic_id
            WHERE t.id=? AND o.archived_at IS NULL AND t.id NOT IN (SELECT id FROM inactive_racers)",[task],|r|r.get(0)).optional()?.context("Choose an active session")?;
        ensure!(
            input["project"].as_str().is_none_or(|p| p == project),
            "Session belongs to another project"
        );
        settings["project"] = project.into();
    }
    if let Some(project) = settings["project"].as_str() {
        let space: String = tx.query_row(
            "SELECT space_id FROM space_projects WHERE project_id=?",
            [project],
            |r| r.get(0),
        )?;
        settings["space"] = space.into();
    }
    tx.execute("INSERT INTO bot_schedules(id,name,prompt,zone,time,days,settings,enabled,next_at,updated_at,task,rule)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET
        rule=excluded.rule,
        task=excluded.task,name=excluded.name,prompt=excluded.prompt,zone=excluded.zone,time=excluded.time,days=excluded.days,
        settings=excluded.settings,enabled=excluded.enabled,next_at=excluded.next_at,updated_at=max(bot_schedules.updated_at+1,excluded.updated_at)",
        params![id,name,prompt,zone,time,serde_json::to_string(&days)?,settings.to_string(),enabled,due,stamp,draft["task"].as_str(),rule.as_ref().map(serde_json::to_string).transpose()?])?;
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
    let archived: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM bot_schedules s JOIN tasks t ON t.id=s.task
            JOIN topics o ON o.id=t.topic_id WHERE s.id=?
            AND (o.archived_at IS NOT NULL OR t.id IN (SELECT task_id FROM session_trash)))",
            [&id],
            |r| r.get(0),
        )
        .map_err(anyhow::Error::from)?;
    if archived {
        return Err(anyhow::anyhow!("Restore the session first").into());
    }
    let removed = db
        .execute("DELETE FROM bot_schedules WHERE id=?", [id])
        .map_err(anyhow::Error::from)?;
    jobs::changed(&app);
    Ok(Json(json!({"removed":removed==1})))
}

enum Launch {
    Bot(String),
    Session {
        task: String,
        start: i64,
        work: crate::task::handoff::Work,
    },
}

fn launch(
    db: &mut Connection,
    id: &str,
    due: Option<i64>,
    bot: Option<Extension<BotTurn>>,
) -> Result<Option<Launch>> {
    let tx = db.transaction()?;
    owner(&tx, bot)?;
    let item = lookup(&tx, id)?;
    if item["archived"] == true {
        ensure!(due.is_some(), "Restore the Topic first");
        return Ok(None);
    }
    // Keep the original deadline while occupied. It represents one pending run,
    // regardless of how many periods elapse. The claim and clock advance commit together.
    if item["busy"] == true || item["blocked"] == true {
        ensure!(
            due.is_some(),
            "Cannot start schedule: {}",
            item["blockedReason"].as_str().unwrap_or("already running")
        );
        return Ok(None);
    }
    if let Some(stamp) = due {
        let planned = item["next"].as_i64().unwrap();
        if item["enabled"] != true || planned > stamp {
            return Ok(None);
        }
        let rule: Option<Rule> = serde_json::from_value(item["rule"].clone())?;
        if matches!(rule, Some(Rule::At(_))) {
            tx.execute(
                "UPDATE bot_schedules SET enabled=0,updated_at=max(updated_at+1,?) WHERE id=?",
                params![stamp, id],
            )?;
        } else {
            let next_at = occurrence(
                rule.as_ref(),
                item["zone"].as_str().unwrap(),
                item["time"].as_str().unwrap(),
                &serde_json::from_value::<Vec<u8>>(item["days"].clone())?,
                stamp,
                planned,
            )?;
            tx.execute(
                "UPDATE bot_schedules SET next_at=? WHERE id=?",
                params![next_at, id],
            )?;
        }
    }
    if let Some(task) = item["task"].as_str() {
        let work = crate::task::repository::Repository::claim_on(
            &tx,
            task,
            item["prompt"].as_str(),
            false,
        )?;
        let start = tx.last_insert_rowid();
        tx.execute(
            "UPDATE events SET payload=json_set(payload,'$.schedule',?,'$.schedule_name',?) WHERE id=?",
            params![id, item["name"].as_str(), start],
        )?;
        tx.execute(
            "INSERT INTO schedule_turns(start,schedule,at) VALUES(?,?,?)",
            params![start, id, now()],
        )?;
        tx.commit()?;
        return Ok(Some(Launch::Session {
            task: task.into(),
            start,
            work,
        }));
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
    Ok(Some(Launch::Bot(flow)))
}

fn start(
    app: &Arc<App>,
    id: &str,
    due: Option<i64>,
    bot: Option<Extension<BotTurn>>,
) -> Result<Option<String>> {
    let mut sessions = app.sessions.lock().unwrap();
    ensure!(!*app.shutdown.borrow(), "Host is shutting down");
    let claimed = launch(&mut app.db.0.lock().unwrap(), id, due, bot)?;
    let flow = match claimed {
        Some(Launch::Bot(f)) => {
            drop(sessions);
            agent::start(app.clone(), f.clone());
            Some(f)
        }
        Some(Launch::Session { task, start, work }) => {
            crate::commands::enqueue_start(app, &mut sessions, &task, work)
                .map_err(|e| anyhow::anyhow!("{e:?}"))?;
            Some(format!("turn-{start}"))
        }
        None => return Ok(None),
    };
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
    // Page the two run sources together before looking up results. The turn's
    // start event stays stable when the session later receives another prompt.
    let mut stmt=db.prepare(&format!("WITH runs AS (
        SELECT f.id,i.at,NULL AS start FROM bot_flows f JOIN bot_items i ON f.id=i.id
        WHERE f.schedule=?1 AND f.parent IS NULL
        UNION ALL SELECT 'turn-'||start,at,start FROM schedule_turns WHERE schedule=?1
    ), numbered AS (SELECT *,row_number() OVER (ORDER BY at,id) AS n FROM runs),
    page AS (SELECT * FROM numbered WHERE n<?2 AND (?4 IS NULL OR id=?4) ORDER BY n DESC LIMIT ?3)
    SELECT p.id,p.n,p.at,
        CASE WHEN p.start IS NULL THEN {} ELSE
        CASE coalesce((SELECT kind FROM metric_events WHERE task_id=e.task_id AND id>p.start
            AND kind IN ('completed','failed','interrupted') ORDER BY id LIMIT 1),t.status)
        WHEN 'completed' THEN 'idle' WHEN 'failed' THEN 'error' WHEN 'interrupted' THEN 'interrupted'
        WHEN 'waiting_for_approval' THEN 'waiting' WHEN 'needs_input' THEN 'waiting' ELSE 'running' END END,
        (SELECT b.id FROM bot_items b JOIN bot_flows c ON b.flow=c.id WHERE (c.id=f.id OR c.parent=f.id) AND b.kind IN ('file','ask','show','error') ORDER BY b.pending DESC,b.seq DESC LIMIT 1),
        (SELECT b.id FROM bot_items b JOIN bot_flows c ON b.flow=c.id WHERE (c.id=f.id OR c.parent=f.id) AND b.kind='file' ORDER BY seq DESC LIMIT 1),
        e.task_id,p.start,t.topic_id
        FROM page p LEFT JOIN bot_flows f ON f.id=p.id LEFT JOIN bot_items i ON f.id=i.id
        LEFT JOIN events e ON e.id=p.start LEFT JOIN tasks t ON t.id=e.task_id ORDER BY p.n DESC",wait::STATE))?;
    let mut items=stmt.query_map(params![id,p.before.unwrap_or(i64::MAX),limit+1,p.flow],|r| Ok(json!({
        "id":r.get::<_,String>(0)?,"seq":r.get::<_,i64>(1)?,"at":r.get::<_,i64>(2)?,
        "state":r.get::<_,String>(3)?,"result":r.get::<_,Option<String>>(4)?,"file":r.get::<_,Option<String>>(5)?,
        "task":r.get::<_,Option<String>>(6)?,"start":r.get::<_,Option<i64>>(7)?,"topic":r.get::<_,Option<String>>(8)?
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
        db.prepare("SELECT id FROM bot_schedules WHERE enabled=1 AND next_at<=?
          AND (task IS NULL OR EXISTS(SELECT 1 FROM visible_tasks t JOIN topics o ON o.id=t.topic_id WHERE t.id=bot_schedules.task AND o.archived_at IS NULL)) ORDER BY next_at")?;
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
    fn intervals_keep_their_phase_across_hours_and_missed_ticks() -> Result<()> {
        let anchor = ts("2026-03-06T14:56:00Z");
        assert_eq!(
            interval_next(7, anchor, anchor + 3500)?,
            ts("2026-03-06T15:03:00Z")
        );
        assert_eq!(
            interval_next(7, anchor, ts("2026-03-06T15:17:00Z"))?,
            ts("2026-03-06T15:24:00Z")
        );
        assert_eq!(
            interval_next(90, anchor, anchor)?,
            ts("2026-03-06T16:26:00Z")
        );
        assert!(interval_next(0, anchor, anchor).is_err());
        assert!(interval_next(-1, anchor, anchor).is_err());
        Ok(())
    }
    #[test]
    fn calendar_rules_use_the_selected_zone() -> Result<()> {
        let stamp = ts("2026-03-06T09:56:03Z"); // Friday 17:56 in Shanghai.
        let due = |rule| occurrence(Some(&rule), "Asia/Shanghai", "", &[], stamp, stamp);
        for (pattern, expected) in [
            ("*/5 9-17 * * MON-FRI", "2026-03-09T01:00:00Z"),
            ("0 9,18 * * *", "2026-03-06T10:00:00Z"),
            ("0 0 1 * *", "2026-03-31T16:00:00Z"),
            ("0 0 L * *", "2026-03-30T16:00:00Z"),
            ("0 9 * * 0,6", "2026-03-07T01:00:00Z"),
            ("0 0 1 1 *", "2026-12-31T16:00:00Z"),
        ] {
            assert_eq!(due(Rule::Cron(pattern.into()))?, ts(expected), "{pattern}");
        }
        for bad in [
            "* * *",
            "0 * * * * *",
            "60 * * * *",
            "*/0 * * * *",
            "0 8 30 2 *",
        ] {
            assert!(due(Rule::Cron(bad.into())).is_err(), "{bad}");
        }
        assert_eq!(
            due(Rule::At("2026-03-07T09:30".into()))?,
            ts("2026-03-07T01:30:00Z")
        );
        assert!(due(Rule::At("2026-02-30T09:30".into())).is_err());
        Ok(())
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
    fn session_clock_skips_conflicts_and_purges_with_its_turns() -> Result<()> {
        let db = crate::sqlite::Db::open(
            std::path::Path::new(":memory:"),
            std::path::Path::new("/tmp"),
        )?;
        let topic = db.topics().topic("inspiration", "Launch")?;
        let task = db
            .tasks()
            .task(&topic.id, "release", "hello", "ask_for_approval")?;
        db.tasks().claim(&task.id, None, false)?;
        db.tasks().bind_native_session(&task.id, "original")?;
        db.tasks().finish(&task.id, "completed", json!({}))?;
        let stamp = now();
        {
            let mut conn = db.0.lock().unwrap();
            for id in ["a", "b"] {
                conn.execute("INSERT INTO bot_schedules(id,name,prompt,zone,time,days,settings,enabled,next_at,updated_at,task)
                    VALUES(?,'brief','report','UTC','10:00','[1]','{}',1,1,1,?)",params![id, task.id])?;
            }
            conn.execute(
                "UPDATE bot_schedules SET rule=json_object('every',5),next_at=? WHERE id='a'",
                [stamp - 601_000],
            )?;
            conn.execute(
                "UPDATE bot_schedules SET rule=json_object('at','2026-02-10T10:00') WHERE id='b'",
                [],
            )?;
            let page = page(
                &conn,
                Page {
                    task: Some(task.session.id.clone()),
                    ..Default::default()
                },
            )?;
            assert_eq!(page["items"].as_array().unwrap().len(), 2);
            conn.execute(
                "UPDATE tasks SET reply_review=json_object('kind','reply') WHERE id=?",
                [&task.id],
            )?;
            assert!(launch(&mut conn, "a", Some(stamp), None)?.is_none());
            assert_eq!(lookup(&conn, "a")?["blockedReason"], "attention");
            assert_eq!(lookup(&conn, "a")?["next"], stamp - 601_000);
            conn.execute("UPDATE tasks SET reply_review=NULL WHERE id=?", [&task.id])?;
            let Some(Launch::Session { work, .. }) = launch(&mut conn, "b", Some(stamp), None)?
            else {
                panic!()
            };
            assert_eq!(lookup(&conn, "b")?["enabled"], false);
            assert_eq!(work.1, "report");
            assert_eq!(work.3.as_deref(), Some("original"));
            assert_eq!(turn_schedule(&conn, &task.id)?.as_deref(), Some("b"));
            assert_eq!(lookup(&conn, "b")?["busy"], true);
            let other = lookup(&conn, "a")?;
            assert_eq!(other["busy"], false);
            assert_eq!(other["blockedReason"], "session");
            assert_eq!(other["deferred"], true);
            assert!(launch(&mut conn, "a", Some(stamp), None)?.is_none());
            assert_eq!(due(&conn, stamp)?, vec!["a"]);
        }
        db.tasks().finish(&task.id, "completed", json!({}))?;
        db.tasks()
            .claim(&task.id, Some("ordinary conversation"), false)?;
        {
            let mut conn = db.0.lock().unwrap();
            assert_eq!(turn_schedule(&conn, &task.id)?, None);
            for (state, reason) in [
                ("running", "session"),
                ("waiting_for_approval", "approval"),
                ("needs_input", "input"),
                ("running", "session"),
            ] {
                conn.execute(
                    "UPDATE tasks SET status=? WHERE id=?",
                    params![state, task.id],
                )?;
                let item = lookup(&conn, "a")?;
                assert_eq!(item["busy"], false);
                assert_eq!(item["blockedReason"], reason);
                assert!(launch(&mut conn, "a", None, None).is_err());
                assert!(launch(&mut conn, "a", Some(stamp), None)?.is_none());
                assert_eq!(lookup(&conn, "a")?["next"], stamp - 601_000);
            }
        }
        db.tasks().finish(&task.id, "completed", json!({}))?;
        {
            let mut conn = db.0.lock().unwrap();
            assert!(launch(&mut conn, "a", Some(stamp), None)?.is_some());
            assert_eq!(lookup(&conn, "a")?["next"], stamp + 299_000);
            assert!(launch(&mut conn, "a", Some(stamp), None)?.is_none());
            assert_eq!(
                history(&conn, "a", Page::default())?["items"]
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
            assert_eq!(lookup(&conn, "a")?["busy"], true);
        }
        db.tasks().finish(&task.id, "completed", json!({}))?;
        db.tasks().delete_session(&task.id)?;
        {
            let conn = db.0.lock().unwrap();
            assert!(due(&conn, i64::MAX)?.is_empty());
            assert!(lookup(&conn, "b").is_err());
        }
        db.tasks().purge_trash(Some(&task.id))?;
        assert!(db.tasks().purge_expired_session()?);
        let conn = db.0.lock().unwrap();
        assert_eq!(
            conn.query_row("SELECT count(*) FROM bot_schedules", [], |r| r
                .get::<_, i64>(0))?,
            0
        );
        assert!(history(&conn, "b", Page::default())?["items"]
            .as_array()
            .unwrap()
            .is_empty());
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
            "INSERT INTO bot_schedules VALUES('a','brief','report','UTC','10:00','[1]','{}',1,1,1,NULL,NULL)",
            [],
        )?;
        let stamp = ts("2026-03-06T14:30:00Z");
        let Some(Launch::Bot(id)) = launch(&mut db, "a", Some(stamp), None)? else {
            panic!()
        };
        assert!(launch(&mut db, "a", Some(stamp), None)?.is_none());
        assert!(launch(&mut db, "a", None, None).is_err());
        assert_eq!(history(&db, "a", Page::default())?["items"][0]["id"], id);
        assert!(due(&db, stamp)?.is_empty());
        Ok(())
    }
}
