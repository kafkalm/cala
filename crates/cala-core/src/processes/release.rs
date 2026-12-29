//! Evidence for a graceful EOF, never permission to signal a child.
use super::*;

pub(crate) struct Waiting<'a>(&'a Processes, &'a str);
impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.closing.lock().unwrap().remove(self.1);
    }
}

impl Processes {
    pub(crate) fn waiting<'a>(&'a self, task: &'a str) -> Waiting<'a> {
        self.closing.lock().unwrap().insert(task.to_owned());
        Waiting(self, task)
    }
    pub(crate) fn check_closing(&self, task: &str) -> Result<()> {
        ensure!(
            !self.closing.lock().unwrap().contains(task),
            "Session is still closing. Retry after it exits"
        );
        Ok(())
    }

    pub(crate) async fn release_check(
        &self,
        pid: u32,
        unused_codex_tools: bool,
    ) -> Option<Vec<(u32, u64)>> {
        let table = self.read(Instant::now(), true).await.ok()?;
        let tree = table.release_tree(pid, unused_codex_tools)?;
        let born = self.roots.lock().unwrap().get(&pid)?.3?;
        if identity::inspect(pid)?.born != born {
            return None;
        }
        let mut children = vec![];
        let mut helpers = vec![];
        for row in tree.iter().skip(1) {
            let id = identity::inspect(row.pid)?;
            if id.parent != pid {
                return None;
            }
            if row.name == RELAY_NAME {
                if !relay(row.pid) {
                    return None;
                }
            } else {
                if !codex_helper(pid, row.pid) {
                    return None;
                }
                helpers.push(row.pid);
            }
            children.push((row.pid, id.born));
        }
        if !helpers.is_empty() && !unbound(&helpers).await {
            return None;
        }
        if children.iter().any(|&(child, start)| {
            identity::inspect(child).is_none_or(|i| i.parent != pid || i.born != start)
        }) {
            return None;
        }
        Some(children)
    }

    pub(crate) async fn wait_children(&self, children: Vec<(u32, u64)>) {
        let mut delay = Duration::from_millis(50);
        while children
            .iter()
            .any(|&(pid, born)| identity::inspect(pid).is_some_and(|i| i.born == born))
        {
            tokio::time::sleep(delay).await;
            delay = (delay * 2).min(Duration::from_secs(5));
        }
    }
}

#[cfg(target_os = "macos")]
fn executable(pid: u32) -> Option<std::path::PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let mut buf = [0u8; 4096];
    // SAFETY: proc_pidpath writes at most the supplied capacity.
    let n = unsafe { libc::proc_pidpath(pid as i32, buf.as_mut_ptr().cast(), buf.len() as u32) };
    (n > 0).then(|| Path::new(std::ffi::OsStr::from_bytes(&buf[..n as usize])).to_owned())
}
#[cfg(target_os = "linux")]
fn executable(pid: u32) -> Option<std::path::PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/exe")).ok()
}
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn relay(pid: u32) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Some(actual) = executable(pid).and_then(|p| p.metadata().ok()) else {
        return false;
    };
    std::env::current_exe()
        .and_then(|p| p.metadata())
        .is_ok_and(|own| (own.dev(), own.ino()) == (actual.dev(), actual.ino()))
}
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn relay(_: u32) -> bool {
    false
}

#[cfg(target_os = "macos")]
fn codex_helper(pid: u32, child: u32) -> bool {
    let (Some(root), Some(binary)) = (executable(pid), executable(child)) else {
        return false;
    };
    if !root.ends_with("vendor/aarch64-apple-darwin/bin/codex") {
        return false;
    }
    let Some(package) = root.ancestors().nth(4) else {
        return false;
    };
    let version = std::fs::read(package.join("package.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
    version.is_some_and(|p| p["name"] == "@openai/codex" && p["version"] == "0.177.4-darwin-arm64")
        && (binary == root.with_file_name("codex-code-mode-host")
            || binary
                == Path::new("/Applications/ChatGPT.app/Contents/Resources/cua_node/bin/node_repl"))
}

#[cfg(target_os = "macos")]
async fn unbound(helpers: &[u32]) -> bool {
    // A successful, unfiltered inventory must account for every PID.
    // An empty result of a LISTEN-only query is ambiguous on macOS.
    let ids = helpers
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let scan = Command::new("/usr/sbin/lsof")
        .args(["-nP", "-p", &ids, "-FptT"])
        .kill_on_drop(true)
        .output();
    let Ok(Ok(out)) = tokio::time::timeout(Duration::from_secs(2), scan).await else {
        return false;
    };
    let data = String::from_utf8_lossy(&out.stdout);
    out.status.success()
        && !data
            .lines()
            .any(|s| matches!(s, "tIPv4" | "tIPv6" | "TST=LISTEN"))
        && helpers.iter().all(|id| {
            data.lines()
                .any(|s| s.strip_prefix('p').and_then(|v| v.parse::<u32>().ok()) == Some(*id))
        })
}
#[cfg(not(target_os = "macos"))]
fn codex_helper(_: u32, _: u32) -> bool {
    false
}
#[cfg(not(target_os = "macos"))]
async fn unbound(_: &[u32]) -> bool {
    false
}
