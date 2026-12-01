use super::values;
use anyhow::Result;
use rusqlite::{params, Connection};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Default, Deserialize)]
pub(crate) struct PageQuery {
    pub before: Option<i64>,
    pub limit: Option<usize>,
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub status: String,
}
const STATUS: &str = "CASE WHEN f.topic_id IS NOT NULL THEN COALESCE(t.status,'working') WHEN f.archived THEN 'archived' ELSE 'pending' END";
fn page(mut rows: Vec<Value>, limit: usize, field: &str) -> Value {
    let more = rows.len() > limit;
    rows.truncate(limit);
    let next = if more {
        rows.last().map(|r| r["cursor"].clone())
    } else {
        None
    };
    json!({field:rows,"next_cursor":next})
}
pub(crate) fn findings(c: &Connection, project: &str, query: &PageQuery) -> Result<Value> {
    let limit = query.limit.unwrap_or(40).clamp(1, 100);
    let search = query.q.trim().to_lowercase();
    let predicate="f.project=?1 AND (?2='' OR instr(lower(f.title),?2)>0 OR EXISTS(SELECT 1 FROM radar_evidence e WHERE e.finding=f.id AND instr(lower(e.body),?2)>0))";
    let sql=format!("SELECT json_object('id',f.id,'cursor',f.rowid,'title',f.title,'kind',f.kind,'status',{STATUS},'topic_id',f.topic_id,'topic_title',o.title,'start_error',f.start_error,'evidence_count',(SELECT count(*) FROM radar_evidence e WHERE e.finding=f.id),'latest_at',(SELECT max(received_at) FROM radar_evidence e WHERE e.finding=f.id),'source_kinds',json((SELECT json_group_array(DISTINCT s.kind) FROM radar_evidence e JOIN radar_sources s ON s.id=e.source WHERE e.finding=f.id)),'source_count',(SELECT count(DISTINCT source) FROM radar_evidence e WHERE e.finding=f.id)) FROM radar_findings f LEFT JOIN topic_states t ON t.id=f.topic_id LEFT JOIN topics o ON o.id=f.topic_id WHERE {predicate} AND (?3='' OR ({STATUS})=?3) AND (?4 IS NULL OR f.rowid<?4) ORDER BY f.rowid DESC LIMIT ?5");
    let rows = values(
        c,
        &sql,
        params![
            project,
            search,
            query.status,
            query.before,
            (limit + 1) as i64
        ],
    )?;
    let mut result = page(rows, limit, "findings");
    if query.before.is_none() {
        let sql=format!("SELECT json_object('status',{STATUS},'count',count(*)) FROM radar_findings f LEFT JOIN topic_states t ON t.id=f.topic_id WHERE {predicate} GROUP BY ({STATUS})");
        let counts = values(c, &sql, params![project, search])?;
        result["counts"] = Value::Object(
            counts
                .into_iter()
                .map(|r| (r["status"].as_str().unwrap().to_owned(), r["count"].clone()))
                .collect(),
        );
    }
    Ok(result)
}
pub(crate) fn evidence(
    c: &Connection,
    project: &str,
    finding: &str,
    query: &PageQuery,
) -> Result<Value> {
    let limit = query.limit.unwrap_or(30).clamp(1, 100);
    let rows=values(c,"SELECT json_object('cursor',e.rowid,'source_id',s.id,'source_kind',s.kind,'target',s.target,'external_id',e.external_id,'text',e.body,'url',e.url,'received_at',e.received_at) FROM radar_evidence e JOIN radar_sources s ON s.id=e.source WHERE s.project=?1 AND e.finding=?2 AND (?3 IS NULL OR e.rowid<?3) AND (?4='' OR instr(lower(e.body),?4)>0) ORDER BY e.rowid DESC LIMIT ?5",params![project,finding,query.before,query.q.trim().to_lowercase(),(limit+1) as i64])?;
    Ok(page(rows, limit, "evidence"))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Connection {
        let db = crate::sqlite::Db::open(
            std::path::Path::new(":memory:"),
            std::path::Path::new("/fixture"),
        )
        .unwrap();
        let c = db.0.into_inner().unwrap();
        c.execute_batch("INSERT INTO projects(id,name,workdir) VALUES('p','Project','/p'),('other','Other','/other'); INSERT INTO radar_sources(id,project,kind,target) VALUES('s','p','push','feedback'),('x','other','push','other');").unwrap();
        for n in 1..=85 {
            c.execute("INSERT INTO radar_findings(id,project,title,kind,auto_start) VALUES(?1,'p',?1,'issue',0)",[format!("issue-{n}")]).unwrap();
        }
        for n in 1..=85 {
            c.execute("INSERT INTO radar_evidence(source,external_id,body,finding) VALUES('s',?1,'登录 100% blank', 'issue-85')",[n.to_string()]).unwrap();
        }
        c
    }
    #[test]
    fn cursor_paging_survives_insert_and_scopes_search() {
        let c = fixture();
        let first = findings(&c, "p", &PageQuery::default()).unwrap();
        assert_eq!(first["findings"].as_array().unwrap().len(), 40);
        assert_eq!(first["counts"]["pending"], 85);
        c.execute("INSERT INTO radar_findings(id,project,title,kind,auto_start) VALUES('new','p','new','issue',0)",[]).unwrap();
        let next = findings(
            &c,
            "p",
            &PageQuery {
                before: first["next_cursor"].as_i64(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(next["findings"][0]["id"], "issue-45");
        assert!(next.get("counts").is_none());
        let last = findings(
            &c,
            "p",
            &PageQuery {
                before: next["next_cursor"].as_i64(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(last["findings"].as_array().unwrap().len(), 5);
        assert!(last["next_cursor"].is_null());
        let found = findings(
            &c,
            "p",
            &PageQuery {
                q: "100%".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(found["findings"].as_array().unwrap().len(), 1);
        assert_eq!(found["findings"][0]["evidence_count"], 85);
        assert!(
            findings(&c, "other", &PageQuery::default()).unwrap()["findings"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
    #[test]
    fn evidence_pages_search_and_topic_status() {
        let c = fixture();
        let first = evidence(
            &c,
            "p",
            "issue-85",
            &PageQuery {
                q: "登录".into(),
                limit: Some(40),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(first["evidence"].as_array().unwrap().len(), 40);
        assert!(first["evidence"][0]["received_at"].as_i64().unwrap() > 0);
        let next = evidence(
            &c,
            "p",
            "issue-85",
            &PageQuery {
                before: first["next_cursor"].as_i64(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(next["evidence"][0]["external_id"], "45");
        assert!(
            evidence(&c, "other", "issue-85", &PageQuery::default()).unwrap()["evidence"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        c.execute_batch("INSERT INTO topics(id,project_id,title) VALUES('t','p','Repair login'); INSERT INTO tasks(id,topic_id,title,prompt,status,permission_mode) VALUES('task','t','Repair','inspect','needs_input','ask_for_approval'); UPDATE radar_findings SET topic_id='t' WHERE id='issue-85'; UPDATE radar_findings SET archived=1 WHERE id='issue-84';").unwrap();
        let filtered = findings(
            &c,
            "p",
            &PageQuery {
                status: "needs_you".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(filtered["findings"].as_array().unwrap().len(), 1);
        assert_eq!(filtered["findings"][0]["topic_title"], "Repair login");
        assert_eq!(filtered["counts"]["archived"], 1);
    }
}
