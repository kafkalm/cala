//! A host owns one row in the workspace, but may have several next hops.
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

#[derive(Default, Clone)]
pub struct Directory {
    pub targets: Vec<Value>,
    pub routes: BTreeMap<String, Vec<String>>,
}

impl Directory {
    /// A phone has no local executor. Flatten each independently authorized
    /// directory, retaining the Core that can forward to each destination.
    pub fn merge(entries: Vec<Value>) -> Option<Value> {
        let mut rows = Vec::new();
        let mut personal = false;
        let mut paired = HashSet::new();
        for mut entry in entries {
            let id = entry["host_id"].as_str()?.to_owned();
            let Value::Array(targets) = entry["targets"].take() else {
                return None;
            };
            personal |= entry["personal"] == true;
            if entry["introduced"] != true {
                paired.insert(id.clone());
            }
            for mut row in targets {
                if row["host_id"] == id || entry["available"] == false {
                    continue;
                }
                // The Core resolves any further hop within its own directory.
                row["via"] = json!(id);
                rows.push(row);
            }
            rows.push(json!({"host_id":id, "name":entry["name"], "available":entry["available"] != false}));
        }
        let mut directory = Self::from_targets("", rows);
        // Only operations with no destination (e.g. starting a new conversation)
        // need a default. Never change the owner of an existing item.
        let default = directory
            .targets
            .iter()
            .filter(|t| t["available"] == true && t["via"].is_null())
            .min_by_key(|t| !paired.contains(t["host_id"].as_str().unwrap_or_default()))?
            ["host_id"]
            .clone();
        for row in &mut directory.targets {
            // The pairing survives a switch to a different next hop.
            row["paired"] = json!(paired.contains(row["host_id"].as_str()?));
            if let Some(via) = row.as_object_mut()?.remove("via") {
                row["gateway"] = via;
            }
        }
        let listing = json!({"phone":true, "host_id":"", "personal":personal, "default_host":default,
                             "targets":directory.targets});
        Some(
            json!({"listing":listing.to_string(), "routes":directory.routes, "defaultHost":default}),
        )
    }

    /// Keep alternate links to known peers, including offline ones. A paired
    /// host omitted by the authorization check must stay omitted.
    pub fn discover(local: &str, mut peers: Vec<Value>, paired: impl Fn(&str) -> bool) -> Self {
        let authorized: HashSet<_> = peers
            .iter()
            .filter_map(|p| p["host_id"].as_str().map(str::to_owned))
            .collect();
        let mut neighbors = Vec::new();
        for peer in &mut peers {
            if let Some(Value::Array(rows)) =
                peer.as_object_mut().and_then(|p| p.remove("neighbors"))
            {
                neighbors.extend(rows.into_iter().filter(|n| {
                    n["via"] == peer["host_id"]
                        && n["host_id"]
                            .as_str()
                            .is_some_and(|id| authorized.contains(id) || !paired(id))
                }));
            }
        }
        peers.extend(neighbors);
        Self::from_targets(local, peers)
    }

    pub fn from_targets(local: &str, targets: Vec<Value>) -> Self {
        let direct: HashSet<_> = targets
            .iter()
            .filter(|row| row["via"].is_null() && row["available"] != false)
            .filter_map(|row| row["host_id"].as_str().map(str::to_owned))
            .collect();
        let mut groups = BTreeMap::<String, Vec<Value>>::new();
        for row in targets {
            let Some(id) = row["host_id"].as_str() else {
                continue;
            };
            if id == local || Uuid::parse_str(id).is_err() {
                continue;
            }
            if let Some(hop) = row["via"].as_str() {
                if hop == local || hop == id || !direct.contains(hop) {
                    continue;
                }
            }
            groups.entry(id.to_owned()).or_default().push(row);
        }
        let mut directory = Self::default();
        for (id, mut rows) in groups {
            // Live before unavailable, then direct before forwarded. UUID
            // breaks ties independently of pairing order and probe timing.
            rows.sort_by(|a, b| {
                let rank = |v: &Value| (v["available"] == false, !v["via"].is_null());
                rank(a)
                    .cmp(&rank(b))
                    .then_with(|| a["via"].as_str().cmp(&b["via"].as_str()))
            });
            let mut hops = Vec::new();
            for row in &rows {
                let hop = row["via"].as_str().unwrap_or(&id);
                if !hops.iter().any(|h| h == hop) {
                    hops.push(hop.to_owned());
                }
            }
            directory.routes.insert(id, hops);
            directory.targets.push(rows.remove(0));
        }
        directory
    }

