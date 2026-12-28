use super::collaboration::TaskPath;
use super::*;
use anyhow::{ensure, Context};
use grep_matcher::Matcher;
use grep_regex::{RegexMatcher, RegexMatcherBuilder};
use grep_searcher::{sinks::UTF8, BinaryDetection, SearcherBuilder};
use ignore::{WalkBuilder, WalkState};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    ffi::OsString,
    path::{Component, Path as FsPath, PathBuf},
    sync::{LazyLock, Mutex},
    time::Duration,
};
use tokio::sync::mpsc;

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Mode {
    Name,
    Content,
}

#[derive(Deserialize, Default)]
pub(super) struct Input {
    #[serde(default)]
    path: String,
    hide_ignored: Option<bool>,
    mode: Option<Mode>,
    q: Option<String>,
    cursor: Option<String>,
    cancel: Option<bool>,
    #[serde(default)]
    existing_only: bool,
}

#[derive(Serialize)]
struct Entry {
    path: String,
    directory: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    hit: Option<Hit>,
}

#[derive(Serialize)]
struct Hit {
    line: usize,
    before: String,
    matched: String,
    after: String,
}

#[derive(PartialEq)]
enum Scope {
    Task(String),
    Project(String),
}

struct Pending {
    scope: Scope,
    receiver: mpsc::Receiver<Entry>,
    touched: std::time::Instant,
}
static SEARCHES: LazyLock<Mutex<hashlink::LinkedHashMap<String, Pending>>> =
    LazyLock::new(Default::default);
const MAX_SEARCHES: usize = 64;
const LIMIT: usize = 200;
const FILE_LIMIT: u64 = 16 * 1024 * 1024;

pub(super) async fn files(
    State(app): State<Arc<App>>,
    TaskPath(task): TaskPath,
    Query(input): Query<Input>,
) -> ApiResult {
    browse(&app, Scope::Task(task), input).await
}

pub(super) async fn existing(
    State(app): State<Arc<App>>,
    TaskPath(task): TaskPath,
    Json(paths): Json<Vec<String>>,
) -> ApiResult {
    let Some((root, project, guard)) = app.session_directory(&task, true).await? else {
        return Ok(Json(json!([])));
    };
    let files = tokio::task::spawn_blocking(move || {
        let _guard = guard;
        let mut directories = DirectoryNames::new();
        paths
            .into_iter()
            .filter(|path| workspace_file(&root, &project, FsPath::new(path), &mut directories))
            .collect::<Vec<_>>()
    })
    .await
    .map_err(anyhow::Error::from)?;
    Ok(Json(json!(files)))
}

pub(super) async fn project_files(
    State(app): State<Arc<App>>,
    Path(project): Path<String>,
    Query(input): Query<Input>,
) -> ApiResult {
    if input.mode == Some(Mode::Content) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Expected a file name search".into(),
        ));
    }
    browse(&app, Scope::Project(project), input).await
}

