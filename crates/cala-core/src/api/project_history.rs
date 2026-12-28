//! Browsing never resumes the original session. Only a confirmed, completed turn may seed a new checkout.
mod local;
use super::races::git::git;
use super::*;
use crate::{
    agents::{Agent, AgentKind, SessionOptions},
    topic::ExternalFork,
};
use anyhow::{ensure, Context};
use rusqlite::params;
use std::path::Path as Dir;

#[derive(Deserialize, Default)]
pub(super) struct Page {
    pub history: Option<String>,
    search: Option<String>,
    cursor: Option<String>,
    ready: Option<String>,
    thread: Option<String>,
    account: Option<String>,
}
#[derive(Deserialize)]
pub(super) struct Selection {
    agent: Option<String>,
    thread: String,
    account: String,
    cursor: Option<String>,
    turn: String,
    commit: String,
}

pub(super) async fn page(app: &Arc<App>, project: String, page: Page) -> Result<Value> {
    match page.history.as_deref() {
        Some("linked") => {
            report(app.clone(), move |db| {
                if let Some(ready) = page.ready {
                    let cursor = page.cursor.as_deref().map(str::parse).transpose()?;
                    return db.tasks().history_preview(&project, ready.parse()?, cursor);
                }
                db.read_report(|conn| linked(conn, &project, page))
            })
            .await
        }
        Some("local") => local::list(app, &project, page).await,
        Some("codex") => {
            tokio::time::timeout(
                std::time::Duration::from_secs(15),
                external(app, &project, page),
            )
            .await?
        }
        Some(name) if page.thread.is_some() => {
            let kind = AgentKind::parse(name)?;
            let chat = local::read(app, &project, kind, &page).await?;
            chat.preview(page.cursor.as_deref()).await
        }
        _ => anyhow::bail!("Unknown history source"),
    }
}

