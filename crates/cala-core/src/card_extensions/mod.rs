//! Card metadata is independent of the Task state machine and delivery queue.
mod github;
pub(crate) mod install;
mod runner;
use crate::App;
use anyhow::{ensure, Result};
use runner::{Manifest, Runner, Slot};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
    sync::{Arc, Mutex},
};

const BUILTINS: &[&str] = &[
    "sources",
    "git",
    "device",
    "timing",
    "finished_at",
    "usage",
    "agent",
];
#[derive(Default)]
pub(crate) struct Extensions {
    state: Mutex<State>,
    pub installer: install::Installer,
}
#[derive(Default)]
struct State {
    runners: HashMap<Slot, Runner>,
    details: HashMap<String, HashMap<String, Vec<Value>>>,
}

#[derive(Default, Serialize)]
struct ItemCounts {
    total: usize,
    alerts: usize,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Zone {
    BelowTitle,
    Footer,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub(crate) struct Setting {
    pub id: String,
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zone: Option<Zone>,
}
struct Settings {
    global: Vec<Setting>,
    projects: HashMap<String, Vec<Setting>>,
}

fn normalize_settings(rows: &mut Vec<Setting>) {
    // Older projects stored the card header progress toggle here.
    rows.retain(|entry| entry.id != "progress");
    if !rows.iter().any(|entry| entry.id == "finished_at") {
        let index = rows
            .iter()
            .position(|entry| entry.id == "timing")
            .map(|i| i + 1)
            .unwrap_or(rows.len());
        rows.insert(
            index,
            Setting {
                id: "finished_at".into(),
                enabled: true,
                zone: None,
            },
        );
    }
}

fn settings(conn: &rusqlite::Connection) -> Result<Settings> {
    use rusqlite::OptionalExtension;
    let global: Option<String> = conn
        .query_row("SELECT entries FROM card_extension_defaults", [], |r| {
            r.get(0)
        })
        .optional()?;
    let mut st = conn.prepare("SELECT project,entries FROM card_extension_settings")?;
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut map = HashMap::new();
    for row in rows {
        let (project, entries) = row?;
        let mut rows: Vec<Setting> = serde_json::from_str(&entries)?;
        normalize_settings(&mut rows);
        map.insert(project, rows);
    }
    let mut global = global
        .as_deref()
        .map(serde_json::from_str)
        .transpose()?
        .unwrap_or_else(defaults);
    normalize_settings(&mut global);
    Ok(Settings {
        global,
        projects: map,
    })
}

fn write_settings(
    conn: &rusqlite::Connection,
    project: Option<&str>,
    entries: &[Setting],
) -> Result<()> {
    let data = serde_json::to_string(entries)?;
    if let Some(id) = project {
        conn.execute(
            "INSERT OR REPLACE INTO card_extension_settings VALUES(?,?)",
            (id, data),
        )?;
    } else {
        conn.execute(
            "INSERT OR REPLACE INTO card_extension_defaults VALUES(1,?)",
            [data],
        )?;
    }
    Ok(())
}
fn defaults() -> Vec<Setting> {
    BUILTINS
        .iter()
        .map(|id| Setting {
            id: id.to_string(),
            enabled: true,
            zone: None,
        })
        .collect()
}

pub(crate) fn catalog(
    app: &App,
    project: Option<&str>,
    owner: bool,
    include_defaults: bool,
) -> Result<Value> {
    let conn = app.db.0.lock().unwrap();
    let mut prefs = settings(&conn)?;
    let custom = if let Some(id) = project {
        conn.query_row("SELECT 1 FROM projects WHERE id=?", [id], |_| Ok(()))?;
        prefs.projects.remove(id)
    } else {
        None
    };
    drop(conn);
    let mut installed = HashMap::new();
    for file in std::fs::read_dir(app.data.join("card-extensions"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let id = file.file_name().to_string_lossy().to_string();
        if let Ok(m) = Manifest::read(&app.data, &id) {
            installed.insert(id, m);
        }
    }
    let describe = |rows| describe_catalog(rows, &installed, owner);
    if include_defaults {
        return Ok(json!({"defaults":describe(prefs.global), "custom":custom.map(describe)}));
    }
    Ok(describe(custom.unwrap_or(prefs.global)))
}

fn describe_catalog(
    mut prefs: Vec<Setting>,
    installed: &HashMap<String, Manifest>,
    owner: bool,
) -> Value {
    let mut ids: Vec<_> = installed.keys().cloned().collect();
    ids.sort();
    for id in ids {
        if !prefs.iter().any(|p| p.id == id) {
            prefs.push(Setting {
                id,
                enabled: false,
                zone: None,
            });
        }
    }
    let mut entries = vec![];
    for p in prefs {
        let mut row = json!(p);
        if let Some(m) = installed.get(&p.id) {
            row = m.describe();
            if let Some(zone) = p.zone {
                row["zone"] = json!(zone);
            }
            row["enabled"] = json!(p.enabled);
            row["locked"] = json!(!owner);
        } else if !BUILTINS.contains(&p.id.as_str()) {
            continue;
        }
        entries.push(row);
    }
    Value::Array(entries)
}
pub(crate) fn save(
    app: &App,
    project: Option<&str>,
    entries: Option<Vec<Setting>>,
    owner: bool,
) -> Result<Value> {
    let current = catalog(app, project, owner, false)?;
    let reset = entries.is_none();
    let entries = match entries {
        Some(rows) => rows,
        None => serde_json::from_value(catalog(app, None, owner, false)?)?,
    };
    let mut valid: HashMap<_, _> = current
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["id"].as_str().unwrap(), p))
        .collect();
    let mut origins = HashSet::new();
    for e in &entries {
        let old = valid
            .remove(e.id.as_str())
            .ok_or_else(|| anyhow::anyhow!("Unknown or duplicate extension"))?;
        ensure!(
            old["locked"] != true || old["enabled"] == e.enabled,
            "Enable extensions on the execution host"
        );
        ensure!(
            e.zone.is_none() || old["input"] != "source",
            "This extension has no independent placement"
        );
        if e.enabled && old["input"] == "source" {
            for origin in old["origins"].as_array().unwrap() {
                ensure!(
                    origins.insert(origin),
                    "Only one source extension per origin"
                );
            }
        }
    }
    ensure!(valid.is_empty(), "Extension catalog changed");
    let conn = app.db.0.lock().unwrap();
    if let (Some(id), true) = (project, reset) {
        conn.execute("DELETE FROM card_extension_settings WHERE project=?", [id])?;
    } else {
        write_settings(&conn, project, &entries)?;
    }
    let overrides = if project.is_none() {
        Some(settings(&conn)?.projects)
    } else {
        None
    };
    let mut state = app.extensions.state.lock().unwrap();
    let enabled: HashSet<_> = entries
        .iter()
        .filter(|e| e.enabled)
        .map(|e| e.id.as_str())
        .collect();
    for ((p, id), runner) in &mut state.runners {
        let affected = match &overrides {
            Some(custom) => !custom.contains_key(p),
            None => Some(p.as_str()) == project,
        };
        if affected
            && (!enabled.contains(id.as_str())
                || (!enabled.contains("sources") && runner.is_source())
                || (id == "sources" && origins.iter().any(|v| v.as_str() == Some(github::ORIGIN))))
        {
            runner.reset()
        }
    }
    Ok(json!({"ok":true}))
}

impl Extensions {
    pub fn details(&self, topic: &str) -> Value {
        let state = self.state.lock().unwrap();
        let rows = state
            .details
            .values()
            .find_map(|project| project.get(topic));
        json!({"items":rows.map(Vec::as_slice).unwrap_or_default()})
    }
    pub fn retry(&self, project: &str, extension: &str) {
        if let Some(r) = self
            .state
            .lock()
            .unwrap()
            .runners
            .get_mut(&(project.to_owned(), extension.to_owned()))
        {
            r.retry()
        }
    }

