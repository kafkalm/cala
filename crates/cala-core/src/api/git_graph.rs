//! Read-only, task-scoped Git history. No checkout creation or network fetch.
use super::collaboration::TaskPath;
use super::session_changes::{git, parse_changes, patch};
use super::*;
use anyhow::ensure;
use std::{
    io::{BufRead, BufReader},
    path::{Component, Path as FsPath},
    process::{Command, Stdio},
};

const PAGE: usize = 100;

#[derive(Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Scope {
    #[default]
    Related,
    All,
    Mainline,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct Input {
    scope: Scope,
    q: String,
    offset: usize,
    anchor: String,
    commit: Option<String>,
    path: Option<String>,
}

pub(super) async fn read(
    State(app): State<Arc<App>>,
    TaskPath(task): TaskPath,
    Query(input): Query<Input>,
) -> ApiResult {
    let (root, _, guard) = app
        .session_directory(&task, true)
        .await?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "checkout_absent".into()))?;
    let base = if input.commit.is_none() && input.scope == Scope::Related {
        crate::worktree::graph_base(&root).await
    } else {
        None
    };
    let result = tokio::task::spawn_blocking(move || {
        let _hold = guard;
        match &input.commit {
            Some(sha) => changes(&root, sha, input.path.as_deref()),
            None => history(&root, &input, base.as_deref()),
        }
    })
    .await
    .map_err(anyhow::Error::from)??;
    Ok(Json(result))
}

fn history(root: &FsPath, input: &Input, base: Option<&str>) -> Result<Value> {
    let head = git(root, &["rev-parse", "--verify", "--quiet", "HEAD"]).ok();
    let mut log = Command::new("git");
    log.current_dir(root).args([
        "log",
        "--date-order",
        "--no-show-signature",
        "--no-color",
        "--decorate=full",
        "--format=%H%x00%P%x00%an%x00%ct%x00%s%x00%D",
    ]);
    if let Some(oid) = &head {
        log.arg(oid.trim());
    }
    match (&input.scope, base) {
        (Scope::All, _) => {
            log.args(["--branches", "--remotes", "--tags"]);
        }
        (Scope::Related, Some(base)) => {
            log.arg(base);
        }
        _ if head.is_none() => return Ok(json!({"commits":[],"next":null})),
        (Scope::Mainline, _) => {
            log.arg("--first-parent");
        }
        _ => (),
    }
    // Repeat the last match to catch a moving branch before joining two pages.
    let start = input.offset.saturating_sub(1);
    log.arg(format!("--skip={start}")).arg("--");
    let mut child = log.stdout(Stdio::piped()).spawn()?;
    let reader = BufReader::new(child.stdout.take().unwrap());
    let result = page(reader, input, start);
    if !matches!(&result, Ok(value) if value["next"].is_null() && value["reset"].is_null()) {
        let _ = child.kill();
        let _ = child.wait();
        return result;
    }
    ensure!(child.wait()?.success(), "Git history unavailable");
    result
}

fn page(reader: impl BufRead, input: &Input, start: usize) -> Result<Value> {
    let query = input.q.trim().to_lowercase();
    let mut commits = Vec::new();
    let mut offset = start;
    let mut anchored = input.offset == 0;
    for (index, bytes) in reader.split(b'\n').enumerate() {
        let bytes = bytes?;
        let row = String::from_utf8_lossy(&bytes);
        let [id, parents, author, time, title, refs] = row.splitn(6, '\0').collect::<Vec<_>>()[..]
        else {
            anyhow::bail!("Malformed Git log entry")
        };
        if !anchored {
            if id != input.anchor {
                return Ok(json!({"reset":true}));
            }
            anchored = true;
            continue;
        }
        if !query.is_empty()
            && ![id, author, title, refs]
                .iter()
                .any(|s| s.to_lowercase().contains(&query))
        {
            continue;
        }
        if commits.len() == PAGE {
            return Ok(json!({"commits":commits,"next":offset}));
        }
        offset = start + index + 1;
        let mut labels = Vec::new();
        for name in refs.split(", ") {
            let name = if let Some(name) = name.strip_prefix("HEAD -> ") {
                labels.push("HEAD");
                name
            } else {
                name
            };
            if name == "HEAD"
                || name.starts_with("refs/heads/")
                || name.starts_with("tag: refs/tags/")
                || (name.starts_with("refs/remotes/") && !name.ends_with("/HEAD"))
            {
                labels.push(name.trim_start_matches("tag: "));
            }
        }
        let parents: Vec<_> = parents.split_whitespace().collect();
        commits.push(json!({"id":id, "parents":parents, "author":author,
            "time":time.parse::<i64>()?, "subject":title, "refs":labels}));
    }
    if !anchored {
        return Ok(json!({"reset":true}));
    }
    Ok(json!({"commits":commits,"next":null}))
}

