use anyhow::Result;
use rusqlite::Connection;
use std::{path::Path, process::Command};

const NAMES: &[&str] = &[
    "finback", "beluga", "orca", "dolphin", "puffin", "marlin", "otter", "narwhal", "heron",
    "tern", "osprey", "falcon", "kestrel", "swift", "sparrow", "robin", "cedar", "aspen", "willow",
    "maple", "birch", "spruce", "elm", "olive", "coral", "lagoon", "harbor", "reef", "fjord",
    "delta", "brook", "dune",
];

pub(crate) fn repository_name(project: &Path, label: &str) -> String {
    let repo = project
        .ancestors()
        .find(|dir| dir.join(".git").exists())
        .unwrap_or(project);
    match repo.file_name().and_then(|s| s.to_str()) {
        Some(name) if uuid::Uuid::parse_str(name).is_err() => name.to_owned(),
        _ => label.to_owned(),
    }
}

pub(crate) fn folder(project: &Path, label: &str) -> String {
    let name = repository_name(project, label);
    let safe = name
        .trim()
        .trim_matches('.')
        .chars()
        .take(64)
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect::<String>();
    if safe.is_empty() {
        "project".into()
    } else {
        safe
    }
}

pub(crate) fn candidates() -> impl Iterator<Item = String> {
    let start = uuid::Uuid::new_v4().as_u128() as usize % NAMES.len();
    (0..).map(move |i| {
        let word = NAMES[(start + i) % NAMES.len()];
        let round = i / NAMES.len();
        if round == 0 {
            word.into()
        } else {
            format!("{word}-{}", round + 1)
        }
    })
}

// Called inside Topic creation's transaction. Reserve names even for drafts and
// retired checkouts since their branches can be restored at a different root.
pub(crate) fn topic_path(conn: &Connection, project: &str) -> Result<String> {
    let (dir, label): (String, String) = conn.query_row(
        "SELECT workdir,name FROM projects WHERE id=?",
        [project],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let repo = folder(Path::new(&dir), &label);
    // A different Core may already own branches in this repository. Reusing
    // one would silently restore that Topic's files instead of starting at HEAD.
    let refs = Command::new("git")
        .current_dir(&dir)
        .args([
            "for-each-ref",
            "--format=%(refname:strip=3)",
            "refs/heads/cala",
        ])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| out.stdout)
        .unwrap_or_default();
    let branches = String::from_utf8_lossy(&refs);
    let mut taken = conn.prepare("SELECT EXISTS(SELECT 1 FROM topics WHERE worktree_path=?)")?;
    for name in candidates() {
        let path = format!("{repo}/{name}");
        if !taken.query_row([&path], |r| r.get::<_, bool>(0))?
            && !branches
                .lines()
                .any(|branch| branch.eq_ignore_ascii_case(&name))
        {
            return Ok(path);
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sqlite::Db;
    use std::collections::HashSet;

    #[test]
    fn names_survive_restart_and_v9_checkouts_keep_their_exact_path() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("db");
        let db = Db::open(&path, tmp.path())?;
        db.rewind_bot_jobs()?;
        db.0.lock().unwrap().execute_batch(
            "DROP INDEX topic_worktree_path;
            ALTER TABLE topics DROP COLUMN worktree_path;
            INSERT INTO topics(id,project_id,title) VALUES ('old','inspiration','Old Topic');
            PRAGMA user_version=9;",
        )?;
        drop(db);
        let db = Db::open(&path, tmp.path())?;
        let root = tmp.path().join("worktrees");
        assert_eq!(
            db.topics().worktree("old", tmp.path())?.unwrap(),
            root.join("old")
        );
        let repo = tmp.path().join("seller_data_harness");
        std::fs::create_dir(&repo)?;
        let git = |args: &[&str]| {
            assert!(Command::new("git")
                .current_dir(&repo)
                .args(args)
                .output()
                .unwrap()
                .status
                .success());
        };
        git(&["init", "-q"]);
        git(&[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.org",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--allow-empty",
            "-m",
            "Initial",
        ]);
        git(&["branch", "cala/finback"]);
        let project = db.projects().project("My project", &repo)?;
        let mut names = HashSet::new();
        let mut saved = Vec::new();
        for _ in 0..NAMES.len() + 2 {
            let id = db.topics().topic(&project.id, "Repeated title")?.id;
            let tree = db.topics().worktree(&id, tmp.path())?.unwrap();
            assert_eq!(tree.parent().unwrap(), root.join("seller_data_harness"));
            assert_ne!(tree.file_name().unwrap(), "finback");
            assert!(names.insert(tree.clone()));
            saved.push((id, tree));
        }
        drop(db);
        let db = Db::open(&path, tmp.path())?;
        for (id, tree) in saved {
            assert_eq!(db.topics().worktree(&id, tmp.path())?.unwrap(), tree);
        }
        Ok(())
    }
}
