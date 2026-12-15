//! One short-lived process per batch. No subprocess or network waits on board reads.
use super::*;
use anyhow::{ensure, Context};
use serde::Deserialize;
use std::{
    process::Stdio,
    time::{Duration, Instant},
};
use tokio::{io::AsyncWriteExt, process::Command};

#[derive(Clone, Default, Deserialize, PartialEq)]
pub(super) struct Manifest {
    api_version: u32,
    pub id: String,
    pub name: String,
    command: Vec<String>,
    pub input: String,
    #[serde(default)]
    pub fields: Vec<String>,
    #[serde(default)]
    pub origins: Vec<String>,
    refresh_seconds: Option<u64>,
    version: Option<String>,
    author: Option<String>,
    #[serde(default)]
    preview: Vec<Example>,
}

#[derive(Clone, Deserialize, Serialize, PartialEq)]
struct Example {
    label: String,
    text: String,
    compact: Option<String>,
    tone: Option<String>,
    #[serde(default)]
    link: bool,
}

impl Manifest {
    pub fn github() -> Self {
        Self {
            api_version: 1,
            id: "sources".into(),
            name: "GitHub".into(),
            input: "source".into(),
            origins: vec![github::ORIGIN.into()],
            refresh_seconds: Some(300),
            ..Self::default()
        }
    }
    pub fn read(data: &std::path::Path, id: &str) -> Result<Self> {
        let m = Self::from_dir(&data.join("card-extensions").join(id))?;
        ensure!(m.id == id, "Extension directory must match its ID");
        Ok(m)
    }
    pub fn describe(&self) -> Value {
        json!({"id":self.id,"name":self.name,"input":self.input,"fields":self.fields,"origins":self.origins,
               "preview":self.preview,"version":self.version,"author":self.author,"enabled":false})
    }
    pub fn from_dir(dir: &std::path::Path) -> Result<Self> {
        let m: Self = serde_json::from_slice(
            &std::fs::read(dir.join("extension.json")).context("Missing extension.json")?,
        )
        .context("Invalid extension.json")?;
        let id = m.id.as_str();
        ensure!(
            !id.is_empty()
                && id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
                && !matches!(id, "." | "..")
                && !BUILTINS.contains(&id),
            "Invalid extension ID"
        );
        ensure!(
            m.api_version == 1
                && !m.name.trim().is_empty()
                && m.command.first().is_some_and(|arg| !arg.trim().is_empty()),
            "Invalid card extension"
        );
        match m.input.as_str() {
            "topic" => ensure!(
                m.fields.iter().all(|f| matches!(
                    f.as_str(),
                    "topic_id" | "git" | "status" | "usage" | "timing"
                )),
                "Unsupported topic field"
            ),
            "source" => ensure!(!m.origins.is_empty(), "Missing origins"),
            _ => anyhow::bail!("Unsupported input"),
        }
        Ok(m)
    }
    pub fn topic(&self, t: &Value) -> (Value, Value) {
        let input = Value::Object(
            self.fields
                .iter()
                .map(|f| (f.clone(), t[if f == "topic_id" { "id" } else { f }].clone()))
                .collect(),
        );
        // A running clock changes every snapshot. Sample live metrics without
        // evicting the displayed result, but never reuse it across revisions.
        let key = if input.get("timing").is_some() || input.get("usage").is_some() {
            json!([
                t["id"],
                input["git"],
                input["status"],
                input["timing"]["started_at"],
                input["timing"]["finished_at"]
            ])
        } else {
            input.clone()
        };
        (key, input)
    }
    pub fn source(&self, source: &Value) -> Option<Value> {
        let mut u = url::Url::parse(source["open_url"].as_str()?).ok()?;
        if !self.origins.contains(&u.origin().ascii_serialization()) {
            return None;
        }
        if self.id == "sources" {
            return github::target(&u);
        }
        u.set_fragment(None);
        u.set_query(None);
        Some(json!({"url":u.as_str()}))
    }
    async fn run(
        &self,
        dir: &std::path::Path,
        project: &str,
        inputs: &[Value],
    ) -> Result<Vec<Value>> {
        if self.id == "sources" {
            return github::resolve(inputs).await;
        }
        let mut targets = inputs.to_vec();
        for (i, t) in targets.iter_mut().enumerate() {
            t["id"] = json!(i.to_string())
        }
        let input =
            serde_json::to_vec(&json!({"api_version":1,"project_id":project,"targets":targets}))?;
        let mut command = Command::new(&self.command[0]);
        command
            .args(&self.command[1..])
            .current_dir(dir)
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        for key in [
            "HOME",
            "USERPROFILE",
            "PATH",
            "SystemRoot",
            "TMPDIR",
            "LANG",
            "XDG_CONFIG_HOME",
        ] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        let mut child = command.spawn()?;
        child.stdin.take().unwrap().write_all(&input).await?;
        let output = child.wait_with_output().await?;
        ensure!(output.status.success(), "Extension exited unsuccessfully");
        let response: Value = serde_json::from_slice(&output.stdout)?;
        let rows = response["results"].as_array().context("Missing results")?;
        Ok((0..inputs.len())
            .map(|i| {
                let id = i.to_string();
                let mut matches = rows.iter().filter(|r| r["id"] == id);
                let row = matches.next();
                match row {
                    Some(r) if matches.next().is_none() && valid(r, self.input == "source") => {
                        r.clone()
                    }
                    _ => json!({"error":"temporary"}),
                }
            })
            .collect())
    }
}

