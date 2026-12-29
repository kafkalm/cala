//! Resolve a keyed write at its destination. A failed hop says nothing about
//! an earlier attempt with the same key.
use super::*;
use std::fmt;

const UNSUPPORTED_PEER_ROUTE: &str = "Unsupported peer route";

#[derive(Debug)]
enum Source {
    Response,
    Receipt,
    Lookup,
}

#[derive(Debug)]
struct HttpError {
    status: u16,
    message: String,
    source: Source,
}
impl fmt::Display for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HTTP {} · {}", self.status, self.message)
    }
}
impl std::error::Error for HttpError {}

fn failure(status: u16, value: &Value, source: Source) -> HttpError {
    let message = value["error"]["message"]
        .as_str()
        .or(value["error"].as_str())
        .or(value["message"].as_str())
        .map_or_else(|| status.to_string(), str::to_owned);
    HttpError {
        status,
        message,
        source,
    }
}

pub(super) fn result(status: u16, value: Value) -> Result<Value> {
    decode(status, value, Source::Response)
}

fn decode(status: u16, value: Value, source: Source) -> Result<Value> {
    if (200..300).contains(&status) {
        Ok(value)
    } else {
        Err(failure(status, &value, source).into())
    }
}

pub(crate) fn is_rejected(error: &anyhow::Error) -> bool {
    let Some(error) = error.downcast_ref::<HttpError>() else {
        return false;
    };
    match (&error.source, error.status, error.message.as_str()) {
        // Authentication, direct peer forwarding and Mesh routing can all
        // fail before Core reaches the operation table. Keep the old key.
        (Source::Lookup, ..) | (Source::Response, 401 | 403, _) => false,
        (
            Source::Response,
            404,
            "Unknown peer" | "Unknown Mesh target" | UNSUPPORTED_PEER_ROUTE,
        ) => false,
        // A key conflict says nothing about the original write. Core can
        // also fail to enqueue a session *after* committing the new task.
        (_, 408, _) => false,
        (
            _,
            409,
            "Operation ID already used for a different request"
            | "Session closed; refresh before retrying",
        ) => false,
        (_, status, _) => (400..500).contains(&status),
    }
}

/// One in-flight or unconfirmed editor action. An identical retry must use
/// its original key until Core rejects it or the editor accepts the result.
#[derive(Default)]
pub(crate) struct RetryKey {
    method: &'static str,
    path: String,
    body: Value,
    key: String,
}

impl RetryKey {
    pub(crate) fn begin(&mut self, method: &'static str, path: &str, body: &Value) -> String {
        if self.method != method || self.path != path || &self.body != body {
            *self = Self {
                method,
                path: path.to_owned(),
                body: body.clone(),
                key: uuid::Uuid::new_v4().to_string(),
            }
        }
        self.key.clone()
    }

    pub(crate) fn finish(&mut self, sent: &str, reply: &Result<Value>) -> bool {
        if self.key != sent {
            return false;
        }
        if reply.as_ref().is_err_and(is_rejected) {
            *self = Self::default();
        }
        true
    }
}

pub(crate) fn unsupported_peer_route(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<HttpError>()
        .is_some_and(|e| e.status == 404 && e.message == UNSUPPORTED_PEER_ROUTE)
}

pub(crate) fn transient(error: &anyhow::Error) -> bool {
    error.is::<reqwest::Error>()
        || error
            .downcast_ref::<HttpError>()
            .is_some_and(|e| matches!(e.status, 408 | 429 | 500..))
}

pub(crate) fn message_accepted(result: &Value, task: &str, turn: Option<&str>) -> bool {
    result["error"].is_null()
        && match turn {
            Some(id) => !id.is_empty() && result.s("turnId") == id,
            None => {
                !result.s("status").is_empty()
                    && result.s("id") == super::super::forms::native_id(task)
            }
        }
}

fn finished(mut receipt: Value, key: &str) -> Option<(u16, Value)> {
    if receipt.s("operation_id") != key || receipt.s("state") != "finished" {
        return None;
    }
    let status = u16::try_from(receipt["status"].as_u64()?).ok()?;
    let value = receipt.get_mut("result")?.take();
    ((200..600).contains(&status) && !pending(status, &value)).then_some((status, value))
}

fn session_result(
    receipt: Value,
    key: &str,
    task: &str,
    turn: Option<&str>,
) -> Result<Option<Value>> {
    match finished(receipt, key) {
        Some((200..=299, value)) if message_accepted(&value, task, turn) => Ok(Some(value)),
        Some((status @ 400..=499, value)) => Err(failure(status, &value, Source::Receipt).into()),
        _ => Ok(None),
    }
}

