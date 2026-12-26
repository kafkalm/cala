//! Executor-local ownership. A registered root lives only as long as its
//! session, side question or PTY. Never infer ownership from a shared cwd.
mod control;
mod identity;
mod ports;
mod release;
use crate::agent_mcp::RELAY_NAME;
use anyhow::{ensure, Context, Result};
pub use control::Stop;
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::process::Command;

#[derive(Clone, Copy, Serialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Agent,
    Side,
    Terminal,
}

type Roots = Arc<Mutex<BTreeMap<u32, (String, Kind, Instant, Option<u64>)>>>;

#[derive(Default)]
pub struct Processes {
    roots: Roots,
    closing: Mutex<HashSet<String>>,
    retirement: Notices,
    keys: std::collections::hash_map::RandomState,
    snapshot: tokio::sync::Mutex<Option<(Instant, Arc<Table>)>>,
}

type Notices = Arc<Mutex<HashMap<u32, serde_json::Value>>>;
pub struct Registration(Roots, u32, Instant, Notices);
impl Registration {
    pub fn note(&self, reason: &'static str, retry: Option<tokio::time::Instant>) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let next = retry.and_then(|when| {
            now.checked_add(when.saturating_duration_since(tokio::time::Instant::now()))
        });
        self.3.lock().unwrap().insert(
            self.1,
            serde_json::json!({
                "reason":reason,"checked_at":now.as_millis(),"next_check":next.map(|d|d.as_millis())
            }),
        );
    }
}
impl Drop for Registration {
    fn drop(&mut self) {
        let mut roots = self.0.lock().unwrap();
        if roots.get(&self.1).is_some_and(|root| root.2 == self.2) {
            roots.remove(&self.1);
            self.3.lock().unwrap().remove(&self.1);
        }
    }
}

#[derive(Serialize)]
pub struct Process {
    pid: u32,
    parent: Option<u32>,
    #[serde(skip)]
    observed_parent: u32,
    kind: Kind,
    name: String,
    rss_kib: u64,
    cpu: f32,
    ports: Vec<u16>,
    stop: Option<String>,
    tree: Option<String>,
    count: usize,
    #[serde(skip)]
    identity: Option<identity::Identity>,
}

#[derive(Serialize)]
pub struct Resource {
    pid: u32,
    name: String,
    group: &'static str,
    cpu: f32,
    rss_kib: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    ports: Vec<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stop: Option<String>,
}

impl Processes {
    pub(crate) fn retirement(&self, task: &str) -> Option<serde_json::Value> {
        let roots = self.roots.lock().unwrap();
        let pid = roots
            .iter()
            .find(|(_, (owner, kind, ..))| owner == task && *kind == Kind::Agent)?
            .0;
        self.retirement.lock().unwrap().get(pid).cloned()
    }

    pub async fn resources(&self, include_ports: bool) -> Result<Vec<Resource>> {
        let table = self.read(Instant::now(), false).await?;
        let mut rows = self.inventory(&table, std::process::id());
        if include_ports {
            let mut ports = ports::collect(
                rows.iter()
                    .filter(|r| r.stop.is_some())
                    .map(|r| r.pid)
                    .collect(),
            )
            .await;
            for row in &mut rows {
                row.ports = ports.remove(&row.pid).unwrap_or_default();
            }
        }
        Ok(rows)
    }

