//! Listening TCP sockets for registered children only. Never infer ownership from a port.
use super::Process;
use std::collections::HashMap;

pub(super) async fn attach(rows: &mut [Process]) {
    let pids: Vec<_> = rows
        .iter()
        .filter(|r| r.stop.is_some())
        .map(|r| r.pid)
        .collect();
    let mut ports = collect(pids).await;
    for row in rows {
        row.ports = ports.remove(&row.pid).unwrap_or_default();
    }
}

pub(super) async fn collect(pids: Vec<u32>) -> HashMap<u32, Vec<u16>> {
    if pids.is_empty() {
        return HashMap::new();
    }
    let mut ports = listeners(pids).await;
    for values in ports.values_mut() {
        values.sort_unstable();
        values.dedup();
    }
    ports
}

#[cfg(target_os = "macos")]
async fn listeners(pids: Vec<u32>) -> HashMap<u32, Vec<u16>> {
    let mut ports = HashMap::<u32, Vec<u16>>::new();
    let filter = pids
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let scan = tokio::process::Command::new("/usr/sbin/lsof")
        .args(["-nP", "-a", "-p", &filter, "-iTCP", "-sTCP:LISTEN", "-Fpn"])
        .kill_on_drop(true)
        .output();
    let Ok(Ok(output)) = tokio::time::timeout(std::time::Duration::from_secs(1), scan).await else {
        return ports;
    };
    let mut pid = None;
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        if let Some(value) = line.strip_prefix('p') {
            pid = value.parse().ok();
        } else if let Some((id, port)) = pid.zip(
            line.strip_prefix('n')
                .and_then(|s| s.rsplit_once(':'))
                .filter(|(ip, _)| matches!(*ip, "*" | "127.0.0.1" | "[::1]" | "0.0.0.0" | "[::]"))
                .and_then(|(_, p)| p.parse().ok()),
        ) {
            ports.entry(id).or_default().push(port);
        }
    }
    ports
}

#[cfg(target_os = "linux")]
async fn listeners(pids: Vec<u32>) -> HashMap<u32, Vec<u16>> {
    tokio::task::spawn_blocking(move || {
        let mut sockets = HashMap::<String, u16>::new();
        for path in ["/proc/net/tcp", "/proc/net/tcp6"] {
            let Ok(data) = std::fs::read_to_string(path) else {
                continue;
            };
            for line in data.lines().skip(1) {
                let row: Vec<_> = line.split_whitespace().take(10).collect();
                if row.len() == 10 && row[3] == "0A" {
                    if let Some(port) = row[1]
                        .split_once(':')
                        .filter(|(ip, _)| {
                            matches!(
                                *ip,
                                "00000000"
                                    | "0100007F"
                                    | "00000000000000000000000000000000"
                                    | "00000000000000000000000001000000"
                            )
                        })
                        .and_then(|(_, p)| u16::from_str_radix(p, 16).ok())
                    {
                        sockets.insert(format!("socket:[{}]", row[9]), port);
                    }
                }
            }
        }
        let mut ports = HashMap::<u32, Vec<u16>>::new();
        for pid in pids {
            let Ok(fds) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
                continue;
            };
            for fd in fds.flatten() {
                let Ok(file) = std::fs::read_link(fd.path()) else {
                    continue;
                };
                if let Some(&port) = file.to_str().and_then(|path| sockets.get(path)) {
                    ports.entry(pid).or_default().push(port);
                }
            }
        }
        ports
    })
    .await
    .unwrap_or_default()
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
async fn listeners(_: Vec<u32>) -> HashMap<u32, Vec<u16>> {
    HashMap::new()
}
