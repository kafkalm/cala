use super::collaboration::TaskPath;
use super::*;
use anyhow::{ensure, Context};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read},
    path::{Component, Path as FsPath},
    process::{Command, Stdio},
};

#[derive(Deserialize, Default, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Scope {
    #[default]
    All,
    Uncommitted,
    Both,
}

#[derive(Deserialize)]
pub(super) struct Input {
    #[serde(default)]
    scope: Scope,
    path: Option<String>,
    head: Option<bool>,
    #[serde(default)]
    existing_only: bool,
}

pub(super) async fn changes(
    State(app): State<Arc<App>>,
    TaskPath(task): TaskPath,
    Query(input): Query<Input>,
) -> ApiResult {
    let checkout = app
        .session_directory(&task, input.existing_only)
        .await?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "checkout_absent".into()))?;
    let (topic, snapshot): (String, Option<String>) = app
        .db
        .0
        .lock()
        .unwrap()
        .query_row(
            "SELECT topic_id, (SELECT base FROM session_forks WHERE task=?1 UNION ALL
         SELECT r.base FROM races r JOIN race_tasks rt ON rt.race=r.id
         WHERE rt.id=?1 AND r.decision IS NULL) FROM tasks WHERE id=?1",
            [&task],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(anyhow::Error::from)?;
    read(&app.db, &topic, checkout, snapshot, input).await
}

pub(super) async fn topic_changes(
    State(app): State<Arc<App>>,
    Path(topic): Path<String>,
    Query(input): Query<Input>,
) -> ApiResult {
    let tree = app.db.topics().worktree(&topic, &app.data)?;
    let project = app
        .db
        .0
        .lock()
        .unwrap()
        .query_row(
            "SELECT p.workdir FROM projects p JOIN topics t ON t.project_id=p.id WHERE t.id=?",
            [&topic],
            |r| r.get(0),
        )
        .map_err(anyhow::Error::from)?;
    let checkout = app.checkout_directory(project, tree).await?;
    if checkout.2.is_some() {
        app.db.0.lock().unwrap().execute(
            "UPDATE topics SET worktree_activity_at=max(coalesce(archived_at+1,0),CAST(round(unixepoch('subsec')*1000) AS INTEGER)) WHERE id=?",
            [&topic]).map_err(anyhow::Error::from)?;
    }
    read(&app.db, &topic, checkout, None, input).await
}

async fn read(
    db: &crate::sqlite::Db,
    topic: &str,
    checkout: crate::preview::Checkout,
    snapshot: Option<String>,
    input: Input,
) -> ApiResult {
    let (root, _, guard) = checkout;
    let base = if input.scope == Scope::Uncommitted || input.head == Some(true) {
        "HEAD".into()
    } else if let Some(base) = snapshot {
        base
    } else if guard.is_some() {
        crate::worktree::branch_base(db, &root, topic, None).await?
    } else {
        "HEAD".into()
    };
    let result = tokio::task::spawn_blocking(move || {
        if input.head == Some(true) {
            return head_text(&root, input.path.as_deref().context("Missing path")?);
        }
        let value = review(&root, base.trim(), input.path.as_deref(), input.scope);
        drop(guard);
        value
    })
    .await
    .map_err(anyhow::Error::from)??;
    Ok(Json(result))
}