    fn inventory(&self, table: &Table, core: u32) -> Vec<Resource> {
        let roots = self.roots.lock().unwrap().clone();
        let mut rows = BTreeMap::new();
        // Registered trees include reparented group members. Reuse their
        // identity-bound controls without running a port scan per session.
        for (pid, (owner, kind, started, born)) in roots {
            let mut tree = table.tree(pid, kind);
            self.controls(&owner, started, born, &mut tree);
            for row in tree {
                rows.insert(
                    row.pid,
                    Resource {
                        pid: row.pid,
                        name: row.name,
                        group: if kind == Kind::Terminal {
                            "terminal"
                        } else {
                            "agent"
                        },
                        cpu: row.cpu,
                        rss_kib: row.rss_kib,
                        owner: Some(owner.clone()),
                        ports: vec![],
                        stop: row.stop,
                    },
                );
            }
        }
        // Include the Core and its unregistered helpers, never siblings from
        // its launching shell. The sampler itself is not application load.
        let mut pending = vec![(core, "cala")];
        while let Some((pid, group)) = pending.pop() {
            if rows.contains_key(&pid) {
                continue;
            }
            let Some(row) = table.rows.get(&pid) else {
                continue;
            };
            if row.parent == core && row.name == "ps" {
                continue;
            }
            let group = if agent_binary(&row.name) {
                "agent"
            } else {
                group
            };
            rows.insert(
                pid,
                Resource {
                    pid,
                    name: row.name.clone(),
                    group,
                    cpu: row.cpu,
                    rss_kib: row.rss_kib,
                    owner: None,
                    ports: vec![],
                    stop: None,
                },
            );
            if let Some(children) = table.children.get(&pid) {
                pending.extend(children.iter().map(|&child| (child, group)));
            }
        }
        rows.into_values().collect()
    }

    pub fn register(&self, task: &str, kind: Kind, pid: u32) -> Registration {
        let started = Instant::now();
        let born = identity::inspect(pid).map(|x| x.born);
        self.roots
            .lock()
            .unwrap()
            .insert(pid, (task.to_owned(), kind, started, born));
        Registration(self.roots.clone(), pid, started, self.retirement.clone())
    }

    // Coalesce concurrent readers. A retirement requires a scan *started*
    // after its idle deadline, even if a monitor has just populated the cache.
    async fn read(&self, since: Instant, coalesce_idle: bool) -> Result<Arc<Table>> {
        let mut cache = self.snapshot.lock().await;
        if let Some((at, table)) = cache.as_ref() {
            if *at >= since && at.elapsed() < Duration::from_millis(500) {
                return Ok(table.clone());
            }
        }
        if coalesce_idle {
            // Let other sessions expiring on the same tick join this sweep.
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let at = Instant::now();
        let output = tokio::time::timeout(
            Duration::from_secs(2),
            Command::new("/bin/ps")
                .env("LC_ALL", "C")
                .args(["-axww", "-o", "pid=,ppid=,pgid=,rss=,%cpu=,comm="])
                .kill_on_drop(true)
                .output(),
        )
        .await??;
        ensure!(output.status.success(), "Process inspection failed");
        let table = Arc::new(Table::parse(&String::from_utf8_lossy(&output.stdout))?);
        *cache = Some((at, table.clone()));
        Ok(table)
    }

    pub async fn list(&self, task: &str) -> Result<Vec<Process>> {
        let mut rows = self.sample(task, false).await?;
        ports::attach(&mut rows).await;
        Ok(rows)
    }

    async fn sample(&self, task: &str, fresh: bool) -> Result<Vec<Process>> {
        let mut roots: Vec<_> = self
            .roots
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, (owner, ..))| owner == task)
            .map(|(&pid, (_, kind, started, born))| (*kind, pid, *started, *born))
            .collect();
        // A new Agent or terminal may already be running while the previous
        // scan (e.g. the retirement of its predecessor) is still cached.
        let Some(since) = roots.iter().map(|r| r.2).max() else {
            return Ok(vec![]);
        };
        roots.sort_unstable();
        let table = self
            .read(if fresh { Instant::now() } else { since }, false)
            .await?;

        let mut rows = Vec::new();
        for (kind, pid, started, born) in roots {
            let mut tree = table.tree(pid, kind);
            self.controls(task, started, born, &mut tree);
            if self
                .roots
                .lock()
                .unwrap()
                .get(&pid)
                .is_some_and(|(owner, role, at, _)| {
                    owner == task && *role == kind && started == *at
                })
            {
                rows.extend(tree);
            }
        }
        Ok(rows)
    }
}

