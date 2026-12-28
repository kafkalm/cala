mod batch;
mod prompt;

use super::{values, App};
use crate::agents::{Agent, AgentKind};
use anyhow::{ensure, Context, Result};
pub(super) use batch::run;
use batch::{Batch, Report};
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

async fn classify_batch(app: &Arc<App>, batch: &mut Batch) -> Result<String> {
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
    let capacity = (window.unwrap_or(prompt::FALLBACK) / prompt::OUTPUT_PER_REPORT).max(1);
    batch.load(&app.db.0.lock().unwrap(), capacity)?;
    let existing = prompt::candidates(app, batch)?;
    let (instructions, prompt) = prompt::prepare(batch, &existing, window)?;
    let _work = app.awake.work();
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
    let answer = agent.ask(model.as_deref(), &prompt).await?;
    agent.record_api_success(app, service.as_ref(), model.as_deref());
    // A teardown error must not discard an already completed answer.
    if let Err(error) = agent.terminate().await {
        eprintln!("Radar classifier cleanup: {error}");
    }
    Ok(answer)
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

async fn analyze(app: &Arc<App>, batch: &mut Batch) -> Result<()> {
    let project = batch.project.clone();
    let Some(result) =
        super::during_run(app, &project, batch.generation, classify_batch(app, batch)).await?
    else {
        return Ok(());
    };
    let mut conn = app.db.0.lock().unwrap();
    // Restart takes the same DB lock. A reply already being polled when
    // cancellation arrived must not commit results or schedule a failed retry.
    if app.radar_analyses.lock().unwrap()[&project]
        .cancel
        .is_aborted()
    {
        return Ok(());
    }
    if batch.reports.is_empty() {
        // A model or account lookup failed before we could size a prompt.
        batch.load(&conn, 1)?;
    }
    persist(&mut conn, batch, result)
}

fn persist(conn: &mut rusqlite::Connection, batch: &Batch, result: Result<String>) -> Result<()> {
    let service_failed = result.is_err();
    let decisions = result.and_then(|answer| parse_decisions(&answer, &batch.reports));
    let mut tx = conn.transaction()?;
    if !super::current(&tx, &batch.project, batch.generation)? {
        return Ok(());
    }
    let delay = batch.backoff().as_secs();
    if service_failed {
        // A failed launch or disconnected provider affects the project. Do not
        // spend its entire backlog launching more sessions against a down service.
        tx.execute(
            "INSERT INTO project_radars(project,analysis_retry_at) VALUES(?,unixepoch()+?)
             ON CONFLICT(project) DO UPDATE SET analysis_retry_at=excluded.analysis_retry_at",
            params![batch.project, delay],
        )?;
    }
    let groups = decisions.unwrap_or_else(|err| {
        vec![Group {
            decision: Err(err),
            reports: batch.reports.iter().collect(),
        }]
    });
    let mut failures = Vec::new();
    let mut failed_count: usize = 0;
    for group in groups {
        let rows = serde_json::to_string(&group.reports.iter().map(|r| r.row).collect::<Vec<_>>())?;
        let result = group
            .decision
            .and_then(|decision| apply(&mut tx, &batch.project, decision, &group.reports, &rows));
        if let Err(err) = result {
            failed_count += group.reports.len();
            failures.push((rows, err.to_string()));
        }
    }
    // Split the failed subset as a whole. An empty array has one missing ID
    // per report, but should not produce a separate session for each one.
    for (rows, error) in failures {
        tx.execute(
            "UPDATE radar_evidence SET retry_at=unixepoch()+?,error=?,attempts=attempts+1,retry_size=?
             WHERE analyzed=0 AND rowid IN (SELECT value FROM json_each(?))",
            params![delay,error,failed_count.div_ceil(2),rows],
        )?;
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
) -> Result<()> {
    let tx = conn.savepoint()?;
    let manual: Vec<_> = reports.iter().filter(|r| r.manual).map(|r| r.row).collect();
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
            } else {
                let id = Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO radar_findings(id,project,title,kind,auto_start)
                     VALUES (?1,?2,?3,?4,?5 AND COALESCE((SELECT auto_start FROM project_radars WHERE project=?2),0))",
                    params![id,project,title,kind,manual.is_empty()],
                )?;
                Some(id)
            }
        }
    };
    let updated = tx.execute(
        "UPDATE radar_evidence SET analyzed=1,finding=?1,error=NULL,retry_at=0,attempts=0,retry_size=0,
            pending_followup=EXISTS(
                SELECT 1 FROM radar_findings f JOIN topics t ON t.id=f.topic_id
                JOIN project_radars r ON r.project=f.project
                WHERE f.id=?1 AND r.auto_start AND NOT f.archived AND t.archived_at IS NULL)
                AND rowid NOT IN (SELECT value FROM json_each(?3))
         WHERE analyzed=0 AND rowid IN (SELECT value FROM json_each(?2))",
        params![finding, rows, serde_json::to_string(&manual)?],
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
    let pending = values(
        &app.db.0.lock().unwrap(),
        "SELECT json_object('p',f.project,'id',f.id,'generation',r.generation)
         FROM radar_findings f JOIN project_radars r ON r.project=f.project
         LEFT JOIN topics t ON t.id=f.topic_id LEFT JOIN tasks a ON a.id=t.entry_task_id
         WHERE f.id IN (
             SELECT id FROM radar_findings WHERE auto_start=1 AND retry_at<=unixepoch()
             UNION SELECT finding FROM radar_evidence WHERE pending_followup=1)
           AND r.running AND r.auto_start AND NOT f.archived AND f.retry_at<=unixepoch()
           AND (f.topic_id IS NULL OR (t.archived_at IS NULL AND a.status='completed'))
         ORDER BY f.rowid LIMIT 32",
        [],
    )?;
    for row in pending {
        let id = row["id"].as_str().unwrap();
        if let Err(e) = crate::commands::start_finding(
            app,
            row["p"].as_str().unwrap(),
            id,
            row["generation"].as_i64(),
        ) {
            app.db.0.lock().unwrap().execute(
                "UPDATE radar_findings SET retry_at=unixepoch()+120,start_error=? WHERE id=?",
                params![format!("{e:?}"), id],
            )?;
        }
    }
    Ok(())
}
