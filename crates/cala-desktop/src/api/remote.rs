//! Follow the desktop host directory and the peer receipt protocol.
//! The destination may have completed a write even if the response was lost.
use super::*;
use sha2::{Digest, Sha256};
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    time::Instant,
};
use uuid::Uuid;

#[derive(Default)]
pub(super) struct Remote {
    via: HashSet<String>,
    catalogs: HashMap<String, Vec<Value>>,
    directory: Value,
    // Only an operation digest and UUID survive a request. Configuration
    // bodies may contain secrets or large uploads.
    pending: HashMap<[u8; 32], String>,
    unknown: String,
}

fn path(route: &str) -> Option<(&str, &str)> {
    route.strip_prefix("hosts/")?.split_once('/')
}

impl Remote {
    fn update_directory(&mut self, data: &Value) {
        let targets = data["targets"].items();
        self.via = targets
            .iter()
            .filter(|t| !t.s("via").is_empty())
            .map(|t| enc(t.s("host_id")))
            .collect();
        self.catalogs.retain(|host, _| {
            data.yes("personal") && targets.iter().any(|t| t.s("host_id") == host.as_str())
        });
        self.directory = data.clone();
    }

    fn catalog(&mut self, host: &str, response: Option<Result<Value>>) -> &[Value] {
        if !self.directory["targets"]
            .items()
            .iter()
            .any(|t| t.s("host_id") == host)
        {
            return &[];
        }
        match response {
            Some(Ok(Value::Array(items))) => {
                self.catalogs.insert(host.to_owned(), items);
            }
            Some(Err(e)) if !receipts::transient(&e) => {
                self.catalogs.remove(host);
            }
            _ => (),
        }
        self.catalogs.get(host).map_or(&[], Vec::as_slice)
    }

    fn target<'a>(&self, route: &'a str) -> Cow<'a, str> {
        if let Some((host, resource)) = path(route)
            && (self.via.contains(host)
                || resource.starts_with("bot/")
                || resource.starts_with("workspace/activity"))
        {
            Cow::Owned(format!("workspace/v2/{route}"))
        } else {
            Cow::Borrowed(route)
        }
    }
}

fn receipt_path(target: &str, key: &str) -> String {
    // Keep the route chosen for this write, even if the directory changed.
    let route = target.strip_prefix("workspace/v2/").unwrap_or(target);
    let prefix = path(route).map_or("", |(_, resource)| &target[..target.len() - resource.len()]);
    format!("{prefix}operations/{}", enc(key))
}

impl Core {
    pub(crate) fn set_receipt_message(&self, text: String) {
        self.0.remote.lock().unwrap().unknown = text;
    }

    pub(crate) fn directory(&self) -> Result<Value> {
        // Serialize discovery, not ordinary reads: discovery also refreshes
        // Core's hop table, so competing replies must not reorder its state.
        let mut expires = self.0.directory_expiry.lock().unwrap();
        if expires.is_some_and(|expiry| expiry > Instant::now()) {
            return Ok(self.0.remote.lock().unwrap().directory.clone());
        }
        let result = self.get("workspace/v2");
        let mut remote = self.0.remote.lock().unwrap();
        match result {
            Ok(data) => {
                *expires = Some(Instant::now() + Duration::from_secs(5));
                remote.update_directory(&data);
                Ok(data)
            }
            Err(error) if receipts::transient(&error) && !remote.directory.is_null() => {
                *expires = Some(Instant::now() + Duration::from_millis(1500));
                Ok(remote.directory.clone())
            }
            Err(error) => {
                remote.update_directory(&Value::Null);
                Err(error)
            }
        }
    }

    pub(crate) fn refresh_routes(&self) {
        *self.0.directory_expiry.lock().unwrap() = None;
        let _ = self.directory();
    }

    /// The board is federated by Core. Only the Space catalog needs a
    /// per-executor read. Preserve local names when two computers share an ID.
    pub(crate) fn spaces(&self) -> Result<Value> {
        self.complete_spaces(self.get("spaces")?)
    }

    pub(crate) fn complete_spaces(&self, mut spaces: Value) -> Result<Value> {
        let Ok(directory) = self.directory() else {
            return Ok(spaces);
        };
        if !directory.yes("personal") {
            return Ok(spaces);
        }
        let local = spaces.as_array_mut().context("spaces")?;
        let mut seen: HashSet<_> = local.iter().map(|s| s.s("id").to_owned()).collect();
        std::thread::scope(|scope| {
            let peers: Vec<_> = directory["targets"]
                .items()
                .iter()
                .map(|t| {
                    let host = t.s("host_id");
                    (
                        host,
                        t.yes("available")
                            .then(|| scope.spawn(move || self.get(&routed(host, "spaces")))),
                    )
                })
                .collect();
            for (host, peer) in peers {
                let response = peer.map(|job| job.join().unwrap());
                let mut remote = self.0.remote.lock().unwrap();
                let items = remote.catalog(host, response);
                local.extend(
                    items
                        .iter()
                        .filter(|s| seen.insert(s.s("id").to_owned()))
                        .cloned(),
                );
            }
        });
        Ok(spaces)
    }