fn agent_binary(name: &str) -> bool {
    crate::agents::AgentKind::ALL
        .iter()
        .any(|kind| kind.adapter().command == name)
        || matches!(name, "claude-code" | "pi" | "gemini" | "claude-agent-acp")
}

struct Row {
    parent: u32,
    group: u32,
    name: String,
    rss_kib: u64,
    cpu: f32,
}

#[derive(Default)]
struct Table {
    rows: HashMap<u32, Row>,
    children: HashMap<u32, Vec<u32>>,
    groups: HashMap<u32, Vec<u32>>,
}
impl Table {
    fn parse(output: &str) -> Result<Self> {
        let mut table = Self::default();
        for line in output.lines() {
            let mut rest = line;
            let mut field = || -> Result<&str> {
                let (value, tail) = rest
                    .trim_start()
                    .split_once(char::is_whitespace)
                    .context("Incomplete process row")?;
                rest = tail;
                Ok(value)
            };
            let pid = field()?.parse()?;
            let parent = field()?.parse()?;
            let group = field()?.parse()?;
            let rss_kib = field()?.parse()?;
            let cpu = field()?.parse()?;
            let name = Path::new(rest.trim_start())
                .file_name()
                .context("Missing process name")?
                .to_string_lossy()
                .into_owned();
            table.rows.insert(
                pid,
                Row {
                    parent,
                    group,
                    name,
                    rss_kib,
                    cpu,
                },
            );
            table.children.entry(parent).or_default().push(pid);
            table.groups.entry(group).or_default().push(pid);
        }
        Ok(table)
    }

    fn tree(&self, root: u32, kind: Kind) -> Vec<Process> {
        let mut rows = Vec::new();
        let Some(first) = self.rows.get(&root) else {
            return rows;
        };
        let mut stack = Vec::new();
        // A shell can exit first. Retain reparented members of the dedicated
        // group as well as descendants that created their own process group.
        if first.group == root {
            for &pid in self.groups[&root].iter().rev() {
                let parent = self.rows[&pid].parent;
                if self.rows.get(&parent).is_none_or(|p| p.group != root) {
                    stack.push((pid, Some(root)));
                }
            }
        }
        stack.push((root, None));
        let mut seen = HashSet::new();
        while let Some((pid, parent)) = stack.pop() {
            if !seen.insert(pid) {
                continue;
            }
            let row = &self.rows[&pid];
            rows.push(Process {
                pid,
                parent,
                observed_parent: row.parent,
                kind,
                name: row.name.clone(),
                rss_kib: row.rss_kib,
                cpu: row.cpu,
                ports: vec![],
                stop: None,
                tree: None,
                count: 1,
                identity: None,
            });
            if let Some(children) = self.children.get(&pid) {
                stack.extend(children.iter().rev().map(|&child| (child, Some(pid))));
            }
        }
        rows
    }

