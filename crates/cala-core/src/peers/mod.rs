mod network;
mod route;
pub(crate) mod stream;
use anyhow::{ensure, Context, Result};
use axum::{
    body::Bytes,
    http::{Method, StatusCode},
};
use network::Network;
use reqwest::Client;
use route::{Lease, Path, State};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::watch;
use url::Url;

pub(crate) const PROTOCOL_VERSION: &str = "2";

#[derive(Deserialize, Serialize)]
struct Profile {
    host_id: String,
    name: String,
    local_url: Url,
    remote_url: Option<Url>,
    device_id: String,
    token: String,
    trusted_network: Option<String>,
}
impl Profile {
    fn trusts(&self, network: &Network) -> bool {
        network::loopback(&self.local_url)
            || self.trusted_network.is_some() && self.trusted_network == network.fingerprint
    }
    fn url(&self, path: Path) -> Option<&Url> {
        match path {
            Path::Lan => Some(&self.local_url),
            Path::Tunnel => self.remote_url.as_ref(),
        }
    }
}

pub(crate) struct Peers {
    client: Client,
    db: Mutex<Connection>,
    entries: Mutex<HashMap<String, Arc<Peer>>>,
    network: watch::Receiver<Network>,
    pairing: tokio::sync::Mutex<()>,
}

pub(crate) struct Peer {
    profile: Arc<Profile>,
    state: watch::Receiver<State>,
    pub(crate) refresh: Arc<tokio::sync::Mutex<()>>,
    failures: watch::Sender<u64>,
    network: watch::Receiver<Network>,
}

#[derive(Deserialize)]
pub(crate) struct Invitation {
    version: u32,
    pub host_id: String,
    local_url: String,
    remote_url: Option<String>,
    code: String,
}

fn origin(text: &str, remote: bool) -> Result<Url> {
    let url = Url::parse(text)?;
    ensure!(
        url.has_host()
            && (url.scheme() == "https" || !remote && url.scheme() == "http")
            && url.username().is_empty()
            && url.password().is_none()
            && url.path() == "/"
            && url.query().is_none()
            && url.fragment().is_none(),
        "Invalid host origin"
    );
    Ok(url)
}

