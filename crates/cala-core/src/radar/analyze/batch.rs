//! Queue ownership stays in memory. Unfinished evidence is still eligible after a restart.
use super::{App, Result};
use futures_util::stream::{FuturesUnordered, StreamExt};
use rusqlite::{params, Connection};
use std::sync::Arc;

const MAX_REPORTS: usize = 20;
const COLLECT_SECS: u64 = 2;
const BATCH_TOKENS: usize = 12_000;
const SESSIONS: usize = 4;

pub(super) struct Report {
    row: i64,
    pub source: String,
    pub external: String,
    pub body: String,
    pub fresh: bool,
}

pub(super) struct Batch {
    pub project: String,
    pub name: String,
    pub generation: i64,
    pub reports: Vec<Report>,
}

impl Batch {
    fn fit(&mut self) {
        let tokenizer = bpe_openai::o200k_base();
        let mut tokens = 0;
        let mut count = 0;
        for report in &self.reports {
            tokens += tokenizer.count(&report.body);
            // A single long report retains the existing 12,000 character allowance.
            if count > 0 && tokens > BATCH_TOKENS {
                break;
            }
            count += 1;
        }
        self.reports.truncate(count);
    }
}

// Reserve one batch per project per sweep. A slow batch can be overtaken on
// the next sweep, but no project can occupy more than half of the slots.
fn pending(db: &Connection, active: &[Arc<Batch>]) -> Result<Vec<Batch>> {
    let rows: Vec<_> = active
        .iter()
        .flat_map(|b| b.reports.iter().map(|r| r.row))
        .collect();
    let excluded = serde_json::to_string(&rows)?;
    let mut projects = db.prepare(
        "SELECT p.id,p.name,COALESCE(r.generation,0)
         FROM radar_evidence e JOIN radar_sources s ON s.id=e.source
         JOIN projects p ON p.id=s.project LEFT JOIN project_radars r ON r.project=p.id
         WHERE COALESCE(r.running,1) AND e.analyzed=0 AND e.retry_at<=unixepoch()
           AND e.rowid NOT IN (SELECT value FROM json_each(?1))
         GROUP BY p.id
         HAVING count(*)>=?2 OR max(e.retry_at)>0
           OR min(COALESCE(e.received_at,0)) <= (unixepoch()-?3)*1000
         ORDER BY min(e.rowid) LIMIT ?4",
    )?;
    let mut projects = projects
        .query_map(
            params![excluded, MAX_REPORTS, COLLECT_SECS, SESSIONS],
            |r| {
                Ok(Batch {
                    project: r.get(0)?,
                    name: r.get(1)?,
                    generation: r.get(2)?,
                    reports: Vec::new(),
                })
            },
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let busy = |batch: &Batch| active.iter().filter(|b| b.project == batch.project).count();
    projects.sort_by_key(busy);
    projects.retain(|b| busy(b) < 2);
    projects.truncate(SESSIONS - active.len());

    let mut reports = db.prepare(
        "SELECT e.rowid,e.source,e.external_id,substr(e.body,1,12000),e.retry_at=0
         FROM radar_evidence e JOIN radar_sources s ON s.id=e.source
         WHERE s.project=?1 AND e.analyzed=0 AND e.retry_at<=unixepoch()
           AND e.rowid NOT IN (SELECT value FROM json_each(?2))
         ORDER BY e.rowid LIMIT ?3",
    )?;
    for batch in &mut projects {
        batch.reports = reports
            .query_map(params![batch.project, excluded, MAX_REPORTS], |r| {
                Ok(Report {
                    row: r.get(0)?,
                    source: r.get(1)?,
                    external: r.get(2)?,
                    body: r.get(3)?,
                    fresh: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
    }
    Ok(projects)
}

pub(in crate::radar) async fn run(app: &Arc<App>) {
    let mut active = Vec::new();
    let mut jobs = FuturesUnordered::new();
    loop {
        if active.len() < SESSIONS {
            let batches = pending(&app.db.0.lock().unwrap(), &active);
            match batches {
                Ok(batches) => {
                    for mut batch in batches {
                        batch.fit();
                        let batch = Arc::new(batch);
                        active.push(batch.clone());
                        jobs.push(async move {
                            let result = super::analyze(app, &batch).await;
                            (batch, result)
                        });
                    }
                }
                Err(e) => eprintln!("Radar queue: {e}"),
            }
        }
        tokio::select! {
            Some((batch,result)) = jobs.next(), if !jobs.is_empty() => {
                active.retain(|b| !Arc::ptr_eq(b, &batch));
                if let Err(e) = result { eprintln!("Radar analysis: {e}"); }
            }
            _ = tokio::time::sleep(std::time::Duration::from_secs(1)), if active.len() < SESSIONS => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{decisions, persist, rank, Decision};
    use super::*;
    use serde_json::json;

    fn fixture() -> Connection {
        let db = crate::sqlite::Db::open(
            std::path::Path::new(":memory:"),
            std::path::Path::new("/fixture"),
        )
        .unwrap()
        .0
        .into_inner()
        .unwrap();
        db.execute_batch(
            "
          INSERT INTO projects(id,name,workdir) VALUES('p','Project','/p'),('q','Other','/q');
          INSERT INTO radar_sources(id,project,kind,target) VALUES
            ('a','p','push','first'),('b','p','push','second'),('c','q','push','third');
        ",
        )
        .unwrap();
        db
    }

    fn add(db: &Connection, source: &str, id: i32, text: &str) {
        db.execute(
            "INSERT INTO radar_evidence(source,external_id,body,received_at) VALUES(?,?,?,0)",
            params![source, id, text],
        )
        .unwrap();
    }

    #[test]
    fn oldest_report_or_full_batch_triggers_analysis() -> Result<()> {
        let db = fixture();
        for id in 1..MAX_REPORTS {
            crate::radar::record(&db, "a", &id.to_string(), "Feedback", None)?;
        }
        db.execute(
            "UPDATE radar_evidence SET received_at=(unixepoch()+10)*1000",
            [],
        )?;
        assert!(pending(&db, &[])?.is_empty());
        db.execute(
            "UPDATE radar_evidence SET received_at=0 WHERE external_id='1'",
            [],
        )?;
        assert_eq!(pending(&db, &[])?[0].reports.len(), MAX_REPORTS - 1);
        crate::radar::record(&db, "b", "1", "Other source", None)?;
        db.execute(
            "UPDATE radar_evidence SET received_at=(unixepoch()+10)*1000",
            [],
        )?;
        assert_eq!(pending(&db, &[])?[0].reports.len(), MAX_REPORTS);
        Ok(())
    }

    #[test]
    fn long_batches_yield_to_other_projects_and_never_retake_active_rows() -> Result<()> {
        let db = fixture();
        for i in 0..4 {
            add(&db, "a", i, &"🚀".repeat(13_000));
        }
        add(&db, "c", 0, "Separate project");
        let mut batches = pending(&db, &[])?;
        assert_eq!(batches.len(), 2);
        let mut first = batches.remove(0);
        first.fit();
        assert_eq!(first.reports.len(), 1);
        assert_eq!(first.reports[0].body.chars().count(), 12000);
        let mut active = vec![Arc::new(first)];
        let mut batches = pending(&db, &active)?;
        assert_eq!(batches[0].project, "q");
        let mut second = batches.remove(1);
        second.fit();
        assert_eq!(second.reports[0].external, "1");
        active.push(Arc::new(second));
        let remaining = pending(&db, &active)?;
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].reports[0].source, "c");
        Ok(())
    }

    #[test]
    fn unreadable_response_retries_only_the_batch_that_fit() -> Result<()> {
        let mut db = fixture();
        for id in 1..=3 {
            add(&db, "a", id, &" a".repeat(5000));
        }
        let mut batch = pending(&db, &[])?.remove(0);
        batch.fit();
        assert_eq!(batch.reports.len(), 2);
        persist(&mut db, &batch, &[], decisions("truncated [", 2))?;
        let delayed: usize = db.query_row(
            "SELECT count(*) FROM radar_evidence WHERE analyzed=0 AND retry_at>unixepoch() AND error IS NOT NULL",
            [],
            |row| row.get(0),
        )?;
        assert_eq!(delayed, 2);
        let next = pending(&db, &[])?.remove(0);
        assert_eq!(next.reports.len(), 1);
        assert_eq!(next.reports[0].external, "3");
        Ok(())
    }

    #[test]
    fn short_reports_get_a_share_of_older_candidates() -> Result<()> {
        let db = fixture();
        add(&db, "a", 1, "export PDF repeatedly");
        add(&db, "b", 1, "保存草稿闪退");
        let batch = pending(&db, &[])?.remove(0);
        let mut findings: Vec<_> = (0..100)
            .map(|id| json!({"id":id,"title":"export PDF repeatedly"}))
            .collect();
        findings.push(json!({"id":100,"title":"保存草稿闪退"}));
        let selected = rank(findings, &batch.reports);
        assert_eq!(selected.len(), 32);
        assert_eq!(selected[0]["id"], 0);
        assert_eq!(selected[8]["id"], 8);
        assert_eq!(selected[9]["id"], 100);
        Ok(())
    }

    #[test]
    fn reordered_groups_keep_valid_members_and_retry_only_ambiguous_reports() -> Result<()> {
        let mut db = fixture();
        db.execute("INSERT INTO radar_findings(id,project,title,kind,auto_start) VALUES('outside','q','Other','issue',0)",[])?;
        for id in 1..=7 {
            add(&db, "a", id, "text");
        }
        let batch = pending(&db, &[])?.remove(0);
        let answers = decisions(
            r#"[
            {"ids":[7,1,2],"action":"new","title":"Problem","kind":"issue"},
            {"ids":[0,2,3,40],"action":"ignore"},
            {"ids":[4],"action":"match","finding_id":"outside"},
            {"ids":[5],"action":"unknown"}
        ]"#,
            7,
        );
        persist(&mut db, &batch, &[], answers)?;
        let mut statement=db.prepare("SELECT analyzed, error IS NOT NULL AND retry_at>unixepoch(), finding FROM radar_evidence ORDER BY rowid")?;
        let rows = statement
            .query_map([], |r| {
                Ok((
                    r.get::<_, bool>(0)?,
                    r.get::<_, bool>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert!(rows[0].0 && rows[0].2.is_some());
        assert_eq!(rows[0], rows[6]);
        assert_eq!(rows[2], (true, false, None));
        for i in [1, 3, 4, 5] {
            assert_eq!(rows[i], (false, true, None));
        }
        assert!(pending(&db, &[])?.is_empty());
        Ok(())
    }

    #[test]
    fn new_findings_reconsider_concurrent_matches_once_and_ignore_stale_runs() -> Result<()> {
        let mut db = fixture();
        add(&db, "a", 1, "Cannot sign in");
        let batch = pending(&db, &[])?.remove(0);
        db.execute("INSERT INTO radar_findings(id,project,title,kind,auto_start) VALUES('login','p','Login fails','issue',0)",[])?;
        persist(
            &mut db,
            &batch,
            &[],
            Ok(vec![Ok(Decision::New {
                kind: "issue".into(),
                title: "Sign-in failure".into(),
            })]),
        )?;
        let retry = pending(&db, &[])?.remove(0);
        assert!(!retry.reports[0].fresh);
        db.execute(
            "INSERT INTO project_radars(project,running,generation) VALUES('p',1,1)",
            [],
        )?;
        persist(&mut db, &retry, &[], Ok(vec![Ok(Decision::Ignore)]))?;
        let current = pending(&db, &[])?.remove(0);
        assert_eq!(current.generation, 1);
        persist(
            &mut db,
            &current,
            &[],
            Ok(vec![Ok(Decision::Match {
                finding_id: "login".into(),
            })]),
        )?;
        assert_eq!(
            db.query_row("SELECT finding FROM radar_evidence", [], |r| r
                .get::<_, String>(0))?,
            "login"
        );
        Ok(())
    }
}
