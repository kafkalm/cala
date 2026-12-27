mod batch;
mod prompt;

use super::{values, App};
use crate::agents::{Agent, AgentKind};
use anyhow::{ensure, Context, Result};
pub(super) use batch::run;
use batch::{Batch, Report};
use prompt::Finding;
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::Value;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Deserialize, PartialEq)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Decision {
    Ignore,
    Match { finding_id: String },
    New { kind: String, title: String },
}

struct Group<'a> {
    decision: Result<Decision>,
    reports: Vec<&'a Report>,
}

async fn classify_batch<'a>(
    app: &Arc<App>,
    batch: &'a Batch,
    existing: &[Finding],
) -> Result<Vec<Group<'a>>> {
    let (provider, model, account, connection, catalog) = app.db.0.lock().unwrap().query_row(
        "SELECT p.default_provider,p.default_model,
                COALESCE(a.account,(SELECT id FROM subscription_accounts WHERE source='chatgpt' ORDER BY priority,id LIMIT 1)),
                p.default_connection_id,v.provider_id
         FROM projects p JOIN project_provider v ON v.id=p.id
         LEFT JOIN project_accounts a ON a.project_id=p.id WHERE p.id=?",
        [&batch.project],
        |r| Ok((r.get::<_,String>(0)?, r.get::<_,Option<String>>(1)?, r.get::<_,String>(2)?,
                r.get::<_,Option<String>>(3)?, r.get::<_,String>(4)?)),
    )?;
    let kind = AgentKind::parse(&provider)?;
    if let Some(id) = connection.as_deref() {
        crate::model_providers::validate(&app.db.0.lock().unwrap(), id, kind.name())?;
    }
    let (service, model) = crate::model_providers::Service::selection(
        app,
        kind,
        connection.as_deref(),
        model.as_deref(),
    )
    .await?;
    let env = if let Some(id) = connection.as_deref() {
        let selected = crate::model_providers::account(id).unwrap_or(&account);
        crate::subscriptions::session_env(app, kind, Some(id), selected)
    } else {
        crate::subscriptions::legacy_source(kind.name())
            .map(|s| (s.env)(app, &account))
            .unwrap_or_default()
    };
    let dir = app.data.join("radar-analysis");
    std::fs::create_dir_all(&dir)?;
    let cwd = dir.to_str().context("Invalid Radar directory")?;
    let window = app
        .model_catalogs
        .context_window(app, kind, &catalog, model.as_deref())
        .await;
    let (instructions, prompt) = prompt::prepare(batch, existing, window)?;
    let mut agent = Agent::spawn(
        kind,
        kind.permission_modes()[0],
        cwd,
        crate::agents::SessionOptions {
            tools: kind.context_only(app),
            model: model.as_deref(),
            instructions,
            env,
            service: service.as_ref().map(|service| (app, service)),
            ..Default::default()
        },
    )
    .await?;
    let result = agent.ask(model.as_deref(), &prompt).await;
    agent.terminate().await?;
    let answer = result?;
    agent.record_api_success(app, service.as_ref(), model.as_deref());
    parse_decisions(&answer, batch.reports())
}

fn parse_decision(value: &Value) -> Result<Decision> {
    let mut decision = Decision::deserialize(value).context("Invalid Radar decision")?;
    if let Decision::New { kind, title } = &mut decision {
        *title = title.trim().to_owned();
        ensure!(
            matches!(kind.as_str(), "issue" | "request")
                && !title.is_empty()
                && title.chars().count() <= 500,
            "Invalid finding"
        );
    }
    Ok(decision)
}

// Keep groups intact. A missing or repeated ID invalidates that report only.
fn parse_decisions<'a>(answer: &str, reports: &'a [Report]) -> Result<Vec<Group<'a>>> {
    let text = answer.trim();
    let json = text
        .strip_prefix("```json")
        .and_then(|s| s.strip_suffix("```"))
        .unwrap_or(text);
    let raw: Vec<Value> = serde_json::from_str(json.trim()).context("Invalid Radar response")?;
    let mut groups: Vec<Group> = Vec::new();
    let mut owners = vec![Vec::new(); reports.len()];
    for value in raw {
        let Some(ids) = value["ids"].as_array() else {
            continue;
        };
        let decision = parse_decision(&value);
        // SQLite identifies new findings by project and title. Two groups with
        // the same title must also share the same review policy.
        let index = groups
            .iter()
            .position(|group| match (&group.decision, &decision) {
                (Ok(Decision::New { title: a, .. }), Ok(Decision::New { title: b, .. })) => a == b,
                (Ok(a), Ok(b)) => a == b,
                _ => false,
            })
            .unwrap_or_else(|| {
                groups.push(Group {
                    decision,
                    reports: Vec::new(),
                });
                groups.len() - 1
            });
        for id in ids {
            if let Some(n) = id.as_u64().and_then(|n| n.checked_sub(1)) {
                if let Some(slot) = owners.get_mut(n as usize) {
                    slot.push(index);
                }
            }
        }
    }
    for (report, slots) in reports.iter().zip(owners) {
        match slots.as_slice() {
            [index] => groups[*index].reports.push(report),
            _ => groups.push(Group {
                decision: Err(anyhow::anyhow!(if slots.is_empty() {
                    "Missing Radar decision"
                } else {
                    "Duplicate Radar decision"
                })),
                reports: vec![report],
            }),
        }
    }
    groups.retain(|g| !g.reports.is_empty());
    Ok(groups)
}

