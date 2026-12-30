use super::*;
const INFO: &str = include_str!("info.sql");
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
    let owner = if s(13)?.is_some() {
        "session"
    } else if s(21)?.is_some() {
        "topic"
    } else if s(20)?.as_deref() == Some("legacy_bot") {
        "legacy_bot"
    } else {
        "project"
    };
    Ok(
        json!({"id":s(0)?,"name":s(1)?,"prompt":s(2)?,"zone":s(3)?,"time":s(4)?,"days":parse(5)?,
        "enabled":enabled,"next":next,"updated":r.get::<_,i64>(8)?,
        "project":s(9)?,"projectName":s(10)?,"space":s(11)?,"busy":r.get::<_,bool>(12)?,
        "task":s(13)?,"taskName":s(14)?,"topic":s(15)?,"archived":archived,"taskStatus":s(17)?,
        "blocked":reason.is_some(),"blockedReason":reason,"deferred":enabled && !archived && next<=now(),
        "rule":parse(19)?, "owner":owner, "execution":s(20)?,
        "target_topic":s(22)?, "target_task":s(23)?, "choice":parse(24)?["choice"],
        "topicName":s(25)?,"targetTopicName":s(26)?,"executionTopic":s(27)?,
        "retryable":reason.as_deref()==Some("attention") && r.get::<_,Option<bool>>(29)?.unwrap_or(false),
        "targetArchived":r.get::<_,bool>(28)?}),
    )
}

pub(crate) fn lookup(db: &Connection, id: &str) -> Result<Value> {
    Ok(db.query_row(
        &format!("{INFO} WHERE s.id=? AND (s.task IS NULL OR t.id IS NOT NULL)"),
        [id],
        info,
    )?)
}

#[derive(Deserialize, Default)]
pub(crate) struct Page {
    q: Option<String>,
    #[serde(default)]
    include_targets: bool,
    #[serde(default)]
    core_only: bool,
    project: Option<String>,
    task: Option<String>,
    topic: Option<String>,
    archived: Option<bool>,
    before: Option<i64>,
    limit: Option<usize>,
}