    pub fn project(&self, app: &Arc<App>, board: &mut Value) -> Result<()> {
        let conn = app.db.0.lock().unwrap();
        let prefs = settings(&conn)?;
        let mut state = self.state.lock().unwrap();
        drop(conn);
        let mut projects = board["projects"].take();
        let mut dynamic = false;
        let mut groups: HashMap<String, Vec<&mut Value>> = HashMap::new();
        // Built-ins only consume source groups. Keep ordinary cards out of
        // the extension queue unless there is an actual topic extension.
        let custom = prefs
            .global
            .iter()
            .chain(prefs.projects.values().flatten())
            .any(|e| e.enabled && !BUILTINS.contains(&e.id.as_str()));
        // Project pickers need the enabled IDs and zones only. An omitted
        // topic list must never clear existing runners or open detail panels.
        let topics = board.get_mut("topics").and_then(Value::as_array_mut);
        let with_topics = topics.is_some();
        for topic in topics.into_iter().flatten() {
            if !custom && topic["source_summary"]["groups"].is_null() {
                continue;
            }
            groups
                .entry(topic["project_id"].as_str().unwrap().to_owned())
                .or_default()
                .push(topic);
        }
        for project in projects.as_array_mut().unwrap() {
            let id = project["id"].as_str().unwrap().to_owned();
            let entries = prefs.projects.get(&id).unwrap_or(&prefs.global);
            let enabled: Vec<_> = entries
                .iter()
                .filter(|e| e.enabled)
                .map(|e| e.id.as_str())
                .collect();
            project["card_extensions"] = json!(enabled);
            let topics = groups.remove(&id).unwrap_or_default();
            let mut jobs = vec![];
            let mut zones = serde_json::Map::new();
            for entry in entries.iter().filter(|e| e.enabled) {
                let key = entry.id.as_str();
                if let Some(zone) = entry.zone {
                    zones.insert(key.to_owned(), json!(zone));
                }
                if BUILTINS.contains(&key) {
                    continue;
                }
                let slot = (id.clone(), key.to_owned());
                let Ok(m) = Manifest::read(&app.data, key) else {
                    if with_topics {
                        if let Some(r) = state.runners.get_mut(&slot) {
                            r.reset()
                        }
                    }
                    continue;
                };
                if let Some(zone) = m
                    .zone
                    .filter(|_| entry.zone.is_none() && m.input == "topic")
                {
                    zones.insert(key.to_owned(), json!(zone));
                }
                jobs.push((slot, m));
            }
            project["card_extension_zones"] = Value::Object(zones);
            if !with_topics {
                continue;
            }
            // Source checks and extension processes can change without a DB write.
            if enabled.iter().any(|id| !BUILTINS.contains(id))
                || (enabled.contains(&"sources")
                    && topics
                        .iter()
                        .any(|t| t["source_summary"]["groups"].is_array()))
            {
                dynamic = true;
            }
            // An explicitly enabled source provider takes over its entire origin.
            let sources = (id.clone(), "sources".to_owned());
            if enabled.contains(&"sources")
                && !jobs.iter().any(|(_, m)| {
                    m.input == "source" && m.origins.iter().any(|v| v == github::ORIGIN)
                })
            {
                jobs.push((sources, Manifest::github()));
            } else if let Some(runner) = state.runners.get_mut(&sources) {
                runner.reset();
            }
            for (slot, m) in &jobs {
                let mut inputs = HashMap::new();
                for t in topics.iter().filter(|t| t["status"] != "archived") {
                    if m.input == "topic" {
                        let (key, input) = m.topic(t);
                        inputs.insert(key, input);
                    } else if enabled.contains(&"sources") {
                        inputs.extend(
                            t["source_summary"]["groups"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(|s| m.source(s))
                                .map(|url| (url.clone(), url)),
                        );
                    }
                }
                if inputs.is_empty() && !state.runners.contains_key(slot) {
                    continue;
                }
                state
                    .runners
                    .entry(slot.clone())
                    .or_default()
                    .schedule(app, &id, m, inputs);
            }
            // Replace the project's details as a unit. Archived cards are
            // absent from an active board, so they cannot evict themselves.
            let mut details = HashMap::new();
            for t in topics {
                let topic = t["id"].as_str().unwrap().to_owned();
                let sources = t["source_summary"]
                    .as_object_mut()
                    .unwrap()
                    .remove("groups");
                if t["status"] == "archived" {
                    continue;
                }
                let mut items = vec![];
                if enabled.contains(&"sources") {
                    for s in sources
                        .as_ref()
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        let mut row = json!({"label":s["label"],"text":""});
                        for (slot, m) in &jobs {
                            if m.input != "source" {
                                continue;
                            }
                            if let Some(input) = m.source(s) {
                                if let Some(value) = state.runners[slot].items(&input, m).pop() {
                                    row = value
                                }
                                break;
                            }
                        }
                        if row["error"].is_string() && row["checked_at"].is_null() {
                            row["label"] = s["label"].clone();
                        }
                        row["provider"] = row["extension"].take();
                        row["extension"] = json!("sources");
                        row["key"] = s["id"].clone();
                        row["url"] = s["open_url"].clone();
                        row["platform"] = s["platform"].clone();
                        items.push(row);
                    }
                }
                for (slot, m) in &jobs {
                    if m.input == "topic" {
                        items.extend(state.runners[slot].items(&m.topic(t).0, m));
                    }
                }
                if items.is_empty() {
                    continue;
                }
                let mut counts: HashMap<String, ItemCounts> = HashMap::new();
                let mut candidates = vec![];
                let mut alerts = 0;
                for item in &mut items {
                    let key = json!([item["extension"], item["key"]]).to_string();
                    item["id"] = json!(key);
                    let count = counts
                        .entry(item["extension"].as_str().unwrap().to_owned())
                        .or_default();
                    count.total += 1;
                    if item["error"].is_null()
                        && matches!(item["tone"].as_str(), Some("danger" | "warning"))
                    {
                        alerts += 1;
                        count.alerts += 1;
                    }
                    if count.total <= 3 {
                        let mut slim = item.clone();
                        slim.as_object_mut().unwrap().remove("detail");
                        slim.as_object_mut().unwrap().remove("provider_name");
                        candidates.push(slim);
                    }
                }
                // Include off-card items in the revision so a change beyond the
                // first page refreshes open panels without polling all details.
                let mut revision = DefaultHasher::new();
                items.hash(&mut revision);
                t["card_extensions"] = json!({"items":candidates,"total":items.len(),
                    "alerts":alerts,"by_extension":counts,"revision":format!("{:x}", revision.finish())});
                details.insert(topic, items);
            }
            if details.is_empty() {
                state.details.remove(&id);
            } else {
                state.details.insert(id, details);
            }
        }
        if dynamic {
            let fields = board.as_object_mut().unwrap();
            fields.remove("revision");
            fields.remove("progress_key");
        }
        board["projects"] = projects;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_progress_setting_leaves_other_project_preferences_intact() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(r#"CREATE TABLE card_extension_defaults(singleton INTEGER PRIMARY KEY, entries TEXT);
            CREATE TABLE card_extension_settings(project TEXT, entries TEXT);
            INSERT INTO card_extension_settings VALUES('a', '[{"id":"device","enabled":false},{"id":"progress","enabled":false},{"id":"git","enabled":true}]');"#).unwrap();
        let rows = settings(&conn).unwrap();
        assert_eq!(
            json!(rows.projects["a"]),
            json!([{"id":"device","enabled":false},{"id":"git","enabled":true},{"id":"finished_at","enabled":true}])
        );
        assert!(defaults().iter().all(|row| row.id != "progress"));
    }

    #[test]
    fn legacy_settings_insert_finished_at_after_timing_without_overriding_explicit_state() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(r#"CREATE TABLE card_extension_defaults(singleton INTEGER PRIMARY KEY, entries TEXT);
            CREATE TABLE card_extension_settings(project TEXT, entries TEXT);
            INSERT INTO card_extension_defaults VALUES(1, '[{"id":"sources","enabled":true},{"id":"git","enabled":true},{"id":"device","enabled":true},{"id":"timing","enabled":true},{"id":"usage","enabled":true},{"id":"agent","enabled":true}]');
            INSERT INTO card_extension_settings VALUES('b', '[{"id":"timing","enabled":true},{"id":"finished_at","enabled":false,"zone":"below_title"}]');"#).unwrap();
        let rows = settings(&conn).unwrap();
        let ids: Vec<_> = rows.global.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "sources",
                "git",
                "device",
                "timing",
                "finished_at",
                "usage",
                "agent"
            ]
        );
        assert!(rows.global[4].enabled);
        assert_eq!(
            json!(rows.projects["b"]),
            json!([{"id":"timing","enabled":true},{"id":"finished_at","enabled":false,"zone":"below_title"}])
        );
    }
}