fn changes(root: &FsPath, sha: &str, path: Option<&str>) -> Result<Value> {
    ensure!(
        matches!(sha.len(), 40 | 64) && sha.bytes().all(|b| b.is_ascii_hexdigit()),
        "Expected a full commit ID"
    );
    let commit = format!("{sha}^{{commit}}");
    let mut args = vec![
        "diff-tree",
        "--root",
        "--no-commit-id",
        "--diff-merges=first-parent",
        "-r",
        "--no-ext-diff",
        "--no-textconv",
        "--no-renames",
        "--relative",
    ];
    if let Some(path) = path {
        ensure!(
            !path.is_empty()
                && FsPath::new(path)
                    .components()
                    .all(|c| matches!(c, Component::Normal(_))),
            "Invalid path"
        );
        args.extend(["-p", &commit, "--", path]);
        return Ok(json!({"path":path,"diff":patch(root,&args)?}));
    }
    args.extend(["--raw", "--numstat", "-z", &commit, "--", "."]);
    let files = parse_changes(&git(root, &args)?)?;
    Ok(json!({"entries":files.into_values().collect::<Vec<_>>()}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_tracks_refs_and_compares_immutable_first_parent() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let run = |args: &[&str]| git(root, args);
        run(&["init", "-q", "-b", "main"])?;
        run(&["config", "user.name", "Cala Test"])?;
        run(&["config", "user.email", "test@example.com"])?;
        run(&["config", "commit.gpgsign", "false"])?;
        assert_eq!(
            history(root, &Input::default(), None)?["commits"],
            json!([])
        );
        let commit = |path: &str| -> Result<String> {
            std::fs::write(root.join(path), "sample\n")?;
            run(&["add", path])?;
            run(&["commit", "-qm", path])?;
            Ok(run(&["rev-parse", "HEAD"])?.trim().to_owned())
        };
        let initial = commit("first.txt")?;
        run(&["checkout", "-qb", "topic"])?;
        let tip = commit("topic file")?;
        run(&["tag", "v1"])?;
        run(&["checkout", "-q", "main"])?;
        commit("main.txt")?;
        let all = history(
            root,
            &Input {
                scope: Scope::All,
                ..Default::default()
            },
            None,
        )?;
        assert_eq!(all["commits"].as_array().unwrap().len(), 3);
        let related = history(root, &Input::default(), Some(&tip))?;
        assert_eq!(related["commits"].as_array().unwrap().len(), 3);
        let result = history(
            root,
            &Input {
                q: "TOPIC FILE".into(),
                ..Default::default()
            },
            Some(&tip),
        )?;
        let row = &result["commits"][0];
        assert_eq!(row["id"], tip);
        assert!(row["refs"]
            .as_array()
            .unwrap()
            .contains(&json!("refs/tags/v1")));
        run(&["merge", "--no-ff", "topic", "-qm", "integrate"])?;
        let merge = run(&["rev-parse", "HEAD"])?;
        let merge = merge.trim();
        let graph = history(root, &Input::default(), None)?;
        assert_eq!(graph["commits"][0]["parents"][1], tip);
        assert_eq!(graph["commits"][0]["refs"][0], "HEAD");
        assert_eq!(
            history(
                root,
                &Input {
                    scope: Scope::Mainline,
                    ..Default::default()
                },
                None
            )?["commits"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        std::fs::write(root.join("topic file"), "uncommitted\n")?;
        let files = changes(root, merge, None)?;
        assert_eq!(
            files["entries"],
            json!([{"path":"topic file","status":"A","added":1,"removed":0}])
        );
        let patch = changes(root, merge, Some("topic file"))?;
        assert!(patch["diff"].as_str().unwrap().contains("+sample"));
        assert!(!patch["diff"].as_str().unwrap().contains("uncommitted"));
        assert_eq!(changes(root, &initial, None)?["entries"][0]["status"], "A");
        assert!(changes(root, "--help", None).is_err());
        assert!(changes(root, merge, Some("../secret")).is_err());
        run(&["checkout", "--detach", "-q", &tip])?;
        assert_eq!(
            history(root, &Input::default(), None)?["commits"][0]["id"],
            tip
        );
        Ok(())
    }

    #[test]
    fn pagination_uses_the_last_matching_position_and_detects_moved_refs() -> Result<()> {
        let text: String = (0..250)
            .map(|i| {
                format!(
                    "{i}\0\0a\0{}\0{}\0\n",
                    42,
                    if i % 2 == 0 { "hit" } else { "miss" }
                )
            })
            .collect();
        let mut args = Input {
            q: "hit".into(),
            ..Default::default()
        };
        let exact = text.lines().take(PAGE * 2).collect::<Vec<_>>().join("\n");
        assert!(page(exact.as_bytes(), &args, 0)?["next"].is_null());
        let first = page(text.as_bytes(), &args, 0)?;
        assert_eq!(first["next"], 199);
        args.offset = 199;
        args.anchor = "198".into();
        let tail = text.lines().skip(198).collect::<Vec<_>>().join("\n");
        let next = page(tail.as_bytes(), &args, 198)?;
        assert_eq!(next["commits"][0]["id"], "200");
        assert_eq!(next["commits"].as_array().unwrap().len(), 25);
        assert!(next["next"].is_null());
        assert_eq!(page(text.as_bytes(), &args, 198)?["reset"], true);
        Ok(())
    }
}
