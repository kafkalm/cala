//! One writer per project. Evidence stays in SQLite until a valid result commits.
use super::{App, Result};
use futures_util::future::{AbortHandle, Abortable};
use futures_util::stream::{FuturesUnordered, StreamExt};
use rusqlite::{params, Connection};
use std::{sync::Arc, time::Duration};

const COLLECT_SECS: u64 = 2;
const SESSIONS: usize = 4;

pub(super) struct Report {
    pub row: i64,
    pub body: String,
    pub manual: bool,
    pub same_thread: Option<String>,
}

pub(super) struct Batch {
    pub project: String,
    pub name: String,
    pub generation: i64,
    pub attempts: u32,
    retry_size: usize,
    pub reports: Vec<Report>,
}

impl Batch {
    // A retry rejoins the queue at its due time. Reports already waiting then
    // get a turn first, but later arrivals cannot starve an older retry.
    pub fn load(&mut self, db: &Connection, limit: usize) -> Result<()> {
        let mut stmt = db.prepare(
            "SELECT e.rowid,e.body,e.attempts,e.retry_size,
                    s.kind IN ('email','gmail') AND COALESCE(e.url LIKE 'https://x.com/i/web/status/%',0),
                    CASE WHEN s.kind='github' AND instr(e.url,'#')>0 THEN (
                        SELECT prev.finding FROM radar_evidence prev
                        WHERE prev.source=e.source AND prev.url IS NOT NULL AND prev.finding IS NOT NULL
                          AND substr(prev.url,1,instr(prev.url||'#','#')-1)=substr(e.url,1,instr(e.url,'#')-1)
                        ORDER BY prev.rowid LIMIT 1
                    ) END
             FROM radar_evidence e JOIN radar_sources s ON s.id=e.source
             WHERE s.project=? AND e.analyzed=0 AND e.retry_at<=unixepoch()
             ORDER BY max(COALESCE(e.received_at,0),e.retry_at*1000),e.rowid LIMIT ?",
        )?;
        let mut rows = stmt.query(params![self.project, limit])?;
        self.reports.clear();
        let mut bytes = 0;
        while let Some(row) = rows.next()? {
            let attempts = row.get(2)?;
            let retry_size = row.get(3)?;
            if self.reports.is_empty() {
                self.attempts = attempts;
                self.retry_size = retry_size;
            } else if (attempts, retry_size) != (self.attempts, self.retry_size) {
                break;
            }
            let body: String = row.get_ref(1)?.as_str()?.chars().take(12_000).collect();
            bytes += body.len();
            self.reports.push(Report {
                row: row.get(0)?,
                body,
                manual: row.get(4)?,
                same_thread: row.get(5)?,
            });
            // Bound read-ahead for long reports before ranking and tokenizing
            // outside the shared database lock. The prompt decides the final fit.
            if self.reports.len() == retry_size
                || bytes >= limit * super::prompt::OUTPUT_PER_REPORT * 8
            {
                break;
            }
        }
        Ok(())
    }

    pub fn backoff(&self) -> Duration {
        // Keep the old first retry delay. Repeated failures back off up to an hour.
        Duration::from_secs((120u64 << self.attempts.min(5)).min(3600))
    }
}

