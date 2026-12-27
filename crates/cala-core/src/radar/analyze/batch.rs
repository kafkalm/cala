//! In-flight rows are reserved in memory. Unfinished evidence survives a restart.
use super::{App, Result};
use futures_util::stream::{FuturesUnordered, StreamExt};
use rusqlite::{params, Connection};
use std::{
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};

const MAX_REPORTS: usize = 20;
const COLLECT_SECS: u64 = 2;
const SESSIONS: usize = 4;
// This only opens a second slot. The first Agent keeps running until it
// finishes or the user stops Radar.
const SLOW_BATCH: Duration = Duration::from_secs(60);

pub(super) struct Report {
    pub row: i64,
    pub body: String,
    pub rechecking: bool,
    pub manual: bool,
}

pub(super) struct Batch {
    pub project: String,
    pub name: String,
    pub generation: i64,
    started: Instant,
    reports: Vec<Report>,
    // Reserve the full selection during model discovery, then release the
    // unsent tail before waiting for a potentially slow Agent.
    sent: OnceLock<usize>,
}

impl Batch {
    pub fn reports(&self) -> &[Report] {
        &self.reports[..self.sent.get().copied().unwrap_or(self.reports.len())]
    }

    pub fn reserve(&self, count: usize) {
        self.sent.set(count).expect("a batch is prepared once");
    }
}

