//! Durable preferences and facts are independent of the selected agent's thread.
//! Only the active scope chain is recalled. History stays a separate source of evidence.
use super::*;
use crate::api::mesh_memory;
use axum::{extract::Path, Extension};
use serde::Deserialize;

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(super) struct Filter {
    space: Option<String>,
    project: Option<String>,
    q: Option<String>,
    before: Option<i64>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Entry {
    scope: String,
    #[serde(default)]
    owner: String,
    key: String,
    kind: String,
    value: String,
    expected: Option<i64>,
}

fn checked(text: &str, max: usize) -> Result<&str> {
    let text = text.trim();
    ensure!(
        !text.is_empty() && text.chars().count() <= max,
        "Expected 1–{max} characters"
    );
    Ok(text)
}

fn store(db: &mut Connection, entry: &Entry, flow: Option<&str>) -> Result<Value> {
    let tx = db.transaction()?;
    let key = checked(&entry.key, 80)?;
    let value = checked(&entry.value, 600)?;
    let owner = &entry.owner;
    let valid = match entry.scope.as_str() {
        "global" => owner.is_empty(),
        "space" => tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM spaces WHERE id=?)",
            [owner],
            |r| r.get(0),
        )?,
        "project" => tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM space_projects WHERE project_id=?)",
            [owner],
            |r| r.get(0),
        )?,
        _ => false,
    };
    ensure!(valid, "Unknown memory scope or owner");
    ensure!(
        matches!(entry.kind.as_str(), "decision" | "fact" | "preference"),
        "Unknown memory kind"
    );
    let old = tx
        .query_row(
            "SELECT revision,kind,value FROM bot_memory WHERE scope=? AND owner=? AND key=?",
            params![entry.scope, owner, key],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            },
        )
        .optional()?;
    if let Some((rev, kind, text)) = &old {
        if kind == &entry.kind
            && text == value
            && (entry.scope != "global" || !mesh_memory::conflict(&tx, key)?)
        {
            return Ok(json!({"revision":rev,"changed":false}));
        }
    }
    ensure!(
        entry.expected.unwrap_or(0) == old.as_ref().map_or(0, |x| x.0),
        "Memory changed; read the current revision before replacing it"
    );
    let revision = tx.query_row("INSERT OR REPLACE INTO bot_memory(scope,owner,key,kind,value,flow) VALUES(?,?,?,?,?,?) RETURNING revision",
        params![entry.scope,owner,key,entry.kind,value,flow],|r| r.get::<_,i64>(0))?;
    if entry.scope == "global" {
        mesh_memory::record(&tx, key, Some((&entry.kind, value)))?;
    }
    tx.commit()?;
    Ok(json!({"revision":revision,"changed":true}))
}

pub(super) async fn put(
    State(app): State<Arc<App>>,
    turn: Option<Extension<BotTurn>>,
    Json(entry): Json<Entry>,
) -> ApiResult {
    let flow = turn.as_ref().map(|t| t.0.flow.as_str());
    let value = store(&mut app.db.0.lock().unwrap(), &entry, flow)?;
    if value["changed"] == true {
        jobs::changed(&app)
    }
    Ok(Json(value))
}

pub(super) async fn forget(State(app): State<Arc<App>>, Path(revision): Path<i64>) -> ApiResult {
    let changed = mesh_memory::forget(&mut app.db.0.lock().unwrap(), revision)?;
    if changed == 1 {
        jobs::changed(&app)
    }
    Ok(Json(json!({"forgotten":changed==1,"revision":revision})))
}

// Resolve the real parent instead of trusting a caller-supplied (space, project) pair.
fn space_for(db: &Connection, f: &Filter) -> Result<Option<String>> {
    if let Some(project) = &f.project {
        let space: String = db.query_row(
            "SELECT space_id FROM space_projects WHERE project_id=?",
            [project],
            |r| r.get(0),
        )?;
        ensure!(
            f.space.as_ref().is_none_or(|id| id == &space),
            "Project belongs to another space"
        );
        Ok(Some(space))
    } else {
        Ok(f.space.clone())
    }
}

