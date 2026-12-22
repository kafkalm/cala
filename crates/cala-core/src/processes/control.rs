//! The UI confirms one instance or one exact set of descendants. Never use
//! a process group, working directory, port or client-supplied PID as authority.
use super::*;
use std::hash::BuildHasher;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stop {
    pid: u32,
    target: String,
    tree: bool,
    force: Option<String>,
}

const CHANGED: &str = "Process changed or unavailable";

impl Processes {
    pub(super) fn controls(
        &self,
        task: &str,
        started: Instant,
        born: Option<u64>,
        rows: &mut [Process],
    ) {
        let Some(root) = rows.first() else { return };
        if root.kind == Kind::Side || born.is_none() {
            return;
        }
        let registration = self.keys.hash_one((task, root.kind, started));
        let core = std::env::current_exe().ok();
        let mut chain = HashMap::new();
        let mut members = vec![0; rows.len()];
        for (index, row) in rows.iter_mut().enumerate() {
            let Some(id) = identity::inspect(row.pid) else {
                continue;
            };
            // The display tree can attach an orphan to its group leader.
            // Both the ps snapshot and the live kernel identity must agree.
            if id.parent != row.observed_parent {
                continue;
            }
            let parent_key = match row.parent {
                None if id.parent == std::process::id() && Some(id.born) == born => registration,
                Some(parent) if parent == id.parent => {
                    let Some(&(_, key)) = chain.get(&parent) else {
                        continue;
                    };
                    if matches!(row.name.as_str(), "cala-core" | RELAY_NAME)
                        || core.as_ref().and_then(|p| p.file_name()) == Some(row.name.as_ref())
                    {
                        continue;
                    }
                    key
                }
                _ => continue, // Orphaned group members are visible but read-only.
            };
            let key = self.keys.hash_one((parent_key, row.pid, id, &row.name));
            chain.insert(row.pid, (index, key));
            row.identity = Some(id);
            members[index] = key;
            // A launcher (e.g. node) can wrap the actual agent binary.
            if row.parent.is_some()
                && !matches!(
                    row.name.as_str(),
                    "codex"
                        | "claude"
                        | "claude-code"
                        | "agy"
                        | "pi"
                        | "dsh"
                        | "gemini"
                        | "opencode"
                        | "claude-agent-acp"
                )
            {
                row.stop = Some(format!("{key:016x}"));
            }
        }
        // Postorder binds a tree action to all its members, including their
        // parent relationships. A protected child also protects its ancestors.
        for i in (0..rows.len()).rev() {
            if rows[i].count > 1 && rows[i].stop.is_some() {
                rows[i].tree = Some(format!("{:016x}", members[i]));
            }
            if let Some(&(parent, _)) = rows[i].parent.and_then(|p| chain.get(&p)) {
                rows[parent].count += rows[i].count;
                members[parent] = self.keys.hash_one((members[parent], members[i]));
                if rows[i].stop.is_none() {
                    rows[parent].stop = None;
                }
            }
        }
    }

    pub async fn stop(&self, task: &str, request: Stop) -> Result<Option<String>> {
        let permit = format!("{:016x}", self.keys.hash_one(("force", &request.target)));
        let force = request.force.is_some();
        ensure!(!force || request.force.as_ref() == Some(&permit), CHANGED);
        let rows = self.sample(task, true).await?;
        let start = rows
            .iter()
            .position(|r| r.pid == request.pid)
            .context(CHANGED)?;
        let selected = &rows[start];
        let key = if request.tree {
            &selected.tree
        } else {
            &selected.stop
        };
        ensure!(key.as_ref() == Some(&request.target), CHANGED);
        // Table::tree returns a contiguous preorder. Pin every target before
        // signalling any of them, then verify the path back to the live root.
        let count = if request.tree { selected.count } else { 1 };
        let subtree = &rows[start..start + count];
        let mut targets = Vec::with_capacity(count);
        for row in subtree {
            targets.push(
                identity::Target::bind(row.pid, row.identity.context(CHANGED)?).context(CHANGED)?,
            );
        }
        let mut ancestor = selected;
        while let Some(parent) = ancestor.parent {
            ancestor = rows.iter().find(|r| r.pid == parent).context(CHANGED)?;
            ensure!(
                ancestor.identity.is_some() && identity::inspect(parent) == ancestor.identity,
                CHANGED
            );
        }
        {
            let roots = self.roots.lock().unwrap();
            ensure!(
                roots
                    .get(&ancestor.pid)
                    .is_some_and(|(owner, kind, _, born)| owner == task
                        && *kind == ancestor.kind
                        && *born == ancestor.identity.map(|id| id.born)),
                CHANGED
            );
            for target in targets.into_iter().rev() {
                target.signal(force)?;
            }
        }
        // A delivered signal isn't an exit. Only offer escalation when the
        // same selection is still intact after the grace interval.
        for _ in 0..20 {
            tokio::time::sleep(Duration::from_millis(50)).await;
            if !subtree.iter().any(|r| {
                identity::inspect(r.pid)
                    .is_some_and(|id| Some(id.born) == r.identity.map(|old| old.born))
            }) {
                break;
            }
        }
        let table = self.read(Instant::now(), false).await?;
        if subtree.iter().all(|r| !table.rows.contains_key(&r.pid)) {
            return Ok(None);
        }
        ensure!(
            !force
                && subtree
                    .iter()
                    .all(|r| identity::inspect(r.pid) == r.identity),
            CHANGED
        );
        Ok(Some(permit))
    }
}

#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;

    #[test]
    fn same_pid_is_not_enough_and_protected_branches_cannot_be_selected() {
        // Both shells live until the test closes stdin. No signals in this test.
        let mut shell = std::process::Command::new("/bin/sh")
            .args(["-c", "sh -c 'echo $$; read line'; :"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(shell.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let pid = line.trim().parse::<u32>().unwrap();
        let root = shell.id();
        let id = identity::inspect(pid).unwrap();
        assert_eq!(id.parent, root);
        let mut stale = id;
        stale.born += 1;
        assert!(identity::Target::bind(pid, stale).is_none());
        assert!(identity::Target::bind(pid, id).is_some());

        let registry = Processes::default();
        let started = Instant::now();
        let born = identity::inspect(root).unwrap().born;
        let sample = |name: &str, parent: u32, birth: u64, kind: Kind| {
            let table = Table::parse(&format!(
                "{root} {} {root} 1 0 sh\n{pid} {parent} {root} 1 0 {name}",
                std::process::id()
            ))
            .unwrap();
            let mut rows = table.tree(root, kind);
            registry.controls("task", started, Some(birth), &mut rows);
            assert!(rows[0].stop.is_none() && rows[0].tree.is_none());
            rows[1].stop.is_some()
        };
        assert!(sample("sh", root, born, Kind::Agent));
        assert!(!sample("sh", root, born + 1, Kind::Agent));
        assert!(!sample("sh", 1, born, Kind::Agent));
        assert!(!sample("sh", root, born, Kind::Side));
        assert!(!sample("cala-core", root, born, Kind::Agent));
        assert!(!sample("cala-mcp", root, born, Kind::Agent));
        assert!(!sample("claude", root, born, Kind::Agent));
        shell.wait().unwrap();
        assert!(identity::Target::bind(pid, id).is_none());
    }
}