fn pending(db: &Connection, active: &[Arc<Batch>]) -> Result<Vec<Batch>> {
    let rows: Vec<_> = active
        .iter()
        .flat_map(|b| b.reports().iter().map(|r| r.row))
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
                    started: Instant::now(),
                    reports: Vec::new(),
                    sent: OnceLock::new(),
                })
            },
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    // Prefer an idle project. Only a single slow batch may be overtaken.
    projects.retain(|project| {
        let mut running = active.iter().filter(|b| b.project == project.project);
        match running.next() {
            None => true,
            Some(first) => first.started.elapsed() >= SLOW_BATCH && running.next().is_none(),
        }
    });
    projects.sort_by_key(|project| active.iter().any(|b| b.project == project.project));
    projects.truncate(SESSIONS - active.len());

    let mut reports = db.prepare(
        "SELECT e.rowid,e.body,e.retry_at>0 AND e.error IS NULL,
                s.kind IN ('email','gmail') AND COALESCE(e.url LIKE 'https://x.com/i/web/status/%',0)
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
                    body: r.get_ref(1)?.as_str()?.chars().take(12_000).collect(),
                    rechecking: r.get(2)?,
                    manual: r.get(3)?,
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
                    for batch in batches {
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
    use super::super::{
        parse_decisions, persist,
        prompt::{prepare, rank, Finding},
    };
    use super::*;
    use serde_json::Value;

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
        let first = batches.remove(0);
        prepare(&first, &[], None)?;
        assert_eq!(first.reports().len(), 1);
        assert_eq!(first.reports[0].body.chars().count(), 12000);
        let mut active = vec![Arc::new(first)];
        let normal = pending(&db, &active)?;
        assert_eq!(normal.len(), 1);
        assert_eq!(normal[0].project, "q");
        Arc::get_mut(&mut active[0]).unwrap().started -= SLOW_BATCH;
        let mut batches = pending(&db, &active)?;
        assert_eq!(batches[0].project, "q");
        let second = batches.remove(1);
        prepare(&second, &[], None)?;
        assert_eq!(second.reports[0].row, active[0].reports[1].row);
        active.push(Arc::new(second));
        let remaining = pending(&db, &active)?;
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].project, "q");
        Ok(())
    }

    #[test]
    fn unreadable_response_retries_only_the_batch_that_fit() -> Result<()> {
        let mut db = fixture();
        for id in 1..=3 {
            add(&db, "a", id, &" a".repeat(5000));
        }
        let batch = pending(&db, &[])?.remove(0);
        prepare(&batch, &[], Some(12_000))?;
        assert_eq!(batch.reports().len(), 2);
        persist(
            &mut db,
            &batch,
            &[],
            parse_decisions("truncated [", batch.reports()),
        )?;
        let delayed: usize = db.query_row(
            "SELECT count(*) FROM radar_evidence WHERE analyzed=0 AND retry_at>unixepoch() AND error IS NOT NULL",
            [],
            |row| row.get(0),
        )?;
        assert_eq!(delayed, 2);
        let next = pending(&db, &[])?.remove(0);
        assert_eq!(next.reports.len(), 1);
        assert_eq!(next.reports[0].row, batch.reports[2].row);
        Ok(())
    }

    #[test]
    fn short_reports_get_a_share_of_older_candidates() -> Result<()> {
        let db = fixture();
        add(&db, "a", 1, "export PDF repeatedly");
        add(&db, "b", 1, "保存草稿闪退");
        let batch = pending(&db, &[])?.remove(0);
        let mut findings: Vec<_> = (0..100)
            .map(|id| finding(id, "export PDF repeatedly"))
            .collect();
        findings.push(finding(100, "保存草稿闪退"));
        let selected = rank(findings, &batch.reports);
        assert_eq!(selected.len(), 32);
        assert_eq!(selected[0].id, "0");
        assert_eq!(selected[8].id, "8");
        assert_eq!(selected[9].id, "100");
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
        let answers = parse_decisions(
            r#"[
            {"ids":[7,1,2],"action":"new","title":"Problem","kind":"issue"},
            {"ids":[0,2,3,40],"action":"ignore"},
            {"ids":[4],"action":"match","finding_id":"outside"},
            {"ids":[5],"action":"unknown"}
        ]"#,
            batch.reports(),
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

    fn finding(id: usize, title: &str) -> Finding {
        Finding {
            id: id.to_string(),
            title: title.into(),
            kind: "issue".into(),
        }
    }

    #[test]
    fn budget_counts_candidates_escaped_json_and_output_without_altering_evidence() -> Result<()> {
        let db = fixture();
        for i in 0..20 {
            add(&db, "a", i, &"a\0登录不了".repeat(45));
        }
        let findings: Vec<_> = (0..32).map(|i| finding(i, &" title".repeat(120))).collect();
        let small = pending(&db, &[])?.remove(0);
        let (guide, prompt) = prepare(&small, &findings, Some(4096))?;
        let input: Value = serde_json::from_str(&prompt)?;
        assert_eq!(input[0]["text"], small.reports[0].body);
        let candidates = guide.data["existing"].as_array().unwrap();
        assert!(!candidates.is_empty() && candidates.len() < 32);
        let bpe = bpe_openai::o200k_base();
        let tokens =
            bpe.count(&guide.guide) + bpe.count(&guide.data.to_string()) + bpe.count(&prompt);
        assert!(tokens + small.reports().len() * 128 + 512 <= 4096);
        let large = pending(&db, &[])?.remove(0);
        prepare(&large, &findings, Some(65536))?;
        assert!(small.reports().len() < large.reports().len());
        assert_eq!(large.reports().len(), 20);
        let tiny = pending(&db, &[])?.remove(0);
        let (_, prompt) = prepare(&tiny, &[], Some(1024))?;
        let input: Value = serde_json::from_str(&prompt)?;
        let text = input[0]["text"].as_str().unwrap();
        assert!(!text.is_empty() && tiny.reports[0].body.starts_with(text));
        assert!(text.len() < tiny.reports[0].body.len());
        assert_eq!(tiny.reports().len(), 1);
        Ok(())
    }

    fn save(db: &mut Connection, batch: &Batch, answer: &str) -> Result<()> {
        persist(db, batch, &[], parse_decisions(answer, batch.reports()))
    }

    #[test]
    fn linked_x_mail_needs_review_regardless_of_group_or_arrival_order() -> Result<()> {
        for order in [["a", "b"], ["b", "a"]] {
            for answer in [
                r#"[{"ids":[1,2],"action":"new","title":"Problem","kind":"issue"}]"#,
                r#"[{"ids":[2],"action":"new","title":" Problem ","kind":"issue"},
                      {"ids":[1],"action":"new","title":"Problem","kind":"issue"}]"#,
            ] {
                let mut db = fixture();
                db.execute_batch(
                    "INSERT INTO project_radars(project,auto_start) VALUES('p',1);
                     UPDATE radar_sources SET kind='gmail' WHERE id='b';",
                )?;
                for source in order {
                    add(&db, source, 1, "Login failed");
                }
                db.execute("UPDATE radar_evidence SET url='https://x.com/i/web/status/42' WHERE source='b'",[])?;
                let batch = pending(&db, &[])?.remove(0);
                save(&mut db, &batch, answer)?;
                assert_eq!(
                    db.query_row(
                        "SELECT count(*) FROM radar_findings WHERE NOT auto_start
                   AND (SELECT count(*) FROM radar_evidence WHERE finding=radar_findings.id)=2",
                        [],
                        |r| r.get::<_, i64>(0)
                    )?,
                    1
                );
            }
        }
        Ok(())
    }

    #[test]
    fn failed_reports_recheck_with_their_group_and_invalid_results_back_off() -> Result<()> {
        let mut db = fixture();
        for i in 1..=4 {
            add(&db, "a", i, "Cannot sign in");
        }
        db.execute(
            "UPDATE radar_evidence SET retry_at=unixepoch()-1,error='failed' WHERE external_id='1'",
            [],
        )?;
        let batch = pending(&db, &[])?.remove(0);
        db.execute("INSERT INTO radar_findings(id,project,title,kind,auto_start) VALUES('login','p','Login fails','issue',0)",[])?;
        save(
            &mut db,
            &batch,
            r#"[{"ids":[1,2],"action":"new","kind":"issue","title":"Sign-in failure"},
            {"ids":[3],"action":"new","kind":"other","title":"Title"},
            {"ids":[4],"action":"new","kind":"issue","title":" "}]"#,
        )?;
        assert_eq!(db.query_row("SELECT count(*) FROM radar_evidence WHERE retry_at>unixepoch() AND error IS NOT NULL",[],|r|r.get::<_,i64>(0))?,2);
        let retry = pending(&db, &[])?.remove(0);
        assert_eq!(retry.reports.len(), 2);
        assert!(retry.reports.iter().all(|r| r.rechecking));
        db.execute(
            "INSERT INTO project_radars(project,running,generation) VALUES('p',1,1)",
            [],
        )?;
        save(&mut db, &retry, r#"[{"ids":[1,2],"action":"ignore"}]"#)?;
        let current = pending(&db, &[])?.remove(0);
        assert_eq!(current.generation, 1);
        save(
            &mut db,
            &current,
            r#"[{"ids":[1,2],"action":"match","finding_id":"login"}]"#,
        )?;
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM radar_evidence WHERE finding='login'",
                [],
                |r| r.get::<_, i64>(0)
            )?,
            2
        );
        Ok(())
    }

    #[test]
    fn concurrent_insert_cannot_keep_requeuing_a_new_finding() -> Result<()> {
        let mut db = fixture();
        add(&db, "a", 1, "Unrelated");
        db.execute("INSERT INTO radar_findings(id,project,title,kind,auto_start) VALUES('login','p','Login fails','issue',0)",[])?;
        let answer = r#"[{"ids":[1],"action":"new","kind":"request","title":"PDF"}]"#;
        for _ in 0..2 {
            let batch = pending(&db, &[])?.remove(0);
            save(&mut db, &batch, answer)?;
        }
        assert!(pending(&db, &[])?.is_empty());
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM radar_findings WHERE title='PDF'",
                [],
                |r| r.get::<_, i64>(0)
            )?,
            1
        );
        Ok(())
    }
}
