mod network;
pub(crate) use network::loopback as is_loopback;
mod release;
mod route;
mod ssh;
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
    local_url: Option<Url>,
    ssh_target: Option<String>,
    #[serde(skip)]
    ssh: Option<ssh::Tunnel>,
    remote_url: Option<Url>,
    device_id: String,
    token: String,
    trusted_network: Option<String>,
    relay: Option<crate::relay::Offer>,
    #[serde(skip)]
    protected: Option<Protected>,
}
struct Protected {
    client: Client,
    lan: crate::relay::Channel,
    tunnel: Option<crate::relay::Channel>,
    relay: crate::relay::Channel,
}
fn http_client() -> reqwest::ClientBuilder {
    Client::builder()
        .tls_backend_native()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .read_timeout(Duration::from_secs(50))
        .connect_timeout(crate::relay::HANDSHAKE_TIMEOUT)
}
impl Profile {
    fn prepare(&mut self) -> Result<()> {
        self.ssh = self
            .ssh_target
            .as_deref()
            .map(ssh::Tunnel::start)
            .transpose()?;
        if let Some(offer) = &self.relay {
            offer.validate()?;
            let cert = reqwest::Certificate::from_der(&base64::decode(&offer.certificate)?)?;
            let direct = |url: Url| crate::relay::Channel::start(url, "/v1/pairing/channel".into());
            self.protected = Some(Protected {
                client: http_client()
                    .tls_backend_rustls()
                    .tls_certs_only([cert])
                    .build()?,
                lan: direct(self.local_url.clone().context("Missing LAN endpoint")?)?,
                tunnel: self.remote_url.clone().map(direct).transpose()?,
                relay: crate::relay::Channel::start(
                    offer.origin.clone(),
                    format!("/dial/{}", offer.route),
                )?,
            });
        }
        Ok(())
    }
    fn client<'a>(&'a self, fallback: &'a Client) -> &'a Client {
        self.protected
            .as_ref()
            .map(|p| &p.client)
            .unwrap_or(fallback)
    }
    fn route_client<'a>(&'a self, fallback: &'a Client, path: Path) -> &'a Client {
        if path == Path::Ssh {
            return &self.ssh.as_ref().expect("active SSH route").client;
        }
        self.client(fallback)
    }
    fn trusts(&self, network: &Network) -> bool {
        self.local_url.as_ref().is_some_and(network::loopback)
            || self.trusted_network.is_some() && self.trusted_network == network.fingerprint
    }
    fn url(&self, path: Path) -> Option<&Url> {
        if path == Path::Ssh {
            return self.ssh.as_ref().map(|s| &s.url);
        }
        if let Some(p) = &self.protected {
            return match path {
                Path::Lan => Some(&p.lan.url),
                Path::Tunnel => p.tunnel.as_ref().map(|t| &t.url),
                Path::Relay => Some(&p.relay.url),
                Path::Ssh => unreachable!(),
            };
        }
        match path {
            Path::Relay | Path::Ssh => None,
            Path::Lan => self.local_url.as_ref(),
            Path::Tunnel => self.remote_url.as_ref(),
        }
    }
}

pub(crate) struct Peers {
    client: Client,
    db: Arc<Mutex<Connection>>,
    entries: Mutex<HashMap<String, Arc<Peer>>>,
    // Volatile next hops, never credentials or proof of access.
    pub(crate) via: Mutex<HashMap<String, Value>>,
    network: watch::Receiver<Network>,
    pairing: tokio::sync::Mutex<()>,
}

pub(crate) struct Peer {
    profile: Arc<Profile>,
    state: watch::Receiver<State>,
    // Only a revision already committed to the offline cache may be
    // offered to the peer. The guard serializes the request and its write.
    refresh: Arc<tokio::sync::Mutex<Option<String>>>,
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
    relay: Option<crate::relay::Offer>,
}

