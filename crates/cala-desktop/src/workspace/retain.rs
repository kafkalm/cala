//! A relayed host may be unreachable and have no Core-side offline copy.
//! Only an explicit unavailable entry permits reuse of its previous subtree.
use super::*;

pub(super) fn unavailable(next: &mut Value, previous: &Value) -> bool {
    if next["unavailable"].items().is_empty() {
        return false;
    }
    let mut missing: HashMap<_, _> = next["unavailable"]
        .items()
        .iter()
        .map(|h| (h.s("host_id"), h.s("name")))
        .collect();
    for p in next["projects"].items() {
        missing.remove(p.s("hostId"));
    }
    let projects: HashMap<_, _> = previous["projects"]
        .items()
        .iter()
        .filter_map(|p| {
            missing
                .get(p.s("hostId"))
                .map(|name| (p.s("id"), name.to_string()))
        })
        .collect();
    if projects.is_empty() {
        return false;
    }
    let mut topics = HashSet::new();
    let mut tasks = HashSet::new();
    for field in ["projects", "topics", "tasks", "requests"] {
        let rows = previous[field]
            .items()
            .iter()
            .filter_map(|row| match field {
                "projects" if projects.contains_key(row.s("id")) => Some(row.clone()),
                "topics" => {
                    let name = projects.get(row.s("project_id"))?;
                    topics.insert(row.s("id"));
                    let mut topic = row.clone();
                    let device = &mut topic["device"];
                    if device["name"].is_null() {
                        device["name"] = json!(name);
                    }
                    device["state"] = json!("offline");
                    device["stale"] = json!(true);
                    Some(topic)
                }
                "tasks" if topics.contains(row.s("topic_id")) => {
                    tasks.insert(row.s("id"));
                    Some(row.clone())
                }
                "requests" if tasks.contains(row.s("task_id")) => Some(row.clone()),
                _ => None,
            });
        if next[field].is_null() {
            next[field] = json!([]);
        }
        next[field].as_array_mut().unwrap().extend(rows);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;

    #[test]
    fn only_missing_hosts_without_a_core_copy_are_retained() {
        let old = json!({
            "projects":[{"id":"p","hostId":"b"},{"id":"removed","hostId":"c"},{"id":"local","hostId":""}],
            "topics":[{"id":"t","project_id":"p"},{"id":"u","project_id":"removed"}],
            "tasks":[{"id":"a","topic_id":"t"},{"id":"z","topic_id":"u"}],
            "requests":[{"task_id":"a"},{"task_id":"z"}]
        });
        let mut next = json!({"unavailable":[{"host_id":"b","name":"Mini"}],"projects":[{"id":"new","hostId":""}]});
        assert!(unavailable(&mut next, &old));
        assert_eq!(next["projects"].items().len(), 2);
        assert_eq!(
            next["topics"][0]["device"],
            json!({"name":"Mini","state":"offline","stale":true})
        );
        assert_eq!(next["tasks"], json!([{"id":"a","topic_id":"t"}]));
        assert_eq!(next["requests"], json!([{"task_id":"a"}]));
        assert!(!unavailable(&mut next, &old));
        assert!(!unavailable(
            &mut json!({"projects":[],"unavailable":[]}),
            &next
        ));
    }
}