impl Core {
    /// A missing or expired receipt is not permission to replay the prompt.
    pub(crate) fn session_receipt(
        &self,
        task: &str,
        key: &str,
        turn: Option<&str>,
    ) -> Result<Option<Value>> {
        let route = routed(&owner(task), &format!("operations/{}", enc(key)));
        let (status, value) = self.exchange("GET", &self.target(&route), &Value::Null, None)?;
        match status {
            200 => session_result(value, key, task, turn),
            404 => Ok(None),
            _ => Err(failure(status, &value, Source::Lookup).into()),
        }
    }
}

fn pending(status: u16, value: &Value) -> bool {
    // Ordinary resources can have their own "pending" state. Core only
    // uses HTTP 202 for operations. Never accept a foreign envelope as data.
    status == 202
        || (value.get("operation_id").is_some()
            && matches!(value.s("state"), "pending" | "delivery_unknown"))
}

type Response = Result<(u16, Value)>;

pub(super) fn resolve(
    response: Response,
    key: &str,
    lookup: impl FnOnce() -> Response,
    unknown: impl FnOnce() -> String,
) -> Result<Value> {
    match response {
        Ok((status, value)) if status < 500 && !pending(status, &value) => {
            return result(status, value);
        }
        _ => (),
    }

    // Never replay a write here. A missing receipt may still be in flight.
    match lookup() {
        Ok((200, receipt)) => {
            if let Some((status, value)) = finished(receipt, key) {
                return decode(status, value, Source::Receipt);
            }
        }
        Ok((status @ 400..=499, value)) if status != 404 => {
            // A denied lookup is useful feedback but does not reject the write.
            return Err(failure(status, &value, Source::Lookup).into());
        }
        _ => (),
    }
    match response {
        Err(error) => Err(error),
        Ok((status, value)) if status >= 500 && !pending(status, &value) => result(status, value),
        _ => bail!("{}", unknown()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    use serde_json::json;

    fn resolve_with(write: Response, receipt: Response) -> Result<Value> {
        resolve(write, "a", || receipt, || "unconfirmed".into())
    }

    fn accepted() -> Response {
        Ok((202, json!({"operation_id":"a", "state":"pending"})))
    }

    #[test]
    fn history_and_schedule_retries_renew_only_after_rejection() {
        for (path, body) in [
            ("topics/start", json!({"from_session":{"turn":"a"}})),
            ("bot/schedules/a/run", json!({})),
        ] {
            let mut key = RetryKey::default();
            let first = key.begin("POST", path, &body);
            let unknown = resolve_with(accepted(), Ok((404, Value::Null)));
            assert!(key.finish(&first, &unknown));
            assert_eq!(key.begin("POST", path, &body), first);
            let rejected = result(400, json!({"error":"busy"}));
            assert!(key.finish(&first, &rejected));
            let retry = key.begin("POST", path, &body);
            assert_ne!(retry, first);
            assert!(!key.finish(&first, &rejected));
            assert_eq!(key.begin("POST", path, &body), retry);
            assert_ne!(key.begin("POST", path, &json!({"prompt":"edited"})), retry);
        }
    }

    #[test]
    fn only_operation_envelopes_and_uncertain_writes_need_a_lookup() {
        let direct = |status, value| {
            resolve(
                Ok((status, value)),
                "a",
                || unreachable!(),
                || unreachable!(),
            )
        };
        let item = json!({"state":"pending"});
        assert_eq!(direct(200, item.clone()).unwrap(), item);
        let error = direct(409, json!({"error":{"message":"changed"}})).unwrap_err();
        assert_eq!(error.to_string(), "HTTP 409 · changed");
        assert!(is_rejected(&error));

        for response in [
            accepted(),
            Ok((202, Value::Null)),
            Ok((200, json!({"state":"delivery_unknown","operation_id":"a"}))),
            Ok((502, Value::Null)),
            Err(anyhow!("connection lost")),
        ] {
            let receipt =
                json!({"operation_id":"a","state":"finished","status":200,"result":{"id":"1"}});
            let value = resolve_with(response, Ok((200, receipt))).unwrap();
            assert_eq!(value, json!({"id":"1"}));
        }
    }

    #[test]
    fn routing_failures_preserve_feedback_and_the_key_without_another_request() {
        for (status, message) in [
            (401, "Valid bearer token required"),
            (401, "Peer requires pairing"),
            (403, "Manage devices on the host"),
            (403, "Cala Mesh access denied"),
            (404, "Unknown peer"),
            (404, "Unknown Mesh target"),
            (404, "Unsupported peer route"),
        ] {
            let value = json!({"error":{"message":message}});
            let error = resolve(
                Ok((status, value.clone())),
                "a",
                || unreachable!(),
                || unreachable!(),
            )
            .unwrap_err();
            assert!(!is_rejected(&error));
            assert_eq!(error.to_string(), format!("HTTP {status} · {message}"));

            let receipt =
                json!({"operation_id":"a","state":"finished","status":status,"result":value});
            let rejection = resolve_with(accepted(), Ok((200, receipt))).unwrap_err();
            assert!(is_rejected(&rejection));
            assert_eq!(rejection.to_string(), error.to_string());
        }
        let missing = result(404, json!({"error":"Task not found"})).unwrap_err();
        assert!(is_rejected(&missing));
        assert_eq!(missing.to_string(), "HTTP 404 · Task not found");
    }

    #[test]
    fn only_a_matching_finished_rejection_releases_the_key() {
        let failed = json!({"operation_id":"a","state":"finished","status":400,"result":{"error":"git failed"}});
        let error = resolve_with(accepted(), Ok((200, failed.clone()))).unwrap_err();
        assert!(is_rejected(&error));
        assert_eq!(error.to_string(), "HTTP 400 · git failed");

        for (field, value) in [
            ("operation_id", json!("other")),
            ("state", json!("pending")),
            ("state", json!("delivery_unknown")),
            ("status", Value::Null),
            ("status", json!(202)),
            ("status", json!(500)),
        ] {
            let mut receipt = failed.clone();
            receipt[field] = value;
            let error = resolve_with(accepted(), Ok((200, receipt))).unwrap_err();
            assert!(!is_rejected(&error));
        }
    }

    #[test]
    fn unavailable_receipts_keep_the_original_key_and_error() {
        let missing = || Ok((404, json!({"error":"No operation receipt"})));
        for (request, expected) in [
            (accepted(), "unconfirmed"),
            (Err(anyhow!("offline")), "offline"),
            (Ok((500, json!({"error":"server"}))), "HTTP 500 · server"),
        ] {
            let error = resolve_with(request, missing()).unwrap_err();
            assert!(!is_rejected(&error));
            assert_eq!(error.to_string(), expected);
        }
        let denied = resolve_with(accepted(), Ok((403, json!({"error":"denied"})))).unwrap_err();
        assert!(!is_rejected(&denied));
        assert_eq!(denied.to_string(), "HTTP 403 · denied");
        for text in [
            "Operation ID already used for a different request",
            "Session closed; refresh before retrying",
        ] {
            let error = result(409, json!({"error":text})).unwrap_err();
            assert!(!is_rejected(&error));
        }
    }

    #[test]
    fn only_explicit_peer_route_404s_allow_skipping_optional_preload() {
        for (status, text, unsupported) in [
            (404, "Unsupported peer route", true),
            (404, "Unknown peer", false),
            (404, "Task not found", false),
            (403, "Unsupported peer route", false),
            (503, "Peer offline", false),
        ] {
            let error = result(status, json!({"error":text})).unwrap_err();
            assert_eq!(unsupported_peer_route(&error), unsupported);
        }
        assert!(!unsupported_peer_route(&anyhow!(
            "HTTP 404 · Unsupported peer route"
        )));
    }

    #[test]
    fn recovered_messages_require_the_original_operation_and_destination() {
        let task = r#"["peer","local"]"#;
        let mut receipt = json!({"state":"finished","operation_id":"key","status":200,"result":{"id":"local","status":"running"}});
        let check = |r: &Value, t| session_result(r.clone(), "key", task, t);
        assert!(check(&receipt, None).unwrap().is_some());
        assert!(check(&receipt, Some("turn")).unwrap().is_none());
        receipt["result"] = json!({"turnId":"turn"});
        assert!(check(&receipt, Some("turn")).unwrap().is_some());
        assert!(check(&receipt, Some("other")).unwrap().is_none());
        receipt["status"] = json!(403);
        assert!(is_rejected(&check(&receipt, None).unwrap_err()));
        receipt["operation_id"] = json!("other");
        assert!(check(&receipt, None).unwrap().is_none());
    }
}