fn pending(db: &Connection, active: &[&str]) -> Result<Vec<Batch>> {
    let mut projects = db.prepare(
        "SELECT p.id,p.name,COALESCE(r.generation,0)
         FROM radar_evidence e JOIN radar_sources s ON s.id=e.source
         JOIN projects p ON p.id=s.project LEFT JOIN project_radars r ON r.project=p.id
         WHERE COALESCE(r.running,1) AND COALESCE(r.analysis_retry_at,0)<=unixepoch()
           AND e.analyzed=0 AND e.retry_at<=unixepoch()
           AND p.id NOT IN (SELECT value FROM json_each(?1))
           AND (e.retry_at>0 OR COALESCE(e.received_at,0) <= (unixepoch()-?2)*1000)
         GROUP BY p.id ORDER BY min(e.rowid) LIMIT ?3",
    )?;
    let rows = projects.query_map(
        params![
            serde_json::to_string(active)?,
            COLLECT_SECS,
            SESSIONS - active.len()
        ],
        |r| {
            Ok(Batch {
                project: r.get(0)?,
                name: r.get(1)?,
                generation: r.get(2)?,
                attempts: 0,
                retry_size: 0,
                reports: Vec::new(),
            })
        },
    )?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(in crate::radar) async fn run(app: &Arc<App>) {
    let mut jobs = FuturesUnordered::new();
    loop {
        if jobs.len() < SESSIONS {
            let db = app.db.0.lock().unwrap();
            let mut active = app.radar_analyses.lock().unwrap();
            let batches = pending(&db, &active.keys().map(String::as_str).collect::<Vec<_>>());
            match batches {
                Ok(batches) => {
                    for mut batch in batches {
                        let (cancel, registration) = AbortHandle::new_pair();
                        active.insert(
                            batch.project.clone(),
                            crate::radar::Analysis {
                                id: uuid::Uuid::new_v4(),
                                started: std::time::Instant::now(),
                                cancel,
                            },
                        );
                        jobs.push(async move {
                            let result =
                                Abortable::new(super::analyze(app, &mut batch), registration).await;
                            (batch.project, result)
                        });
                    }
                }
                Err(e) => eprintln!("Radar queue: {e}"),
            }
        }
        tokio::select! {
            Some((project,result)) = jobs.next(), if !jobs.is_empty() => {
                app.radar_analyses.lock().unwrap().remove(&project);
                if let Ok(Err(e)) = result { eprintln!("Radar analysis: {e}"); }
            }
            _ = tokio::time::sleep(Duration::from_secs(1)), if jobs.len() < SESSIONS => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        persist,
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

    fn next_batch(db: &Connection) -> Result<Batch> {
        let mut batch = pending(db, &[])?.remove(0);
        batch.load(db, 128)?;
        Ok(batch)
    }

    #[test]
    fn a_project_runs_once_while_other_projects_continue() -> Result<()> {
        let db = fixture();
        for i in 0..40 {
            add(&db, "a", i, "Test");
        }
        add(&db, "c", 1, "Separate");
        db.execute(
            "UPDATE radar_evidence SET received_at=(unixepoch()+10)*1000 WHERE source='a'",
            [],
        )?;
        assert_eq!(pending(&db, &[])?.len(), 1);
        db.execute(
            "UPDATE radar_evidence SET received_at=0 WHERE external_id='0'",
            [],
        )?;
        let mut batch = next_batch(&db)?;
        prepare(&mut batch, &[], None)?;
        assert_eq!(batch.reports.len(), 40);
        let other = pending(&db, &["p"])?;
        assert_eq!(other.len(), 1);
        assert_eq!(other[0].project, "q");
        Ok(())
    }

    #[test]
    fn malformed_batch_shrinks_and_fresh_evidence_can_pass_it() -> Result<()> {
        let mut db = fixture();
        for i in 0..4 {
            add(&db, "a", i, "Bad");
        }
        let batch = next_batch(&db)?;
        save(&mut db, &batch, "[truncated")?;
        assert!(pending(&db, &[])?.is_empty());
        add(&db, "a", 4, "Healthy");
        let healthy = next_batch(&db)?;
        assert_eq!(healthy.reports.len(), 1);
        save(&mut db, &healthy, r#"[{"action":"ignore","ids":[1]}]"#)?;
        db.execute(
            "UPDATE radar_evidence SET retry_at=unixepoch() WHERE analyzed=0",
            [],
        )?;
        let half = next_batch(&db)?;
        assert_eq!(half.reports.len(), 2);
        assert_eq!(half.backoff().as_secs(), 240);
        save(&mut db, &half, "[truncated")?;
        let rest = next_batch(&db)?;
        assert_eq!(rest.reports.len(), 2);
        assert_ne!(half.reports[0].row, rest.reports[0].row);
        db.execute(
            "UPDATE radar_evidence SET retry_at=unixepoch() WHERE analyzed=0",
            [],
        )?;
        let one = next_batch(&db)?;
        assert_eq!(one.reports.len(), 1);
        assert_eq!(one.backoff().as_secs(), 480);
        Ok(())
    }

    #[test]
    fn empty_reply_splits_once_and_does_not_monopolize_the_queue() -> Result<()> {
        let mut db = fixture();
        for id in 1..=8 {
            add(&db, "a", id, "Original");
        }
        let batch = next_batch(&db)?;
        save(&mut db, &batch, "[]")?;
        add(&db, "a", 9, "Arrived before retry");
        db.execute(
            "UPDATE radar_evidence SET retry_at=unixepoch() WHERE attempts=1",
            [],
        )?;
        let fresh = next_batch(&db)?;
        assert_eq!(fresh.reports.len(), 1);
        assert_eq!(fresh.reports[0].body, "Arrived before retry");
        save(&mut db, &fresh, r#"[{"action":"ignore","ids":[1]}]"#)?;
        let retry = next_batch(&db)?;
        assert_eq!(retry.reports.len(), 4);
        Ok(())
    }

    #[test]
    fn provider_outage_survives_restart_without_blocking_other_projects() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let open = || -> Result<Connection> {
            Ok(crate::sqlite::Db::open(&dir.path().join("db"), dir.path())?
                .0
                .into_inner()
                .unwrap())
        };
        let mut db = open()?;
        db.execute_batch("INSERT INTO radar_sources(id,project,kind,target) VALUES('a','inspiration','push','a');
             INSERT INTO projects(id,name,workdir) VALUES('q','Other','/q');
             INSERT INTO radar_sources(id,project,kind,target) VALUES('c','q','push','c');")?;
        add(&db, "a", 1, "Login");
        let batch = next_batch(&db)?;
        persist(&mut db, &batch, Err(anyhow::anyhow!("Disconnected")))?;
        add(&db, "a", 2, "new");
        add(&db, "c", 3, "other");
        drop(db);
        let db = open()?;
        let ready = pending(&db, &[])?;
        assert_eq!(ready.len(), 1);
        assert_eq!(ready[0].project, "q");
        db.execute_batch(
            "UPDATE project_radars SET analysis_retry_at=0; UPDATE radar_evidence SET retry_at=0;",
        )?;
        let retry = next_batch(&db)?;
        assert_eq!(retry.reports.len(), 1);
        assert_eq!(retry.attempts, 1);
        Ok(())
    }

    #[test]
    fn unreadable_response_retries_only_the_batch_that_fit() -> Result<()> {
        let mut db = fixture();
        for id in 1..=3 {
            add(&db, "a", id, &" a".repeat(5000));
        }
        let mut batch = next_batch(&db)?;
        let third = batch.reports[2].row;
        prepare(&mut batch, &[], Some(12_000))?;
        assert_eq!(batch.reports.len(), 2);
        save(&mut db, &batch, "truncated [")?;
        let delayed: usize = db.query_row(
            "SELECT count(*) FROM radar_evidence WHERE analyzed=0 AND retry_at>unixepoch() AND error IS NOT NULL",
            [],
            |row| row.get(0),
        )?;
        assert_eq!(delayed, 2);
        let next = next_batch(&db)?;
        assert_eq!(next.reports.len(), 1);
        assert_eq!(next.reports[0].row, third);
        Ok(())
    }

    #[test]
    fn short_reports_get_a_share_of_older_candidates() -> Result<()> {
        let db = fixture();
        add(&db, "a", 1, "export PDF repeatedly");
        add(&db, "b", 1, "保存草稿闪退");
        let batch = next_batch(&db)?;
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
        let batch = next_batch(&db)?;
        save(
            &mut db,
            &batch,
            r#"[
            {"ids":[7,1,2],"action":"new","title":"Problem","kind":"issue"},
            {"ids":[0,2,3,40],"action":"ignore"},
            {"ids":[4],"action":"match","finding_id":"outside"},
            {"ids":[5],"action":"unknown"}
        ]"#,
        )?;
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
        let mut small = next_batch(&db)?;
        let (guide, prompt) = prepare(&mut small, &findings, Some(4096))?;
        let input: Value = serde_json::from_str(&prompt)?;
        assert_eq!(input[0]["text"], small.reports[0].body);
        let candidates = guide.data["existing"].as_array().unwrap();
        assert!(!candidates.is_empty() && candidates.len() < 32);
        let bpe = bpe_openai::o200k_base();
        let tokens =
            bpe.count(&guide.guide) + bpe.count(&guide.data.to_string()) + bpe.count(&prompt);
        assert!(tokens + small.reports.len() * 128 + 512 <= 4096);
        let mut large = next_batch(&db)?;
        prepare(&mut large, &findings, Some(65536))?;
        assert!(small.reports.len() < large.reports.len());
        assert_eq!(large.reports.len(), 20);
        let mut tiny = next_batch(&db)?;
        let (_, prompt) = prepare(&mut tiny, &[], Some(1024))?;
        let input: Value = serde_json::from_str(&prompt)?;
        let text = input[0]["text"].as_str().unwrap();
        assert!(!text.is_empty() && tiny.reports[0].body.starts_with(text));
        assert!(text.len() < tiny.reports[0].body.len());
        assert_eq!(tiny.reports.len(), 1);
        Ok(())
    }

    fn save(db: &mut Connection, batch: &Batch, answer: &str) -> Result<()> {
        persist(db, batch, Ok(answer.to_owned()))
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
                let batch = next_batch(&db)?;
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
    fn followups_keep_the_github_thread_and_only_consume_claimed_reports() -> Result<()> {
        use crate::{radar, sqlite::Db};
        use serde_json::json;

        let dir = tempfile::tempdir()?;
        let db = Db::open(&dir.path().join("db"), dir.path())?;
        let topic = db.topics().topic("inspiration", "Login")?;
        let task = db
            .topics()
            .entry(&topic.id, &Default::default(), dir.path())?;
        db.tasks().claim(&task.id, None, false)?;
        db.tasks().bind_native_session(&task.id, "original")?;
        let mut c = db.0.lock().unwrap();
        c.execute_batch(
            "INSERT INTO project_radars(project,auto_start) VALUES('inspiration',1);
             INSERT INTO radar_sources(id,project,kind,target) VALUES
                ('gh','inspiration','github','owner/repo'),('mail','inspiration','gmail','@x-notifications');",
        )?;
        c.execute(
            "INSERT INTO radar_findings(id,project,title,kind,auto_start,topic_id)
                   VALUES('login','inspiration','Login','issue',0,?)",
            [&topic.id],
        )?;
        c.execute_batch(
            "INSERT INTO radar_evidence(source,external_id,body,url,finding,analyzed)
             VALUES('gh','issue','Login','https://github.com/owner/repo/issues/42','login',1);
             INSERT INTO radar_evidence(source,external_id,body,url,received_at) VALUES
                ('mail','manual','Manual','https://x.com/i/web/status/42',0),
                ('gh','log-1','log-1','https://github.com/owner/repo/issues/42#issuecomment-90',0);",
        )?;
        for i in 2..=6 {
            add(&c, "gh", i, &format!("log-{i}"));
        }
        let mut batch = next_batch(&c)?;
        let mut options: Vec<_> = (0..40).map(|i| finding(i, "Other")).collect();
        options.push(Finding {
            id: "login".into(),
            ..finding(40, "Login")
        });
        let options = rank(options, &batch.reports);
        assert_eq!(options.len(), 32);
        assert_eq!(options[0].id, "login");
        let (_, prompt) = prepare(&mut batch, &options, None)?;
        let inputs: Value = serde_json::from_str(&prompt)?;
        assert_eq!(inputs[1]["same_thread"], "login");
        assert!(inputs[0].get("same_thread").is_none());
        save(
            &mut c,
            &batch,
            r#"[{"ids":[1,2,3,4,5,6,7],"action":"match","finding_id":"login"}]"#,
        )?;
        let pending = |c: &rusqlite::Connection| {
            c.query_row(
                "SELECT count(*) FROM radar_evidence WHERE pending_followup=1",
                [],
                |r| r.get::<_, i64>(0),
            )
        };
        assert_eq!(pending(&c)?, 6);
        assert!(radar::follow_up(&c.transaction()?, "login", "Login")?.is_none());
        drop(c);
        db.tasks().finish(&task.id, "completed", json!({}))?;
        let mut c = db.0.lock().unwrap();
        let tx = c.transaction()?;
        let (id, work) = radar::follow_up(&tx, "login", "Login")?.unwrap();
        assert_eq!(id, task.id);
        assert_eq!(work.3.as_deref(), Some("original"));
        assert!(!work.1.contains("Manual"));
        assert!(work.1.contains("log-5") && !work.1.contains("log-6"));
        assert_eq!(pending(&tx)?, 1);
        tx.rollback()?;
        assert_eq!(pending(&c)?, 6);
        c.execute_batch(
            "UPDATE project_radars SET auto_start=0; UPDATE project_radars SET auto_start=1;",
        )?;
        assert_eq!(pending(&c)?, 0);
        add(&c, "gh", 7, "fresh");
        let batch = next_batch(&c)?;
        save(
            &mut c,
            &batch,
            r#"[{"ids":[1],"action":"match","finding_id":"login"}]"#,
        )?;
        assert_eq!(pending(&c)?, 1);
        c.execute(
            "UPDATE topics SET archived_at=unixepoch() WHERE id=?",
            [&topic.id],
        )?;
        assert_eq!(pending(&c)?, 0);
        Ok(())
    }

    #[test]
    fn invalid_titles_back_off_and_stale_results_do_not_commit() -> Result<()> {
        let mut db = fixture();
        add(&db, "a", 1, "Feedback");
        let batch = next_batch(&db)?;
        db.execute(
            "INSERT INTO project_radars(project,running,generation) VALUES('p',1,1)",
            [],
        )?;
        save(&mut db, &batch, r#"[{"ids":[1],"action":"ignore"}]"#)?;
        let current = next_batch(&db)?;
        assert_eq!(current.generation, 1);
        save(
            &mut db,
            &current,
            r#"[{"ids":[1],"action":"new","kind":"issue","title":" "}]"#,
        )?;
        assert_eq!(db.query_row("SELECT count(*) FROM radar_evidence WHERE attempts=1 AND retry_at>unixepoch() AND error IS NOT NULL",[],|r|r.get::<_,i64>(0))?,1);
        Ok(())
    }
}