pub(crate) fn page(db: &Connection, p: Page) -> Result<Value> {
    let task = p
        .task
        .map(|id| {
            db.query_row(
                "SELECT coalesce((SELECT task_id FROM sessions WHERE id=?1),?1)",
                [id],
                |r| r.get::<_, String>(0),
            )
        })
        .transpose()?;
    let field = if p.include_targets {
        "coalesce(s.task,s.target_task)"
    } else {
        "s.task"
    };
    let scope = if p.core_only {
        "s.execution != 'legacy_bot'"
    } else {
        "1"
    };
    let filter=format!("{scope} AND (s.task IS NULL OR t.id IS NOT NULL)
        AND (?1 IS NULL OR instr(lower(s.name||' '||s.prompt||' '||coalesce(p.name,'')||' '||coalesce(t.title,'')||' '||coalesce(owner.title,'')),lower(?1))>0)
        AND (?2 IS NULL OR {field}=?2) AND (?3 IS NULL OR owner.id=?3) AND (?4 IS NULL OR json_extract(s.settings,'$.project')=?4)");
    let archived_count: i64 = if p.archived == Some(false) {
        db.query_row(
            &format!(
                "SELECT count(*) FROM ({INFO} WHERE {filter} AND owner.archived_at IS NOT NULL)"
            ),
            params![p.q, task, p.topic, p.project],
            |r| r.get(0),
        )?
    } else {
        0
    };
    let mut stmt=db.prepare(&format!("{INFO} WHERE {filter}
        AND (?5 IS NULL OR (owner.archived_at IS NOT NULL)=?5)
        ORDER BY owner.archived_at IS NOT NULL, CASE WHEN ?3 IS NOT NULL THEN t.rowid END,s.enabled DESC,s.next_at,s.id LIMIT ?6 OFFSET ?7"))?;
    let limit = p.limit.unwrap_or(40).clamp(1, 100);
    let offset = p.before.unwrap_or(0);
    let mut items = stmt
        .query_map(
            params![p.q, task, p.topic, p.project, p.archived, limit + 1, offset],
            info,
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let next = (items.len() > limit).then_some(offset + limit as i64);
    items.truncate(limit);
    Ok(json!({"items":items,"next":next,"archivedCount":archived_count}))
}

// IDs accepted from the CLI can refer to either a logical Session or a Task.
// Only the stable Task ID is persisted.
fn session(db: &Connection, id: &str) -> Result<(String, String, String)> {
    db.query_row(
        "SELECT t.id,o.id,o.project_id FROM sessions a JOIN visible_tasks t ON t.id=a.task_id
        JOIN topics o ON o.id=t.topic_id WHERE (a.id=?1 OR t.id=?1) AND o.archived_at IS NULL
        AND t.id NOT IN (SELECT id FROM inactive_racers)",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
    .optional()?
    .context("Choose an active session")
}
fn project_of(db: &Connection, topic: &str) -> Result<String> {
    db.query_row(
        "SELECT project_id FROM topics WHERE id=? AND archived_at IS NULL",
        [topic],
        |r| r.get(0),
    )
    .optional()?
    .context("Choose an active Topic")
}

struct Binding {
    project: Option<String>,
    topic: Option<String>,
    task: Option<String>,
    execution: String,
    target_topic: Option<String>,
    target_task: Option<String>,
}
impl Binding {
    fn resolve(db: &Connection, old: &Value, input: &Value, legacy: bool) -> Result<Self> {
        let field = |key: &str| -> Result<Option<String>> {
            match input.get(key) {
                None | Some(Value::Null) => Ok(None),
                Some(v) => Ok(Some(
                    v.as_str()
                        .with_context(|| format!("Expected {key} ID"))?
                        .to_owned(),
                )),
            }
        };
        let previous = |key: &str| old[key].as_str().map(str::to_owned);
        let owner = if legacy {
            "legacy_bot"
        } else if let Some(v) = input.get("owner") {
            v.as_str().context("Expected schedule owner")?
        } else if input["task"].is_string() {
            "session"
        } else if input["topic"].is_string() {
            "topic"
        } else {
            old["owner"].as_str().unwrap_or("project")
        };
        ensure!(
            owner != "legacy_bot" || legacy || old["owner"] == "legacy_bot",
            "Unsupported schedule owner"
        );
        let mut project = field("project")?;
        let mut topic = None;
        let mut task = None;
        match owner {
            "project" | "legacy_bot" => {
                ensure!(
                    input["topic"].is_null() && input["task"].is_null(),
                    "Unexpected topic or task owner"
                );
                if input.get("project").is_none() {
                    project = previous("project");
                }
                ensure!(
                    owner == "legacy_bot" || project.is_some(),
                    "Choose a project"
                );
            }
            "topic" => {
                ensure!(
                    input["task"].is_null(),
                    "Use target_task to select a reusable session"
                );
                let id = field("topic")?
                    .or_else(|| previous("topic"))
                    .context("Choose a Topic")?;
                let p = project_of(db, &id)?;
                ensure!(
                    project.as_ref().is_none_or(|x| x == &p),
                    "Topic belongs to another project"
                );
                project = Some(p);
                topic = Some(id);
            }
            "session" => {
                let id = field("task")?
                    .or_else(|| previous("task"))
                    .context("Choose a session")?;
                let (t, o, p) = session(db, &id)?;
                ensure!(
                    project.as_ref().is_none_or(|x| x == &p)
                        && field("topic")?.is_none_or(|x| x == o),
                    "Session outside owner scope"
                );
                project = Some(p);
                task = Some(t);
            }
            _ => bail!("Unknown schedule owner"),
        }
        let mode = match input.get("execution") {
            Some(v) => v.as_str().context("Expected execution mode")?,
            None if owner == "legacy_bot" => "legacy_bot",
            None if owner == "session" => "continue_session",
            None if old["owner"] == owner => old["execution"].as_str().unwrap(),
            None => bail!("Choose new_session or continue_session"),
        };
        // A project can allocate a Topic, but allocating a fresh one every run
        // is deliberately disabled. First-run allocation is still available.
        ensure!(
            mode != "new_topic",
            "Creating a new Topic on every run is not enabled"
        );
        ensure!(
            match mode {
                "new_session" => matches!(owner, "project" | "topic"),
                "continue_session" => owner != "legacy_bot",
                "legacy_bot" => owner == "legacy_bot",
                _ => false,
            },
            "Unsupported execution for this schedule owner"
        );
        let same_scope = old["owner"] == owner
            && project == previous("project")
            && (owner != "topic" || topic == previous("topic"))
            && task == previous("task")
            && old["execution"] == mode;
        let changed = !same_scope
            || input.get("target_topic").is_some()
            || input.get("target_task").is_some();
        let (mut target_topic, mut target_task) =
            (previous("target_topic"), previous("target_task"));
        if changed {
            target_topic = field("target_topic")?;
            target_task = field("target_task")?;
            if let Some(id) = &target_topic {
                ensure!(
                    mode == "new_session"
                        && owner == "project"
                        && Some(project_of(db, id)?) == project,
                    "Choose a Topic in this project"
                );
            }
            if let Some(id) = &target_task {
                let (t, o, p) = session(db, id)?;
                ensure!(
                    mode == "continue_session"
                        && task.is_none()
                        && Some(p) == project
                        && topic.as_ref().is_none_or(|x| x == &o),
                    "Choose a session in this scope"
                );
                target_task = Some(t);
            }
        }
        if old["busy"] == true
            || matches!(old["blockedReason"].as_str(), Some("approval" | "input"))
        {
            ensure!(
                same_scope
                    && target_topic == previous("target_topic")
                    && target_task == previous("target_task"),
                "Cannot move an active schedule"
            );
        }
        Ok(Self {
            project,
            topic,
            task,
            execution: mode.into(),
            target_topic,
            target_task,
        })
    }
}

pub(crate) fn upsert(tx: &Transaction<'_>, input: &Value, legacy: Option<Value>) -> Result<Value> {
    let (id, mut draft, mut settings) = if let Some(id) = input["id"].as_str() {
        let old = lookup(tx, id)?;
        ensure!(old["archived"] != true, "Restore the Topic first");
        if let Some(version) = input["updated"].as_i64() {
            ensure!(
                old["updated"] == version,
                "Schedule changed on another device"
            );
        }
        let raw: String = tx.query_row("SELECT settings FROM schedules WHERE id=?", [id], |r| {
            r.get(0)
        })?;
        (id.to_owned(), old, serde_json::from_str::<Value>(&raw)?)
    } else {
        let zone = legacy
            .as_ref()
            .and_then(|s| s["zone"].as_str())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                jiff::tz::TimeZone::system()
                    .iana_name()
                    .unwrap_or("UTC")
                    .to_owned()
            });
        (
            uuid::Uuid::new_v4().to_string(),
            json!({"enabled":true,"days":[1,2,3,4,5,6,7],"zone":zone}),
            json!({}),
        )
    };
    let mut binding = Binding::resolve(tx, &draft, input, legacy.is_some())?;
    if let Some(defaults) = legacy {
        if draft["execution"] != "legacy_bot" {
            settings = defaults;
            if input.get("project").is_none() && binding.project.is_none() {
                binding.project = settings["project"].as_str().map(str::to_owned);
            }
        }
    } else if binding.execution != "legacy_bot" {
        if draft["execution"] == "legacy_bot" {
            settings = json!({});
        }
        let choice = &mut settings["choice"];
        for key in [
            "agent",
            "model",
            "provider_id",
            "reasoning_effort",
            "service_tier",
        ] {
            if let Some(v) = input.get(key) {
                ensure!(v.is_string() || v.is_null(), "Invalid Agent option");
                choice[key] = v.clone();
            }
        }
    }

    if let Some(v) = input.get("space") {
        settings["space"] = v.clone();
    }
    settings["project"] = json!(binding.project);
    if let Some(project) = binding.project.as_deref() {
        let (space,agent):(String,String)=tx.query_row("SELECT sp.space_id,p.default_provider FROM space_projects sp JOIN projects p ON p.id=sp.project_id WHERE sp.project_id=?",[project],|r|Ok((r.get(0)?,r.get(1)?))).optional()?.context("Unknown project")?;
        if !settings["choice"].is_null() && binding.task.is_none() && binding.target_task.is_none()
        {
            let choice: SessionChoice = serde_json::from_value(settings["choice"].clone())?;
            let default = (agent, None);
            let spec = choice.worker.spec(&default, "", "", "", None)?;
            if let Some(id) = spec.provider_id {
                crate::model_providers::validate(tx, id, spec.agent)?;
            }
        }
        settings["space"] = space.into();
    }
    let same_clock = (draft["enabled"] == true || input["enabled"] != true)
        && draft["next"].is_i64()
        && ["rule", "time", "days", "zone"]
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
    ensure!(prompt.len() <= 100_000, "Prompt too long");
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
    tx.execute("INSERT INTO schedules(id,name,prompt,zone,time,days,settings,enabled,next_at,updated_at,task,rule,owner_topic,execution,target_topic,target_task)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET
        rule=excluded.rule,owner_topic=excluded.owner_topic,execution=excluded.execution,
        target_topic=excluded.target_topic,target_task=excluded.target_task,
        task=excluded.task,name=excluded.name,prompt=excluded.prompt,zone=excluded.zone,time=excluded.time,days=excluded.days,
        settings=excluded.settings,enabled=excluded.enabled,next_at=excluded.next_at,updated_at=max(schedules.updated_at+1,excluded.updated_at)",
        params![id,name,prompt,zone,time,serde_json::to_string(&days)?,settings.to_string(),enabled,due,stamp,binding.task,rule.as_ref().map(serde_json::to_string).transpose()?,binding.topic,binding.execution,binding.target_topic,binding.target_task])?;
    lookup(tx, &id)
}
