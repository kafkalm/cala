use crate::{peers, relay};
use anyhow::{bail, Context, Result};
use std::{
    collections::HashMap,
    io::Write,
    net::SocketAddr,
    path::Path,
    sync::{Arc, Mutex, OnceLock},
};
use tokio::task::JoinHandle;

pub(crate) struct Remote {
    pub pair_urls: Vec<String>,
    pub https: Mutex<Option<String>>,
    pub identity: OnceLock<Arc<relay::Identity>>,
    pub addr: OnceLock<SocketAddr>,
    relay: Mutex<Relay>,
}

#[derive(Default)]
struct Relay {
    host: Option<Arc<relay::Host>>,
    task: Option<JoinHandle<()>>,
}

fn contents(dir: &Path) -> Result<String> {
    match std::fs::read_to_string(dir.join("remote.env")) {
        Ok(data) => Ok(data),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e).context("Read remote.env"),
    }
}

// Only replace the settings for the selected route. Keep Pair and any comments intact.
pub(crate) fn write(dir: &Path, settings: &[(&str, Option<&str>)]) -> Result<()> {
    let previous = contents(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    for line in previous.lines() {
        if let Some((name, _)) = line.split_once('=') {
            if settings.iter().any(|(key, _)| name.trim() == *key) {
                continue;
            }
        }
        writeln!(file, "{line}")?;
    }
    for (key, value) in settings {
        if let Some(value) = value {
            anyhow::ensure!(!value.contains(['\r', '\n']), "Invalid setting");
            writeln!(file, "{key}={value}")?;
        }
    }
    file.as_file().sync_all()?;
    file.persist(dir.join("remote.env"))?;
    Ok(())
}

impl Remote {
    pub fn load(dir: &Path) -> Result<Self> {
        let contents = contents(dir)?;
        let file: HashMap<_, _> = contents
            .lines()
            .map(str::trim)
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| line.split_once('='))
            .map(|(key, value)| (key.trim(), value.trim()))
            .collect();
        let get = |name: &str| {
            std::env::var(name)
                .ok()
                .or_else(|| file.get(name).map(|v| v.to_string()))
        };

        // An explicit empty value selects invitation links only.
        let pair_urls = get("CALA_PAIR_URL")
            .as_deref()
            .unwrap_or(include_str!("../../../assets/shared/pair-urls.txt"))
            .lines()
            .map(|url| url.trim().trim_end_matches('/'))
            .filter(|url| !url.is_empty())
            .map(str::to_owned)
            .collect();
        let https = get("CALA_REMOTE_URL")
            .filter(|s| !s.is_empty())
            .map(|url| peers::origin(&url, true).context("Invalid CALA_REMOTE_URL"))
            .transpose()?
            .map(|url| url.origin().ascii_serialization());
        let identity = OnceLock::new();
        let relay = match (get("CALA_RELAY_URL"), get("CALA_RELAY_HOST_KEY")) {
            (None, None) => match file.get("CALA_CLOUD_HOST") {
                Some(data) => {
                    let binding =
                        serde_json::from_str(data).context("Invalid Cala Cloud binding")?;
                    let tls = relay::Identity::load(dir)?;
                    identity.set(tls.clone()).ok();
                    Some(relay::Host::hosted(tls, Arc::new(binding))?)
                }
                None => None,
            },
            (Some(url), Some(key)) => {
                let origin = peers::origin(&url, false).context("Invalid CALA_RELAY_URL")?;
                let tls = relay::Identity::load(dir)?;
                identity.set(tls.clone()).ok();
                Some(relay::Host::new(tls, origin, key)?)
            }
            _ => bail!("Set CALA_RELAY_URL and CALA_RELAY_HOST_KEY together"),
        };
        if relay.is_none() && dir.join("relay-identity.json").exists() {
            identity.set(relay::Identity::load(dir)?).ok();
        }
        Ok(Self {
            pair_urls,
            https: Mutex::new(https),
            identity,
            addr: OnceLock::new(),
            relay: Mutex::new(Relay {
                host: relay,
                task: None,
            }),
        })
    }

    pub fn start(&self, addr: SocketAddr) {
        self.addr.set(addr).expect("first listener");
        let mut relay = self.relay.lock().unwrap();
        relay.task = relay.host.clone().map(|host| host.start(addr, None));
    }

    pub fn relay(&self) -> Option<Arc<relay::Host>> {
        self.relay.lock().unwrap().host.clone()
    }

    pub fn set_relay(&self, next: Option<(Arc<relay::Host>, relay::Control)>) {
        let mut relay = self.relay.lock().unwrap();
        if let Some(task) = relay.task.take() {
            task.abort();
        }
        *relay = match next {
            Some((host, socket)) => {
                let task = host.clone().start(*self.addr.get().unwrap(), Some(socket));
                Relay {
                    host: Some(host),
                    task: Some(task),
                }
            }
            None => Relay::default(),
        };
    }
}
