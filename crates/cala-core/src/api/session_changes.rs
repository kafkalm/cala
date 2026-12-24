use super::collaboration::TaskPath;
use super::*;
use anyhow::{ensure, Context};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read},
    path::{Component, Path as FsPath},
    process::{Command, Stdio},
};

#[derive(Deserialize)]
pub(super) struct Input {
    path: Option<String>,
    head: Option<bool>,
}

pub(super) async fn changes(
    State(app): State<Arc<App>>,
    TaskPath(task): TaskPath,
    Query(input): Query<Input>,
) -> ApiResult {
    let checkout = app.task_directory(&task).await?;
    use rusqlite::OptionalExtension;
    let snapshot = app
        .db
        .0
        .lock()
        .unwrap()
        .query_row(
            "SELECT base FROM session_forks WHERE task=?1 UNION ALL
         SELECT r.base FROM races r JOIN race_tasks rt ON rt.race=r.id
         WHERE rt.id=?1 AND r.decision IS NULL",
            [&task],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(anyhow::Error::from)?;
    read(checkout, snapshot, input).await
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
    read(app.checkout_directory(project, tree).await?, None, input).await
}

async fn read(
    checkout: crate::preview::Checkout,
    snapshot: Option<String>,
    input: Input,
) -> ApiResult {
    let (root, project, guard) = checkout;
    let result = tokio::task::spawn_blocking(move || {
        if input.head == Some(true) {
            return head_text(&root, input.path.as_deref().context("Missing path")?);
        }
        let base = if let Some(base) = snapshot {
            base
        } else if guard.is_some() {
            let project_head = git(&project, &["rev-parse", "HEAD"])?;
            git(&root, &["merge-base", "HEAD", project_head.trim()])?
        } else {
            "HEAD".into()
        };
        let value = review(&root, base.trim(), input.path.as_deref());
        drop(guard);
        value
    })
    .await
    .map_err(anyhow::Error::from)??;
    Ok(Json(result))
}

fn git(root: &FsPath, args: &[&str]) -> anyhow::Result<String> {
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

fn patch(root: &FsPath, args: &[&str]) -> anyhow::Result<String> {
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

fn review(root: &FsPath, base: &str, path: Option<&str>) -> anyhow::Result<Value> {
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
            patch(
                root,
                &[
                    "diff",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--no-renames",
                    "--relative",
                    base,
                    "--",
                    path,
                ],
            )?
        };
        return Ok(json!({"path":path,"diff":diff}));
    }
    let stats = git(
        root,
        &[
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--relative",
            "--numstat",
            "-z",
            base,
            "--",
            ".",
        ],
    )?;
    let states = git(
        root,
        &[
            "diff",
            "--no-ext-diff",
            "--no-renames",
            "--relative",
            "--name-status",
            "-z",
            base,
            "--",
            ".",
        ],
    )?;
    let states: Vec<_> = states.split_terminator('\0').collect();
    let (pairs, _) = states.as_chunks::<2>();
    let statuses: BTreeMap<_, _> = pairs.iter().map(|&[status, path]| (path, status)).collect();
    let mut entries = Vec::new();
    for record in stats.split_terminator('\0') {
        let fields: Vec<_> = record.splitn(3, '\t').collect();
        if let [adds, dels, path] = fields.as_slice() {
            entries.push(json!({"path":path,"status":statuses.get(path).unwrap_or(&"M"),"added":adds.parse::<u64>().ok(),"removed":dels.parse::<u64>().ok()}));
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
        entries.push(json!({"path":path,"status":"A","added":count,"removed":count.map(|_|0),"oversized":oversized}));
    }
    Ok(json!({"entries":entries}))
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
        let result = review(&root, "HEAD", None)?;
        let files = result["entries"].as_array().unwrap();
        assert_eq!(files.len(), 3);
        let entry = |path| files.iter().find(|f| f["path"] == path).unwrap();
        assert_eq!(
            entry("old.txt"),
            &json!({"path":"old.txt","status":"D","added":0,"removed":2})
        );
        assert_eq!(entry("new notes.txt")["added"], 2);
        assert!(entry("binary.dat")["added"].is_null());
        let patch = review(&root, "HEAD", Some("new notes.txt"))?;
        assert!(patch["diff"].as_str().unwrap().contains("+two"));
        std::fs::write(root.join("long.txt"), "change\n".repeat(10_001))?;
        git(repo.path(), &["add", "project/long.txt"])?;
        assert!(review(&root, "HEAD", Some("long.txt"))
            .unwrap_err()
            .to_string()
            .contains("preview limit"));
        Ok(())
    }
}
