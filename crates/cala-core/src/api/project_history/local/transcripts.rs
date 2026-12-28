//! Only conversational text is portable. Skip model thoughts, tool results,
//! system reminders and unselected branches.
use super::*;
use std::io::{BufRead, BufReader, Read};

#[derive(Deserialize)]
struct Body {
    #[serde(default, deserialize_with = "crate::runtime::message_text")]
    content: String,
}
fn text(v: &Value) -> String {
    Body::deserialize(v).map(|b| b.content).unwrap_or_default()
}

fn folder(kind: AgentKind, path: &Dir) -> String {
    let path = path.to_string_lossy();
    match kind {
        AgentKind::Claude => path.replace(|c: char| !c.is_ascii_alphanumeric(), "-"),
        AgentKind::Pi => format!(
            "--{}--",
            path.trim_start_matches(['/', '\\'])
                .replace(['/', '\\', ':'], "-")
        ),
        AgentKind::Dsh => {
            let mut key = String::new();
            let mut sep = false;
            for c in path.encode_utf16() {
                if matches!(c, 47 | 92 | 58) {
                    if !sep && !key.is_empty() {
                        key.push('-')
                    }
                    sep = true;
                    continue;
                }
                sep = false;
                if c < 128 && ((c as u8).is_ascii_alphanumeric() || matches!(c, 45 | 46 | 95)) {
                    key.push(c as u8 as char);
                } else {
                    key.push_str(&format!("~{c:04X}"));
                }
            }
            let key = key.trim_start_matches('-');
            let key = &key[..key.len().min(251)];
            format!("--{}--", if key.is_empty() { "root" } else { key })
        }
        _ => unreachable!(),
    }
}

fn lines(path: &Dir) -> Result<impl Iterator<Item = Value>> {
    let file = fs::File::open(path)?;
    let input: Box<dyn Read> = if path.extension().is_some_and(|e| e == "zstd") {
        Box::new(zstd::Decoder::new(file)?)
    } else {
        Box::new(file)
    };
    Ok(BufReader::new(input)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str(&line).ok()))
}

fn prompt(kind: AgentKind, record: &Value) -> String {
    if kind == AgentKind::Dsh {
        return if record["type"] == "user/message" && record["data"]["source"]["kind"] == "user" {
            text(&record["data"])
        } else {
            String::new()
        };
    }
    if record["isMeta"] == true
        || record["isSidechain"] == true
        || record["isCompactSummary"] == true
        || record["message"]["role"] != "user"
    {
        return String::new();
    }
    let body = text(&record["message"]);
    if body.starts_with("<local-command-")
        || body.starts_with("<command-name>")
        || body.starts_with("<system-reminder>")
    {
        String::new()
    } else {
        body
    }
}

fn entry(kind: AgentKind, store: PathBuf, path: &Dir, wanted: Option<&str>) -> Option<Entry> {
    let mut rows = lines(&store).ok()?;
    let (id, mut title) = if kind == AgentKind::Claude {
        let id = store.file_stem()?.to_str()?.to_owned();
        let first = rows.find(|row| {
            row["sessionId"] == id
                && row["cwd"].as_str().is_some_and(|cwd| Dir::new(cwd) == path)
                && row["isSidechain"] != true
        })?;
        (id, prompt(kind, &first))
    } else {
        let header = rows.next()?;
        if header["type"] != "session"
            || header["cwd"].as_str().map(Dir::new) != Some(path)
            || header["origin"] == "subagent"
            || header["delegationDepth"].as_u64().unwrap_or(0) > 0
        {
            return None;
        }
        (header["id"].as_str()?.to_string(), String::new())
    };
    if wanted.is_some_and(|w| w != id) {
        return None;
    }
    if title.trim().is_empty() {
        title = rows.find_map(|row| {
            let body = prompt(kind, &row);
            (!body.trim().is_empty()).then_some(body)
        })?;
    }
    let at = store
        .metadata()
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_millis() as i64;
    Some(Entry {
        id,
        title,
        at,
        path: path.to_owned(),
        store,
        active: false,
    })
}

pub(super) fn list(
    kind: AgentKind,
    root: &Dir,
    dirs: &[PathBuf],
    wanted: Option<&str>,
) -> Result<Vec<Entry>> {
    let base = root.join(if kind == AgentKind::Claude {
        "projects"
    } else {
        "sessions"
    });
    let mut out = vec![];
    if kind == AgentKind::Dsh {
        let db = base.join(".segments/sessions.sqlite");
        if db.is_file() {
            out.extend(deepseek_index(&db, dirs, wanted)?)
        }
    }
    for path in dirs {
        let dir = base.join(folder(kind, path));
        if !dir.is_dir() {
            continue;
        }
        for item in fs::read_dir(dir)?.flatten() {
            let file = item.path();
            let Some(name) = file.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if wanted.is_some_and(|id| !name.contains(id)) {
                continue;
            }
            let file = if kind == AgentKind::Dsh {
                if !file.is_dir() {
                    continue;
                }
                let Some(log) = fs::read_dir(&file)
                    .ok()
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name().and_then(|v| v.to_str()).is_some_and(|v| {
                            v.starts_with("session.")
                                && (v.ends_with(".jsonl") || v.ends_with(".jsonl.zstd"))
                        })
                    })
                    .max()
                else {
                    continue;
                };
                log
            } else {
                if !name.ends_with(".jsonl") {
                    continue;
                }
                file
            };
            if let Some(e) = entry(kind, file, path, wanted) {
                out.push(e)
            }
        }
    }
    Ok(out)
}