fn find(db: &Connection, f: &Filter) -> Result<Value> {
    let space = space_for(db, f)?;
    let limit = f.limit.unwrap_or(40).clamp(1, 100);
    let mut stmt = db.prepare(
        "SELECT revision,scope,owner,key,kind,value,
        coalesce((SELECT parent FROM bot_flows WHERE id=bot_memory.flow),flow),updated_at
        FROM bot_memory WHERE ((scope='global' AND owner='') OR (scope='space' AND owner=?1)
        OR (scope='project' AND owner=?2)) AND revision<?3
        AND (?4='' OR instr(lower(key||' '||value),lower(?4))>0)
        ORDER BY revision DESC LIMIT ?5",
    )?;
    let mut items=stmt.query_map(params![space,f.project,f.before.unwrap_or(i64::MAX),f.q.as_deref().unwrap_or("").trim(),limit+1],|r|{
        Ok(json!({"revision":r.get::<_,i64>(0)?,"scope":r.get::<_,String>(1)?,"owner":r.get::<_,String>(2)?,
            "key":r.get::<_,String>(3)?,"kind":r.get::<_,String>(4)?,"value":r.get::<_,String>(5)?,
            "flow":r.get::<_,Option<String>>(6)?,"updated_at":r.get::<_,i64>(7)?}))
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    let next = if items.len() > limit {
        items.pop();
        Some(items[limit - 1]["revision"].clone())
    } else {
        None
    };
    for item in &mut items {
        if item["scope"] == "global" {
            let key = item["key"].as_str().unwrap();
            if mesh_memory::conflict(db, key)? {
                item["choices"] = mesh_memory::choices(db, key)?;
            }
        }
    }
    Ok(json!({"items":items,"next":next}))
}

pub(super) async fn list(State(app): State<Arc<App>>, Query(f): Query<Filter>) -> ApiResult {
    Ok(Json(find(&app.db.0.lock().unwrap(), &f)?))
}

#[derive(serde::Serialize)]
struct Fact {
    revision: i64,
    scope: String,
    owner: String,
    key: String,
    kind: String,
    value: String,
}

pub(super) struct Recall {
    facts: Vec<Fact>,
    recent: Vec<Value>,
}

pub(super) fn load(db: &Connection, settings: &Value) -> Result<Recall> {
    let mut f = Filter {
        space: settings["space"].as_str().map(str::to_string),
        project: settings["project"].as_str().map(str::to_string),
        ..Default::default()
    };
    // Resolve the scope chain before scoring. A remote project is not a local project of the same name.
    if settings["host"].as_str().is_some_and(|s| !s.is_empty()) || space_for(db, &f).is_err() {
        f.project = None;
    }
    let space = space_for(db, &f)?;
    let mut stmt=db.prepare("SELECT revision,scope,owner,key,kind,value FROM bot_memory
        WHERE (scope='global' AND owner='' AND NOT EXISTS(SELECT 1 FROM mesh_memory m WHERE m.key=bot_memory.key AND m.conflict))
           OR (scope='space' AND owner=?1) OR (scope='project' AND owner=?2)
        ORDER BY CASE scope WHEN 'project' THEN 2 WHEN 'space' THEN 1 ELSE 0 END DESC,revision DESC")?;
    let facts = stmt
        .query_map(params![space, f.project], |r| {
            Ok(Fact {
                revision: r.get(0)?,
                scope: r.get(1)?,
                owner: r.get(2)?,
                key: r.get(3)?,
                kind: r.get(4)?,
                value: r.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut recent = Vec::new();
    if let Some(project) = f.project {
        let mut stmt = db.prepare(
            "SELECT id,text,data,answer FROM bot_items WHERE project=? AND decision
            AND kind IN ('ask','request.answered','race') AND json_extract(data,'$.actor') IS NOT 'bot' ORDER BY seq DESC LIMIT 6",
        )?;
        let mut rows = stmt.query([project])?;
        while let Some(r) = rows.next()? {
            let parse = |n| -> Result<Value> {
                Ok(serde_json::from_str(
                    r.get::<_, Option<String>>(n)?.as_deref().unwrap_or("null"),
                )?)
            };
            let data = parse(2)?;
            let answer = parse(3)?;
            let form = data
                .pointer("/createSurface/dataModel/question/interaction")
                .unwrap_or(&data["interaction"]);
            let summary = if form.is_null() {
                r.get::<_, String>(1)?
            } else {
                if form["kind"] != "question" {
                    continue;
                }
                let Ok(values) = crate::agents::interaction::validate_answers(form, &answer) else {
                    continue;
                };
                form["questions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .zip(values)
                    .map(|(q, a)| {
                        format!("{} → {}", q["text"].as_str().unwrap_or(""), a.join(", "))
                    })
                    .collect::<Vec<_>>()
                    .join(" · ")
            };
            recent.push(json!({"id":r.get::<_,String>(0)?,"summary":summary.chars().take(180).collect::<String>()}));
            if recent.len() == 3 {
                break;
            }
        }
    }
    Ok(Recall { facts, recent })
}

// Borrow tokens from the folded string. Adjacent Han characters form one term,
// and punctuation, whitespace and script changes break the pair.
fn words(text: &str, mut emit: impl FnMut(&str)) {
    let mut start = None;
    let mut previous = None;
    for (i, c) in text
        .char_indices()
        .chain(std::iter::once((text.len(), ' ')))
    {
        let han =
            matches!(c as u32,0x3400..=0x4dbf|0x4e00..=0x9fff|0xf900..=0xfaff|0x20000..=0x323af);
        if !han && c.is_alphanumeric() {
            start.get_or_insert(i);
        } else if let Some(from) = start.take() {
            if i - from > 1 || text.as_bytes()[from].is_ascii_digit() {
                emit(&text[from..i]);
            }
        }
        if han {
            if let Some(from) = previous {
                emit(&text[from..i + c.len_utf8()]);
            }
            previous = Some(i);
        } else {
            previous = None;
        }
    }
}

impl Recall {
    pub(super) fn rank(self, text: &str) -> Value {
        use std::collections::{HashMap, HashSet};
        let query = text.to_lowercase();
        let mut terms = HashMap::new();
        words(&query, |term| {
            if !matches!(
                term,
                "the"
                    | "and"
                    | "to"
                    | "of"
                    | "or"
                    | "in"
                    | "at"
                    | "an"
                    | "for"
                    | "with"
                    | "on"
                    | "is"
                    | "do"
                    | "are"
                    | "what"
                    | "which"
                    | "should"
                    | "how"
                    | "we"
                    | "this"
                    | "my"
                    | "please"
                    | "use"
                    | "这次"
                    | "什么"
                    | "怎么"
                    | "哪个"
                    | "我们"
                    | "需要"
                    | "可以"
                    | "请问"
                    | "如何"
                    | "使用"
            ) {
                let index = terms.len();
                terms.entry(term.to_owned()).or_insert(index);
            }
        });
        let mut counts = vec![0usize; terms.len()];
        let mut seen = HashSet::new();
        let mut rows = Vec::new();
        for fact in self.facts {
            if !seen.insert(fact.key.clone()) {
                continue;
            }
            let exact = query.contains(&fact.key.to_lowercase());
            let mut hits = Vec::new();
            words(&fact.value.to_lowercase(), |word| {
                if let Some(&id) = terms.get(word) {
                    hits.push(id)
                }
            });
            hits.sort_unstable();
            hits.dedup();
            for &id in &hits {
                counts[id] += 1
            }
            rows.push((fact, exact, hits));
        }
        // Stable ties retain scope and recency. A repeated/common word alone
        // should never displace a newer preference.
        let n = rows.len();
        rows.sort_by_cached_key(|(_, exact, hits)| {
            let score = hits
                .iter()
                .map(|&id| counts[id])
                .filter(|&df| df * 2 <= n)
                .map(|df| 1000 * n / df)
                .sum::<usize>();
            std::cmp::Reverse((*exact, score))
        });
        let mut left = 4096usize;
        let mut memory = Vec::new();
        for (fact, _, _) in rows.into_iter().take(16) {
            let item = json!(fact);
            if let Some(rest) = left.checked_sub(item.to_string().len()) {
                left = rest;
                memory.push(item);
            }
        }
        json!({"memory":memory,"recent_project_decisions":self.recent})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn body_matches_before_truncation_and_never_resurrects_overrides() -> Result<()> {
        let mut db = sample()?;
        for (key, value) in [
            ("ios.device", "模拟器验收选 iPhone 16 Pro"),
            ("payment", "Use sandbox credentials for purchases"),
            ("theme", "hidden preference"),
        ] {
            let mut entry = pref("global", "", value);
            entry.key = key.into();
            store(&mut db, &entry, None)?;
        }
        store(&mut db, &pref("project", "inspiration", "dark"), None)?;
        for i in 0..20 {
            let mut entry = pref("global", "", "Please use the latest setting");
            entry.key = format!("latest.{i}");
            store(&mut db, &entry, None)?;
        }
        let recall = || load(&db, &json!({"project":"inspiration"}));
        for (query, key) in [
            ("这次验收选哪个模拟器？", "ios.device"),
            ("SANDBOX sandbox credentials", "payment"),
            ("测试 iPhone 16", "ios.device"),
            ("ios.device sandbox credentials", "ios.device"),
            ("please use the", "theme"),
            ("hidden preference", "theme"),
        ] {
            let data = recall()?.rank(query);
            assert_eq!(data["memory"][0]["key"], key, "{query}");
            assert_eq!(data["memory"].as_array().unwrap().len(), 16);
            assert!(!data.to_string().contains("hidden preference"));
        }
        Ok(())
    }

    #[test]
    fn older_bilingual_preference_survives_a_large_workspace() -> Result<()> {
        use std::time::Instant;
        let dir = tempfile::tempdir()?;
        let db = crate::sqlite::Db::open(&dir.path().join("memory.sqlite"), dir.path())?;
        let settings = json!({"project":"inspiration"});
        let mut inserted = 0;
        for count in [1, 20, 10_000] {
            {
                let mut writer = db.0.lock().unwrap();
                let tx = writer.transaction()?;
                let mut q = tx.prepare(
                    "INSERT INTO bot_memory(scope,owner,key,kind,value)
                    VALUES('project','inspiration',?,'preference',?)",
                )?;
                for i in inserted..count {
                    let value = if i == 0 {
                        "Build report_42 使用矢量缩略图".to_owned()
                    } else {
                        format!("导出报表 {i} keep the original aspect ratio")
                    };
                    q.execute(params![format!("hint.{i}"), value])?;
                }
                drop(q);
                tx.commit()?;
                inserted = count;
            }
            let start = Instant::now();
            let recall = db.read_report(|conn| {
                let result = load(conn, &settings)?;
                // Reading on the report connection leaves the writer available.
                assert!(db.0.try_lock().is_ok());
                Ok(result)
            })?;
            let read = start.elapsed();
            let data = recall.rank("Which build uses 矢量缩略图？");
            eprintln!("Memory {count} read {read:?} total {:?}", start.elapsed());
            assert_eq!(data["memory"][0]["key"], "hint.0");
            assert!(data["memory"].as_array().unwrap().len() <= 16);
        }
        Ok(())
    }

    fn sample() -> Result<Connection> {
        let dir = tempfile::tempdir()?;
        let db = crate::sqlite::Db::open(std::path::Path::new(":memory:"), dir.path())?
            .0
            .into_inner()
            .unwrap();
        db.execute_batch(
            "INSERT INTO projects(id,name,workdir) VALUES ('other','Other','/tmp');
            INSERT INTO space_projects VALUES('other','personal');",
        )?;
        Ok(db)
    }
    fn pref(scope: &str, owner: &str, value: &str) -> Entry {
        Entry {
            scope: scope.into(),
            owner: owner.into(),
            kind: "preference".into(),
            key: "theme".into(),
            value: value.into(),
            expected: None,
        }
    }

    #[test]
    fn project_overrides_space_and_global_without_crossing_contexts() -> Result<()> {
        let mut db = sample()?;
        for entry in [
            pref("project", "inspiration", "dark"),
            pref("space", "personal", "light"),
            pref("global", "", "system"),
        ] {
            store(&mut db, &entry, None)?;
        }
        for (config, value) in [
            (json!({"project":"inspiration"}), "dark"),
            (json!({"space":"personal","project":"other"}), "light"),
            (
                json!({"space":"personal","host":"peer","project":"inspiration"}),
                "light",
            ),
            (json!({"space":"another","project":"inspiration"}), "system"),
            (json!({}), "system"),
        ] {
            let data = load(&db, &config)?.rank("theme");
            assert_eq!(data["memory"].as_array().unwrap().len(), 1);
            assert_eq!(data["memory"][0]["value"], value);
        }
        assert!(store(&mut db, &pref("project", "missing", "blue"), None).is_err());
        assert!(store(&mut db, &pref("global", "other", "blue"), None).is_err());
        Ok(())
    }
    #[test]
    fn prompt_budget_and_search_pages_are_independent() -> Result<()> {
        let mut db = sample()?;
        for i in 0..200 {
            let mut entry = pref("global", "", &"测".repeat(200));
            entry.key = format!("记忆-{i:03}");
            store(&mut db, &entry, None)?;
        }
        let recalled = load(&db, &json!({}))?.rank("请查记忆-003");
        assert_eq!(recalled["memory"][0]["key"], "记忆-003");
        assert!(recalled["memory"].to_string().len() <= 4200);
        let mut f = Filter {
            q: Some("记忆-00".into()),
            limit: Some(5),
            ..Default::default()
        };
        let first = find(&db, &f)?;
        f.before = first["next"].as_i64();
        assert!(f.before.is_some());
        let second = find(&db, &f)?;
        assert_eq!(first["items"][4]["key"], "记忆-005");
        assert_eq!(second["items"][0]["key"], "记忆-004");
        assert!(second["next"].is_null());
        Ok(())
    }
}
