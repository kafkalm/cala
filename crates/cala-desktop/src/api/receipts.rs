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

pub(crate) fn unsupported_peer_route(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<HttpError>()
        .is_some_and(|e| e.status == 404 && e.message == UNSUPPORTED_PEER_ROUTE)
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
        Ok((200, mut receipt))
            if receipt.s("operation_id") == key
                && receipt.s("state") == "finished"
                && let Some(status @ 200..=599) = receipt["status"].as_u64()
                && receipt.get("result").is_some()
                && !pending(status as u16, &receipt["result"]) =>
        {
            return decode(status as u16, receipt["result"].take(), Source::Receipt);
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
    use serde_json::json;

    fn resolve_with(write: Response, receipt: Response) -> Result<Value> {
        resolve(write, "a", || receipt, || "unconfirmed".into())
    }

    fn accepted() -> Response {
        Ok((202, json!({"operation_id":"a", "state":"pending"})))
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
}