impl Peers {
    pub fn open(data: &std::path::Path) -> Result<Self> {
        let dir = data.join("peers");
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(&dir)?;
        let db = Connection::open(dir.join("directory.sqlite"))?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS peers(id TEXT PRIMARY KEY, profile TEXT NOT NULL,snapshot TEXT,updated_at INTEGER)")?;
        let profiles = {
            let mut q = db.prepare("SELECT profile FROM peers")?;
            let rows = q.query_map([], |r| r.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let peers = Self {
            client: Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .retry(reqwest::retry::never())
                .read_timeout(Duration::from_secs(50))
                .connect_timeout(Duration::from_secs(3))
                .build()?,
            db: Mutex::new(db),
            network: network::monitor(),
            entries: Mutex::default(),
            pairing: Default::default(),
        };
        for profile in profiles {
            peers.attach(serde_json::from_str(&profile)?);
        }
        Ok(peers)
    }
    fn attach(&self, profile: Profile) -> Arc<Peer> {
        let profile = Arc::new(profile);
        let (state, rx) = watch::channel(State::Probing);
        let (failures, frx) = watch::channel(0);
        tokio::spawn(route::supervise(
            self.client.clone(),
            profile.clone(),
            self.network.clone(),
            state,
            frx,
        ));
        let peer = Arc::new(Peer {
            profile,
            state: rx,
            refresh: Default::default(),
            failures,
            network: self.network.clone(),
        });
        self.entries
            .lock()
            .unwrap()
            .insert(peer.profile.host_id.clone(), peer.clone());
        peer
    }
    pub async fn pair(&self, qr: Invitation, name: String, device_name: String) -> Result<Value> {
        ensure!(
            qr.version == 1 && !qr.host_id.is_empty() && !qr.code.is_empty(),
            "Invalid pairing invite"
        );
        ensure!(
            !name.trim().is_empty()
                && name.len() <= 128
                && !device_name.trim().is_empty()
                && device_name.len() <= 128,
            "Invalid device name"
        );
        let _guard = self.pairing.lock().await;
        let local = origin(&qr.local_url, false)?;
        let remote = qr
            .remote_url
            .as_deref()
            .map(|v| origin(v, true))
            .transpose()?;
        let network = self.network.borrow().clone();
        // Scanning a physical invite on its LAN enrolls that LAN. If enrolling
        // through a tunnel, do not accidentally remember the current hotel network.
        let direct = (network.fingerprint.is_some() || network::loopback(&local))
            && route::identity(&self.client, &local, &qr.host_id).await;
        let base = if direct {
            &local
        } else {
            let url = remote
                .as_ref()
                .context("Cannot identify trusted LAN; configure a Tunnel")?;
            ensure!(
                route::identity(&self.client, url, &qr.host_id).await,
                "Tunnel host identity mismatch or unavailable"
            );
            url
        };
        ensure!(
            !direct || self.network.borrow().generation == network.generation,
            "Network changed during pairing"
        );
        let claim = self
            .client
            .post(base.join("/v1/pairing/claim")?)
            .timeout(Duration::from_secs(8))
            .json(&json!({"code":qr.code,"device_name":device_name}))
            .send()
            .await?
            .error_for_status()?;
        #[derive(Deserialize)]
        struct Claimed {
            token: String,
            device_id: String,
        }
        let credentials = claim.json::<Claimed>().await?;
        let profile = Profile {
            host_id: qr.host_id,
            name,
            local_url: local,
            remote_url: remote,
            device_id: credentials.device_id,
            token: credentials.token,
            trusted_network: if direct { network.fingerprint } else { None },
        };
        self.db.lock().unwrap().execute("INSERT INTO peers(id,profile) VALUES(?,?) ON CONFLICT(id) DO UPDATE SET profile=excluded.profile",
            params![profile.host_id,serde_json::to_string(&profile)?])?;
        Ok(self.attach(profile).info())
    }
    pub fn get(&self, id: &str) -> Option<Arc<Peer>> {
        self.entries.lock().unwrap().get(id).cloned()
    }
    pub fn all(&self) -> Vec<Arc<Peer>> {
        self.entries.lock().unwrap().values().cloned().collect()
    }
    pub async fn remove(&self, id: &str) -> Result<bool> {
        let _guard = self.pairing.lock().await;
        self.db
            .lock()
            .unwrap()
            .execute("DELETE FROM peers WHERE id=?", [id])?;
        Ok(self.entries.lock().unwrap().remove(id).is_some())
    }
    pub async fn forward(
        &self,
        peer: &Peer,
        method: Method,
        route: &str,
        body: Bytes,
        key: Option<&str>,
    ) -> Result<(StatusCode, Bytes, axum::http::HeaderValue), Failure> {
        let mut previous = None;
        loop {
            let lease = peer.lease(previous).await?;
            let mut req = peer.request(&self.client, lease, method.clone(), route)?;
            if method != Method::GET {
                req = req.timeout(Duration::from_secs(50));
            }
            if let Some(key) = key {
                req = req.header("idempotency-key", key);
            }
            if method != Method::GET {
                req = req
                    .header("content-type", "application/json")
                    .body(body.clone());
            }
            let response = async {
                // A progressing download may take minutes through a cellular tunnel.
                let response = tokio::time::timeout(
                    Duration::from_secs(
                        if method == Method::GET && route != "/v1/providers/usage" {
                            8
                        } else {
                            50
                        },
                    ),
                    req.send(),
                )
                .await??;
                let status = response.status();
                let gateway_error = gateway_failure(&response);
                let mime = response
                    .headers()
                    .get("content-type")
                    .cloned()
                    .unwrap_or_else(|| {
                        axum::http::HeaderValue::from_static("application/octet-stream")
                    });
                Ok::<_, anyhow::Error>((status, response.bytes().await?, mime, gateway_error))
            }
            .await;
            match response {
                Ok((status, bytes, mime, false)) => {
                    if status == StatusCode::UNAUTHORIZED {
                        peer.invalidate(lease);
                    }
                    return Ok((status, bytes, mime));
                }
                _ => {
                    peer.invalidate(lease);
                    if method != Method::GET {
                        return Err(Failure::Unknown);
                    }
                    if previous.is_some() {
                        return Err(Failure::Offline);
                    }
                    previous = Some(lease.sequence);
                }
            }
        }
    }
    pub async fn snapshot(&self, peer: &Peer) -> Result<Value> {
        let id = &peer.profile.host_id;
        let result = self
            .forward(peer, Method::GET, "/v1/snapshot", Bytes::new(), None)
            .await;
        let db = self.db.lock().unwrap();
        let fresh = match result {
            Ok((StatusCode::OK, bytes, _)) => Some(serde_json::from_slice::<Value>(&bytes)?),
            _ => None,
        };
        if let Some(value) = &fresh {
            db.execute(
                "UPDATE peers SET snapshot=?,updated_at=unixepoch() WHERE id=?",
                params![value.to_string(), id],
            )?;
        }
        drop(db);
        self.cached_snapshot(peer, fresh.is_none())
    }
    pub fn cached_snapshot(&self, peer: &Peer, stale: bool) -> Result<Value> {
        let (cached, updated): (Option<String>, Option<i64>) = self.db.lock().unwrap().query_row(
            "SELECT snapshot,updated_at FROM peers WHERE id=?",
            [&peer.profile.host_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let mut snapshot = cached
            .map(|s| serde_json::from_str::<Value>(&s))
            .transpose()?;
        let info = peer.info();
        if let Some(board) = snapshot.as_mut() {
            let device = json!({"host_id":info["host_id"],"name":info["name"],"state":info["state"],"device_type":board["device"]["device_type"]});
            board["device"] = device.clone();
            if let Some(topics) = board["topics"].as_array_mut() {
                for topic in topics {
                    topic["device"] = device.clone();
                }
            }
        }
        Ok(json!({"peer":info,"snapshot":snapshot,"stale":stale,"updated_at":updated}))
    }
}

fn gateway_failure(response: &reqwest::Response) -> bool {
    let status = response.status().as_u16();
    matches!(status, 521..=526 | 530)
        || matches!(status, 502..=504)
            && !response
                .headers()
                .get("content-type")
                .is_some_and(|v| v.as_bytes().starts_with(b"application/json"))
}

pub enum Failure {
    Offline,
    Unauthorized,
    Unknown,
}
impl Peer {
    fn invalidate(&self, lease: Lease) {
        self.failures.send_if_modified(|last| {
            if *last >= lease.sequence {
                return false;
            }
            *last = lease.sequence;
            true
        });
    }

    fn request(
        &self,
        client: &Client,
        lease: Lease,
        method: Method,
        route: &str,
    ) -> Result<reqwest::RequestBuilder, Failure> {
        let base = self.profile.url(lease.path).ok_or(Failure::Offline)?;
        let url = base.join(route).map_err(|_| Failure::Offline)?;
        Ok(client.request(method, url).bearer_auth(&self.profile.token))
    }
    pub fn info(&self) -> Value {
        let (state, path) = match *self.state.borrow() {
            State::Offline => ("offline", None),
            State::Unauthorized => ("unauthorized", None),
            State::Probing => ("connecting", None),
            State::Online(l) => ("online", Some(l.path)),
        };
        json!({"host_id":self.profile.host_id,"name":self.profile.name,"state":state,"path":path,"device_id":self.profile.device_id})
    }
    async fn lease(&self, previous: Option<u64>) -> Result<Lease, Failure> {
        let mut rx = self.state.clone();
        tokio::time::timeout(Duration::from_secs(6), async {
            loop {
                let current = *rx.borrow_and_update();
                match current {
                    State::Online(l)
                        if Some(l.sequence) != previous
                            && l.sequence > *self.failures.borrow()
                            && (l.path == Path::Tunnel
                                || l.network == self.network.borrow().generation) =>
                    {
                        return Ok(l)
                    }
                    State::Offline => return Err(Failure::Offline),
                    State::Unauthorized => return Err(Failure::Unauthorized),
                    _ => {}
                }
                rx.changed().await.map_err(|_| Failure::Offline)?;
            }
        })
        .await
        .unwrap_or(Err(Failure::Offline))
    }
}