async fn browse(app: &App, scope: Scope, input: Input) -> ApiResult {
    if let Some(cursor) = input.cursor {
        let pending = {
            let mut searches = SEARCHES.lock().unwrap();
            ensure_scope(searches.get(&cursor), &scope)?;
            searches.remove(&cursor).unwrap()
        };
        if input.cancel == Some(true) {
            return Ok(Json(json!({})));
        }
        return Ok(Json(batch(cursor, pending).await));
    }
    let (root, project, guard) = match &scope {
        Scope::Task(task) => {
            let (root, project, guard) = app
                .session_directory(task, input.existing_only)
                .await?
                .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "checkout_absent".into()))?;
            (root, Some((task, project)), guard)
        }
        Scope::Project(id) => (app.project_directory(id).await?, None, None),
    };
    if let Some(mode) = input.mode {
        let query = input
            .q
            .filter(|q| !q.is_empty())
            .context("Missing search text")?;
        let scope_dir = tokio::fs::canonicalize(root.join(&input.path))
            .await
            .map_err(anyhow::Error::from)?;
        ensure_scope_dir(&root, &scope_dir)?;
        let matcher = RegexMatcherBuilder::new()
            .fixed_strings(true)
            .case_insensitive(true)
            .build(&query)
            .map_err(anyhow::Error::from)?;
        // The extra result signals truncation. The entire bounded result
        // must fit even if the user leaves after page one, otherwise a
        // blocked producer holds the checkout lock until cursor expiry.
        let (tx, receiver) = mpsc::channel(LIMIT + 1);
        tokio::task::spawn_blocking(move || {
            let _guard = guard;
            search(&root, &scope_dir, mode, &query, matcher, tx);
        });
        let cursor = uuid::Uuid::new_v4().to_string();
        static REAPER: std::sync::Once = std::sync::Once::new();
        REAPER.call_once(|| {
            tokio::spawn(async {
                loop {
                    tokio::time::sleep(Duration::from_secs(30)).await;
                    SEARCHES.lock().unwrap().retain_with_order(|_, search| {
                        search.touched.elapsed() < Duration::from_secs(30)
                    });
                }
            });
        });
        let pending = Pending {
            scope,
            receiver,
            touched: std::time::Instant::now(),
        };
        return Ok(Json(batch(cursor, pending).await));
    }
    let root_info = if let Some((task, project)) = project {
        let label: String = app.db.0.lock().unwrap().query_row(
        "SELECT p.name FROM projects p JOIN topics t ON t.project_id=p.id JOIN tasks x ON x.topic_id=t.id WHERE x.id=?",
        [task], |r|r.get(0)).map_err(anyhow::Error::from)?;
        let git = root.ancestors().any(|p| p.join(".git").exists());
        let branch = if input.path.is_empty() && git {
            match crate::worktree::git(&root, &["symbolic-ref", "--short", "HEAD"]).await {
                Ok(branch) => Some(branch),
                Err(_) => crate::worktree::git(&root, &["rev-parse", "--short", "HEAD"])
                    .await
                    .ok(),
            }
        } else {
            None
        };
        json!({"name": crate::worktree::names::repository_name(&project, &label),
        "project":label, "device": crate::queries::cards::device_name(), "branch":branch,
        "project_path":project, "git":git,
        "path": root, "separator": std::path::MAIN_SEPARATOR})
    } else {
        Value::Null
    };
    let entries = tokio::task::spawn_blocking(move || {
        let _guard = guard;
        list(&root, &input.path, input.hide_ignored.unwrap_or(false))
    })
    .await
    .map_err(anyhow::Error::from)??;
    Ok(Json(json!({"entries": entries, "root": root_info})))
}

fn ensure_scope(pending: Option<&Pending>, scope: &Scope) -> anyhow::Result<()> {
    ensure!(pending.is_some_and(|p| &p.scope == scope), "Search expired");
    Ok(())
}

async fn batch(cursor: String, mut pending: Pending) -> Value {
    let mut entries = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_millis(120);
    while entries.len() < 48 {
        match tokio::time::timeout_at(deadline, pending.receiver.recv()).await {
            Ok(Some(entry)) => entries.push(entry),
            Ok(None) => return json!({"entries":entries}),
            Err(_) => break,
        }
        if pending.receiver.is_empty() {
            break;
        }
    }
    pending.touched = std::time::Instant::now();
    let mut searches = SEARCHES.lock().unwrap();
    if searches.len() == MAX_SEARCHES {
        searches.pop_front();
    }
    searches.insert(cursor.clone(), pending);
    json!({"entries":entries,"cursor":cursor})
}

fn ensure_scope_dir(root: &FsPath, dir: &FsPath) -> anyhow::Result<()> {
    ensure!(
        dir.starts_with(root)
            && !dir
                .strip_prefix(root)?
                .components()
                .any(|c| c.as_os_str().eq_ignore_ascii_case(".git")),
        "Directory outside Task workspace"
    );
    Ok(())
}

