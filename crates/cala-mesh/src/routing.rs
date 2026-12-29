use serde::Serialize;
use std::time::Duration;

pub const HOSTS: &str = "/v1/workspace/v2/hosts/";
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Path {
    Lan,
    Ssh,
    Tunnel,
    Relay,
}

impl Path {
    pub fn request_timeout(self, default: Duration) -> Duration {
        if self == Self::Tunnel {
            default.max(HANDSHAKE_TIMEOUT)
        } else {
            default
        }
    }
}

/// Only include paths the current network permits. Transport adapters may
/// race the candidates or try them serially, using the same priority order.
pub struct Paths {
    pub lan: bool,
    pub tunnel: bool,
    pub relay: bool,
}

impl Paths {
    pub fn ordered(
        &self,
        cellular: bool,
        current: Option<Path>,
        failed: Option<Path>,
    ) -> Vec<Path> {
        use Path::*;
        let order = if cellular {
            [Tunnel, Lan, Relay]
        } else if current == Some(Tunnel) {
            [Lan, Tunnel, Relay]
        } else {
            [Lan, Relay, Tunnel]
        };
        let mut paths: Vec<_> = order
            .into_iter()
            .filter(|p| match p {
                Lan => self.lan,
                Tunnel => self.tunnel,
                Relay => self.relay,
                Ssh => false,
            })
            .collect();
        if let Some(failed) = failed {
            paths.sort_by_key(|p| *p == failed);
        }
        paths
    }
}

/// The destination is always the same host, regardless of the next hop.
/// A forwarded request retains its target so that only the last hop strips it.
pub fn request_path(host: &str, suffix: &str, direct: bool) -> String {
    if direct {
        format!("/v1/{suffix}")
    } else {
        format!("{HOSTS}{host}/{suffix}")
    }
}

pub fn split_target(path: &str) -> Option<(&str, &str)> {
    path.strip_prefix(HOSTS)?.split_once('/')
}

#[derive(Serialize, Debug)]
pub struct Route {
    pub host: String,
    pub path: String,
}

/// A delegated request can only take its final hop. Always keep the same
/// executor, query and operation ID across attempts.
pub fn plan(target: &str, suffix: &str, hops: &[String], direct_only: bool) -> Vec<Route> {
    hops.iter()
        .filter(|hop| !direct_only || *hop == target)
        .map(|hop| {
            let direct = hop == target;
            // A forwarded board must only contain the requested computer.
            let mesh_board = suffix
                .split_once('?')
                .filter(|(path, query)| {
                    !direct
                        && path.starts_with("workspace/spaces/")
                        && path.ends_with("/snapshot")
                        && query.split('&').any(|param| param == "local=true")
                })
                .map(|_| suffix.replacen("workspace/", "mesh/", 1));
            Route {
                host: hop.clone(),
                path: request_path(target, mesh_board.as_deref().unwrap_or(suffix), direct),
            }
        })
        .collect()
}

#[derive(Clone, Copy)]
pub enum Outcome {
    BeforeSend,
    Transport,
    Http(u16),
}

pub fn should_retry(method: &str, outcome: Outcome) -> bool {
    match outcome {
        Outcome::BeforeSend => true,
        Outcome::Transport | Outcome::Http(502..=504) => method == "GET",
        Outcome::Http(_) => false,
    }
}

/// A transport error can occur after the executor has committed a write.
pub fn can_retry(method: &str) -> bool {
    should_retry(method, Outcome::Transport)
}

#[cfg(test)]
mod tests {
    use super::{Path::*, *};
    #[test]
    fn path_order_respects_network_and_failed_path() {
        let mut paths = Paths {
            lan: true,
            tunnel: true,
            relay: true,
        };
        assert_eq!(paths.ordered(false, None, None), [Lan, Relay, Tunnel]);
        assert_eq!(paths.ordered(true, None, None), [Tunnel, Lan, Relay]);
        assert_eq!(
            paths.ordered(false, Some(Tunnel), None),
            [Lan, Tunnel, Relay]
        );
        assert_eq!(
            paths.ordered(false, Some(Lan), Some(Lan)),
            [Relay, Tunnel, Lan]
        );
        paths.lan = false;
        assert_eq!(paths.ordered(false, None, Some(Relay)), [Tunnel, Relay]);
    }

    #[test]
    fn forwarding_preserves_query_and_never_replays_writes() {
        let path = request_path("b", "events?after=3", false);
        let (host, tail) = split_target(&path).unwrap();
        assert_eq!(request_path(host, tail, true), "/v1/events?after=3");
        let hops = ["b".to_owned(), "a".to_owned()];
        let routes = plan(host, tail, &hops, false);
        assert_eq!(routes[1].path, path);
        let snapshot = plan(
            host,
            "workspace/spaces/personal/snapshot?local=true&git_focus=a",
            &hops,
            false,
        );
        assert_eq!(
            snapshot[1].path,
            "/v1/workspace/v2/hosts/b/mesh/spaces/personal/snapshot?local=true&git_focus=a"
        );
        assert_eq!(plan(host, tail, &hops, true).len(), 1);
        assert!(should_retry("POST", Outcome::BeforeSend));
        assert!(!should_retry("POST", Outcome::Http(503)));
        assert!(should_retry("GET", Outcome::Http(503)));
        assert!(!should_retry("GET", Outcome::Http(403)));
        assert!(can_retry("GET"));
        assert!(!can_retry("POST"));
        assert!(!can_retry("DELETE"));
    }
}
