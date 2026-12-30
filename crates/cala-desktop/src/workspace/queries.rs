//! Latest response wins for each logical destination. Removing a value also
//! invalidates its pending request, including a first load with no cached data.
use serde_json::Value;
use std::collections::HashMap;

#[derive(Default)]
pub(crate) struct Queries {
    values: HashMap<String, Value>,
    pending: HashMap<String, u64>,
    serial: u64,
}

pub(crate) struct RequestId {
    key: String,
    serial: u64,
}

impl Queries {
    pub(crate) fn begin(&mut self, key: impl Into<String>) -> RequestId {
        let key = key.into();
        self.serial += 1;
        self.pending.insert(key.clone(), self.serial);
        RequestId {
            key,
            serial: self.serial,
        }
    }

    // Only passive status reads can keep the last verified result. Actions
    // and other jobs must always run their completion (e.g. clear busy).
    pub(super) fn verified_status(&self, request: &RequestId) -> bool {
        let key = request.key.as_str();
        (matches!(
            key,
            "routes"
                | "agents"
                | "peers"
                | "devices"
                | "providers"
                | "installed"
                | "extensions"
                | "connection-catalog"
        ) || key.starts_with("accounts-")
            || key.starts_with("device-info:"))
            && self
                .values
                .get(key)
                .is_some_and(|value| !value.is_null() && value["error"].is_null())
    }

    /// Consume only the matching result. A late reply must never cancel a newer request.
    pub(crate) fn finish(&mut self, request: RequestId) -> bool {
        if self.pending.get(&request.key) != Some(&request.serial) {
            return false;
        }
        self.pending.remove(&request.key);
        true
    }

    pub(crate) fn remove(&mut self, key: &str) {
        self.pending.remove(key);
        self.values.remove(key);
    }

    pub(crate) fn remove_where(&mut self, matches: impl Fn(&str) -> bool) {
        self.pending.retain(|k, _| !matches(k));
        self.values.retain(|k, _| !matches(k));
    }

    pub(crate) fn insert(&mut self, key: String, value: Value) {
        self.pending.remove(&key);
        self.values.insert(key, value);
    }

    pub(crate) fn pending(&self, key: &str) -> bool {
        self.pending.contains_key(key)
    }

    /// A completed read may contain JSON null (e.g. no project commander).
    pub(crate) fn loaded(&self, key: &str) -> bool {
        self.values.contains_key(key)
    }

    pub(crate) fn get(&self, key: &str) -> &Value {
        self.values.get(key).unwrap_or(&Value::Null)
    }

    pub(crate) fn get_or_default(&mut self, key: &str) -> &mut Value {
        self.values.entry(key.into()).or_default()
    }

    pub(crate) fn get_mut(&mut self, key: &str) -> Option<&mut Value> {
        self.values.get_mut(key)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&String, &Value)> {
        self.values.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    use serde_json::json;

    #[test]
    fn verified_status_is_bound_to_the_selected_host() {
        let mut queries = Queries::default();
        let key = "connection-catalog";
        queries.insert(key.into(), json!({"feishu":[]}));
        let refresh = queries.begin(key);
        assert!(queries.verified_status(&refresh));
        queries.remove(key);
        assert!(!queries.verified_status(&refresh));
        queries.insert(key.into(), json!({"error":"offline"}));
        let retry = queries.begin(key);
        assert!(!queries.verified_status(&retry));
        queries.insert("board-snapshot".into(), json!({}));
        let board = queries.begin("board-snapshot");
        assert!(!queries.verified_status(&board));
    }

    #[test]
    fn late_results_cannot_displace_a_new_request_or_an_explicit_write() {
        let mut queries = Queries::default();
        let stale = queries.begin("models");
        let new = queries.begin("models");
        assert!(!queries.finish(stale));
        assert!(queries.finish(new));
        let slow = queries.begin("models");
        queries.insert("models".into(), json!(42));
        assert!(!queries.finish(slow));
        assert_eq!(queries.get("models"), 42);
    }

    #[test]
    fn switching_hosts_invalidates_unresolved_requests_and_keeps_unrelated_values() {
        let mut queries = Queries::default();
        let old = queries.begin("device-info:one");
        queries.insert("device-info:two".into(), json!(1));
        queries.insert("today".into(), json!(2));
        let usage = queries.begin("today");
        queries.remove_where(|k| k.starts_with("device-info:"));
        let current = queries.begin("device-info:one");
        assert!(!queries.finish(old));
        assert!(queries.finish(current));
        assert!(queries.get("device-info:two").is_null());
        assert_eq!(queries.get("today"), 2);
        assert!(queries.finish(usage));
    }

    #[test]
    fn a_loaded_empty_setting_can_be_enabled() {
        let mut queries = Queries::default();
        let key = "project-commander";
        let request = queries.begin(key);
        assert!(!queries.loaded(key));
        assert!(queries.finish(request));
        queries.insert(key.into(), Value::Null);
        assert!(queries.loaded(key));
        queries.remove(key);
        assert!(!queries.loaded(key));
    }

    #[test]
    fn closing_and_reopening_a_session_does_not_reuse_a_ticket() {
        let mut queries = Queries::default();
        let old = queries.begin("history");
        queries.remove("history");
        let fresh = queries.begin("history");
        assert!(!queries.finish(old));
        assert!(queries.finish(fresh));
    }
}