async fn analyze(app: &Arc<App>, batch: &Batch) -> Result<()> {
    let existing = prompt::candidates(app, batch)?;
    let Some(result) = super::during_run(
        app,
        &batch.project,
        batch.generation,
        classify_batch(app, batch, &existing),
    )
    .await?
    else {
        return Ok(());
    };
    persist(&mut app.db.0.lock().unwrap(), batch, &existing, result)
}

fn persist(
    conn: &mut rusqlite::Connection,
    batch: &Batch,
    existing: &[Finding],
    result: Result<Vec<Group<'_>>>,
) -> Result<()> {
    let mut tx = conn.transaction()?;
    if !super::current(&tx, &batch.project, batch.generation)? {
        return Ok(());
    }
    let groups = result.unwrap_or_else(|err| {
        vec![Group {
            decision: Err(err),
            reports: batch.reports().iter().collect(),
        }]
    });
    // Check once, before inserting anything from this batch.
    let newest: Option<String> = tx
        .query_row(
            "SELECT id FROM radar_findings WHERE project=? ORDER BY rowid DESC LIMIT 1",
            [&batch.project],
            |row| row.get(0),
        )
        .optional()?;
    let changed = newest.as_deref() != existing.first().map(|f| f.id.as_str());
    for group in groups {
        let rows = serde_json::to_string(&group.reports.iter().map(|r| r.row).collect::<Vec<_>>())?;
        let result = group.decision.and_then(|decision| {
            apply(
                &mut tx,
                &batch.project,
                decision,
                &group.reports,
                &rows,
                changed,
            )
        });
        if let Err(err) = result {
            tx.execute(
                "UPDATE radar_evidence SET retry_at=unixepoch()+120,error=?
                 WHERE analyzed=0 AND rowid IN (SELECT value FROM json_each(?))",
                params![err.to_string(), rows],
            )?;
        }
    }
    tx.commit()?;
    Ok(())
}

fn apply(
    conn: &mut rusqlite::Transaction<'_>,
    project: &str,
    decision: Decision,
    reports: &[&Report],
    rows: &str,
    changed: bool,
) -> Result<()> {
    let tx = conn.savepoint()?;
    let finding = match decision {
        Decision::Ignore => None,
        Decision::Match { finding_id } => {
            ensure!(
                tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM radar_findings WHERE project=? AND id=?)",
                    [project, &finding_id],
                    |r| r.get::<_, bool>(0),
                )?,
                "Unknown matching finding"
            );
            Some(finding_id)
        }
        Decision::New { kind, title } => {
            let existing = tx
                .query_row(
                    "SELECT id FROM radar_findings WHERE project=? AND title=?",
                    params![project, title],
                    |r| r.get::<_, String>(0),
                )
                .optional()?;
            if existing.is_some() {
                existing
            } else if changed && !reports.iter().any(|r| r.rechecking) {
                // Only overlapping batches can hit this. A due row with no
                // error marks a single recheck, distinct from a failed turn.
                tx.execute(
                    "UPDATE radar_evidence SET retry_at=unixepoch(),error=NULL
                     WHERE analyzed=0 AND rowid IN (SELECT value FROM json_each(?))",
                    [rows],
                )?;
                return Ok(tx.commit()?);
            } else {
                let id = Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO radar_findings(id,project,title,kind,auto_start)
                     VALUES (?1,?2,?3,?4,?5 AND COALESCE((SELECT auto_start FROM project_radars WHERE project=?2),0))",
                    params![id,project,title,kind,!reports.iter().any(|r| r.manual)],
                )?;
                Some(id)
            }
        }
    };
    let updated = tx.execute(
        "UPDATE radar_evidence SET analyzed=1,finding=?,error=NULL,retry_at=0
         WHERE analyzed=0 AND rowid IN (SELECT value FROM json_each(?))",
        params![finding, rows],
    )?;
    ensure!(updated == reports.len(), "Evidence already analyzed");
    if let Some(id) = finding {
        tx.execute(
            "INSERT INTO events(task_id,kind,payload)
             SELECT t.entry_task_id,'radar.feedback',json_object('finding_id',f.id,'source_id',e.source,'external_id',e.external_id)
             FROM radar_findings f JOIN topics t ON t.id=f.topic_id JOIN radar_evidence e ON e.finding=f.id
             WHERE f.id=? AND e.rowid IN (SELECT value FROM json_each(?)) ORDER BY e.rowid",
            params![id,rows],
        )?;
    }
    tx.commit()?;
    Ok(())
}

pub(super) fn dispatch(app: &Arc<App>) -> Result<()> {
    let pending=values(&app.db.0.lock().unwrap(),"SELECT json_object('p',f.project,'id',id,'generation',COALESCE(r.generation,0)) FROM radar_findings f LEFT JOIN project_radars r ON r.project=f.project WHERE COALESCE(r.running,1) AND f.auto_start AND NOT archived AND topic_id IS NULL AND retry_at<=unixepoch() ORDER BY f.rowid LIMIT 32",[])?;
    for row in pending {
        let id = row["id"].as_str().unwrap();
        if let Err(e) = crate::commands::start_finding(
            app,
            row["p"].as_str().unwrap(),
            id,
            row["generation"].as_i64(),
        ) {
            app.db.0.lock().unwrap().execute("UPDATE radar_findings SET retry_at=unixepoch()+120,start_error=? WHERE id=? AND topic_id IS NULL",params![format!("{e:?}"),id])?;
        }
    }
    Ok(())
}