fn list(root: &FsPath, path: &str, hide_ignored: bool) -> anyhow::Result<Vec<Entry>> {
    let dir = root.join(path).canonicalize()?;
    ensure_scope_dir(root, &dir)?;
    let mut entries = Vec::new();
    for item in WalkBuilder::new(&dir)
        .standard_filters(hide_ignored)
        .hidden(false)
        .ignore(false)
        .require_git(false)
        .max_depth(Some(1))
        .build()
        .skip(1)
    {
        let item = item?;
        let Some(kind) = item.file_type() else {
            continue;
        };
        let browsable = kind.is_dir()
            || kind.is_file()
            || (kind.is_symlink() && linked_file(root, item.path()));
        if !browsable || item.file_name() == ".git" {
            continue;
        }
        entries.push(Entry {
            path: item
                .path()
                .strip_prefix(root)?
                .to_string_lossy()
                .replace(std::path::MAIN_SEPARATOR, "/"),
            directory: kind.is_dir(),
            hit: None,
        });
    }
    entries.sort_by_cached_key(|e| (!e.directory, e.path.to_lowercase()));
    Ok(entries)
}

type DirectoryNames = HashMap<PathBuf, HashSet<OsString>>;

fn workspace_file(
    root: &FsPath,
    project: &FsPath,
    path: &FsPath,
    directories: &mut DirectoryNames,
) -> bool {
    let relative = path
        .strip_prefix(root)
        .or_else(|_| path.strip_prefix(project))
        .unwrap_or(path);
    if !relative.is_relative() || !linked_file(root, &root.join(relative)) {
        return false;
    }
    // Case-insensitive volumes accept misspellings. Check the actual entries
    // once per directory per batch, preserving symlink names.
    let mut dir = root.to_path_buf();
    for part in relative.components() {
        if let Component::Normal(name) = part {
            let names = directories.entry(dir.clone()).or_insert_with(|| {
                std::fs::read_dir(&dir)
                    .into_iter()
                    .flatten()
                    .filter_map(|entry| entry.ok().map(|e| e.file_name()))
                    .collect()
            });
            if !names.contains(name) {
                return false;
            }
        }
        dir.push(part);
    }
    true
}

fn linked_file(root: &FsPath, path: &FsPath) -> bool {
    path.canonicalize()
        .is_ok_and(|p| p.starts_with(root) && p.is_file())
}

