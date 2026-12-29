//! Transient assistant text and successful workspace reads. Slow or reconnecting
//! readers can skip revisions and still reconstruct the current turn.
use super::*;
use std::{collections::HashMap, time::Duration};
use tokio::sync::watch;

#[derive(Default)]
struct Snapshot {
    revision: u64,
    replies: HashMap<String, String>,
    // One counter per kind, in order of last use. No query or output text.
    reads: HashMap<String, Vec<(&'static str, usize)>>,
    // Retain only the offset of the last contiguous append. Readers that
    // miss a frame receive the full current drafts, without a replay queue.
    append: Option<(String, usize)>,
}

impl Snapshot {
    fn response(&self, cursor: u64, result: &mut Value) {
        result["stream"] = self.revision.into();
        if cursor == self.revision {
            return;
        }
        if let Some((flow, start)) = self
            .append
            .as_ref()
            .filter(|_| cursor.checked_add(1) == Some(self.revision))
        {
            result["append"] = json!({"flow":flow,"text":&self.replies[flow][*start..]});
        } else {
            result["replies"] = json!(self.replies);
            result["reads"] = json!(self.reads);
        }
    }
}

pub(crate) struct Streams(watch::Sender<Snapshot>);

impl Default for Streams {
    fn default() -> Self {
        Self(watch::channel(Snapshot::default()).0)
    }
}

// An Express surface can span many provider frames. Only the final, validated
// surface enters the transcript, including when the opening tag is split.
fn prose(text: &str) -> &str {
    const TAG: &str = "<a2ui>";
    if let Some((prefix, _)) = text.split_once(TAG) {
        return prefix;
    }
    match text.rfind('<') {
        Some(i) if TAG.starts_with(&text[i..]) => &text[..i],
        _ => text,
    }
}

pub(in crate::api) fn read_kind(path: &str, query: Option<&str>) -> Option<&'static str> {
    match path
        .strip_prefix("/v1/")?
        .split('/')
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["tasks"] if query.is_some_and(|q| q.split('&').any(|s| s.starts_with("q="))) => {
            Some("search")
        }
        ["tasks", _, "session", "history"] | ["tasks", _, "result"] => Some("history"),
        ["tasks", _, "changes"] => Some("changes"),
        ["tasks", _, "files"] | ["bot", "files", ..] => Some("files"),
        ["tasks"] | ["tasks", _] | ["project-sessions"] => Some("sessions"),
        ["topics"]
        | ["snapshot"]
        | ["spaces", _, "snapshot"]
        | ["workspace", "spaces", _, "snapshot"] => Some("board"),
        ["races", _] => Some("race"),
        ["bot", "attention"] | ["tasks", _, "requests"] => Some("requests"),
        _ => None,
    }
}

pub(in crate::api) fn record_read(app: &App, token: &str, kind: &'static str) {
    // A slow remote read may outlive its turn. Finish holds this same lock.
    let db = app.db.0.lock().unwrap();
    let Some(turn) = operations::authorize(&db, token, "") else {
        return;
    };
    app.bot_streams.0.send_modify(|state| {
        let reads = state.reads.entry(turn.flow).or_default();
        let count = reads
            .iter()
            .position(|(key, _)| *key == kind)
            .map_or(0, |i| reads.remove(i).1);
        reads.push((kind, count + 1));
        state.append = None;
        state.revision += 1;
    });
}

impl Streams {
    pub(super) fn finish(&self, flow: &str) {
        self.0.send_if_modified(|state| {
            let draft = state.replies.remove(flow);
            if state.reads.remove(flow).is_none() && draft.is_none() {
                return false;
            }
            state.append = None;
            state.revision += 1;
            true
        });
    }

    pub(super) fn publish(&self, flow: &str, text: &str) {
        let text = prose(text);
        self.0.send_if_modified(|state| {
            let previous = state.replies.get(flow).map_or("", String::as_str);
            if previous == text {
                return false;
            }
            state.append = if !previous.is_empty() && text.starts_with(previous) {
                Some((flow.to_owned(), previous.len()))
            } else {
                None
            };
            if text.is_empty() {
                state.replies.remove(flow);
            } else if let Some((_, start)) = &state.append {
                state
                    .replies
                    .get_mut(flow)
                    .unwrap()
                    .push_str(&text[*start..]);
            } else {
                state.replies.insert(flow.to_owned(), text.to_owned());
            }
            state.revision += 1;
            true
        });
    }
}

#[derive(serde::Deserialize)]
pub(super) struct Version {
    after: u64,
    stream: Option<u64>,
}

pub(super) async fn updates(State(app): State<Arc<App>>, Query(v): Query<Version>) -> ApiResult {
    let mut jobs = app.bot_revision.subscribe();
    let mut drafts = app.bot_streams.0.subscribe();
    let mut shutdown = app.shutdown.subscribe();
    let current = drafts.borrow_and_update().revision;
    if *jobs.borrow_and_update() == v.after && v.stream.is_none_or(|s| s == current) {
        tokio::select! {
            _=jobs.changed()=>{},
            _=drafts.changed(), if v.stream.is_some()=>{},
            // A reconnect can subscribe after shutdown has already started.
            _=shutdown.wait_for(|stopping| *stopping)=>{},
            _=tokio::time::sleep(Duration::from_secs(6))=>{}
        }
    }
    let mut result = json!({"version":*jobs.borrow()});
    if let Some(cursor) = v.stream {
        drafts.borrow().response(cursor, &mut result);
    }
    Ok(Json(result))
}

#[cfg(test)]
#[test]
fn never_publish_surface_source_or_partial_tags() {
    let streams = Streams::default();
    for chunk in [
        "你好<",
        "你好<a2",
        "你好<a2ui>root =",
        "你好<a2ui>root = Column([])</a2ui>",
    ] {
        streams.publish("a", chunk);
    }
    assert_eq!(streams.0.borrow().revision, 1);
    assert_eq!(streams.0.borrow().replies["a"], "你好");
    streams.publish("b", "1 < 2");
    streams.publish("a", "");
    assert_eq!(
        streams.0.borrow().replies,
        HashMap::from([("b".into(), "1 < 2".into())])
    );
}

#[cfg(test)]
#[test]
fn contiguous_readers_get_the_suffix_and_late_readers_resynchronize() {
    let streams = Streams::default();
    streams.publish("a", "第");
    streams.publish("a", "第一段");
    let read = |cursor| {
        let mut result = json!({});
        streams.0.borrow().response(cursor, &mut result);
        result
    };
    assert_eq!(
        read(1),
        json!({"stream":2,"append":{"flow":"a","text":"一段"}})
    );
    assert_eq!(
        read(0),
        json!({"stream":2,"replies":{"a":"第一段"},"reads":{}})
    );
    streams.publish("a", "新回复");
    assert_eq!(
        read(2),
        json!({"stream":3,"replies":{"a":"新回复"},"reads":{}})
    );
    streams.publish("a", "");
    assert_eq!(read(3), json!({"stream":4,"replies":{},"reads":{}}));
}

#[test]
fn read_kinds_use_only_the_route_and_presence_of_a_search() {
    assert_eq!(read_kind("/v1/tasks", Some("topic_id=1")), Some("sessions"));
    assert_eq!(
        read_kind("/v1/tasks", Some("space=personal&q=fork")),
        Some("search")
    );
    for route in ["/v1/tasks/a/session/history", "/v1/tasks/a/result"] {
        assert_eq!(read_kind(route, None), Some("history"));
    }
    assert_eq!(read_kind("/v1/bot/updates", None), None);
    assert_eq!(read_kind("/v1/bot/jobs/a/wait", None), None);
}
