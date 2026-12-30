use super::*;

fn status_read(route: &str) -> bool {
    let path = route.split('?').next().unwrap_or_default();
    matches!(
        path,
        "pairing/routes" | "connection-catalog" | "connectors/feishu/setup" | "providers/usage"
    ) || path.starts_with("subscriptions/")
        && (path.ends_with("/accounts") || path.ends_with("/login"))
}

// Core returns reset when a restored database no longer contains our cursor.
// Replace the transcript only once the authoritative tail is available.
fn reset_tail(route: &str) -> Option<String> {
    let (path, query) = route.split_once('?')?;
    let mut task = None;
    let mut requests = false;
    for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
        match key.as_ref() {
            "task_id" => task = Some(enc(&value)),
            "requests" => requests = value == "true",
            _ => (),
        }
    }
    Some(format!(
        "{path}?task_id={}&tail=true&requests={requests}",
        task?
    ))
}

impl Core {
    pub fn get(&self, route: &str) -> Result<Value> {
        let resource = route
            .strip_prefix("hosts/")
            .and_then(|p| p.split_once('/'))
            .map_or(route, |(_, p)| p);
        let read = |path: &str| self.request("GET", path, Value::Null);
        let mut result = read(route);
        if status_read(resource) {
            for seconds in [1, 2] {
                if !result.as_ref().is_err_and(receipts::transient) {
                    break;
                }
                std::thread::sleep(Duration::from_secs(seconds));
                result = read(route);
            }
        }
        let mut value = result?;
        if resource.starts_with("events?")
            && value.yes("reset")
            && let Some(tail) = reset_tail(route)
        {
            value = read(&tail)?;
            value["reset"] = Value::Bool(true);
        }
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;

    #[test]
    fn reset_keeps_the_executor_and_live_approvals_only() {
        assert_eq!(
            reset_tail("hosts/a/events?after=33&task_id=t%2B1&resume=true&requests=true").unwrap(),
            "hosts/a/events?task_id=t%2B1&tail=true&requests=true"
        );
    }

    #[test]
    fn retry_only_status_reads_and_transient_failures() {
        assert!(status_read("subscriptions/a/accounts/1/login"));
        assert!(status_read("connectors/feishu/setup?draft=a"));
        assert!(!status_read("events?task_id=a"));
        for status in [401, 403, 404, 408, 409, 429, 503] {
            let error = receipts::result(status, Value::Null).unwrap_err();
            assert_eq!(
                receipts::transient(&error),
                matches!(status, 408 | 429 | 503)
            );
        }
    }
}
