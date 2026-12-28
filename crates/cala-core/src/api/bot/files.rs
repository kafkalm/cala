//! A delivery is an immutable snapshot. Its bytes, version and chat item are
//! committed together, even for a Task whose worktree is about to disappear.
use super::*;
use axum::extract::{Extension, Path};
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct Delivery {
    name: String,
    text: Option<String>,
    task: Option<String>,
    path: Option<String>,
    previous: Option<String>,
}

async fn store(app: &App, flow: &str, d: Delivery) -> Result<Value> {
    let name = d.name.trim();
    ensure!(
        !name.is_empty()
            && name.chars().count() <= 255
            && !name.contains(['/', '\\'])
            && !name.contains(char::is_control)
            && !matches!(name, "." | ".."),
        "Expected a file name"
    );
    let (bytes, mime) = match (d.text, d.task.as_deref(), d.path.as_deref()) {
        (Some(t), None, None) => {
            let mime = match name
                .rsplit('.')
                .next()
                .unwrap()
                .to_ascii_lowercase()
                .as_str()
            {
                "md" | "markdown" => "text/markdown; charset=utf-8",
                "csv" => "text/csv; charset=utf-8",
                _ => "text/plain; charset=utf-8",
            };
            (t.into_bytes(), mime)
        }
        (None, Some(task), Some(path)) => app.preview_file(task, path).await?,
        _ => bail!("Provide either text or a Task ID and path"),
    };
    ensure!(!bytes.is_empty(), "Empty delivery");
    let mut db = app.db.0.lock().unwrap();
    let tx = db.transaction()?;
    let (mut project,schedule):(Option<String>,Option<String>)=tx.query_row(
        "SELECT CASE WHEN coalesce(json_extract(settings,'$.host'),'')='' THEN json_extract(settings,'$.project') END,schedule
         FROM bot_flows WHERE id=? AND state='running' AND token IS NOT NULL",[flow],|r|Ok((r.get(0)?,r.get(1)?)))?;
    if let Some(task) = &d.task {
        project = Some(tx.query_row(
            "SELECT t.project_id FROM visible_tasks w JOIN topics t ON t.id=w.topic_id WHERE w.id=?",
            [task],
            |r| r.get(0),
        )?);
    }
    let id = uuid();
    let (series, version): (String, i64) = if let Some(prev) = d.previous {
        tx.query_row("SELECT f.series,f.version+1 FROM bot_files f JOIN bot_items i ON i.id=f.id
            WHERE f.id=? AND i.project IS ? AND NOT EXISTS(SELECT 1 FROM bot_files n WHERE n.series=f.series AND n.version>f.version)",
            params![prev,project],|r|Ok((r.get(0)?,r.get(1)?))).optional()?.context("Use the latest version from this project")?
    } else {
        (id.clone(), 1)
    };
    let mut meta = json!({"id":id,"name":name,"mime":mime,"bytes":bytes.len(),"project":project,"task":d.task,"schedule":schedule,"version":version,"series":series,"flow":flow});
    if mime.starts_with("text/") {
        let preview = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]);
        meta["preview"] = preview.chars().take(260).collect::<String>().into();
    }
    tx.execute(
        "INSERT INTO bot_items(id,flow,kind,text,data,project,task) VALUES(?,?,'file',?,?,?,?)",
        params![id, flow, name, meta.to_string(), project, d.task],
    )?;
    tx.execute(
        "INSERT INTO bot_files(id,name,mime,bytes,series,version,content) VALUES(?,?,?,?,?,?,?)",
        params![id, name, mime, bytes.len(), series, version, bytes],
    )?;
    tx.commit()?;
    jobs::changed(app);
    Ok(meta)
}

pub(super) async fn deliver(
    State(app): State<Arc<App>>,
    Extension(bot): Extension<BotTurn>,
    Json(input): Json<Delivery>,
) -> ApiResult {
    Ok(Json(store(&app, &bot.flow, input).await?))
}

#[derive(Deserialize, Default)]
pub(super) struct Filter {
    q: Option<String>,
    project: Option<String>,
    r#type: Option<String>,
    series: Option<String>,
    before: Option<i64>,
    limit: Option<usize>,
}

fn file(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    let mut meta: Value = serde_json::from_str(&r.get::<_, String>(0)?).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
    })?;
    meta["seq"] = r.get::<_, i64>(1)?.into();
    meta["at"] = r.get::<_, i64>(2)?.into();
    meta["projectName"] = r.get::<_, Option<String>>(3)?.into();
    Ok(meta)
}

const COLUMNS:&str="SELECT i.data,f.seq,i.at,p.name FROM bot_files f JOIN bot_items i ON i.id=f.id LEFT JOIN projects p ON p.id=i.project";

fn page(db: &Connection, f: Filter) -> Result<Value> {
    let limit = f.limit.unwrap_or(32).clamp(1, 100);
    let mut stmt=db.prepare(&format!("{COLUMNS} WHERE f.seq<?1
        AND (?2 IS NULL OR i.project=?2)
        AND (?3 IS NULL OR instr(lower(f.name || ' ' || coalesce(p.name,'')),lower(?3))>0)
        AND (?4 IS NULL OR instr(f.mime,?4)=1)
        AND (f.series=?5 OR (?5 IS NULL AND NOT EXISTS(SELECT 1 FROM bot_files n WHERE n.series=f.series AND n.version>f.version)))
        ORDER BY f.seq DESC LIMIT ?6"))?;
    let mut items = stmt
        .query_map(
            params![
                f.before.unwrap_or(i64::MAX),
                f.project,
                f.q,
                f.r#type,
                f.series,
                limit + 1
            ],
            file,
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let next = (items.len() > limit).then(|| items[limit - 1]["seq"].clone());
    items.truncate(limit);
    Ok(json!({"items":items,"next":next}))
}

pub(super) async fn list(State(app): State<Arc<App>>, Query(f): Query<Filter>) -> ApiResult {
    Ok(Json(page(&app.db.0.lock().unwrap(), f)?))
}

#[derive(Deserialize)]
pub(super) struct Format {
    #[serde(default)]
    text: bool,
}

fn read(db: &Connection, id: &str) -> Result<(Value, Vec<u8>)> {
    let item = db.query_row(&format!("{COLUMNS} WHERE f.id=?"), [id], file)?;
    let data = db.query_row("SELECT content FROM bot_files WHERE id=?", [id], |r| {
        r.get(0)
    })?;
    Ok((item, data))
}
pub(super) async fn open(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Query(fmt): Query<Format>,
) -> ApiResult {
    let (mut item, bytes) = read(&app.db.0.lock().unwrap(), &id)?;
    if fmt.text {
        item["text"] = String::from_utf8(bytes).context("Not a text file")?.into();
    } else {
        item["data"] = base64::encode(bytes).into();
    }
    Ok(Json(item))
}
