//! Synchronous, stateless adapter for Swift. Only route metadata crosses
//! the bridge, never the keychain or request/response bodies.
use crate::{
    directory::Directory,
    pairing::{Invitation, PairInput},
    routing::{self, Path, Paths},
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::ffi::{c_char, CStr, CString};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Request {
    Resolve {
        text: String,
    },
    Invitation {
        text: String,
    },
    Paths {
        cellular: bool,
        tunnel: bool,
        relay: bool,
    },
    Route {
        path: String,
        routes: std::collections::BTreeMap<String, Vec<String>>,
        default: String,
        failed: Vec<String>,
    },
    Retry {
        method: String,
        sent: bool,
        status: Option<u16>,
    },
    Discover {
        listing: String,
        subject: Option<String>,
        saved: Vec<String>,
    },
    Merge {
        entries: Vec<Value>,
    },
}

fn execute(request: Request) -> Option<Value> {
    Some(match request {
        Request::Resolve { text } => match PairInput::parse(&text) {
            Ok(PairInput::Lookup(code)) => json!({"lookup":code}),
            Ok(PairInput::Link(row)) => json!({"invitation":row.to_string()}),
            Err(error) => json!({"error":error}),
        },
        Request::Invitation { text } => {
            let mut row: Value = serde_json::from_str(&text).ok()?;
            let payload = if row.get("qr_payload").is_some() {
                row["qr_payload"].take()
            } else {
                row
            };
            let invite: Invitation<Value> = serde_json::from_value(payload).ok()?;
            let (local, remote) = invite.endpoints().ok()?;
            json!({"host":invite.host_id, "local":local, "remote":remote, "code":invite.code})
        }
        Request::Paths {
            cellular,
            tunnel,
            relay,
        } => {
            let paths = Paths {
                lan: true,
                tunnel,
                relay,
            };
            // iOS prefers a configured HTTPS endpoint to dialing the relay.
            json!(paths.ordered(cellular, Some(Path::Tunnel), None))
        }
        Request::Route {
            path,
            routes,
            default,
            failed,
        } => {
            let (host, tail) =
                routing::split_target(&path).unwrap_or((&default, path.strip_prefix("/v1/")?));
            let mut hops = routes
                .get(host)
                .cloned()
                .unwrap_or_else(|| vec![host.to_owned()]);
            hops.sort_by_key(|id| failed.contains(id));
            json!(routing::plan(host, tail, &hops, false))
        }
        Request::Retry {
            method,
            sent,
            status,
        } => {
            let outcome = match status {
                Some(code) => routing::Outcome::Http(code),
                None if sent => routing::Outcome::Transport,
                None => routing::Outcome::BeforeSend,
            };
            json!(routing::should_retry(&method, outcome))
        }
        Request::Discover {
            listing,
            subject,
            saved,
        } => {
            let mut row: Value = serde_json::from_str(&listing).ok()?;
            let Value::Array(targets) = row.get_mut("targets")?.take() else {
                return None;
            };
            let directory = Directory::from_targets(row["host_id"].as_str()?, targets);
            let changed = subject.as_deref() != row["subject"].as_str();
            let (keep, introduce) = directory.reconcile(&saved, changed);
            row["targets"] = Value::Array(directory.targets);
            json!({"listing":row.to_string(), "changed":changed, "subject":row["subject"],
                   "keep":keep, "introduce":introduce})
        }
        Request::Merge { entries } => Directory::merge(entries)?,
    })
}

/// Input is borrowed from Swift for this call. A null result indicates an
/// invalid message or no reachable computer.
#[no_mangle]
unsafe extern "C" fn cala_mesh_call(input: *const c_char) -> *mut c_char {
    let bytes = unsafe { CStr::from_ptr(input) }.to_bytes();
    serde_json::from_slice(bytes)
        .ok()
        .and_then(execute)
        .and_then(|value| CString::new(value.to_string()).ok())
        .map_or(std::ptr::null_mut(), CString::into_raw)
}

#[no_mangle]
unsafe extern "C" fn cala_mesh_free(output: *mut c_char) {
    drop(unsafe { CString::from_raw(output) });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swift_abi_returns_an_owned_reply() {
        let input = c"{\"op\":\"resolve\",\"text\":\"0123-4567\"}";
        unsafe {
            let reply = cala_mesh_call(input.as_ptr());
            assert!(!reply.is_null());
            assert_eq!(
                CStr::from_ptr(reply).to_str().unwrap(),
                r#"{"lookup":"01234567"}"#
            );
            cala_mesh_free(reply);
        }
    }
}