    pub(super) fn target<'a>(&self, route: &'a str) -> Cow<'a, str> {
        if route.starts_with("hosts/") {
            self.0.remote.lock().unwrap().target(route)
        } else {
            Cow::Borrowed(route)
        }
    }

    pub fn send(&self, method: &str, route: &str, body: Value, key: Option<&str>) -> Result<Value> {
        let target = self.target(route);
        let peer = path(route).is_some_and(|(_, resource)| {
            !matches!(
                resource.rsplit('/').next(),
                Some("terminal" | "port-preview")
            )
        });
        if method == "GET" || (!peer && key.is_none()) {
            let generated = (method != "GET").then(|| Uuid::new_v4().to_string());
            let (status, v) = self.exchange(method, &target, &body, generated.as_deref())?;
            let value = receipts::result(status, v)?;
            if method != "GET"
                && (route.starts_with("devices/")
                    || route.starts_with("peers/") && route != "peers/code/preview")
            {
                *self.0.directory_expiry.lock().unwrap() = None;
            }
            return Ok(value);
        }

        // Explicit keys belong to their workflow (e.g. the draft on disk).
        // Otherwise a manual retry of the same request reuses its UUID.
        let mut digest = None;
        let id = if let Some(id) = key {
            id.to_owned()
        } else {
            let mut hash = Sha256::new();
            serde_json::to_writer(&mut hash, &(method, route, &body))?;
            let fingerprint: [u8; 32] = hash.finalize().into();
            digest = Some(fingerprint);
            self.0
                .remote
                .lock()
                .unwrap()
                .pending
                .entry(fingerprint)
                .or_insert_with(|| Uuid::new_v4().to_string())
                .clone()
        };
        let outcome = receipts::resolve(
            self.exchange(method, &target, &body, Some(&id)),
            &id,
            || self.exchange("GET", &receipt_path(&target, &id), &Value::Null, None),
            || self.0.remote.lock().unwrap().unknown.replace("{id}", &id),
        );
        if let Some(hash) = digest
            && (outcome.is_ok() || outcome.as_ref().is_err_and(is_rejected))
        {
            self.0.remote.lock().unwrap().pending.remove(&hash);
        }
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    use serde_json::json;

    #[test]
    fn catalogs_survive_offline_but_not_revocation_or_authoritative_removal() {
        let mut remote = Remote::default();
        let directory = json!({"personal":true,"targets":[{"host_id":"b"}]});
        let saved = || Some(Ok(json!([{"id":"space"}])));
        remote.update_directory(&directory);
        remote.catalog("b", saved());
        assert_eq!(remote.catalog("b", None).len(), 1);
        assert_eq!(
            remote
                .catalog("b", Some(receipts::result(503, Value::Null)))
                .len(),
            1
        );
        assert!(remote.catalog("b", Some(Ok(json!([])))).is_empty());
        remote.catalog("b", saved());
        assert!(
            remote
                .catalog("b", Some(receipts::result(403, Value::Null)))
                .is_empty()
        );
        remote.catalog("b", saved());
        remote.update_directory(&json!({"targets":[]}));
        assert!(remote.catalog("b", saved()).is_empty());
        remote.update_directory(&directory);
        assert!(remote.catalog("b", None).is_empty());
    }

    #[test]
    fn relay_routes_apply_to_indirect_devices_and_bot_activity_only() {
        let mut remote = Remote::default();
        remote.via.insert("c".to_owned());
        for (path, prefix) in [
            ("hosts/c/tasks/3/file?path=a", "workspace/v2/"),
            ("hosts/b/workspace/activity?tab=chat", "workspace/v2/"),
            ("hosts/b/bot/updates", "workspace/v2/"),
            ("hosts/b/tasks/7/requests", ""),
            ("bot/updates", ""),
        ] {
            assert_eq!(remote.target(path), format!("{prefix}{path}"));
        }
    }
    #[test]
    fn receipts_stay_with_the_selected_destination() {
        for prefix in ["", "hosts/b/", "workspace/v2/hosts/c/"] {
            assert_eq!(
                receipt_path(&format!("{prefix}topics/start"), "abc"),
                format!("{prefix}operations/abc")
            );
        }
    }
}