pub(crate) fn origin(text: &str, remote: bool) -> Result<Url> {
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
    pub fn open(data: &std::path::Path) -> Result<Arc<Self>> {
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
        let pending = release::load(&db)?;
        let profiles = {
            let mut q = db.prepare("SELECT profile FROM peers")?;
            let rows = q.query_map([], |r| r.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let peers = Arc::new(Self {
            client: http_client().build()?,
            db: Arc::new(Mutex::new(db)),
            network: network::monitor(),
            entries: Mutex::default(),
            via: Mutex::default(),
            pairing: Default::default(),
        });
        for profile in profiles {
            let mut profile: Profile = serde_json::from_str(&profile)?;
            profile.prepare()?;
            peers.attach(profile);
        }
        for release in pending {
            peers.deliver_release(release);
        }
        Ok(peers)
    }
    fn attach(self: &Arc<Self>, profile: Profile) -> Arc<Peer> {
        let profile = Arc::new(profile);
        let (state, rx) = watch::channel(State::Probing);
        let (failures, frx) = watch::channel(0);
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
        let directory = Arc::downgrade(self);
        let client = self.client.clone();
        let profile = peer.profile.clone();
        let network = self.network.clone();
        tokio::spawn(async move {
            if route::supervise(client, profile.clone(), network, state, frx).await
                == route::SupervisorExit::Closed
            {
                return;
            }
            while let Some(peers) = directory.upgrade() {
                match peers
                    .forget_revoked(&profile.host_id, &profile.device_id)
                    .await
                {
                    Ok(()) => return,
                    Err(error) => eprintln!("Failed to forget revoked grant: {error}"),
                }
                drop(peers);
                tokio::time::sleep(Duration::from_secs(30)).await;
            }
        });
        peer
    }
    pub async fn pair(
        self: &Arc<Self>,
        qr: Invitation,
        name: String,
        device_name: String,
        reverse: Option<&Value>,
        own: &str,
    ) -> Result<Value> {
        ensure!(
            ((qr.version == 1 && qr.relay.is_none()) || (qr.version == 2 && qr.relay.is_some()))
                && !qr.host_id.is_empty()
                && !qr.code.is_empty(),
            "Invalid pairing invite"
        );
        ensure!(
            !name.trim().is_empty()
                && name.len() <= 128
                && !device_name.trim().is_empty()
                && device_name.len() <= 128,
            "Invalid device name"
        );
        let _guard = self
            .pairing
            .try_lock()
            .context("Another pairing is in progress")?;
        let local = origin(&qr.local_url, false)?;
        let remote = qr
            .remote_url
            .as_deref()
            .map(|v| origin(v, true))
            .transpose()?;
        let ssh_target = self
            .get(&qr.host_id)
            .and_then(|p| p.profile.ssh_target.clone());
        let mut profile = Profile {
            host_id: qr.host_id,
            name,
            local_url: Some(local),
            ssh_target,
            ssh: None,
            remote_url: remote,
            relay: qr.relay,
            protected: None,
            device_id: String::new(),
            token: String::new(),
            trusted_network: None,
        };
        profile.prepare()?;
        let client = profile.client(&self.client);
        let network = self.network.borrow().clone();
        let mut selected = None;
        let mut remote_paths = [Path::Relay, Path::Tunnel];
        for attempt in 0..3 {
            let path = if attempt == 0 {
                Path::Lan
            } else {
                if attempt == 1 && route::region(&self.client, &profile).await == Some(Path::Tunnel)
                {
                    remote_paths.swap(0, 1);
                }
                remote_paths[attempt - 1]
            };
            if path == Path::Lan
                && profile.protected.is_none()
                && network.fingerprint.is_none()
                && !profile.local_url.as_ref().is_some_and(network::loopback)
            {
                continue;
            }
            if let Some(base) = profile.url(path) {
                if route::identity(client, base, &profile.host_id, path).await {
                    selected = Some((path, base));
                    break;
                }
            }
        }
        let (path, base) = selected.context("Cannot reach invited host on configured paths")?;
        let direct = path == Path::Lan;
        ensure!(
            !direct || self.network.borrow().generation == network.generation,
            "Network changed during pairing"
        );
        let claim = client
            .post(base.join("/v1/pairing/claim")?)
            .timeout(
                path.request_timeout(Duration::from_secs(if reverse.is_some() { 90 } else { 8 })),
            )
            .json(
                &json!({"code":qr.code,"device_name":device_name,"reverse":reverse,"host_id":own}),
            )
            .send()
            .await?;
        ensure!(
            claim.status() != reqwest::StatusCode::UNAUTHORIZED,
            "Invalid or expired pairing invite"
        );
        let claim = claim.error_for_status()?;
        #[derive(Deserialize)]
        struct Claimed {
            #[serde(default)]
            reverse_connected: bool,
            mesh_id: Option<String>,
            token: String,
            device_id: String,
        }
        let credentials = claim.json::<Claimed>().await?;
        profile.device_id = credentials.device_id;
        profile.token = credentials.token;
        profile.trusted_network = if direct { network.fingerprint } else { None };
        self.save_pairing(&profile)?;
        let relay_ready = if profile.relay.is_some() {
            Some(route::relay_ready(&self.client, &profile).await)
        } else {
            None
        };
        let mut info = self.attach(profile).info();
        if let Some(mesh) = credentials.mesh_id {
            info["mesh_id"] = json!(mesh);
        }
        if reverse.is_some() {
            info["reverse_connected"] = json!(credentials.reverse_connected);
        }
        if let Some(ready) = relay_ready {
            info["relay_ready"] = json!(ready);
        }
        Ok(info)
    }
    pub async fn pair_ssh(self: &Arc<Self>, target: String, own: &str) -> Result<Value> {
        let _guard = self.pairing.lock().await;
        let qr = ssh::invitation(&target).await?;
        ensure!(qr.host_id != own, "Cannot pair host with itself");
        let mut profile = if let Some(peer) = self.get(&qr.host_id) {
            serde_json::from_value(serde_json::to_value(&*peer.profile)?)?
        } else {
            Profile {
                host_id: qr.host_id.clone(),
                name: target.clone(),
                local_url: None,
                remote_url: None,
                trusted_network: None,
                relay: None,
                protected: None,
                ssh: None,
                ssh_target: None,
                token: String::new(),
                device_id: String::new(),
            }
        };
        profile.ssh_target = Some(target);
        profile.prepare()?;
        let tunnel = profile.ssh.as_ref().unwrap();
        tokio::time::timeout(Duration::from_secs(20), async {
            while !route::identity(&tunnel.client, &tunnel.url, &qr.host_id, Path::Ssh).await {
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
        })
        .await
        .context("SSH forwarding unavailable or incompatible Cala Core")?;
        if profile.token.is_empty()
            || tunnel
                .client
                .get(tunnel.url.join("/health")?)
                .bearer_auth(&profile.token)
                .send()
                .await?
                .status()
                == StatusCode::UNAUTHORIZED
        {
            #[derive(Deserialize)]
            struct Claim {
                token: String,
                device_id: String,
            }
            let claim: Claim = tunnel
                .client
                .post(tunnel.url.join("/v1/pairing/claim")?)
                .json(&json!({"code":qr.code,"device_name":"Cala desktop","host_id":own}))
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            profile.token = claim.token;
            profile.device_id = claim.device_id;
        }
        self.save_pairing(&profile)?;
        Ok(self.attach(profile).info())
    }
    // Both pairing paths hold the pairing lock. A fresh grant replaces the
    // previous one even if the user paired again without first removing it.
    fn save_pairing(&self, profile: &Profile) -> Result<()> {
        let replaced = self
            .get(&profile.host_id)
            .filter(|peer| peer.profile.device_id != profile.device_id)
            .map(|peer| release::Pending::new(&peer.profile))
            .transpose()?;
        {
            let mut db = self.db.lock().unwrap();
            let tx = db.transaction()?;
            if let Some(old) = &replaced {
                old.save(&tx)?;
            }
            tx.execute(
                "INSERT INTO peers(id,profile) VALUES(?,?) ON CONFLICT(id) DO UPDATE SET
                 profile=excluded.profile,snapshot=NULL,updated_at=NULL",
                params![profile.host_id, serde_json::to_string(profile)?],
            )?;
            tx.commit()?;
        }
        if let Some(old) = replaced {
            self.deliver_release(old);
        }
        Ok(())
    }
    pub fn get(&self, id: &str) -> Option<Arc<Peer>> {
        self.entries.lock().unwrap().get(id).cloned()
    }
    pub fn all(&self) -> Vec<Arc<Peer>> {
        self.entries.lock().unwrap().values().cloned().collect()
    }
    pub async fn remove(&self, id: &str, grant: Option<&str>) -> Result<bool> {
        let _guard = self.pairing.lock().await;
        if let Some(grant) = grant {
            if self.get(id).is_none_or(|p| p.profile.device_id != grant) {
                // That particular grant has already gone, including after a re-pair.
                return Ok(true);
            }
        }
        self.remove_locked(id)
    }
    fn remove_locked(&self, id: &str) -> Result<bool> {
        let Some(peer) = self.get(id) else {
            return Ok(false);
        };
        let release = release::Pending::new(&peer.profile)?;
        {
            let mut db = self.db.lock().unwrap();
            let tx = db.transaction()?;
            release.save(&tx)?;
            tx.execute("DELETE FROM peers WHERE id=?", [id])?;
            tx.commit()?;
        }
        self.entries.lock().unwrap().remove(id);
        self.deliver_release(release);
        Ok(true)
    }
    async fn forget_revoked(&self, host: &str, grant: &str) -> Result<()> {
        let _guard = self.pairing.lock().await;
        if self
            .get(host)
            .is_some_and(|peer| peer.profile.device_id == grant)
        {
            self.remove_locked(host)?;
        }
        Ok(())
    }
    pub async fn forward(
        &self,
        peer: &Peer,
        method: Method,
        route: &str,
        body: Bytes,
        key: Option<&str>,
    ) -> Result<(StatusCode, Bytes, axum::http::HeaderValue), Failure> {
        self.forward_as(peer, method, route, body, key, None).await
    }

    pub async fn forward_as(
        &self,
        peer: &Peer,
        method: Method,
        route: &str,
        body: Bytes,
        key: Option<&str>,
        actor: Option<&str>,
    ) -> Result<(StatusCode, Bytes, axum::http::HeaderValue), Failure> {
        let mut previous = None;
        loop {
            let lease = peer.lease(previous).await?;
            let mut req = peer.request(&self.client, lease, method.clone(), route)?;
            if method != Method::GET {
                req = req.timeout(Duration::from_secs(50));
            }
            if let Some(actor) = actor {
                req = req.header("cala-mesh-actor", actor);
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
                    lease.path.request_timeout(Duration::from_secs(
                        if method == Method::GET && route != "/v1/providers/usage" {
                            8
                        } else {
                            50
                        },
                    )),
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
    pub async fn snapshot(self: &Arc<Self>, peer: &Arc<Peer>, defer: bool) -> Option<Value> {
        // Waiting for another client is not a disconnect. Bound the queue
        // and network wait together. Only an already started refresh may
        // outlive that deadline and commit a new offline snapshot.
        let read = async {
            let revision = peer.refresh.clone().lock_owned().await;
            tokio::spawn(self.clone().fetch_snapshot(peer.clone(), revision, defer)).await
        };
        match tokio::time::timeout(Duration::from_millis(750), read).await {
            Ok(Ok(Ok(fresh))) => Some(fresh),
            _ => self.cached_snapshot(peer.clone(), true).await,
        }
    }

    async fn fetch_snapshot(
        self: Arc<Self>,
        peer: Arc<Peer>,
        mut revision: tokio::sync::OwnedMutexGuard<Option<String>>,
        defer: bool,
    ) -> Result<Value> {
        let mut path = String::from("/v1/snapshot?active=true");
        if let Some(value) = revision.as_ref() {
            url::form_urlencoded::Serializer::new(&mut path)
                .append_pair("revision", value)
                .finish();
        }
        let Ok((StatusCode::OK, bytes, _)) = self
            .forward(&peer, Method::GET, &path, Bytes::new(), None)
            .await
        else {
            anyhow::bail!("Peer snapshot unavailable");
        };
        tokio::task::spawn_blocking(move || {
            let snapshot: Value = serde_json::from_slice(&bytes)?;
            if snapshot["unchanged"] == true {
                if let Some(key) = revision.as_deref().filter(|_| defer) {
                    return Ok(json!({"peer":peer.info(), "stale":false,
                        "snapshot":{"unchanged":true, "revision":key}}));
                }
                return self.read_cached(&peer, false);
            }
            let updated = self.db.lock().unwrap().query_row(
                "UPDATE peers SET snapshot=?,updated_at=unixepoch()
                 WHERE id=? AND profile->>'$.device_id'=? RETURNING updated_at",
                params![
                    std::str::from_utf8(&bytes)?,
                    peer.profile.host_id,
                    peer.profile.device_id
                ],
                |r| r.get(0),
            )?;
            *revision = snapshot["revision"].as_str().map(str::to_owned);
            Ok(Self::peer_board(&peer, Some(snapshot), false, updated))
        })
        .await?
    }

    pub async fn cached_snapshot(self: &Arc<Self>, peer: Arc<Peer>, stale: bool) -> Option<Value> {
        let peers = self.clone();
        tokio::task::spawn_blocking(move || peers.read_cached(&peer, stale))
            .await
            .ok()?
            .ok()
    }

    fn read_cached(&self, peer: &Peer, stale: bool) -> Result<Value> {
        let (cached, updated): (Option<String>, Option<i64>) = self.db.lock().unwrap().query_row(
            "SELECT snapshot,updated_at FROM peers WHERE id=? AND profile->>'$.device_id'=?",
            params![peer.profile.host_id, peer.profile.device_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let snapshot = cached
            .map(|s| serde_json::from_str::<Value>(&s))
            .transpose()?;
        Ok(Self::peer_board(peer, snapshot, stale, updated))
    }
    fn peer_board(
        peer: &Peer,
        mut snapshot: Option<Value>,
        stale: bool,
        updated: Option<i64>,
    ) -> Value {
        let info = peer.info();
        if let Some(board) = snapshot.as_mut() {
            let device = json!({
                "host_id": info["host_id"], "name": info["name"], "state": info["state"],
                "device_type": board["device"]["device_type"], "kind": board["device"]["kind"]
            });
            board["device"] = device.clone();
            if let Some(topics) = board["topics"].as_array_mut() {
                for topic in topics {
                    topic["device"] = device.clone();
                }
            }
        }
        let mut result = json!({"peer":info,"stale":stale,"updated_at":updated});
        result["snapshot"] = snapshot.unwrap_or_default();
        result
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
        Ok(self
            .profile
            .route_client(client, lease.path)
            .request(method, url)
            .bearer_auth(&self.profile.token))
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
        let mut wait = Duration::from_secs(6);
        if self.profile.remote_url.is_some() {
            wait += crate::relay::HANDSHAKE_TIMEOUT;
        }
        tokio::time::timeout(wait, async {
            loop {
                let current = *rx.borrow_and_update();
                match current {
                    State::Online(l)
                        if Some(l.sequence) != previous
                            && l.sequence > *self.failures.borrow()
                            && (l.path != Path::Lan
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
