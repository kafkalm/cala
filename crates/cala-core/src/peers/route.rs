//! One supervisor per paired host. Only this task can publish a new path.
use super::{network::Network, Profile};
use reqwest::{Client, StatusCode, Url};
use serde_json::Value;
use std::{future::Future, sync::Arc, time::Duration};
use tokio::{
    sync::watch,
    time::{sleep, Instant},
};

pub(super) const PROBE: Duration = Duration::from_secs(2);
const LAN_HEAD_START: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Path {
    Lan,
    Ssh,
    Tunnel,
    Relay,
}

impl Path {
    pub(super) fn request_timeout(self, default: Duration) -> Duration {
        if self == Self::Tunnel {
            default.max(crate::relay::HANDSHAKE_TIMEOUT)
        } else {
            default
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Lease {
    pub path: Path,
    pub sequence: u64,
    pub network: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum State {
    Probing,
    Online(Lease),
    Offline,
    Unauthorized,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ProbeError {
    Offline,
    Unauthorized,
    Revoked,
}

#[derive(PartialEq, Eq)]
pub(super) enum SupervisorExit {
    Closed,
    Revoked,
}

pub(super) async fn identity(client: &Client, url: &Url, host_id: &str, path: Path) -> bool {
    let Ok(response) = client
        .get(url.join("/v1/pairing/host").expect("fixed path"))
        .timeout(path.request_timeout(PROBE))
        .send()
        .await
    else {
        return false;
    };
    response.status() == StatusCode::OK
        && response
            .headers()
            .get("cala-peer-protocol")
            .is_some_and(|v| v == crate::peers::PROTOCOL_VERSION)
        && response
            .json::<Value>()
            .await
            .ok()
            .is_some_and(|v| v["host_id"] == host_id)
}

pub(super) async fn relay_ready(client: &Client, peer: &Profile) -> bool {
    probe(client, peer, Path::Relay).await.is_ok()
}

async fn probe(client: &Client, peer: &Profile, path: Path) -> Result<Path, ProbeError> {
    let Some(base) = peer.url(path) else {
        return Err(ProbeError::Offline);
    };
    let client = peer.route_client(client, path);
    if !identity(client, base, &peer.host_id, path).await {
        return Err(ProbeError::Offline);
    }
    let response = client
        .get(base.join("/health").expect("fixed path"))
        .timeout(PROBE)
        .bearer_auth(&peer.token)
        .send()
        .await
        .map_err(|_| ProbeError::Offline)?;
    if !response.status().is_success() {
        if response.status() != StatusCode::UNAUTHORIZED {
            return Err(ProbeError::Offline);
        }
        let mut status_url = base.join("/v1/pairing/grants/").expect("fixed path");
        status_url
            .path_segments_mut()
            .expect("host URL")
            .pop_if_empty()
            .push(&peer.device_id);
        if let Ok(status) = client
            .get(status_url)
            .bearer_auth(&peer.token)
            .timeout(PROBE)
            .send()
            .await
        {
            if status.status() == StatusCode::GONE
                && status.json::<Value>().await.ok().is_some_and(|grant| {
                    grant["host_id"] == peer.host_id
                        && grant["device_id"] == peer.device_id
                        && grant["state"] == "revoked"
                })
            {
                return Err(ProbeError::Revoked);
            }
        }
        return Err(ProbeError::Unauthorized);
    }
    if !response
        .json::<Value>()
        .await
        .ok()
        .is_some_and(|body| body["status"] == "ok")
    {
        return Err(ProbeError::Offline);
    }
    Ok(path)
}

// The deadline runs from race start, not from completion of the fallback.
async fn prefer<A, B>(first: A, other: B) -> Result<Path, ProbeError>
where
    A: Future<Output = Result<Path, ProbeError>>,
    B: Future<Output = Result<Path, ProbeError>>,
{
    let deadline = Instant::now() + LAN_HEAD_START;
    tokio::pin!(first, other);
    tokio::select! {
        biased;
        result = &mut first => match result {
            Ok(path) => Ok(path),
            Err(error) => other.await.map_err(|other| error.max(other)),
        },
        result = &mut other => match result {
            Ok(path) => tokio::select! {
                biased;
                preferred = first => Ok(preferred.unwrap_or(path)),
                _ = tokio::time::sleep_until(deadline) => Ok(path),
            },
            Err(error) => first.await.map_err(|first| error.max(first)),
        },
    }
}

fn country_path(country: &str) -> Option<Path> {
    match country {
        "CN" => Some(Path::Relay),
        "XX" | "T1" => None,
        code if code.len() == 2 && code.bytes().all(|c| c.is_ascii_uppercase()) => {
            Some(Path::Tunnel)
        }
        _ => None,
    }
}

pub(super) async fn region(client: &Client, peer: &Profile) -> Option<Path> {
    peer.remote_url.as_ref()?;
    let url = peer
        .relay
        .as_ref()?
        .connect_origin
        .as_ref()?
        .join("/v1/connect/region")
        .ok()?;
    let res = client
        .get(url)
        .timeout(Duration::from_millis(1200))
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let result: Value = res.json().await.ok()?;
    country_path(result["country"].as_str()?)
}

pub(super) async fn supervise(
    client: Client,
    peer: Arc<Profile>,
    mut net: watch::Receiver<Network>,
    state: watch::Sender<State>,
    mut failures: watch::Receiver<u64>,
) -> SupervisorExit {
    let mut sequence = 0;
    let mut backoff = 1;
    let mut avoid = None;
    let mut region_cache = None;
    loop {
        let network = net.borrow_and_update().clone();
        let old = *state.borrow();
        let lan = peer.trusts(&network);
        // Keep a usable tunnel available while probing the newly trusted LAN.
        let keep = matches!(old,State::Online(l) if l.path!=Path::Lan && avoid.is_none());
        if !keep {
            state.send_replace(State::Probing);
        }
        let select = async {
            let remote = async {
                let relay = peer.relay.is_some();
                let tunnel = peer.remote_url.is_some();
                match (relay, tunnel) {
                    (true, true) => {
                        let preferred = match region_cache {
                            Some((generation, path)) if generation == network.generation => {
                                Some(path)
                            }
                            _ => {
                                let path = region(&client, &peer).await;
                                region_cache = path.map(|p| (network.generation, p));
                                path
                            }
                        };
                        let first = match avoid {
                            Some(Path::Relay) => Path::Tunnel,
                            Some(Path::Tunnel) => Path::Relay,
                            _ => preferred.unwrap_or(match old {
                                State::Online(l) if l.path == Path::Tunnel => Path::Tunnel,
                                _ => Path::Relay,
                            }),
                        };
                        let other = if first == Path::Relay {
                            Path::Tunnel
                        } else {
                            Path::Relay
                        };
                        if preferred.is_some() {
                            match probe(&client, &peer, first).await {
                                Ok(p) => Ok(p),
                                Err(e) => probe(&client, &peer, other).await.map_err(|f| e.max(f)),
                            }
                        } else {
                            prefer(probe(&client, &peer, first), probe(&client, &peer, other)).await
                        }
                    }
                    (true, false) => probe(&client, &peer, Path::Relay).await,
                    (false, true) => probe(&client, &peer, Path::Tunnel).await,
                    _ => Err(ProbeError::Offline),
                }
            };
            if !lan {
                return remote.await;
            }
            let local = probe(&client, &peer, Path::Lan);
            if avoid == Some(Path::Lan) {
                prefer(remote, local).await
            } else {
                prefer(local, remote).await
            }
        };
        let select = async {
            if peer.ssh.is_none() {
                return select.await;
            }
            let ssh = probe(&client, &peer, Path::Ssh);
            if peer.local_url.is_none() {
                return ssh.await;
            }
            prefer(select, ssh).await
        };
        let result = tokio::select! {
            biased;
            _ = state.closed() => return SupervisorExit::Closed,
            changed = net.changed() => {
                if changed.is_err() { return SupervisorExit::Closed; }
                backoff = 1;
                avoid = None;
                continue;
            }
            result = select => result,

        };
        avoid = None;
        sequence += 1;
        let next = match result {
            Ok(path) => State::Online(Lease {
                path,
                network: network.generation,
                sequence,
            }),
            Err(ProbeError::Revoked) => {
                state.send_replace(State::Unauthorized);
                return SupervisorExit::Revoked;
            }
            Err(ProbeError::Unauthorized) => State::Unauthorized,
            Err(_) => State::Offline,
        };
        state.send_replace(next);
        let delay = Duration::from_secs(backoff);
        if next == State::Offline {
            backoff = (backoff * 2).min(30)
        } else {
            backoff = 1
        }
        let region_deadline = Instant::now() + Duration::from_secs(300);
        loop {
            tokio::select! {
                biased;
                _ = state.closed() => return SupervisorExit::Closed,
                changed = net.changed() => {
                    if changed.is_err() { return SupervisorExit::Closed; }
                    backoff = 1;
                    break;
                }
                changed = failures.changed() => {
                    if changed.is_err() { return SupervisorExit::Closed; }
                    let failed = *failures.borrow_and_update();
                    if let State::Online(lease) = next {
                        if lease.sequence == failed {
                            avoid = Some(lease.path);
                            break;
                        }
                    }
                }
                _ = sleep(delay), if next == State::Offline => break,
                _ = sleep(Duration::from_secs(30)), if next == State::Unauthorized => break,
                // Keep the liveness probe cancellable when the network changes mid-request.
                result = async {
                    sleep(Duration::from_secs(30)).await;
                    let State::Online(lease) = next else { unreachable!() };
                    probe(&client, &peer, lease.path).await
                }, if matches!(next, State::Online(_)) => match result {
                    Ok(_) => continue,
                    Err(ProbeError::Revoked) => {
                        state.send_replace(State::Unauthorized);
                        return SupervisorExit::Revoked;
                    }
                    Err(_) => break,
                },
                _ = tokio::time::sleep_until(region_deadline), if peer.relay.as_ref().is_some_and(|r|r.connect_origin.is_some()) && matches!(next, State::Online(l) if l.path != Path::Lan) => {
                    region_cache = None;
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn only_matching_grant_receipts_confirm_revocation() {
        use axum::{routing::get, Json, Router};
        use serde_json::json;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = Url::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let app = Router::new()
            .route(
                "/v1/pairing/host",
                get(|| async {
                    (
                        [("cala-peer-protocol", crate::peers::PROTOCOL_VERSION)],
                        Json(json!({"host_id":"host"})),
                    )
                }),
            )
            .route("/health", get(|| async { StatusCode::UNAUTHORIZED }))
            .route(
                "/v1/pairing/grants/old",
                get(|| async {
                    (
                        StatusCode::GONE,
                        Json(json!({"host_id":"host","device_id":"old","state":"revoked"})),
                    )
                }),
            )
            .route(
                "/v1/pairing/grants/new",
                get(|| async {
                    (
                        StatusCode::GONE,
                        Json(json!({"host_id":"host","device_id":"old","state":"revoked"})),
                    )
                }),
            );
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let directory = tempfile::tempdir().unwrap();
        let peers = super::super::Peers::open(directory.path()).unwrap();
        let mut profile: Profile = serde_json::from_value(json!({
            "host_id":"host", "name":"Host", "local_url":url, "device_id":"old", "token":"token"
        }))
        .unwrap();
        for (grant, expected) in [
            ("old", ProbeError::Revoked),
            ("new", ProbeError::Unauthorized),
            ("legacy", ProbeError::Unauthorized),
        ] {
            profile.device_id = grant.into();
            assert_eq!(
                probe(&peers.client, &profile, Path::Lan).await.err(),
                Some(expected)
            );
        }
        // A delayed receipt from a previous pairing cannot delete its replacement.
        profile.device_id = "new".into();
        peers
            .db
            .lock()
            .unwrap()
            .execute(
                "INSERT INTO peers(id,profile) VALUES('host',?1)",
                [serde_json::to_string(&profile).unwrap()],
            )
            .unwrap();
        peers.attach(profile);
        peers.forget_revoked("host", "old").await.unwrap();
        assert!(peers.get("host").is_some());
        peers.forget_revoked("host", "new").await.unwrap();
        assert!(peers.get("host").is_none());
        let count: u64 = peers
            .db
            .lock()
            .unwrap()
            .query_row("SELECT count(*) FROM peers", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
        server.abort();
    }

    #[tokio::test(start_paused = true)]
    async fn bounds_priority_window_and_uses_only_survivor() {
        let ready = |ms, path| async move {
            sleep(Duration::from_millis(ms)).await;
            Ok(path)
        };
        let start = Instant::now();
        assert_eq!(
            prefer(ready(900, Path::Lan), ready(80, Path::Tunnel))
                .await
                .ok(),
            Some(Path::Tunnel)
        );
        assert_eq!(start.elapsed(), LAN_HEAD_START);
        assert_eq!(
            prefer(ready(180, Path::Lan), ready(30, Path::Tunnel))
                .await
                .ok(),
            Some(Path::Lan)
        );
        assert_eq!(
            prefer(ready(900, Path::Lan), async { Err(ProbeError::Offline) })
                .await
                .ok(),
            Some(Path::Lan)
        );
    }

    #[tokio::test]
    async fn tunnel_can_finish_a_slow_identity_handshake() {
        use axum::{routing::get, Json, Router};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap())
            .parse()
            .unwrap();
        let router = Router::new().route(
            "/v1/pairing/host",
            get(|| async {
                sleep(Duration::from_secs(12)).await;
                (
                    [("cala-peer-protocol", crate::peers::PROTOCOL_VERSION)],
                    Json(serde_json::json!({"host_id": "slow-host"})),
                )
            }),
        );
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let client = Client::builder().no_proxy().build().unwrap();
        assert_eq!(Path::Tunnel.request_timeout(PROBE), Duration::from_secs(30));
        assert!(identity(&client, &address, "slow-host", Path::Tunnel).await);
        server.abort();
    }

    #[tokio::test]
    async fn network_changes_cancel_old_probes_and_ignore_old_failures() {
        use axum::{routing::get, Json, Router};
        use serde_json::json;
        use tokio::sync::Notify;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let entered = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        let hold = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let identity = {
            let (entered, release, hold) = (entered.clone(), release.clone(), hold.clone());
            move |headers: axum::http::HeaderMap| {
                let (entered, release, hold) = (entered.clone(), release.clone(), hold.clone());
                async move {
                    if headers["host"].to_str().unwrap().starts_with("localhost:")
                        && hold.load(std::sync::atomic::Ordering::SeqCst)
                    {
                        entered.notify_one();
                        release.notified().await;
                    }
                    (
                        [("cala-peer-protocol", crate::peers::PROTOCOL_VERSION)],
                        Json(json!({"host_id":"mini"})),
                    )
                }
            }
        };
        let app = Router::new()
            .route("/v1/pairing/host", get(identity))
            .route("/health", get(|| async { Json(json!({"status":"ok"})) }));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let profile = Profile {
            host_id: "mini".into(),
            name: "mini".into(),
            device_id: "book".into(),
            token: "fixture".into(),
            trusted_network: Some("home".into()),
            protected: None,
            relay: None,
            ssh: None,
            ssh_target: None,
            local_url: Some(format!("http://localhost:{port}").parse().unwrap()),
            remote_url: Some(format!("http://127.0.0.1:{port}").parse().unwrap()),
        };
        let network = |id: &str, generation| Network {
            fingerprint: Some(id.into()),
            generation,
        };
        let (net, nr) = watch::channel(network("home", 0));
        let (tx, mut rx) = watch::channel(State::Probing);
        let (fail, fr) = watch::channel(0);
        let supervisor = tokio::spawn(supervise(
            Client::builder().no_proxy().build().unwrap(),
            Arc::new(profile),
            nr,
            tx,
            fr,
        ));
        async fn online(rx: &mut watch::Receiver<State>, path: Path, generation: u64) -> Lease {
            let matched = tokio::time::timeout(
                Duration::from_secs(4),
                rx.wait_for(
                    |s| matches!(s,State::Online(l) if l.path==path && l.network==generation),
                ),
            )
            .await
            .unwrap()
            .unwrap();
            let State::Online(lease) = *matched else {
                unreachable!()
            };
            lease
        }
        let first = online(&mut rx, Path::Lan, 0).await;
        fail.send_replace(first.sequence);
        online(&mut rx, Path::Tunnel, 0).await;
        net.send_replace(network("away", 1));
        online(&mut rx, Path::Tunnel, 1).await;
        hold.store(true, std::sync::atomic::Ordering::SeqCst);
        net.send_replace(network("home", 2));
        tokio::time::timeout(PROBE, entered.notified())
            .await
            .unwrap();
        net.send_replace(network("away", 3));
        let current = online(&mut rx, Path::Tunnel, 3).await;
        release.notify_one();
        fail.send_replace(first.sequence);
        tokio::task::yield_now().await;
        assert_eq!(*rx.borrow(), State::Online(current));
        hold.store(false, std::sync::atomic::Ordering::SeqCst);
        net.send_replace(network("home", 4));
        online(&mut rx, Path::Lan, 4).await;
        drop(rx);
        supervisor.await.unwrap();
        server.abort();
    }
}

#[cfg(test)]
mod geography {
    use super::*;
    #[test]
    fn mainland_and_overseas_use_client_egress_country() {
        assert_eq!(country_path("CN"), Some(Path::Relay));
        for country in ["HK", "MO", "TW", "US"] {
            assert_eq!(country_path(country), Some(Path::Tunnel));
        }
        for unknown in ["XX", "T1", ""] {
            assert_eq!(country_path(unknown), None);
        }
    }
}