pub(super) fn git(root: &FsPath, args: &[&str]) -> anyhow::Result<String> {
    let output = Command::new("git")
        .args(["--literal-pathspecs", "-c", "color.ui=false"])
        .args(args)
        .current_dir(root)
        .output()
        .context("Starting Git")?;
    ensure!(
        output.status.success()
            || (args.contains(&"--no-index") && output.status.code() == Some(1)),
        "{}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

const FILE_LIMIT: u64 = 16 * 1024 * 1024;
const PATCH_LIMIT: u64 = 2 * 1024 * 1024;

pub(super) fn patch(root: &FsPath, args: &[&str]) -> anyhow::Result<String> {
    let mut child = Command::new("git")
        .args(["--literal-pathspecs", "-c", "color.ui=false"])
        .args(args)
        .current_dir(root)
        .stdout(Stdio::piped())
        .spawn()?;
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .unwrap()
        .take(PATCH_LIMIT + 1)
        .read_to_end(&mut bytes);
    let too_large =
        bytes.len() as u64 > PATCH_LIMIT || bytes.iter().filter(|&&b| b == b'\n').count() > 10_000;
    if read.is_err() || too_large {
        let _ = child.kill();
    }
    let status = child.wait()?;
    read?;
    ensure!(
        !too_large,
        "Diff exceeds preview limit (2 MiB or 10000 lines)"
    );
    ensure!(
        status.success() || (args.contains(&"--no-index") && status.code() == Some(1)),
        "Git diff failed: {status}"
    );
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

// Use the blob id from ls-tree so a file name is never interpreted as a revision.
fn head_text(root: &FsPath, path: &str) -> anyhow::Result<Value> {
    ensure!(
        !path.is_empty()
            && FsPath::new(path)
                .components()
                .all(|c| matches!(c, Component::Normal(_))),
        "Invalid file path"
    );
    let entry = git(root, &["ls-tree", "-l", "-z", "HEAD", "--", path])?;
    if entry.is_empty() {
        return Ok(json!({"text":""}));
    }
    let mut fields = entry.split('\t').next().unwrap().split_whitespace();
    ensure!(fields.nth(1) == Some("blob"), "Expected a file");
    let oid = fields.next().context("Missing blob")?;
    ensure!(
        fields.next().context("Missing size")?.parse::<u64>()? <= FILE_LIMIT,
        "File exceeds preview limit"
    );
    let text = git(root, &["cat-file", "blob", oid])?;
    ensure!(!text.contains('\0'), "Expected text");
    Ok(json!({"text":text.strip_prefix('\u{feff}').unwrap_or(&text)}))
}

fn review(root: &FsPath, base: &str, path: Option<&str>, scope: Scope) -> anyhow::Result<Value> {
    if let Some(path) = path {
        ensure!(
            !path.is_empty()
                && FsPath::new(path)
                    .components()
                    .all(|c| matches!(c, Component::Normal(_))),
            "Invalid review path"
        );
        let untracked = git(
            root,
            &[
                "ls-files",
                "--others",
                "--exclude-standard",
                "-z",
                "--",
                path,
            ],
        )?;
        let diff = if untracked.split('\0').any(|p| p == path) {
            // Git reads a symlink's target name without following the link.
            let file = root.join(path);
            ensure!(
                file.parent()
                    .context("Missing directory")?
                    .canonicalize()?
                    .starts_with(root.canonicalize()?),
                "Outside workspace"
            );
            ensure!(
                file.symlink_metadata()?.len() <= FILE_LIMIT,
                "File exceeds preview limit"
            );
            patch(
                root,
                &[
                    "diff",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--no-index",
                    "--",
                    "/dev/null",
                    path,
                ],
            )?
        } else {
            let compare = |against| {
                patch(
                    root,
                    &[
                        "diff",
                        "--no-ext-diff",
                        "--no-textconv",
                        "--no-renames",
                        "--relative",
                        against,
                        "--",
                        path,
                    ],
                )
            };
            let diff = compare(base)?;
            if scope == Scope::Uncommitted && diff.is_empty() {
                // An unstaged edit may exactly reverse a staged change.
                compare("--cached")?
            } else {
                diff
            }
        };
        return Ok(json!({"path":path,"diff":diff}));
    }
    let mut entries = tracked(root, base)?;
    // Both views use the same checkout. Read untracked file contents only once.
    let mut pending = if scope == Scope::Both {
        Some(if base == "HEAD" {
            entries.clone()
        } else {
            tracked(root, "HEAD")?
        })
    } else {
        None
    };
    if scope != Scope::All {
        let changes = pending.as_mut().unwrap_or(&mut entries);
        for (path, staged) in tracked(root, "--cached")? {
            changes.entry(path).or_insert(staged);
        }
    }
    for path in git(
        root,
        &[
            "ls-files",
            "--others",
            "--exclude-standard",
            "-z",
            "--",
            ".",
        ],
    )?
    .split_terminator('\0')
    {
        let file = root.join(path);
        let Ok(meta) = file.symlink_metadata() else {
            continue;
        };
        let oversized = meta.is_file() && meta.len() > FILE_LIMIT;
        let count = if oversized {
            None
        } else if meta.is_symlink() {
            Some(1)
        } else if meta.is_file() {
            text_lines(&file)?
        } else {
            continue;
        };
        let new = json!({
            "path": path, "status": "A", "oversized": oversized,
            "added": count, "removed": count.map(|_| 0),
        });
        if let Some(changes) = &mut pending {
            changes.insert(path.to_owned(), new.clone());
        }
        entries.insert(path.to_owned(), new);
    }
    let mut page = json!({});
    page["entries"] = Value::Array(entries.into_values().collect());
    if let Some(changes) = pending {
        page["uncommitted"] = Value::Array(changes.into_values().collect());
    }
    Ok(page)
}

// Git emits raw status/path pairs before the numstat records in a single diff.
// --no-renames gives each record a single literal, checkout-relative path.
fn tracked(root: &FsPath, against: &str) -> anyhow::Result<BTreeMap<String, Value>> {
    let output = git(
        root,
        &[
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--relative",
            "--raw",
            "--numstat",
            "-z",
            against,
            "--",
            ".",
        ],
    )?;
    parse_changes(&output)
}

pub(super) fn parse_changes(output: &str) -> anyhow::Result<BTreeMap<String, Value>> {
    let mut records = output.split_terminator('\0').peekable();
    let mut statuses = BTreeMap::new();
    while let Some(record) = records.next_if(|record| record.starts_with(':')) {
        let status = record.split_whitespace().last().context("Missing status")?;
        statuses.insert(records.next().context("Missing path")?, status);
    }
    let mut entries = BTreeMap::new();
    for record in records {
        let mut fields = record.splitn(3, '\t');
        if let (Some(adds), Some(dels), Some(path)) = (fields.next(), fields.next(), fields.next())
        {
            let change = json!({
                "path": path, "status": statuses.get(path).unwrap_or(&"M"),
                "added": adds.parse::<u64>().ok(), "removed": dels.parse::<u64>().ok(),
            });
            entries.insert(path.to_owned(), change);
        }
    }
    Ok(entries)
}

fn text_lines(path: &FsPath) -> anyhow::Result<Option<u64>> {
    let mut reader = BufReader::new(std::fs::File::open(path)?);
    if reader.fill_buf()?.contains(&0) {
        return Ok(None);
    }
    let mut count = 0u64;
    let mut final_partial = false;
    loop {
        let buf = reader.fill_buf()?;
        if buf.is_empty() {
            break;
        }
        count += buf.iter().filter(|&&b| b == b'\n').count() as u64;
        final_partial = buf.last() != Some(&b'\n');
        let len = buf.len();
        reader.consume(len);
    }
    Ok(Some(count + u64::from(final_partial)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn review_separates_commits_from_local_files_and_patches() -> anyhow::Result<()> {
        let repo = tempfile::tempdir()?;
        let root = repo.path();
        let commit = || {
            git(
                root,
                &[
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@localhost",
                    "-c",
                    "commit.gpgsign=false",
                    "commit",
                    "-qm",
                    "Checkpoint",
                ],
            )
        };
        git(root, &["init", "-q"])?;
        for name in ["committed", "both", "removed", "reversed"] {
            std::fs::write(root.join(name), "original\n")?;
        }
        std::fs::write(root.join(".gitignore"), "ignored\n")?;
        git(root, &["add", "."])?;
        commit()?;
        let data = tempfile::tempdir()?;
        let db = crate::sqlite::Db::open(&data.path().join("db"), data.path())?;
        let topic = db.topics().topic("inspiration", "review")?;
        db.save_git_base(&topic.id, git(root, &["rev-parse", "HEAD"])?.trim())?;
        for name in ["committed", "both"] {
            std::fs::write(root.join(name), "original\ncommitted\n")?;
        }
        git(root, &["add", "."])?;
        commit()?;
        let read_scope = |scope, path: Option<&str>| {
            read(
                &db,
                &topic.id,
                // The project has caught up with the branch. Its HEAD must not hide commits.
                (
                    root.to_owned(),
                    root.to_owned(),
                    Some(
                        std::sync::Arc::new(tokio::sync::Mutex::new(0))
                            .try_lock_owned()
                            .unwrap(),
                    ),
                ),
                None,
                Input {
                    existing_only: false,
                    scope,
                    path: path.map(str::to_owned),
                    head: None,
                },
            )
        };
        let clean = read_scope(Scope::Both, None).await.unwrap().0;
        assert_eq!(clean["entries"].as_array().unwrap().len(), 2);
        assert_eq!(clean["uncommitted"], json!([]));

        std::fs::write(root.join("both"), "original\ncommitted\nstaged\n")?;
        std::fs::write(root.join("reversed"), "in index\n")?;
        std::fs::write(root.join("staged"), "new\n")?;
        git(root, &["add", "."])?;
        std::fs::write(root.join("both"), "original\ncommitted\nstaged\nworking\n")?;
        std::fs::write(root.join("reversed"), "original\n")?;
        std::fs::remove_file(root.join("removed"))?;
        std::fs::write(root.join("notes #1.md"), "draft")?;
        std::fs::write(root.join("ignored"), "ignored")?;
        let page = read_scope(Scope::Both, None).await.unwrap().0;
        let pending = read_scope(Scope::Uncommitted, None).await.unwrap().0;
        assert_eq!(page["uncommitted"], pending["entries"]);
        let paths = |key: &str| {
            page[key]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v["path"].as_str().unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            paths("entries"),
            ["both", "committed", "notes #1.md", "removed", "staged"]
        );
        assert_eq!(
            paths("uncommitted"),
            ["both", "notes #1.md", "removed", "reversed", "staged"]
        );
        assert_eq!(page["entries"][0]["added"], 3);
        assert_eq!(page["uncommitted"][0]["added"], 2);
        let all = read_scope(Scope::All, Some("both")).await.unwrap().0;
        let local = read_scope(Scope::Uncommitted, Some("both"))
            .await
            .unwrap()
            .0;
        assert!(all["diff"].as_str().unwrap().contains("+committed"));
        let diff = local["diff"].as_str().unwrap();
        assert!(!diff.contains("+committed"));
        assert!(diff.contains("+staged\n+working"));
        let reversed = read_scope(Scope::Uncommitted, Some("reversed"))
            .await
            .unwrap()
            .0;
        assert!(reversed["diff"].as_str().unwrap().contains("+in index"));
        Ok(())
    }

    #[test]
    fn review_counts_net_changes_in_the_session_subdirectory() -> anyhow::Result<()> {
        let repo = tempfile::tempdir()?;
        let root = repo.path().join("project");
        std::fs::create_dir(&root)?;
        git(repo.path(), &["init", "-q"])?;
        std::fs::write(root.join("old.txt"), "one\ntwo\n")?;
        std::fs::write(repo.path().join("outside"), "original")?;
        git(repo.path(), &["add", "."])?;
        git(
            repo.path(),
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@localhost",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-qm",
                "initial",
            ],
        )?;
        std::fs::remove_file(root.join("old.txt"))?;
        std::fs::write(root.join("new notes.txt"), "one\ntwo")?;
        std::fs::write(root.join("binary.dat"), b"\0\n")?;
        std::fs::write(repo.path().join("outside"), "modified")?;
        assert_eq!(head_text(&root, "old.txt")?["text"], "one\ntwo\n");
        assert_eq!(head_text(&root, "new notes.txt")?["text"], "");
        assert!(head_text(&root, "../outside").is_err());
        let result = review(&root, "HEAD", None, Scope::All)?;
        let files = result["entries"].as_array().unwrap();
        assert_eq!(files.len(), 3);
        let entry = |path| files.iter().find(|f| f["path"] == path).unwrap();
        assert_eq!(
            entry("old.txt"),
            &json!({"path":"old.txt","status":"D","added":0,"removed":2})
        );
        assert_eq!(entry("new notes.txt")["added"], 2);
        assert!(entry("binary.dat")["added"].is_null());
        let patch = review(&root, "HEAD", Some("new notes.txt"), Scope::All)?;
        assert!(patch["diff"].as_str().unwrap().contains("+two"));
        std::fs::write(root.join("long.txt"), "change\n".repeat(10_001))?;
        git(repo.path(), &["add", "project/long.txt"])?;
        assert!(review(&root, "HEAD", Some("long.txt"), Scope::All)
            .unwrap_err()
            .to_string()
            .contains("preview limit"));
        Ok(())
    }
}
