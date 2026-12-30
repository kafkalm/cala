//! Plans are claimed on the execution host in the same transaction as their turns.
mod clock;
pub(crate) mod history;
mod plans;
#[cfg(test)]
mod tests;
use crate::{
    task::{agent_choice::SessionChoice, repository::Repository as Tasks},
    topic::{repository::Repository as Topics, NewTopic},
    App,
};
use anyhow::{bail, ensure, Context, Result};
pub(crate) use clock::Preview;
use clock::{now, occurrence, Rule};
pub(crate) use plans::{lookup, page, upsert, Page};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{path::Path, sync::Arc};
// Only a transition back to a visible, unarchived session resets the clock.
// Both recovery paths run this in the same transaction as the restore.
pub(crate) fn restore(db: &Connection, topic: &str, task: Option<&str>) -> Result<()> {
    let mut stmt = db.prepare(
        "SELECT s.id,s.zone,s.time,s.days,s.rule FROM schedules s
        LEFT JOIN visible_tasks t ON t.id=coalesce(s.task,s.target_task)
        JOIN topics o ON o.id=coalesce(t.topic_id,s.target_topic,s.owner_topic)
        WHERE o.id=?1 AND o.archived_at IS NULL AND (?2 IS NULL OR t.id=?2) AND s.enabled AND (coalesce(s.task,s.target_task) IS NULL OR t.id IS NOT NULL)",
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
            "UPDATE schedules SET next_at=?,enabled=? WHERE id=?",
            params![due, due > stamp, id],
        )?;
    }
    Ok(())
}

// A steer belongs to the same logical turn, including after native restarts.
pub(crate) fn turn_schedule(db: &Connection, task: &str) -> rusqlite::Result<Option<String>> {
    db.query_row(
        "SELECT schedule FROM schedule_runs WHERE start=(SELECT id FROM metric_events
         WHERE task_id=? AND kind='started' ORDER BY id DESC LIMIT 1)",
        [task],
        |r| r.get(0),
    )
    .optional()
}

pub(crate) struct Launch {
    pub task: String,
    pub start: i64,
    pub work: crate::task::handoff::Work,
}

pub(crate) fn can_run(item: &Value, manual: bool) -> bool {
    item["archived"] != true
        && item["busy"] != true
        && (item["blocked"] != true || (manual && item["retryable"] == true))
}

// Caller keeps this transaction open until the turn and its history are durable.
pub(crate) fn claim(tx: &Transaction<'_>, id: &str, due: Option<i64>) -> Result<Option<Value>> {
    let mut item = lookup(tx, id)?;
    // Explicit retry acknowledges this schedule's own failure. Never take over
    // an unrelated conversation that needs a user's attention.
    if !can_run(&item, due.is_none()) {
        ensure!(
            due.is_some(),
            "Cannot start schedule: {}",
            if item["archived"] == true {
                "restore the Topic first"
            } else {
                item["blockedReason"].as_str().unwrap_or("already running")
            }
        );
        return Ok(None);
    }
    if let Some(stamp) = due {
        let planned = item["next"].as_i64().unwrap();
        if item["enabled"] != true || planned > stamp {
            return Ok(None);
        }
        let rule: Option<Rule> = serde_json::from_value(item["rule"].clone())?;
        let zone = item["zone"].as_str().unwrap();
        let time = item["time"].as_str().unwrap();
        let days: Vec<u8> = serde_json::from_value(item["days"].clone())?;
        let merged = clock::merged(rule.as_ref(), zone, time, &days, planned, stamp)?;

        if matches!(rule, Some(Rule::At(_))) {
            tx.execute(
                "UPDATE schedules SET enabled=0,updated_at=max(updated_at+1,?) WHERE id=?",
                params![stamp, id],
            )?;
        } else {
            let next_at = occurrence(rule.as_ref(), zone, time, &days, stamp, planned)?;
            tx.execute(
                "UPDATE schedules SET next_at=? WHERE id=?",
                params![next_at, id],
            )?;
        }
        item["merged"] = merged.into();
        item["planned_at"] = planned.into();
    }
    Ok(Some(item))
}

