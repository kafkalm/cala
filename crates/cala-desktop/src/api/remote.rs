//! Follow the desktop host directory and the peer receipt protocol.
//! The destination may have completed a write even if the response was lost.
use super::*;
use sha2::{Digest, Sha256};
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
};
use uuid::Uuid;

#[derive(Default)]
pub(super) struct Remote {
    via: HashSet<String>,
    // Only an operation digest and UUID survive a request. Configuration
    // bodies may contain secrets or large uploads.
    pending: HashMap<[u8; 32], String>,
    unknown: String,
}

fn path(route: &str) -> Option<(&str, &str)> {
    route.strip_prefix("hosts/")?.split_once('/')
}

impl Remote {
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
        let data = self.get("workspace/v2")?;
        let via = data["targets"]
            .items()
            .iter()
            .filter(|v| !v.s("via").is_empty())
            .map(|v| v.s("host_id").to_owned())
            .collect();
        self.0.remote.lock().unwrap().via = via;
        Ok(data)
    }

    /// The board API is already federated, whereas /spaces returns only
    /// one Core's catalog. Keep the local choice first if names differ.
    pub(crate) fn spaces(&self) -> Result<Value> {
        let mut spaces = self.get("spaces")?;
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
                .filter(|t| t.yes("available"))
                .map(|t| scope.spawn(move || self.get(&routed(t.s("host_id"), "spaces"))))
                .collect();
            for peer in peers {
                // An offline device should not hide the other workspaces.
                if let Ok(Value::Array(items)) = peer.join().unwrap() {
                    local.extend(
                        items
                            .into_iter()
                            .filter(|s| seen.insert(s.s("id").to_owned())),
                    );
                }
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
            return receipts::result(status, v);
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