fn search(
    root: &FsPath,
    scope_dir: &FsPath,
    mode: Mode,
    query: &str,
    matcher: RegexMatcher,
    tx: mpsc::Sender<Entry>,
) {
    let parts: Vec<_> = query
        .split('/')
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase)
        .collect();
    let count = std::sync::atomic::AtomicUsize::new(0);
    WalkBuilder::new(scope_dir)
        .hidden(false)
        .require_git(false)
        .filter_entry(|e| e.file_name() != ".git")
        .threads(4)
        .build_parallel()
        .run(|| {
            let mut scanner = SearcherBuilder::new()
                .line_number(true)
                .binary_detection(BinaryDetection::quit(0))
                .build();
            let matcher = &matcher;
            let tx = &tx;
            let count = &count;
            let mode = &mode;
            let parts = &parts;
            Box::new(move |item| {
                use std::sync::atomic::Ordering::Relaxed;
                if tx.is_closed() || count.load(Relaxed) > LIMIT {
                    return WalkState::Quit;
                }
                let Ok(item) = item else {
                    return WalkState::Continue;
                };
                if !item.file_type().is_some_and(|kind| {
                    kind.is_file() || (kind.is_symlink() && linked_file(root, item.path()))
                }) {
                    return WalkState::Continue;
                }
                let path = item
                    .path()
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace(std::path::MAIN_SEPARATOR, "/");
                let send = |hit| {
                    count.fetch_add(1, Relaxed) <= LIMIT
                        && tx
                            .try_send(Entry {
                                path: path.clone(),
                                directory: false,
                                hit,
                            })
                            .is_ok()
                };
                if *mode == Mode::Name {
                    let lowercase = path.to_lowercase();
                    let mut remaining = lowercase.as_str();
                    if parts.iter().all(|part| {
                        remaining.split_once(part).is_some_and(|(_, tail)| {
                            remaining = tail;
                            true
                        })
                    }) && !send(None)
                    {
                        return WalkState::Quit;
                    }
                } else if std::fs::metadata(item.path()).is_ok_and(|m| m.len() <= FILE_LIMIT) {
                    let _ = scanner.search_path(
                        matcher,
                        item.path(),
                        UTF8(|number, line| {
                            if tx.is_closed() || count.load(Relaxed) > LIMIT {
                                return Ok(false);
                            }
                            let Some(found) = matcher
                                .find(line.as_bytes())
                                .expect("infallible regex matcher")
                            else {
                                return Ok(true);
                            };
                            let start = found.start();
                            let end = found.end();
                            let before = line[..start]
                                .char_indices()
                                .rev()
                                .nth(79)
                                .map_or(0, |(i, _)| i);
                            Ok(send(Some(Hit {
                                line: number as usize,
                                before: line[before..start].to_owned(),
                                matched: line[start..end].to_owned(),
                                after: line[end..].trim_end().chars().take(120).collect(),
                            })))
                        }),
                    );
                }
                WalkState::Continue
            })
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_resolve_against_the_checkout() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let root = base.join("checkout");
        let project = base.join("project");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("notes.md"), "").unwrap();
        std::fs::write(base.join("outside.md"), "").unwrap();
        std::fs::create_dir(root.join("Docs")).unwrap();
        std::fs::write(root.join("Docs/AGENTS.md"), "").unwrap();
        let mut directories = DirectoryNames::new();
        for path in [
            "Docs/AGENTS.md".into(),
            "notes.md".into(),
            root.join("notes.md"),
            project.join("notes.md"),
        ] {
            assert!(workspace_file(&root, &project, &path, &mut directories));
        }
        for path in [
            "Docs/agents.md".into(),
            root.join("docs/AGENTS.md"),
            project.join("Docs/Agents.md"),
            "missing.md".into(),
            root.clone(),
            base.join("outside.md"),
            "../outside.md".into(),
        ] {
            assert!(!workspace_file(&root, &project, &path, &mut directories));
        }
    }

    #[test]
    fn explorer_filters_ignored_files_and_keeps_scoped_results_relative() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        let dir = root.join("docs");
        std::fs::create_dir(&dir)?;
        std::fs::write(root.join(".gitignore"), "skip.md")?;
        for file in ["notes.md", "docs/notes.md", "docs/skip.md"] {
            std::fs::write(root.join(file), "check")?;
        }
        assert_eq!(list(&root, "docs", false)?.len(), 2);
        assert_eq!(list(&root, "docs", true)?.len(), 1);
        let (tx, mut rx) = mpsc::channel(8);
        search(
            &root,
            &dir,
            Mode::Content,
            "check",
            RegexMatcher::new("check")?,
            tx,
        );
        assert_eq!(rx.blocking_recv().unwrap().path, "docs/notes.md");
        assert!(rx.blocking_recv().is_none());
        Ok(())
    }

    #[test]
    fn search_releases_checkout_without_waiting_for_a_second_page() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("many.txt"), "match\n".repeat(400)).unwrap();
        let (tx, mut rx) = mpsc::channel(LIMIT + 1);
        let matcher = RegexMatcher::new("match").unwrap();
        search(dir.path(), dir.path(), Mode::Content, "match", matcher, tx);
        assert!(rx.is_closed());
        assert_eq!(rx.len(), LIMIT + 1);
        assert_eq!(rx.try_recv().unwrap().hit.unwrap().line, 1);
    }

    #[test]
    fn content_matches_are_literal_and_respect_ignored_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join(".gitignore"), "ignored.rs\n").unwrap();
        std::fs::write(root.join("ignored.rs"), "Needle[你好]").unwrap();
        std::fs::write(root.join("source.rs"), "skip\nlet a = 'needle[你好]';\n").unwrap();
        std::fs::write(root.join("binary"), b"\0Needle[hello]").unwrap();
        let query = "Needle[你好]";
        let matcher = RegexMatcherBuilder::new()
            .fixed_strings(true)
            .case_insensitive(true)
            .build(query)
            .unwrap();
        let (tx, mut rx) = mpsc::channel(8);
        search(root, root, Mode::Content, query, matcher, tx);
        let entry = rx.blocking_recv().unwrap();
        assert_eq!(entry.path, "source.rs");
        let hit = entry.hit.unwrap();
        assert_eq!((hit.line, hit.matched.as_str()), (2, "needle[你好]"));
        assert!(rx.blocking_recv().is_none());
    }
}