    // Shape and names can rule a tree out cheaply. The release check
    // still binds every candidate to its actual binary and process identity.
    fn release_tree(&self, pid: u32, helpers: bool) -> Option<Vec<Process>> {
        let tree = self.tree(pid, Kind::Agent);
        tree.first()?;
        tree.iter()
            .skip(1)
            .all(|p| {
                p.observed_parent == pid
                    && (p.name == RELAY_NAME
                        || (helpers
                            && matches!(p.name.as_str(), "node_repl" | "codex-code-mode-host")))
            })
            .then_some(tree)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inventory_counts_each_owned_pid_once_and_excludes_siblings() {
        let table = Table::parse(
            "10 1 10 10 1.0 /cala-core
            11 10 11 20 2.0 /agent-wrapper
            12 11 11 30 3.0 /codex
            13 10 13 40 0.0 /zsh
            14 1 13 50 0.0 /detached
            15 10 10 60 0.0 /ps
            16 1 16 70 0.0 /codex
            17 10 10 80 0.0 /claude",
        )
        .unwrap();
        let registry = Processes::default();
        let _agent = registry.register("task", Kind::Agent, 11);
        let _pty = registry.register("", Kind::Terminal, 13);
        let rows = registry.inventory(&table, 10);
        assert_eq!(
            rows.iter().map(|r| (r.pid, r.group)).collect::<Vec<_>>(),
            [
                (10, "cala"),
                (11, "agent"),
                (12, "agent"),
                (13, "terminal"),
                (14, "terminal"),
                (17, "agent")
            ]
        );
        assert_eq!(rows[1].owner.as_deref(), Some("task"));
        assert_eq!(rows[2].owner, rows[1].owner);
        assert_eq!(rows[3].owner.as_deref(), Some(""));
        assert!(rows.iter().all(|r| r.stop.is_none()));
    }

    #[test]
    fn groups_and_descendants_are_distinct_from_other_sessions() {
        let table = Table::parse(
            "10 1 10 70 0.1 /bin/codex
            11 10 11 20 1.0 /an app/cala-mcp
            12 11 12 30 0.0 /bin/sh
            13 12 13 40 132.8 /bin/node
            15 14 10 90 0.0 /bin/child
            14 1 10 10 0.0 /bin/detached
            20 1 20 1 0.2 /bin/codex
            21 20 20 1 0.1 /test/cala-mcp",
        )
        .unwrap();
        let tree = table.tree(10, Kind::Agent);
        assert_eq!(
            tree.iter().map(|p| (p.pid, p.parent)).collect::<Vec<_>>(),
            [
                (10, None),
                (11, Some(10)),
                (12, Some(11)),
                (13, Some(12)),
                (14, Some(10)),
                (15, Some(14))
            ]
        );
        assert_eq!(tree[1].name, "cala-mcp");
        assert_eq!(tree[3].cpu, 132.8);
        assert!(table.release_tree(10, false).is_none());
        assert!(table.release_tree(20, false).is_some());
        assert!(table.release_tree(999, false).is_none());
        assert!(Table::parse("10 1 10 4 0.0 app\n11 10").is_err());
    }

    #[test]
    fn only_direct_assistants_qualify_for_identity_checks() {
        let idle = Table::parse(
            "10 1 10 1 0.0 codex\n11 10 10 1 0.0 node_repl\n12 10 10 1 0.0 codex-code-mode-host",
        )
        .unwrap();
        assert!(idle.release_tree(10, false).is_none());
        assert!(idle.release_tree(10, true).is_some());
        for extra in [
            "12 11 12 1 0.0 node",
            "12 1 10 1 0.0 dev server",
            "12 10 12 1 0.0 cala-core",
        ] {
            let table = Table::parse(&format!(
                "10 1 10 1 0.0 agent\n11 10 11 1 0.0 cala-mcp\n{extra}"
            ))
            .unwrap();
            assert!(table.release_tree(10, true).is_none());
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn simultaneous_expirations_share_a_fresh_scan_and_drop_unregisters() {
        let registry = Processes::default();
        let pid = std::process::id();
        let guard = registry.register("A", Kind::Agent, pid);
        let old = registry.read(Instant::now(), false).await.unwrap();
        let scans =
            futures_util::future::join_all((0..64).map(|_| registry.read(Instant::now(), true)))
                .await;
        let new = scans[0].as_ref().unwrap();
        assert!(!Arc::ptr_eq(&old, new));
        assert!(scans
            .iter()
            .all(|scan| Arc::ptr_eq(new, scan.as_ref().unwrap())));
        assert_eq!(registry.list("A").await.unwrap()[0].pid, pid);
        assert!(registry.list("B").await.unwrap().is_empty());
        drop(guard);
        assert!(registry.list("A").await.unwrap().is_empty());
        let _new = registry.register("A", Kind::Agent, pid);
        assert_eq!(registry.list("A").await.unwrap()[0].pid, pid);
        assert!(!Arc::ptr_eq(
            new,
            &registry.snapshot.lock().await.as_ref().unwrap().1
        ));
    }
}