pub(crate) fn prepare(tx: &Transaction<'_>, item: &Value, data: &Path) -> Result<Launch> {
    let id = item["id"].as_str().unwrap();
    let name = item["name"].as_str().unwrap();
    let prompt = item["prompt"].as_str().unwrap();
    let execution = item["execution"].as_str().unwrap();
    let project = item["project"].as_str().context("Missing project")?;
    let task_id = item["task"].as_str().or(item["target_task"].as_str());
    let topic_id = item["topic"].as_str().or(item["target_topic"].as_str());
    let (task, work) = if let Some(task) = task_id {
        // The first Agent process can fail before a native thread exists.
        // Retry that start in the same logical session with the current prompt.
        let fresh = item["taskStatus"] == "failed" && Tasks::needs_first_start(tx, task)?;
        let mut work = Tasks::claim_on(tx, task, (!fresh).then_some(prompt), false)?;
        if fresh {
            work.1 = prompt.to_owned();
        }
        (task.to_owned(), work)
    } else {
        let choice = serde_json::from_value::<Option<SessionChoice>>(item["choice"].clone())?
            .unwrap_or_default();
        if let Some(topic) = topic_id {
            let default = tx.query_row(
                "SELECT default_provider,default_model FROM projects WHERE id=?",
                [project],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let tree = Topics::worktree_on(tx, topic, data)?;
            let spec = choice
                .worker
                .spec(&default, topic, name, prompt, tree.as_deref())?;
            let task = spec.insert(tx)?;
            let work = Tasks::claim_on(tx, &task, None, false)?;
            (task, work)
        } else {
            let input = NewTopic {
                project_id: project.into(),
                title: name.into(),
                prompt: Some(prompt.into()),
                ..Default::default()
            };
            let (task, _, work) = Topics::start_on(tx, &input, &choice, data)?;
            (task, work)
        }
    };
    let start = tx.last_insert_rowid();
    // Bind only the scope the plan did not already own. The target is part
    // of the claim, not something inferred from the latest successful run.
    if execution == "new_session" && topic_id.is_none() {
        tx.execute("UPDATE schedules SET target_topic=(SELECT topic_id FROM tasks WHERE id=?),updated_at=max(updated_at+1,?) WHERE id=?",params![task,now(),id])?;
    } else if execution == "continue_session" && task_id.is_none() {
        tx.execute(
            "UPDATE schedules SET target_task=?,updated_at=max(updated_at+1,?) WHERE id=?",
            params![task, now(), id],
        )?;
    }
    tx.execute("UPDATE events SET payload=json_set(payload,'$.schedule',?1,'$.schedule_name',?2,'$.prompt',?4,
            '$.agent_config',json_object('agent',s.provider_name,'provider_id',s.connection_id,'model',x.model,
            'reasoning_effort',x.reasoning_effort,'service_tier',x.service_tier))
        FROM sessions s JOIN task_execution x ON x.task_id=s.task_id
        WHERE events.id=?3 AND events.task_id=s.task_id",params![id,name,start,prompt])?;
    let merged = item["merged"].as_i64();
    let planned = item["planned_at"].as_i64();
    tx.execute("INSERT INTO schedule_runs(start,schedule,at,project,planned_at,trigger_kind,execution,agent,model,merged)
        SELECT ?,?,?,?,?,?,?,s.provider_name,x.model,? FROM sessions s JOIN task_execution x ON x.task_id=s.task_id WHERE s.task_id=?",
        params![start,id,now(),project,planned,if planned.is_some(){"automatic"}else{"manual"},execution,merged,task])?;
    Ok(Launch { task, start, work })
}

fn due(db: &Connection, stamp: i64) -> Result<Vec<String>> {
    let mut stmt=db.prepare("SELECT id FROM schedules s WHERE enabled=1 AND next_at<=?
        AND (task IS NULL OR EXISTS(SELECT 1 FROM visible_tasks t JOIN topics o ON o.id=t.topic_id WHERE t.id=s.task AND o.archived_at IS NULL))
        AND (owner_topic IS NULL OR EXISTS(SELECT 1 FROM topics o WHERE o.id=s.owner_topic AND o.archived_at IS NULL))
        ORDER BY next_at")?;
    let ids = stmt
        .query_map([stamp], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(ids)
}
pub(crate) async fn run(
    app: Arc<App>,
    start: impl Fn(&Arc<App>, &str, Option<i64>) -> Result<Option<String>>,
) {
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
                    if let Err(error) = start(&app, &id, Some(stamp)) {
                        eprintln!("Schedule {id}: {error}");
                    }
                }
            }
            Err(error) => eprintln!("Schedules: {error}"),
        }
    }
}
