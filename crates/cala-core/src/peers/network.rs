//! Trust a LAN only when the default gateway's link-layer identity matches
//! the network where the operator paired. IP/subnet alone is not an identity.
use std::{net::IpAddr, time::Duration};
use tokio::{sync::watch, time::Instant};

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Network {
    pub fingerprint: Option<String>,
    pub generation: u64,
}

#[cfg(target_os = "macos")]
fn gateway() -> Option<(String, String)> {
    use std::process::Command;
    let route = Command::new("/sbin/route")
        .args(["-n", "get", "default"])
        .output()
        .ok()?;
    let route = std::str::from_utf8(&route.stdout).ok()?;
    let field = |key: &str| {
        route
            .lines()
            .find_map(|line| line.trim().strip_prefix(key))
            .map(str::trim)
    };
    let interface = field("interface:")?.to_owned();
    let ip = field("gateway:")?.parse::<std::net::Ipv4Addr>().ok()?;
    let arp = Command::new("/usr/sbin/arp")
        .args(["-n", &ip.to_string()])
        .output()
        .ok()?;
    let line = std::str::from_utf8(&arp.stdout).ok()?;
    let (_, address) = line.split_once(" at ")?;
    Some((interface, address.split_whitespace().next()?.to_owned()))
}

#[cfg(target_os = "linux")]
fn gateway() -> Option<(String, String)> {
    let routes = std::fs::read_to_string("/proc/net/route").ok()?;
    let (interface, gateway, _) = routes
        .lines()
        .skip(1)
        .filter_map(|line| {
            let cols: Vec<_> = line.split_whitespace().collect();
            if cols.get(1)? != &"00000000" {
                return None;
            }
            let flags = u32::from_str_radix(cols.get(3)?, 16).ok()?;
            if flags & 3 != 3 {
                return None;
            }
            let addr = u32::from_str_radix(cols.get(2)?, 16).ok()?;
            Some((
                cols[0],
                std::net::Ipv4Addr::from(addr.to_le_bytes()),
                cols.get(6)?.parse::<u32>().ok()?,
            ))
        })
        .min_by_key(|entry| entry.2)?;
    let arp = std::fs::read_to_string("/proc/net/arp").ok()?;
    let ip = gateway.to_string();
    arp.lines().skip(1).find_map(|line| {
        let cols: Vec<_> = line.split_whitespace().collect();
        (cols.first() == Some(&ip.as_str())
            && cols.get(5) == Some(&interface)
            && *cols.get(2)? != "0x0")
            .then(|| (interface.to_owned(), cols[3].to_owned()))
    })
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn gateway() -> Option<(String, String)> {
    None
}

fn sample() -> Option<String> {
    use sha2::{Digest, Sha256};
    let (interface, mac) = gateway()?;
    let bytes: Vec<_> = mac
        .split(':')
        .map(|s| u8::from_str_radix(s, 16))
        .collect::<Result<_, _>>()
        .ok()?;
    if bytes.len() != 6 || bytes.iter().all(|b| *b == 0) {
        return None;
    }
    let mut hash = Sha256::new();
    hash.update(interface.as_bytes());
    hash.update(bytes);
    Some(format!("{:x}", hash.finalize()))
}

pub(super) fn monitor() -> watch::Receiver<Network> {
    let (tx, rx) = watch::channel(Network {
        fingerprint: sample(),
        generation: 0,
    });
    tokio::spawn(async move {
        let mut last = std::time::SystemTime::now();
        loop {
            tokio::select! {_ = tx.closed()=>return, _=tokio::time::sleep_until(Instant::now()+Duration::from_secs(2))=>{}}
            let fingerprint = tokio::task::spawn_blocking(sample)
                .await
                .unwrap_or_default();
            let woke = last
                .elapsed()
                .map_or(true, |gap| gap > Duration::from_secs(8));
            last = std::time::SystemTime::now();
            tx.send_if_modified(|n| {
                if n.fingerprint == fingerprint && !woke {
                    return false;
                }
                n.fingerprint = fingerprint;
                n.generation += 1;
                true
            });
        }
    });
    rx
}

pub(crate) fn loopback(url: &reqwest::Url) -> bool {
    url.host_str()
        .and_then(|s| s.trim_matches(['[', ']']).parse::<IpAddr>().ok())
        .is_some_and(|ip| ip.is_loopback())
}