fn valid(row: &Value, source: bool) -> bool {
    if ["error", "skip", "items"]
        .iter()
        .filter(|k| row.get(**k).is_some())
        .count()
        != 1
    {
        return false;
    }
    if row["error"].is_string() || row["skip"] == true {
        return true;
    }
    let Some(items) = row["items"].as_array() else {
        return false;
    };
    let mut keys = HashSet::new();
    (!source || items.len() <= 1)
        && items.iter().all(|i| {
            i["key"]
                .as_str()
                .is_some_and(|k| !k.is_empty() && keys.insert(k))
                && i["label"].is_string()
                && i["text"].is_string()
                && ["compact", "detail", "tone", "url"]
                    .iter()
                    .all(|k| i[*k].is_null() || i[*k].is_string())
        })
}

struct Cached {
    sampled: Instant,
    input: Value,
    items: Vec<Value>,
    error: Option<String>,
    due: Option<Instant>,
    checked: Option<u64>,
}
pub(super) type Slot = (String, String);
#[derive(Default)]
pub(super) struct Runner {
    manifest: Option<Manifest>,
    cache: HashMap<Value, Cached>,
    running: bool,
    generation: u64,
    blocked: Option<Instant>,
}
impl Runner {
    pub fn reset(&mut self) {
        *self = Self {
            generation: self.generation + 1,
            ..Default::default()
        };
    }
    pub fn retry(&mut self) {
        for entry in self.cache.values_mut() {
            entry.due = Some(Instant::now());
        }
    }
    pub fn schedule(
        &mut self,
        app: &Arc<App>,
        project: &str,
        m: &Manifest,
        targets: HashMap<Value, Value>,
    ) {
        if self.manifest.as_ref() != Some(m) {
            self.reset();
            self.manifest = Some(m.clone())
        }
        self.cache.retain(|k, _| targets.contains_key(k));
        if self.running || self.blocked.is_some_and(|d| d > Instant::now()) {
            return;
        }
        let due: Vec<_> = targets
            .into_iter()
            .filter(|(key, input)| {
                self.cache.get(key).is_none_or(|c| {
                    c.due.is_some_and(|d| d <= Instant::now())
                        || (c.error.is_none()
                            && c.input != *input
                            && c.sampled.elapsed() >= Duration::from_secs(10))
                })
            })
            .collect();
        if due.is_empty() {
            return;
        }
        self.running = true;
        let generation = self.generation;
        let app = app.clone();
        let slot = (project.to_owned(), m.id.clone());
        let m = m.clone();
        tokio::spawn(async move {
            let dir = app.data.join("card-extensions").join(&m.id);
            for batch in due.chunks(20) {
                let inputs: Vec<_> = batch.iter().map(|(_, input)| input.clone()).collect();
                let result =
                    tokio::time::timeout(Duration::from_secs(30), m.run(&dir, &slot.0, &inputs))
                        .await
                        .ok()
                        .and_then(Result::ok);
                let mut state = app.extensions.state.lock().unwrap();
                let Some(runner) = state
                    .runners
                    .get_mut(&slot)
                    .filter(|r| r.generation == generation)
                else {
                    return;
                };
                let mut rows =
                    result.unwrap_or_else(|| vec![json!({"error":"temporary"}); batch.len()]);
                for ((key, input), row) in batch.iter().zip(&mut rows) {
                    let entry = runner.cache.entry(key.clone()).or_insert_with(|| Cached {
                        sampled: Instant::now(),
                        input: Value::Null,
                        items: vec![],
                        error: None,
                        due: None,
                        checked: None,
                    });
                    entry.sampled = Instant::now();
                    entry.input = input.clone();
                    let after = |s: u64| Instant::now().checked_add(Duration::from_secs(s.max(1)));
                    entry.error = row["error"].as_str().map(str::to_string);
                    if let Some(error) = entry.error.as_deref() {
                        entry.due = if error == "auth" {
                            None
                        } else {
                            after(row["retry_after_s"].as_u64().unwrap_or(60))
                        };
                        if error == "rate_limited" {
                            runner.blocked = entry.due
                        }
                    } else {
                        entry.checked = Some(chrono::Utc::now().timestamp_millis() as u64);
                        entry.items = row["items"]
                            .as_array_mut()
                            .map(std::mem::take)
                            .unwrap_or_default();
                        for item in &mut entry.items {
                            item.as_object_mut().unwrap().retain(|key, _| {
                                matches!(
                                    key.as_str(),
                                    "key"
                                        | "label"
                                        | "text"
                                        | "compact"
                                        | "detail"
                                        | "tone"
                                        | "url"
                                )
                            });
                        }
                        entry.due = if row["skip"] == true {
                            None
                        } else {
                            m.refresh_seconds.and_then(after)
                        };
                    }
                }
                if runner.blocked.is_some_and(|d| d > Instant::now()) {
                    break;
                }
            }
            let mut state = app.extensions.state.lock().unwrap();
            if let Some(r) = state
                .runners
                .get_mut(&slot)
                .filter(|r| r.generation == generation)
            {
                r.running = false
            }
        });
    }