fn linked(db: &rusqlite::Connection, project: &str, page: Page) -> Result<Value> {
    let mut q=db.prepare_cached("WITH recent AS (
                    SELECT e.task_id,e.payload->>'$.agent' agent,e.payload->>'$.thread_id' thread,
                           coalesce(e.payload->>'$.account',a.account) account,max(e.id) ready,
                           o.id topic_id,o.title topic,t.title title,e.created_at at,
                           (o.archived_at IS NULL AND s.provider_id=e.payload->>'$.thread_id' AND s.provider_name=e.payload->>'$.agent'
                             AND s.task_id NOT IN (SELECT id FROM inactive_racers)) active
                    FROM topics o JOIN visible_tasks t ON t.topic_id=o.id JOIN sessions s ON s.task_id=t.id JOIN task_accounts a ON a.task_id=t.id
                    JOIN events e ON e.task_id=t.id AND e.kind='session.ready'
                    WHERE o.project_id=?1 AND thread IS NOT NULL
                    GROUP BY agent,thread,coalesce(e.payload->>'$.account',a.account)
                  ) SELECT ready,task_id,agent,topic_id,topic,title,coalesce(active,0),at,thread FROM recent
                    WHERE ready<?2 AND instr(lower(topic||' '||title||' '||agent),lower(?3))>0
                    ORDER BY ready DESC LIMIT 21")?;
    let before = page
        .cursor
        .as_deref()
        .map(str::parse)
        .transpose()?
        .unwrap_or(i64::MAX);
    let args = params![project, before, page.search.unwrap_or_default()];
    let mut items = q
        .query_map(args, |r| {
            let title =
                crate::task::session_title(&r.get::<_, String>(4)?, &r.get::<_, String>(5)?);
            Ok(json!({
                "ready":r.get::<_,i64>(0)?.to_string(), "task":r.get::<_,String>(1)?,
                "agent":r.get::<_,String>(2)?, "topic":r.get::<_,String>(3)?,
                "title":title, "open":r.get::<_,bool>(6)?, "at":r.get::<_,String>(7)?,
                "native":r.get::<_,String>(8)?
            }))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let next = (items.len() > 20).then(|| items[19]["ready"].clone());
    items.truncate(20);
    Ok(json!({"items":items,"next":next}))
}

// A linked Git worktree belongs to this repository, even outside the project folder.
// An unrelated directory with the same basename never matches.
fn directories(project: &Dir) -> Vec<PathBuf> {
    let mut paths = vec![project.to_owned()];
    if let Ok(list) = git(project, &["worktree", "list", "--porcelain", "-z"]) {
        for row in list.split('\0') {
            if let Some(path) = row
                .strip_prefix("worktree ")
                .and_then(|p| Dir::new(p).canonicalize().ok())
            {
                if !paths.contains(&path) {
                    paths.push(path)
                }
            }
        }
    }
    paths
}
fn source(kind: AgentKind) -> &'static crate::subscriptions::Source {
    crate::subscriptions::SOURCES
        .iter()
        .find(|s| s.native == kind)
        .unwrap()
}

fn account(app: &App, project: &str, kind: AgentKind) -> Result<String> {
    let db = app.db.0.lock().unwrap();
    let provider: String = db.query_row(
        "SELECT provider_id FROM project_provider WHERE id=?",
        [project],
        |r| r.get(0),
    )?;
    if let Some((source, id)) = crate::subscriptions::pinned(&provider) {
        if source.native == kind {
            return Ok(id.to_owned());
        }
    }
    Ok(db.query_row(
        "SELECT id FROM subscription_accounts WHERE source=? ORDER BY priority,id LIMIT 1",
        [source(kind).id],
        |r| r.get(0),
    )?)
}
async fn external(app: &Arc<App>, project: &str, page: Page) -> Result<Value> {
    let kind = AgentKind::Codex;
    let installed = super::agent_install::installation(app, kind, true).await?;
    // Older servers silently ignored account and cwd filters.
    let version = installed["version"]
        .as_str()
        .and_then(|v| crate::agents::versions::version(v).ok());
    if version.is_none_or(|v| v < semver::Version::new(0, 177, 4)) {
        ensure!(page.thread.is_none(), "Session unavailable");
        return Ok(json!({"items":[]}));
    }
    let owner = account(app, project, kind)?;
    if page.thread.is_some() {
        ensure!(page.account.as_ref() == Some(&owner), "Account changed")
    }
    let root = app.project_directory(project).await?;
    let dirs = tokio::task::spawn_blocking(move || directories(&root)).await?;
    let env = crate::subscriptions::session_env(
        app,
        kind,
        Some(&source(kind).account_connection(&owner)),
        &owner,
    );
    let temp = tempfile::tempdir()?;
    let mut rpc = Agent::spawn(
        kind,
        kind.default_mode(),
        temp.path().to_str().context("Invalid directory")?,
        SessionOptions {
            env,
            ..Default::default()
        },
    )
    .await?;
    rpc.request("initialize",json!({"clientInfo":{"name":"cala","version":env!("CARGO_PKG_VERSION")},"capabilities":{"experimentalApi":true}})).await?;
    rpc.send(json!({"method":"initialized"})).await?;
    let user = rpc
        .request("account/read", json!({"refreshToken":false}))
        .await?;
    if user["account"]["type"] != "chatgpt" {
        ensure!(page.thread.is_none(), "Account changed");
        return Ok(json!({"items":[]}));
    }
    let mut args = json!({"currentAccountOnly":true,"cwd":dirs,"sortKey":"updated_at","sortDirection":"desc","limit":20});
    if let Some(thread) = &page.thread {
        args["includedThreadIds"] = json!([thread]);
    } else {
        args["cursor"] = json!(page.cursor);
        args["searchTerm"] = json!(page.search);
    }
    let result = rpc.request("thread/list", args).await?;
    let threads = result["data"].as_array().context("Missing thread list")?;
    let mut items = vec![];
    for thread in threads {
        let id = thread["id"].as_str().context("Missing thread")?;
        let Some(path) = thread["cwd"]
            .as_str()
            .and_then(|p| Dir::new(p).canonicalize().ok())
        else {
            continue;
        };
        if !dirs.contains(&path)
            || thread["ephemeral"] == true
            || thread["parentThreadId"].is_string()
        {
            continue;
        }
        if let Some(wanted) = &page.thread {
            if id == wanted {
                return preview(&mut rpc, id, &path, page.cursor.as_deref()).await;
            }
            continue;
        }
        let title = thread["name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| thread["preview"].as_str())
            .unwrap_or_default()
            .trim();
        if title.is_empty() {
            continue;
        }
        items.push(json!({"thread":id,"agent":"codex","account":owner,"title":title.chars().take(160).collect::<String>(),
            "at":thread["updatedAt"].as_i64().unwrap_or(0)*1000,"active":thread["status"]["type"]=="active"}));
    }
    ensure!(page.thread.is_none(), "Session unavailable");
    // Do not duplicate a native thread already bound to a Cala session.
    let ids = json!(items.iter().map(|v| &v["thread"]).collect::<Vec<_>>()).to_string();
    let account = owner.clone();
    let known=report(app.clone(),move|db|db.read_report(|c|{
        let mut q=c.prepare_cached("SELECT DISTINCT payload->>'$.thread_id' FROM events e JOIN task_accounts a ON a.task_id=e.task_id WHERE kind='session.ready' AND payload->>'$.agent'='codex'
                 AND coalesce(e.payload->>'$.account',a.account)=?
                 AND payload->>'$.thread_id' IN (SELECT value FROM json_each(?))")?;
        let rows=q.query_map([account,ids],|r|r.get::<_,String>(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    })).await?;
    items.retain(|row| !known.iter().any(|id| row["thread"] == *id));
    Ok(json!({"items":items,"next":result["nextCursor"]}))
}

async fn preview(rpc: &mut Agent, id: &str, path: &Dir, cursor: Option<&str>) -> Result<Value> {
    let page=rpc.request("thread/turns/list",json!({"threadId":id,"limit":20,"sortDirection":"desc","itemsView":"summary","cursor":cursor})).await?;
    let mut messages = Vec::new();
    for turn in page["data"]
        .as_array()
        .context("Missing history")?
        .iter()
        .rev()
    {
        let mut answer = None;
        for item in turn["items"].as_array().into_iter().flatten() {
            let (role, text) = match item["type"].as_str() {
                Some("userMessage") => (
                    "user",
                    item["content"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|v| v["text"].as_str())
                        .collect::<Vec<_>>()
                        .join("\n"),
                ),
                Some("agentMessage") => (
                    "assistant",
                    item["text"].as_str().unwrap_or_default().to_string(),
                ),
                _ => continue,
            };
            if text.trim().is_empty() {
                continue;
            }
            if role == "assistant" {
                answer = Some(messages.len())
            }
            messages.push(json!({"role":role,"text":text}));
        }
        if let Some(i) = answer.filter(|_| turn["status"] == "completed") {
            messages[i]["turn"] = turn["id"].clone();
            messages[i]["cursor"] = json!(cursor);
        }
    }
    let files = files(path.to_owned()).await?;
    Ok(json!({"messages":messages,"next":page["nextCursor"],"files":files}))
}

async fn files(path: PathBuf) -> Result<Option<Value>> {
    Ok(tokio::task::spawn_blocking(move || -> Result<Value> {
        let commit = git(&path, &["rev-parse", "--verify", "HEAD"])?;
        let changes = git(
            &path,
            &[
                "-c",
                "core.quotePath=false",
                "status",
                "--short",
                "--untracked-files=normal",
            ],
        )?;
        Ok(json!({"commit":commit,"changes":changes}))
    })
    .await?
    .ok())
}

pub(super) async fn verify(
    app: &Arc<App>,
    project: &str,
    input: Selection,
) -> Result<ExternalFork> {
    let kind = AgentKind::parse(input.agent.as_deref().unwrap_or("codex"))?;
    let request = Page {
        history: Some(kind.name().into()),
        thread: Some(input.thread.clone()),
        account: Some(input.account.clone()),
        cursor: input.cursor,
        ..Default::default()
    };
    let history = if kind == AgentKind::Codex {
        let page = page(app, project.to_owned(), request).await?;
        ensure!(
            page["files"]["commit"] == input.commit
                && page["messages"]
                    .as_array()
                    .is_some_and(|rows| rows.iter().any(|m| m["turn"] == input.turn)),
            "The source changed. Review the session again."
        );
        None
    } else {
        let chat = local::read(app, project, kind, &request).await?;
        ensure!(
            files(chat.path.clone())
                .await?
                .is_some_and(|files| files["commit"] == input.commit),
            "The source changed. Review the session again."
        );
        Some(chat.through(&input.turn)?)
    };
    Ok(ExternalFork {
        agent: kind.name(),
        history,
        thread: input.thread,
        turn: input.turn,
        connection: source(kind).account_connection(&input.account),
        account: input.account,
        commit: input.commit,
    })
}