pub(super) fn messages(kind: AgentKind, row: &Entry, chat: &mut Chat) -> Result<()> {
    if kind == AgentKind::Dsh {
        let mut state = DeepSeek::default();
        if row.store.extension().is_some_and(|s| s == "sqlite") {
            let c = database(&row.store)?;
            let mut q = c.prepare(
                "SELECT type,codec,data FROM session_events WHERE session_id=? AND type IN
                ('turn/start','user/message','assistant/message','turn/end') ORDER BY seq",
            )?;
            let mut rows = q.query([&row.id])?;
            while let Some(r) = rows.next()? {
                let bytes = r.get_ref(2)?.as_bytes()?;
                let v = match r.get::<_, u8>(1)? {
                    0 => serde_json::from_slice(bytes)?,
                    1 => serde_json::from_slice(&zstd::decode_all(bytes)?)?,
                    _ => anyhow::bail!("Archived history unavailable"),
                };
                state.step(r.get_ref(0)?.as_str()?, &v, chat);
            }
        } else {
            for record in lines(&row.store)? {
                if let Some(ty) = record["type"].as_str() {
                    state.step(ty, &record["data"], chat)
                }
            }
        }
        return Ok(());
    }
    // Both Pi and Claude append branches to the same log. Follow parent links
    // from the current leaf, including intermediary non-message records.
    let (id, parent) = if kind == AgentKind::Claude {
        ("uuid", "parentUuid")
    } else {
        ("id", "parentId")
    };
    let mut chain = Vec::new();
    for r in lines(&row.store)? {
        if r["isSidechain"] == true || r["type"] == "session" || !r[id].is_string() {
            continue;
        }
        let m = &r["message"];
        let (role, body, done) =
            if m["role"] == "assistant" && r["isMeta"] != true && r["isApiErrorMessage"] != true {
                (
                    "assistant",
                    text(m),
                    matches!(
                        m["stop_reason"].as_str(),
                        Some("end_turn" | "stop_sequence")
                    ) || m["stopReason"] == "stop",
                )
            } else {
                ("user", prompt(kind, &r), false)
            };
        chain.push((r[id].clone(), r[parent].clone(), role, body, done))
    }
    let mut leaf = chain.last().map(|r| &r.0);
    let mut chosen = vec![];
    for (id, parent, role, body, done) in chain.iter().rev() {
        if leaf != Some(id) {
            continue;
        }
        if !body.is_empty() {
            chosen.push((*role, body, *done))
        }
        leaf = Some(parent);
    }
    for (role, body, done) in chosen.into_iter().rev() {
        chat.push(role, body, done)
    }
    Ok(())
}

#[derive(Default)]
struct DeepSeek {
    answer: Option<String>,
}
impl DeepSeek {
    fn step(&mut self, kind: &str, data: &Value, chat: &mut Chat) {
        match kind {
            "turn/start" => self.answer = None,
            "user/message" if data["source"]["kind"] == "user" => {
                chat.push("user", &text(data), false)
            }
            "assistant/message" => self.answer = Some(text(&data["message"])),
            "turn/end" if data["reason"]["kind"] == "completed" => {
                if let Some(body) = self.answer.take() {
                    chat.push("assistant", &body, true)
                }
            }
            _ => (),
        }
    }
}
fn deepseek_index(db: &Dir, dirs: &[PathBuf], wanted: Option<&str>) -> Result<Vec<Entry>> {
    let c = database(db)?;
    let mut q = c.prepare("SELECT s.session_id,s.cwd,e.codec,e.data,
        coalesce(s.last_event_time,s.created_at) FROM session_summary s JOIN session_events e ON e.session_id=s.session_id
        WHERE s.cwd IN (SELECT value FROM json_each(?1)) AND (?2 IS NULL OR s.session_id=?2)
        AND coalesce(s.origin,'')<>'subagent' AND e.type='user/message' ORDER BY e.seq")?;
    let mut rows = q.query(params![json!(dirs).to_string(), wanted])?;
    let mut seen = HashSet::new();
    let mut out = vec![];
    while let Some(r) = rows.next()? {
        let id: String = r.get(0)?;
        if seen.contains(&id) {
            continue;
        }
        let raw = r.get_ref(3)?.as_bytes()?;
        let v: Value = match r.get::<_, u8>(2)? {
            0 => serde_json::from_slice(raw)?,
            1 => serde_json::from_slice(&zstd::decode_all(raw)?)?,
            _ => continue,
        };
        if v["source"]["kind"] != "user" {
            continue;
        }
        seen.insert(id.clone());
        out.push(Entry {
            id,
            title: text(&v),
            at: r.get(4)?,
            path: r.get::<_, String>(1)?.into(),
            store: db.to_owned(),
            active: false,
        })
    }
    Ok(out)
}