    /// Only an authorized direct neighbor can introduce another credential.
    pub fn reconcile(&self, saved: &[String], changed: bool) -> (Vec<String>, Vec<Value>) {
        let known: HashSet<_> = saved.iter().map(String::as_str).collect();
        let mut keep = Vec::new();
        let mut introduce = Vec::new();
        for row in &self.targets {
            let Some(id) = row["host_id"].as_str() else {
                continue;
            };
            if !changed && known.contains(id) {
                keep.push(id.to_owned());
            } else if row["available"] == true && row["via"].is_null() && id.len() == 32 {
                introduce.push(json!({"host_id":id,"name":row["name"]}));
            }
        }
        (keep, introduce)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const C: &str = "cccccccccccccccccccccccccccccccc";
    const D: &str = "dddddddddddddddddddddddddddddddd";

    #[test]
    fn every_pairing_keeps_backups_regardless_of_pairing_order() {
        let a = json!({"host_id":A, "targets":[
            {"host_id":B,"available":true},{"host_id":C,"available":false}
        ]});
        let b = json!({"host_id":B, "targets":[
            {"host_id":A,"available":true},{"host_id":C,"available":true},
            {"host_id":D,"via":C,"available":true}
        ]});
        let merge = |a: &Value, b: &Value| Directory::merge(vec![a.clone(), b.clone()]).unwrap();
        let merged = merge(&a, &b);
        assert_eq!(merged, merge(&b, &a));
        assert_eq!(merged["routes"][A], json!([A, B]));
        assert_eq!(merged["routes"][B], json!([B, A]));
        assert_eq!(merged["routes"][C], json!([B, A]));
        assert_eq!(merged["routes"][D], json!([B]));
        for (mut down, up, id, hop) in [(a.clone(), &b, A, B), (b.clone(), &a, B, A)] {
            down["available"] = json!(false);
            let merged = merge(&down, up);
            let listing: Value = serde_json::from_str(merged["listing"].as_str().unwrap()).unwrap();
            let rows: Vec<_> = listing["targets"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|t| t["host_id"] == id)
                .collect();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0]["gateway"], hop);
            assert_eq!(rows[0]["paired"], true);
            assert_eq!(merged["routes"][id], json!([hop, id]));
            assert_eq!(merged["defaultHost"], hop);
        }
    }

    #[test]
    fn core_keeps_authorized_offline_peers_reachable_and_recovers_direct() {
        let mut peers = vec![
            json!({"host_id":B,"available":true,"neighbors":[
                {"host_id":A,"via":B},{"host_id":C,"via":B,"available":true},
                {"host_id":D,"via":B,"available":false}]}),
            json!({"host_id":C,"available":false,"neighbors":[
                {"host_id":D,"via":C,"available":true}]}),
        ];
        let dir = Directory::discover(A, peers.clone(), |id| id == C);
        assert_eq!(dir.targets.len(), 3);
        assert!(dir.targets[0].get("neighbors").is_none());
        assert_eq!(dir.routes[C], [B, C]);
        assert_eq!(dir.routes[D], [B]);
        let (keep, introduce) = dir.reconcile(&[B.into(), C.into(), A.into()], false);
        assert_eq!(keep, [B, C]);
        assert!(introduce.is_empty());
        let (keep, introduce) = dir.reconcile(&[B.into()], true);
        assert!(keep.is_empty());
        assert_eq!(introduce.len(), 1);
        assert_eq!(introduce[0]["host_id"], B);
        peers[1]["available"] = json!(true);
        let dir = Directory::discover(A, peers, |id| id == C);
        assert_eq!(dir.routes[C], [C, B]);
        assert_eq!(dir.routes[D], [C, B]);
    }

    #[test]
    fn denied_mismatched_and_multi_hop_routes_are_not_advertised() {
        let dir = Directory::discover(
            A,
            vec![json!({"host_id":B,"neighbors":[
            {"host_id":C,"via":B},{"host_id":D,"via":C}]})],
            |id| id == C,
        );
        assert_eq!(dir.targets.len(), 1);
        let dir = Directory::from_targets(
            A,
            vec![
                json!({"host_id":B}),
                json!({"host_id":C,"via":B}),
                json!({"host_id":D,"via":C}),
            ],
        );
        assert_eq!(dir.targets.len(), 2);
    }
}