    pub fn items(&self, input: &Value, manifest: &Manifest) -> Vec<Value> {
        let Some(entry) = self.cache.get(input) else {
            return vec![];
        };
        let mut items = entry.items.clone();
        if items.is_empty() && entry.error.is_some() {
            items.push(json!({"key":"","label":manifest.name,"text":""}));
        }
        for item in &mut items {
            item["extension"] = json!(manifest.id);
            item["error"] = json!(entry.error);
            item["checked_at"] = json!(entry.checked);
            if !item["url"]
                .as_str()
                .is_some_and(|s| s.starts_with("https://") || s.starts_with("http://"))
            {
                item["url"] = Value::Null;
            }
        }
        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn manifest() -> Manifest {
        serde_json::from_value(json!({
            "api_version":1,"id":"test","name":"Test","command":["test"],
            "input":"topic","fields":["git","timing"],"origins":["https://example.org"]
        }))
        .unwrap()
    }

    #[test]
    fn sample_clock_without_exposing_private_keys_or_mixing_revisions() {
        let m = manifest();
        let mut t =
            json!({"id":"abc","title":"private","timing":{"elapsed_ms":10},"git":{"oid":"a"}});
        let (key, input) = m.topic(&t);
        assert_eq!(input, json!({"timing":{"elapsed_ms":10},"git":{"oid":"a"}}));
        t["timing"]["elapsed_ms"] = json!(50);
        assert_eq!(key, m.topic(&t).0);
        t["git"]["oid"] = json!("b");
        assert_ne!(key, m.topic(&t).0);
    }

    #[test]
    fn match_exact_origin_and_strip_query_and_fragment() {
        let m = manifest();
        assert_eq!(
            m.source(&json!({"open_url":"https://example.org/a?q=1#b"})),
            Some(json!({"url":"https://example.org/a"}))
        );
        assert_eq!(
            m.source(&json!({"open_url":"https://other.example.org/a"})),
            None
        );
    }

    #[test]
    fn results_are_exclusive_and_keys_are_unique() {
        let item = json!({"key":"test","label":"Test","text":"OK"});
        assert!(valid(&json!({"items":[item]}), true));
        assert!(!valid(&json!({"items":[item,item]}), false));
        assert!(!valid(&json!({"skip":true,"items":[0]}), false));
        assert!(!valid(&json!({"items":[],"error":"auth"}), false));
        assert!(valid(&json!({"skip":true}), true));
    }
}
